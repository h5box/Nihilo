//! Several controllers of a real kind on one board, with firmware of their own that talks
//! through the wires between them.

mod fake;

use nihilo_ir::{Design, SimReport};
use nihilo_lang::{FirmwareSection, Project};
use nihilo_native::{Image, RunOptions, build, run_scenario};
use std::path::PathBuf;

/// Says a letter and, whenever one comes, the letter behind it.
const HUB: &str = r#"
#include "board.h"
#include "hal.h"
int main(void) {
    hal_uart_init(BOARD_LINK, 115200);
    char letter = 'a';
    for (;;) {
        hal_uart_write(BOARD_LINK, &letter, 1);
        int got;
        while ((got = hal_uart_get(BOARD_LINK)) < 0) {
        }
        letter = (char)(got == 'z' ? 'a' : got + 1);
    }
}
"#;
const RADIO: &str = r#"
#include "board.h"
#include "hal.h"
int main(void) {
    hal_uart_init(BOARD_LINK, 115200);
    for (;;) {
        int got = hal_uart_get(BOARD_LINK);
        if (got >= 0) {
            char letter = (char)(got == 'z' ? 'a' : got + STEP);
            hal_uart_write(BOARD_LINK, &letter, 1);
        }
    }
}
"#;

/// `radio` is of the type `kind`.
fn board(name: &str, kind: &str, wires: &str) -> Project {
    let mut p = Project::detached();
    p.root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    p.manifest.device.name = "pair".into();
    p.manifest.device.firmware.clear();
    // Another type whose model lies in the same file, as with sizes of one chip.
    let mut package = p.registry.get("mcu/ch32v003").unwrap().clone();
    let text = package.text("package.nhl").unwrap();
    let from = text.find("part Ch32v003 {").unwrap();
    let twin = text.replace("part Ch32v003 {", "part Twin {\n    param size resistance 1ohm");
    let text = format!("{text}\n{}", &twin[from..]);
    package.files.insert("package.nhl".into(), text.into_bytes().into());
    p.registry.insert(package);
    for (chip, text) in [("hub", HUB), ("radio", RADIO)] {
        let file = format!("fw/{chip}.c");
        std::fs::create_dir_all(p.root.join("fw")).unwrap();
        std::fs::write(p.root.join(&file), text).unwrap();
        let defines = [("STEP".to_string(), "1".to_string())].into();
        p.manifest.firmware.insert(chip.into(), FirmwareSection { sources: vec![file], defines, ..Default::default() });
    }
    let hardware = format!(
        "use mcu/ch32v003, world/bench-supply, world/terminal
device Pair {{
    net VDD 5V
    net GND ground
    hub: Ch32v003
    hub.VDD -- VDD
    hub.VSS -- GND
    VDD -- c1: Cap(100nF) -- GND
    radio: {kind}
    radio.VDD -- VDD
    radio.VSS -- GND
    VDD -- c2: Cap(100nF) -- GND
    {wires}
    harness {{
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        x: Terminal
        x.GND -- GND
        x.RX -- hub.uart(link).tx
        y: Terminal
        y.GND -- GND
        y.RX -- radio.uart(link).tx
    }}
}}
scenario talk for 30ms {{ }}
"
    );
    p.overlay.insert(p.manifest.device.hardware.clone(), hardware);
    p
}

fn made(p: &Project) -> (Design, Image) {
    let d = fake::compile(p);
    let image = build(p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    (d, image)
}

fn said(r: &SimReport, who: &str) -> String {
    r.nodes[0].consoles[who].clone()
}

const CROSSED: &str = "hub.uart(link).tx -- radio.uart(link).rx\nhub.uart(link).rx -- radio.uart(link).tx";

#[test]
fn two_controllers_talk() {
    let p = board("cores", "Ch32v003", CROSSED);
    let (d, image) = made(&p);
    let sc = fake::scenario(&d, "talk");
    let options = RunOptions { waves: (0..d.nets.len()).filter(|n| d.nets[*n].name == "LINK_TX").collect(), ..RunOptions::default() };
    let r = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &options).unwrap();
    println!("{} s for {} s", r.host_seconds, sc.duration);
    let (x, y) = (said(&r, "x"), said(&r, "y"));
    let letters =
        |first: u8, count: usize| (0..count).map(|i| (b'a' + (usize::from(first) + 2 * i) as u8 % 26) as char).collect::<String>();
    assert_eq!((&x, &y), (&letters(0, x.len()), &letters(1, y.len())));
    // Ten bits each, and never two at a time: no more than one in 86.8 us from the first start bit
    // on. A few instructions at 48 MHz and up to half a bit until the next one begins come on top.
    let wave = &r.nodes[0].waves[0].points;
    let first = wave.windows(2).find(|p| p[0].1 > 2.5 && p[1].1 < 2.5).unwrap()[1].0;
    let each = (sc.duration - first) / (x.len() + y.len()) as f64;
    assert!((86.8e-6..86.8e-6 * 1.05).contains(&each), "{each} s for a letter");
    let firmware = &r.nodes[0].firmware;
    assert_eq!(firmware.iter().map(|f| d.parts[f.chip].path.as_str()).collect::<Vec<_>>(), ["hub", "radio"]);
    assert!(firmware.iter().all(|f| f.busy > 0.5 && f.instructions > 100_000), "{firmware:?}");
}

/// Sizes of one chip share the file of their model. Each has its own functions in there.
#[test]
fn two_types_with_one_model() {
    let (one, other) = (board("cores-same", "Ch32v003", CROSSED), board("cores-twin", "Twin", CROSSED));
    let [same, twin] = [one, other].map(|p| {
        let (d, image) = made(&p);
        let r = fake::run(&image, &d, "talk");
        (said(&r, "x"), said(&r, "y"))
    });
    assert!(twin.0.len() > 80);
    assert_eq!(same, twin);
}

/// The model of an Arm chip brings along the description of its core as well.
#[test]
fn two_sizes_of_an_arm_chip() {
    let from = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../registry/mcu/at32m41x/test");
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cores-arm");
    std::fs::create_dir_all(&root).unwrap();
    for file in ["nihilo.toml", "main.nhl", "large.c", "small.c"] {
        std::fs::copy(from.join(file), root.join(file)).unwrap();
    }
    let hardware = std::fs::read_to_string(root.join("main.nhl")).unwrap();
    let mut p = Project::load(&root).unwrap_or_else(|e| panic!("{:#?}", e.0));
    p.overlay.insert(p.manifest.device.hardware.clone(), hardware.replace("At32m412cb(", "At32m416cb("));
    let (d, image) = made(&p);
    let types = |of: &str| d.def(d.part_by_path(of).unwrap()).name.clone();
    assert_eq!((types("mcu"), types("small")), ("At32m416cb".to_string(), "At32m416kb".to_string()));
    let r = fake::run(&image, &d, "talks");
    assert!(r.checks.len() == 6 && r.checks.iter().all(|c| c.passed), "{:#?}", r.checks);
}

#[test]
fn wires_that_are_not_crossed() {
    let (d, image) =
        made(&board("cores-straight", "Ch32v003", "hub.uart(link).tx -- radio.uart(link).tx\nhub.uart(link).rx -- radio.uart(link).rx"));
    let r = fake::run(&image, &d, "talk");
    // The hub still says its first letter, or the two outputs fight for the wire; nobody answers.
    assert!(said(&r, "x").len() <= 1, "{:?}", said(&r, "x"));
}

/// What lies erased behind two images is not written as C; the names in both are still different.
#[test]
fn two_large_flashes() {
    let mut p = board("cores-large", "Ch32v003", CROSSED);
    let mut package = p.registry.get("mcu/ch32v003").unwrap().clone();
    let text = package.text("package.nhl").unwrap();
    let large = text.replace("flash 16KiB", "flash 1024KiB");
    assert_ne!(text, large);
    package.files.insert("package.nhl".into(), large.into_bytes().into());
    p.registry.insert(package);
    let (d, image) = made(&p);
    let r = fake::run(&image, &d, "talk");
    let (d, image) = made(&board("cores-small", "Ch32v003", CROSSED));
    let small = fake::run(&image, &d, "talk");
    assert!(said(&r, "x").len() > 80);
    assert_eq!([said(&r, "x"), said(&r, "y")], [said(&small, "x"), said(&small, "y")]);
}

/// Firmware that was built for another design must not be left out in silence.
#[test]
fn firmware_for_what_is_no_controller() {
    let p = board("cores-other", "Ch32v003", "hub.uart(link) -- radio.uart(link)");
    let d = nihilo_lang::compile(&p).design.unwrap();
    let mut firmware = nihilo_native::build_firmware(&p, &d).unwrap();
    firmware[1].chip = d.part_by_path("x").unwrap();
    let e = nihilo_native::build_with(&p, &d, &firmware).unwrap_err();
    assert_eq!(e.0.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(), ["C050"], "{:?}", e.0);
}

/// Something that happens with every cycle of the cores and slowly gets out of step with them, so that
/// sooner or later it comes a picosecond after one of them has its turn while the other is on its way.
const TICKER: &str = r#"
#include "nh_model.h"
static void again(nh_part *p, void *state) {
    uint32_t *ticks = state;
    nh_drive(p, PIN_TICK, ++*ticks % 2 ? NH_HIGH : NH_LOW);
    nh_wake_at(p, nh_now(p) + 20833 + (*ticks % 3 == 0) + (*ticks % 60 == 0));
}
static void start(nh_part *p, void *state, bool on) {
    if (on)
        again(p, state);
}
const nh_model ticker = {.name = "ticker", .state_size = sizeof(uint32_t), .power = start, .wake = again};
"#;
const BLINK: &str = r#"
#include "board.h"
#include "hal.h"
int main(void) {
    hal_pin_mode(PIN, HAL_OUT);
    for (int n = 0;; n++) {
        hal_pin_write(PIN, n % 5 < 2);
        hal_pin_write(PIN, n % MANY == 0);
    }
}
"#;

#[test]
fn a_moment_right_after_that_of_a_core() {
    let mut p = board("cores-moment", "Ch32v003", "");
    for (chip, net, many) in [("hub", "BOARD_ONE", "7"), ("radio", "BOARD_TWO", "3")] {
        std::fs::write(p.root.join(format!("fw/{chip}.c")), BLINK.replace("PIN", net).replace("MANY", many)).unwrap();
    }
    let mut package = p.registry.get("mcu/ch32v003").unwrap().clone();
    let text = package.text("package.nhl").unwrap();
    let ticker = "part Ticker {\n    class harness\n    brief \"Ticks\"\n    pin 1 TICK output\n    pin 2 GND ground\n    \
                  behavior \"ticker.c\" { symbol ticker }\n}\n";
    package.files.insert("package.nhl".into(), format!("{text}\n{ticker}").into_bytes().into());
    package.files.insert("ticker.c".into(), TICKER.as_bytes().to_vec().into());
    p.registry.insert(package);
    let main = p.overlay.values_mut().next().unwrap();
    let harness = "z: Ticker\n        z.GND -- GND\n        z.TICK -- TICK\n        x: Terminal";
    let nets = "net ONE\n    net TWO\n    net TICK\n    hub.out(one) -- ONE\n    radio.out(two) -- TWO\n    ONE -- r1: Res(10kohm) -- GND\n    TWO -- r2: Res(10kohm) -- GND\n    harness {";
    *main = main.replace("x: Terminal", harness).replace("harness {", nets).replace("for 30ms", "for 60ms");
    let (d, image) = made(&p);
    let r = fake::run(&image, &d, "talk");
    assert!(r.nodes[0].firmware.iter().all(|f| f.instructions > 10_000), "{:?}", r.nodes[0].firmware);
}

/// From 20 ms on, when the chips have long started, it wants to be woken at once each time it is woken.
const STORM: &str = r#"
#include "nh_model.h"
static void again(nh_part *p, void *state) {
    nh_wake_at(p, nh_now(p));
}
static void start(nh_part *p, void *state, bool on) {
    if (on)
        nh_wake_at(p, 20 * NH_MS + 1);
}
const nh_model storm = {.name = "storm", .power = start, .wake = again};
"#;
/// A round of a few cycles in which nothing outside is looked at: the core lets everything by until an interrupt comes.
const WAITS: &str = "int main(void) {\n    for (;;) {\n    }\n}\n";

/// What is wrong while a chip lets others go first is what the run ends with. That time has gone by the chip meanwhile is not.
#[test]
fn a_chip_that_waits_hides_no_mistake() {
    let mut p = board("cores-storm", "Ch32v003", "");
    for chip in ["hub", "radio"] {
        std::fs::write(p.root.join(format!("fw/{chip}.c")), WAITS).unwrap();
    }
    let mut package = p.registry.get("mcu/ch32v003").unwrap().clone();
    let text = package.text("package.nhl").unwrap();
    let storm = "part Storm {\n    class harness\n    brief \"Never rests\"\n    pin 2 GND ground\n    \
                 behavior \"storm.c\" { symbol storm }\n}\n";
    package.files.insert("package.nhl".into(), format!("{text}\n{storm}").into_bytes().into());
    package.files.insert("storm.c".into(), STORM.as_bytes().to_vec().into());
    p.registry.insert(package);
    let main = p.overlay.values_mut().next().unwrap();
    *main = main.replace("x: Terminal", "z: Storm\n        z.GND -- GND\n        x: Terminal");
    let (d, image) = made(&p);
    let sc = fake::scenario(&d, "talk");
    let e = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap_err();
    assert_eq!(e.code, "S023", "{e:?}");
    assert!(e.message.starts_with("a million events within 10 us") && e.message.ends_with("`z` wants to be woken again"), "{e:?}");
}
