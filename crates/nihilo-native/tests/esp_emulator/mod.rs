//! Espressif's emulator of the ESP32-C3, which runs the true ROM, and what of its output can be compared.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// `tools/setup.sh` puts it there.
pub const EMULATOR: &str = "/opt/nihilo-qemu-esp/bin/qemu-system-riscv32";
pub const TYPED: &str = "The quick brown fox\n";

/// A whole flash with this image.
pub fn flash_of(image: &[u8]) -> Vec<u8> {
    let mut bytes = image.to_vec();
    bytes.resize(4 << 20, 0xff);
    bytes
}

/// What the serial port says to somebody who answers `type` with TYPED, until `enough` or for a minute. The
/// file `flash` keeps what the program writes; at the end the emulator is stopped wherever it is, as by a loss of the supply.
pub fn emulated(flash: &Path, enough: impl Fn(&str) -> bool) -> String {
    let mut command = Command::new(EMULATOR);
    // 8 ns for an instruction. While the core sleeps time leaps, so nothing depends on the host.
    command.args(["-M", "esp32c3", "-icount", "shift=3,sleep=off", "-display", "none", "-monitor", "none", "-serial", "stdio", "-drive"]);
    command.arg(format!("file={},if=mtd,format=raw", flash.display()));
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let (mut input, mut output) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
    let (send, bytes) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut some = [0; 256];
        while let Ok(n @ 1..) = output.read(&mut some) {
            let _ = send.send(some[..n].to_vec());
        }
    });
    let (mut said, mut typed, start) = (Vec::new(), false, Instant::now());
    loop {
        if let Ok(more) = bytes.recv_timeout(Duration::from_millis(100)) {
            said.extend(more);
        }
        let text = String::from_utf8_lossy(&said).into_owned();
        if !typed && text.contains("type\r\n") {
            input.write_all(TYPED.as_bytes()).unwrap();
            typed = true;
        }
        if enough(&text) || start.elapsed() > Duration::from_secs(60) {
            break;
        }
    }
    // Not child.kill(): it would lose what the flash has done but the emulator not yet written to the file.
    assert!(Command::new("kill").arg(child.id().to_string()).status().unwrap().success());
    let _ = child.wait();
    reader.join().unwrap();
    said.extend(bytes.try_iter().flatten()); // what it said before it was killed
    String::from_utf8_lossy(&said).into_owned()
}

/// The mode of the start is another: nothing in the emulator pulls IO8 up. And after a reset by software a real chip says
/// where that caught the program (examples/truth/records/crash-revision-0.4.txt), which the emulator does not.
pub fn comparable(said: &str) -> String {
    let lines = said.split_inclusive('\n').filter(|l| !l.starts_with("Saved PC:"));
    lines.collect::<String>().replace("boot:0xc ", "boot:0x8 ")
}
