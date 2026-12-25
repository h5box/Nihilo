//! `nihilo replay` against devices of which it does not know what is wrong with them. Each one is
//! built from another source, runs the same firmware and tells its story only by its black box.

mod cli;

use cli::Dir;
use serde_json::Value;
use std::path::Path;
use std::process::Command;

const DEVICE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry/firmware/black-box/test");

/// The lower half of the divider with half its resistance. The firmware takes `rbot` from the design,
/// so a second one beside it is the only way to hide that from it.
const HALF: (&str, &str) = ("mcu.adc(vsense) -- cs", "mcu.adc(vsense) -- rx: Res(47k) -- GND\n    mcu.adc(vsense) -- cs");

/// What happens to every device: three presses, and the air gets warmer.
const DAY: &str = r#"
scenario day for 5s {
    ambient 31C
    at 700ms press sw for 130ms
    at 1300ms set env.temperature 33C
    at 2100ms press sw for 90ms
    at 2700ms press sw for 200ms
    at 4s send term "box\n"
    expect term "@end" by 5s
}
"#;

fn run(dir: &Path, args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(dir).arg("--json").args(args).output().unwrap();
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{args:?}: {e}: {}", String::from_utf8_lossy(&out.stderr)))
}

/// What the terminal of a device showed in a scenario.
fn shown(dir: &Path, scenario: &str) -> String {
    let v = run(dir, &["sim", scenario]);
    std::fs::read_to_string(dir.join("build/sim").join(scenario).join("term.txt")).unwrap_or_else(|e| panic!("{e}: {v:#}"))
}

fn device(name: &str, changes: &[(&str, &str)]) -> Dir {
    let dir = Dir::new(name);
    for file in ["nihilo.toml", "main.c", "main.nhl"] {
        std::fs::copy(Path::new(DEVICE).join(file), dir.0.join(file)).unwrap();
    }
    let source = std::fs::read_to_string(dir.0.join("main.nhl")).unwrap();
    let mut source = source[..source.find("scenario").unwrap()].to_string() + DAY;
    for (old, new) in changes {
        assert_eq!(source.matches(old).count(), 1, "{old}");
        source = source.replace(old, new);
    }
    std::fs::write(dir.0.join("main.nhl"), source).unwrap();
    dir
}

/// What a device with these differences writes, played to one without.
fn replayed(name: &str, changes: &[(&str, &str)]) -> Value {
    let real = device(&format!("replay-real-{name}"), changes);
    let record = shown(&real.0, "day");
    let good = device(&format!("replay-good-{name}"), &[]);
    std::fs::write(good.0.join("it.box"), record).unwrap();
    run(&good.0, &["replay", "it.box"])
}

fn codes(v: &Value) -> Vec<&str> {
    v["diagnostics"].as_array().unwrap().iter().filter_map(|d| d["code"].as_str()).collect()
}

/// Names and values of what explains the difference.
fn explained(v: &Value) -> Vec<(String, String)> {
    let all = v["result"]["records"][0]["explanations"].as_array().unwrap_or_else(|| panic!("{v:#}"));
    all.iter().map(|e| (e["name"].as_str().unwrap().into(), e["value"].as_str().unwrap().into())).collect()
}

fn has(v: &Value, name: &str, from: f64, to: f64) -> bool {
    explained(v).iter().any(|(n, value)| n == name && (from..=to).contains(&nihilo_ir::Quantity::parse(value).unwrap().value))
}

#[test]
fn a_sound_device_does_the_same() {
    let v = replayed("sound", &[]);
    assert_eq!((v["ok"].as_bool(), codes(&v).len()), (Some(true), 0), "{v:#}");
    assert_eq!(v["result"]["records"][0]["difference"], Value::Null);
}

#[test]
fn a_thin_cable() {
    let two = "feed.P1 -- wa: Res(4.7ohm) -- VIN\n    feed.P1 -- wb: Res(4.7ohm) -- VIN";
    let v = replayed("cable", &[("feed.P1 -- VIN", two)]);
    assert_eq!(codes(&v), ["H025"], "{v:#}");
    // It shows when the heater is switched on, by the first press.
    let at = v["result"]["records"][0]["difference"]["at"].as_f64().unwrap();
    assert!((0.7..0.75).contains(&at), "{at}");
    assert!(has(&v, "resistance of the cable from `main`", 2.0, 2.7), "{v:#}");
    assert_eq!(explained(&v).len(), 1, "{v:#}");
    assert_eq!(v["result"]["records"][0]["differ"], serde_json::json!(["supply"]));
}

#[test]
fn a_resistor_from_the_wrong_reel() {
    let v = replayed("reel", &[HALF]);
    assert_eq!(codes(&v), ["H025"], "{v:#}");
    // Only the ratio of the divider can be seen.
    assert!(has(&v, "resistance of `rbot`", 23e3, 25e3), "{v:#}");
    assert!(has(&v, "resistance of `rtop`", 188e3, 212e3), "{v:#}");
}

#[test]
fn a_weak_supply() {
    let v = replayed("weak", &[("ambient 31C", "ambient 31C\n    set main.volts 4.3V")]);
    assert_eq!(codes(&v), ["H025"], "{v:#}");
    assert!(has(&v, "voltage of the supply `main`", 4.2, 4.4), "{v:#}");
}

#[test]
fn a_capacitor_that_is_too_large() {
    let v = replayed("slow", &[("cs: Cap(100nF)", "cs: Cap(10uF)")]);
    // Its long rise fills the box, so that the beginning is lost.
    assert_eq!(codes(&v), ["H027", "H025"], "{v:#}");
    assert!(has(&v, "capacitance of `cs`", 7e-6, 13e-6), "{v:#}");
    assert_eq!(explained(&v).len(), 1, "{v:#}");
}

#[test]
fn another_piece_of_the_same_design_is_no_fault() {
    let v = replayed("piece", &[("ambient 31C", "ambient 31C\n    set main.volts 4.9V")]);
    assert_eq!((v["ok"].as_bool(), codes(&v)), (Some(true), vec!["H026"]), "{v:#}");
    let said = &v["result"]["records"][0]["difference"]["deviations"];
    assert!(said.as_array().is_some_and(|d| (1..=3).contains(&d.len())), "{v:#}");
}

#[test]
fn what_cannot_be_played_is_refused() {
    let good = device("replay-refused", &[]);
    let v = run(&good.0, &["replay"]);
    assert_eq!(codes(&v), ["H021"], "{v:#}");
    std::fs::write(good.0.join("it.box"), "hello\n").unwrap();
    assert_eq!(codes(&run(&good.0, &["replay", "it.box"])), ["H021"]);
    // The box of another firmware, whose first input nobody has here.
    let record = shown(&good.0, "day");
    let sealed = |text: String| {
        let body = &text[..text.rfind("@end").unwrap() + 4];
        let crc = body
            .bytes()
            .filter(|b| !matches!(b, b'\r' | b'\n'))
            .fold(!0u32, |c, b| (0..8).fold(c ^ u32::from(b), |c, _| if c & 1 == 1 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }));
        format!("{body} {}\n", !crc)
    };
    std::fs::write(good.0.join("it.box"), sealed(record.clone())).unwrap();
    assert_eq!(codes(&run(&good.0, &["replay", "it.box"])), [""; 0]);
    for (old, new, code) in [("sw.pressed", "sw.presed", "H022"), (" term ", " trem ", "H022"), (" supply ", " volts ", "H023")] {
        std::fs::write(good.0.join("it.box"), sealed(record.replacen(old, new, 1))).unwrap();
        assert_eq!(codes(&run(&good.0, &["replay", "it.box"])), [code], "{new}");
    }
    std::fs::write(good.0.join("it.box"), record.replacen("@start 0 0", "@start 0 1", 1)).unwrap();
    assert_eq!(codes(&run(&good.0, &["replay", "it.box"])), ["H021"]);
}

#[test]
fn a_record_stays_as_a_test() {
    let dir = device("replay-kept", &[]);
    std::fs::write(dir.0.join("day-1.txt"), shown(&dir.0, "day")).unwrap();
    assert_eq!(run(&dir.0, &["replay", "day-1.txt", "--keep"])["ok"], true);
    assert_eq!(run(&dir.0, &["replay"])["ok"], true);
    // Somebody changes the board.
    let source = std::fs::read_to_string(dir.0.join("main.nhl")).unwrap();
    std::fs::write(dir.0.join("main.nhl"), source.replace(HALF.0, HALF.1)).unwrap();
    assert_eq!(codes(&run(&dir.0, &["replay"])), ["H025"]);
    // The scenario can be played like any other.
    let steps = std::fs::read_to_string(dir.0.join("build/replay/day-1.nhl")).unwrap();
    std::fs::write(dir.0.join("main.nhl"), source + &steps).unwrap();
    assert!(shown(&dir.0, "field-day-1").contains("\n@end "));
}

// C040 in what is told of it: the maker no longer recommends its module for new designs.
const CHIP: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/truth/box");

#[test]
fn a_watchdog_is_in_the_record() {
    let dir = Dir::new("replay-chip");
    for file in ["nihilo.toml", "main.nhl"] {
        std::fs::copy(Path::new(CHIP).join(file), dir.0.join(file)).unwrap();
    }
    // Whether it hangs is a number in the flash, so that the better program has the same code at the same place: moved,
    // it would take another time, and that is a difference, too.
    const HANGS: &str = "static const volatile int hangs = 1;\n";
    let source = std::fs::read_to_string(Path::new(CHIP).join("main.c")).unwrap();
    let (before, after) = source.split_once("\n\n").unwrap();
    let source = format!("{before}\n{HANGS}\n{after}");
    let forever = "for (;;)\n                __asm__ volatile(\"\");";
    assert_eq!(source.matches(forever).count(), 1);
    let source = source.replace(forever, "while (hangs)\n                __asm__ volatile(\"\");");
    std::fs::write(dir.0.join("main.c"), &source).unwrap();
    let v = run(&dir.0, &["sim", "day"]);
    let record = std::fs::read_to_string(dir.0.join("build/sim/day/pc.txt")).unwrap_or_else(|e| panic!("{e}: {v:#}"));
    std::fs::write(dir.0.join("it.box"), record).unwrap();
    let v = run(&dir.0, &["replay", "it.box"]);
    let r = &v["result"]["records"][0];
    assert_eq!((v["ok"].as_bool(), &r["difference"]), (Some(true), &Value::Null), "{v:#}");
    // The watchdog takes a second, of which the box knows nothing.
    assert!((8.9..9.1).contains(&r["seconds"].as_f64().unwrap()), "{r:#}");
    // Were the program a better one, it would not have hung.
    std::fs::write(dir.0.join("main.c"), source.replace("hangs = 1", "hangs = 0")).unwrap();
    let v = run(&dir.0, &["replay", "it.box"]);
    assert_eq!(codes(&v), ["C040", "H025"], "{v:#}");
    let what = v["result"]["records"][0]["difference"]["what"].as_str().unwrap();
    assert!(what.contains("the device started again, because its watchdog bit"), "{what}");
}

/// The device with the words of `CHIP`, a box in the flash with room for so many changes, and what it told after the
/// supply had been away.
fn kept_in_flash(name: &str, changes: usize) -> (Dir, String) {
    let dir = Dir::new(name);
    let read = |file: &str| std::fs::read_to_string(Path::new(CHIP).join(file)).unwrap();
    let words = r#"        } else if (is(word, "save")) {
            black_box copy;
            if (box_copy(&box, &copy, kept, sizeof kept))
                hal_store_write(kept, sizeof kept);
        } else if (is(word, "old")) {
            black_box old;
            if (hal_store_read(kept, sizeof kept) == HAL_OK && box_open(&old, kept, sizeof kept, SEEN, 7))
                box_print(&old, BOARD_NAME, "old", put, 0);
        } else if (is(word, "box")) {"#;
    let room = format!("static black_box box;\nstatic uint32_t kept[BOX_WORDS(7, {changes})];\n");
    let mut program = read("main.c");
    for (old, new) in [
        ("#include \"hal_usb.h\"\n", "#include \"hal_store.h\"\n#include \"hal_usb.h\"\n"),
        ("static black_box box;\n", &room),
        ("        } else if (is(word, \"box\")) {", words),
    ] {
        assert_eq!(program.matches(old).count(), 1, "{old}");
        program = program.replace(old, new);
    }
    let day = r#"scenario day for 7s {
    at 600ms send pc "pull\n"
    at 1200ms send pc "pull\n"
    at 1800ms send pc "pull\n"
    at 2500ms send pc "save\n"
    at 3s set source.volts 0V
    at 4s set source.volts 5V
    at 5500ms send pc "old\n"
}
"#;
    let source = read("main.nhl");
    std::fs::write(dir.0.join("nihilo.toml"), read("nihilo.toml")).unwrap();
    std::fs::write(dir.0.join("main.c"), program).unwrap();
    std::fs::write(dir.0.join("main.nhl"), source[..source.find("scenario").unwrap()].to_string() + day).unwrap();
    let v = run(&dir.0, &["sim", "day"]);
    let record = std::fs::read_to_string(dir.0.join("build/sim/day/pc.txt")).unwrap_or_else(|e| panic!("{e}: {v:#}"));
    std::fs::write(dir.0.join("it.box"), &record).unwrap();
    (dir, record)
}

#[test]
fn a_box_in_the_flash_outlasts_the_supply() {
    let (dir, record) = kept_in_flash("replay-flash", 40);
    assert!(record.contains("\n@start 0 0") && record.contains("\n@stopped "), "{record}");
    let v = run(&dir.0, &["replay", "it.box"]);
    let r = &v["result"]["records"][0];
    assert_eq!((v["ok"].as_bool(), &r["difference"]), (Some(true), &Value::Null), "{v:#}");
}

#[test]
fn what_was_forgotten_is_no_defect() {
    // `pull` has been said once, and the box does not know it any more.
    let (dir, record) = kept_in_flash("replay-forgotten", 12);
    assert!(record.contains("\n@from ") && !record.contains("\n@start "), "{record}");
    assert_eq!(codes(&run(&dir.0, &["replay", "it.box"])), ["C040", "H027", "H029"]);
}

#[test]
fn surroundings_come_from_a_scenario() {
    let weak = "ambient 31C\n    set main.volts 4.3V";
    let real = device("replay-like-real", &[("ambient 31C", weak)]);
    let record = shown(&real.0, "day");
    let bench = "scenario bench for 1s {\n    set main.volts 4.3V\n    ambient 31C\n}\n\nscenario day";
    let good = device("replay-like-good", &[("scenario day", bench)]);
    std::fs::write(good.0.join("it.box"), record).unwrap();
    assert_eq!(codes(&run(&good.0, &["replay", "it.box"])), ["H025"]);
    assert_eq!(codes(&run(&good.0, &["replay", "it.box", "--like", "bnech"])), ["E040"]);
    assert_eq!(run(&good.0, &["replay", "it.box", "--like", "bench", "--keep"])["ok"], true);
    // The kept record knows it.
    assert_eq!(run(&good.0, &["replay"])["ok"], true);
}

/// A resistor that no reel has, as solder and cracks are.
fn splash(ohms: &str) -> String {
    format!(
        r#"part Splash {{
    class resistor
    brief "Something that nobody has drawn"
    pin 1 A passive
    pin 2 B passive
    through A B
    model {{ resistor r A B ohms {ohms} }}
    source {{ mpn "any"; by-hand; price 0.1USD; as-of "2026-12-24" }}
    footprint "J" {{ pad 1 rect 1mm x 1mm at -1mm 0mm; pad 2 rect 1mm x 1mm at 1mm 0mm }}
    body 1mm x 1mm x 1mm
}}

device Recorded {{"#
    )
}

#[test]
fn a_sensor_that_never_answers() {
    // The pin has died: it conducts to the ground like a diode, and the bus never gets high.
    let dead = "mcu.i2c(bus) -- env.i2c\n    mcu.i2c(bus).sda -- hurt: Diode4148 -- GND";
    let v = replayed("silent", &[("mcu.i2c(bus) -- env.i2c", dead), ("use sensor/sht40", "use sensor/sht40\nuse diode/1n4148w")]);
    assert_eq!(codes(&v), ["H025"], "{v:#}");
    let what = v["result"]["records"][0]["difference"]["what"].as_str().unwrap();
    assert!(what.contains("`env.temperature` is never noted in the device"), "{what}");
    assert!(explained(&v).iter().any(|(name, _)| name.contains("bus")), "{v:#}");
}

#[test]
fn solder_between_two_pads() {
    let bridge = "warm.S -- GND\n    VIN -- tin: Splash -- warm.D";
    let v = replayed("bridge", &[("device Recorded {", &splash("0.1ohm")), ("warm.S -- GND", bridge)]);
    assert_eq!(codes(&v), ["H025"], "{v:#}");
    assert_eq!(explained(&v)[0].0, "connection between `VIN` and `warm.D`", "{v:#}");
}

/// What a real ESP32-C3 of revision 0.4 kept in its flash over a bite of its watchdog and a reset, examples/truth/box-flash.
/// Nothing was made to fit: the box has three starts that came from outside, and one can begin with each.
#[test]
fn a_real_chip_does_the_same() {
    let dir = Dir::new("replay-real-chip");
    let truth = Path::new(CHIP).join("..");
    for file in ["nihilo.toml", "main.c", "main.nhl"] {
        std::fs::copy(truth.join("box-flash").join(file), dir.0.join(file)).unwrap();
    }
    let shown = std::fs::read_to_string(truth.join("records/box-flash-revision-0.4.txt")).unwrap();
    // Before each line stands when it came.
    let record: Vec<&str> = shown.lines().map(|l| l.trim_start().split_once("  ").map_or("", |(_, said)| said)).collect();
    std::fs::write(dir.0.join("chip.box"), record.join("\n")).unwrap();

    let last = run(&dir.0, &["replay", "chip.box"]);
    let r = &last["result"]["records"][0];
    assert_eq!((last["ok"].as_bool(), &r["difference"]), (Some(true), &Value::Null), "{last:#}");
    assert_eq!((&r["start"], &r["other_starts"], &r["steps"]), (&4.into(), &serde_json::json!([1, 2]), &4.into()));
    assert!(last["text"].as_str().is_none_or(|t| t.contains("`--start 1`, `--start 2`")), "{last:#}");

    // With the watchdog: the box says nothing about how long the reset took. By its clock `hang` comes 5.047 s after a start, the
    // watchdog bites 1.001 s later, and the start after that lasts 17.072 s: 23.12 s.
    let bitten = run(&dir.0, &["replay", "chip.box", "--start", "2"]);
    let r = &bitten["result"]["records"][0];
    assert_eq!((bitten["ok"].as_bool(), &r["difference"]), (Some(true), &Value::Null), "{bitten:#}");
    assert!((23.0..23.5).contains(&r["seconds"].as_f64().unwrap()) && r["steps"] == 6, "{r:#}");
    // The third began with the watchdog, so what was before belongs to it.
    assert_eq!(codes(&run(&dir.0, &["replay", "chip.box", "--start", "3"])), ["C040", "H022"]);

    // A resistor that the real board does not have.
    let source = std::fs::read_to_string(dir.0.join("main.nhl")).unwrap();
    let pad = "mcu.in(probe) -- tprobe: TestPoint";
    assert_eq!(source.matches(pad).count(), 1);
    let wrong = source.replace(pad, &format!("{pad}\n    tprobe.P -- wrong: Res(10k) -- GND"));
    std::fs::write(dir.0.join("main.nhl"), wrong).unwrap();
    let v = run(&dir.0, &["replay", "chip.box", "--start", "2", "--keep"]);
    assert_eq!(codes(&v), ["C040", "H025"], "{v:#}");
    assert_eq!(v["result"]["records"][0]["explanations"][0]["name"], "resistance of `wrong`", "{v:#}");
    // A record that is kept knows where to begin.
    std::fs::write(dir.0.join("main.nhl"), source).unwrap();
    let v = run(&dir.0, &["replay"]);
    assert_eq!((v["ok"].as_bool(), &v["result"]["records"][0]["start"]), (Some(true), &2.into()), "{v:#}");
}
