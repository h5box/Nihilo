//! The ESP32-C3 against Espressif's own emulator, which runs the true ROM: the same image says the
//! same on both. What the emulator lacks - the watchdog of the RTC, levels at pins, the time that a
//! byte takes, USB - is held against the manual by the scenarios of the two devices beside the package.

mod cpu;
mod fake;

use nihilo_native::{RunOptions, run_scenario};
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// `tools/setup.sh` puts it there.
const EMULATOR: &str = "/opt/nihilo-qemu-esp/bin/qemu-system-riscv32";
const TYPED: &str = "The quick brown fox\n";

/// A whole flash with this image.
fn flash_of(image: &[u8]) -> Vec<u8> {
    let mut bytes = image.to_vec();
    bytes.resize(4 << 20, 0xff);
    bytes
}

/// What the serial port says to somebody who answers `type` with TYPED, until `enough` or for a minute. The
/// file `flash` keeps what the program writes; at the end the emulator is stopped wherever it is, as by a loss of the supply.
fn emulated(flash: &Path, enough: impl Fn(&str) -> bool) -> String {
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

/// What a device says on its serial port in the scenario `talks`, what its parts note, and the image.
fn simulated(name: &str, device: &str, program: &str) -> (String, Vec<String>, Vec<u8>) {
    simulated_with(name, device, program, None)
}

/// The same with other packages than those of the repository.
fn simulated_with(name: &str, device: &str, program: &str, packages: Option<&Path>) -> (String, Vec<String>, Vec<u8>) {
    let mut p = fake::project(device);
    if let Some(dir) = packages {
        p.registry.add_dir(dir);
    }
    p.root = fake::own_file(name);
    std::fs::create_dir_all(&p.root).unwrap();
    std::fs::write(p.root.join("main.c"), program).unwrap();
    p.manifest.device.firmware = vec!["main.c".into()];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    let sc = fake::scenario(&d, "talks");
    let report = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
    let said = report.nodes[0].consoles["term"].clone();
    let log = fake::log(&report.nodes[0]);
    // A program that is to do something wrong says so.
    assert!(
        report.passed != program.contains("#define CARELESS"),
        "{said}\n{:#?} {log:#?} {:#?}",
        report.checks,
        report.nodes[0].log.iter().filter(|l| l.fault).collect::<Vec<_>>()
    );
    (said, log, nihilo_native::build_firmware(&p, &d).unwrap().remove(0).image)
}

/// The mode of the start is another: nothing in the emulator pulls IO8 up. And after a reset by software a real chip says
/// where that caught the program (examples/truth/records/crash-revision-0.4.txt), which the emulator does not.
fn comparable(said: &str) -> String {
    let lines = said.split_inclusive('\n').filter(|l| !l.starts_with("Saved PC:"));
    lines.collect::<String>().replace("boot:0xc ", "boot:0x8 ")
}

#[test]
fn starts_as_in_the_emulator() {
    // The board of the package's own test
    let board = include_str!("../../../registry/mcu/esp32c3/test/main.nhl");
    let device = &board[..board.find("\nscenario ").unwrap()];
    let scenario = format!("\nscenario talks for 2s {{\n    at 1s send term {TYPED:?}\n    expect term \"done\" by 2s\n}}\n");
    let (ours, _, image) = simulated("start", &format!("{device}{scenario}"), include_str!("esp32c3/start.c"));
    for what in ["memory", "delay", "sleep", "idle", "clocks"] {
        assert!(ours.contains(&format!("{what} right\r\n")), "{ours}");
    }
    if !Path::new(EMULATOR).exists() {
        eprintln!("skipped: {EMULATOR} is not installed");
        return;
    }
    let flash = fake::own_file("flash.bin");
    std::fs::write(&flash, flash_of(&image)).unwrap();
    assert_eq!(comparable(&ours), emulated(&flash, |said| said.contains("done\r\n")));
}

#[test]
fn exchanges_words_over_spi() {
    let (said, log, _) = simulated("spi", include_str!("esp32c3/spi.nhl"), include_str!("esp32c3/spi.c"));
    for what in ["range", "mode 0", "length", "mode 1", "gap", "mode 2", "mode 3", "pieces", "back"] {
        assert!(said.contains(&format!("{what} right\r\n")), "{said}\n{log:#?}");
    }
    assert!(log.iter().any(|l| l.contains("word 1234 ")), "{log:#?}");
}

#[test]
fn plays_and_records_sound() {
    let (device, program) = (include_str!("esp32c3/sound.nhl"), include_str!("esp32c3/sound.c"));
    let (said, log, _) = simulated("sound", device, program);
    for what in ["range", "rate", "silence", "room", "both ways", "late", "quiet again", "lost"] {
        assert!(said.contains(&format!("{what} right\r\n")), "{said}\n{:#?}", &log[..log.len().min(9)]);
    }
    // The log ends within the second rate, 44.1 kHz.
    let at = |l: &String| l.strip_prefix("left: ")?.rsplit_once(" at ")?.1.strip_suffix(" us")?.parse::<f64>().ok();
    let times: Vec<f64> = log.iter().filter_map(at).collect();
    let last = &times[times.len() - 101..];
    assert!((last[100] - last[0] - 1e8 / 44100.0).abs() < 0.05, "{} us", last[100] - last[0]);

    let (_, log, _) = simulated("careless-sound", device, &format!("#define CARELESS\n{program}"));
    assert!(log.iter().any(|l| l.contains("its settings wait for I2S_TX_UPDATE")), "{:#?}", &log[..log.len().min(30)]);
}

#[test]
fn makes_pulses_for_lamps() {
    let (said, log, _) = simulated("lamps", include_str!("esp32c3/lamps.nhl"), include_str!("esp32c3/lamps.c"));
    for what in ["range", "shapes", "lengths", "patient", "late", "lamps"] {
        assert!(said.contains(&format!("{what} right\r\n")), "{said}\n{log:#?}");
    }
    // 0xa1 as for lamps, then 0x40 with pulses of nothing and of a whole period, then 0x40 slowly.
    let bits = |byte: u8, zero: u32, one: u32| (0..8).map(move |k| if byte << k & 128 > 0 { one } else { zero });
    let seen: Vec<u32> = log.iter().filter_map(|l| l.strip_prefix("s: ")?.split(' ').nth(1)?.parse().ok()).collect();
    let (lows, highs): (Vec<_>, Vec<_>) = seen.chunks(2).map(|c| (c[0], c[1])).unzip();
    let wanted: Vec<u32> = bits(0xa1, 350, 650).chain([800]).chain(bits(0x40, 1_000_000, 2_000_000)).collect();
    assert_eq!(highs, wanted);
    let pauses = |from: usize, period: u32| (from..from + 7).all(|i| highs[i] + lows[i + 1] == period);
    assert!(pauses(0, 1300) && pauses(9, 5_000_000), "{seen:?}");
}

#[test]
fn talks_on_a_can_bus() {
    let (said, log, _) = simulated("can", include_str!("esp32c3/can.nhl"), include_str!("esp32c3/can.c"));
    for what in ["range", "queue", "filter", "extended", "buffer", "overrun", "off", "back", "filter of the chip"] {
        assert!(said.contains(&format!("{what} right\r\n")), "{said}\n{log:#?}");
    }
    // What c, which only listens, hears of the chip. The last one from before the trouble does not come after it.
    let heard: Vec<_> = log.iter().filter_map(|l| l.strip_prefix("c: heard ")?.split(" at ").next()).collect();
    let chip: Vec<_> = heard.into_iter().filter(|l| !l.ends_with("205") && !l.ends_with("bad")).collect();
    let small = (0..6).map(|i| format!("0{i} from {}", 10 + i));
    let first = ["45 from 1abcdef", "68 from 123", "00 from 1"].map(String::from);
    let all: Vec<_> = first.into_iter().chain(small).chain(["62 from 77".into()]).collect();
    assert_eq!(chip, all, "{log:#?}");
}

/// As examples/truth/records/third-revision-0.4.txt has it from a chip: 8 more for every attempt, which takes some 120 bits,
/// until 128, and there it stays, "error passive", and goes on trying.
#[test]
fn nobody_acknowledges_a_controller_that_is_alone() {
    let (said, log, _) = simulated("alone", include_str!("esp32c3/alone.nhl"), include_str!("esp32c3/alone.c"));
    let errors = said.split("errors ").nth(1).unwrap().split("\r\n").next().unwrap();
    let ours: Vec<i32> = errors.split(' ').map(|n| n.parse().unwrap()).collect();
    let chip = (0..64).map(|i| if i == 0 { 0 } else { 128.min(8 * ((i + 2) / 3)) });
    for (i, (ours, chip)) in ours.iter().zip(chip).enumerate() {
        assert!((ours - chip).abs() <= 16, "after {} bits: {ours}, a chip {chip}: {said} {log:#?}", 40 * i);
    }
    assert!(said.contains("later 1 128 0\r\n"), "{said}");
}

/// What tests/esp32c3/store.c says before anybody takes its supply away
fn settings_are_kept(said: &str) {
    let calls = ["empty", "too long", "five", "other length", "nothing", "lengths", "after a reset", "first", "time"];
    for what in calls {
        assert!(said.contains(&format!("{what} right\r\n")), "{what}: {said}");
    }
}

/// After each loss of the supply there is the block of the last write or the one before. Gives how often it was
/// the one and the other.
fn no_block_is_lost(said: &str) -> [u32; 2] {
    assert!(!said.contains("mixture") && !said.contains("not taken") && !said.contains("wrong"), "{said}");
    let (mut last, mut found) = (None, [0; 2]);
    for line in said.split("\r\n") {
        let number = |letter: char| line.strip_prefix(letter).filter(|n| n.len() == 3)?.parse::<u32>().ok();
        match (number('w'), number('f'), last) {
            (Some(n), _, _) => last = Some(n),
            (_, Some(n), Some(last)) => found[((256 + last - n) % 256) as usize] += 1,
            _ => {}
        }
    }
    found
}

/// Cut while it erases, which takes 70 ms, and all through the 10 ms with the five steps of programming and the rest
/// behind them, of the first and of the second write after a start. How long a start takes varies by some ms.
#[test]
fn keeps_settings_when_the_supply_fails() {
    let (mut cuts, mut now) = (String::new(), 1000.0);
    let ends = |from: f64| (0..12).map(move |i| from + 0.9 * f64::from(i));
    let times: Vec<f64> = [40.0, 90.0].into_iter().chain(ends(104.0)).chain([146.0]).chain(ends(185.0)).collect();
    for lasts in &times {
        now += lasts;
        cuts += &format!("    at {now:.1}ms pulse source.volts 0V for 10ms\n");
        now += 10.0;
    }
    let device = include_str!("esp32c3/store.nhl").replace("    // cuts\n", &cuts);
    let (said, log, _) = simulated("store", &device, include_str!("esp32c3/store.c"));
    settings_are_kept(&said);
    let found = no_block_is_lost(&said);
    assert_eq!((found[0] + found[1]) as usize, times.len(), "{said}\n{log:#?}");
    assert!(found[0] > 5 && found[1] > 5, "{found:?} {said}");
}

#[test]
fn keeps_settings_in_the_emulator() {
    let mut p = fake::project(include_str!("esp32c3/store.nhl"));
    p.root = fake::own_file("store-emulated");
    std::fs::create_dir_all(&p.root).unwrap();
    std::fs::write(p.root.join("main.c"), include_str!("esp32c3/store.c")).unwrap();
    p.manifest.device.firmware = vec!["main.c".into()];
    let image = nihilo_native::build_firmware(&p, &fake::compile(&p)).unwrap().remove(0).image;
    if !Path::new(EMULATOR).exists() {
        eprintln!("skipped: {EMULATOR} is not installed");
        return;
    }
    let flash = fake::own_file("settings.bin");
    std::fs::write(&flash, flash_of(&image)).unwrap();
    let mut said = emulated(&flash, |said| said.contains("w003\r\n"));
    settings_are_kept(&said);
    for _ in 0..5 {
        said += "\r\n";
        said += &emulated(&flash, |said| said.matches("\r\nw").count() > 3);
    }
    let found = no_block_is_lost(&said);
    assert_eq!(found[0] + found[1], 5, "{said}");
}

/// The start makes the flash fast, and leaves it as it was if it does not read right then.
#[test]
fn fetches_as_fast_as_the_flash_reads() {
    let device = include_str!("esp32c3/store.nhl").replace("for 6s", "for 100ms").replace("    // cuts\n", "");
    let fetch = include_str!("esp32c3/fetch.c");
    let cycles = |said: &str| said.split(" cycles").next().unwrap().rsplit('\n').next().unwrap().parse::<f64>().unwrap();
    let (said, log, _) = simulated("fast", &device, fetch);
    assert!(said.contains("fast\r\n"), "{said}");
    // What a chip of revision 0.4 took for a line, examples/truth/records/flash-reading-revision-0.4.txt
    assert!((cycles(&said) / 168.0 - 1.0).abs() < 0.03, "{said}");
    assert!(!log.iter().any(|l| l.contains("SPI0")), "{log:#?}");
    let (_, log, _) = simulated("careless", &device, &format!("#define CARELESS\n{fetch}"));
    assert!(log.iter().any(|l| l.contains("SPI0 is changed by code in flash")), "{log:#?}");

    // The same package with another expectation of the pattern
    let packages = fake::own_file("packages");
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/mcu/esp32c3");
    for dir in ["", "fw", "soc"] {
        let to = packages.join("mcu/esp32c3").join(dir);
        std::fs::create_dir_all(&to).unwrap();
        for file in std::fs::read_dir(from.join(dir)).unwrap().map(|f| f.unwrap().path()).filter(|f| f.is_file()) {
            let text = std::fs::read_to_string(&file).unwrap();
            let changed = text.replace("uint32_t wrong = 0, wanted = 0;", "uint32_t wrong = 0, wanted = 1;");
            assert_eq!(changed != text, file.ends_with("startup.c"));
            std::fs::write(to.join(file.file_name().unwrap()), changed).unwrap();
        }
    }
    let (said, log, _) = simulated_with("slow", &device, fetch, Some(&packages));
    assert!(said.contains("slow\r\n") && !log.iter().any(|l| l.contains("SPI0")), "{said} {log:#?}");
    assert!((cycles(&said) / 1175.0 - 1.0).abs() < 0.01, "{said}");
}

/// A program of examples/truth, in a scenario.
fn asked(program: &str, scenario: &str) -> String {
    let from = truth().join(program);
    let mut p = fake::project(&std::fs::read_to_string(from.join("main.nhl")).unwrap());
    p.root = fake::own_file(&format!("{program}-{scenario}"));
    std::fs::create_dir_all(&p.root).unwrap();
    std::fs::copy(from.join("main.c"), p.root.join("main.c")).unwrap();
    p.manifest.device.firmware = vec!["main.c".into()];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    let sc = fake::scenario(&d, scenario);
    let report = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
    report.nodes[0].consoles["pc"].replace('\r', "")
}

fn truth() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/truth")
}

fn recorded(name: &str) -> String {
    std::fs::read_to_string(truth().join("records").join(name)).unwrap().replace('\r', "")
}

/// Short sequences of instructions, a thousand times each.
#[test]
fn instructions_take_what_they_take_on_a_real_chip() {
    // What docs/TRUTH.md names as still different
    let known = [
        "from flash",
        "hal_micros()",
        "a register that keeps",
        "the system registers",
        "the map of interrupts",
        "ram: 4 lw",
        "ram: sw and 3 nop",
        "ram: 4 of lw and what uses it",
        "rem by -3",
    ];
    let of = |text: &str| -> Vec<(String, f64)> {
        text.lines().filter_map(|l| l.rsplit_once(": ")).filter_map(|(n, v)| Some((n.to_string(), v.parse().ok()?))).collect()
    };
    let mut right = 0;
    for program in ["cost", "cost-more"] {
        let ours = of(&asked(program, "times"));
        for (name, was) in of(&recorded(&format!("{program}-revision-0.4.txt"))) {
            if name.starts_with("box_note()") || known.iter().any(|k| name.contains(k)) {
                continue;
            }
            let is = ours.iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no {name}")).1;
            assert!((is / was - 1.0).abs() < 0.01, "{name}: {is}, and {was} on the chip");
            right += 1;
        }
    }
    assert!(right > 70, "{right}");
}

/// A program that measures its own chip, and what a real one of revision 0.4 said.
#[test]
fn measures_what_a_real_chip_measured() {
    let real = recorded("fourth-revision-0.4.txt");
    // The chip was asked in this order; the first line of each answer, and of the next.
    let mut compared = 0;
    for (scenario, first) in [
        ("jumps", "ram_branch_even_2"),
        ("levels", "adc_pin 0"),
        ("serial", "greeting_bytes"),
        ("words", "spi_mode 0"),
        ("wires", "i2c_nobody"),
    ] {
        let ours = asked("fourth", scenario);
        let of = |text: &str| -> Vec<(String, i64)> {
            let text = &text[text.find(first).unwrap_or_else(|| panic!("no {first} in {text}"))..];
            let pairs = text.lines().take_while(|l| *l != "done").flat_map(|l| {
                let words: Vec<&str> = l.split_whitespace().collect();
                words.chunks(2).map(|w| (w[0].to_string(), w[1].parse().unwrap())).collect::<Vec<_>>()
            });
            pairs.collect()
        };
        let (ours, real) = (of(&ours), of(&real));
        assert_eq!(ours.len(), real.len(), "{scenario}");
        let (mut topic, mut rate) = (String::new(), 0);
        for ((name, is), (its, was)) in ours.iter().zip(&real) {
            assert_eq!(name, its);
            match name.as_str() {
                "adc_pin" | "uart" | "spi_mode" => topic = format!("{name} {is}"),
                "i2c_nobody" | "i2c_sda_low" | "i2c_scl_low" => topic.clone_from(name),
                "baud" | "hertz" => rate = *is,
                _ => {}
            }
            let left_out = match name.as_str() {
                // Its errors, and what leaks into a pin that nobody holds; IO2 has a resistor to 3.3 V on that board.
                "open" | "open_mv" | "pulled_down" | "driven_low" => true,
                // So fast that the program counts, and which of its lines the cache holds.
                "cycles_for_one" | "cycles_until_last" => rate == 5_000_000,
                // The first word waited for the flash there.
                "cycles_for_word" => topic == "spi_mode 0" && rate == 1_000_000,
                // So does what an error leads to.
                "cycles" => topic == "i2c_scl_low",
                _ => false,
            };
            if left_out {
                continue;
            }
            let (part, more) = match name.as_str() {
                // A thousand jumps each, and how the first of them begins
                _ if scenario == "jumps" => (0.0, 7.0),
                // Now and then blocks took 3 to 6 % longer there than they did at other times.
                "cycles" | "cycles_until_last" => (0.06, 100.0),
                // A handler starts later there, whose instructions may have to come from the flash.
                _ if name.starts_with("cycles") => (0.01, 150.0),
                _ => (0.0, 0.0),
            };
            let off = (is - was).abs() as f64;
            assert!(off <= part * *was as f64 + more, "{scenario}, {topic} at {rate}: {name} {is}, and {was} on the chip");
            compared += 1;
        }
    }
    assert!(compared > 150, "{compared}");
}

/// Whoever links with ESP-IDF's esp32c3.rom.ld is told which function is missing.
#[test]
fn a_call_of_the_rom_is_named() {
    for (at, wanted) in [
        ("0x40000358", "memcpy() of the ROM, at 0x40000358, is not modelled"),
        ("0x400018b4", "a function for the radio"),
        ("0x4000035a", "where no function begins"),
        ("0x3ff00000", "where there is no code"),
    ] {
        let program =
            format!("#define CARELESS\n#include \"hal.h\"\nint main(void) {{\n((void (*)(void)){at}u)();\nfor (;;)\nhal_idle();\n}}\n");
        let (_, faults, _) = simulated("calls-the-rom", include_str!("esp32c3/alone.nhl"), &program);
        assert!(faults.iter().any(|f| f.contains(wanted)), "{at}: {faults:?}");
    }
}

/// The serial port of the ROM holds IO21 high from the start. Only what the program itself drives counts as its doing.
#[test]
fn the_rom_is_not_the_firmware() {
    let board = include_str!("esp32c3/alone.nhl");
    let silent = board.lines().filter(|l| !l.contains("term")).collect::<Vec<_>>().join("\n");
    for (name, sets, wanted) in [("quiet", "", ""), ("sets", "hal_pin_mode(HAL_IO4, HAL_OUT);\nhal_pin_write(HAL_IO4, true);", "mcu.IO4")] {
        let mut p = fake::project(&silent);
        p.root = fake::own_file(name);
        std::fs::create_dir_all(&p.root).unwrap();
        let program = format!("#include \"hal.h\"\nint main(void) {{\n{sets}\nfor (;;)\nhal_idle();\n}}\n");
        std::fs::write(p.root.join("main.c"), program).unwrap();
        p.manifest.device.firmware = vec!["main.c".into()];
        let d = fake::compile(&p);
        let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
        let sc = fake::scenario(&d, "talks");
        let report = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        let driven: Vec<String> = report.nodes[0].nowhere.iter().map(|pin| d.pin_path(*pin)).collect();
        assert_eq!(driven.join(" "), wanted, "{name}");
    }
}

/// Every scenario of a device in registry/mcu/esp32c3.
fn keeps_its_promises(device: &str) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/mcu/esp32c3").join(device);
    let mut p = fake::project(&std::fs::read_to_string(from.join("main.nhl")).unwrap());
    p.root = fake::own_file(device);
    std::fs::create_dir_all(&p.root).unwrap();
    std::fs::copy(from.join("main.c"), p.root.join("main.c")).unwrap();
    p.manifest.device.firmware = vec!["main.c".into()];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    assert!(d.scenarios.len() > 5);
    for sc in &d.scenarios {
        let report = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        assert!(report.passed, "{device}, {}: {:#?} {:#?}", sc.name, report.checks, fake::log(&report.nodes[0]));
    }
}

#[test]
fn the_test_device_keeps_its_promises() {
    keeps_its_promises("test");
}

#[test]
fn the_serial_port_over_usb_keeps_its_promises() {
    keeps_its_promises("test/usb");
}

/// 08-19: ESP32-C3 TRM 10.5.3 — setting PERIOD_MODE on a disabled comparator before COMPn_LOAD
/// latches the period (as esp-hal PeriodicTimer::start() does) must work and match Espressif QEMU,
/// while enabling a periodic comparator with period 0 must still fault.
#[test]
fn systimer_period_mode_before_load() {
    let board = include_str!("../../../registry/mcu/esp32c3/test/main.nhl");
    let device = &board[..board.find("\nscenario ").unwrap()];
    let scenario = "\nscenario talks for 350ms {\n    expect term \"done\" by 300ms\n}\n";
    let program = r#"
#include "board.h"
#include "esp32c3.h"
#include "hal.h"
#define ST_BASE 0x60023000u
#define ST_REG(off) (*(volatile uint32_t *)(ST_BASE + (off)))
int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    /* Disable target 2, then follow esp-hal PeriodicTimer::start() order: PERIOD_MODE before load. */
    ST_REG(0x00) &= ~(1u << 22);
    ST_REG(0x3c) |= (1u << 30);
    ST_REG(0x3c) = (1u << 30) | 160000u; /* 10 ms at 16 MHz */
    ST_REG(0x58) = 1u;                   /* COMP2_LOAD */
    ST_REG(0x6c) = 4u;                   /* INT_CLR target 2 */
    ST_REG(0x00) |= (1u << 22);          /* TARGET2_WORK_EN */
    for (int i = 1; i <= 5; i++) {
        while (!(ST_REG(0x68) & 4u)) {}
        ST_REG(0x6c) = 4u;
        char msg[] = {'t', 'i', 'c', 'k', ' ', (char)('0' + i), '\r', '\n', 0};
        hal_uart_puts(BOARD_SERIAL, msg);
    }
    hal_uart_puts(BOARD_SERIAL, "done\r\n");
    for (;;)
        hal_idle();
}
"#;
    let (ours, _, image) = simulated("systimer-period-order", &format!("{device}{scenario}"), program);
    for i in 1..=5 {
        assert!(ours.contains(&format!("tick {i}\r\n")), "{ours}");
    }
    if Path::new(EMULATOR).exists() {
        let flash = fake::own_file("systimer-period-order.bin");
        std::fs::write(&flash, flash_of(&image)).unwrap();
        assert_eq!(comparable(&ours), emulated(&flash, |said| said.contains("done\r\n")));
    }
    let careless = r#"
#define CARELESS
#include "hal.h"
#define ST_BASE 0x60023000u
#define ST_REG(off) (*(volatile uint32_t *)(ST_BASE + (off)))
int main(void) {
    ST_REG(0x00) &= ~(1u << 22);
    ST_REG(0x3c) = (1u << 30); /* PERIOD_MODE with period 0 */
    ST_REG(0x58) = 1u;         /* COMP2_LOAD loads 0 */
    ST_REG(0x00) |= (1u << 22);
    for (;;)
        hal_idle();
}
"#;
    let (_, log, _) = simulated("systimer-period-zero", include_str!("esp32c3/alone.nhl"), careless);
    assert!(log.iter().any(|l| l.contains("target 2 of the system timer has a period of 0")), "{log:?}");
}

/// 08-20: TIMG0_RTCCALICFG resets with RTC_CALI_START_CYCLING = 1 (TRM 12.6); ESP-IDF, Zephyr,
/// and esp-hal lower TIMG0_RTCCALICFG2.RTC_CALI_TIMEOUT_THRES to 1 to terminate it, then run
/// single-shot calibrations on RC_SLOW_CLK (0), RC_FAST_D256_CLK (1), and XTAL32K_CLK (2).
#[test]
fn rtc_calibration_reset_cycling_and_timeout() {
    let board = include_str!("../../../registry/mcu/esp32c3/test/main.nhl");
    let device = &board[..board.find("\nscenario ").unwrap()];
    let scenario = "\nscenario talks for 400ms {\n    expect term \"done\" by 350ms\n}\n";
    let program = r#"
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define RTCCALICFG  (*(volatile uint32_t *)0x6001f068u)
#define RTCCALICFG1 (*(volatile uint32_t *)0x6001f06cu)
#define RTCCALICFG2 (*(volatile uint32_t *)0x6001f080u)
#define CALI_CYCLING (1u << 12)
#define CALI_RDY     (1u << 15)
#define CALI_START   (1u << 31)
#define CALI_TIMEOUT (1u << 0)

static void say(const char *s) {
    hal_uart_puts(BOARD_SERIAL, s);
}

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    /* Exact ESP-IDF rtc_clk_cal_internal() / esp-hal Measurement::start() boot sequence */
    if (RTCCALICFG & CALI_CYCLING) {
        RTCCALICFG2 = (RTCCALICFG2 & ~(0x1ffffffu << 7)) | (1u << 7);
        while (!(RTCCALICFG & CALI_RDY) && !(RTCCALICFG2 & CALI_TIMEOUT)) {}
    }
    RTCCALICFG &= ~CALI_CYCLING;
    RTCCALICFG2 = 0xffffff98u;
    say("reset ok\r\n");

    /* Single-shot RC_SLOW_CLK (clk_sel = 0, 100 cycles) */
    RTCCALICFG = 100u << 16;
    RTCCALICFG = (100u << 16) | CALI_START;
    while (!(RTCCALICFG & CALI_RDY) && !(RTCCALICFG2 & CALI_TIMEOUT)) {}
    uint32_t slow = RTCCALICFG1 >> 7;
    if ((RTCCALICFG & CALI_RDY) && !(RTCCALICFG2 & CALI_TIMEOUT) && slow > 15000 && slow < 60000)
        say("slow ok\r\n");

    /* Single-shot RC_FAST_D256_CLK (clk_sel = 1, 64 cycles) */
    RTCCALICFG = (64u << 16) | (1u << 13);
    RTCCALICFG = (64u << 16) | (1u << 13) | CALI_START;
    while (!(RTCCALICFG & CALI_RDY) && !(RTCCALICFG2 & CALI_TIMEOUT)) {}
    uint32_t fast = RTCCALICFG1 >> 7;
    if ((RTCCALICFG & CALI_RDY) && !(RTCCALICFG2 & CALI_TIMEOUT) && fast > 30000 && fast < 45000)
        say("fast ok\r\n");

    /* Single-shot XTAL32K_CLK (clk_sel = 2, no 32 kHz crystal -> times out cleanly) */
    RTCCALICFG2 = (2000u << 7) | (3u << 3);
    RTCCALICFG = (10u << 16) | (2u << 13);
    RTCCALICFG = (10u << 16) | (2u << 13) | CALI_START;
    while (!(RTCCALICFG & CALI_RDY) && !(RTCCALICFG2 & CALI_TIMEOUT)) {}
    if (!(RTCCALICFG & CALI_RDY) && (RTCCALICFG2 & CALI_TIMEOUT))
        say("xtal32k timeout ok\r\n");

    say("done\r\n");
    for (;;) hal_idle();
}
"#;
    let (ours, log, _) = simulated("cali-08-20", &format!("{device}{scenario}"), program);
    for want in ["reset ok\r\n", "slow ok\r\n", "fast ok\r\n", "xtal32k timeout ok\r\n", "done\r\n"] {
        assert!(ours.contains(want), "missing {want:?} in {ours}\n{log:#?}");
    }
}

/// 08-21: ESP-IDF (adc_ll.h:51-55) and esp-hal (dig_ctrl.rs) configure APB_SARADC_CLKM_CONF_REG
/// with DIV_NUM = 15, DIV_B = 1, DIV_A = 0 (integer divider: DIV_NUM + DIV_A/DIV_B + 1 = 16) and
/// APB_SARADC_CTRL_REG.SAR_CLK_DIV = 1; genuine fractional dividers (DIV_A != 0) and SAR_CLK_DIV = 0
/// still fault.
#[test]
fn saradc_accepts_integer_div_b_and_sar_clk_div_1() {
    let board = include_str!("../../../registry/mcu/esp32c3/test/main.nhl");
    let device = &board[..board.find("\nscenario ").unwrap()];
    let scenario = "\nscenario talks for 400ms {\n    expect term \"done\" by 350ms\n}\n";
    let program = r#"
#include "board.h"
#include "hal.h"
#include <stdint.h>

#define SARADC_CTRL      (*(volatile uint32_t *)0x60040000u)
#define SARADC_CLKM_CONF (*(volatile uint32_t *)0x60040054u)

int main(void) {
    hal_uart_init(BOARD_SERIAL, 115200);
    (void)hal_adc_mv(BOARD_LEVEL);
    /* Exact ESP-IDF / esp-hal defaults: CLK_SEL=2 (APB), CLK_EN=1, DIV_A=0, DIV_B=1, DIV_NUM=15, SAR_CLK_DIV=1 */
    SARADC_CLKM_CONF = (2u << 21) | (1u << 20) | (0u << 14) | (1u << 8) | 15u;
    SARADC_CTRL = (SARADC_CTRL & ~(0xffu << 7)) | (1u << 7);
    int mv = hal_adc_mv(BOARD_LEVEL);
    if (mv >= 0)
        hal_uart_puts(BOARD_SERIAL, "adc ok\r\ndone\r\n");
    for (;;) hal_idle();
}
"#;
    let (ours, log, _) = simulated("adc-08-21", &format!("{device}{scenario}"), program);
    assert!(ours.contains("adc ok\r\n"), "{ours}\n{log:#?}");

    /* Real fractional divider (DIV_A != 0) is still refused. */
    let frac = format!("#define CARELESS\n{}", program.replace("(0u << 14) | (1u << 8)", "(2u << 14) | (1u << 8)"));
    let (_, log, _) = simulated("adc-08-21-frac", &format!("{device}{scenario}"), &frac);
    assert!(log.iter().any(|l| l.contains("APB_SARADC_CLK_SEL")), "{log:#?}");

    /* SAR_CLK_DIV = 0 still faults. */
    let zero = format!("#define CARELESS\n{}", program.replace("(1u << 7)", "(0u << 7)"));
    let (_, log, _) = simulated("adc-08-21-zero", &format!("{device}{scenario}"), &zero);
    assert!(log.iter().any(|l| l.contains("APB_SARADC_SAR_CLK_DIV")), "{log:#?}");
}

/// 08-22: Direct-boot ESP32-C3 mask ROM enters flash at 0x42000008 with mstatus.MIE = 1 and
/// INTERRUPT_CORE0_CPU_INT_THRESH_REG = 1 (observed on Espressif's emulator running
/// ESP-ROM:esp32c3-api1-20210207). Firmware such as esp-hal relies on that handoff state to take
/// vectored interrupts without rewriting MIE or THRESH.
#[test]
fn direct_boot_rom_handoff_enables_interrupts_like_emulator() {
    let dir = fake::own_file("handoff-08-22");
    std::fs::create_dir_all(&dir).unwrap();
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    std::fs::write(
        path("handoff.ld"),
        "ENTRY(_start)\nSECTIONS {\n  . = 0x42000000;\n  .text : { KEEP(*(.text.entry)) *(.text*) *(.rodata*) }\n}\n",
    )
    .unwrap();
    std::fs::write(
        path("handoff.S"),
        r#"
.section .text.entry, "ax"
.option norvc
.global _start
.word 0xaedb041d
.word 0xaedb041d
_start:
    csrr s0, mstatus
    li t0, 0x600c2194
    lw s1, 0(t0)
    li sp, 0x3fcc0000
    li s2, 0x60000000
    /* Configure vectored mtvec, map SYSTIMER_TARGET0 (src 37) -> CPU IRQ 17, priority 1, enable IRQ 17,
     * without touching mstatus.MIE or CPU_INT_THRESH_REG. */
    la t0, _vectors
    ori t0, t0, 1
    csrw mtvec, t0
    li t0, 0x600c2000
    li t1, 17
    sw t1, (37 * 4)(t0)
    li t1, 1
    sw t1, (0x114 + 17 * 4)(t0)
    li t1, (1 << 17)
    sw t1, 0x104(t0)
    /* Enable SYSTIMER clock (bit 29 of SYSTEM_PERIP_CLK_EN0_REG) and arm TARGET0 for +32000 ticks (2 ms) */
    li t0, 0x600c0010
    lw t1, 0(t0)
    li t2, (1 << 29)
    or t1, t1, t2
    sw t1, 0(t0)
    li t0, 0x60023000
    li t1, 0xC0000000
    sw t1, 0x00(t0)
    sw zero, 0x0c(t0)
    sw zero, 0x10(t0)
    li t1, 1
    sw t1, 0x5c(t0)
    sw t1, 0x6c(t0)
    sw zero, 0x34(t0)
    sw zero, 0x1c(t0)
    li t1, 32000
    sw t1, 0x20(t0)
    li t1, 1
    sw t1, 0x50(t0)
    li t1, 0xC1000000
    sw t1, 0x00(t0)
    li t1, 1
    sw t1, 0x64(t0)
    li s3, 0
wait_irq:
    beqz s3, wait_irq
    andi t0, s0, 8
    beqz t0, done
    li t0, 1
    bne s1, t0, done
    la a0, msg_ok
puts:
    lbu t0, 0(a0)
    beqz t0, done
    sw t0, 0(s2)
    addi a0, a0, 1
    j puts
done:
    j done
irq_handler:
    li t0, 0x60023000
    li t1, 1
    sw t1, 0x6c(t0)
    li s3, 1
    mret
msg_ok: .asciz "MIE=1 THRESH=1 IRQ_OK\r\n"
.balign 256
_vectors:
    j done
    .rept 16
    j done
    .endr
    j irq_handler
    .rept 14
    j done
    .endr
"#,
    )
    .unwrap();
    let flags = "--target=riscv32-unknown-none-elf -march=rv32imc_zicsr -mabi=ilp32 -nostdlib -fuse-ld=lld -Wl,--oformat=binary -T";
    let args: Vec<&str> = flags.split(' ').collect();
    cpu::run(&cpu::clang(), &[&args[..], &[&path("handoff.ld"), &path("handoff.S"), "-o", &path("handoff.bin")]].concat());
    let image = std::fs::read(dir.join("handoff.bin")).unwrap();

    let board = include_str!("esp32c3/alone.nhl").replace("expect term \"done\"", "expect term \"MIE=1 THRESH=1 IRQ_OK\"");
    let mut p = fake::project(&board);
    p.root = dir.clone();
    p.manifest.device.firmware = vec!["handoff.bin".into()];
    let d = fake::compile(&p);
    let built = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    let sc = fake::scenario(&d, "talks");
    let report = run_scenario(&mut fake::start(&built, &d, sc), &d, sc, &RunOptions::default()).unwrap();
    let ours = &report.nodes[0].consoles["term"];
    assert!(report.passed, "{ours}\n{:#?}\n{:#?}", report.checks, fake::log(&report.nodes[0]));
    assert!(ours.contains("MIE=1 THRESH=1 IRQ_OK\r\n"), "{ours}");

    if Path::new(EMULATOR).exists() {
        let flash = fake::own_file("handoff.flash");
        std::fs::write(&flash, flash_of(&image)).unwrap();
        let theirs = emulated(&flash, |said| said.contains("MIE=1 THRESH=1 IRQ_OK\r\n"));
        assert!(theirs.contains("MIE=1 THRESH=1 IRQ_OK\r\n"), "{theirs}");
    }
}
