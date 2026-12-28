//! A program goes into the RAM of an STM32F103 through the boot loader of the chip. That one is played by what stands below, written after AN3155 Rev 22 and AN2606 Rev 71 alone: the program of
//! ST has been neither read nor run.

use nihilo::dev::load::{Load, built};
use std::collections::VecDeque;
use std::io::{Error, ErrorKind, Read, Write};
use std::path::Path;
use std::time::Duration;

const RAM: u32 = 0x2000_0000;
const PROGRAM: u32 = RAM + 0x200;

/// What the chip waits for.
enum Waits {
    /// The byte from which it finds the rate; so many are lost before somebody has pressed the reset.
    Knock(usize),
    Command,
    Address(u8),
    Count,
    Data(u32),
    /// The program runs.
    Nothing,
}

struct Chip {
    waits: Waits,
    came: Vec<u8>,
    says: VecDeque<u8>,
    ram: Vec<u8>,
    id: u16,
    version: u8,
    protected: bool,
    /// The byte that this one writes gets another value.
    spoilt: Option<usize>,
    /// What it has been told to do.
    commands: Vec<u8>,
    started: Option<u32>,
}

impl Chip {
    fn new() -> Chip {
        Chip {
            waits: Waits::Knock(0),
            came: Vec::new(),
            says: VecDeque::new(),
            ram: vec![0xa5; 20 << 10],
            id: 0x410,
            version: 0x22,
            protected: false,
            spoilt: None,
            commands: Vec::new(),
            started: None,
        }
    }

    fn answers(&mut self, yes: bool) -> bool {
        self.came.clear();
        self.says.push_back(if yes { 0x79 } else { 0x1f });
        if !yes {
            self.waits = Waits::Command;
        }
        yes
    }

    fn hears(&mut self, byte: u8) {
        self.came.push(byte);
        let sum = self.came.iter().fold(0, |sum, b| sum ^ b);
        match self.waits {
            Waits::Knock(0) => {
                assert_eq!(byte, 0x7f, "the rate is found from this byte");
                self.answers(true);
                self.waits = Waits::Command;
            }
            Waits::Knock(n) => {
                self.waits = Waits::Knock(n - 1);
                self.came.clear();
            }
            Waits::Command if self.came.len() == 2 => {
                let code = self.came[0];
                if !self.answers(sum == 0xff && [0, 1, 2, 0x11, 0x21, 0x31].contains(&code) && !(self.protected && code > 2)) {
                    return;
                }
                self.commands.push(code);
                match code {
                    0 => self.says.extend([11, self.version, 0, 1, 2, 0x11, 0x21, 0x31, 0x43, 0x63, 0x73, 0x82, 0x92, 0x79]),
                    2 => self.says.extend([1, (self.id >> 8) as u8, self.id as u8, 0x79]),
                    code => self.waits = Waits::Address(code),
                }
            }
            Waits::Address(code) if self.came.len() == 5 => {
                let at = u32::from_be_bytes(self.came[..4].try_into().unwrap());
                // From version 2.2 on it guards what it uses itself.
                let free = (PROGRAM..RAM + self.ram.len() as u32).contains(&at);
                if self.answers(sum == 0 && free) {
                    self.waits = match code {
                        0x11 => Waits::Count,
                        0x31 => Waits::Data(at),
                        _ => {
                            self.started = Some(at);
                            Waits::Nothing
                        }
                    };
                    self.came.extend(at.to_be_bytes().iter().filter(|_| code == 0x11));
                }
            }
            Waits::Count if self.came.len() == 6 => {
                let from = (u32::from_be_bytes(self.came[..4].try_into().unwrap()) - RAM) as usize;
                let count = usize::from(self.came[4]) + 1;
                if self.answers(byte == !((count - 1) as u8)) {
                    self.says.extend(&self.ram[from..from + count]);
                    self.waits = Waits::Command;
                }
            }
            Waits::Data(at) if self.came.len() == usize::from(self.came[0]) + 3 => {
                let count = usize::from(self.came[0]) + 1;
                assert_eq!(count % 4, 0, "a multiple of 4 bytes");
                let from = (at - RAM) as usize;
                self.ram[from..from + count].copy_from_slice(&self.came[1..=count]);
                if let Some(at) = self.spoilt {
                    self.ram[at] ^= 0x10;
                }
                self.answers(sum == 0);
                self.waits = Waits::Command;
            }
            Waits::Nothing => panic!("the program runs, and {byte:#04x} comes"),
            _ => {}
        }
    }
}

impl Read for Chip {
    fn read(&mut self, to: &mut [u8]) -> Result<usize, Error> {
        let Some(byte) = self.says.pop_front() else {
            std::thread::sleep(Duration::from_millis(1));
            return Err(ErrorKind::TimedOut.into());
        };
        to[0] = byte;
        Ok(1)
    }
}
impl Write for Chip {
    fn write(&mut self, bytes: &[u8]) -> Result<usize, Error> {
        bytes.iter().for_each(|b| self.hears(*b));
        Ok(bytes.len())
    }
    fn flush(&mut self) -> Result<(), Error> {
        Ok(())
    }
}

/// 1001 bytes, so the last piece is no whole one and no multiple of 4.
fn program() -> Vec<u8> {
    (0..1001_u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect()
}

fn loads(chip: &mut Chip, program: &[u8]) -> Result<u8, nihilo_ir::Diag> {
    Load { chip: 0x410, ram: (PROGRAM, (20 << 10) - 0x200), base: PROGRAM, program: program.to_vec() }.runs(
        chip,
        Duration::from_secs(2),
        &|| false,
    )
}

#[test]
fn a_program_gets_into_the_ram_and_runs() {
    // Somebody presses the reset when it has knocked for a while; or the boot loader had been spoken to before, and takes a knock for half a command.
    for (waits, knocked) in [(Waits::Knock(0), false), (Waits::Knock(3), false), (Waits::Command, true)] {
        let mut chip = Chip { waits, ..Chip::new() };
        assert_eq!(loads(&mut chip, &program()).unwrap(), 0x22, "{knocked}");
        assert_eq!(chip.started, Some(PROGRAM));
        assert_eq!(chip.ram[0x200..0x200 + 1001], program());
        assert!(chip.ram[..0x200].iter().chain(&chip.ram[0x200 + 1004..]).all(|b| *b == 0xa5), "nothing else is touched");
        // Four pieces are written and read. Nothing erases or protects.
        assert_eq!(chip.commands, [0, 2, 0x31, 0x31, 0x31, 0x31, 0x11, 0x11, 0x11, 0x11, 0x21]);
        assert!(chip.says.is_empty(), "what comes from here on is from the program");
    }
}

#[test]
fn what_keeps_it_out() {
    let refused = |mut chip: Chip, program: &[u8], words: &str| {
        let d = loads(&mut chip, program).unwrap_err();
        assert!(d.code == "T022" && d.message.contains(words) && d.help.is_some(), "{words}: {d:?}");
        assert_eq!(chip.started, None, "{words}");
        chip
    };
    let whole = program();
    let away = refused(Chip { waits: Waits::Knock(usize::MAX), ..Chip::new() }, &whole, "no boot loader has answered within 2 s");
    assert!(away.commands.is_empty());
    let other = refused(Chip { id: 0x414, ..Chip::new() }, &whole, "says that it is 0x414, and the program is for 0x410");
    assert_eq!(other.commands, [0, 2], "nothing has been written");
    refused(Chip { version: 0x20, ..Chip::new() }, &whole, "version 2.0 starts a program without its stack");
    let kept = refused(Chip { protected: true, ..Chip::new() }, &whole, "the boot loader refuses the bytes for 0x20000200");
    assert_eq!(kept.commands, [0, 2], "and nobody takes the protection away");
    refused(Chip { spoilt: Some(0x305), ..Chip::new() }, &whole, "other bytes from 0x20000300 on");
    let large = refused(Chip::new(), &[0; (20 << 10) - 0x200 + 1], "are no program for the RAM");
    assert!(large.commands.is_empty());
    // A program for the flash
    let elsewhere = Load { chip: 0x410, ram: (PROGRAM, 1 << 10), base: 0x0800_0000, program: whole };
    let mut chip = Chip::new();
    assert!(elsewhere.runs(&mut chip, Duration::ZERO, &|| false).is_err_and(|d| d.message.contains("0x08000000")));
    assert!(chip.commands.is_empty() && chip.came.is_empty());
}

/// What `nihilo dev --load` hands over of the example: it begins with a stack at the end of the RAM and an address inside itself, and lies where the boot loader lets it.
#[test]
fn the_example_goes_the_same_way() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/truth");
    let load = built(&examples.join("stm32f103-live"), &mut |_| ()).unwrap();
    assert_eq!((load.chip, load.ram, load.base), (0x410, (PROGRAM, (20 << 10) - 0x200), PROGRAM));
    let word = |at: usize| u32::from_le_bytes(load.program[at..at + 4].try_into().unwrap());
    assert_eq!(word(0), RAM + (20 << 10));
    assert!(word(4) % 2 == 1 && (PROGRAM..PROGRAM + load.program.len() as u32).contains(&word(4)), "{:#x}", word(4));
    let mut chip = Chip::new();
    load.runs(&mut chip, Duration::from_secs(2), &|| false).unwrap();
    assert!(chip.started == Some(PROGRAM) && chip.ram[0x200..].starts_with(&load.program));
    // One for the flash, and one that comes as a file on a drive
    let other = built(&examples.join("rp2040-live"), &mut |_| ()).err().unwrap();
    assert!(other.0.iter().any(|d| d.code == "T022" && d.message.contains("goes into a RAM through a serial port")), "{other:?}");
}
