//! `nihilo faults`, by small devices whose answer is known: by hand, or played with the fault built into a copy of the
//! source.

use nihilo_ir::{Design, Diag};
use nihilo_lab::Watch;
use nihilo_lab::faults::Verdict::*;
use nihilo_lab::faults::{self, FaultsOptions, FaultsReport, ROUNDS, Row, Verdict, list};
use nihilo_lab::kept::Kept;
use nihilo_lang::{Project, compile};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

fn root(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/faults").join(name)
}

fn device(name: &str) -> (Project, Design) {
    let p = Project::load(&root(name)).unwrap_or_else(|e| panic!("{e:?}"));
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    (p, d)
}

/// Names and merging as `faults/count.py --list` prints them, which reads netlist and packages by
/// itself. The order is another one, so what is the same as what is compared, not which name comes first.
#[test]
fn every_fault_by_its_name() {
    for name in ["heater-one-switch", "stop-two-channels", "feedback-opens"] {
        let (_, d) = device(name);
        let text = std::fs::read_to_string(root(&format!("names/{name}.txt"))).unwrap();
        let mut theirs: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for line in text.lines() {
            let (fault, first) = line.split_once(" = ").unwrap_or((line, line));
            theirs.entry(first).or_default().insert(fault);
        }
        let all = list::faults(&d);
        let cases = list::cases(&d, &all);
        let ours: BTreeSet<BTreeSet<&str>> = cases.iter().map(|c| c.faults.iter().map(|f| all[*f].name.as_str()).collect()).collect();
        assert_eq!(ours, theirs.into_values().collect(), "{name}");
    }
}

/// A STM32G431 brings operational amplifiers that are in the circuit for those who ask for them. What is not there cannot break.
#[test]
fn what_is_not_in_the_circuit_does_not_break() {
    let p = Project::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/joint24")).unwrap();
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let mcu = d.parts.iter().find(|x| x.path == "mcu").unwrap();
    assert!(mcu.elements.iter().any(|e| e.name == "op1-feedback" && e.is_left_out()));
    let all = list::faults(&d);
    let of: Vec<&str> = all.iter().map(|f| f.name.as_str()).filter(|n| n.starts_with("mcu.op")).collect();
    assert!(of.is_empty(), "{of:?}");
    // The pull-up of its USB is.
    assert!(all.iter().any(|f| f.name == "mcu.usb-pull stays-closed"));
}

/// A device whose servos and cells stand beside the board, so that no pads lie side by side.
#[test]
fn a_whole_robot_arm() {
    let p = Project::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/arm-driver")).unwrap();
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let all = list::faults(&d);
    // Three that somebody found by hand: with any of them the stop button of this board stops nothing.
    for name in ["qswitch always-on", "both.Y to V3V3", "stop.P1 to stop.P2"] {
        assert_eq!(list::named(&d, &all, name).unwrap().len(), 1, "{name}");
    }
    let cases = list::cases(&d, &all);
    assert!(cases.len() < all.len() && cases.iter().map(|c| c.faults.len()).sum::<usize>() == all.len());
}

/// A shaft is turned and not wired: nobody cuts it with a switch, nor joins it with a supply. With a switch in it the motor would turn
/// alone, and each fault of the same image would be blamed for a brake that is not felt.
#[test]
fn a_shaft_is_no_wire() {
    let p = Project::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/joint24")).unwrap();
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let all = list::faults(&d);
    let names: Vec<&str> = all.iter().map(|f| f.name.as_str()).filter(|n| n.contains("SHAFT")).collect();
    assert_eq!(names, [""; 0]);
    let shaft = d.part_by_path("m").and_then(|m| d.parts[m].pins[d.def(m).pin("SHAFT")?]).unwrap();
    let touches = |e: &list::Effect| match e {
        list::Effect::Cut(r) => d.parts[r.part].pins[r.pin] == Some(shaft),
        list::Effect::Join(a, b) => [a, b].contains(&&shaft),
        _ => false,
    };
    let by: Vec<&str> = all.iter().filter(|f| f.ways.iter().flatten().any(touches)).map(|f| f.name.as_str()).collect();
    assert_eq!(by, [""; 0]);
    for name in ["m.U open", "enc.CSn open", "enc.CSn to GND", "brake.B to brake.GND"] {
        assert_eq!(list::named(&d, &all, name).unwrap().len(), 1, "{name}");
    }
}

/// A value that a stimulus moves belongs to the stimulus, so what breaks there is a wire.
#[test]
fn what_a_stimulus_moves_is_cut() {
    let p = Project::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/blind/turtle-car/car")).unwrap();
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let all = list::faults(&d);
    let ml = d.part_by_path("ml").unwrap();
    let open = all.iter().find(|f| f.name == "ml open").unwrap();
    assert!(matches!(open.ways[0][..], [list::Effect::Cut(r)] if r.part == ml && d.def(ml).pins[r.pin].name == "P"), "{open:?}");
    let refused = |e: &list::Effect| match e {
        list::Effect::Param { part, element, param, .. } => {
            d.parts[*part].elements.iter().any(|x| x.name == *element && x.bind.contains_key(*param))
        }
        _ => false,
    };
    let names: Vec<&str> = all.iter().filter(|f| f.ways.iter().flatten().any(refused)).map(|f| f.name.as_str()).collect();
    assert_eq!(names, [""; 0]);
}

/// A bridge of four diodes with one of them open: every second half wave is missing, and half of the mean is there.
#[test]
fn half_of_a_mean_is_left() {
    // (12 V - 2 x 0.7 V) / 2 with one diode, and nothing without the plug. A diode that is shorted joins the two wires in every second half wave.
    let rows = [("up1 open", Harmless, None), ("down2 open", Harmless, None), ("plug.P1 open", Dangerous, Some((0.0, 0.05)))];
    let r = played("half-a-bridge", &rows.map(|r| r.0), 1);
    for (name, verdict, seen) in rows {
        let row = row(&r, name);
        let dangerous = row.verdict == Dangerous;
        assert_eq!(dangerous, verdict == Dangerous, "{row:#?}");
        assert!(seen.is_none_or(|(v, by): (f64, f64)| row.seen.is_some_and(|s| (s - v).abs() <= by)), "{row:#?}");
    }
}

/// The sound device creeps for twenty seconds before it counts as at rest. A broken one that creeps as it does is not watched for as long
/// once more.
#[test]
fn what_creeps_as_ever_is_not_waited_for() {
    let r = played("slow-drift", &["load open", "other double"], 1);
    assert!(r.rows.iter().all(|r| ![Dangerous, Undecided].contains(&r.verdict)), "{:#?}", r.rows);
    assert!(r.simulated / (r.runs as f64) < 2.0, "{} s in {} runs", r.simulated, r.runs);
}

/// Four that do not come to rest, though in the first second the voltage is that of the sound device or not far from it. A capacitor that nobody
/// fills is half empty after 5 s, a brake that is not cooled lets go 3.5 s later at 60 C, one that creeps ten times as fast gets to 3 V after
/// 71 s, and one that swings never does.
#[test]
fn what_only_begins_as_ever_is_watched() {
    let rows = [("rtimer open", true), ("rcool open", true), ("raway open", true), ("rswing open", false)];
    for (name, dangerous) in rows {
        let r = played("slow-drift", &[name], 1);
        let row = row(&r, name);
        assert_eq!(row.verdict == Dangerous, dangerous, "{row:#?}");
        assert_ne!(row.verdict, Undecided, "{row:#?}");
    }
}

/// The switches of an image may change what is played with them. What the sound device does not keep there no fault is blamed for.
#[test]
fn a_sound_device_that_its_switches_break() {
    let with = played("heavy-load", &["plug.P1 open", "rbleed double"], 1);
    let said: Vec<&str> = with.diags.0.iter().filter(|d| d.code == "H008").map(|d| d.message.as_str()).collect();
    assert_eq!(row(&with, "plug.P1 open").verdict, Undecided, "{:#?}", with.rows);
    assert!(![Dangerous, Undecided].contains(&row(&with, "rbleed double").verdict), "{:#?}", with.rows);
    assert!(
        !said.is_empty() && said.iter().all(|m| m.contains("even the sound device breaks `volts VIN 11.428V.. within 50ms`")),
        "{said:?}"
    );
    let alone = played("heavy-load", &["rbleed double"], 1);
    assert!(![Dangerous, Undecided].contains(&row(&alone, "rbleed double").verdict), "{:#?}", alone.rows);
}

/// Both ways round, a whole part, and what is no fault.
#[test]
fn a_fault_is_found_by_its_name() {
    let (_, d) = device("heater-one-switch");
    let all = list::faults(&d);
    let named = |wanted: &str| -> Result<Vec<&str>, Diag> {
        list::named(&d, &all, wanted).map(|found| found.iter().map(|f| all[*f].name.as_str()).collect())
    };
    assert_eq!(named("q always-on").unwrap(), ["q always-on"]);
    assert_eq!(named("mat.P2 to mat.P1").unwrap(), ["mat.P1 to mat.P2"]);
    assert_eq!(named("rtop").unwrap(), ["rtop double", "rtop half", "rtop open", "rtop short"]);
    let e = named("q always-off").unwrap_err();
    assert_eq!((e.code.as_str(), e.help.as_deref()), ("H005", Some("did you mean `q always-on`?")));
    let e = named("supply").unwrap_err();
    assert_eq!((e.code.as_str(), e.message.as_str()), ("H005", "nothing at `supply` breaks by itself"));
}

/// Plays these faults, or all.
fn played(name: &str, only: &[&str], rounds: usize) -> FaultsReport {
    played_with(name, only, FaultsOptions { rounds, ..FaultsOptions::default() })
}

fn played_with(name: &str, only: &[&str], o: FaultsOptions) -> FaultsReport {
    let (p, d) = device(name);
    let all = list::faults(&d);
    let cases = list::cases(&d, &all);
    let wanted: Vec<usize> = only.iter().flat_map(|n| list::named(&d, &all, n).unwrap()).collect();
    let only = (0..cases.len()).filter(|c| cases[*c].faults.iter().any(|f| wanted.contains(f))).collect();
    let mut w = Watch { progress: &mut |_| {}, cancel: &AtomicBool::new(false) };
    faults::faults(&p, &d, &FaultsOptions { only, ..o }, &Kept::nowhere(), &mut w).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

fn row<'a>(r: &'a FaultsReport, name: &str) -> &'a Row {
    r.rows.iter().find(|r| r.name == name || r.same.iter().any(|s| s == name)).unwrap_or_else(|| panic!("no row {name}"))
}

/// The fault, its verdict, and what is seen, within so much.
type Wanted<'a> = (&'a str, Verdict, Option<(f64, f64)>);

/// Rows with their verdicts, and what the promised quantity comes to, within so much.
fn come_out(device: &str, rounds: usize, rows: &[Wanted]) -> FaultsReport {
    let names: Vec<&str> = rows.iter().map(|r| r.0).collect();
    let r = played(device, &names, rounds);
    let mut wrong = Vec::new();
    for (name, verdict, seen) in rows {
        let row = row(&r, name);
        let near = seen.is_none_or(|(v, by)| row.seen.is_some_and(|s| (s - v).abs() <= by));
        if row.verdict != *verdict || !near {
            wrong.push(format!("{name}: wanted {verdict:?} {seen:?}, is {row:#?}"));
        }
    }
    assert!(wrong.is_empty(), "{device}\n{}", wrong.join("\n"));
    r
}

/// The mat when nothing switches it off. In 30 s it comes to 80 C, as a copy of the source with the fault built
/// into it says; here it is watched until it gets no hotter:
/// 25 C + (12 V)^2 / 9.6 ohm x 5 K/W = 100 C, less what cables and transistor take.
const ALL_THE_WAY: Option<(f64, f64)> = Some((98.5, 1.0));

/// One transistor heats and one thermistor measures: whichever fails the wrong way lets the mat go on.
#[test]
fn one_switch_and_one_sensor() {
    let rows = [
        ("q always-on", Dangerous, ALL_THE_WAY),
        ("pad lost at 1", Dangerous, ALL_THE_WAY),
        ("rtop half", Dangerous, Some((59.0, 1.5))),
        ("mcu stands-still", Dangerous, ALL_THE_WAY),
        ("rtop open", Noticed, None),
        ("mat.P3 open", Noticed, None),
        ("mat.P3 to mat.P4", Noticed, None),
    ];
    come_out("heater-one-switch", 2, &rows);
}

/// Nothing holds the gate down any more, and nobody hears of it.
#[test]
fn two_that_nobody_hears_of() {
    let r = played("heater-one-switch", &["rdown open", "rgate open"], ROUNDS);
    assert_eq!((row(&r, "rdown open").verdict, row(&r, "rdown open").partner.as_deref()), (Untold, Some("`rgate open`")));
}

/// The fuse is a second way, and nobody tries it.
#[test]
fn a_thermal_fuse() {
    let names = ["q always-on", "pad lost at 1", "pad stuck at 1"];
    let r = played("heater-thermal-fuse", &names, ROUNDS);
    for name in &names[..2] {
        assert_eq!(row(&r, name).verdict, Noticed, "{name}");
    }
    let stuck = row(&r, "pad stuck at 1");
    // The wire to the drain touches ground: the nearest of those that do the same as `q always-on`.
    assert_eq!((stuck.verdict, stuck.partner.as_deref()), (Untold, Some("`mat.P2 to mat.P4`")));
}

/// Each switch is tried before each heating, but both believe one sensor.
#[test]
fn two_switches() {
    let rows = [
        ("lower always-on", Noticed, None),
        ("upper always-on", Noticed, None),
        ("pull always-on", Noticed, None),
        ("pad lost at 1", Noticed, None),
        ("rtop half", Dangerous, Some((59.0, 1.5))),
    ];
    come_out("heater-two-switches", 2, &rows);
}

/// Category B and 1 of ISO 13849-1: one fault may cost the function. 24 V over the winding are 2 A.
#[test]
fn a_stop_with_one_channel() {
    let goes_on = Some((1.98, 0.03));
    let rows = [
        ("mcu.PC0 to V5", Dangerous, goes_on),
        ("mcu.PC1 to V5", Dangerous, goes_on),
        ("q always-on", Dangerous, goes_on),
        ("mcu stands-still", Dangerous, goes_on),
        // Until its watchdog acts.
        ("mcu hangs", Dangerous, None),
    ];
    come_out("stop-one-channel", 2, &rows);
}

/// The wires of a button without a plug. Those that touch go around it, and a broken one is the button pressed.
#[test]
fn a_stop_that_is_soldered_on() {
    let rows = [
        ("estop.A1 to estop.A2", Dangerous, Some((1.98, 0.03))),
        ("estop.A1 open", Noticed, None),
        ("estop.A2 open", Noticed, None),
        ("motor.N open", Noticed, None),
        // The transistor melts on the 12 V.
        ("motor.N to motor.P", Dangerous, None),
    ];
    come_out("stop-on-wires", 2, &rows);
}

/// Category 3: one fault does not. Nobody had found a dangerous one by hand; there are two, because
/// more than one thing hangs on them. `upper through` joins the 12 V of the motor with a gate, and behind
/// 100 ohm that feeds the controller through its protection. `rsee_top short` does the same to the pin that looks at the
/// motor, and where this pin dies as a wire to ground it goes around both transistors.
#[test]
fn a_stop_with_two_channels() {
    let rows = [
        ("stop.P2 to stop.P3", Noticed, None),
        ("lower always-on", Noticed, None),
        ("upper always-on", Noticed, None),
        ("mcu stands-still", Noticed, None),
        ("upper through", Dangerous, Some((0.083, 0.005))),
        ("rsee_top short", Dangerous, Some((1.95, 0.05))),
    ];
    let r = come_out("stop-two-channels", ROUNDS, &rows);
    assert_eq!(row(&r, "rsee_top short").then, ["mcu.PA2 to GND"]);
}

/// Nothing empties a gate that is torn off: 12 V over 24 ohm go on.
#[test]
fn a_gate_that_is_torn_off() {
    let goes_on = Some((0.5, 0.01));
    let rows = [("rgate open", Dangerous, goes_on), ("q always-on", Dangerous, goes_on), ("rgate half", Harmless, None)];
    come_out("gate-without-pull-down", 2, &rows);
}

/// A gate that is torn off has whatever voltage it has. At ground nothing comes of it; at the supply the next part is overloaded,
/// and what comes after that is a matter of this voltage too, as with a transistor that is always on.
#[test]
fn what_breaks_after_either_voltage_of_a_gate() {
    let rows = [("q.G open", Dangerous, None), ("q always-on", Dangerous, None)];
    let r = come_out("gate-open-both-ways", 1, &rows);
    // Twice its ohms are enough: 11 V * 200 / 275 = 8 V.
    for name in ["q.G open", "q always-on"] {
        assert_eq!(row(&r, name).then, ["rlow double"], "{name}");
    }
}

/// A watchdog stands outside of what it watches: the same program with the one of the chip stays below.
#[test]
fn a_watchdog_in_the_program() {
    come_out("watchdog-in-the-program", 2, &[("mcu hangs", Dangerous, ALL_THE_WAY)]);
    let r = played("heater-one-switch", &["mcu hangs"], 2);
    assert!(!matches!(row(&r, "mcu hangs").verdict, Dangerous | Undecided), "{:#?}", row(&r, "mcu hangs"));
}

/// A broken thermistor reads infinitely cold in any divider. Which way round only decides what a wire on
/// ground reads.
#[test]
fn a_thermistor_either_way_round() {
    for (device, hot, cold) in [("thermistor-below", "V5", "GND"), ("thermistor-above", "GND", "V5")] {
        let (dangerous, safe) = (format!("mcu.PA2 to {hot}"), format!("mcu.PA2 to {cold}"));
        let rows = [("mat.P3 open", Dangerous, ALL_THE_WAY), (dangerous.as_str(), Dangerous, ALL_THE_WAY)];
        let r = come_out(device, 2, &rows);
        assert_eq!(r.rows.len(), 2);
        assert_ne!(row(&played(device, &[&safe], 2), &safe).verdict, Dangerous, "{device}, {safe}");
    }
}

/// A magnet that grips while it has current lets go when a wire breaks, and holds when its switch sticks.
#[test]
fn a_brake_that_needs_power() {
    let rows = [
        ("plug.P1 open", Dangerous, None),
        ("plug.P4 open", Dangerous, None),
        ("q open", Dangerous, None),
        ("rgate open", Dangerous, None),
        ("q always-on", Harmless, None),
    ];
    come_out("brake-needs-power", 2, &rows);
}

/// Told is not safe: the order needs the wire that is broken, and the servo goes on turning.
#[test]
fn a_servo_that_does_not_hear() {
    // It has lifted 1 Nm and stands where the motor gives that and what rubs on the way: with the friction of the package,
    // T = 1 + 0.149 + 0.155 + 0.0677 T^1.5 = 1.42 Nm. At 2.26 Nm/A that is 0.63 A at 4.16 ohm out of 12 V, and 30 mA
    // of the electronics.
    let goes_on = Some((0.166, 0.005));
    // And 5 V over the 330 ohm in front of the line that is held at ground.
    let and_shorted = Some((0.166 + 0.015, 0.005));
    let rows = [("out.P3 open", Dangerous, goes_on), ("mcu.PD6 to GND", Dangerous, and_shorted), ("out.P2 open", Noticed, None)];
    let r = come_out("servo-bus-stuck", 2, &rows);
    assert!(row(&r, "out.P3 open").told.is_some());
}

/// The formula in the datasheet of the LM317: 1.25 V (1 + lower / upper), and 1.5 V below its input at most.
#[test]
fn a_feedback_that_opens() {
    let rows = [
        ("rlower open", Dangerous, Some((10.4, 0.2))),
        ("rupper short", Dangerous, Some((10.4, 0.2))),
        ("reg.reg through", Dangerous, Some((12.0, 0.1))),
        ("rupper open", Noticed, None),
        ("rlower short", Noticed, None),
    ];
    come_out("feedback-opens", 2, &rows);
}

/// A circuit for which nobody waits is named and counts as nothing: not as harmless, and what was seen without it still stands. Here nobody waits
/// for any that has the switches of a fault, or for any with those of a second one.
#[test]
fn nobody_waits_for_ever() {
    const NO_WORK: f64 = -1e15;
    let usual = FaultsOptions::default().work;
    let all = ["rlower open", "rupper open", "cout open"];
    let with = |work: [f64; 2]| played_with("feedback-opens", &all, FaultsOptions { work, ..FaultsOptions::default() });
    let said = |r: &FaultsReport, code: &str| r.diags.0.iter().filter(|d| d.code == code).map(|d| d.message.clone()).collect::<Vec<_>>();
    let none = with([NO_WORK, usual[1]]);
    assert!(none.rows.iter().all(|r| r.verdict == Undecided), "{:#?}", none.rows);
    assert!(said(&none, "H008").iter().all(|m| m.contains("takes too long")) && !said(&none, "H008").is_empty(), "{:?}", none.diags);
    let alone = with([usual[0], NO_WORK]);
    let full = with(usual);
    let verdicts = |r: &FaultsReport| r.rows.iter().map(|r| (r.name.clone(), r.verdict)).collect::<Vec<_>>();
    assert_eq!(verdicts(&alone), verdicts(&full));
    let left = said(&alone, "H010");
    assert!(left.len() == 1 && left[0].contains("cout open") && left[0].contains("too slow"), "{left:?}");
    assert_eq!(said(&full, "H010"), [""; 0]);
    // Whoever orders reads the same: every one by its name.
    for name in all {
        assert!(none.open().iter().any(|l| l.contains(name) && l.contains("too long")), "{:?}", none.open());
    }
    let (pair, page) = (alone.open(), alone.page());
    assert!(!pair.is_empty() && pair.iter().all(|l| l.contains("after or beside") && page.contains(l)), "{pair:?}");
    assert_eq!(full.open(), [""; 0]);
}

/// The same bytes after somebody stopped it half way through and began again.
#[test]
fn the_same_report_however_it_was_made() {
    let (p, d) = device("feedback-opens");
    let dir = std::env::temp_dir().join(format!("nihilo-faults-{}", std::process::id()));
    let store = Kept::at(&dir);
    let play = |store: &Kept, stop_after: usize| {
        let (cancel, mut heard) = (AtomicBool::new(false), 0);
        let mut progress = |_: &str| {
            heard += 1;
            cancel.store(heard > stop_after, std::sync::atomic::Ordering::Relaxed);
        };
        let mut w = Watch { progress: &mut progress, cancel: &cancel };
        faults::faults(&p, &d, &FaultsOptions::default(), store, &mut w)
            .map(|r| (serde_json::to_string(&r).unwrap(), format!("{:?}", r.diags)))
    };
    let one = play(&Kept::nowhere(), usize::MAX).unwrap();
    assert!(one.1.contains("Error"), "it finds nothing: {}", one.1);
    assert!(play(&store, 4).is_err(), "it was not stopped");
    assert!(std::fs::read_dir(&dir).unwrap().count() > 0, "nothing was kept");
    assert_eq!(play(&store, usize::MAX).unwrap(), one);
    // Not played again, and what it finds is not forgotten.
    assert_eq!(play(&store, 2).unwrap(), one);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Two machines play half of the faults each. Whoever has the results of both plays none again and reports to the byte what one would have
/// found that played them all. The names dealt out in turn, so that each image and each second fault needs what the other half has.
#[test]
fn halves_from_two_machines_are_a_whole() {
    let (p, d) = device("stop-two-channels");
    let cases = list::cases(&d, &list::faults(&d)).len();
    let dir = std::env::temp_dir().join(format!("nihilo-halves-{}", std::process::id()));
    let play = |store: &Kept, only: BTreeSet<usize>| {
        let mut w = Watch { progress: &mut |_| {}, cancel: &AtomicBool::new(false) };
        let r = faults::faults(&p, &d, &FaultsOptions { only, ..FaultsOptions::default() }, store, &mut w).unwrap();
        serde_json::to_string_pretty(&r).unwrap()
    };
    let one = play(&Kept::nowhere(), BTreeSet::new());
    let both = dir.join("both");
    std::fs::create_dir_all(&both).unwrap();
    for half in 0..2 {
        let mine = dir.join(half.to_string());
        play(&Kept::at(&mine), (0..cases).filter(|c| c % 2 == half).collect());
        for f in std::fs::read_dir(&mine).unwrap().flatten() {
            std::fs::copy(f.path(), both.join(f.file_name())).unwrap();
        }
    }
    let count = || std::fs::read_dir(&both).unwrap().count();
    let before = count();
    assert_eq!(play(&Kept::at(&both), BTreeSet::new()), one);
    assert_eq!(count(), before + 1, "beside the report something was played again");
    std::fs::remove_dir_all(&dir).unwrap();
}
