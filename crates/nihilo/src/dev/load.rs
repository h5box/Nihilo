//! A program goes into the RAM of an STM32 through the boot loader that ST has put into the chip, over its serial port: AN3155 Rev 22, "USART protocol used in the STM32 bootloader", whose
//! chapters are named below. Of its commands five are used: what it can do, which chip it is, write, read and go. Those that erase, that protect and that take a protection away are not in
//! here, and nothing is written but to the RAM.

use super::cable;
use crate::{Context, stages::sound};
use nihilo_ir::{BehaviorKind, Diag, Diags};
use serial2::{CharSize, FlowControl, Parity, SerialPort, StopBits};
use std::io::{Error, ErrorKind, Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

const ACK: u8 = 0x79;
const NACK: u8 = 0x1f;
const GET: u8 = 0x00;
const GET_ID: u8 = 0x02;
const READ: u8 = 0x11;
const GO: u8 = 0x21;
const WRITE: u8 = 0x31;

/// Bytes that one command writes or reads at most (3.4 and 3.6).
const PIECE: usize = 256;
/// So long a word of the boot loader may take. 256 bytes last 0.2 s at 14400 baud.
const ANSWERS: Duration = Duration::from_secs(1);
/// Between two signs that somebody is here, while a person finds the button for the reset.
const KNOCKS: Duration = Duration::from_millis(200);
/// So long it waits for the reset, and with this rate it speaks: the boot loader measures the first byte with the own oscillator of the chip, and the slower that byte is the less it errs.
const WAITS: Duration = Duration::from_secs(60);
const BAUD: u32 = 57_600;
/// Before this version Go does not set the stack: AN2606 Rev 71, table 47.
const SETS_THE_STACK: u8 = 0x21;

/// Where the program goes, and who has to be there.
pub struct Load<'a> {
    /// The number of the chip, as Get ID says it.
    pub chip: u16,
    /// First address of its RAM that a program may have, and how many bytes from there on.
    pub ram: (u32, u32),
    /// Where the program lies. It begins with its vectors.
    pub base: u32,
    pub program: &'a [u8],
}

fn failed(what: impl Into<String>, help: &str) -> Diag {
    Diag::error("T022", what.into()).help(help)
}

struct Loader<'a, P> {
    port: &'a mut P,
}

impl<P: Read + Write> Loader<'_, P> {
    fn lost(e: &Error) -> Diag {
        failed(
            format!("the cable to the boot loader is gone: {e}"),
            "plug it in and begin again: nothing is in the flash of the chip, so nothing is half done",
        )
    }

    fn sends(&mut self, bytes: &[u8]) -> Result<(), Diag> {
        self.port.write_all(bytes).and_then(|()| self.port.flush()).map_err(|e| Self::lost(&e))
    }

    /// The next byte, or none until then.
    fn byte(&mut self, within: Duration) -> Result<Option<u8>, Diag> {
        let end = Instant::now() + within;
        let mut one = [0];
        loop {
            match self.port.read(&mut one) {
                Ok(1..) => return Ok(Some(one[0])),
                Ok(0) => {}
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted) => {}
                Err(e) => return Err(Self::lost(&e)),
            }
            if Instant::now() >= end {
                return Ok(None);
            }
        }
    }

    fn bytes(&mut self, count: usize, during: &str) -> Result<Vec<u8>, Diag> {
        (0..count).map(|_| self.byte(ANSWERS)?.ok_or_else(|| silent(during))).collect()
    }

    fn agrees(&mut self, during: &str) -> Result<(), Diag> {
        match self.byte(ANSWERS)? {
            Some(ACK) => Ok(()),
            Some(NACK) => Err(failed(
                format!("the boot loader refuses {during}"),
                "a chip whose flash is protected against reading refuses all but its name: leave it as it is, for taking the protection away erases it",
            )),
            Some(other) => Err(failed(
                format!("the boot loader answers {other:#04x} to {during}, which is neither yes nor no"),
                "press the reset of the board and begin again; a slower rate bears a bad cable",
            )),
            None => Err(silent(during)),
        }
    }

    /// 3: each command comes with its complement.
    fn command(&mut self, code: u8, during: &str) -> Result<(), Diag> {
        self.sends(&[code, !code])?;
        self.agrees(during)
    }

    /// 3: whatever follows a command ends with the exclusive or of all its bytes.
    fn says(&mut self, mut bytes: Vec<u8>, during: &str) -> Result<(), Diag> {
        let sum = bytes.iter().fold(0, |sum, b| sum ^ b);
        bytes.push(sum);
        self.sends(&bytes)?;
        self.agrees(during)
    }

    /// 1: a byte 0x7f, from which the boot loader finds the rate. One that has found it takes the byte for half a command, and refuses it when the second half comes.
    fn is_there(&mut self, waits: Duration, over: &dyn Fn() -> bool) -> Result<(), Diag> {
        let end = Instant::now() + waits;
        loop {
            self.sends(&[0x7f])?;
            let next = Instant::now() + KNOCKS;
            while let Some(left) = next.checked_duration_since(Instant::now()) {
                // Whatever else comes is from the program that ran before the reset.
                if let Some(ACK | NACK) = self.byte(left.min(Duration::from_millis(50)))? {
                    return Ok(());
                }
                if over() {
                    return Err(Diag::error("T011", "interrupted"));
                }
            }
            if Instant::now() >= end {
                return Err(failed(
                    format!("no boot loader has answered within {} s", waits.as_secs()),
                    "BOOT0 has to be high and BOOT1 low while the reset is pressed; TXD of the cable goes to RX of the first serial port of the chip, RXD to its TX, and GND to GND",
                ));
            }
        }
    }

    /// 3.1: its version, and that it can do what is needed.
    fn knows_how(&mut self) -> Result<u8, Diag> {
        let during = "the question what it can do";
        // The last knock may be the first half of a command: then the first half of this one ends it.
        self.sends(&[GET, !GET])?;
        match self.byte(ANSWERS)? {
            Some(ACK) => {}
            Some(NACK) => {
                while self.byte(KNOCKS)?.is_some() {}
                self.command(GET, during)?;
            }
            _ => return Err(silent(during)),
        }
        let count = self.bytes(1, during)?[0];
        let all = self.bytes(usize::from(count) + 1, during)?;
        self.agrees(during)?;
        let (version, can) = (all[0], &all[1..]);
        let name = format!("{}.{}", version >> 4, version & 15);
        if let Some(missing) = [GET_ID, READ, GO, WRITE].into_iter().find(|c| !can.contains(c)) {
            return Err(failed(
                format!("the boot loader of version {name} does not know the command {missing:#04x}"),
                "such a chip needs a probe at SWDIO and SWCLK",
            ));
        }
        if version < SETS_THE_STACK {
            return Err(failed(
                format!("the boot loader of version {name} starts a program without its stack"),
                "from version 2.1 on it does better; such a chip needs a probe at SWDIO and SWCLK",
            ));
        }
        Ok(version)
    }

    /// 3.3
    fn chip(&mut self) -> Result<u16, Diag> {
        let during = "the question which chip it is";
        self.command(GET_ID, during)?;
        let count = self.bytes(1, during)?[0];
        let all = self.bytes(usize::from(count) + 1, during)?;
        self.agrees(during)?;
        Ok(all.iter().fold(0, |id, b| id << 8 | u16::from(*b)))
    }

    /// 3.6
    fn writes(&mut self, at: u32, piece: &[u8]) -> Result<(), Diag> {
        let during = format!("the bytes for {at:#010x}");
        self.command(WRITE, &during)?;
        self.says(at.to_be_bytes().to_vec(), &during)?;
        let mut all = vec![(piece.len() - 1) as u8];
        all.extend(piece);
        self.says(all, &during)
    }

    /// 3.4
    fn reads(&mut self, at: u32, count: usize) -> Result<Vec<u8>, Diag> {
        let during = format!("the question for the bytes at {at:#010x}");
        self.command(READ, &during)?;
        self.says(at.to_be_bytes().to_vec(), &during)?;
        let count_less = (count - 1) as u8;
        self.command(count_less, &during)?;
        self.bytes(count, &during)
    }

    /// 3.5: the stack is what stands at `base`, the first address of the program what stands behind that.
    fn goes(&mut self, base: u32) -> Result<(), Diag> {
        let during = "the start of the program";
        self.command(GO, during)?;
        self.says(base.to_be_bytes().to_vec(), during)
    }
}

fn silent(during: &str) -> Diag {
    failed(
        format!("the boot loader does not answer {during}"),
        "press the reset of the board and begin again; a slower rate bears a bad cable",
    )
}

impl Load<'_> {
    fn fits(&self) -> Result<(), Diag> {
        let (from, room) = self.ram;
        let inside =
            self.base.checked_sub(from).is_some_and(|at| u64::from(at) + self.program.len().next_multiple_of(4) as u64 <= u64::from(room));
        if inside && self.base.is_multiple_of(4) && self.program.len() >= 8 {
            return Ok(());
        }
        Err(failed(
            format!("{} bytes at {:#010x} are no program for the RAM that the boot loader leaves free", self.program.len(), self.base),
            "nihilo.toml needs `memory = \"ram\"`",
        ))
    }

    /// The port has 8 bits, even parity and one stop bit, and a read of it returns after a moment without a byte. For `waits` it looks whether a boot loader is there. What it returns is the
    /// version of that one; then the program runs, and the port is its own.
    pub fn runs(&self, port: &mut (impl Read + Write), waits: Duration, over: &dyn Fn() -> bool) -> Result<u8, Diag> {
        self.fits()?;
        let mut to = Loader { port };
        to.is_there(waits, over)?;
        let version = to.knows_how()?;
        let chip = to.chip()?;
        if chip != self.chip {
            return Err(failed(
                format!("the chip on the board says that it is {chip:#05x}, and the program is for {:#05x}", self.chip),
                "nothing has been written: take the part that is on the board, or the board that the source means",
            ));
        }
        let mut all = self.program.to_vec();
        // 3.6: a piece has a multiple of 4 bytes.
        all.resize(all.len().next_multiple_of(4), 0);
        let pieces = || all.chunks(PIECE).enumerate().map(|(i, piece)| (self.base + (i * PIECE) as u32, piece));
        for (at, piece) in pieces() {
            if over() {
                return Err(Diag::error("T011", "interrupted"));
            }
            to.writes(at, piece)?;
        }
        for (at, piece) in pieces() {
            if to.reads(at, piece.len())? != piece {
                return Err(failed(
                    format!(
                        "the RAM of the board holds other bytes from {at:#010x} on than those that were written there, and the program has not been started"
                    ),
                    "press the reset of the board and begin again; a slower rate bears a bad cable",
                ));
            }
        }
        to.goes(self.base)?;
        Ok(version)
    }
}

/// Builds the program of the project in `dir` and hands it to the board on this port.
pub fn by_cable(dir: &Path, port: &str, say: &mut dyn FnMut(&str)) -> Result<(), Diags> {
    let ctx = &mut Context { dir: dir.into(), progress: say, cancel: Default::default() };
    let s = match sound(ctx)? {
        Ok(s) => s,
        Err(outcome) => return Err(outcome.diags),
    };
    let all = nihilo_native::build_firmware(&s.project, &s.design)?;
    let found = all.iter().find_map(|f| {
        let Some(BehaviorKind::Mcu(mcu)) = s.design.def(f.chip).behavior.as_ref().map(|b| &b.kind) else { return None };
        Some((mcu, mcu.rom_loader?, f.loaded.as_ref()?))
    });
    let Some((mcu, there, (base, program))) = found else {
        let help = "nihilo.toml needs `memory = \"ram\"`, and the package of the chip a `rom-loader`; `nihilo firmware` says how other programs get into their chip";
        return Err(failed("no program of this device goes into a RAM through a serial port", help).into());
    };
    let mut line = SerialPort::open(Path::new(port), |mut s: serial2::Settings| {
        s.set_raw();
        s.set_baud_rate(BAUD)?;
        s.set_char_size(CharSize::Bits8);
        s.set_parity(Parity::Even);
        s.set_stop_bits(StopBits::One);
        s.set_flow_control(FlowControl::None);
        Ok(s)
    })
    .and_then(|mut p| p.set_read_timeout(Duration::from_millis(20)).and_then(|()| p.set_write_timeout(ANSWERS)).map(|()| p))
    .map_err(|e| cable::shut(port, &e))?;
    say(&format!("BOOT0 is high and BOOT1 low? Then press the reset of the board on {port} now"));
    let room = (there.from, (mcu.ram_base + mcu.ram_bytes).saturating_sub(there.from));
    let load = Load { chip: there.chip as u16, ram: room, base: *base, program };
    let version = load.runs(&mut line, WAITS, &|| false)?;
    say(&format!(
        "{} bytes are in the RAM of the board and run, by its boot loader of version {}.{}; the flash is as it was",
        program.len(),
        version >> 4,
        version & 15
    ));
    Ok(())
}
