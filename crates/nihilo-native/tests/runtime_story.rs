//! Every expectation, every action and every injection: the case that holds, the
//! one that just fails, and what the report says. Windows close before anything
//! else happens at a moment and open after it, so both ends are tried to the
//! picosecond.

mod fake;

use nihilo_ir::{Action, Colors, Design, Expect, Expectation, NetId, PartId, Picture, Range, Rgb, Scenario, SimReport, Step};
use nihilo_native::{Image, Injection, RunOptions, Session, run_scenario};

const STAGE: &str = r#"
use test/chip, test/witness, test/button, test/display, test/terminal, passive, world/bench-supply
device Stage {
    net VDD 5V
    net GND ground
    net KEY
    net OUT
    net ECHO
    net TAP
    chip: Chip
    chip.VDD -- VDD
    chip.VSS -- GND
    w: Witness(1ms)
    w.VDD -- VDD
    w.VSS -- GND
    w.X -- KEY
    w.OUT -- OUT
    v: Witness(1s)
    v.VDD -- VDD
    v.VSS -- GND
    v.X -- OUT
    v.Y -- TAP
    VDD -- rkey: Res(10k) -- KEY -- key: Button -- GND
    VDD -- rtop: Res(1k) -- TAP -- rlow: Res(10k) -- GND
    sign: Sign
    sign.VDD -- VDD
    sign.VSS -- GND
    oled: Display
    oled.VDD -- VDD
    oled.VSS -- GND
    lamp: Sign
    lamp.VDD -- VDD
    lamp.VSS -- GND
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        modem: Modem
        modem.VDD -- VDD
        modem.GND -- GND
        // It hears itself.
        term: Terminal
        term.GND -- GND
        term.TX -- ECHO
        term.RX -- ECHO
    }
}
scenario stage for 100ms {
    at 10ms press key for 5ms
    at 20ms set sign.lamps 7
    at 20ms set lamp.color 16744448         // #ff8000
    at 30ms send term "hello"
    at 40ms set sign.lamps 9
    at 40ms set lamp.color 2097408          // #200100
    at 50ms set power.volts 4V over 10ms
    at 62ms pulse sign.lamps 30 for 6ms
    at 62ms pulse lamp.color 255 for 6ms
}
scenario empty for 100ms { }
"#;

const MS: f64 = 1e-3;
const NS: f64 = 1e-9;
const PS: f64 = 1e-12;

fn stage(program: &str) -> (Design, Image) {
    fake::bench(STAGE, Some(fake::program(program, &[])))
}

fn part(d: &Design, name: &str) -> PartId {
    d.part_by_path(name).unwrap()
}

fn net(d: &Design, name: &str) -> NetId {
    d.nets.iter().position(|n| n.name == name).unwrap()
}

/// What an expectation has to come to: whether it holds, what was measured, and
/// when that was clear.
type Verdict = (bool, &'static str, Option<f64>);

fn judge(d: &Design, image: &Image, until: f64, cases: Vec<(Expectation, Verdict)>) -> SimReport {
    let mut sc = fake::scenario(d, "stage").clone();
    let expect = |(i, (check, _)): (usize, &(Expectation, Verdict))| Expect {
        node: None,
        check: check.clone(),
        text: format!("number {i}"),
        origin: None,
    };
    sc.expects = cases.iter().enumerate().map(expect).collect();
    let run = |resets: &[f64]| {
        let mut s = fake::start(image, d, &sc);
        s.begin(d, &sc, &RunOptions::default()).unwrap();
        for t in resets.iter().filter(|t| **t < until) {
            s.run_until(*t).unwrap();
            s.reset_stats().unwrap();
        }
        s.run_until(until).unwrap();
        s.finish().unwrap()
    };
    let r = run(&[]);
    // Whoever begins the statistics anew changes nothing for the expectations.
    let ends = cases.iter().filter_map(|(_, (.., at))| *at);
    let mut resets: Vec<f64> = ends.chain((0..12).map(|i| i as f64 * 8.7e-3)).collect();
    resets.sort_by(f64::total_cmp);
    assert_eq!(run(&resets).checks, r.checks);
    assert_eq!(r.checks.len(), cases.len());
    for (i, (c, (check, (passed, measured, at)))) in r.checks.iter().zip(&cases).enumerate() {
        assert_eq!((&c.text, c.node), (&format!("number {i}"), 0));
        assert_eq!((c.passed, c.measured.as_str()), (*passed, *measured), "{check:?}");
        let near = |a: f64, b: f64| (a - b).abs() < 1e-13;
        assert!(c.at.is_some() == at.is_some() && at.is_none_or(|at| near(at, c.at.unwrap())), "{check:?}: {:?}", c.at);
    }
    assert_eq!(r.passed, cases.iter().all(|c| c.1.0));
    r
}

#[test]
fn volts() {
    let (d, image) = stage("idle");
    let (vdd, key) = (net(&d, "VDD"), net(&d, "KEY"));
    let volts = |net, min, max, from, to| Expectation::Volts { net, range: Range::new(min, max), from, to };
    // The key shows 1 ns after it is pressed at 10 ms and let go at 15 ms.
    let (down, up) = (10.0 * MS + NS, 15.0 * MS + NS);
    judge(
        &d,
        &image,
        0.1,
        vec![
            // Limits belong to the range.
            (volts(vdd, 5.0, 5.0, MS, 50.0 * MS), (true, "5V", Some(50.0 * MS))),
            (volts(vdd, 0.0, 4.999, MS, 50.0 * MS), (false, "5V", Some(50.0 * MS))),
            // The supply falls by 0.1 V each millisecond from 50 ms on.
            (volts(vdd, 4.5, 5.0, MS, 55.0 * MS + NS), (true, "4.5V..5V", Some(55.0 * MS + NS))),
            (volts(vdd, 4.0, 4.0, 60.0 * MS + NS, 0.1), (true, "4V", Some(0.1))),
            // A window closes before what happens at its end, and opens after what
            // happens at its beginning.
            (volts(key, 5.0, 5.0, MS, down), (true, "5V", Some(down))),
            (volts(key, 5.0, 5.0, MS, down + PS), (false, "0V..5V", Some(down + PS))),
            (volts(key, 0.0, 0.0, down, up), (true, "0V", Some(up))),
            (volts(key, 0.0, 0.0, down - PS, up), (false, "0V..5V", Some(up))),
            (volts(key, 0.0, 0.0, down, up + PS), (false, "0V..5V", Some(up + PS))),
            // Only half of it: the lower limit does not count.
            (volts(key, f64::NEG_INFINITY, 5.0, MS, up), (true, "0V..5V", Some(up))),
            (volts(key, 0.1, f64::INFINITY, MS, up), (false, "0V..5V", Some(up))),
        ],
    );
    // A microvolt beside a limit is no more than the simulation knows. Behind that it lies outside, and four digits would
    // hide it.
    let judged = |nanoseconds: f64| {
        let mut sc = fake::scenario(&d, "stage").clone();
        let check = volts(vdd, 4.5, 5.0, MS, 55.0 * MS + nanoseconds * NS);
        sc.expects = vec![Expect { node: None, check, text: String::new(), origin: None }];
        run_scenario(&mut fake::start(&image, &d, &sc), &d, &sc, &RunOptions::default()).unwrap().checks.remove(0)
    };
    assert!(judged(2.0).passed);
    let c = judged(21.0);
    assert!(!c.passed);
    let low: f64 = c.measured.split_once("V..").unwrap().0.parse().unwrap();
    assert!((low - 4.499998).abs() < 1e-12, "{}", c.measured);
}

#[test]
fn amps() {
    let (d, image) = stage("sleep");
    let chip = part(&d, "chip");
    let amps = |min, max, from, to| Expectation::Amps { part: chip, range: Range::new(min, max), from, to };
    // 300 uA from the 18th cycle of the program on.
    let on = NS + 10e-6 + 17.0 * 125e-9;
    judge(
        &d,
        &image,
        0.1,
        vec![
            (amps(299.9e-6, 300.1e-6, MS, 50.0 * MS), (true, "300uA", Some(50.0 * MS))),
            (amps(0.0, 299.9e-6, MS, 50.0 * MS), (false, "300uA", Some(50.0 * MS))),
            // The average, not the peak.
            (amps(149.9e-6, 150.1e-6, 0.0, 2.0 * on), (true, "150uA", Some(2.0 * on))),
            (amps(0.0, 149.9e-6, 0.0, 2.0 * on), (false, "150uA", Some(2.0 * on))),
            (amps(74.9e-6, 75.1e-6, on - 3.0 * NS, on + NS), (true, "75uA", Some(on + NS))),
            (amps(0.0, 0.0, 0.0, on), (true, "0A", Some(on))),
        ],
    );
}

#[test]
fn transitions() {
    let (d, image) = stage("idle");
    let (out, key) = (net(&d, "OUT"), net(&d, "KEY"));
    // The witness turns its output over 2 ns after every millisecond; odd ones up.
    let turn = |k: f64| k * MS + 2.0 * NS;
    let hertz = |min, max, from, to| Expectation::Frequency { net: out, range: Range::new(min, max), from, to };
    let rises = |net, count, from, to| Expectation::Pulses { net, range: Range::new(count, count), from, to };
    judge(
        &d,
        &image,
        0.1,
        vec![
            // Those at 3, 4 and 5 ms: the two at the ends are outside.
            (hertz(375.0, 375.0, turn(2.0), turn(6.0)), (true, "375Hz", Some(turn(6.0)))),
            (hertz(0.0, 375.0, turn(2.0), turn(6.0) + PS), (false, "500Hz", Some(turn(6.0) + PS))),
            (hertz(0.0, 375.0, turn(2.0) - PS, turn(6.0)), (false, "500Hz", Some(turn(6.0)))),
            (hertz(500.0, 500.0, 10.0 * MS, 90.0 * MS), (true, "500Hz", Some(90.0 * MS))),
            (rises(out, 2.0, turn(2.0), turn(6.0)), (true, "2", Some(turn(6.0)))),
            (rises(out, 2.0, turn(2.0), turn(7.0)), (true, "2", Some(turn(7.0)))),
            (rises(out, 2.0, turn(2.0), turn(7.0) + PS), (false, "3", Some(turn(7.0) + PS))),
            (rises(out, 50.0, 0.0, 0.1), (true, "50", Some(0.1))),
            (rises(key, 1.0, 0.0, 0.1), (true, "1", Some(0.1))),
            (rises(key, 1.0, 0.0, 15.0 * MS + NS), (false, "0", Some(15.0 * MS + NS))),
        ],
    );
}

#[test]
fn pixels() {
    let (d, image) = stage("idle");
    let lit = |name: &str, min, max, by| Expectation::Lit { part: part(&d, name), range: Range::new(min, max), from: 0.0, by };
    let all = |min, max, from, to| Expectation::LitThroughout { part: part(&d, "sign"), range: Range::new(min, max), from, to };
    let since = |from, min, max| {
        let by = Some(60.0 * MS);
        Expectation::Lit { part: part(&d, "sign"), range: Range::new(min, max), from, by }
    };
    let most = f64::INFINITY;
    judge(
        &d,
        &image,
        0.1,
        vec![
            // Looks at 0, 10 and 20 ms; what is set then is seen.
            (lit("sign", 7.0, 7.0, Some(20.0 * MS)), (true, "7 pixels at 20ms", Some(20.0 * MS))),
            (lit("sign", 7.0, 7.0, Some(20.0 * MS - PS)), (false, "0 pixels", Some(20.0 * MS - PS))),
            (lit("sign", 9.0, most, Some(45.0 * MS)), (true, "9 pixels at 40ms", Some(40.0 * MS))),
            (lit("sign", 10.0, most, Some(45.0 * MS)), (false, "0..9 pixels", Some(45.0 * MS))),
            // 30 lamps are on from 62 to 68 ms, when nobody looks.
            (lit("sign", 30.0, most, Some(0.1)), (false, "0..9 pixels", Some(0.1))),
            (lit("sign", 30.0, most, Some(65.0 * MS)), (true, "30 pixels at 65ms", Some(65.0 * MS))),
            // From some moment on: what was there before does not count, what is there at once does.
            (since(30.0 * MS, 0.0, 0.0), (false, "7..9 pixels", Some(60.0 * MS))),
            (since(30.0 * MS, 9.0, 9.0), (true, "9 pixels at 40ms", Some(40.0 * MS))),
            (since(20.0 * MS, 7.0, 7.0), (true, "7 pixels at 20ms", Some(20.0 * MS))),
            // Without a time: at the end.
            (lit("sign", 9.0, 9.0, None), (true, "9 pixels", Some(0.1))),
            (lit("sign", 0.0, 8.0, None), (false, "9 pixels", Some(0.1))),
            (lit("oled", 0.0, 0.0, None), (true, "0 pixels", Some(0.1))),
            (lit("oled", 1.0, most, None), (false, "0 pixels", Some(0.1))),
            (lit("oled", 0.0, 0.0, Some(MS)), (true, "0 pixels at 0s", Some(0.0))),
            // During a window: at both ends and every 10 ms between them.
            (all(0.0, 0.0, 0.0, 20.0 * MS - PS), (true, "0 pixels", Some(20.0 * MS - PS))),
            (all(0.0, 0.0, 0.0, 20.0 * MS), (false, "7 pixels at 20ms", Some(20.0 * MS))),
            (all(7.0, 9.0, 20.0 * MS, 60.0 * MS), (true, "7..9 pixels", Some(60.0 * MS))),
            (all(0.0, 7.0, 5.0 * MS, 0.1), (false, "9 pixels at 45ms", Some(45.0 * MS))),
            (all(0.0, 9.0, 5.0 * MS, 0.1), (false, "30 pixels at 65ms", Some(65.0 * MS))),
        ],
    );
}

/// A picture of 8 columns, or of as many as are said, painted by hand.
fn painted(columns: u32, rows: u32, point: impl Fn(usize) -> [u8; 3]) -> Box<Picture> {
    let pixels: Vec<u8> = (0..(columns * rows) as usize).flat_map(point).collect();
    Box::new(Picture { file: "wanted.png".into(), width: columns, height: rows, pixels: nihilo_ir::base64::encode(&pixels) })
}

/// The first so many lamps of a sign, red, green and blue by turns, as bright as a picture can be.
fn lamps(on: usize) -> Box<Picture> {
    painted(8, 4, |i| [0, 1, 2].map(|color| if i < on && i % 3 == color { 255 } else { 0 }))
}

#[test]
fn pictures() {
    let (d, image) = stage("idle");
    let none = Range::new(f64::NEG_INFINITY, 0.0);
    let on = |name: &str, picture, by| Expectation::Shows { part: part(&d, name), picture, differ: none, from: 0.0, by };
    let some =
        |n, picture, by| Expectation::Shows { part: part(&d, "sign"), picture, differ: Range::new(f64::NEG_INFINITY, n), from: 0.0, by };
    let all = |n, picture, from, to| {
        let differ = Range::new(f64::NEG_INFINITY, n);
        Expectation::ShowsThroughout { part: part(&d, "sign"), picture, differ, from, to }
    };
    let plain = |r, g, b| painted(8, 4, |_| [r, g, b]);
    let r = judge(
        &d,
        &image,
        0.1,
        vec![
            (some(0.0, lamps(7), Some(20.0 * MS)), (true, "no point differs at 20ms", Some(20.0 * MS))),
            (some(0.0, lamps(7), Some(20.0 * MS - PS)), (false, "7 points differ, all in 7 x 1 from 0 0", Some(20.0 * MS - PS))),
            // The eighth lamp is the last of the first row, the ninth the first of the second.
            (some(0.0, lamps(7), None), (false, "2 points differ, all in 8 x 2 from 0 0", Some(0.1))),
            (some(1.0, lamps(7), None), (false, "2 points differ, all in 8 x 2 from 0 0", Some(0.1))),
            (some(2.0, lamps(7), None), (true, "2 points differ, all in 8 x 2 from 0 0", Some(0.1))),
            (some(0.0, lamps(8), None), (false, "1 point differs, the one 0 from the left and 1 from the top", Some(0.1))),
            (on("sign", painted(8, 4, |_| [0; 3]), Some(0.0)), (false, "it was never on", Some(0.0))),
            (some(0.0, lamps(1), Some(MS)), (false, "1 point differs, the one 0 from the left and 0 from the top", Some(MS))),
            (some(0.0, lamps(9), None), (true, "no point differs", Some(0.1))),
            // However many may differ: another size is another picture.
            (some(99.0, painted(4, 8, |_| [0; 3]), None), (false, "it has 8 x 4 points, wanted.png 4 x 8", Some(0.1))),
            (on("oled", painted(128, 64, |_| [0; 3]), None), (true, "no point differs", Some(0.1))),
            // A tenth of the full scale is 25.5, and a display may be dark: #200100 is red.
            (on("lamp", plain(255, 128, 0), Some(20.0 * MS)), (true, "no point differs at 20ms", Some(20.0 * MS))),
            (on("lamp", plain(255, 103, 25), Some(20.0 * MS)), (true, "no point differs at 20ms", Some(20.0 * MS))),
            (on("lamp", plain(255, 102, 0), Some(20.0 * MS)), (false, "32 points differ, all in 8 x 4 from 0 0", Some(20.0 * MS))),
            (on("lamp", plain(255, 0, 0), None), (true, "no point differs", Some(0.1))),
            (all(0.0, lamps(7), 20.0 * MS, 40.0 * MS - PS), (true, "no point differs", Some(40.0 * MS - PS))),
            (all(0.0, lamps(7), 20.0 * MS, 0.1), (false, "2 points differ, all in 8 x 2 from 0 0 at 40ms", Some(40.0 * MS))),
            (all(2.0, lamps(7), 20.0 * MS, 60.0 * MS), (true, "2 points differ, all in 8 x 2 from 0 0", Some(60.0 * MS))),
            (all(0.0, lamps(9), 45.0 * MS, 0.1), (false, "21 points differ, all in 8 x 3 from 0 1 at 65ms", Some(65.0 * MS))),
        ],
    );
    // Counted once more from the last picture, by other code: see the third, the sixth and the ninth of the promises.
    let last = |name: &str| r.nodes[0].frames.iter().rfind(|f| f.part == part(&d, name)).unwrap();
    assert_eq!(lamps(7).differing(last("sign")), Some(vec![7, 8]));
    assert_eq!(lamps(8).differing(last("sign")), Some(vec![8]));
    assert_eq!((lamps(9).differing(last("sign")), plain(255, 0, 0).differing(last("lamp"))), (Some(vec![]), Some(vec![])));
    assert_eq!(painted(4, 8, |_| [0; 3]).differing(last("sign")), None);
    // What was wrong is among the pictures, though nobody else looked while the lamps were on.
    let sign = part(&d, "sign");
    let seen = r.nodes[0].frames.iter().find(|f| f.part == sign && (f.at - 65.0 * MS).abs() < 1e-9).expect("a picture of it");
    assert_eq!(seen.bytes().unwrap().iter().filter(|v| **v != 0).count(), 30);
}

const GREY: &str = r#"
use test/display, world/bench-supply
device Stage {
    net VDD 5V
    net GND ground
    sign: Sign
    sign.VDD -- VDD
    sign.VSS -- GND
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
    }
}
scenario stage for 100ms {
    at 0s set sign.grey 1
    at 20ms set sign.lamps 9
}
"#;

/// Lamps 0, 3 and 6 shine on it. More than half as bright as the brightest makes a point of the picture a lit one, whatever its colour.
#[test]
fn pictures_without_colours() {
    let (d, image) = fake::bench(GREY, None);
    let shows = |light: [u8; 3], dark: [u8; 3]| Expectation::Shows {
        part: part(&d, "sign"),
        picture: painted(8, 4, |i| if [0, 3, 6].contains(&i) { light } else { dark }),
        differ: Range::new(f64::NEG_INFINITY, 0.0),
        from: 0.0,
        by: None,
    };
    judge(
        &d,
        &image,
        0.1,
        vec![
            (shows([255; 3], [0; 3]), (true, "no point differs", Some(0.1))),
            (shows([255; 3], [127; 3]), (true, "no point differs", Some(0.1))),
            (shows([255; 3], [128; 3]), (false, "29 points differ, all in 8 x 4 from 0 0", Some(0.1))),
            (shows([80; 3], [40; 3]), (true, "no point differs", Some(0.1))),
            (shows([0, 0, 255], [0, 127, 0]), (true, "no point differs", Some(0.1))),
            (shows([0; 3], [0; 3]), (false, "3 points differ, all in 7 x 1 from 0 0", Some(0.1))),
        ],
    );
}

const PAGE: &str = r#"
use test/display, passive, world/bench-supply
device Stage {
    net VDD 5V
    net GND ground
    page: Page
    page.VDD -- VDD
    page.VSS -- GND
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
    }
}
scenario stage for 100ms {
    at 20ms set page.sheet 1
    at 42ms pulse page.sheet 2 for 6ms
    at 60ms set page.sheet 3
    at 80ms set page.sheet 4
    at 90ms set page.sheet 0
}
"#;

/// Somebody looks every 10 ms and at the ends of the window, and reads what stands there: in any
/// size and any two colours, but only letters that are whole.
#[test]
fn texts_on_a_display() {
    let (d, image) = fake::bench(PAGE, None);
    let page = part(&d, "page");
    let shows = |text: &str, from: f64, by: f64| Expectation::Received { part: page, text: text.into(), from, by };
    let never = |text: &str, from: f64, to: f64| Expectation::NotReceived { part: page, text: text.into(), from, to };
    let stays = |text: &str, from: f64, to: f64| Expectation::Stays { part: page, text: text.into(), from, to };
    let r = judge(
        &d,
        &image,
        0.1,
        vec![
            (shows("To Lo", 0.0, 0.1), (true, "at 20ms", Some(20.0 * MS))),
            (shows("o L", 0.0, 20.0 * MS), (true, "at 20ms", Some(20.0 * MS))),
            (shows("To Lo", 0.0, 20.0 * MS - PS), (false, "at 30ms", Some(20.0 * MS - PS))),
            // Whoever comes later finds it still there.
            (shows("To Lo", 33.0 * MS, 35.0 * MS), (true, "at 33ms", Some(33.0 * MS))),
            // Between two looks another one stands there; a T with a broken arm is none.
            (never("To Lo", 45.0 * MS, 46.0 * MS), (true, "not received", None)),
            (shows("o", 45.0 * MS, 46.0 * MS), (true, "at 45ms", Some(45.0 * MS))),
            (shows("Li", 0.0, 0.1), (true, "at 60ms", Some(60.0 * MS))),
            // All the time: at each look, from the first to the last.
            (stays("o", 20.0 * MS, 50.0 * MS), (true, "always there", None)),
            (stays("To Lo", 20.0 * MS, 40.0 * MS), (true, "always there", None)),
            (stays("To Lo", 20.0 * MS, 45.0 * MS), (false, "not there at 45ms", Some(45.0 * MS))),
            (stays("To Lo", 0.0, 40.0 * MS), (false, "not there at 0s", Some(0.0))),
            (stays("Li", 60.0 * MS, 0.1), (false, "not there at 80ms", Some(80.0 * MS))),
            // Somebody who holds the display upright reads it as well.
            (shows("To", 70.0 * MS, 0.1), (true, "at 80ms", Some(80.0 * MS))),
            (never(".", 0.0, 0.1), (true, "not received", None)),
            (never("Li", 0.0, 60.0 * MS - PS), (true, "not received", None)),
            (never("Li", 0.0, 60.0 * MS), (false, "at 60ms", Some(60.0 * MS))),
            (never("Li", 90.0 * MS, 0.1), (true, "not received", None)),
            (shows("Lo", 60.0 * MS, 0.1), (false, "not received", Some(0.1))),
        ],
    );
    // What was read, line by line, once each: after 45 ms came the first again.
    assert_eq!(r.nodes[0].consoles["page"], "To Lo\no\nTo Lo\nLi\nTo\n\n");
    assert_eq!(r.nodes[0].lines["page"].len(), 6);
}

/// Lit from 15 to 35 ms and from 55 to 75 ms, looked at every 10 ms.
#[test]
fn a_light_that_blinks() {
    let (page, _) = PAGE.split_once("scenario").unwrap();
    let story = "scenario stage for 100ms {\n at 15ms set page.sheet 1\n at 35ms set page.sheet 0\n at 55ms set page.sheet 1\n at 75ms set page.sheet 0\n}\n";
    let (d, image) = fake::bench(&format!("{page}{story}"), None);
    let page = part(&d, "page");
    let blinks = |low, high, from, to| Expectation::Blinks { part: page, range: Range::new(low, high), from, to };
    judge(
        &d,
        &image,
        0.1,
        vec![
            (blinks(2.0, 2.0, 0.0, 0.1), (true, "2", Some(0.1))),
            (blinks(3.0, f64::INFINITY, 0.0, 0.1), (false, "2", Some(0.1))),
            (blinks(1.0, 1.0, 0.0, 50.0 * MS), (true, "1", Some(50.0 * MS))),
            // It shines already when somebody looks first.
            (blinks(0.0, 0.0, 20.0 * MS, 50.0 * MS), (true, "0", Some(50.0 * MS))),
            (blinks(1.0, 1.0, 20.0 * MS, 0.1), (true, "1", Some(0.1))),
        ],
    );
}

fn colors(min: &str, max: &str) -> Colors {
    let [min, max] = [min, max].map(|c| Rgb::parse(c).unwrap());
    Colors { min, max }
}

#[test]
fn colours() {
    let (d, image) = stage("idle");
    let (lamp, sign, oled) = (part(&d, "lamp"), part(&d, "sign"), part(&d, "oled"));
    let color = |min, max, by| Expectation::Color { part: lamp, range: colors(min, max), from: 0.0, by };
    let all = |min, max, from, to| Expectation::ColorThroughout { part: lamp, range: colors(min, max), from, to };
    let end = |part, min, max| Expectation::Color { part, range: colors(min, max), from: 0.0, by: None };
    judge(
        &d,
        &image,
        0.1,
        vec![
            (color("#ff8000", "#ff8000", Some(20.0 * MS)), (true, "#ff8000 at 20ms", Some(20.0 * MS))),
            (color("#ff8000", "#ff8000", Some(20.0 * MS - PS)), (false, "#000000", Some(20.0 * MS - PS))),
            // Red, green and blue count each for itself.
            (color("#fe7f00", "#ff8000", Some(45.0 * MS)), (true, "#ff8000 at 20ms", Some(20.0 * MS))),
            (color("#fe7f01", "#ffffff", Some(45.0 * MS)), (false, "#200100", Some(45.0 * MS))),
            (color("#010000", "#fe8000", Some(45.0 * MS)), (true, "#200100 at 40ms", Some(40.0 * MS))),
            (color("#000000", "#ffffff", Some(MS)), (true, "#000000 at 0s", Some(0.0))),
            // Blue from 62 to 68 ms, when nobody looks.
            (color("#0000ff", "#0000ff", Some(0.1)), (false, "#200100", Some(0.1))),
            (color("#0000ff", "#0000ff", Some(65.0 * MS)), (true, "#0000ff at 65ms", Some(65.0 * MS))),
            // Without a time: at the end, and all lamps.
            (end(lamp, "#200100", "#200100"), (true, "#200100", Some(0.1))),
            (end(lamp, "#200101", "#ffffff"), (false, "#200100", Some(0.1))),
            (end(oled, "#000000", "#000000"), (true, "#000000", Some(0.1))),
            (end(sign, "#000000", "#c8c8c8"), (true, "#000000..#c8c8c8", Some(0.1))),
            (end(sign, "#000000", "#c8c7c8"), (false, "#000000..#c8c8c8", Some(0.1))),
            // During a window.
            (all("#000000", "#000000", 0.0, 20.0 * MS - PS), (true, "#000000", Some(20.0 * MS - PS))),
            (all("#000000", "#000000", 0.0, 20.0 * MS), (false, "#ff8000 at 20ms", Some(20.0 * MS))),
            (all("#200100", "#ff80ff", 20.0 * MS, 60.0 * MS), (true, "#200100..#ff8000", Some(60.0 * MS))),
            (all("#000000", "#ff8000", 5.0 * MS, 0.1), (false, "#0000ff at 65ms", Some(65.0 * MS))),
        ],
    );
}

/// The terminal holds 256 letters and complains once of those beyond.
#[test]
fn faults_that_are_expected() {
    let (d, image) = stage("idle");
    let term = part(&d, "term");
    let run = |expects: &[(&str, f64, f64)]| {
        let mut sc = fake::scenario(&d, "stage").clone();
        sc.steps = vec![Step { at: 10.0 * MS, node: None, action: Action::Send { part: term, bytes: vec![b'x'; 300] } }];
        let expect = |(text, from, by): &(&str, f64, f64)| Expect {
            node: None,
            check: Expectation::Fault { part: term, text: text.to_string(), from: *from, by: *by },
            text: format!("expect fault term \"{text}\""),
            origin: None,
        };
        sc.expects = expects.iter().map(expect).collect();
        let mut s = fake::start(&image, &d, &sc);
        s.begin(&d, &sc, &RunOptions::default()).unwrap();
        s.run_until(0.1).unwrap();
        s.finish().unwrap()
    };
    let faults = |r: &SimReport| r.nodes[0].log.iter().filter(|l| l.fault).count();
    let bare = run(&[]);
    assert_eq!((bare.passed, faults(&bare)), (false, 1));
    let one = |text, from, by, passed: bool, measured: &str, left| {
        let r = run(&[(text, from, by)]);
        let c = &r.checks[0];
        assert_eq!((r.passed, c.passed, c.measured.as_str(), faults(&r)), (passed, passed, measured, left), "{text} {from} {by}");
        // It stands in the log all the same.
        assert_eq!(r.nodes[0].log.len(), bare.nodes[0].log.len());
        c.at
    };
    assert_eq!(one("typed faster", 0.0, 20.0 * MS, true, "reported at 10ms", 0), Some(10.0 * MS));
    one("typed faster", 10.0 * MS, 10.0 * MS, true, "reported at 10ms", 0);
    one("typed faster", 0.0, 9.0 * MS, false, "only at 10ms", 0);
    one("typed faster", 20.0 * MS, 0.1, false, "only at 10ms", 1);
    one("burns", 0.0, 0.1, false, "no such fault", 1);
    // One of two that did not come fails the scenario.
    let r = run(&[("burns", 0.0, 0.1), ("than it can send", 0.0, 0.1)]);
    assert_eq!((r.passed, r.checks[0].passed, r.checks[1].passed, faults(&r)), (false, false, true, 0));
}

/// Picoseconds from typing a text until its letter `k` has arrived: ten bits of
/// 8680555 ps for each before it, one and a half and eight more until its stop bit
/// is looked at, and one on the wire.
fn letter(k: u64) -> f64 {
    (k * 10 * 8_680_555 + 1000 + 13_020_833 + 8 * 8_680_555) as f64 * PS
}

#[test]
fn texts() {
    let (d, image) = stage("idle");
    let term = part(&d, "term");
    let received = |text: &str, by| Expectation::Received { part: term, text: text.into(), from: 0.0, by };
    let between = |text: &str, from, by| Expectation::Received { part: term, text: text.into(), from, by };
    let never = |text: &str| Expectation::NotReceived { part: term, text: text.into(), from: 0.0, to: 0.1 };
    let absent = |text: &str, from, to| Expectation::NotReceived { part: term, text: text.into(), from, to };
    let (ell, hello) = (30.0 * MS + letter(3), 30.0 * MS + letter(4));
    let r = judge(
        &d,
        &image,
        0.1,
        vec![
            (received("hello", hello), (true, "at 30.43ms", Some(hello))),
            (received("hello", hello - PS), (false, "at 30.43ms", Some(hello - PS))),
            (received("ell", 0.1), (true, "at 30.343ms", Some(ell))),
            (received("hello!", 0.1), (false, "not received", Some(0.1))),
            (received("l", 0.0), (false, "at 30.256ms", Some(0.0))),
            (never("hello!"), (true, "not received", None)),
            (never("ll"), (false, "at 30.343ms", Some(ell))),
            (never("ello"), (false, "at 30.43ms", Some(hello))),
            // From the picosecond in which its last letter is there to the same one.
            (between("hello", hello, 0.1), (true, "at 30.43ms", Some(hello))),
            (between("hello", hello + PS, 0.1), (false, "only at 30.43ms", Some(0.1))),
            (between("l", ell, 0.1), (true, "at 30.343ms", Some(ell))),
            (between("hello!", 50.0 * MS, 0.1), (false, "not received", Some(0.1))),
            (absent("hello", 0.0, hello - PS), (true, "not received", None)),
            (absent("hello", 0.0, hello), (false, "at 30.43ms", Some(hello))),
            (absent("hello", hello, 0.1), (false, "at 30.43ms", Some(hello))),
            (absent("hello", hello + PS, 0.1), (true, "not received", None)),
        ],
    );
    assert_eq!(r.nodes[0].consoles["term"], "hello");
}

#[test]
fn before_the_end() {
    let (d, image) = stage("idle");
    let (vdd, key, term) = (net(&d, "VDD"), net(&d, "KEY"), part(&d, "term"));
    let volts = |net, from, to| Expectation::Volts { net, range: Range::new(5.0, 5.0), from, to };
    let lit = |min, max, by| Expectation::Lit { part: part(&d, "sign"), range: Range::new(min, max), from: 0.0, by };
    let all = |min, max, from, to| Expectation::LitThroughout { part: part(&d, "sign"), range: Range::new(min, max), from, to };
    let color = |c, by| Expectation::Color { part: part(&d, "lamp"), range: colors(c, c), from: 0.0, by };
    let lasting = |from, to| Expectation::ColorThroughout { part: part(&d, "lamp"), range: colors("#000000", "#000000"), from, to };
    judge(
        &d,
        &image,
        12.0 * MS,
        vec![
            (color("#000000", None), (true, "#000000", None)),
            (color("#ff8000", None), (false, "#000000", None)),
            (color("#ff8000", Some(0.1)), (false, "#000000", None)),
            (lasting(0.0, 50.0 * MS), (true, "#000000", None)),
            (lasting(30.0 * MS, 50.0 * MS), (false, "not reached", None)),
            // Nobody has looked yet, so that happens now.
            (lit(0.0, 0.0, None), (true, "0 pixels", None)),
            (lit(1.0, 9.0, None), (false, "0 pixels", None)),
            (lit(1.0, 9.0, Some(0.1)), (false, "0 pixels", None)),
            (volts(key, MS, 5.0 * MS), (true, "5V", Some(5.0 * MS))),
            // Still open: what has been seen so far.
            (volts(vdd, MS, 50.0 * MS), (true, "5V", None)),
            (volts(key, MS, 50.0 * MS), (false, "0V..5V", None)),
            (volts(key, 30.0 * MS, 50.0 * MS), (false, "not reached", None)),
            (volts(key, 12.0 * MS, 50.0 * MS), (false, "not reached", None)),
            (all(0.0, 0.0, 0.0, 50.0 * MS), (true, "0 pixels", None)),
            (all(1.0, 9.0, 5.0 * MS, 50.0 * MS), (false, "0 pixels at 5ms", Some(5.0 * MS))),
            (all(0.0, 0.0, 30.0 * MS, 50.0 * MS), (false, "not reached", None)),
            (Expectation::Received { part: term, text: "hello".into(), from: 0.0, by: 0.1 }, (false, "not received", None)),
            (Expectation::Received { part: term, text: "hello".into(), from: 0.0, by: 5.0 * MS }, (false, "not received", Some(5.0 * MS))),
            (Expectation::NotReceived { part: term, text: "hello".into(), from: 0.0, to: 0.1 }, (true, "not received", None)),
        ],
    );
}

#[test]
fn a_scenario_begins_anew() {
    let (d, image) = stage("idle");
    let term = part(&d, "term");
    let mut s = fake::start(&image, &d, fake::scenario(&d, "stage"));
    let mut sc = fake::scenario(&d, "stage").clone();
    let check = Expectation::NotReceived { part: term, text: "x".into(), from: 0.0, to: 0.1 };
    sc.expects = vec![Expect { node: None, check, text: "no x".into(), origin: None }];
    // Before the scenario, in it, and in the one after it.
    s.send(None, term, b"x").unwrap();
    s.run_until(5e-3).unwrap();
    assert_eq!(s.report().unwrap()[0].consoles["term"], "x");
    let both = RunOptions { waves: vec![net(&d, "KEY"), net(&d, "VDD"), net(&d, "KEY")], frames_every: None, ..RunOptions::default() };
    let r = run_scenario(&mut s, &d, &sc, &both).unwrap();
    assert!(r.passed);
    assert_eq!((r.seconds, s.now()), (0.1, 0.105));
    assert_eq!(r.nodes[0].consoles["term"], "hello");
    assert_eq!(r.nodes[0].waves.len(), 2);
    let points = &r.nodes[0].waves[0].points;
    let near = |t: f64| (t * 1e9).round() * 1e-9;
    let pressed: Vec<(f64, f64)> = points[..5].iter().map(|(t, v)| (near(*t), *v)).collect();
    let (down, up) = (near(10.000001 * MS), near(15.000001 * MS));
    assert_eq!(pressed, [(0.0, 5.0), (down, 5.0), (down, 0.0), (up, 0.0), (up, 5.0)]);
    for wave in &r.nodes[0].waves {
        assert_eq!(wave.points.last(), Some(&(0.1, 4.0)));
        assert!(wave.points.windows(2).all(|p| p[0].0 <= p[1].0 && p[0] != p[1]), "a point drawn twice");
    }
    // The supply stands at 4 V now, and the lamps at 9: only the story is new.
    let mut sc = fake::scenario(&d, "empty").clone();
    let range = Range::new(4.0, 4.0);
    let check = Expectation::Volts { net: net(&d, "VDD"), range, from: 0.0, to: 0.1 };
    sc.expects = vec![Expect { node: None, check, text: "4 V".into(), origin: None }];
    let r = run_scenario(&mut s, &d, &sc, &both).unwrap();
    assert!(r.passed, "{:?}", r.checks);
    assert_eq!(r.nodes[0].consoles["term"], "");
    assert_eq!(fake::pixels(&r.nodes[0].frames[1]).iter().filter(|p| **p > 0).count() % 9, 0);
    assert_eq!(r.nodes[0].waves[0].points, [(0.0, 4.0), (0.1, 4.0)]);
}

/// What was watched in one scenario is neither seen in the next nor paid for there.
#[test]
fn nothing_is_left_of_a_scenario() {
    let (d, image) = stage("idle");
    let nets: Vec<NetId> = (0..d.nets.len()).filter(|n| *n != d.ground).collect();
    let run = |watched: bool| {
        let mut s = fake::start(&image, &d, fake::scenario(&d, "stage"));
        let mut sc = fake::scenario(&d, "stage").clone();
        let mut options = RunOptions::default();
        if watched {
            let (range, from, to) = (Range::new(0.0, 1.0), MS, 0.1);
            let amps = (0..d.parts.len()).map(|part| Expectation::Amps { part, range, from, to });
            let volts = nets.iter().map(|n| Expectation::Volts { net: *n, range, from, to });
            let hertz = nets.iter().map(|n| Expectation::Frequency { net: *n, range, from, to });
            let all = amps.chain(volts).chain(hertz);
            sc.expects = all.map(|check| Expect { node: None, check, text: String::new(), origin: None }).collect();
            options = RunOptions { waves: nets.clone(), frames_every: Some(MS), ..RunOptions::default() };
        }
        // Cut short, so that everything is still being watched.
        s.begin(&d, &sc, &options).unwrap();
        s.run_until(90.0 * MS).unwrap();
        let mut r = run_scenario(&mut s, &d, fake::scenario(&d, "empty"), &RunOptions::default()).unwrap();
        r.host_seconds = 0.0;
        (r, s.snapshot().unwrap().bytes().unwrap().to_vec())
    };
    let (watched, unwatched) = (run(true), run(false));
    assert_eq!(watched.0, unwatched.0);
    assert!(watched.1 == unwatched.1, "{} and {} bytes", watched.1.len(), unwatched.1.len());
}

/// What a display shows and a terminal reads without a supply.
#[test]
fn without_a_supply() {
    let (d, image) = stage("idle");
    let (power, modem) = (part(&d, "power"), part(&d, "modem"));
    let mut sc = fake::scenario(&d, "empty").clone();
    let step = |at, action| Step { at, node: None, action };
    let volts = |value| Action::Set { part: power, stimulus: "volts".into(), value, over: 0.0 };
    let send = |text: &str| Action::Send { part: modem, bytes: text.into() };
    let lamps = Action::Set { part: part(&d, "sign"), stimulus: "lamps".into(), value: 5.0, over: 0.0 };
    sc.steps = vec![
        step(MS, lamps),
        step(10.0 * MS, send("a")),
        step(20.0 * MS, volts(0.0)),
        step(25.0 * MS, send("bc")),
        step(26.0 * MS, send("x")),
        step(30.0 * MS, volts(5.0)),
        step(35.0 * MS, send("d")),
        step(40.0 * MS, volts(0.0)),
        step(45.0 * MS, send("y")),
    ];
    let mut s = fake::witnessed(&image, &d, &sc);
    // Nobody has ever seen a picture on it.
    s.begin(&d, &sc, &RunOptions::default()).unwrap();
    assert_eq!(s.report().unwrap()[0].frames, []);
    let r = run_scenario(&mut s, &d, &sc, &RunOptions { waves: vec![], frames_every: Some(12.0 * MS), ..RunOptions::default() }).unwrap();
    let typed: Vec<char> = s.seen().unwrap()[0].iter().filter(|e| e.what == 3).map(|e| e.detail as u8 as char).collect();
    assert_eq!(typed, ['a', 'd']);
    // Said once each time it is off, and in each scenario.
    let lost = |r: &SimReport| -> Vec<(f64, String)> {
        let modem = r.nodes[0].log.iter().filter(|l| l.part == "modem");
        modem.map(|l| ((l.at / MS).round(), l.text.clone())).collect()
    };
    let off = "off, so nobody reads what is typed".to_string();
    assert_eq!(lost(&r), [(25.0, off.clone()), (45.0, off.clone())]);
    sc.steps = vec![step(MS, send("z")), step(2.0 * MS, send("z"))];
    let next = run_scenario(&mut s, &d, &sc, &RunOptions::default()).unwrap();
    assert_eq!(lost(&next), [(1.0, off)]);
    // Black while it is off, and of the size that it had.
    let sign = part(&d, "sign");
    let shown: Vec<(f64, u32, u32, u8, usize)> = r.nodes[0]
        .frames
        .iter()
        .filter(|f| f.part == sign)
        .map(|f| (f.at / MS, f.width, f.height, f.channels, fake::pixels(f).iter().filter(|p| **p > 0).count()))
        .collect();
    let picture = |ms: f64, lit| (ms, 8, 4, 3, lit);
    let expected = [picture(12.0, 5), picture(24.0, 0), picture(36.0, 5), picture(48.0, 0), picture(100.0, 0)];
    assert_eq!(shown.iter().map(|s| (s.0.round(), s.1, s.2, s.3, s.4)).collect::<Vec<_>>(), expected);
}

/// The last picture is what is there now, also when it has changed since the look at
/// this very moment.
#[test]
fn a_picture_of_the_present() {
    let (d, image) = stage("idle");
    let sign = part(&d, "sign");
    let sc = fake::scenario(&d, "empty");
    let mut s = fake::start(&image, &d, sc);
    s.begin(&d, sc, &RunOptions { waves: vec![], frames_every: Some(MS), ..RunOptions::default() }).unwrap();
    s.stimulus(None, sign, "lamps", 3.0, 0.0).unwrap();
    s.run_until(MS).unwrap();
    s.stimulus(None, sign, "lamps", 9.0, 0.0).unwrap();
    let shown = |s: &mut Session| -> Vec<(f64, usize)> {
        let frames = s.report().unwrap().remove(0).frames;
        let lit = |f| fake::pixels(f).iter().filter(|p| **p > 0).count();
        frames.iter().filter(|f| f.part == sign).map(|f| (f.at / MS, lit(f))).collect()
    };
    assert_eq!(shown(&mut s), [(1.0, 3), (1.0, 9)]);
    s.run_until(1.5 * MS).unwrap();
    assert_eq!(shown(&mut s), [(1.0, 3), (1.5, 9)]);
    s.run_until(2.0 * MS).unwrap();
    assert_eq!(shown(&mut s), [(1.0, 3), (2.0, 9)]);
    // The last look is at the end; after it nobody looks until somebody asks.
    s.run_until(99.5 * MS).unwrap();
    s.stimulus(None, sign, "lamps", 11.0, 0.0).unwrap();
    s.run_until(100.0 * MS).unwrap();
    s.stimulus(None, sign, "lamps", 12.0, 0.0).unwrap();
    s.run_until(105.0 * MS).unwrap();
    s.stimulus(None, sign, "lamps", 15.0, 0.0).unwrap();
    s.run_until(110.0 * MS).unwrap();
    assert_eq!(shown(&mut s), [(1.0, 3), (2.0, 9), (100.0, 11), (110.0, 15)]);
}

/// A picture is another one when its size changes, though all of it stays black.
#[test]
fn a_picture_of_another_size() {
    let (d, image) = stage("idle");
    let sign = part(&d, "sign");
    let sc = fake::scenario(&d, "empty");
    let mut s = fake::start(&image, &d, sc);
    s.begin(&d, sc, &RunOptions { waves: vec![], frames_every: Some(MS), ..RunOptions::default() }).unwrap();
    s.run_until(1.5 * MS).unwrap();
    for (stimulus, until) in [("turned", 2.0), ("turned", 2.5), ("grey", 3.0), ("grey", 4.5)] {
        s.stimulus(None, sign, stimulus, 1.0, 0.0).unwrap();
        s.run_until(until * MS).unwrap();
    }
    let frames = s.report().unwrap().remove(0).frames;
    let sizes: Vec<_> = frames.iter().filter(|f| f.part == sign).map(|f| (f.at / MS, f.width, f.height, f.channels)).collect();
    assert_eq!(sizes, [(1.0, 8, 4, 3), (2.0, 4, 8, 3), (3.0, 4, 8, 1), (4.5, 4, 8, 1)]);
}

/// Nothing of an earlier picture shows where one has grown since its display was
/// switched on: without colours it takes 32 bytes, with them 96.
#[test]
fn a_picture_that_has_grown() {
    let (d, image) = stage("idle");
    let (power, sign) = (part(&d, "power"), part(&d, "sign"));
    let mut sc = fake::scenario(&d, "empty").clone();
    let set = |ms: f64, part, stimulus: &str, value| Step {
        at: ms * MS,
        node: None,
        action: Action::Set { part, stimulus: stimulus.into(), value, over: 0.0 },
    };
    sc.steps = vec![
        set(0.0, sign, "grey", 1.0),
        set(1.0, power, "volts", 0.0),
        set(5.0, power, "volts", 5.0),
        set(9.0, sign, "grey", 0.0),
        set(15.0, sign, "lamps", 30.0),
        set(25.0, sign, "lamps", 3.0),
    ];
    // Nobody looks at another display, whose picture would hide what is left of this one.
    let lit = |n: f64| Expect {
        node: None,
        check: Expectation::Lit { part: sign, range: Range::new(n, n), from: 0.0, by: Some(0.1) },
        text: String::new(),
        origin: None,
    };
    sc.expects = vec![lit(30.0), lit(3.0)];
    let mut s = fake::start(&image, &d, &sc);
    let r = run_scenario(&mut s, &d, &sc, &RunOptions::default()).unwrap();
    let measured: Vec<&str> = r.checks.iter().map(|c| c.measured.as_str()).collect();
    assert_eq!(measured, ["30 pixels at 20ms", "3 pixels at 30ms"]);
}

/// A terminal without a supply is not on yet at time 0, and still reads everything,
/// however much it is.
#[test]
fn a_long_text_at_the_very_beginning() {
    let (d, image) = stage("idle");
    let mut sc = fake::scenario(&d, "empty").clone();
    let bytes: Vec<u8> = (0..1_100_000u32).map(|i| (i % 251) as u8).collect();
    sc.steps = vec![Step { at: 0.0, node: None, action: Action::Send { part: part(&d, "term"), bytes: bytes.clone() } }];
    let mut s = fake::witnessed(&image, &d, &sc);
    s.begin(&d, &sc, &RunOptions::default()).unwrap();
    s.run_until(MS).unwrap();
    let seen = s.seen().unwrap().remove(0);
    let typed: Vec<u8> = seen.iter().filter(|e| e.what == 3).map(|e| e.detail as u8).collect();
    assert!(typed == bytes, "{} of {} letters arrived as they were sent", typed.len(), bytes.len());
}

/// Voltages at given times.
fn course(s: &mut Session, net: NetId, times: &[f64]) -> Vec<f64> {
    let mut out = Vec::new();
    for t in times {
        s.run_until(*t).unwrap();
        out.push((s.volts(0, net).unwrap() * 1e6).round() / 1e6);
    }
    out
}

#[test]
fn stimuli_of_elements() {
    let (d, image) = stage("idle");
    let (vdd, power) = (net(&d, "VDD"), part(&d, "power"));
    let mut s = fake::start(&image, &d, fake::scenario(&d, "empty"));
    s.run_until(MS).unwrap();
    // A straight line, and a pulse on top of it that hides it but does not stop it.
    s.stimulus(None, power, "volts", 1.0, 40.0 * MS).unwrap();
    assert_eq!(course(&mut s, vdd, &[MS + NS, 11.0 * MS + NS]), [5.0, 4.0]);
    s.pulse(None, power, "volts", 2.0, 10.0 * MS).unwrap();
    assert_eq!(course(&mut s, vdd, &[11.0 * MS + 2.0 * NS, 21.0 * MS + NS, 21.0 * MS + 2.0 * NS]), [2.0, 2.0, 3.0]);
    assert_eq!(course(&mut s, vdd, &[31.0 * MS + NS]), [2.0]);
    // A later pulse replaces an earlier one, its end included.
    s.pulse(None, power, "volts", 5.0, 5.0 * MS).unwrap();
    s.run_until(33.0 * MS).unwrap();
    s.pulse(None, power, "volts", 4.0, MS).unwrap();
    assert_eq!(course(&mut s, vdd, &[33.0 * MS + NS, 34.0 * MS, 34.0 * MS + NS]), [4.0, 4.0, 1.7]);
    assert_eq!(course(&mut s, vdd, &[36.0 * MS + NS, 41.0 * MS + NS, 0.05]), [1.5, 1.0, 1.0]);
    // A new line starts where the old one is.
    s.stimulus(None, power, "volts", 5.0, 10.0 * MS).unwrap();
    s.run_until(55.0 * MS).unwrap();
    s.stimulus(None, power, "volts", 0.0, 10.0 * MS).unwrap();
    assert_eq!(course(&mut s, vdd, &[60.0 * MS + NS, 0.07]), [1.5, 0.0]);
    // Also when it has only just begun.
    s.stimulus(None, power, "volts", 4.0, 1.0).unwrap();
    s.run_until(0.07 + PS).unwrap();
    s.stimulus(None, power, "volts", 1.0, 10.0 * MS).unwrap();
    assert_eq!(course(&mut s, vdd, &[75.0 * MS, 0.08]), [0.5, 1.0]);
    // Under a pulse the base changes unseen.
    s.pulse(None, power, "volts", 3.0, 10.0 * MS).unwrap();
    s.stimulus(None, power, "volts", 5.0, 0.0).unwrap();
    assert_eq!(course(&mut s, vdd, &[0.081, 0.09, 0.09 + NS]), [3.0, 3.0, 5.0]);
}

/// It hears when a stimulus jumps, every millisecond while one moves, and where a
/// ramp or a pulse ends; not of what a pulse hides.
#[test]
fn what_a_model_hears() {
    let (d, image) = stage("idle");
    let (sign, w) = (part(&d, "sign"), part(&d, "w"));
    let set = |stimulus: &str, value, over| Action::Set { part: sign, stimulus: stimulus.into(), value, over };
    let pulse = |part, stimulus: &str, value, hold| Action::Pulse { part, stimulus: stimulus.into(), value, hold };
    let mut sc = fake::scenario(&d, "empty").clone();
    let steps = [
        (1.0, set("lamps", 10.0, 2.5 * MS)),
        (5.0, pulse(sign, "lamps", 32.0, 4.0 * MS)),
        (6.0, set("lamps", 20.0, 5.0 * MS)),
        (7.0, Action::Ambient { celsius: 50.0, over: MS }),
        (12.0, pulse(sign, "lamps", 30.0, 2.0 * MS)),
        (14.0, set("lamps", 5.0, 0.0)),
        (20.0, pulse(w, "temperature", 80.0, 3.0 * MS)),
        (21.0, Action::Ambient { celsius: 0.0, over: 4.0 * MS }),
    ];
    sc.steps = steps.into_iter().map(|(ms, action)| Step { at: ms * MS, node: None, action }).collect();
    let mut s = fake::witnessed(&image, &d, &sc);
    run_scenario(&mut s, &d, &sc, &RunOptions::default()).unwrap();
    let seen = s.seen().unwrap().remove(0);
    let heard =
        |part: PartId| -> Vec<f64> { seen.iter().filter(|e| e.what == 1 && e.part as usize == part).map(|e| e.at as f64 / 1e9).collect() };
    assert_eq!(heard(sign), [1.0, 2.0, 3.0, 3.5, 5.0, 9.0, 10.0, 11.0, 12.0, 14.0, 14.0]);
    // A pulse that ends comes before the step at the same moment.
    let then: Vec<u8> = seen.iter().filter(|e| e.at == 14_000_000_000).map(|e| e.what).collect();
    assert_eq!(then, [1, 2, 1]);
    // The ambient of the scenario comes first.
    assert_eq!(heard(w), [0.0, 7.0, 8.0, 20.0, 23.0, 24.0, 25.0]);
}

/// What a stimulus is at the start is a value like others: the same image takes
/// another one, for the elements that follow it as well.
#[test]
fn stimuli_that_begin_elsewhere() {
    let (mut d, image) = stage("idle");
    let power = part(&d, "power");
    let def = d.parts[power].def;
    d.defs[def].stimuli[0].default.value = 3.0;
    let mut s = fake::start(&image, &d, fake::scenario(&d, "empty"));
    let vdd = net(&d, "VDD");
    assert_eq!(course(&mut s, vdd, &[2.0 * NS, MS]), [3.0, 3.0]);
    s.pulse(None, power, "volts", 4.0, MS).unwrap();
    assert_eq!(course(&mut s, vdd, &[1.5 * MS, 3.0 * MS]), [4.0, 3.0]);
}

#[test]
fn parameters() {
    let (d, image) = stage("idle");
    let (tap, key) = (net(&d, "TAP"), net(&d, "KEY"));
    let mut s = fake::start(&image, &d, fake::scenario(&d, "empty"));
    // On ideal wires the smaller of two resistors wins.
    assert_eq!(course(&mut s, tap, &[MS]), [5.0]);
    s.param(None, part(&d, "rtop"), "r", "ohms", 9999.0).unwrap();
    assert_eq!(course(&mut s, tap, &[2.0 * MS]), [5.0]);
    s.param(Some(0), part(&d, "rtop"), "r", "ohms", 10001.0).unwrap();
    assert_eq!(course(&mut s, tap, &[2.0 * MS + NS]), [0.0]);
    // One that a stimulus moves is not for sale.
    let e = s.param(None, part(&d, "key"), "contact", "closed", 1.0).unwrap_err();
    assert_eq!((e.code.as_str(), e.message.as_str()), ("S022", "`key.contact.closed` follows the stimulus `pressed`"));
    s.param(None, part(&d, "key"), "contact", "ron", 2e8).unwrap();
    s.pulse(None, part(&d, "key"), "pressed", 1.0, MS).unwrap();
    assert_eq!(course(&mut s, key, &[2.5 * MS]), [5.0]);
}

#[test]
fn injections() {
    let (d, image) = stage("idle");
    let (key, out) = (net(&d, "KEY"), net(&d, "OUT"));
    let mut s = fake::start(&image, &d, fake::scenario(&d, "empty"));
    let inject = |s: &mut Session, net, what| s.inject(Some(0), net, what).unwrap();
    s.run_until(MS / 2.0).unwrap();
    // Against a pull-up of 10 kOhm: one that is stronger, and one that just is not.
    inject(&mut s, key, Injection::Source { volts: 1.5, ohms: 9999.0 });
    assert_eq!(course(&mut s, key, &[MS]), [1.5]);
    inject(&mut s, key, Injection::Source { volts: 1.5, ohms: 10001.0 });
    assert_eq!(course(&mut s, key, &[2.0 * MS]), [5.0]);
    inject(&mut s, key, Injection::Source { volts: 1.5, ohms: 0.0 });
    assert_eq!(course(&mut s, key, &[3.0 * MS]), [1.5]);
    inject(&mut s, key, Injection::None);
    assert_eq!(course(&mut s, key, &[4.0 * MS]), [5.0]);
    // A sine starts with time itself; the input sees each of its waves.
    inject(&mut s, key, Injection::Sine { offset: 2.0, amplitude: 1.9, hertz: 10e3, ohms: 50.0 });
    s.run_until(5.0 * MS).unwrap();
    s.reset_stats().unwrap();
    assert_eq!(course(&mut s, key, &[5.025 * MS, 5.075 * MS]), [3.9, 0.1]);
    s.run_until(10.0 * MS).unwrap();
    let n = &s.report().unwrap()[0].nets[key];
    assert_eq!(((n.min_volts * 1e6).round(), (n.max_volts * 1e6).round(), n.edges), (0.1e6, 3.9e6, 100));
    // Another one with another offset, too small to be seen by the input.
    inject(&mut s, key, Injection::Sine { offset: 2.0, amplitude: 1.4, hertz: 10e3, ohms: 50.0 });
    s.run_until(11.0 * MS).unwrap();
    s.reset_stats().unwrap();
    s.run_until(20.0 * MS).unwrap();
    assert_eq!(s.report().unwrap()[0].nets[key].edges, 0);
    // A spark: 8 kV from 150 pF through 330 Ohm, gone after 49.5 ns in this circuit.
    inject(&mut s, key, Injection::Discharge { volts: 8000.0, farads: 150e-12, ohms: 330.0 });
    let t = 20.0 * MS + NS;
    assert_eq!(course(&mut s, key, &[t, t + 24.75 * NS, t + 49.5 * NS]), [8000.0, 4000.0, 5.0]);
    // A pin of 40 Ohm is not impressed by it.
    let high = s.volts(0, out).unwrap();
    inject(&mut s, out, Injection::Discharge { volts: 8000.0, farads: 150e-12, ohms: 330.0 });
    assert_eq!(course(&mut s, out, &[20.0 * MS + 60.0 * NS]), [high]);
}

/// The same story as steps of a scenario and as requests between runs.
#[test]
fn steps_and_requests() {
    let (d, image) = stage("chaos");
    let (power, sign, w, term) = (part(&d, "power"), part(&d, "sign"), part(&d, "w"), part(&d, "term"));
    let set = |part, stimulus: &str, value, over| Action::Set { part, stimulus: stimulus.into(), value, over };
    let pulse = |part, stimulus: &str, value, hold| Action::Pulse { part, stimulus: stimulus.into(), value, hold };
    let story = [
        (3.0, set(power, "volts", 4.0, 5.0 * MS)),
        (4.0, pulse(power, "volts", 0.0, MS)),
        (7.0, Action::Ambient { celsius: 60.0, over: 3.5 * MS }),
        (7.0, set(w, "knob", 3.0, 2.5 * MS)),
        (9.0, Action::Send { part: term, bytes: b"text".into() }),
        (12.0, set(w, "temperature", 7.0, 0.0)),
        (13.0, set(sign, "lamps", 5.0, 0.0)),
        (13.0, pulse(w, "knob", -7.0, 0.5 * MS)),
    ];
    let waves = RunOptions { waves: (0..d.nets.len()).filter(|n| *n != d.ground).collect(), frames_every: None, ..RunOptions::default() };
    let run = |sc: &Scenario, by_hand: bool| {
        let mut s = fake::witnessed(&image, &d, sc);
        s.begin(&d, sc, &waves).unwrap();
        for (at, action) in story.iter().filter(|_| by_hand) {
            s.run_until(at * MS).unwrap();
            match action {
                Action::Set { part, stimulus, value, over } => s.stimulus(None, *part, stimulus, *value, *over),
                Action::Pulse { part, stimulus, value, hold } => s.pulse(None, *part, stimulus, *value, *hold),
                Action::Ambient { celsius, over } => s.ambient(None, *celsius, *over),
                Action::Send { part, bytes } => s.send(None, *part, bytes),
                Action::Hang { part } => s.break_part(None, *part, nihilo_native::Broken::Hangs),
            }
            .unwrap();
        }
        s.run_until(sc.duration).unwrap();
        SimReport { host_seconds: 0.0, ..s.finish().unwrap() }
    };
    let empty = fake::scenario(&d, "empty").clone();
    let step = |(at, action): &(f64, Action)| Step { at: at * MS, node: None, action: action.clone() };
    let told = Scenario { steps: story.iter().map(step).collect(), ..empty.clone() };
    let (a, b) = (run(&told, false), run(&empty, true));
    assert!(a == b, "steps and requests differ");
    assert_ne!(a.nodes, run(&empty, false).nodes);
}

/// Behind the 50 milliohm of the supply 5 V make 2.475 W in 10 ohm and at 20 K/W 49.5 K, 4 V make 1.584 W and 31.7 K.
#[test]
fn temperatures() {
    let source = r#"
use test/warm, world/bench-supply
device Stage {
    net VDD 5V
    net GND ground
    VDD -- r: Warm -- GND
    harness {
        power: BenchSupply
        power.P -- VDD
        power.N -- GND
        pad: Told
        pad.P -- VDD
        pad.N -- GND
        mute: Told
        mute.P -- VDD
        mute.N -- GND
    }
}
scenario stage for 100ms {
    at 20ms set pad.celsius 80
    at 30ms set pad.celsius 40
    at 40ms set power.volts 4V
    at 70ms ambient 35C
    at 80ms ambient 10C
}
"#;
    // Heat is what the circuit computes, so it is the real one here.
    let p = fake::project(source);
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap();
    let (r, pad, mute) = (part(&d, "r"), part(&d, "pad"), part(&d, "mute"));
    let warm = |part, max, from, to| Expectation::Temperature { part, range: Range::new(f64::NEG_INFINITY, max), from, to };
    judge(
        &d,
        &image,
        0.1,
        vec![
            // By its heat, in the warmest air of the scenario: 35 degrees.
            (warm(r, 84.6, MS, 40.0 * MS), (true, "84.5C", Some(40.0 * MS))),
            (warm(r, 84.4, MS, 40.0 * MS), (false, "84.5C", Some(40.0 * MS))),
            (warm(r, 66.8, 50.0 * MS, 0.1), (true, "66.68C", Some(0.1))),
            // Half of the window at each: the mean.
            (warm(r, 75.7, 30.0 * MS, 50.0 * MS), (true, "75.59C", Some(50.0 * MS))),
            // What the model tells, from what it had told before the window on.
            (warm(pad, 80.0, 25.0 * MS, 0.1), (true, "40C..80C", Some(0.1))),
            (warm(pad, 79.9, 25.0 * MS, 0.1), (false, "40C..80C", Some(0.1))),
            (warm(pad, 79.9, 30.0 * MS + PS, 0.1), (true, "40C", Some(0.1))),
            (warm(pad, 100.0, 0.0, 10.0 * MS), (false, "its model has told no temperature", Some(10.0 * MS))),
            (warm(mute, 100.0, 0.0, 0.1), (false, "its model has told no temperature", Some(0.1))),
        ],
    );
}
