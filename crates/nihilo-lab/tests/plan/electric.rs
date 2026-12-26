//! What the jig does to a board, and what it reads, against ngspice.

use crate::common::*;
use crate::spice;
use crate::watched;
use nihilo_ir::*;
use nihilo_lab::plan::bench::{Bench, Leads, Line, Reading, Room, Stand};
use nihilo_lab::plan::faults::damaged;
use nihilo_lab::{coverage, test_plan};
use nihilo_native::{Injection, Session, SessionOptions};

fn read(b: &mut Bench, action: TestAction) -> f64 {
    match b.step(&action) {
        Reading::Number(v) => v,
        other => panic!("{action:?}: {other:?}"),
    }
}

/// The supply nets of the sentinel at 0.2 V behind 1 kohm.
#[test]
fn resistances_against_ngspice() {
    let (p, d) = device("sentinel");
    let stand = Stand::new(&p, &d, None, &[]).unwrap();
    let mut b = Bench::new(&stand, &stand.design, Room::USUAL).unwrap();
    let dir = scratch("ngspice");
    for name in ["VBUS", "V3V3"] {
        let net = d.net_by_name(name).unwrap();
        let ohms =
            read(&mut b, TestAction::MeasureOhms { from: net, to: d.ground, min: 0.0, max: OPEN_OHMS, after_seconds: 0.0, held: None });
        let farads = read(&mut b, TestAction::MeasureFarads { net, min: 0.0, max: 1.0 });
        let Some(curve) = spice::charge(&stand.design, net, 1.0, &dir) else { return };
        let end = curve.last().unwrap().1;
        let theirs = 1000.0 * end / (0.2 - end);
        let goal = end * (1.0 - (-1.0f64).exp());
        let after = curve.iter().position(|p| p.1 >= goal).unwrap();
        let ((t0, v0), (t1, v1)) = (curve[after - 1], curve[after]);
        let t = t0 + (t1 - t0) * (goal - v0) / (v1 - v0);
        let their_farads = t / (1000.0 * theirs / (1000.0 + theirs));
        println!("{name}: {ohms:.1} ohm and {farads:.4e} F, ngspice {theirs:.1} ohm and {their_farads:.4e} F");
        // The simulator leaves a net alone that is within 10 uV of its final voltage.
        let error = 0.001 * theirs + 10e-6 / 0.2 * theirs * theirs / 1000.0;
        assert!((ohms - theirs).abs() < error, "{name}: {ohms} ohm, ngspice {theirs} ohm");
        assert!((farads / their_farads - 1.0).abs() < 0.01, "{name}: {farads} F, ngspice {their_farads} F");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// 1 mA out of a net behind a diode from ground: what Shockley's equation says of the body diode of the
/// transistor, or nearly the voltage of the meter where no diode leads there.
#[test]
fn the_drop_of_a_diode_against_its_equation() {
    let (p, d) = device("lamp");
    let stand = Stand::new(&p, &d, None, &[]).unwrap();
    let mut b = Bench::new(&stand, &stand.design, Room::USUAL).unwrap();
    let q = d.part_by_path("q").unwrap();
    let v = |name: &str| d.parts[q].elements.iter().find_map(|e| e.params.get(name)).copied().unwrap();
    let drain = d.net_of(q, "D").unwrap();
    // 2.8 V behind 2.2 kohm, and 25.85 mV at 26.85 C, 25.69 mV at 25 C.
    let (mut low, mut high) = (0.0f64, 2.8f64);
    for _ in 0..60 {
        let volts = (low + high) / 2.0;
        let amps = (2.8 - volts) / 2200.0;
        let diode = v("body_n") * 0.02569 * (amps / v("body_is") + 1.0).ln() + amps * v("body_rs");
        if diode > volts { low = volts } else { high = volts }
    }
    let ours = read(&mut b, TestAction::MeasureDrop { net: drain, min: 0.0, max: 3.0 });
    println!("{ours:.4} V, by the equation {low:.4} V");
    assert!((ours - low).abs() < 0.01, "{ours} V, by the equation {low} V");
    let gate = read(&mut b, TestAction::MeasureDrop { net: d.net_by_name("GATE").unwrap(), min: 0.0, max: 3.0 });
    // 100 kohm to ground is all there is.
    assert!((gate - 2.8 * 100e3 / 102.2e3).abs() < 0.01, "{gate} V at the gate");
}

/// What goes through a plug goes through the joint of the socket; and a button joins two nets while it is held.
#[test]
fn through_the_plug_and_the_button() {
    let (p, d) = device("lamp");
    let plug = d.part_by_path("plug").unwrap();
    let net = |name: &str| d.net_by_name(name).unwrap();
    let wires = vec![(0, d.ground), (1, net("VIN")), (2, net("GATE"))];
    let leads = Leads { line: Line::None, plugs: vec![JigPlug { part: plug, wires }] };
    let pin = |pin| PinRef { part: plug, pin };
    let ohms = |held| TestAction::MeasureOhms { from: net("VIN"), to: d.ground, min: 0.0, max: OPEN_OHMS, after_seconds: 0.0, held };
    let second = TestAction::MeasurePlugs { contacts: vec![pin(3)], to: Some(pin(0)), min: 0.0, max: OPEN_OHMS };
    let on = |fault: Option<Fault>| {
        let board = fault.map_or(d.clone(), |f| damaged(&d, f));
        let stand = Stand::new(&p, &board, leads.clone(), &[]).unwrap();
        let mut b = Bench::new(&stand, &stand.design, Room::USUAL).unwrap();
        [ohms(None), ohms(d.part_by_path("sw")), second.clone()].map(|a| read(&mut b, a))
    };
    let good = on(None);
    // The resistor at the gate, once the button joins it with the supply.
    assert!(good[0] >= OPEN_OHMS && (good[1] / 100e3 - 1.0).abs() < 0.01 && good[2] < 0.1, "{good:?}");
    let supply = on(Some(Fault::Open { pin: pin(1) }));
    assert!(supply[1] >= OPEN_OHMS && supply[2] < 0.1, "{supply:?}");
    let ground = on(Some(Fault::Open { pin: pin(3) }));
    assert!(ground[2] >= OPEN_OHMS && (ground[1] / good[1] - 1.0).abs() < 1e-6, "{ground:?}");
}

/// The script holds the line on which the board listens low until the board has power. A
/// resistor from there to a supply is one from the supply to ground.
#[test]
fn a_pull_up_ends_at_the_adapter() {
    let (mut p, _) = device("node");
    let file = p.manifest.device.hardware.clone();
    let text = std::fs::read_to_string(p.root.join(&file)).unwrap();
    let plug = "    plug: Header4\n";
    assert!(text.contains(plug));
    let pulled = format!("{plug}    mcu.uart(serial).rx -- rpull: Res(1k) -- V3V3\n");
    p.overlay.insert(file, text.replace(plug, &pulled));
    let d = nihilo_lang::compile(&p).design.unwrap();
    let net = |name| d.net_by_name(name).unwrap();
    let serial = SerialPort { tx: net("SERIAL_TX"), rx: Some(net("SERIAL_RX")), baud: 115200, pair: false, hex: false, can: None };
    let ohms = |serial| {
        let stand = Stand::new(&p, &d, serial, &[]).unwrap();
        let mut b = Bench::new(&stand, &stand.design, Room::USUAL).unwrap();
        read(&mut b, TestAction::MeasureOhms { from: net("V3V3"), to: d.ground, min: 0.0, max: OPEN_OHMS, after_seconds: 0.0, held: None })
    };
    let (alone, wired) = (ohms(None), ohms(Some(serial)));
    let both = 1.0 / (1.0 / alone + 1.0 / 1050.0);
    assert!((wired / both - 1.0).abs() < 0.05, "{alone} ohm without an adapter, {wired} ohm with it");
}

/// A dead short, and the worst one for the board: a load that takes half the voltage
/// at the full current.
#[test]
fn the_supply_spares_a_board_with_a_short() {
    const LIMIT: f64 = 0.05;
    let (p, d) = device("lamp");
    let net = d.net_by_name("VIN").unwrap();
    let pin = |name| PinRef { part: d.part_by_path("cin").unwrap(), pin: name };
    let short = damaged(&d, Fault::Bridge { a: pin(0), b: pin(1) });
    let stand = Stand::new(&p, &short, None, &[]).unwrap();
    let blob = stand.design.parts.iter().position(|p| p.path.starts_with("~bridge")).unwrap();
    for (ohms, most_watts) in [(0.05, 0.2e-3), (5.0 / LIMIT / 2.0, 0.126)] {
        let mut board = stand.design.clone();
        board.parts[blob].elements[0].params.insert("ohms".into(), ohms);
        let mut b = Bench::new(&stand, &board, Room::USUAL).unwrap();
        let from = b.now();
        let r = b.step(&TestAction::Power { net, volts: 5.0, limit_amps: LIMIT });
        assert!(matches!(r, Reading::Refused(_)), "{ohms} ohm: {r:?}");
        let (seconds, volts) = (b.now() - from, b.volts(net).unwrap());
        let watts = volts * volts / ohms;
        println!("{ohms} ohm behind a limit of {LIMIT} A: {:.3} mW for {:.0} ms", watts * 1e3, seconds * 1e3);
        assert!(watts <= most_watts && seconds < 0.11, "{ohms} ohm: {watts} W for {seconds} s");
    }
}

/// The resistor of the light is bridged: nothing to see while the board is off, and none
/// while it is on, until somebody presses the button.
#[test]
fn a_short_behind_the_button_is_an_overload() {
    let (p, d) = device("lamp");
    let [resistor, light, button] = ["rled", "dled", "sw"].map(|path| d.part_by_path(path).unwrap());
    let pin = |pin| PinRef { part: resistor, pin };
    let press = TestAction::Operator {
        prompt: String::new(),
        prompt_zh: String::new(),
        acts: vec![(0.0, Action::Pulse { part: button, stimulus: "pressed".into(), value: 1.0, hold: 1.5 })],
        sees: vec![Expectation::Amps { part: light, range: Range::new(1e-3, f64::INFINITY), from: 0.4, to: 1.5 }],
        fitted: Vec::new(),
        seconds: 4.0,
    };
    let power = TestAction::Power { net: d.net_by_name("VIN").unwrap(), volts: 5.0, limit_amps: 0.05 };
    let act = |board: &Design| {
        let stand = Stand::new(&p, board, None, &[]).unwrap();
        let mut b = Bench::new(&stand, &stand.design, Room::USUAL).unwrap();
        assert_eq!(b.step(&power), Reading::Done);
        b.step(&press)
    };
    assert!(matches!(act(&d), Reading::Seen(seen) if seen[0].0), "a good board");
    let r = act(&damaged(&d, Fault::Bridge { a: pin(0), b: pin(1) }));
    assert!(matches!(r, Reading::Overload(amps) if amps > 0.05), "{r:?}");
}

/// The board says what it should and ends the line with a problem, which leaves it a while
/// later: the script reads to the end of the line, and so does the simulated jig.
#[test]
fn a_problem_at_the_end_of_the_line() {
    let (mut p, _) = device("node");
    let speak = |rest: &str| {
        format!(
            "#include \"board.h\"\n#include \"hal.h\"\nint main(void) {{\n    hal_uart_init(BOARD_SERIAL, 115200);\n    \
             hal_uart_puts(BOARD_SERIAL, \"T=22\");\n    hal_sleep_ms(60);\n    hal_uart_puts(BOARD_SERIAL, \"{rest}\\n\");\n    \
             for (;;)\n        hal_idle();\n}}\n"
        )
    };
    let mut says = |rest: &str| {
        p.overlay.insert("fw/main.c".into(), speak(rest));
        let d = nihilo_lang::compile(&p).design.unwrap();
        let f = nihilo_native::build_firmware(&p, &d).unwrap();
        let net = |name| d.net_by_name(name).unwrap();
        let serial = SerialPort { tx: net("SERIAL_TX"), rx: Some(net("SERIAL_RX")), baud: 115200, pair: false, hex: false, can: None };
        let stand = Stand::new(&p, &d, Some(serial), &f).unwrap();
        let mut b = Bench::new(&stand, &stand.design, Room::USUAL).unwrap();
        b.step(&TestAction::Power { net: net("V3V3"), volts: 3.3, limit_amps: 0.2 });
        b.step(&TestAction::Flash { net: net("mcu.PD1"), clock: None, image: String::new(), sha256: String::new() });
        b.step(&TestAction::Expect { text: "T=22".into(), within_seconds: 0.5, numbers: vec![], never: vec!["ERR".into()] })
    };
    assert!(matches!(says(" ERR 7"), Reading::Wrong(why) if why.contains("ERR 7")));
    assert!(matches!(says(" fine"), Reading::Text { line, .. } if line == "T=22 fine"));
}

/// A large capacitor behind a diode climbs for a minute. Whoever reads the meter then has a good
/// board in the hand as much as somebody who reads it at once.
#[test]
fn a_reading_that_climbs() {
    let (mut p, _) = device("node");
    let file = p.manifest.device.hardware.clone();
    let text = std::fs::read_to_string(p.root.join(&file)).unwrap();
    let plug = "    plug: Header4\n";
    assert!(text.contains(plug));
    let hoard = "    net TAP 3V\n    net HOARD 3V\n    tap: TestPoint\n    tap.P -- TAP\n    TAP -- into: Diode4148 -- HOARD\n    \
                 TAP -- rtap: Res(1M) -- GND\n    HOARD -- hoard: Cap(22uF) -- GND\n    HOARD -- rhoard: Res(1M) -- GND\n";
    p.overlay.insert(
        file,
        text.replace(plug, &format!("{plug}{hoard}")).replace("use connector/header\n", "use connector/header\nuse diode/1n4148w\n"),
    );
    let c = nihilo_lang::compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let f = nihilo_native::build_firmware(&p, &d).unwrap();
    let plan = watched(|w| test_plan(&p, &d, &rows(&d), &f, w)).unwrap_or_else(|e| panic!("{e:?}"));
    let tap = d.net_by_name("TAP").unwrap();
    let step = plan.steps.iter().find(|s| matches!(s.action, TestAction::MeasureOhms { from, .. } if from == tap));
    let TestAction::MeasureOhms { min, max, after_seconds, .. } = step.unwrap_or_else(|| panic!("{:#?}", plan.steps)).action else {
        unreachable!()
    };
    assert!((1.0..=5.0).contains(&after_seconds), "{after_seconds} s");
    // Too little would be lost: a short is still one.
    assert!(min > 100e3, "{min} ohm");
    let image = nihilo_native::build_with(&p, &d, &f).unwrap();
    let mut s = Session::start(&image, &d, &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None }).unwrap();
    s.hold_core(None, true).unwrap();
    s.stimulus(None, d.part_by_path("term").unwrap(), "connected", 0.0, 0.0).unwrap();
    s.inject(None, tap, Injection::Source { volts: 0.2, ohms: 1000.0 }).unwrap();
    let mut seen = Vec::new();
    for after in [0.0, 0.5, 2.0, 5.0, 10.0, 60.0, 300.0] {
        s.run_until(after_seconds + after).unwrap();
        let v = s.volts(0, tap).unwrap();
        seen.push(1000.0 * v / (0.2 - v));
    }
    println!("{min:.3e}..{max:.3e} ohm after {after_seconds} s: {seen:.0?}");
    assert!(seen.iter().all(|r| (min..=max).contains(r)), "{min:.3e}..{max:.3e} ohm after {after_seconds} s: {seen:.0?}");
}

/// A node of a bus says nothing by itself, and what it answers is no text. The jig asks it as the node beside it does in
/// the scenario, and hears whether the driver of the bus and what leads to it are soldered.
#[test]
fn a_node_of_a_bus_is_asked() {
    let (p, d) = device("bus");
    let l = rows(&d);
    let f = nihilo_native::build_firmware(&p, &d).unwrap();
    let plan = watched(|w| test_plan(&p, &d, &l, &f, w)).unwrap_or_else(|e| panic!("{e:?}"));
    let net = |name: &str| d.net_by_name(name).unwrap();
    let serial = SerialPort { tx: net("BUS_A"), rx: Some(net("BUS_B")), baud: 115200, pair: true, hex: true, can: None };
    assert_eq!(plan.serial, Some(serial));
    let at = |wanted: &TestAction| plan.steps.iter().position(|s| s.action == *wanted);
    let asked = at(&TestAction::Send { text: "01 03 00 10".into(), after_seconds: 0.1, then: Vec::new() })
        .unwrap_or_else(|| panic!("nobody asks: {:?} {:?}", plan.steps.iter().map(|s| &s.name).collect::<Vec<_>>(), plan.notes));
    let TestAction::Expect { text, numbers, .. } = &plan.steps[asked + 1].action else { panic!("{:?}", plan.steps[asked + 1]) };
    assert!(text == "01 03 02 00 2A" && numbers.is_empty(), "{text} {numbers:?}");
    let c = watched(|w| coverage(&p, &d, &l, &plan, &f, w)).unwrap_or_else(|e| panic!("{e:?}"));
    let pin = |path: &str, name: &str| {
        let part = d.part_by_path(path).unwrap();
        PinRef { part, pin: d.def(part).pin(name).unwrap() }
    };
    // Without A the node still answers a neighbour nearby: B alone, high or low, is a zero or a line at rest to a receiver
    // that takes 0 V between its wires for rest (THVD2450, SLLSF20B, 6.6).
    for (name, found) in [("A", false), ("B", true), ("D", true), ("R", true), ("DE", true), ("VCC", true)] {
        let open = Fault::Open { pin: pin("node.phy", name) };
        let (at, _) = c.faults.iter().enumerate().find(|(_, f)| f.0 == open).unwrap_or_else(|| panic!("no {open:?}"));
        assert_eq!(c.faults[at].1.is_some(), found, "{name} open: {}", c.reasons[at]);
    }
}

/// Whoever stops looking once a reading stands still sees the end that comes after a minute.
#[test]
fn a_reading_that_stands_still_has_ended() {
    let (p, d) = device("valve");
    let stand = Stand::new(&p, &d, None, &[]).unwrap();
    let mut early = 0;
    for net in (0..d.nets.len()).filter(|n| *n != d.ground) {
        let looks = Bench::new(&stand, &stand.design, Room::USUAL).unwrap().lasting(net, d.ground, None).unwrap();
        let (last, end) = (looks[looks.len() - 2], looks[looks.len() - 1].1);
        if last.0 >= 60.0 {
            continue;
        }
        early += 1;
        let mut s = Session::start(
            &nihilo_native::build(&p, &stand.design).unwrap(),
            &stand.design,
            &SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None },
        )
        .unwrap();
        s.inject(None, net, Injection::Source { volts: 0.2, ohms: 1000.0 }).unwrap();
        s.run_until(60.0).unwrap();
        let v = s.volts(0, net).unwrap();
        if end == OPEN_OHMS {
            // A meter shows no value above 5 Mohm.
            assert!(1000.0 * v / (0.2 - v) >= 5e6, "{}: {v} V after a minute, and nothing on the meter", d.nets[net].name);
            continue;
        }
        // Volts at the end of 1 kohm, which is what the meter sees.
        let then = 0.2 * end / (end + 1000.0);
        assert!((v - then).abs() < 5e-6, "{}: {v} V after a minute, {then} V after {} s", d.nets[net].name, last.0);
    }
    assert!(early > 0, "every reading was watched for a minute");
}

/// A model that computes with what the usual piece of its part has takes a good board for a bad
/// one. No reading may tell of it, so the plan does, and names what it hangs on.
#[test]
fn a_part_that_complains_on_good_boards_is_heard() {
    let (p, d) = device("scatter");
    let l = rows(&d);
    let plan = watched(|w| test_plan(&p, &d, &l, &[], w)).unwrap_or_else(|e| panic!("{e:?}"));
    let said: Vec<&Diag> = plan.notes.iter().filter(|n| n.code == "Q013").collect();
    let [note] = said[..] else { panic!("{:?}", plan.notes) };
    for part in ["`limit` says: ", "ohm at SET set no limit", "amps of `limit` at 7uA"] {
        assert!(note.message.contains(part), "{}", note.message);
    }
    // The usual board alone says nothing, and neither does a device without such a part.
    let (p, d) = device("charger");
    let plan = watched(|w| test_plan(&p, &d, &rows(&d), &[], w)).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(plan.notes.iter().all(|n| n.code != "Q013"), "{:?}", plan.notes);
}

/// A cell that is full takes nothing, and one that is not a third of an ampere: both are on good
/// boards, and the supply of the jig feeds both. More than twice of what they take it does not give.
#[test]
fn a_charger_starts_with_any_cell() {
    let (p, d) = device("charger");
    let l = rows(&d);
    let plan = watched(|w| test_plan(&p, &d, &l, &[], w)).unwrap_or_else(|e| panic!("{e:?}"));
    let power = plan.steps.iter().find(|s| matches!(s.action, TestAction::Power { .. })).unwrap();
    let TestAction::Power { limit_amps, .. } = power.action else { unreachable!() };
    assert!((0.5..=1.0).contains(&limit_amps), "the supply is set to {limit_amps} A");
    let cell = d.part_by_path("cell").unwrap();
    let stand = Stand::new(&p, &d, None, &[]).unwrap();
    for charge in [0.3, 0.5, 1.0] {
        let mut board = stand.design.clone();
        let def = board.parts[cell].def;
        board.defs[def].stimuli[0].default.value = charge;
        let mut b = Bench::new(&stand, &board, Room::USUAL).unwrap();
        let r = b.step(&power.action);
        assert_eq!(r, Reading::Done, "a cell that is {charge} full");
        if charge < 0.5 {
            let TestAction::Power { net, volts, .. } = power.action else { unreachable!() };
            let mut b = Bench::new(&stand, &board, Room::USUAL).unwrap();
            let Reading::Refused(why) = b.step(&TestAction::Power { net, volts, limit_amps: 0.005 }) else { panic!("5 mA are enough") };
            assert!(why.contains("gives 5mA") && why.contains("`chip`"), "{why}");
        }
    }
}

/// A node of a CAN bus that listens for its hub. The adapter of the jig sends the commands in the beat of the scenario:
/// the node answers otherwise if they come all at once or after a pause.
#[test]
fn a_node_of_a_can_bus_is_commanded() {
    let (p, d) = device("can");
    let l = rows(&d);
    let f = nihilo_native::build_firmware(&p, &d).unwrap();
    let plan = watched(|w| test_plan(&p, &d, &l, &f, w)).unwrap_or_else(|e| panic!("{e:?}"));
    let net = |name: &str| d.net_by_name(name).unwrap();
    let can = Some(CanLine { fast: 5_000_000, resistor: false });
    let serial = SerialPort { tx: net("CANH"), rx: Some(net("CANL")), baud: 1_000_000, pair: true, hex: false, can };
    assert_eq!(plan.serial, Some(serial));
    let at = |wanted: &TestAction| plan.steps.iter().position(|s| s.action == *wanted);
    let then = vec![(0.05, "101##102".to_string()), (0.1, "101##103".to_string())];
    let told = at(&TestAction::Send { text: "101##101".into(), after_seconds: 0.15, then })
        .unwrap_or_else(|| panic!("nobody commands: {:?} {:?}", plan.steps.iter().map(|s| &s.name).collect::<Vec<_>>(), plan.notes));
    let TestAction::Expect { text, numbers, .. } = &plan.steps[told + 1].action else { panic!("{:?}", plan.steps[told + 1]) };
    assert!(text == "181##10301" && numbers.is_empty(), "{text} {numbers:?}");
    let c = watched(|w| coverage(&p, &d, &l, &plan, &f, w)).unwrap_or_else(|e| panic!("{e:?}"));
    let pin = |path: &str, name: &str| {
        let part = d.part_by_path(path).unwrap();
        PinRef { part, pin: d.def(part).pin(name).unwrap() }
    };
    for name in ["CANH", "CANL", "TXD", "RXD", "VCC"] {
        let open = Fault::Open { pin: pin("phy", name) };
        let (at, _) = c.faults.iter().enumerate().find(|(_, f)| f.0 == open).unwrap_or_else(|| panic!("no {open:?}"));
        assert!(c.faults[at].1.is_some(), "{name} open: {}", c.reasons[at]);
    }
}

/// A node in the middle of the bus has no resistor, and without any the wires never get back to rest: then the one of the
/// adapter is on.
#[test]
fn an_adapter_ends_the_bus() {
    let (mut p, _) = device("can");
    let file = p.manifest.device.hardware.clone();
    let text = std::fs::read_to_string(p.root.join(&file)).unwrap();
    let end = "    CANH -- end: Res(120) -- CANL\n";
    assert!(text.contains(end));
    p.overlay.insert(file, text.replace(end, ""));
    let d = nihilo_lang::compile(&p).design.unwrap();
    let f = nihilo_native::build_firmware(&p, &d).unwrap();
    let net = |name: &str| d.net_by_name(name).unwrap();
    let answer = |resistor: bool| {
        let can = Some(CanLine { fast: 5_000_000, resistor });
        let serial = SerialPort { tx: net("CANH"), rx: Some(net("CANL")), baud: 1_000_000, pair: true, hex: false, can };
        let stand = Stand::new(&p, &d, Some(serial), &f).unwrap();
        let mut b = Bench::new(&stand, &stand.design, Room::USUAL).unwrap();
        assert_eq!(b.step(&TestAction::Power { net: net("V3V3"), volts: 3.3, limit_amps: 1.0 }), Reading::Done);
        let (net, clock) = (net("mcu.PA13"), Some(net("mcu.PA14")));
        assert_eq!(b.step(&TestAction::Flash { net, clock, image: String::new(), sha256: String::new() }), Reading::Done);
        assert_eq!(b.step(&TestAction::Send { text: "101##101".into(), after_seconds: 0.15, then: Vec::new() }), Reading::Done);
        b.step(&TestAction::Expect { text: "181##10100".into(), within_seconds: 0.1, numbers: Vec::new(), never: Vec::new() })
    };
    assert!(matches!(answer(true), Reading::Text { .. }), "{:?}", answer(true));
    assert!(matches!(answer(false), Reading::Wrong(_)), "{:?}", answer(false));
}
