//! The processor core against everything around it. When things have to happen is
//! computed here from the cycles of the programs in tests/fake/programs.

mod fake;

use fake::Random;
use nihilo_ir::{Action, Design, Diag, Expect, Expectation, FirmwareUse, NodeReport, SimReport, Step};
use nihilo_native::build::Code;
use nihilo_native::session::Seen;
use nihilo_native::{Image, Injection, RunOptions, Session, run_scenario};

/// Numbers of `nh_saw` in rt/core.h.
const TYPE: u8 = 3;
const OFF: u8 = 4;
const ON: u8 = 5;
const EDGE: u8 = 6;
const WRITE: u8 = 8;

/// Picoseconds: a supply shows 1 ns after time 0, as every change in the circuit
/// of tests/fake; the core of `Chip` starts 10 us after it.
const DELAY: u64 = 1000;
const CORE_STARTS: u64 = DELAY + 10_000_000;
/// Femtoseconds per cycle at 8, 24 and 48 MHz; the core begins with the first.
const CLOCKS: [u64; 3] = [125_000_000, 41_666_667, 20_833_333];
const FIRST_CLOCK: u64 = 125_000;

/// A chip whose P0 is watched and whose P1 is moved from outside. The other two
/// have alarms all the time, so that the core is stopped again and again.
const WATCHED: &str = r#"
use test/chip, test/witness, test/hands, world/bench-supply
device Watched {
    net VDD 5V
    net GND ground
    chip: Chip
    chip.VDD -- VDD
    chip.VSS -- GND
    a: Witness(1.7us)
    a.VDD -- VDD
    a.VSS -- GND
    a.X -- chip.P0
    b: Witness(2.3us)
    b.VDD -- VDD
    b.VSS -- GND
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        hands: Hands
        hands.GND -- GND
        hands.C -- chip.P1
    }
}
scenario watch for 5ms { }
scenario sleep for 100ms { }
scenario weather for 5ms {
    at 0.5ms set power.volts 3V over 4ms
    at 1ms ambient 65C over 3ms
}
"#;

/// When P0 changed, seen by `a`, and to what.
fn changes(d: &Design, seen: &[Seen]) -> Vec<(u64, bool)> {
    let a = d.part_by_path("a").unwrap() as u16;
    let x = d.def(a as usize).pin("X").unwrap() as i32;
    seen.iter().filter(|e| e.what == EDGE && e.part == a && e.detail / 2 == x).map(|e| (e.at, e.detail % 2 == 1)).collect()
}

/// Start of a cycle, counted from the moment the clock was set.
fn cycle(epoch: u64, clock: u64, n: u64) -> u64 {
    epoch + n * clock / 1000
}

#[test]
fn every_change_of_a_pin_arrives() {
    for clock in CLOCKS {
        let (d, image) = fake::bench(WATCHED, Some(fake::program("blink", &[("CYCLE", clock)])));
        let sc = fake::scenario(&d, "watch");
        let mut s = fake::witnessed(&image, &d, sc);
        run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
        let seen = changes(&d, &s.seen().unwrap()[0]);
        // The third instruction sets the clock; P0 goes high 6 cycles later.
        let epoch = CORE_STARTS + 2 * FIRST_CLOCK;
        let end = 5_000_000_000;
        let expected: Vec<(u64, bool)> = (0..)
            .flat_map(|turn| [(0, true), (5, false), (8, true), (11, false)].map(|(c, high)| (6 + 415 * turn + c, high)))
            .map(|(c, high)| (cycle(epoch, clock, c) + DELAY, high))
            .take_while(|e| e.0 <= end)
            .collect();
        assert!(expected.len() > 380);
        assert_eq!(seen, expected);
    }
}

#[test]
fn the_core_reads_what_is_there_at_that_moment() {
    let mut r = Random(7);
    for clock in CLOCKS {
        let (d, image) = fake::bench(WATCHED, Some(fake::program("copy", &[("CYCLE", clock)])));
        let hands = d.part_by_path("hands").unwrap();
        let mut sc = fake::scenario(&d, "watch").clone();
        // It reads at the start of cycle 6 and then every 8 cycles, writes 3 cycles later.
        let epoch = CORE_STARTS + 2 * FIRST_CLOCK;
        let read = |n: u64| cycle(epoch, clock, 6 + 8 * n);
        let mut level = false;
        let mut turns: Vec<(u64, bool)> = Vec::new();
        let mut n = 2;
        while read(n) < 4_900_000_000 {
            // At the very moment of a read, a picosecond before or after, or anywhere.
            let near = read(n) + [0, 1, r.below(8 * clock / 1000)][r.below(3) as usize] - r.below(2);
            level = !level;
            turns.push((near, level));
            n += 2 + r.below(20);
        }
        for (at, high) in &turns {
            let bytes = vec![(*high as u8) << 2];
            sc.steps.push(Step { at: (at - DELAY) as f64 * 1e-12, node: None, action: Action::Send { part: hands, bytes } });
        }
        let mut s = fake::witnessed(&image, &d, &sc);
        run_scenario(&mut s, &d, &sc, &RunOptions::default()).unwrap();
        let expected: Vec<(u64, bool)> = turns
            .iter()
            .map(|(at, high)| {
                let first = (0..).find(|n| read(*n) >= *at).unwrap();
                (cycle(epoch, clock, 6 + 8 * first + 3) + DELAY, *high)
            })
            .collect();
        assert!(expected.len() > 200);
        assert_eq!(changes(&d, &s.seen().unwrap()[0]), expected);
    }
}

/// The core is ahead of everything else, and what it measures is not late.
#[test]
fn the_core_measures_what_is_there_at_that_moment() {
    let (d, image) = fake::bench(WATCHED, Some(fake::program("sample", &[])));
    let r = fake::run(&image, &d, "weather");
    let line = |t: f64, from: f64, span: f64, a: f64, b: f64| a + (b - a) * ((t - from) / span).clamp(0.0, 1.0);
    let measured: Vec<_> = r.nodes[0].log.iter().filter(|l| l.part == "chip").collect();
    assert!(measured.len() > 190, "{}", measured.len());
    for m in measured {
        let (volts, rest) = m.text.split_once(" V, ").unwrap();
        let celsius: f64 = rest.strip_suffix(" C").unwrap().parse().unwrap();
        let (volts, delay) = (volts.parse::<f64>().unwrap(), 1e-9);
        assert!((volts - line(m.at, 0.5e-3 + delay, 4e-3, 5.0, 3.0)).abs() < 2e-9, "{m:?}");
        assert!((celsius - line(m.at, 1e-3, 3e-3, 25.0, 65.0)).abs() < 2e-9, "{m:?}");
    }
}

#[test]
fn an_interrupt_waits_for_the_end_of_its_block() {
    let (d, image) = fake::bench(WATCHED, Some(fake::program("count", &[])));
    let sc = fake::scenario(&d, "watch");
    let mut s = fake::witnessed(&image, &d, sc);
    run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
    // The timer is set in cycle 11; the loop of 40 cycles begins in cycle 16; the
    // handler turns P0 over after 4 cycles and takes 9.
    let (mut at, mut expected) = (16, Vec::new());
    for alarm in (1..).map(|k| 11 + 1000 * k) {
        while at < alarm {
            at += 40;
        }
        let t = CORE_STARTS + (at + 4) * FIRST_CLOCK + DELAY;
        if t > 5_000_000_000 {
            break;
        }
        expected.push((t, expected.len() % 2 == 0));
        at += 9;
    }
    assert_eq!(expected.len(), 39);
    assert_eq!(changes(&d, &s.seen().unwrap()[0]), expected);
}

#[test]
fn sleep_costs_nothing() {
    let (d, image) = fake::bench(WATCHED, Some(fake::program("sleep", &[])));
    let r = fake::run(&image, &d, "sleep");
    let f = &r.nodes[0].firmware[0];
    // 21 cycles to begin with, 18 for each interrupt, 20 for every tenth.
    let alarms = (800_000 - 80 - 1 - 11) / 8000;
    let cycles = 21 + 18 * (alarms - alarms / 10) + 20 * (alarms / 10);
    assert!((f.busy - cycles as f64 / 800_000.0).abs() < 1e-12, "{}", f.busy);
    assert_eq!(f.instructions, 15 + 10 * (alarms - alarms / 10) + 13 * (alarms / 10));
    assert_eq!((f.flash_bytes, f.flash_total), (1024, 0x4000));
    assert_eq!((f.ram_bytes, f.ram_total, f.stack_bytes), (0x100, 0x800, 0));
    // 300 uA from cycle 17 on.
    let chip = d.part_by_path("chip").unwrap();
    let expected = 300e-6 * (1.0 - (CORE_STARTS + 17 * FIRST_CLOCK) as f64 * 1e-12 / 0.1);
    assert!((r.nodes[0].parts[chip].avg_amps - expected).abs() < 1e-12);
}

/// What comes while the core goes to sleep wakes it when it is asleep, not before.
#[test]
fn woken_while_it_falls_asleep() {
    let device = WATCHED.replace("a.X -- chip.P0", "a.X -- chip.P1").replace("hands.C -- chip.P1", "hands.C -- chip.P0");
    let (d, image) = fake::bench(&device, Some(fake::program("nap", &[])));
    let hands = d.part_by_path("hands").unwrap();
    let mut s = fake::witnessed(&image, &d, fake::scenario(&d, "watch"));
    s.run_until(5e-6).unwrap();
    let kept = s.snapshot().unwrap();
    let (begins, ends) = (CORE_STARTS + 8 * FIRST_CLOCK, CORE_STARTS + 9 * FIRST_CLOCK);
    let near = [begins - 1, begins, begins + 1, ends - 1, ends, ends + 1];
    for at in (begins - 100_000..ends + 100_000).step_by(6_250).chain(near) {
        s.restore(&kept).unwrap();
        s.run_until((at - DELAY) as f64 * 1e-12).unwrap();
        s.send(None, hands, &[4]).unwrap();
        s.run_until(20e-6).unwrap();
        // P1 is written in the fifth cycle of the handler.
        let from = if at <= begins { begins } else { at.max(ends) };
        assert_eq!(changes(&d, &s.seen().unwrap()[0]), [(from + 4 * FIRST_CLOCK + DELAY, true)], "at {at}");
    }
}

/// A chip may have a console of its own. What it says there has the time of the
/// instruction, though the core is ahead of everything else.
#[test]
fn a_chip_that_talks() {
    let (d, image) = fake::bench(&WATCHED.replace("chip: Chip", "chip: LoudChip"), Some(fake::program("say", &[])));
    let chip = d.part_by_path("chip").unwrap();
    let mut sc = fake::scenario(&d, "watch").clone();
    (sc.nodes, sc.chain, sc.duration) = (2, Some(chip), 2e-3);
    let check = Expectation::Received { part: chip, text: "bc".into(), from: 0.0, by: 2e-3 };
    sc.expects = vec![Expect { node: Some(0), check, text: "bc".into(), origin: None }];
    let spoken = |n: u64| CORE_STARTS + (2 + 1000 * n) * FIRST_CLOCK;
    let run = |stops: &[u64]| {
        let mut s = fake::witnessed(&image, &d, &sc);
        s.begin(&d, &sc, &RunOptions::default()).unwrap();
        stops.iter().for_each(|t| s.run_until(*t as f64 * 1e-12).unwrap());
        s.run_until(sc.duration).unwrap();
        (s.finish().unwrap().checks, s.snapshot().unwrap().bytes().unwrap().to_vec(), s.seen().unwrap(), s.report().unwrap())
    };
    let whole = run(&[]);
    assert!((whole.0[0].at.unwrap() - spoken(2) as f64 * 1e-12).abs() < 1e-13, "{:?}", whole.0);
    assert_eq!(whole.3[0].consoles["chip"], "abcdefghijklmnop");
    // The next device reads it 100 us later.
    let read: Vec<(u64, u8)> = whole.2[1].iter().filter(|e| e.what == TYPE).map(|e| (e.at, e.detail as u8)).collect();
    let expected: Vec<(u64, u8)> = (0..16).map(|n| (spoken(n) + 100_000_000, b'a' + n as u8)).filter(|l| l.0 <= 2_000_000_000).collect();
    assert_eq!(read, expected);
    for t in [spoken(2) - 1, spoken(2), spoken(2) + 1, spoken(2) + 2 * FIRST_CLOCK] {
        assert!(run(&[t]) == whole, "cut at {t}");
    }
}

const DISPLAY: &str = r#"
use test/chip, test/display, passive, world/bench-supply
device Panel {
    net VDD 5V
    net GND ground
    chip: Chip
    chip.VDD -- VDD
    chip.VSS -- GND
    oled: Display
    oled.VDD -- VDD
    oled.VSS -- GND
    oled.SDA -- chip.P4
    oled.SCL -- chip.P5
    VDD -- rsda: Res(1k) -- chip.P4
    VDD -- rscl: Res(1k) -- chip.P5
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
    }
}
scenario refresh for 80ms { }
"#;

/// Byte n of picture k as tests/fake/programs/refresh.c sends it.
fn sent(k: usize, n: usize) -> u8 {
    (7 * n + 13 * k + n / 256) as u8
}

#[test]
fn a_refresh_loses_no_byte() {
    for (clock, quarters) in CLOCKS.into_iter().zip([[5, 2], [15, 6], [30, 12]]) {
        for quarter in quarters {
            let (d, image) = fake::bench(DISPLAY, Some(fake::program("refresh", &[("CYCLE", clock), ("QUARTER", quarter)])));
            let sc = fake::scenario(&d, "refresh");
            let mut s = fake::witnessed(&image, &d, sc);
            let r = run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap();
            let arrived: Vec<u8> = s.seen().unwrap()[0].iter().filter(|e| e.what == WRITE).map(|e| e.detail as u8).collect();
            let expected: Vec<u8> = (0..arrived.len()).map(|i| sent(i / 1024, i % 1024)).collect();
            assert!(arrived == expected, "bytes were lost");
            let hertz = 1e15 / (4 * quarter * clock) as f64;
            println!("{:.0} MHz, {:.0} kHz: {} bytes", 1e9 / clock as f64, hertz / 1e3, arrived.len());
            // Nine bits each and 40 cycles between two of them; no picture less than two.
            let slowest = 0.08 / (9.0 / hertz + 60.0 * clock as f64 * 1e-15);
            assert!(arrived.len() as f64 > slowest.max(2100.0) - 2.0, "{} bytes, not {slowest}", arrived.len());
            // P0 says that an acknowledge was missing.
            assert_eq!(r.nodes[0].nets[d.parts[0].pins[d.def(0).pin("P0").unwrap()].unwrap_or(d.ground)].edges, 0);
            assert!(r.nodes[0].log.iter().all(|l| !l.fault), "{:?}", r.nodes[0].log);

            let frame = r.nodes[0].frames.last().unwrap();
            assert_eq!((frame.at, frame.width, frame.height), (0.08, 128, 64));
            let (whole, begun) = (arrived.len() / 1024, arrived.len() % 1024);
            let shown = (0..1024).map(|n| if n < begun { sent(whole, n) } else { sent(whole - 1, n) });
            let pixels: Vec<u8> = shown.flat_map(|byte| (0..8).map(move |i| if byte >> (7 - i) & 1 == 1 { 255 } else { 0 })).collect();
            assert!(fake::pixels(frame) == pixels, "the picture is another one");
        }
    }
}

fn deep(depth: u64) -> SimReport {
    let (d, image) = fake::bench(WATCHED, Some(fake::program("deep", &[("DEPTH", depth)])));
    fake::run(&image, &d, "watch")
}

#[test]
fn a_stack_too_deep_is_a_fault() {
    let r = deep(0x700);
    assert!(r.passed);
    assert_eq!(r.nodes[0].firmware[0].stack_bytes, 0x700);
    let stack = |depth| {
        let r = deep(depth);
        (r.nodes[0].firmware[0].stack_bytes, fake::faults(&r.nodes[0]).len())
    };
    // Below the RAM as well, but far from there it is no stack any more.
    assert_eq!([0x800, 0x804, 0x10800].map(stack), [(0x800, 1), (0x804, 1), (0x10800, 1)]);
    assert_eq!(stack(0x10804), (0, 0));
    let r = deep(0x704);
    assert!(!r.passed);
    let (d, image) = fake::bench(WATCHED, Some(fake::program("deep", &[("DEPTH", 0x700)])));
    let mut s = started(&d, &image);
    s.run_until(1e-3).unwrap();
    s.reset_stats().unwrap();
    s.run_until(2e-3).unwrap();
    assert_eq!(used(&mut s).stack_bytes, 0);
    assert_eq!(fake::faults(&r.nodes[0]), ["chip: the stack reaches static data"]);
}

fn used(s: &mut Session) -> FirmwareUse {
    s.report().unwrap()[0].firmware[0]
}

/// It is found when the core comes back, which must not depend on the cuts.
#[test]
fn a_stack_that_grows() {
    let (d, image) = fake::bench(WATCHED, Some(fake::program("dig", &[])));
    // The fifth step is one too many.
    let step = (CORE_STARTS + 5000 * FIRST_CLOCK) as f64 * 1e-12;
    let run = |stops: &[f64]| {
        let mut s = started(&d, &image);
        stops.iter().for_each(|t| s.run_until(*t).unwrap());
        s.run_until(5e-3).unwrap();
        s
    };
    let mut s = run(&[]);
    let whole = s.report().unwrap();
    let stops: Vec<f64> = (0..400).map(|i| step - 4e-6 + i as f64 * 1e-8).collect();
    assert_eq!(run(&stops).report().unwrap(), whole);
    assert_eq!(fake::faults(&whole[0]), ["chip: the stack reaches static data"]);
    // The two witnesses are never silent for long.
    let at = whole[0].log.iter().find(|l| l.fault).unwrap().at;
    assert!(at < step && at > step - 1.7e-6, "{at}, not {step}");
    assert_eq!(used(&mut s).stack_bytes, 0x6f0 + 20 * 4);
    // Still in use, though nobody has touched the stack pointer since.
    s.reset_stats().unwrap();
    s.run_until(6e-3).unwrap();
    assert_eq!(used(&mut s).stack_bytes, 0x6f0 + 20 * 4);
}

/// It has the time of the last event, so it stands before what the core has said since,
/// and behind what was said at that event.
#[test]
fn a_fault_that_is_found_late() {
    let (d, image) = fake::bench(&WATCHED.replace("a.X -- chip.P0", "a.X -- b.OUT"), Some(fake::program("sink", &[])));
    let run = |stops: &[u64]| {
        let mut s = started(&d, &image);
        stops.iter().for_each(|t| s.run_until(*t as f64 * 1e-12).unwrap());
        s.run_until(1e-3).unwrap();
        s.report().unwrap()
    };
    let whole = run(&[]);
    let log = &whole[0].log;
    let fault = log.iter().position(|l| l.fault).unwrap();
    assert!(log.is_sorted_by(|a, b| a.at <= b.at));
    assert_eq!(log[fault].text, "the stack reaches static data");
    assert!(log[fault - 1].text.starts_with("edge") && log[fault - 1].at == log[fault].at, "{:?}", log[fault - 1]);
    let measured: Vec<usize> = (0..log.len()).filter(|i| log[*i].part == "chip" && *i != fault).collect();
    assert_eq!(measured.len(), 20);
    // The core has said this before anybody looked at its stack.
    assert!(fault < measured[4]);
    let stops: Vec<u64> = (0..2000).map(|i| CORE_STARTS + i * 10_000).collect();
    assert_eq!(run(&stops), whole);

    // Whatever comes from outside is an event, but not if somebody only looks. The step
    // begins one cycle before it is measured; this is half a nanosecond earlier, so that
    // nothing that follows from the event comes between.
    let event = log[fault].at;
    let later = ((log[measured[4]].at * 1e12).round() - FIRST_CLOCK as f64 - 500.0) * 1e-12;
    assert!(event < later);
    let after = |what: &dyn Fn(&mut Session) -> Result<(), Diag>| {
        let mut s = started(&d, &image);
        s.run_until(later).unwrap();
        what(&mut s).unwrap();
        s.run_until(1e-3).unwrap();
        let log = s.report().unwrap().remove(0).log;
        log.into_iter().find(|l| l.fault).unwrap().at
    };
    let vdd = d.nets.iter().position(|n| n.name == "VDD").unwrap();
    assert_eq!(after(&|s| s.ambient(None, 25.0, 0.0)), later);
    assert_eq!(after(&|s| s.inject(None, vdd, Injection::None)), later);
    assert_eq!(after(&|s| s.hold_core(None, false)), later);
    assert_eq!(after(&|s| s.reset_stats()), event);
    assert_eq!(after(&|s| s.volts(0, vdd).and(s.snapshot()).and(s.report()).map(|_| ())), event);
}

#[test]
fn a_core_that_never_sleeps() {
    let (d, image) = fake::bench(WATCHED, Some(fake::program("blink", &[])));
    let mut s = started(&d, &image);
    // One cycle into a turn, so that 4 of its 211 instructions are done: the one
    // that moves P0, and three behind it that nobody can notice.
    let turn = |n: u64| cycle(CORE_STARTS + 2 * FIRST_CLOCK, CLOCKS[0], 6 + 415 * n + 1) as f64 * 1e-12;
    s.run_until(turn(10)).unwrap();
    let start = CORE_STARTS as f64 * 1e-12;
    let f = used(&mut s);
    assert_eq!(f.instructions, 6 + 10 * 211 + 4);
    assert!((f.busy - (turn(10) - start) / turn(10)).abs() < 1e-12, "{}", f.busy);

    s.reset_stats().unwrap();
    s.run_until(turn(30)).unwrap();
    let f = used(&mut s);
    assert_eq!((f.instructions, f.busy), (20 * 211, 1.0));

    // The supply goes for a millisecond in the middle of its work.
    s.reset_stats().unwrap();
    s.pulse(None, d.part_by_path("power").unwrap(), "volts", 0.0, 1e-3).unwrap();
    s.run_until(turn(30) + 2e-3).unwrap();
    let busy = used(&mut s).busy;
    let delay = DELAY as f64 * 1e-12;
    assert!((busy - (delay + 1e-3 - start) / 2e-3).abs() < 1e-12, "{busy}");
}

fn started(d: &Design, image: &Image) -> Session {
    fake::start(image, d, fake::scenario(d, "watch"))
}

#[test]
fn a_blank_chip_waits_for_its_program() {
    let (d, image) = fake::bench(WATCHED, Some(fake::program("blink", &[])));
    let p0 = d.nets.iter().position(|n| n.pins.iter().any(|p| d.parts[p.part].path == "chip" && d.def(p.part).pins[p.pin].name == "P0"));
    let edges = |s: &mut Session| s.report().unwrap()[0].nets[p0.unwrap()].edges;
    // Held before power-up, and while it runs.
    let mut s = started(&d, &image);
    s.hold_core(None, true).unwrap();
    s.run_until(1e-3).unwrap();
    assert_eq!(edges(&mut s), 0);
    assert_eq!(s.report().unwrap()[0].firmware[0].instructions, 0);
    s.hold_core(None, false).unwrap();
    s.run_until(1.5e-3).unwrap();
    // The same as after power-up, 1 ms later: 490 us of blinking, 51.875 us a turn.
    assert_eq!(edges(&mut s), 4 * 9 + 4);
    s.hold_core(Some(0), true).unwrap();
    s.hold_core(Some(0), true).unwrap();
    s.run_until(3e-3).unwrap();
    assert_eq!(edges(&mut s), 4 * 9 + 4);
    s.hold_core(Some(0), false).unwrap();
    s.run_until(3.03e-3).unwrap();
    assert_eq!(edges(&mut s), 4 * 9 + 4 + 4);
}

/// The cycle in which `keep.c` writes the flash: before it come four instructions of one cycle, and two stores and a load
/// of two.
const TOLD: u64 = 10;

/// What a program writes behind itself is there after a loss of the supply, in this device alone,
/// and a snapshot has it. The core stands still for as long as it takes.
#[test]
fn flash_that_is_written() {
    let (d, image) = fake::bench(WATCHED, Some(fake::program("keep", &[])));
    let mut sc = fake::scenario(&d, "watch").clone();
    sc.nodes = 2;
    let mut s = fake::witnessed(&image, &d, &sc);
    let power = d.part_by_path("power").unwrap();
    let off = |s: &mut Session, until: f64| {
        s.pulse(Some(0), power, "volts", 0.0, 1e-3).unwrap();
        s.run_until(until).unwrap();
    };
    let kept = |s: &mut Session| {
        let of = |n: &NodeReport| fake::log(n).into_iter().filter(|l| l.contains("keeps")).collect::<Vec<_>>();
        s.report().unwrap().iter().map(of).collect::<Vec<_>>()
    };
    let says = |n: &[u32]| n.iter().map(|n| format!("chip: keeps {n}")).collect::<Vec<_>>();
    s.run_until(1e-3).unwrap();
    // It is told of the store before the two cycles of that are over.
    let epoch = CORE_STARTS;
    let told = cycle(epoch, CLOCKS[0], TOLD);
    assert_eq!(changes(&d, &s.seen().unwrap()[0]), [(cycle(told + 100_000_000, CLOCKS[0], 2) + DELAY, true)]);
    off(&mut s, 3e-3);
    let snapshot = s.snapshot().unwrap();
    off(&mut s, 5e-3);
    assert_eq!(kept(&mut s), [says(&[1, 2, 3]), says(&[1])]);
    s.restore(&snapshot).unwrap();
    off(&mut s, 5e-3);
    assert_eq!(kept(&mut s), [says(&[1, 2, 3]), says(&[1])]);

    // A package that allows none.
    let (d, image) = fake::bench(WATCHED, Some(fake::program("keep", &[("PAGES", 0)])));
    let r = fake::run(&image, &d, "watch");
    let wrong = "chip: 4 bytes of the flash at 0x00003ffc are written: firmware that replaces a part of itself is not modelled";
    assert_eq!(fake::faults(&r.nodes[0]), [wrong]);
}

/// While the flash is busy the core stands, and nothing else: what the model does in the same callback happens then, and
/// its alarms come in time.
#[test]
fn time_stands_in_the_callback_that_writes_the_flash() {
    let (d, image) = fake::bench(WATCHED, Some(fake::program("keep", &[("ALARM", 80)])));
    let r = fake::run(&image, &d, "watch");
    let told = cycle(CORE_STARTS, CLOCKS[0], TOLD);
    let alarm = cycle(CORE_STARTS, CLOCKS[0], 5 + 80);
    let said: Vec<String> = fake::log(&r.nodes[0]).into_iter().filter(|l| l.contains("waits") || l.contains("alarm")).collect();
    assert_eq!(said, [format!("chip: waits from {told}"), format!("chip: alarm at {alarm}")]);
}

/// A model that lets its core leap while that runs would act in the future from then on, and take the circuit along.
#[test]
fn a_core_does_not_leap_within_a_run() {
    let (d, image) = fake::bench(WATCHED, Some(fake::program("leap", &[])));
    let mut s = fake::witnessed(&image, &d, fake::scenario(&d, "watch"));
    let e = s.run_until(1e-3).unwrap_err();
    let said = "`chip`: nh_core_resume() 200 us ahead while its program runs; ask for nh_wake_at() and do it there";
    assert!(e.message.contains(said), "{e:?}");
}

/// What the chip did to its pins ends when it is held, and it begins like after
/// power-up: with the levels that are there.
#[test]
fn a_held_chip_lets_go() {
    let (d, image) = fake::bench(WATCHED, Some(fake::program("hold", &[])));
    let chip = d.part_by_path("chip").unwrap();
    let pin = |name: &str| d.def(chip).pin(name).unwrap();
    let net = |name: &str| d.parts[chip].pins[pin(name)].unwrap();
    let mut s = fake::witnessed(&image, &d, fake::scenario(&d, "watch"));
    // Weaker than anything the chip does, so that it shows when it does nothing.
    for name in ["P0", "P1"] {
        s.inject(None, net(name), Injection::Source { volts: 0.0, ohms: 1e6 }).unwrap();
    }
    s.run_until(1e-3).unwrap();
    let state = |s: &mut Session| {
        s.reset_stats().unwrap();
        s.run_until(s.now() + 1e-3).unwrap();
        let amps = s.report().unwrap()[0].parts[chip].avg_amps;
        (s.volts(0, net("P0")).unwrap(), s.volts(0, net("P1")).unwrap(), (amps * 1e9).round())
    };
    let events = |s: &mut Session, since: usize| -> Vec<(u8, i32)> {
        s.seen().unwrap()[0][since..].iter().filter(|e| e.part as usize == chip).map(|e| (e.what, e.detail)).collect()
    };
    assert_eq!(state(&mut s), (5.0, 5.0, 2e7));
    s.hold_core(None, true).unwrap();
    assert_eq!(state(&mut s), (0.0, 0.0, 0.0));
    s.send(None, d.part_by_path("hands").unwrap(), &[4]).unwrap();
    s.run_until(s.now() + 1e-6).unwrap();
    let since = s.seen().unwrap()[0].len();
    s.hold_core(None, true).unwrap();
    assert_eq!(events(&mut s, since), []);
    s.hold_core(None, false).unwrap();
    assert_eq!(events(&mut s, since), [(OFF, 0), (ON, 0), (EDGE, 2 * pin("P1") as i32 + 1)]);
    s.run_until(s.now() + 1e-3).unwrap();
    assert_eq!(state(&mut s), (5.0, 5.0, 2e7));
}

/// Its transistor is off when it is told to be high.
#[test]
fn an_open_drain_only_pulls_down() {
    let source = WATCHED.replace("    harness {", "    VDD -- up: Res(10k) -- chip.P6\n    harness {");
    let source = source.replace("hands: Hands", "hands: Hands(3V)\n        hands.A -- chip.P6");
    let (d, image) = fake::bench(&source, None);
    let net = d.parts[d.part_by_path("up").unwrap()].pins[1].unwrap();
    let mut s = started(&d, &image);
    for (byte, volts) in [(1, 5.0), (0, 0.0), (16, 5.0), (0, 0.0), (1, 5.0)] {
        s.send(None, d.part_by_path("hands").unwrap(), &[byte]).unwrap();
        s.run_until(s.now() + 1e-6).unwrap();
        assert_eq!(s.volts(0, net).unwrap(), volts, "after {byte}");
    }
}

/// Mistakes of a translator or of the model of a chip have names.
#[test]
fn a_processor_that_breaks_down() {
    let words = |code: Code| {
        let (d, image) = fake::bench(WATCHED, Some(code));
        started(&d, &image).run_until(1e-3).unwrap_err().message
    };
    let clock = "the simulation died: `chip`: nh_core_clock() with a period of 0 fs and 0 wait states";
    assert_eq!(words(fake::program("blink", &[("CYCLE", 0)])), clock);
    let text = r#"
        #include "nh_cpu.h"
        static const uint8_t flash[4];
        static void run(nh_part *p, void *state) { (void)p, (void)state; }
        const nh_firmware nh_image = {.flash = flash, .flash_base = 0x40, .ram_size = 4, .run = run};
    "#;
    let with = |text: String| {
        let mut code = fake::program("idle", &[]);
        code.files.last_mut().unwrap().1 = text;
        words(code)
    };
    assert_eq!(with(text.into()), "the simulation died: `chip`: the translated firmware stands still at 0x00000040");
    // An instruction that makes the core wait, twice, as saving the registers for floating point does in
    // front of the first instruction of a handler: cycle 0 again, but a later one.
    let waits = "nh_cpu *c = state; if (c->pc < 0x48) c->pc += 4, nh_core_resume(p, NH_US); else c->budget = 0;";
    let mut code = fake::program("idle", &[]);
    code.files.last_mut().unwrap().1 = text.replace("(void)p, (void)state;", waits);
    let (d, image) = fake::bench(WATCHED, Some(code));
    started(&d, &image).run_until(1e-3).unwrap();
    let cached = text.replace(".run = run", ".run = run, .cache = 64");
    assert_eq!(with(cached), "the simulation died: `chip`: nh_core_resume() before nh_core_cache()");
    let cached = text.replace(".run = run", ".run = run, .data_cache = 64");
    assert_eq!(with(cached), "the simulation died: `chip`: nh_core_resume() before nh_core_data_cache()");
}

#[test]
fn a_device_without_firmware() {
    let (d, image) = fake::bench(WATCHED, None);
    let r = fake::run(&image, &d, "watch");
    assert!(r.passed);
    let f = r.nodes[0].firmware.first();
    assert!(f.is_none(), "{f:?}");
}
