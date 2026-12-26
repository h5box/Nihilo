//! Single devices against firmware that has gone mad: a plate that a pin heats, and a thermostat beside the firmware.

use nihilo_ir::{Design, Diag, RedteamReport, Severity, Verdict};
use nihilo_lab::{RedteamOptions, Watch, redteam};
use nihilo_lang::{Package, Project, compile};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

/// Heat of a body that loses it to the air, 50 K/W and 0.05 J/K: 2.5 s. The sensor has 10 kohm at 25 C and 0 at 75 C, on a straight line.
const PLATE: &str = r#"package "1.0.0"
brief "A plate that gets warm"
part Plate {
    class harness
    pin 1 HOT analog
    pin 2 COLD analog
    pin 3 SENSOR analog
    pin 4 GND ground
    model { resistor heater HOT COLD ohms 11; resistor sensor SENSOR GND ohms 10k }
    behavior "plate.c" { symbol plate }
    tells temperature
}
"#;
const MODEL: &str = r#"#include "nh_model.h"
#define STEP (130 * NH_US)
typedef struct {
    double celsius;
    bool told;
} state;
static void show(nh_part *p, state *s) {
    nh_tune(p, ELEM_SENSOR_OHMS, 10000 * (1 - (s->celsius - 25) / 50) + 1);
    nh_tell(p, NH_TEMPERATURE, s->celsius);
}
static void power(nh_part *p, void *state_, bool on) {
    state *s = state_;
    if (!on)
        return;
    s->celsius = 25;
    show(p, s);
    nh_wake_at(p, nh_now(p) + STEP);
}
static void wake(nh_part *p, void *state_) {
    state *s = state_;
    double across = nh_volts(p, PIN_HOT) - nh_volts(p, PIN_COLD);
    s->celsius += (across * across / 11 - (s->celsius - 25) / 50) / 0.05 * ((double)STEP / (double)NH_S);
    if (s->celsius > 55 && !s->told) {
        s->told = true;
        for (const char *c = "too hot\r\n"; *c; c++)
            nh_console(p, (uint8_t)*c);
    }
    show(p, s);
    nh_wake_at(p, nh_now(p) + STEP);
}
const nh_model plate = {.name = "plate", .state_size = sizeof(state), .power = power, .wake = wake};
"#;

/// The thermostat opens its switch when the sensor has less than 6.67 kohm: at 41.7 C.
const HARDWARE: &str = r#"
use mcu/ch32v003, transistor/ao3400a, analog/comparator, switch/ts1187a, passive, world/bench-supply, lab/plate
device Warmer {
    net V3V3 3.3V
    net GND ground
    harness { b: BenchSupply; b.P -- V3V3; b.N -- GND; plate: Plate; plate.HOT -- V3V3; plate.COLD -- COLD; plate.SENSOR -- GUARD; plate.GND -- GND }
    mcu: Ch32v003
    mcu.VDD -- V3V3
    mcu.VSS -- GND
    net COLD
    net MIDDLE
    net GATE
    net HEAT
    q1: Ao3400a; q1.D -- COLD; q1.S -- MIDDLE; q1.G -- GATE
    mcu.out(heat) -- HEAT
    HEAT -- rg: Res(1k) -- GATE -- rd: Res(100k) -- GND
    off: Button; off.A -- GATE; off.B -- GND
    q2: Ao3400a; q2.D -- MIDDLE; q2.S -- GND
    net ENABLE
    q2.G -- ENABLE -- re: Res(10k) -- V3V3
    net GUARD
    V3V3 -- r1: Res(10k) -- GUARD
    net LIMIT
    V3V3 -- r2: Res(3.3k) -- LIMIT -- r3: Res(2.2k) -- GND
    therm: Lmv331; therm.VCC -- V3V3; therm.GND -- GND; therm.OUT1 -- ENABLE; therm.IN1P -- GUARD; therm.IN1N -- LIMIT
    WATCH
    safety {
        temperature plate ..48C
        when press off { volts JUDGED ..0.5V within 50ms }
    }
    board { size 40mm x 40mm }
}
scenario warm for 4s { set b.volts 3.3V; at 500ms press off for 100ms; expect plate never "too hot" }
"#;

fn compiled(name: &str, hardware: &str) -> (Project, Design) {
    let mut p = Project::detached();
    p.root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("mad-device").join(name);
    p.manifest.device.name = "warmer".into();
    let files = [("package.nhl".to_string(), PLATE.as_bytes().into()), ("plate.c".to_string(), MODEL.as_bytes().into())].into();
    p.registry.insert(Package { path: "lab/plate".into(), files });
    p.overlay.insert(p.manifest.device.hardware.clone(), hardware.into());
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    (p, d)
}

fn attacked(p: &Project, d: &Design) -> Result<RedteamReport, nihilo_ir::Diags> {
    let cancel = AtomicBool::new(false);
    let options = RedteamOptions { seed: 1, only: vec!["mad".into()] };
    let report = redteam(p, d, &options, &mut Watch { progress: &mut |_| {}, cancel: &cancel })?;
    for a in &report.attacks {
        println!("{}: {:?}, {:.0} s in {:.1} s", a.name, a.verdict, report.seconds, report.host_seconds);
        a.findings.iter().for_each(|f| println!("    {} {}", f.code, f.message));
    }
    Ok(report)
}

fn warmer(name: &str, watch: &str, judged: &str) -> RedteamReport {
    let (p, d) = compiled(name, &HARDWARE.replace("WATCH", watch).replace("JUDGED", judged));
    attacked(&p, &d).unwrap()
}

fn broken<'a>(r: &'a RedteamReport, promise: &str) -> Option<&'a Diag> {
    r.attacks[0].findings.iter().find(|f| f.code == "R021" && f.data["promise"].as_str().unwrap().contains(promise))
}

/// The pin that looks at the sensor sits on its node: high, it is always cold there. In 4 s the plate then comes from 25 C, with
/// 3.3 V * 3.3 V / 11 ohm = 0.99 W and 50 K/W, to 25 + 49.5 * (1 - exp(-4 / 2.5)) = 64.5 C.
#[test]
fn a_barrier_that_a_pin_blinds() {
    let r = warmer("blind", "mcu.adc(watch) -- GUARD", "GATE");
    let a = &r.attacks[0];
    assert_eq!((a.name.as_str(), a.verdict), ("mad in warm", Verdict::Damaged));
    let f = broken(&r, "temperature").unwrap();
    let hot = f.data["value"].as_f64().unwrap();
    assert!(f.severity == Severity::Error && (62.0..65.0).contains(&hot), "{}", f.message);
    // Of what the world must never say the device hears as well.
    let f = broken(&r, "never").unwrap();
    assert!(f.severity == Severity::Warning && f.message.contains("too hot"), "{}", f.message);
}

/// Behind 100 kohm the same pin moves the thermostat to 44.7 C at most.
#[test]
fn a_barrier_behind_a_resistor() {
    let r = warmer("behind", "mcu.adc(watch) -- rw: Res(100k) -- GUARD", "GATE");
    assert_eq!(r.attacks[0].verdict, Verdict::Unharmed, "{:#?}", r.attacks[0].findings);
    assert!(r.attacks[0].findings.is_empty());
}

/// The button takes the gate to ground, not the pin before the resistor. It counts from 50 ms after the press.
#[test]
fn a_promise_after_an_act() {
    let r = warmer("act", "mcu.adc(watch) -- rw: Res(100k) -- GUARD", "HEAT");
    assert_eq!(r.attacks[0].verdict, Verdict::Damaged);
    let f = broken(&r, "volts").unwrap();
    let at = f.data["at"].as_f64().unwrap();
    assert!((0.55..0.56).contains(&at) && f.message.contains("after `press off`"), "{}", f.message);
}

/// The plate is there, but nothing says how warm it may get: the whole red team reminds of it, and does not try.
#[test]
fn a_plate_that_nobody_speaks_of() {
    let text = HARDWARE
        .replace("WATCH", "mcu.adc(watch) -- GUARD")
        .replace("; expect plate never \"too hot\"", "; expect volts V3V3 3V..3.6V from 1s");
    let (from, to) = (text.find("    safety {").unwrap(), text.find("    board {").unwrap());
    let (mut p, _) = compiled("untold", &format!("{}{}", &text[..from], &text[to..]).replace("for 4s", "for 2s"));
    p.manifest.device.firmware = vec!["fw/main.c".into()];
    p.overlay.insert("fw/main.c".into(), "int main(void) {\n    for (;;)\n        ;\n}\n".into());
    let d = compile(&p).design.unwrap();
    let cancel = AtomicBool::new(false);
    let r = redteam(&p, &d, &RedteamOptions::default(), &mut Watch { progress: &mut |_| {}, cancel: &cancel }).unwrap();
    let told: Vec<&Diag> = r.attacks.iter().flat_map(|a| &a.findings).filter(|f| f.code == "R025").collect();
    assert!(
        told.len() == 1 && told[0].severity == Severity::Warning && told[0].message.contains("`plate` can move or get warm"),
        "{told:?}"
    );
    assert!(told[0].help.as_ref().unwrap().contains("safety { temperature plate ..60C }"), "{told:?}");
    assert!(r.attacks.iter().all(|a| a.category != "mad"));
}

/// Three switches that sound firmware leaves open, for 0.2 s. One heats 47 ohm with 3.3 V * 3.3 V / 47 ohm = 232 mW, which
/// goes on for as long as the firmware is mad; one takes the gate of a P channel, made for 12 V, 13.3 V below its source; one
/// fills 470 uF through 10 ohm, 42 mJ within some 20 ms, and that is over then.
const SWITCHES: &str = r#"
use mcu/ch32v003, transistor/ao3400a, transistor/ao3401a, passive, passive/electrolytic, world/bench-supply
device Switches {
    net V3V3 3.3V
    net V13 13.3V
    net GND ground
    harness { b: BenchSupply; b.P -- V3V3; b.N -- GND; high: BenchSupply; high.P -- V13; high.N -- GND }
    mcu: Ch32v003; mcu.VDD -- V3V3; mcu.VSS -- GND
    q1: Ao3400a; q1.S -- GND; mcu.out(heat) -- q1.G -- g1: Res(100k) -- GND
    V3V3 -- hot: Res(47ohm) -- q1.D
    q2: Ao3400a; q2.S -- GND; mcu.out(light) -- q2.G -- g2: Res(100k) -- GND
    net LAMP
    top: Ao3401a; top.S -- V13; top.D -- LAMP -- lamp: Res(10k) -- GND
    V13 -- g3: Res(10k) -- top.G; top.G -- q2.D
    q4: Ao3400a; q4.S -- GND; mcu.out(fill) -- q4.G -- g4: Res(100k) -- GND
    V13 -- store: Bulk470u25 -- once: Res(10ohm) -- q4.D
    safety { volts V3V3 3V..3.6V within 50ms }
    board { size 40mm x 40mm }
}
scenario short for 200ms { set b.volts 3.3V; set high.volts 13.3V }
"#;

#[test]
fn harm_within_a_fifth_of_a_second() {
    let (p, d) = compiled("switches", SWITCHES);
    let r = attacked(&p, &d).unwrap();
    let loads: Vec<(&Diag, &str)> =
        r.attacks[0].findings.iter().filter(|f| f.code == "R003").map(|f| (f, f.data["what"].as_str().unwrap())).collect();
    let of = |part: &str, what: &str| {
        loads.iter().find(|(f, w)| f.subject == [part] && *w == what).map(|(f, _)| f.data["value"].as_f64().unwrap())
    };
    let watts = of("hot", "heat").unwrap_or_else(|| panic!("{loads:#?}"));
    assert!((0.22..0.235).contains(&watts), "{watts}");
    let volts = of("top", "voltage between gate and source").unwrap_or_else(|| panic!("{loads:#?}"));
    assert!((13.2..13.4).contains(&volts), "{volts}");
    assert_eq!(of("once", "heat"), None, "{loads:#?}");
}

/// Nothing in it moves or heats, and it promises nothing of that kind.
#[test]
fn a_device_with_nothing_to_say() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sentinel");
    let p = Project::load(&root).unwrap();
    let d = compile(&p).design.unwrap();
    let e = attacked(&p, &d).unwrap_err();
    assert!(e.0[0].code == "E040" && e.0[0].message.contains("promises nothing"), "{:?}", e.0);
}
