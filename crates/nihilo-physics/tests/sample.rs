//! The sample with a finished layout, as it is and with mistakes.

mod support;

use nihilo_ir::*;
use nihilo_physics::*;
use support::*;

struct Sample {
    d: Design,
    l: Layout,
    watts: Vec<f64>,
    amps: Vec<(PinRef, f64)>,
    run: SimReport,
}

impl Sample {
    fn new() -> Sample {
        let (d, l) = sentinel();
        Sample { watts: sentinel_watts(&d), amps: sentinel_amps(&d), run: sentinel_run(&d), d, l }
    }

    fn report(&self) -> PhysicsReport {
        report(&self.d, &self.l, &self.watts, &self.amps, std::slice::from_ref(&self.run))
    }

    /// What is found, but for what the device does to its own sensor. That is always there, and
    /// `a_sensor_that_feels_its_own_device` looks at it.
    fn diags(&self) -> Vec<Diag> {
        let r = self.report();
        show(&self.d, &r);
        let found = findings(&self.d, &r).0;
        found.iter().for_each(|f| println!("{:?} {} {}", f.severity, f.code, f.message));
        found.into_iter().filter(|f| f.code != "P007").collect()
    }

    /// Codes, severities and subjects of it.
    fn findings(&self) -> Vec<(String, Severity, String)> {
        self.diags().into_iter().map(|f| (f.code, f.severity, f.subject.first().cloned().unwrap_or_default())).collect()
    }

    /// The display takes this current, and everything on its way does.
    fn load_display(&mut self, amps: f64) {
        let more = [
            ("oled.VCC", amps),
            ("oled.GND", -amps),
            ("usb.ldo.VOUT", -amps),
            ("usb.ldo.VIN", amps),
            ("usb.j.VBUS", -amps),
            ("usb.j.GND", amps),
        ];
        for (name, more) in more {
            let pin = pin(&self.d, name);
            self.amps.iter_mut().find(|a| a.0 == pin).unwrap().1 += more;
        }
    }
}

fn has(found: &[(String, Severity, String)], code: &str, severity: Severity, about: &str) -> bool {
    found.iter().any(|(c, s, a)| c == code && *s == severity && a == about)
}

#[test]
fn nothing_to_complain_about() {
    let s = Sample::new();
    assert_eq!(s.findings(), []);
}

/// The same power is fine with the ground area and too much without.
#[test]
fn a_regulator_without_copper() {
    // The sample allows its board 75 C. Without that limit the part counts.
    for (watts, board_c, about) in [(0.12, Some(75.0), "board"), (0.28, None, "usb.ldo")] {
        let mut s = Sample::new();
        let ldo = part(&s.d, "usb.ldo");
        (s.watts[ldo], s.d.limits.board_c) = (watts, board_c);
        assert_eq!(s.findings(), []);
        s.l.pours.clear();
        s.l.tracks.iter_mut().for_each(|t| t.width_mm = t.width_mm.min(0.2));
        let found = s.findings();
        assert!(has(&found, "P001", Severity::Error, about), "{watts} W: {found:?}");
    }
}

/// What turns no power into heat cannot turn less. Every part leaks a little.
#[test]
fn advice_for_what_others_heat() {
    let mut s = Sample::new();
    let (ldo, cout) = (part(&s.d, "usb.ldo"), part(&s.d, "usb.cout"));
    (s.watts[ldo], s.watts[cout]) = (1.0, 2e-8);
    let found = findings(&s.d, &s.report()).0;
    let help = |about: &str| {
        let hot = found.iter().find(|f| f.code == "P001" && f.subject.iter().any(|s| s == about));
        hot.and_then(|f| f.help.as_deref()).unwrap_or_else(|| panic!("{about}: {found:?}"))
    };
    assert!(help("usb.ldo").starts_with("let it turn less power into heat"), "{}", help("usb.ldo"));
    assert!(help("usb.cout").contains(" heated by their surroundings"), "{}", help("usb.cout"));
}

/// `85 C hot, its limit is 85 C` leaves everybody to guess.
#[test]
fn a_limit_missed_by_little() {
    let mut s = Sample::new();
    let ldo = part(&s.d, "usb.ldo");
    s.watts[ldo] = 0.5;
    let hot = s.report().thermal.unwrap().parts.iter().find(|p| p.part == ldo).unwrap().junction_c;
    let id = s.d.parts[ldo].def;
    for (limit, digits) in [(hot - 0.04, 2), (hot - 0.4, 1), (hot - 3.0, 0)] {
        s.d.defs[id].ratings.junction_c = Some(Range::new(-40.0, limit));
        let found = findings(&s.d, &s.report()).0;
        let text = &found.iter().find(|f| f.code == "P001" && f.subject == ["usb.ldo"]).unwrap().message;
        let ends = text.split(" gets ").nth(1).unwrap();
        let numbers: Vec<&str> =
            [ends.split(" C").next(), text.rsplit(" is ").next().map(|t| t.trim_end_matches(" C"))].into_iter().flatten().collect();
        assert_ne!(numbers[0], numbers[1], "{text}");
        assert!(numbers.iter().all(|n| n.split('.').nth(1).map_or(0, str::len) <= digits), "{text}");
    }
}

/// What the case is printed from matters in a warm room.
#[test]
fn a_case_that_goes_soft() {
    let warning = Some(Severity::Warning);
    for (plastic, room, severity) in
        [("PLA", 40.0, None), ("PLA", 50.0, warning), ("PLA", 55.0, Some(Severity::Error)), ("PETG", 50.0, None)]
    {
        let mut s = Sample::new();
        s.d.enclosure.as_mut().unwrap().material = plastic.into();
        s.d.limits.ambient_c.max = room;
        let found: Vec<_> = s.findings().into_iter().filter(|f| f.0 == "P006").collect();
        let wanted: Vec<_> = severity.map(|x| ("P006".to_string(), x, "enclosure".to_string())).into_iter().collect();
        assert_eq!(found, wanted, "{plastic} in a room of {room} C");
    }
}

/// The sample is a thermometer, and warms its own sensor. Its 108 mW leave through 76 cm2 of
/// outer surface: with the 3.5 to 5.5 W/m2K that makers of cabinets state, the air inside gets
/// 2.6 to 4.1 K warmer. The board, 38 cm2 at some 10 W/m2K, is up to 2.8 K warmer than that air.
#[test]
fn a_sensor_that_feels_its_own_device() {
    let mut s = Sample::new();
    let found = |s: &Sample| findings(&s.d, &s.report()).0.into_iter().filter(|f| f.code == "P007").collect::<Vec<_>>();
    let rise = |f: &Diag| f.data["rise_kelvin"].as_f64().unwrap();
    let busy = found(&s);
    assert_eq!(busy.len(), 1, "{busy:?}");
    assert!(busy[0].severity == Severity::Warning && busy[0].subject == ["env"], "{busy:?}");
    assert!((2.6..6.9).contains(&rise(&busy[0])), "{busy:?}");
    // One that watches the regulator is there for this, and one that watches a part without heat is not.
    let (env, cold) = (part(&s.d, "env"), s.watts.iter().position(|w| *w == 0.0).unwrap());
    let ldo = part(&s.d, "usb.ldo");
    for (watched, told) in [(ldo, 0), (cold, 1)] {
        s.d.parts[env].hints.push(PlacementHint::Feels { part: watched });
        assert_eq!(found(&s).len(), told);
        s.d.parts[env].hints.pop();
    }
    // Half of the heat, half of the rise; a tenth of it nobody notices.
    s.watts.iter_mut().for_each(|w| *w /= 2.0);
    let quiet = found(&s);
    assert!(quiet.len() == 1 && (rise(&quiet[0]) / rise(&busy[0]) - 0.5).abs() < 0.1, "{quiet:?}");
    s.watts.iter_mut().for_each(|w| *w /= 5.0);
    assert_eq!(found(&s).len(), 0);
}

/// One ampere to the display, in a track of 0.1 mm over ground, and half as much again: 2.25 times the
/// heat, so what was a warning is an error.
#[test]
fn a_thin_supply_track() {
    let mut s = Sample::new();
    s.load_display(1.0);
    assert_eq!(s.findings(), []);
    let v3v3 = net(&s.d, "V3V3");
    s.l.tracks.iter_mut().filter(|t| t.net == v3v3).for_each(|t| t.width_mm = 0.1);
    assert!(has(&s.findings(), "P003", Severity::Warning, "V3V3"), "{:?}", s.findings());
    s.load_display(0.5);
    let found = s.findings();
    assert!(has(&found, "P003", Severity::Error, "V3V3"), "{found:?}");
    assert!(has(&found, "P002", Severity::Warning, "V3V3"), "{found:?}");
    // A gap in the copper.
    s.l.tracks.retain(|t| t.net != v3v3);
    let found = s.findings();
    assert!(has(&found, "P002", Severity::Error, "V3V3"), "{found:?}");
}

/// Pull-ups that are too weak for the bus: 0.85 RC from 30 to 70 %.
#[test]
fn slow_edges() {
    for (ohms, severity) in [(4.7e3, None), (9.0e3, Some(Severity::Warning)), (15e3, Some(Severity::Error))] {
        let mut s = Sample::new();
        let sda = net(&s.d, "BUS_SDA");
        s.run.nodes[0].nets[sda].rise_seconds = (7.0f64 / 3.0).ln() * ohms * 35e-12;
        let found = s.findings();
        match severity {
            Some(severity) => assert!(found.len() == 1 && has(&found, "P004", severity, "BUS_SDA"), "{ohms}: {found:?}"),
            None => assert_eq!(found, [], "{ohms}"),
        }
    }
}

/// A level that a receiver may not take for high.
#[test]
fn weak_levels() {
    // The display wants 0.8 of its supply, 2.64 V.
    for (high, severity) in [(3.0, None), (2.8, Some(Severity::Warning)), (2.6, Some(Severity::Error))] {
        let mut s = Sample::new();
        let sda = net(&s.d, "BUS_SDA");
        s.run.nodes[0].nets[sda].lowest_high = Some(high);
        let found = s.findings();
        match severity {
            Some(severity) => assert!(found.len() == 1 && has(&found, "P004", severity, "BUS_SDA"), "{high}: {found:?}"),
            None => assert_eq!(found, [], "{high}"),
        }
    }
}

/// Edges that a line makes by itself while it comes to rest.
#[test]
fn a_line_that_swings() {
    let mut s = Sample::new();
    let sda = net(&s.d, "BUS_SDA");
    s.run.nodes[0].nets[sda].swings = 4;
    let found = s.diags();
    assert_eq!(s.findings(), [("P018".into(), Severity::Warning, "BUS_SDA".into())]);
    assert_eq!(
        found[0].message,
        "BUS_SDA swings through both levels of oled.SDA before it comes to rest: 4 edges in one run that nobody made"
    );
}

/// A gate that wakes up at 1.7 V while its supply still rises gives a pulse of 47 ns as high as that supply, and its output stays low from
/// then on: 74HC00 as a latch. 1.7 V was held against the 2.64 V that are asked for at 3.3 V. The simulator takes down no level of such a
/// time, so the report knows of no high one. A line that goes up for good and stops at 1.9 V is a weak high all the same, and one that
/// stays at 0.9 V a weak low.
#[test]
fn a_pulse_on_the_way_up_is_no_level() {
    for (most, last, low, high, found) in
        [(1.7, 0.0, 0.0, None, None), (1.9, 1.9, 0.0, Some(1.9 - 2.64), Some("high")), (3.3, 0.9, 0.9, None, Some("low"))]
    {
        let mut s = Sample::new();
        let sda = net(&s.d, "BUS_SDA");
        let n = &mut s.run.nodes[0].nets[sda];
        (n.lowest_high, n.highest_low) = (None, None);
        (n.min_volts, n.max_volts, n.final_volts) = (low, most, last);
        let r = s.report();
        let seen = r.edges.iter().find(|e| e.net == sda).unwrap().high_margin_volts;
        assert!(seen.zip(high).map_or(seen == high, |(a, b)| (a - b).abs() < 1e-9), "{most}: {seen:?}");
        let said: Vec<String> = s.diags().into_iter().filter(|f| f.code == "P004").map(|f| f.message).collect();
        assert_eq!(said.len(), usize::from(found.is_some()), "{said:?}");
        assert!(found.is_none_or(|which| said[0].starts_with(&format!("the {which} level of BUS_SDA"))), "{said:?}");
    }
}

/// Who asks for what, and who does not manage it.
#[test]
fn levels_say_whose_they_are() {
    let said = |change: fn(&mut NetStress)| {
        let mut s = Sample::new();
        let sda = net(&s.d, "BUS_SDA");
        change(&mut s.run.nodes[0].nets[sda]);
        let mut found = s.diags();
        assert_eq!(found.len(), 1, "{found:?}");
        let f = found.remove(0);
        (f.message, f.help.unwrap())
    };
    let (message, help) = said(|n| n.lowest_high = Some(2.8));
    assert_eq!(message, "the high level of BUS_SDA is 2.8V, only 160mV above the 2.64V that oled.SDA asks for at least");
    assert!(help.contains("a driver at a lower supply"), "{help}");
    let (message, help) = said(|n| n.highest_low = Some(0.7));
    assert_eq!(message, "the low level of BUS_SDA is 700mV, oled.SDA asks for 660mV at most");
    assert!(help.contains("a weaker pull-up") && help.contains("weakest driver is"), "{help}");
}

/// No contact and no output is as fast as its model.
#[test]
fn edges_take_their_time() {
    let mut s = Sample::new();
    let sda = net(&s.d, "BUS_SDA");
    let n = &mut s.run.nodes[0].nets[sda];
    (n.rise_seconds, n.fall_seconds) = (0.76e-12, 0.0);
    let r = s.report();
    let e = r.edges.iter().find(|e| e.net == sda).unwrap();
    assert_eq!((e.rise_seconds, e.fall_seconds), (1e-9, 0.0));
}

/// A clock of 8 MHz with quick edges on the track to the sounder: something to look
/// at above ground, too loud where the ground has gone.
#[test]
fn a_long_loop() {
    let mut s = Sample::new();
    let tone = net(&s.d, "TONE");
    s.run.nodes[0].nets[tone] = toggling(0.0, 3.3, 80_000_000, 1e-9, 1e-9);
    let before = s.findings();
    s.l.pours.clear();
    let after = s.findings();
    assert_eq!(before, [("P005".into(), Severity::Warning, "TONE".into())]);
    assert!(has(&after, "P005", Severity::Error, "TONE"), "{after:?}");
}

/// Seconds this thread has computed: other programs do not count.
fn busy() -> Option<f64> {
    let text = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
    Some(text.split(' ').next()?.parse::<f64>().ok()? * 1e-9)
}

#[test]
fn takes_less_than_a_second() {
    let s = Sample::new();
    let Some(start) = busy() else { return };
    s.report();
    let taken = busy().unwrap() - start;
    println!("{taken:.3} s");
    // Builds for tests are optimised less.
    assert!(taken < if cfg!(debug_assertions) { 2.0 } else { 1.0 }, "{taken:.3} s");
}

/// The same bytes every time.
#[test]
fn repeats_itself() {
    let s = Sample::new();
    let text = || serde_json::to_string(&s.report()).unwrap();
    assert_eq!(text(), text());
}

/// A regulator that cooks the whole board is one thing to repair, and not one finding for each
/// part around it.
#[test]
fn one_fire_is_told_once() {
    let Sample { d, l, .. } = Sample::new();
    let mut watts = vec![0.0; d.parts.len()];
    watts[part(&d, "usb.ldo")] = 6.0;
    let hot = nihilo_physics::heat(&d, &l, &watts, d.limits.ambient_c.max);
    let too_hot = hot.parts.iter().filter(|p| p.limit_c.is_some_and(|limit| p.junction_c > limit)).count();
    assert!(too_hot > 10, "{too_hot}");
    for late in [false, true] {
        let r = PhysicsReport { thermal: Some(hot.clone()), ..PhysicsReport::default() };
        let cool = nihilo_physics::heat(&d, &l, &vec![0.0; d.parts.len()], d.limits.ambient_c.max);
        let r = if late { PhysicsReport { thermal: Some(cool), lasting: r.thermal, ..PhysicsReport::default() } } else { r };
        let found: Vec<Diag> = findings(&d, &r).0.into_iter().filter(|f| f.code == "P001" && f.subject != ["board"]).collect();
        println!("{:#?}", found.iter().map(|f| &f.message).collect::<Vec<_>>());
        // The regulator by itself, and all the others together.
        let [own, others] = &found[..] else { panic!("{found:?}") };
        assert_eq!(own.subject, ["usb.ldo"]);
        assert!(others.message.contains("most of it comes from usb.ldo (6.00 W)"), "{}", others.message);
        assert_eq!((others.subject.len(), others.data["parts"].as_array().unwrap().len()), (too_hot - 1, too_hot - 1));
        assert_eq!(others.severity, if late { Severity::Warning } else { Severity::Error });
    }
}
