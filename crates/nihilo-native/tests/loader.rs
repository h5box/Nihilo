//! Package `firmware/bus-loader` as it is built and run: its loader stays the same whatever program comes with it, the
//! image has its checksum, and on a simulated bus a hub brings it to a board. A simulated controller cannot
//! replace the program that it runs, so the board gets the one it has; tests/stm32/hal_loader.c shows the rest.

mod cpu;

use cpu::directory;
use nihilo_ir::Fidelity;
use nihilo_lang::{Project, compile};
use nihilo_native::{Firmware, RunOptions, Session, SessionOptions, build_firmware, build_with, run_scenario};
use std::path::{Path, PathBuf};

const HERE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
/// Of the loader, and of the head before the vectors
const LOADER: usize = 8192;
const HEAD: usize = 512;

fn read(file: &str) -> String {
    std::fs::read_to_string(format!("{HERE}/loader/{file}")).unwrap()
}

struct Bench {
    dir: PathBuf,
}

impl Bench {
    fn new(name: &str, scenario: &str) -> Bench {
        let dir = directory(name);
        let files = [("main.nhl", read("main.nhl").replace("@more", scenario)), ("hub.c", read("hub.c")), ("board.c", read("board.c"))];
        files.iter().for_each(|(name, text)| std::fs::write(dir.join(name), text).unwrap());
        std::fs::copy(format!("{HERE}/drivers/say.h"), dir.join("say.h")).unwrap();
        let bench = Bench { dir };
        bench.image(&[0]);
        let controller = |c: &str| format!("[firmware.{c}]\nsources = [\"{c}.c\"]\n");
        let manifest = format!("[device]\nname = \"loader\"\nhardware = \"main.nhl\"\n{}{}", controller("hub"), controller("board"));
        std::fs::write(bench.dir.join("nihilo.toml"), manifest).unwrap();
        bench
    }

    /// What the hub has for the board
    fn image(&self, bytes: &[u8]) {
        let text: Vec<String> = bytes.iter().map(u8::to_string).collect();
        std::fs::write(self.dir.join("image.h"), format!("static const uint8_t image[] = {{{}}};\n", text.join(","))).unwrap();
    }

    fn firmware(&self) -> (Project, nihilo_ir::Design, Vec<Firmware>) {
        let p = Project::load(&self.dir).unwrap_or_else(|e| panic!("{:#?}", e.0));
        let compiled = compile(&p);
        let d = compiled.design.unwrap_or_else(|| panic!("{:#?}", compiled.diags.0));
        let firmware = build_firmware(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
        (p, d, firmware)
    }

    /// The image of the board
    fn board(&self) -> Vec<u8> {
        let (_, d, firmware) = self.firmware();
        firmware.into_iter().find(|f| d.parts[f.chip].path == "board").unwrap().image
    }

    /// What did not hold, and what the terminal got with the log behind it
    fn run(&self) -> (Vec<String>, String) {
        let (p, d, firmware) = self.firmware();
        let image = build_with(&p, &d, firmware.as_ref()).unwrap_or_else(|e| panic!("{:#?}", e.0));
        let sc = &d.scenarios[0];
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain }).unwrap();
        let report = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap_or_else(|e| panic!("{e:#?}"));
        let wrong = report.checks.iter().filter(|c| !c.passed).map(|c| format!("{}: {}", c.text, c.measured)).collect();
        let node = &report.nodes[0];
        let log: Vec<String> = node.log.iter().map(|l| format!("{:.6} {}", l.at, l.text)).collect();
        (wrong, format!("{}{}", node.consoles["term"], log.join("\n")))
    }
}

/// CRC-32 of IEEE 802.3 as Python's `zlib.crc32` has it
fn crc32(bytes: &[u8], dir: &Path) -> u32 {
    let file = dir.join("sum.bin");
    std::fs::write(&file, bytes).unwrap();
    let program = "import sys, zlib; print(zlib.crc32(open(sys.argv[1], 'rb').read()))";
    let out = cpu::run("python3", &["-I", "-c", program, file.to_str().unwrap()]);
    String::from_utf8(out.stdout).unwrap().trim().parse().unwrap()
}

fn word(image: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(image[at..at + 4].try_into().unwrap())
}

#[test]
fn the_loader_is_the_same_with_any_program() {
    let bench = Bench::new("loader-same", "");
    let first = bench.board();
    // More code, and drivers that the loader has copies of
    let more = "static volatile uint64_t n = 3;\nstatic volatile float x;\nint main(void) {\n    \
                x = (float)(n / 7);\n    hal_delay_us(9);\n    hal_reset_reason();\n    hal_sleep_ms(hal_micros());\n";
    let text = read("board.c").replace("int main(void) {\n", more).replace("5000000, 7)", "5000000, 8)");
    std::fs::write(bench.dir.join("board.c"), text).unwrap();
    let second = bench.board();
    assert!(first[..LOADER] == second[..LOADER], "the loader has changed");
    assert_ne!(first[LOADER..], second[LOADER..]);
    for (image, version) in [(&first, 7), (&second, 8)] {
        let program = &image[LOADER..];
        assert_eq!((word(program, 0), word(program, 12)), (0x4c53_484e, version));
        // What the file lacks to a double word is erased flash.
        let whole = [program, &[0xff; 7]].concat()[..program.len().next_multiple_of(8)].to_vec();
        assert_eq!(word(program, 8) as usize, whole.len(), "the length");
        assert_eq!(word(program, 4), crc32(&whole[8..], &bench.dir), "the checksum");
        assert_eq!(&program[16..23], b"loader\0");
        assert_eq!(&program[40..50], b"stm32g431\0");
        // The stack ends below what the two tell each other.
        assert_eq!(word(program, HEAD), 0x2000_7ff0);
        assert_eq!(word(image, 0), 0x2000_7ff0);
    }
}

#[test]
fn a_hub_brings_a_board_its_program() {
    // The bridge is off from the moment on in which the program gives way.
    let bench = Bench::new(
        "loader-bus",
        "expect term \"board 2 7 loader stm32g431\\n\" by 30ms\n    expect term \"update 1\"\n    expect volts GATE 3V..3.4V from 12ms to 20ms\n    \
         expect volts GATE -0.01V..0.1V from 40ms to 60ms\n    expect volts GATE 3V..3.4V from 850ms",
    );
    bench.image(&bench.board());
    let (wrong, said) = bench.run();
    assert!(wrong.is_empty(), "{wrong:#?}\n{said}");
}

/// Not for this board, and damaged on its way into the hub: the board says no, and has its old program again.
#[test]
fn a_board_refuses_what_is_wrong() {
    let bench = Bench::new("loader-wrong", "expect term \"update -5\"\n    expect volts GATE 3V..3.4V from 12ms to 20ms");
    let mut image = bench.board();
    image[LOADER + 16] = b'x';
    bench.image(&image);
    let (wrong, said) = bench.run();
    assert!(wrong.is_empty(), "{wrong:#?}\n{said}");
    image[LOADER + 16] = b'l';
    *image.last_mut().unwrap() ^= 1;
    bench.image(&image);
    std::fs::write(bench.dir.join("main.nhl"), read("main.nhl").replace("@more", "expect term \"update -4\"")).unwrap();
    let (wrong, said) = bench.run();
    assert!(wrong.is_empty(), "{wrong:#?}\n{said}");
}

/// docs/LIMITS.md: what the simulator cannot do it says.
#[test]
fn another_program_is_received_and_no_more() {
    let bench = Bench::new("loader-other", "expect volts GATE 3V..3.4V from 12ms to 20ms");
    let mut image = bench.board();
    image[LOADER + 12] = 9;
    let sum = crc32(&[&image[LOADER + 8..], &[0xff; 7][..image.len().next_multiple_of(8) - image.len()]].concat(), &bench.dir);
    image[LOADER + 4..LOADER + 8].copy_from_slice(&sum.to_le_bytes());
    bench.image(&image);
    let (_, said) = bench.run();
    assert!(said.contains("firmware that replaces a part of itself is not modelled"), "{said}");
}
