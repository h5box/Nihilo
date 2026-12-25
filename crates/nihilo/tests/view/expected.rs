//! What the page has to show, worked out from the reports a second time and in
//! another way than the page does it.

use super::scene::Show;
use nihilo_geom::copper;
use nihilo_ir::*;
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::path::Path;

// ---------------------------------------------------------------------------
// Numbers as people in the United States write them

/// Half rounds up, on the digits one would write down.
fn decimal(v: f64, places: i32, least: usize) -> String {
    let text = format!("{}", v.abs());
    let (whole, part) = text.split_once('.').unwrap_or((&text, ""));
    let mut digits: Vec<u8> = whole.bytes().chain(part.bytes()).map(|b| b - b'0').collect();
    let mut point = whole.len();
    let keep = usize::try_from(point as i32 + places).unwrap();
    if keep < digits.len() {
        let mut carry = digits[keep] >= 5;
        digits.truncate(keep);
        for d in digits.iter_mut().rev() {
            if carry {
                (*d, carry) = if *d == 9 { (0, true) } else { (*d + 1, false) };
            }
        }
        if carry {
            digits.insert(0, 1);
            point += 1;
        }
    }
    let digit = |i: usize| char::from(b'0' + digits.get(i).copied().unwrap_or(0));
    let mut out = String::new();
    for i in 0..point {
        if i > 0 && (point - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit(i));
    }
    let mut behind: String = (point..point + places.max(0) as usize).map(digit).collect();
    while behind.len() > least && behind.ends_with('0') {
        behind.pop();
    }
    if !behind.is_empty() {
        out = format!("{out}.{behind}");
    }
    if v < 0.0 && digits.iter().any(|d| *d > 0) { format!("-{out}") } else { out }
}

fn count(v: impl TryInto<u32>) -> String {
    decimal(f64::from(v.try_into().ok().unwrap()), 0, 0)
}

fn usd(v: f64) -> String {
    format!("${}", decimal(v, if v.abs() < 0.1 { 4 } else { 2 }, 2))
}

/// In a column, where digits stand under each other.
fn price(v: f64) -> String {
    let places = if v.abs() < 0.1 { 4 } else { 2 };
    format!("${}", decimal(v, places as i32, places))
}

fn celsius(v: f64) -> String {
    format!("{} °C", decimal(v, 1, 0))
}

/// Three digits and a prefix.
fn si(v: f64, unit: &str) -> String {
    let steps = [(9, "G"), (6, "M"), (3, "k"), (0, ""), (-3, "m"), (-6, "µ"), (-9, "n"), (-12, "p")];
    let (power, prefix) = if v == 0.0 { (0, "") } else { steps.into_iter().find(|(p, _)| v.abs() >= 0.9995 * 10f64.powi(*p)).unwrap() };
    let v = v / 10f64.powi(power);
    let places = 2 - v.abs().max(1.0).log10().floor() as i32;
    format!("{} {prefix}{unit}", decimal(v, places, 0))
}

fn percent(good: f64, all: f64) -> String {
    let v = 100.0 * good / all;
    match v {
        _ if v > 99.0 && v < 100.0 => format!("{} %", decimal((v * 10.0).floor() / 10.0, 1, 0)),
        // Two digits of what is small.
        _ if v > 0.0 && v < 1.0 => format!("{} %", decimal(v, 1 - v.log10().floor() as i32, 0)),
        _ if v < 10.0 => format!("{} %", decimal(v, 1, 0)),
        _ => format!("{} %", decimal(v, 0, 0)),
    }
}

fn share(good: usize, all: usize) -> String {
    format!("{} of {}", count(good), count(all))
}

fn between(min: f64, max: f64, unit: &str) -> String {
    match (min.is_finite(), max.is_finite()) {
        (true, true) => format!("between {} and {}", si(min, unit), si(max, unit)),
        (true, false) => format!("at least {}", si(min, unit)),
        (false, true) => format!("at most {}", si(max, unit)),
        (false, false) => "any value".into(),
    }
}

// ---------------------------------------------------------------------------
// Words

fn class(c: PartClass) -> &'static str {
    match c {
        PartClass::Resistor => "Resistor",
        PartClass::Capacitor => "Capacitor",
        PartClass::Diode => "Diode",
        PartClass::Led => "Light",
        PartClass::Regulator => "Voltage regulator",
        PartClass::Mcu => "Microcontroller",
        PartClass::Display => "Display",
        _ => panic!("no word for {c:?}"),
    }
}

fn verdict(v: Verdict) -> &'static str {
    match v {
        Verdict::Unharmed => "unharmed",
        Verdict::Recovered => "recovered by itself",
        Verdict::Unknown => "not judged",
        Verdict::Shifted => "beside its limits",
        Verdict::Stuck => "needed help",
        Verdict::Damaged => "damaged",
    }
}

fn attack(category: &str) -> &'static str {
    match category {
        "esd" => "Sparks from a finger into every contact one can touch",
        "supply" => "Supplies that are reversed, too high, too weak or restless",
        "power-loss" => "Power that fails at any moment",
        "temperature" => "The coldest and the warmest room",
        "bus" => "A disturbed line between the chips",
        "stimulus" => "Everything it senses, from one end of the range to the other",
        _ => panic!("no word for {category}"),
    }
}

// ---------------------------------------------------------------------------

/// Everything `tables` in browser.js collects.
pub fn tables(s: &Show) -> Value {
    let d = &s.design;
    let net = |n: NetId| d.nets[n].name.clone();
    let physics = s.physics.as_ref().unwrap();
    let limit = |l: Option<f64>, show: &dyn Fn(f64) -> String| l.map_or("none stated".to_string(), show);
    let rails: Vec<Value> = (physics.rails.iter())
        .map(|r| {
            // From the packages: the regulator works from 2.5 V, and gives 3.25 V
            // at least where the display needs 3 V.
            let spare = match net(r.net).as_str() {
                "VBUS" => "2.5 V",
                "V3V3" => "250 mV",
                _ => "none stated",
            };
            json!([net(r.net), si(r.amps, "A"), si(r.worst_volts, "V"), d.pin_path(r.at), spare, ""])
        })
        .collect();
    // The least reserve first.
    let mut edges: Vec<&EdgeReport> = physics.edges.iter().collect();
    edges.sort_by(|a, b| a.low_margin_volts.min(a.high_margin_volts).total_cmp(&b.low_margin_volts.min(b.high_margin_volts)));
    let took = |t: f64| if t == 0.0 { "not seen".to_string() } else { si(t, "s") };
    let edges: Vec<Value> = (edges.into_iter())
        .map(|e| {
            let allowed = limit(e.limit_seconds, &|v| si(v, "s"));
            json!([
                net(e.net),
                took(e.rise_seconds),
                took(e.fall_seconds),
                allowed,
                si(e.high_margin_volts, "V"),
                si(e.low_margin_volts, "V")
            ])
        })
        .collect();
    let level = |v: f64| format!("{} dBµV/m", decimal(v, 1, 0));
    let mut emissions: Vec<&EmissionReport> = physics.emissions.iter().collect();
    emissions.sort_by(|a, b| (b.dbuv_per_m - b.limit_dbuv_per_m).total_cmp(&(a.dbuv_per_m - a.limit_dbuv_per_m)));
    let emissions: Vec<Value> =
        emissions.into_iter().map(|e| json!([net(e.net), si(e.hertz, "Hz"), level(e.dbuv_per_m), level(e.limit_dbuv_per_m), ""])).collect();
    json!({
        "verdict": ["Ready to be ordered"],
        "tiles": tiles(s),
        "heat": heat(d, physics.thermal.as_ref().unwrap()),
        "rails": rails,
        "emissions": emissions,
        "edges": edges,
        "attacks": attacks(s.attacks.as_ref().unwrap()),
        "bearable": bearable(s.attacks.as_ref().unwrap()),
        "findings": findings(s.attacks.as_ref().unwrap()),
        "bars": bars(s.cost.as_ref().unwrap()),
        "bom": bom(s.cost.as_ref().unwrap()),
        "steps": s.plan.as_ref().unwrap().steps.iter().map(|x| step(d, &x.name, &x.action)).collect::<Vec<_>>(),
        "faults": faults(s.coverage.as_ref().unwrap()),
        "missed": missed(d, s.coverage.as_ref().unwrap()),
        "gaps": gaps(s),
    })
}

fn tiles(s: &Show) -> Value {
    let d = &s.design;
    let c = s.cost.as_ref().unwrap();
    let nodes = || s.runs.iter().flat_map(|r| &r.nodes);
    let most = |of: fn(&NodeReport) -> f64| si(nodes().map(of).fold(0.0, f64::max), "A");
    let heat = s.physics.as_ref().unwrap().thermal.as_ref().unwrap();
    let (mut hottest, mut tightest) = (&heat.parts[0], &heat.parts[0]);
    let left = |p: &PartHeat| p.limit_c.map_or(f64::MAX, |l| l - p.junction_c);
    for p in &heat.parts {
        hottest = if p.junction_c > hottest.junction_c { p } else { hottest };
        tightest = if left(p) < left(tightest) { p } else { tightest };
    }
    let path = |p: &PartHeat| d.parts[p.part].path.clone();
    let mut warm = vec![
        celsius(hottest.junction_c),
        format!("limit {}", celsius(hottest.limit_c.unwrap())),
        format!("inside {}, in a room at {}", path(hottest), celsius(heat.ambient_c)),
    ];
    if tightest.part != hottest.part {
        warm.push(format!(
            "closest to its limit: {}, {} of {}",
            path(tightest),
            celsius(tightest.junction_c),
            celsius(tightest.limit_c.unwrap())
        ));
    }
    // The size of what is printed, not of what was asked for, with the plungers in their holes.
    let e = s.enclosure.as_ref().unwrap();
    let boxes: Vec<_> = [&e.base, &e.lid].into_iter().chain(&e.plungers).map(|s| s.bounds().unwrap()).collect();
    let long = |k: usize| boxes.iter().map(|b| b.1[k]).fold(f64::MIN, f64::max) - boxes.iter().map(|b| b.0[k]).fold(f64::MAX, f64::min);
    let mm = |v: [f64; 3]| format!("{} mm", v.map(|v| decimal(v, 1, 0)).join(" × "));
    let (x, y, z) = d.limits.size_mm.unwrap();
    let kept: Vec<bool> = s.runs.iter().flat_map(|r| &r.checks).map(|c| c.passed).collect();
    let good = |all: &[bool]| all.iter().filter(|x| **x).count();
    let tried = &s.attacks.as_ref().unwrap().attacks;
    let open = tried.iter().filter(|a| a.verdict == Verdict::Unknown).count();
    let passed: Vec<bool> = tried.iter().map(survived).collect();
    let mut stood = vec![share(good(&passed), passed.len())];
    stood.extend((open > 0).then(|| if open == 1 { "one was not judged".into() } else { format!("{open} were not judged") }));
    stood.push("sparks, bad supplies, failing power and more, on the simulated device".into());
    let seen: Vec<bool> = s.coverage.as_ref().unwrap().faults.iter().map(|f| f.1.is_some()).collect();
    json!({
        "Cost of one device": [
            usd(c.total_usd),
            format!("limit {}", usd(d.limits.cost_usd.unwrap())),
            format!("{} for {} devices", usd(c.total_usd * f64::from(c.quantity)), count(c.quantity)),
        ],
        "Outer size": [mm([long(0), long(1), long(2)]), format!("limit {}", mm([x, y, z])), "without what is plugged into usb.j"],
        "Supply current": [
            most(|n| n.supply.avg_amps),
            format!("limit {}", si(d.limits.supply_amps.unwrap(), "A")),
            format!("on average where it needs most; for moments up to {}", most(|n| n.supply.peak_amps)),
        ],
        "Hottest part": warm,
        "Promises kept": [share(good(&kept), kept.len()), format!("in {} simulated situations", s.runs.len())],
        "Attacks survived": stood,
        "Assembly mistakes found": [
            percent(good(&seen) as f64, seen.len() as f64),
            format!("{} possible mistakes show up in the test at the factory", share(good(&seen), seen.len())),
        ],
    })
}

fn heat(d: &Design, t: &ThermalReport) -> Vec<Value> {
    let mut warm: Vec<&PartHeat> = t.parts.iter().filter(|p| p.watts > 1e-6).collect();
    warm.sort_by(|a, b| b.junction_c.total_cmp(&a.junction_c));
    let row = |p: &PartHeat| {
        let name = format!("{} {}", d.parts[p.part].path, class(d.def(p.part).class));
        json!([name, si(p.watts, "W"), celsius(p.junction_c), p.limit_c.map_or("none stated".into(), celsius), ""])
    };
    warm.into_iter().map(row).collect()
}

/// What nobody could judge has not been survived, whatever was tolerated.
fn survived(a: &AttackResult) -> bool {
    a.verdict <= a.tolerated && a.verdict != Verdict::Unknown
}

/// By kind, in the order in which the kinds were tried.
fn attacks(r: &RedteamReport) -> Vec<Value> {
    let mut kinds: Vec<&str> = r.attacks.iter().map(|a| a.category.as_str()).collect();
    let mut seen = std::collections::BTreeSet::new();
    kinds.retain(|k| seen.insert(*k));
    let row = |kind: &&str| {
        let of: Vec<&AttackResult> = r.attacks.iter().filter(|a| a.category == *kind).collect();
        let good = of.iter().filter(|a| survived(a)).count();
        let worst = of.iter().map(|a| a.verdict).max().unwrap();
        let same = of.iter().all(|a| a.tolerated == of[0].tolerated);
        let tolerated = if same { verdict(of[0].tolerated) } else { "depends on the attack" };
        json!([attack(kind), share(good, of.len()), verdict(worst), tolerated])
    };
    kinds.iter().map(row).collect()
}

/// Where not all of a kind may end the same way, every attack says how it may.
fn bearable(r: &RedteamReport) -> Vec<String> {
    let varies = |a: &&AttackResult| r.attacks.iter().any(|b| b.category == a.category && b.tolerated != a.tolerated);
    let line = |a: &AttackResult| format!("{} (tolerated: {}) {}", a.name, verdict(a.tolerated), verdict(a.verdict));
    let mut all: Vec<String> = r.attacks.iter().filter(varies).map(line).collect();
    all.sort();
    all
}

/// Each finding in full where a kind of attack shows it first, and after that
/// only where that was.
fn findings(r: &RedteamReport) -> (Vec<String>, Vec<String>) {
    // A kind begins with what went worst.
    let mut all: Vec<&AttackResult> = r.attacks.iter().collect();
    all.sort_by_key(|a| (a.verdict <= a.tolerated, Reverse(a.verdict)));
    let (mut told, mut again) = (Vec::new(), Vec::new());
    for (i, a) in all.iter().enumerate() {
        for f in &a.findings {
            match all[..i].iter().find(|b| b.category == a.category && b.findings.contains(f)) {
                Some(first) => again.push(format!("The same was found at {}.", first.name)),
                None => told.push(said(f)),
            }
        }
    }
    told.sort();
    again.sort();
    (told, again)
}

fn said(f: &Diag) -> String {
    let word = match f.severity {
        Severity::Error => "Error",
        Severity::Warning => "Warning",
        Severity::Note => "Note",
    };
    format!("{word}: {}", f.message)
}

fn bars(c: &CostReport) -> Vec<Value> {
    // In words for everybody, but for what the page has never heard of.
    let plain = |what| match what {
        "bare boards" => "bare circuit boards",
        "set-up and stencil" => "setting up the machines",
        "feeders" => "loading the parts into the machine",
        "surface joints" => "soldering by machine",
        "joints by hand" => "soldering by hand at the factory",
        "printed plastic" => "plastic for the enclosure",
        other => other,
    };
    let mut all: Vec<(&str, f64, &str)> = c.extras.iter().map(|x| (plain(x.what.as_str()), x.usd, x.basis.as_str())).collect();
    all.push(("parts", c.parts_usd, ""));
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    // The day most prices are of stands below them, once.
    let basis = |text: &str| text.replace("; prices of 2026-12-23", "");
    all.into_iter().map(|(what, each, text)| json!([what, usd(each), percent(each, c.total_usd), basis(text)])).collect()
}

/// What the factory leaves to whoever orders: the transistor of which nobody knows
/// how it lies, the display and its pins.
const OWN: [&str; 3] = ["Q1", "U3", "U3-1"];

fn bom(c: &CostReport) -> Vec<Value> {
    let mut lines: Vec<&BomLine> = c.lines.iter().collect();
    lines.sort_by(|a, b| b.usd.unwrap().total_cmp(&a.usd.unwrap()));
    let row = |l: &BomLine| {
        let mut what = l.description.clone();
        if let Some(v) = l.value {
            what = format!("{what} {v}");
        }
        // Equal parts share a line even if the factory fits only some of them.
        let own: Vec<&str> = l.refdes.iter().map(String::as_str).filter(|r| OWN.contains(r)).collect();
        match own.len() {
            0 => {}
            n if n == l.refdes.len() => what += " put it on yourself",
            _ => what += &format!(" {}: put it on yourself", own.join(", ")),
        }
        json!([
            l.refdes.join(", "),
            what,
            format!("{} {}", l.source.maker, l.source.mpn).trim(),
            l.source.lcsc.as_deref().unwrap_or("–"),
            count(l.count),
            count(l.buy),
            price(l.unit_usd.unwrap()),
            price(l.usd.unwrap() / f64::from(c.quantity)),
        ])
    };
    lines.into_iter().map(row).collect()
}

fn step(d: &Design, name: &str, a: &TestAction) -> String {
    let net = |n: &NetId| &d.nets[*n].name;
    match a {
        TestAction::MeasureOhms { from, to, min, max, after_seconds, held } => {
            let later = match *after_seconds {
                0.0 => String::new(),
                s => format!(" Read it {} after the contact is made, or later.", si(s, "s")),
            };
            let range = between(*min, *max, "Ω");
            let button = held.map_or(String::new(), |b| format!(" Hold {} down meanwhile.", d.parts[b].refdes));
            format!("Without power: measure the resistance from {} to {}. It must be {range}.{button}{later}", net(from), net(to))
        }
        TestAction::MeasurePlugs { min, max, .. } => {
            let range = between(*min, *max, "Ω");
            format!("Without power, at the contacts of the plugs: measure the resistance from {name}. It must be {range}.")
        }
        TestAction::MeasureDrop { net: n, min, max } => {
            let range = between(*min, *max, "V");
            format!("Without power, meter set to diodes: measure from ground to {}. It must show {range}.", net(n))
        }
        TestAction::MeasureFarads { net: n, min, max } => {
            format!("Without power: measure the capacitance from {} to ground. It must be {}.", net(n), between(*min, *max, "F"))
        }
        TestAction::Power { net: n, volts, limit_amps } => {
            format!("Switch on {} at {}, limited to {}.", si(*volts, "V"), net(n), si(*limit_amps, "A"))
        }
        TestAction::MeasureVolts { net: n, min, max } => {
            format!("Measure the voltage of {}. It must be {}.", net(n), between(*min, *max, "V"))
        }
        TestAction::MeasureSupplyAmps { min, max } => format!("Measure the supply current. It must be {}.", between(*min, *max, "A")),
        TestAction::Flash { image, .. } => format!("Write the program {image} into the device."),
        TestAction::Expect { text, within_seconds, .. } => {
            format!("Wait until the device says “{text}”, for {} at most.", si(*within_seconds, "s"))
        }
        TestAction::Send { text, .. } => format!("Send “{text}” to the device."),
        TestAction::Operator { prompt, .. } => format!("A person does this: {prompt}"),
    }
}

fn mistake(f: &Fault) -> &'static str {
    match f {
        Fault::Missing { .. } => "a part is missing",
        Fault::Reversed { .. } => "a part is the wrong way round",
        Fault::Open { .. } => "a joint is not soldered",
        Fault::Bridge { .. } => "two neighbouring joints are connected",
    }
}

fn faults(c: &Coverage) -> Vec<Value> {
    let kinds = ["a part is missing", "a part is the wrong way round", "a joint is not soldered", "two neighbouring joints are connected"];
    let row = |kind: &&str| {
        let of: Vec<bool> = c.faults.iter().filter(|f| mistake(&f.0) == *kind).map(|f| f.1.is_some()).collect();
        json!([kind, share(of.iter().filter(|x| **x).count(), of.len())])
    };
    kinds.iter().map(row).collect()
}

fn missed(d: &Design, c: &Coverage) -> Vec<String> {
    let part = |p: &PartId| format!("{} ({})", d.parts[*p].refdes, d.parts[*p].path);
    let pin = |r: &PinRef| format!("{}.{}", d.parts[r.part].path, d.def(r.part).pins[r.pin].name);
    let row = |f: &Fault| {
        let at = match f {
            Fault::Missing { part: p } | Fault::Reversed { part: p } => part(p),
            Fault::Open { pin: p } => pin(p),
            Fault::Bridge { a, b } => format!("{} and {}", pin(a), pin(b)),
        };
        format!("{}: {at}", mistake(f))
    };
    c.faults.iter().filter(|f| f.1.is_none()).map(|f| row(&f.0)).collect()
}

/// Titles, and how many of what the sentence below speaks of.
fn gaps(s: &Show) -> Vec<(&'static str, String)> {
    let d = &s.design;
    // Resistors and the like lie right either way round, and some numbers have been seen right.
    let either_way = [PartClass::Resistor, PartClass::Capacitor, PartClass::Inductor, PartClass::Fuse, PartClass::TestPoint];
    let unseen = d.real_parts().filter(|(id, p)| {
        let turned = !either_way.contains(&d.def(*id).class) || d.footprint(*id).pin1_mark.is_some();
        turned && p.source.cpl.unwrap_or_default().proof == CplProof::Compared && !OWN.contains(&p.refdes.as_str())
    });
    // The slots of the socket are 0.6 mm wide, where pages of the factory disagree.
    let slots =
        d.real_parts().flat_map(|(id, _)| &d.footprint(id).pads).filter(|p| p.drill.is_some_and(|(w, h)| w != h && w.min(h) == 0.6));
    let missed = s.coverage.as_ref().unwrap().faults.iter().filter(|f| f.1.is_none()).count();
    let counted = |title, n: usize| (n > 0).then(|| (title, if n == 1 { "one".to_string() } else { n.to_string() }));
    let always = |title| Some((title, String::new()));
    [
        always("Nothing has been built yet"),
        counted("Situations nobody described", s.runs.len()),
        always("Real parts"),
        counted("How the machine turns the parts", unseen.count()),
        counted("Narrow slots", slots.count()),
        counted("What you put on yourself", OWN.len()),
        counted("Mistakes the factory test misses", missed),
        always("Other mistakes in assembly"),
        always("Real temperatures"),
        always("Radio emissions"),
        always("Sparks beside the contacts"),
        always("How the enclosure fits"),
        always("Wear and accidents"),
        always("Permission to sell it"),
        always("Prices"),
    ]
    .into_iter()
    .flatten()
    .collect()
}

// ---------------------------------------------------------------------------
// Waves

/// Moments of a wave, some that were recorded and some halfway to the next, with
/// their voltages and the volts by which these change in a second.
pub fn moments(points: &[(f64, f64)]) -> Vec<(f64, f64, f64)> {
    let step = (points.len() / 40).max(1);
    let around = points.windows(3).step_by(step).filter(|w| w[2].0 > w[1].0 + 2e-9 && w[1].0 > w[0].0);
    let steep = |a: (f64, f64), b: (f64, f64)| ((b.1 - a.1) / (b.0 - a.0)).abs();
    around
        .flat_map(|w| {
            let (a, b) = (steep(w[0], w[1]), steep(w[1], w[2]));
            [(w[1].0, w[1].1, a.max(b)), ((w[1].0 + w[2].0) / 2.0, (w[1].1 + w[2].1) / 2.0, b)]
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Places

type Point3 = [f64; 3];

/// A box around points of the board at two heights over the side it is on.
fn around(d: &Design, below: bool, points: &[(f64, f64)], heights: (f64, f64)) -> [Point3; 2] {
    let z = |h: f64| if below { -d.board.thickness_mm - h } else { h };
    let (a, b) = (z(heights.0), z(heights.1));
    let far = |pick: fn(f64, f64) -> f64, of: fn(&(f64, f64)) -> f64| points.iter().map(of).reduce(pick).unwrap();
    [[far(f64::min, |p| p.0), far(f64::min, |p| p.1), a.min(b)], [far(f64::max, |p| p.0), far(f64::max, |p| p.1), a.max(b)]]
}

/// What `places` in browser.js needs: where the packages and the layout put
/// every part and every pad.
pub fn places(s: &Show, page: &Path, screens: Vec<Value>) -> Value {
    let (d, l) = (&s.design, s.layout.as_ref().unwrap());
    let corners = |p: &Placement, r: RectMm| [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)].map(|c| p.apply(c));
    let pad = |p: &Pad| RectMm { x0: p.x - p.w / 2.0, y0: p.y - p.h / 2.0, x1: p.x + p.w / 2.0, y1: p.y + p.h / 2.0 };
    let reach = |p: &Placement| {
        let (b, below) = (d.body(p.part), p.face == Face::Bottom);
        let ((x, y, z), (w, h, high)) = (b.offset_mm, b.size_mm);
        let plan = corners(p, RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 });
        let pads: Vec<(f64, f64)> = d.footprint(p.part).pads.iter().flat_map(|q| corners(p, pad(q))).collect();
        let all: Vec<(f64, f64)> = plan.iter().copied().chain(pads.iter().copied()).collect();
        // The button of a switch may stand out of its body.
        let top = b.openings.iter().filter(|o| o.kind == OpeningKind::Button).map(|o| o.at_mm.2).fold(z + high, f64::max);
        let inner = if high > 0.0 { around(d, below, &plan, (z, z + high)) } else { around(d, below, &pads, (0.0, 0.0)) };
        (inner, around(d, below, &all, (-b.leads_mm.max(0.2), top)))
    };
    let boxes: Vec<(&Placement, [Point3; 2], [Point3; 2])> = l
        .placements
        .iter()
        .map(|p| {
            let (inner, outer) = reach(p);
            (p, inner, outer)
        })
        .collect();
    let parts: Vec<Value> = (boxes.iter())
        .map(|(p, inner, outer)| {
            let top = p.face != Face::Bottom;
            let centre = |k: usize| (inner[0][k] + inner[1][k]) / 2.0;
            let height = |b: &[Point3; 2]| if top { b[1][2] } else { -b[0][2] };
            let covered = boxes.iter().any(|(q, other, _)| {
                q.part != p.part
                    && q.face == p.face
                    && height(other) > height(inner)
                    && (0..2).all(|k| other[0][k] - 1.5 < centre(k) && centre(k) < other[1][k] + 1.5)
            });
            let click = [centre(0), centre(1), if top { inner[1][2] } else { inner[0][2] }];
            json!({ "part": p.part, "path": d.parts[p.part].path, "top": top, "inner": inner, "outer": outer, "click": click, "covered": covered })
        })
        .collect();
    // Points of the copper of every pad, a little inside of its edge, from what
    // the factory's files are made from.
    let holes = copper::holes(d, l);
    let mut pads = Vec::new();
    for p in &l.placements {
        for q in d.footprint(p.part).pads.iter().filter(|q| q.kind != PadKind::Npth) {
            let shape = nihilo_geom::place::pad(p, q);
            for i in 0..5 {
                for k in 0..5 {
                    let at = p.apply((q.x + q.w * (f64::from(i) / 4.0 - 0.5), q.y + q.h * (f64::from(k) / 4.0 - 0.5)));
                    let rim = [(0.12, 0.0), (0.0, 0.12), (-0.12, 0.0), (0.0, -0.12)];
                    let inside = rim.iter().all(|r| shape.distance_to((at.0 + r.0, at.1 + r.1)) <= 0.0);
                    let hole = holes.iter().any(|h| h.shape.distance_to(at) < 0.12);
                    if inside && !hole {
                        for top in [true, false].into_iter().filter(|t| q.kind == PadKind::Tht || *t == (p.face != Face::Bottom)) {
                            pads.push(json!({ "at": at, "top": top }));
                        }
                    }
                }
            }
        }
    }
    // Places of the board itself: neither in a hole nor at the edge.
    let (w, h) = (d.board.width_mm, d.board.height_mm);
    let mut grid = Vec::new();
    for i in 1..(2.0 * w) as i32 {
        for k in 1..(2.0 * h) as i32 {
            let at = (f64::from(i) / 2.0, f64::from(k) / 2.0);
            let corner = |v: f64, size: f64| (d.board.corner_mm - v.min(size - v)).max(0.0);
            let inside = at.0 > 0.9
                && at.1 > 0.9
                && at.0 < w - 0.9
                && at.1 < h - 0.9
                && corner(at.0, w).hypot(corner(at.1, h)) < d.board.corner_mm - 0.9;
            if inside && holes.iter().all(|h| h.shape.distance_to(at) > 0.9) {
                grid.push(at);
            }
        }
    }
    json!({ "page": page, "parts": parts, "pads": pads, "grid": grid, "screens": screens })
}

/// What `hands` in browser.js touches.
pub fn hands(s: &Show, page: &Path) -> Value {
    let (d, l) = (&s.design, s.layout.as_ref().unwrap());
    let of = |path: &str| {
        let part = d.part_by_path(path).unwrap();
        let (p, b) = (l.placement(part).unwrap(), d.body(part));
        let at = p.apply((b.offset_mm.0, b.offset_mm.1));
        [at.0, at.1, b.top_mm()]
    };
    let warm = &s.physics.as_ref().unwrap().thermal.as_ref().unwrap();
    let hottest = warm.parts.iter().max_by(|a, b| a.junction_c.total_cmp(&b.junction_c)).unwrap();
    let hot = of(&d.parts[hottest.part].path);
    let second = d.scenarios[1].steps.iter().map(|s| s.at).fold(f64::INFINITY, f64::min);
    json!({
        "page": page,
        "part": "usb.ldo",
        "click": of("usb.j"),
        "clicked": "usb.j",
        // The far corner of the board is the coldest place in sight.
        "warm": [hot, [2.0, d.board.height_mm - 8.0, 0.0]],
        "event": second,
    })
}
