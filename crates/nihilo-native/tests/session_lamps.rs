//! A device whose firmware is written with the drivers that packages bring: eight
//! lamps at 4.2 V on a chip at 3.3 V, a button, a sounder, and a console besides.

mod fake;

use nihilo_ir::{Design, Fidelity, NodeReport};
use nihilo_native::{Image, RunOptions, Session, SessionOptions};
use std::sync::Mutex;

/// As in `lamps/fw/main.c`.
const WHEEL: [[u8; 3]; 8] =
    [[255, 0, 0], [255, 96, 0], [160, 160, 0], [0, 255, 0], [0, 160, 160], [0, 0, 255], [160, 0, 160], [90, 91, 92]];
const BRIGHTEST: f64 = 100.0;

/// The share of its supply that a lamp reads as a high level. 3.3 V are enough for the one
/// in the registry. For one that wants more, 3.36 V of 4.2 V, Nihilo adds a level shifter.
const THIS_LAMP: &str = "vih 0.55";
const ANOTHER: &str = "vih 0.8";

fn device(vih: &str) -> (Design, Image) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock();
    let mut p = fake::copied("tests/lamps");
    let mut lamp = p.registry.get("led/ws2812b").unwrap().clone();
    let text = lamp.text("package.nhl").unwrap();
    assert!(text.contains(THIS_LAMP));
    let text = text.replace(THIS_LAMP, vih);
    lamp.files.insert("package.nhl".into(), text.into_bytes().into());
    p.registry.insert(lamp);
    let d = fake::compile(&p);
    assert_eq!(d.parts.iter().any(|p| p.inferred.as_deref() == Some("I004")), vih == ANOTHER);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    (d, image)
}

/// What the lamps show, the one next to the chip first.
fn shown(d: &Design, n: &NodeReport) -> Vec<Vec<u8>> {
    let lamps = (1..=4).flat_map(|row| [format!("row{row}.a"), format!("row{row}.b")]);
    let frame = |path: String| n.frames.iter().find(|f| d.parts[f.part].path == path).unwrap().bytes().unwrap();
    lamps.map(frame).collect()
}

fn dimmed(color: [u8; 3]) -> Vec<u8> {
    color.iter().map(|v| (f64::from(*v) * BRIGHTEST / 255.0).round() as u8).collect()
}

/// The wheel, turned by so many lamps.
fn turned(by: usize) -> Vec<Vec<u8>> {
    (0..8).map(|i| dimmed(WHEEL[(i + by) % 8])).collect()
}

/// The button changes the colours while the sounder plays, and nobody complains: the
/// lamps would about a pulse or a pause, and about a frame that is cut off.
#[test]
fn a_button_colours_a_tune_and_a_console() {
    let (d, image) = device(THIS_LAMP);
    let sc = fake::scenario(&d, "colours");
    for fidelity in [Fidelity::Fast, Fidelity::Exact] {
        let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: sc.nodes, chain: sc.chain }).unwrap();
        s.begin(&d, sc, &RunOptions::default()).unwrap();
        for (until, colors) in [(0.45, turned(0)), (0.78, turned(1)), (sc.duration, vec![dimmed([255, 128, 0]); 8])] {
            s.run_until(until).unwrap();
            assert_eq!(shown(&d, &s.report().unwrap()[0]), colors, "{fidelity:?}, {until} s");
        }
        let r = s.finish().unwrap();
        assert_eq!(fake::log(&r.nodes[0]), [""; 0], "{fidelity:?}");
        assert!(r.passed, "{fidelity:?}: {:#?}", r.checks);
    }
}

/// The longest zeros come from a slow clock at the lowest supply, which a lamp measures
/// its levels by, and the shortest ones from a fast clock at the highest.
#[test]
fn at_the_limits() {
    for vih in [THIS_LAMP, ANOTHER] {
        let (d, image) = device(vih);
        let part = |path: &str| d.part_by_path(path).unwrap();
        for (volts, error) in [(4.4, -0.022), (5.25, 0.022)] {
            let mut s = fake::start(&image, &d, fake::scenario(&d, "colours"));
            s.stimulus(None, part("term"), "connected", 0.0, 0.0).unwrap();
            s.stimulus(None, part("host"), "volts", volts, 0.0).unwrap();
            s.stimulus(None, part("mcu"), "clock-error", error, 0.0).unwrap();
            s.run_until(0.4).unwrap();
            let nodes = s.report().unwrap();
            assert_eq!(shown(&d, &nodes[0]), turned(0), "{vih}, {volts} V, {error}");
            assert_eq!(fake::log(&nodes[0]), [""; 0], "{vih}, {volts} V, {error}");
        }
    }
}

/// A lamp is dark before anybody tells it something.
#[test]
fn dark_by_then() {
    let (mut d, image) = device(THIS_LAMP);
    let i = d.scenarios.iter().position(|s| s.name == "colours").unwrap();
    let warned = |d: &Design| {
        let sc = &d.scenarios[i];
        let mut s = Session::start(&image, d, &SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain }).unwrap();
        let report = nihilo_native::run_scenario(&mut s, d, sc, &RunOptions::default()).unwrap();
        nihilo_native::findings(d, &[report]).0.into_iter().filter(|x| x.code == "S033").map(|x| x.message).collect::<Vec<_>>()
    };
    assert_eq!(warned(&d), [""; 0]);
    let first = &mut d.scenarios[i].expects[0];
    let nihilo_ir::Expectation::Color { range, by: Some(_), .. } = &mut first.check else { panic!("{first:?}") };
    range.min = nihilo_ir::Rgb::from_code(0);
    range.max = range.min;
    assert_eq!(warned(&d), ["`colours`: `color row1.a \"#640000\" by 400ms` was true from the beginning, so nothing has been shown"]);
    let first = &mut d.scenarios[i].expects[0];
    let nihilo_ir::Expectation::Color { from, .. } = &mut first.check else { panic!("{first:?}") };
    *from = 1e-3;
    assert!(warned(&d)[0].ends_with("was true already at that moment, so nothing has been shown"));
}
