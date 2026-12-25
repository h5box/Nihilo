//! What becomes of a device when one part of it breaks: a controller that hangs, stands still or
//! is off, in the middle of its pulses and characters.

mod fake;

use nihilo_ir::{Design, Fidelity, NetId, PartId};
use nihilo_native::{Broken, Image, RunOptions, Session, SessionOptions, build};
use std::path::PathBuf;
use std::sync::OnceLock;

/// Says what it counts, once in 2 ms, beside pulses that a timer makes.
const TOLD: &str = r#"
#include "board.h"
#include "hal.h"
int main(void) {
    hal_init();
    hal_uart_init(BOARD_LOG, 115200);
    hal_uart_puts(BOARD_LOG, "begins\n");
    hal_pwm_set(BOARD_FAN, 1000, 400);
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    hal_pin_write(BOARD_LAMP, true);
    if (GUARDED) {
        hal_watchdog_start(50);
    }
    for (uint32_t i = 0;; i++) {
        char text[] = "n000\n";
        for (uint32_t k = 3, n = i; k; k--, n /= 10) {
            text[k] = (char)('0' + n % 10);
        }
        hal_uart_puts(BOARD_LOG, text);
        hal_watchdog_feed();
        hal_sleep_ms(2);
    }
}
"#;

fn made(guarded: bool) -> &'static (Design, Image) {
    static MADE: [OnceLock<(Design, Image)>; 2] = [const { OnceLock::new() }; 2];
    MADE[usize::from(guarded)].get_or_init(|| {
        let mut p = nihilo_lang::Project::detached();
        p.root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("breaks-{guarded}"));
        p.manifest.device.name = "breaks".into();
        p.manifest.device.firmware = vec!["fw/main.c".into()];
        std::fs::create_dir_all(p.root.join("fw")).unwrap();
        std::fs::write(p.root.join("fw/main.c"), format!("#define GUARDED {}\n{TOLD}", u8::from(guarded))).unwrap();
        let hardware = "use mcu/ch32v003, passive, world/bench-supply, world/terminal
device Breaks {
    net VDD 5V
    net GND ground
    net LAMP
    net FAN
    net LOG
    mcu: Ch32v003
    mcu.VDD -- VDD
    mcu.VSS -- GND
    VDD -- c: Cap(100nF) -- GND
    mcu.out(lamp) -- LAMP
    LAMP -- low: Res(10k) -- GND
    mcu.pwm(fan) -- FAN
    FAN -- idle: Res(10k) -- GND
    mcu.uart(log).tx -- LOG
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        pc: Terminal
        pc.GND -- GND
        pc.RX -- LOG
    }
}
scenario runs for 400ms { }
scenario hangs for 320ms {
    at 100ms hang mcu
    // 200 periods of 1 ms go on, and nobody speaks.
    expect pulses FAN 199..201 from 110ms to 310ms
    expect volts LAMP 4.5V.. from 110ms
    expect pc never \"n\" from 110ms
}
scenario bitten for 320ms {
    at 100ms hang mcu
    expect pc never \"n\" from 110ms to 125ms
    expect pc \"begins\" from 125ms to 200ms
}
scenario dead for 100ms {
    at 0ms set power.volts 0V
    at 50ms hang mcu
}
";
        p.overlay.insert(p.manifest.device.hardware.clone(), hardware.into());
        let d = fake::compile(&p);
        let image = build(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
        (d, image)
    })
}

struct Bench {
    d: &'static Design,
    s: Session,
    mcu: PartId,
}

impl Bench {
    fn begun(guarded: bool, fidelity: Fidelity) -> Bench {
        let (d, image) = made(guarded);
        let mut s = Session::start(image, d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
        s.begin(d, &d.scenarios[0], &RunOptions::default()).unwrap();
        Bench { d, s, mcu: d.part_by_path("mcu").unwrap() }
    }
    fn net(&self, name: &str) -> NetId {
        self.d.net_called(name).unwrap()
    }
    fn to(&mut self, ms: f64) {
        self.s.run_until(ms / 1e3).unwrap();
    }
    fn breaks(&mut self, how: Broken) {
        self.s.break_part(None, self.mcu, how).unwrap();
    }
    fn volts(&mut self, name: &str) -> f64 {
        let net = self.net(name);
        self.s.volts(0, net).unwrap()
    }
    fn supply(&mut self, volts: f64) {
        let part = self.d.part_by_path("power").unwrap();
        self.s.stimulus(None, part, "volts", volts, 0.0).unwrap();
    }
    /// All that it has said, and the edges of its pulses.
    fn so_far(&mut self) -> (String, u64) {
        let r = self.s.report().unwrap();
        (r[0].consoles["pc"].clone(), r[0].nets[self.net("FAN")].edges)
    }
}

/// The last whole line and its number.
fn last(text: &str) -> usize {
    text.lines().filter_map(|l| l.strip_prefix('n').filter(|n| n.len() == 3)?.parse().ok()).next_back().unwrap()
}

#[test]
fn a_program_that_hangs_leaves_its_timers_alone() {
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let mut b = Bench::begun(false, fidelity);
        b.to(101.0);
        b.breaks(Broken::Hangs);
        b.to(103.0);
        let (before, edges) = b.so_far();
        b.to(303.0);
        let (after, more) = b.so_far();
        assert_eq!(before, after, "{fidelity:?}");
        // 200 periods of 1 ms.
        assert!((399..=401).contains(&(more - edges)), "{fidelity:?}: {} edges", more - edges);
        assert!(b.volts("LAMP") > 4.5);
        // It goes on with the next number, as if a debugger had let it go.
        b.breaks(Broken::Sound);
        b.to(330.0);
        let (later, _) = b.so_far();
        assert_eq!(later.matches("begins").count(), 1, "{later}");
        assert!(later.contains(&format!("n{:03}\nn{:03}\n", last(&before), last(&before) + 1)), "{later}");
    }
}

/// The same as a scenario says it.
#[test]
fn a_scenario_lets_a_program_hang() {
    for (guarded, name) in [(false, "hangs"), (true, "bitten")] {
        let (d, image) = made(guarded);
        let r = fake::run(image, d, name);
        assert!(r.checks.len() >= 2 && r.checks.iter().all(|c| c.passed), "{name}: {:#?}", r.checks);
    }
    // With a watchdog it does not stay silent, and without one it does not begin again.
    for (guarded, name) in [(true, "hangs"), (false, "bitten")] {
        let (d, image) = made(guarded);
        assert!(!fake::run(image, d, name).passed);
    }
    let (d, image) = made(false);
    let r = fake::run(image, d, "dead");
    let faults: Vec<_> = r.nodes[0].log.iter().filter(|l| l.fault).map(|l| (l.part.as_str(), l.text.as_str())).collect();
    assert_eq!(faults, [("mcu", "the scenario lets its program hang, but it has no supply at this moment")]);
}

#[test]
fn a_watchdog_ends_it() {
    let mut b = Bench::begun(true, Fidelity::Fast);
    b.to(100.0);
    b.breaks(Broken::Hangs);
    b.to(140.0);
    assert_eq!(b.so_far().0.matches("begins").count(), 1);
    b.to(220.0);
    // 50 ms, as exact as the oscillator of the watchdog, whose datasheet says 60 to 180 kHz.
    let (text, _) = b.so_far();
    assert_eq!(text.matches("begins").count(), 2, "{text}");
    assert!(last(&text) > 5, "{text}");
    // And so does the supply.
    b.breaks(Broken::Hangs);
    b.supply(0.0);
    b.to(230.0);
    b.supply(5.0);
    b.to(260.0);
    let (text, _) = b.so_far();
    assert_eq!(text.matches("begins").count(), 3, "{text}");
}

#[test]
fn what_stands_still_keeps_its_levels() {
    // Within the pulses and between them, within characters and between them. What is on the pins is
    // what `exact`, which makes every edge, shows at the same moment.
    let mut seen = [0; 4];
    for step in 0..50 {
        let ms = 100.0 + 0.0437 * f64::from(step);
        let mut exact = Bench::begun(true, Fidelity::Exact);
        exact.to(ms);
        let levels = ["FAN", "LOG"].map(|n| exact.volts(n));
        for fidelity in [Fidelity::Fast, Fidelity::Exact] {
            let mut b = Bench::begun(true, fidelity);
            b.to(ms);
            b.breaks(Broken::StandsStill);
            b.to(ms + 0.001);
            let (_, edges) = b.so_far();
            for wait in [0.001, 200.0] {
                b.to(ms + wait);
                for (name, level) in ["FAN", "LOG"].iter().zip(levels) {
                    let volts = b.volts(name);
                    assert!((volts - level).abs() < 0.1, "{fidelity:?} {ms} ms + {wait}: {name} {volts} V, {level} V");
                }
                assert!(b.volts("LAMP") > 4.5);
            }
            let (text, still) = b.so_far();
            assert_eq!((still, text.matches("begins").count()), (edges, 1));
        }
        seen[usize::from(levels[0] > 2.5)] += 1;
        seen[2 + usize::from(levels[1] > 2.5)] += 1;
    }
    assert!(seen.iter().all(|n| *n > 3), "{seen:?}");
}

#[test]
fn what_stood_still_begins_anew() {
    for by_supply in [false, true] {
        let mut b = Bench::begun(true, Fidelity::Fast);
        b.to(100.0);
        b.breaks(Broken::StandsStill);
        b.to(200.0);
        if by_supply {
            b.supply(0.0);
            b.to(210.0);
            assert!(b.volts("LAMP") < 0.1);
            b.supply(5.0);
        } else {
            b.breaks(Broken::Sound);
        }
        b.to(260.0);
        let (text, _) = b.so_far();
        assert_eq!(text.matches("begins").count(), 2, "{text}");
        assert!(last(&text) > 5 && b.volts("LAMP") > 4.5, "{text}");
    }
}

#[test]
fn what_is_off_lets_go() {
    let mut b = Bench::begun(true, Fidelity::Fast);
    b.to(100.1);
    let before = b.so_far().0;
    b.breaks(Broken::Off);
    b.to(110.0);
    assert!(b.volts("LAMP") < 0.1 && b.volts("FAN") < 0.1);
    // No supply brings it back.
    b.supply(0.0);
    b.to(120.0);
    b.supply(5.0);
    b.to(200.0);
    assert!(b.volts("LAMP") < 0.1 && b.volts("FAN") < 0.1);
    let after = b.so_far().0;
    assert!(after.len() <= before.len() + 1, "{after}");
    b.breaks(Broken::Sound);
    b.to(260.0);
    let (text, _) = b.so_far();
    assert_eq!(text.matches("begins").count(), 2, "{text}");
    assert!(b.volts("LAMP") > 4.5);
}

/// What is wrong belongs to a snapshot, and the moment at which a run is cut to nobody.
#[test]
fn it_is_in_a_snapshot() {
    for how in [Broken::Hangs, Broken::StandsStill, Broken::Off] {
        let mut b = Bench::begun(true, Fidelity::Fast);
        b.to(100.3);
        let sound = b.s.snapshot().unwrap();
        b.breaks(how);
        let broken = b.s.snapshot().unwrap();
        b.to(300.0);
        let end = b.so_far();
        b.s.restore(&broken).unwrap();
        for ms in [100.4, 133.0, 160.7, 171.0, 300.0] {
            b.to(ms);
        }
        assert_eq!(b.so_far(), end, "{how:?}");
        b.s.restore(&sound).unwrap();
        b.to(300.0);
        let (text, _) = b.so_far();
        assert_eq!(text.matches("begins").count(), 1);
        assert!(text != end.0);
    }
}

#[test]
fn what_cannot_happen_is_refused() {
    let mut b = Bench::begun(true, Fidelity::Fast);
    b.to(10.0);
    let part = |name: &str| b.d.part_by_path(name).unwrap();
    let (low, pc) = (part("low"), part("pc"));
    for (part, how) in [(low, Broken::Off), (low, Broken::Hangs), (pc, Broken::Hangs), (pc, Broken::StandsStill)] {
        let e = b.s.break_part(None, part, how).unwrap_err();
        assert!(e.message.contains(&b.d.parts[part].path), "{e:?}");
    }
    b.s.break_part(None, pc, Broken::Off).unwrap();
    b.supply(0.0);
    b.to(20.0);
    assert!(b.s.break_part(None, b.mcu, Broken::Hangs).unwrap_err().message.contains("no supply"));
}

/// Whoever averages the pulses of a part hears that they end when it is off.
#[test]
fn pulses_end_with_who_makes_them() {
    let source = "use test/talk
device Told {
    net GND ground
    harness {
        p: Pulser
        p.GND -- GND
        f: Follower
        f.GND -- GND
        p.OUT -- f.IN
        m: Mat
        m.GND -- GND
    }
}
scenario runs for 20ms {
    at 1ms set p.duty 0.25
    at 2ms set m.warmth 80
    at 3ms set m.warmth 40
}
";
    let p = fake::project(source);
    let d = fake::compile(&p);
    let image = build(&p, &d).unwrap_or_else(|e| panic!("{:#?}", e.0));
    let mut s = fake::start(&image, &d, &d.scenarios[0]);
    s.begin(&d, &d.scenarios[0], &RunOptions::default()).unwrap();
    s.run_until(0.0025).unwrap();
    s.break_part(None, d.part_by_path("p").unwrap(), Broken::Off).unwrap();
    s.run_until(0.01).unwrap();
    let r = s.report().unwrap();
    let heard: Vec<&str> = r[0].log.iter().filter(|l| l.part == "f").map(|l| l.text.as_str()).collect();
    assert_eq!(heard.last().unwrap().split(" from ").next(), Some("0.0 Hz 0.0000"), "{heard:?}");
    // And what a part tells of itself stands in the report.
    let warmth = &r[0].warmth;
    assert_eq!(warmth.len(), 1);
    assert_eq!((s.told(0, d.part_by_path("m").unwrap()).unwrap(), s.told(0, 0).unwrap()), (Some(40.0), None));
    assert_eq!((warmth[0].part, warmth[0].now_c, warmth[0].min_c, warmth[0].max_c), (d.part_by_path("m").unwrap(), 40.0, 40.0, 80.0));
    s.reset_stats().unwrap();
    assert_eq!(s.report().unwrap()[0].warmth[0].max_c, 40.0);
}
