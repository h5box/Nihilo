//! The ESP32-C3 against Espressif's own emulator, which runs the true ROM: the same image says the
//! same on both. What the emulator lacks - the watchdog of the RTC, levels at pins, the time that a
//! byte takes, USB - is held against the manual by the scenarios of the two devices beside the package.

mod fake;

use nihilo_ir::Fidelity;
use nihilo_native::{RunOptions, Session, SessionOptions, run_scenario};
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

/// The general timers count, stop, turn and report as in the emulator. With what they start, a divider of 1 and alarms beyond half
/// of the range are held against the manual (TRM 11.2.1, tables 11.2-1 and 11.2-2, register 11.1): the first two are otherwise in the
/// emulator.
#[test]
fn counts_with_its_general_timers() {
    let device = include_str!("esp32c3/alone.nhl");
    let program = include_str!("esp32c3/timers.c");
    let (ours, log, image) = simulated("timers", device, program);
    let wrong = |said: &str| said.lines().filter(|l| l.contains(" is ") && !l.ends_with(" right")).map(String::from).collect::<Vec<_>>();
    assert!(ours.contains("done\r\n") && wrong(&ours).is_empty(), "{ours}\n{log:#?}");
    let (more, log, _) = simulated("timer-tables", device, &format!("#define TABLES\n{program}"));
    assert!(more.contains("tables\r\n") && wrong(&more).is_empty(), "{more}\n{log:#?}");
    let (_, log, _) = simulated("timer-divider", device, &format!("#define CARELESS\n{program}"));
    assert!(log.iter().any(|l| l.contains("divider of the timer in group 0")), "{log:#?}");
    if !Path::new(EMULATOR).exists() {
        eprintln!("skipped: {EMULATOR} is not installed");
        return;
    }
    let flash = fake::own_file("timers.bin");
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
    asked_at(program, scenario, Fidelity::Fast)
}

fn asked_at(program: &str, scenario: &str, fidelity: Fidelity) -> String {
    let text = std::fs::read_to_string(truth().join(program).join("main.c")).unwrap();
    asked_as(program, scenario, fidelity, &text).0
}

/// With another text, and what the log has.
fn asked_as(program: &str, scenario: &str, fidelity: Fidelity, text: &str) -> (String, Vec<String>) {
    let from = truth().join(program);
    let mut p = fake::project(&std::fs::read_to_string(from.join("main.nhl")).unwrap());
    p.root = fake::own_file(&format!("{program}-{scenario}-{fidelity:?}-{}", text.len()));
    std::fs::create_dir_all(&p.root).unwrap();
    std::fs::write(p.root.join("main.c"), text).unwrap();
    p.manifest.device.firmware = vec!["main.c".into()];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    let sc = fake::scenario(&d, scenario);
    let mut session = Session::start(&image, &d, &SessionOptions { fidelity, ..fake::options(sc) }).unwrap();
    let report = run_scenario(&mut session, &d, sc, &RunOptions::default()).unwrap();
    let node = &report.nodes[0];
    (node.consoles["pc"].replace('\r', ""), node.log.iter().map(|l| l.text.clone()).collect())
}

fn truth() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/truth")
}

fn recorded(name: &str) -> String {
    std::fs::read_to_string(truth().join("records").join(name)).unwrap().replace('\r', "")
}

/// In half duplex the receiver comes on when an answer may have begun already. Up to half a start bit is not too late;
/// behind that it takes the rest for something else, or hears nothing of 0xff.
#[test]
fn a_receiver_that_comes_on_late_hears_what_a_real_chip_hears() {
    /* The numbers of the lines that begin with `name`, in the order in which they are said */
    let of = |text: &str, name: &str, also: [&str; 3]| -> Vec<[i32; 4]> {
        let text = text.replace('|', " ");
        let words: Vec<&str> = text.split_whitespace().collect();
        let at = |i: usize| words[i + 1].parse().unwrap();
        let starts = (0..words.len()).filter(|&i| words[i] == name);
        let row = |i: usize| also.map(|name| at((i..).find(|&k| words[k] == name).unwrap()));
        starts.map(|i| (row(i), at(i))).map(|([a, b, c], first)| [first, a, b, c]).collect()
    };
    let chip = recorded("fifth-revision-0.4.txt");
    /* The program sees the start bit at its own pin, and so bit by bit. */
    let ours = asked_at("fifth", "late", Fidelity::Exact);
    let [chip_late, late] = [&chip, &ours].map(|t| of(t, "late_cycles", ["right_of_40", "wrong", "none"]));
    assert_eq!((chip_late.len(), late.len()), (50, 50), "{ours}");
    for (rate, is, was) in [(1_000_000, &late[..25], &chip_late[..25]), (115_200, &late[25..], &chip_late[25..])] {
        let heard = was.iter().filter(|r| r[1] == 40).map(|r| r[0]).max().unwrap();
        let lost = was.iter().filter(|r| r[1] == 0).map(|r| r[0]).min().unwrap();
        assert!(heard < lost, "{chip}");
        for [late, rest @ ..] in is {
            let chip = if *late <= heard { [40, 0, 0] } else { [0, 32, 8] };
            assert!(*rest == chip || (heard < *late && *late < lost), "{rate} Bd, {late} cycles late: {rest:?}, not {chip:?}");
        }
    }
    let [was, is] = [&chip, &asked("fifth", "quick")].map(|t| of(t, "gap_cycles", ["right_of_40", "in_part", "nothing"]));
    assert!(was.len() > 30);
    assert_eq!(is, was);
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

/// What the ROM leaves to a program, and what the system timer, the calibration and the converter do as Espressif's own
/// software sets them: `examples/truth/handover`, which a real chip answered after three kinds of reset.
#[test]
fn hands_over_and_is_set_as_a_real_chip() {
    let chip = ["port", "watchdog", "button"].map(|after| recorded(&format!("handover-{after}-revision-0.4.txt"))).concat();
    let ours = asked("handover", "handover");
    // The first round is read from the middle, and in the last one the end may be missing.
    let round = |text: &str| {
        let whole = &text[..text.rfind("\ndone").expect("the end of a round")];
        whole[whole.rfind("\nfirst mstatus").expect("its beginning")..].to_string()
    };
    let ours = round(&ours);
    let last = |text: &str, name: &str| {
        let line = text.lines().rfind(|l| l.starts_with(name)).unwrap_or_else(|| panic!("no {name} in {text}"));
        u32::from_str_radix(line.rsplit(' ').next().unwrap(), 16).unwrap()
    };
    // Interrupts are on. The model knows neither user mode nor its interrupts.
    assert_eq!((last(&chip, "first mstatus") & 8, last(&ours, "first mstatus") & 8), (8, 8));
    for name in ["first mtvec", "interrupts 600c2054", "interrupts 600c2128", "interrupts 600c2194"] {
        assert_eq!(last(&ours, name), last(&chip, name), "{name}");
    }

    // When the target reports, in cycles; each case as it was in one of the rounds.
    let moments = |text: &str| -> Vec<(String, Vec<i64>)> {
        let lines = text.lines().filter_map(|l| l.strip_prefix("systimer ")).filter(|l| l.starts_with(|c: char| c.is_ascii_lowercase()));
        let read = |l: &str| Some((l.split_once(' ')?.0.to_string(), l.split(' ').skip(1).map(|n| n.parse().unwrap()).collect()));
        lines.filter(|l| !l.starts_with("the_rest")).filter_map(read).collect()
    };
    let (was, is) = (moments(&chip), moments(&ours));
    assert_eq!(is.len(), 13, "{ours}");
    for (name, at) in &is {
        let same = |w: &Vec<i64>| w.len() == at.len() && w.iter().zip(at).all(|(w, a)| (w - a).abs() < 60);
        assert!(was.iter().any(|(n, w)| n == name && same(w)), "{name}: {at:?}, and {was:?} on the chip");
    }

    // What the three registers become. The clocks that are measured are not those of that chip to a fifth.
    let steps = |text: &str| -> Vec<(String, f64, [u32; 3])> {
        let mut out: Vec<(String, f64, [u32; 3])> = Vec::new();
        for l in text.lines().filter(|l| l.starts_with("calibration ")) {
            let w: Vec<&str> = l.split(' ').collect();
            let r = [3, 4, 5].map(|i| u32::from_str_radix(w[i], 16).unwrap());
            // The result may be there one look before the bit that says so.
            if out.last().is_some_and(|o| o.0 == w[1] && [o.2[0], o.2[2]] == [r[0], r[2]]) {
                continue;
            }
            out.push((w[1].into(), w[2].parse().unwrap(), r));
        }
        out.retain(|(name, ..)| name != "as_found" && name != "cycling");
        out
    };
    let (was, is) = (steps(&round(&chip)), steps(&ours));
    assert_eq!(was.len(), is.len(), "{ours}");
    for (is, was) in is.iter().zip(&was) {
        assert_eq!((&is.0, is.2[0], is.2[2]), (&was.0, was.2[0], was.2[2]), "{ours}");
        let near = |a: f64, b: f64| (a - b).abs() <= 0.2 * b + 70.0;
        assert!(near(is.1, was.1) && near((is.2[1] >> 7).into(), (was.2[1] >> 7).into()) && is.2[1] & 1 == was.2[1] & 1, "{is:?} {was:?}");
    }
    // Between its measurements it says for a moment that one is ready.
    let ready = |text: &str| text.lines().any(|l| l.starts_with("calibration cycling ") && l.contains(" 00019000 "));
    assert!(ready(&chip) && ready(&ours));

    // Cycles of a conversion with each divider: the least of 20, of which some take up to 150 more there.
    let least = |text: &str| -> Vec<(String, f64)> {
        let lines = text.lines().filter_map(|l| l.strip_prefix("adc ")?.split_once(" : "));
        lines.filter_map(|(set, n)| Some((set.to_string(), n.split(' ').next()?.parse().ok()?))).collect()
    };
    let mut compared = 0;
    for ((set, was), (_, is)) in least(&round(&chip)).iter().zip(&least(&ours)).filter(|((s, _), _)| s.split(' ').nth(1) == Some("2")) {
        // With faster clocks the program itself takes a part of it, and up to a sixth is missing.
        let off = if set.split(' ').nth(2) == Some("15") { 0.02 } else { 0.17 };
        assert!((is / was - 1.0).abs() < off, "{set}: {is}, and {was} on the chip");
        compared += 1;
    }
    assert_eq!(compared, 26);
}

/// Whoever links with ESP-IDF's esp32c3.rom.ld is told which function is missing.
#[test]
fn a_call_of_the_rom_is_named() {
    for (at, wanted) in [
        ("0x400000f4", "tinfl_decompress() of the ROM, at 0x400000f4, is not modelled: call a function of your own instead"),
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

/// What the model does instead of the functions of the ROM: the emulator has the true ROM.
#[test]
fn the_functions_of_the_rom_are_as_in_the_emulator() {
    for part in ["PRINTS", "STRINGS", "SUMS"] {
        let program = format!("#define {part}\n{}", include_str!("../../../examples/truth/rom/main.c"));
        let (ours, log, image) = simulated(&format!("rom-{part}"), include_str!("esp32c3/alone.nhl"), &program);
        assert!(!log.iter().any(|l| l.contains("ROM")), "{part}: {log:#?}");
        if !Path::new(EMULATOR).exists() {
            eprintln!("skipped: {EMULATOR} is not installed");
            return;
        }
        let flash = fake::own_file(&format!("{part}.bin"));
        std::fs::write(&flash, flash_of(&image)).unwrap();
        let true_rom = emulated(&flash, |said| said.contains("done\r\n"));
        // Both begin anew after a pause.
        let once = |said: &str| said.split_inclusive("done\r\n").next().unwrap().to_string();
        assert_eq!(once(&comparable(&ours)), once(&true_rom), "{part}");
    }
}

/// What the loader and the drivers of ESP-IDF take from the ROM.
#[test]
fn what_esp_idf_calls_in_the_rom_is_as_in_the_emulator() {
    // The emulator holds none of these registers. By their descriptions in the manual (TRM registers 5.16, 5.17, 5.21, 8.56 and 8.59): bit 6 of an input passes the
    // matrix, bit 5 turns it, below is the pad; bits 8 and 10 of an output turn the signal and its enable, 0x80 is the plain pin.
    const PINS: [(&str, &str); 11] = [
        ("400005a0(4, 3f, 0, 0)", " 60004250: 0 -> 44"),
        ("400005a0(5, 40, 1, 0)", " 60004254: 0 -> 65"),
        ("400005a0(1e, 41, 0, 0)", " 60004258: 0 -> 5e"),
        ("400005a4(4, 3f, 0, 0)", " 60004020: 0 -> 10 60004564: 80 -> 3f"),
        ("400005a4(5, 40, 1, 1)", " 60004020: 10 -> 30 60004568: 80 -> 540"),
        ("400005a4(4, 80, 0, 0)", " 60004564: 3f -> 80"),
        ("400005cc(e, 0, 0, 0)", " 6000903c: 1800 -> 1000"),
        ("400005cc(e, 3, 0, 0)", " 6000903c: 1000 -> 1c00"),
        ("400005e0(1f, f, 0, 0)", " 600c2190: 0 -> f"),
        ("400005f0(9, 1, 0, 0)", " 600c2108: 0 -> 200"),
        ("400005f0(9, 0, 0, 0)", " 600c2108: 200 -> 0"),
    ];
    let (ours, _, image) = simulated("rom-calls", include_str!("esp32c3/alone.nhl"), include_str!("esp32c3/rom_calls.c"));
    for (call, does) in PINS {
        assert!(ours.contains(&format!("{call}{does}\r\n")), "{call}: {ours}");
    }
    if !Path::new(EMULATOR).exists() {
        eprintln!("skipped: {EMULATOR} is not installed");
        return;
    }
    let flash = fake::own_file("rom-calls.flash");
    std::fs::write(&flash, flash_of(&image)).unwrap();
    let theirs = emulated(&flash, |said| said.contains("done\r\n"));
    let without = |said: &str| said.lines().filter(|l| !PINS.iter().any(|(call, _)| l.starts_with(call))).collect::<Vec<_>>().join("\n");
    assert_eq!(without(&comparable(&ours)), without(&theirs));
}

/// Translated code runs only where its page is shown. The emulator is no judge of that: it goes on with what it has translated once.
#[test]
fn the_table_of_pages_decides_what_runs() {
    let (ours, _, _) = simulated("pages", include_str!("esp32c3/alone.nhl"), include_str!("esp32c3/pages.c"));
    let lines: Vec<&str> = ours.lines().skip_while(|l| !l.starts_with("at first")).collect();
    let wanted = [
        "at first: 21 49",
        "the first one twice: 21 49, spare 21",
        "the second one twice: 21 49, spare 49",
        "nothing but the second: 49 49, spare 49",
        "no spare: 21 49",
        "as at first: 21 49",
        "done",
    ];
    assert_eq!(lines, wanted);
}

/// How the true ROM opens the analog registers, and that it unlocks the flash.
#[test]
fn the_analog_registers_open_as_in_the_emulator() {
    let device = include_str!("esp32c3/alone.nhl");
    let program = format!("#define ANALOG\n{}", include_str!("esp32c3/others.c"));
    let (ours, log, image) = simulated("analog", device, &program);
    assert!(!log.iter().any(|l| l.contains("ROM")), "{log:#?}");
    if !Path::new(EMULATOR).exists() {
        eprintln!("skipped: {EMULATOR} is not installed");
        return;
    }
    let flash = fake::own_file("analog.bin");
    std::fs::write(&flash, flash_of(&image)).unwrap();
    assert_eq!(comparable(&ours), emulated(&flash, |said| said.contains("done\r\n")));
}

/// What ESP-IDF and esp-hal do at their start is no fault.
#[test]
fn programs_of_others_begin() {
    let (said, log, _) = simulated("others", include_str!("esp32c3/alone.nhl"), include_str!("esp32c3/others.c"));
    let wanted = [
        "cd 9 cd\r\n",
        "cd 9 cd\r\n",
        "address 0 5e005300\r\n",
        "revision 0.4, package 0, flash 1\r\n",
        "checks 0\r\n",
        "supplies 0 80\r\n",
        "guards 200000c2 8b00 ff379c4\r\n",
        "timer 60002200, wakes 0\r\n",
        "unlock 0 after 10 ms\r\n",
        "done\r\n",
    ];
    assert!(said.ends_with(&wanted.concat()), "{said}\n{log:#?}");
    // No access is compared with these, and somebody has to say so.
    assert!(log.iter().any(|l| l.contains("protects memory (PMP)")) && log.iter().any(|l| l.contains("sets a trigger")), "{log:#?}");
}

/// All that examples/truth/rom says there, over USB, and what each call took.
#[test]
fn the_functions_of_the_rom_are_as_in_a_real_chip() {
    let from = |text: &str| -> Vec<String> {
        // The second time: a computer may have missed the first.
        let once = text.split("begin\n").nth(2).unwrap().split_inclusive("done\n").next().unwrap();
        once.lines().filter(|l| !l.starts_with("reset ")).map(String::from).collect()
    };
    let (ours, chip) = (from(&asked("rom", "rom")), from(&recorded("rom-revision-0.4.txt")));
    assert!(chip.len() > 200);
    assert_eq!(ours.len(), chip.len(), "{ours:#?}");
    for (ours, chip) in ours.iter().zip(&chip) {
        let cycles = |l: &str| l.strip_prefix("cycles-")?.split_once(' ')?.1.parse::<i32>().ok();
        match (cycles(ours), cycles(chip)) {
            (Some(is), Some(was)) => assert!((is - was).abs() <= 2, "{ours}, and {chip} there"),
            _ => assert_eq!(ours, chip),
        }
    }
}

/// The first image that ran on the chip had the place for `memset()` 8 bytes behind a multiple of 16, and took longer.
#[test]
fn the_rom_sets_memory_slower_beside_a_multiple_of_16() {
    let program = include_str!("../../../examples/truth/rom/main.c");
    let place = "static uint32_t from[260], to[260];";
    assert!(program.contains(place));
    let beside = "static uint32_t from[260], room[262] __attribute__((aligned(16)));\nuint32_t *const to = room + 2;";
    let (said, _) = asked_as("rom", "rom", Fidelity::Fast, &program.replace(place, beside));
    let took = |name: &str| said.rsplit(name).next().unwrap().split_whitespace().next().unwrap().parse::<i32>().unwrap();
    for (name, was) in [("cycles-memset-16 ", 63), ("cycles-memset-1024 ", 583)] {
        assert!((took(name) - was).abs() <= 2, "{name}{}, and {was} there", took(name));
    }
}

/// While the ROM waits for a computer to fetch something it goes through a pointer at the end of the RAM.
#[test]
fn a_stack_over_the_variables_of_the_rom_is_told() {
    let program = include_str!("../../../examples/truth/rom/main.c");
    let (said, log) = asked_as("rom", "rom", Fidelity::Fast, &format!("#define STACK_AT_THE_END\n{program}"));
    assert!(log.iter().any(|l| l.contains("0x3fcdfffc, where the program has written 0x00000000")), "{log:#?}");
    assert!(!said.contains("done"), "{said}");
}

/// A text that waits for the port, copying and a delay go on where an interrupt left them that calls the ROM as well.
#[test]
fn an_interrupt_may_call_the_rom_while_a_function_of_it_runs() {
    let (said, log, _) = simulated("interrupted", include_str!("esp32c3/alone.nhl"), include_str!("esp32c3/interrupted.c"));
    assert!(said.contains("delay right, beats right, wrong 0\r\n"), "{said}\n{log:#?}");
    assert!(said.matches("<7>").count() > 5, "{said}");
    let said = said.replace("<7>", "");
    for i in 0..40 {
        let line = format!("line {i:02} of a text that is longer than the buffer {:08x}\r\n", i * 0x11111);
        assert!(said.contains(&line), "{line}: {said}");
    }
}

/// The two examples of https://github.com/espressif/esp32c3-direct-boot-example, which know nothing of us, built as their
/// README says by tools/esp-direct.sh.
#[test]
fn direct_boot_examples_of_espressif_run_as_they_are() {
    let dir = Path::new("/opt/nihilo-esp-direct");
    if !dir.exists() {
        eprintln!("skipped: the examples of Espressif are not installed, see tools/esp-direct.sh");
        return;
    }
    for name in ["hello_world", "blink"] {
        let image = std::fs::read(dir.join(format!("{name}.bin"))).unwrap();
        let mut p =
            fake::project(&include_str!("esp32c3/alone.nhl").replace("expect term \"done\"", "expect term \"SPI_FAST_FLASH_BOOT\""));
        p.root = fake::own_file(name);
        std::fs::create_dir_all(&p.root).unwrap();
        std::fs::write(p.root.join("theirs.bin"), &image).unwrap();
        p.manifest.device.firmware = vec!["theirs.bin".into()];
        let d = fake::compile(&p);
        let built = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
        let sc = fake::scenario(&d, "talks");
        let report = run_scenario(&mut fake::start(&built, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        let ours = comparable(&report.nodes[0].consoles["term"]);
        assert!(report.passed, "{name}: {ours} {:#?}", report.nodes[0].log);
        // Neither feeds the super watchdog, which the emulator does not have.
        let ours = ours.split("ESP-ROM:").nth(1).unwrap();
        assert_eq!(ours.matches("Hello, world!\n").count() >= 9, name == "hello_world", "{ours}");
        if Path::new(EMULATOR).exists() {
            let flash = fake::own_file(&format!("{name}.flash"));
            std::fs::write(&flash, flash_of(&image)).unwrap();
            let long = ours.len() + "ESP-ROM:".len();
            let theirs = emulated(&flash, |said| said.len() >= long);
            assert!(theirs.contains(ours), "{name}: {ours}\n{theirs}");
        }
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

/// What a program of ESP-IDF says until it runs for a second, without what differs for good reasons: the moments, how long a chip
/// takes to say so, the revision and the flash, which the emulator does not tell from the settings of its controller.
fn greeting(said: &str) -> String {
    let begins = said.find("ESP-ROM:").unwrap_or(0);
    let lines = said[begins..].lines().filter(|l| !["revision", "Chip rev:", "SPI Mode"].iter().any(|w| l.contains(w)));
    let line = |l: &str| match l.split_once(") ") {
        Some((when, what)) if when[1..].starts_with(" (") => format!("{} {what}\n", &when[..1]),
        _ => format!("{l}\n"),
    };
    comparable(&lines.map(line).collect::<String>())
}

/// Examples of ESP-IDF, built without a change by tools/esp-idf.sh: behind the ROM come its loader, its start and FreeRTOS. What they
/// say is as in the emulator, which runs the true ROM but knows neither the unit that sends to the lamp (RMT) nor a peer at UART1.
#[test]
fn examples_of_esp_idf_run_as_they_are() {
    let dir = Path::new("/opt/nihilo-esp-idf");
    if !dir.exists() {
        eprintln!("skipped: the examples of ESP-IDF are not installed, see tools/esp-idf.sh");
        return;
    }
    for (name, last) in [("hello_world", "Restarting in 10 seconds..."), ("blink", "addressable LED!"), ("uart_echo", "Returned from")] {
        let image = std::fs::read(dir.join(format!("{name}.bin"))).unwrap();
        let mut p = fake::project(include_str!("esp32c3/idf.nhl"));
        p.root = fake::own_file(&format!("idf-{name}"));
        std::fs::create_dir_all(&p.root).unwrap();
        std::fs::write(p.root.join("theirs.bin"), &image).unwrap();
        p.manifest.device.firmware = vec!["theirs.bin".into()];
        let d = fake::compile(&p);
        let built = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
        let sc = fake::scenario(&d, name);
        let report = run_scenario(&mut fake::start(&built, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        let ours = &report.nodes[0].consoles["term"];
        assert!(report.passed, "{name}: {ours} {:#?} {:#?}", report.checks, fake::log(&report.nodes[0]));
        if Path::new(EMULATOR).exists() {
            let flash = fake::own_file(&format!("idf-{name}.flash"));
            std::fs::write(&flash, flash_of(&image)).unwrap();
            let theirs = emulated(&flash, |said| said.contains(last));
            let until = |said: &str| greeting(said).split_inclusive(last).next().unwrap().to_string();
            assert_eq!(until(ours), until(&theirs), "{name}");
        }
    }
}
