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

fn fixed(v: f64, places: usize) -> String {
    decimal(v, places as i32, places)
}

fn celsius(v: f64) -> String {
    format!("{} °C", decimal(v, 1, 0))
}

/// So many digits and a prefix.
fn si(v: f64, unit: &str, digits: i32) -> String {
    let steps = [(9, "G"), (6, "M"), (3, "k"), (0, ""), (-3, "m"), (-6, "µ"), (-9, "n"), (-12, "p")];
    let (power, prefix) = if v == 0.0 { (0, "") } else { steps.into_iter().find(|(p, _)| v.abs() >= 0.9995 * 10f64.powi(*p)).unwrap() };
    let v = v / 10f64.powi(power);
    let places = digits - 1 - v.abs().max(1.0).log10().floor() as i32;
    format!("{} {prefix}{unit}", decimal(v, places, 0))
}

fn share(good: usize, all: usize) -> String {
    format!("{} / {}", count(good), count(all))
}

// ---------------------------------------------------------------------------
// Words

fn class(c: PartClass) -> &'static str {
    match c {
        PartClass::Resistor => "Resistor",
        PartClass::Capacitor => "Capacitor",
        PartClass::Diode => "Diode",
        PartClass::Led => "LED",
        PartClass::Regulator => "Regulator",
        PartClass::Mcu => "Microcontroller",
        PartClass::Display => "Display",
        PartClass::Transistor => "Transistor",
        PartClass::Sounder => "Buzzer",
        PartClass::Sensor => "Sensor",
        PartClass::Connector => "Connector",
        PartClass::Switch => "Switch",
        _ => panic!("no word for {c:?}"),
    }
}

fn verdict(v: Verdict) -> &'static str {
    match v {
        Verdict::Unharmed => "Unaffected",
        Verdict::Recovered => "Recovered automatically",
        Verdict::Unknown => "Not evaluated",
        Verdict::Shifted => "Slightly out of tolerance",
        Verdict::Stuck => "Manual restart required",
        Verdict::Damaged => "Damaged",
    }
}

fn attack(category: &str) -> &'static str {
    match category {
        "esd" => "Electrostatic discharge",
        "supply" => "Supply faults",
        "power-loss" => "Power interruption",
        "temperature" => "Temperature extremes",
        "bus" => "Bus interference",
        "stimulus" => "Sensor range limits",
        _ => panic!("no word for {category}"),
    }
}

// ---------------------------------------------------------------------------

/// Every line of the sheets that tell what the stages have found out, by the name of the sheet.
pub fn sheets(s: &Show, eyes: &[(String, u32, f64)]) -> Value {
    json!({ "checks": checks(s), "heat": heat(&s.design, s.physics.as_ref().unwrap().thermal.as_ref().unwrap()), "signals": signals(s, eyes), "board": board(s) })
}

fn checks(s: &Show) -> Vec<String> {
    let d = &s.design;
    let c = s.cost.as_ref().unwrap();
    let mut out =
        vec!["## All checks passed".to_string(), "This revision has passed every check. See the open items before ordering.".into()];
    let kept: Vec<bool> = s.runs.iter().flat_map(|r| &r.checks).map(|c| c.passed).collect();
    let good = |all: &[bool]| all.iter().filter(|x| **x).count();
    let tried = &s.attacks.as_ref().unwrap().attacks;
    let passed: Vec<bool> = tried.iter().map(survived).collect();
    let coverage = s.coverage.as_ref().unwrap();
    let seen: Vec<bool> = coverage.faults.iter().map(|f| f.1.is_some()).collect();
    // The size of what is printed, not of what was asked for, with the plungers in their holes.
    let e = s.enclosure.as_ref().unwrap();
    let boxes: Vec<_> = [&e.base, &e.lid].into_iter().chain(&e.plungers).map(|s| s.bounds().unwrap()).collect();
    let long = |k: usize| boxes.iter().map(|b| b.1[k]).fold(f64::MIN, f64::max) - boxes.iter().map(|b| b.0[k]).fold(f64::MAX, f64::min);
    let mm = |v: [f64; 3]| format!("{} mm", v.map(|v| decimal(v, 1, 0)).join(" × "));
    let (x, y, z) = d.limits.size_mm.unwrap();
    let average = s.runs.iter().flat_map(|r| &r.nodes).map(|n| n.supply.avg_amps).fold(0.0, f64::max);
    out.push(format!("Requirements {}", share(good(&kept), kept.len())));
    out.push(format!("Stress tests {}", share(good(&passed), passed.len())));
    out.push(format!("Production test coverage {}", share(good(&seen), seen.len())));
    out.push(format!(
        "Unit cost at {} pcs ${} / ${}",
        count(c.quantity),
        decimal(c.total_usd, 2, 0),
        decimal(d.limits.cost_usd.unwrap(), 2, 0)
    ));
    out.push(format!("Dimensions {}", mm([long(0), long(1), long(2)])));
    out.push(format!("Maximum dimensions {}", mm([x, y, z])));
    out.push(format!("Average supply current {} / {}", si(average, "A", 3), si(d.limits.supply_amps.unwrap(), "A", 3)));

    out.push("## Requirements".into());
    for r in &s.runs {
        out.push(format!("{} {}", r.scenario, share(r.checks.iter().filter(|c| c.passed).count(), r.checks.len())));
        for c in &r.checks {
            let at = c.at.map_or(String::new(), |at| format!(" · {} s", fixed(at, 3)));
            let mark = if c.passed { "✓ Pass" } else { "✗ Fail" };
            out.push(format!("{} Measured: {}{at} {mark}", c.text, c.measured));
        }
    }

    out.push("## Stress tests".into());
    let mut kinds: Vec<&str> = Vec::new();
    tried.iter().for_each(|a| kinds.extend((!kinds.contains(&a.category.as_str())).then_some(a.category.as_str())));
    for kind in kinds {
        // A kind begins with what went worst.
        let mut of: Vec<&AttackResult> = tried.iter().filter(|a| a.category == kind).collect();
        of.sort_by_key(|a| (a.verdict <= a.tolerated, Reverse(a.verdict)));
        out.push(format!("{} {}", attack(kind), share(of.iter().filter(|a| survived(a)).count(), of.len())));
        for a in of {
            let found: String = a.findings.iter().map(|f| format!(" {}", f.message)).collect();
            out.push(format!("{}{found} {}", a.name, verdict(a.verdict)));
        }
    }

    out.push("## Production test".into());
    let plan = s.plan.as_ref().unwrap();
    out.push(format!("{} probe contacts.", count(plan.probes.len())));
    for kind in ["Missing part", "Reversed part", "Open joint", "Solder bridge"] {
        let of: Vec<bool> = coverage.faults.iter().filter(|f| mistake(&f.0) == kind).map(|f| f.1.is_some()).collect();
        out.push(format!("{kind} {}", share(good(&of), of.len())));
    }
    out.push(format!("Test steps ({})", plan.steps.len()));
    for (i, x) in plan.steps.iter().enumerate() {
        out.push(format!("{} detects {}", x.name, count(coverage.faults.iter().filter(|f| f.1 == Some(i)).count())));
    }
    let missed: Vec<String> = coverage.faults.iter().filter(|f| f.1.is_none()).map(|f| missed(d, &f.0)).collect();
    out.push(format!("Undetected faults ({})", missed.len()));
    out.extend(missed);

    out.push(format!("## Findings ({})", s.found.0.len()));
    out.extend(s.found.0.iter().map(|f| format!("{} {} {}", f.message, f.help.as_deref().unwrap_or(""), f.code)));
    out.push("## Not covered".into());
    out.extend(gaps(s));
    out
}

fn heat(d: &Design, t: &ThermalReport) -> Vec<String> {
    let mut out = vec![
        format!("Ambient {}", celsius(t.ambient_c)),
        format!("Air inside enclosure {}", celsius(t.inside_c)),
        format!(
            "Board maximum {}{}",
            celsius(t.board_c.iter().copied().fold(f32::MIN, f32::max).into()),
            d.limits.board_c.map_or(String::new(), |l| format!(" / {}", celsius(l)))
        ),
        "## Junction temperatures".to_string(),
    ];
    let mut warm: Vec<&PartHeat> = t.parts.iter().filter(|p| p.watts > 1e-6).collect();
    warm.sort_by(|a, b| b.junction_c.total_cmp(&a.junction_c));
    out.extend(warm.into_iter().map(|p| {
        let part = &d.parts[p.part];
        let which = part.value.map_or_else(|| part.source.mpn.clone(), |v| v.to_string());
        let limit = p.limit_c.map_or("no limit specified".into(), |l| format!("limit {}", celsius(l)));
        format!("{} {which} {} · {} {} {limit}", class(d.def(p.part).class), part.refdes, si(p.watts, "W", 3), celsius(p.junction_c))
    }));
    out.push("Estimated steady state at maximum ambient temperature.".into());
    out
}

fn signals(s: &Show, eyes: &[(String, u32, f64)]) -> Vec<String> {
    let d = &s.design;
    let physics = s.physics.as_ref().unwrap();
    let net = |n: NetId| d.nets[n].name.clone();
    let mut out = vec!["## Supply rails".to_string(), "DC voltage drop from the source to the worst pin.".into()];
    for r in &physics.rails {
        // From the packages: the regulator works from 2.5 V, and gives 3.25 V at least where the display needs 3 V.
        let spare = match net(r.net).as_str() {
            "VBUS" => " allowed 2.5 V",
            "V3V3" => " allowed 250 mV",
            _ => "",
        };
        out.push(format!("{} {} · {} {}{spare}", net(r.net), d.pin_path(r.at), si(r.amps, "A", 3), si(r.worst_volts, "V", 2)));
    }
    out.push("## Signal edges".into());
    out.push("Noise margin against the receiver's thresholds, smallest first.".into());
    let least = |e: &EdgeReport| e.least_margin().unwrap();
    let mut edges: Vec<&EdgeReport> = physics.edges.iter().collect();
    edges.sort_by(|a, b| least(a).total_cmp(&least(b)));
    let took = |t: f64| if t == 0.0 { "–".to_string() } else { si(t, "s", 2) };
    for e in edges {
        let allowed = e.limit_seconds.map_or(String::new(), |l| format!(" · limit {}", si(l, "s", 2)));
        out.push(format!(
            "{} rise/fall {} / {}{allowed} {} margin",
            net(e.net),
            took(e.rise_seconds),
            took(e.fall_seconds),
            si(least(e), "V", 2)
        ));
    }
    let eyes = eyes_told(eyes);
    if !eyes.is_empty() {
        out.push("## Eye diagrams".into());
        out.push("All recorded edges overlaid.".into());
        out.extend(eyes);
    }
    out.push("## Radiated emissions".into());
    out.push("Rough estimate at 3 m, for early warning only.".into());
    let mut emissions: Vec<&EmissionReport> = physics.emissions.iter().collect();
    emissions.sort_by(|a, b| (b.dbuv_per_m - b.limit_dbuv_per_m).total_cmp(&(a.dbuv_per_m - a.limit_dbuv_per_m)));
    out.extend(emissions.into_iter().map(|e| {
        format!(
            "{} {} {} dBµV/m limit {}",
            net(e.net),
            si(e.hertz, "Hz", 3),
            decimal(e.dbuv_per_m, 1, 0),
            decimal(e.limit_dbuv_per_m, 1, 0)
        )
    }));
    out
}

/// How many edges there are is asked of the page itself; which lines have an eye and how long a bit is on them is not.
fn eyes_told(eyes: &[(String, u32, f64)]) -> Vec<String> {
    eyes.iter().map(|(net, edges, bit)| format!("{net} {} edges, bit time {}", count(*edges), si(*bit, "s", 3))).collect()
}

fn board(s: &Show) -> Vec<String> {
    let (d, l) = (&s.design, s.layout.as_ref().unwrap());
    let b = &d.board;
    let c = s.cost.as_ref().unwrap();
    let mm = |v: f64| decimal(v, 1, 0);
    let mut out = vec![
        format!("Dimensions {} × {} × {} mm", mm(b.width_mm), mm(b.height_mm), mm(b.thickness_mm)),
        format!("Layers {}", count(b.layers)),
        format!("Components {}", count(l.placements.len())),
        format!("Unit cost at {} pcs {}", count(c.quantity), usd(c.total_usd)),
        "## Net".into(),
        format!("Bill of materials ({})", c.lines.len()),
    ];
    let mut lines: Vec<&BomLine> = c.lines.iter().collect();
    lines.sort_by(|a, b| b.usd.unwrap().total_cmp(&a.usd.unwrap()));
    out.extend(lines.into_iter().map(|l| {
        let value = l.value.map_or(String::new(), |v| format!(" · {v}"));
        let what = if l.source.mpn.is_empty() { &l.description } else { &l.source.mpn };
        format!("{what} {}{value} {} × {}", l.refdes.join(", "), count(l.count), usd(l.unit_usd.unwrap()))
    }));
    out.push(format!("Prices as of {}.", c.as_of.as_ref().unwrap()));
    out
}

/// What nobody could judge has not been survived, whatever was tolerated.
fn survived(a: &AttackResult) -> bool {
    a.verdict <= a.tolerated && a.verdict != Verdict::Unknown
}

/// What the factory leaves to whoever orders: the transistor of which nobody knows
/// how it lies, the display and its pins.
const OWN: [&str; 3] = ["Q1", "U3", "U3-1"];

fn mistake(f: &Fault) -> &'static str {
    match f {
        Fault::Missing { .. } => "Missing part",
        Fault::Reversed { .. } => "Reversed part",
        Fault::Open { .. } => "Open joint",
        Fault::Bridge { .. } => "Solder bridge",
    }
}

fn missed(d: &Design, f: &Fault) -> String {
    let part = |p: &PartId| format!("{} ({})", d.parts[*p].refdes, d.parts[*p].path);
    let pin = |r: &PinRef| format!("{}.{}", d.parts[r.part].path, d.def(r.part).pins[r.pin].name);
    let at = match f {
        Fault::Missing { part: p } | Fault::Reversed { part: p } => part(p),
        Fault::Open { pin: p } => pin(p),
        Fault::Bridge { a, b } => format!("{} – {}", pin(a), pin(b)),
    };
    format!("{at} {}", mistake(f))
}

/// What nobody has verified, and how many there are of what it speaks of.
fn gaps(s: &Show) -> Vec<String> {
    let d = &s.design;
    // Resistors and the like lie right either way round, and some numbers have been seen right.
    let either_way = [PartClass::Resistor, PartClass::Capacitor, PartClass::Inductor, PartClass::Fuse, PartClass::TestPoint];
    let unseen = d.real_parts().filter(|(id, p)| {
        let turned = !either_way.contains(&d.def(*id).class) || d.footprint(*id).pin1_mark.is_some();
        turned && p.source.cpl.unwrap_or_default().proof <= CplProof::Compared && !OWN.contains(&p.refdes.as_str())
    });
    // The slots of the socket are 0.6 mm wide, where pages of the factory disagree.
    let slots =
        d.real_parts().flat_map(|(id, _)| &d.footprint(id).pads).filter(|p| p.drill.is_some_and(|(w, h)| w != h && w.min(h) == 0.6));
    let missed = s.coverage.as_ref().unwrap().faults.iter().filter(|f| f.1.is_none()).count();
    let day = s.cost.as_ref().unwrap().as_of.clone().unwrap();
    let counted = |n: usize, text: &str| (n > 0).then(|| text.replace('#', &count(n)));
    let always = |text: &str| Some(text.to_string());
    [
        always("No hardware validation Nothing designed with this tool has been built and measured yet. Order a small batch first."),
        counted(s.runs.len(), "Scenario coverage Only the # defined scenarios were simulated."),
        always("Component models Models are based on datasheets. Datasheet errors and undocumented behaviour are not covered."),
        counted(unseen.count(), "Component rotation Check the rotation of # components in the assembler's preview before ordering."),
        counted(slots.count(), "Narrow slots # slots are at the limit of the manufacturer's capability. Confirm them when ordering."),
        counted(OWN.len(), "Manual assembly # components are fitted by hand."),
        counted(missed, "Undetected assembly faults # simulated assembly faults are not detected by the production test."),
        always(
            "Other assembly faults Only single faults were simulated: missing, reversed, open and bridged. Wrong values and weak joints are not covered.",
        ),
        always("Temperature measurement Temperatures are calculated for a free-standing device, without sunlight or blocked ventilation."),
        always("EMC Emissions are estimated. Immunity was not evaluated. Compliance requires an accredited laboratory."),
        always("ESD outside connectors Discharge into buttons, screws, enclosure gaps and grounded metal was not simulated."),
        always("Mechanical fit The printed enclosure has not been test-fitted."),
        always("Reliability Water, dust, drops, vibration, lightning and ageing were not evaluated."),
        always("Certification No regulatory approval has been obtained."),
        always(&format!("Prices Price and availability may change. Price date: {day}.")),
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
        // The button of a switch may stand out of its body, and a shaft does.
        let top = b
            .openings
            .iter()
            .filter(|o| matches!(o.kind, OpeningKind::Button | OpeningKind::Shaft))
            .map(|o| o.at_mm.2)
            .fold(z + high, f64::max);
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
            let shaft = d.body(p.part).openings.iter().any(|o| o.kind == OpeningKind::Shaft);
            let click = [centre(0), centre(1), if top { inner[1][2] } else { inner[0][2] }];
            json!({ "part": p.part, "path": d.parts[p.part].path, "top": top, "inner": inner, "outer": outer, "click": click, "covered": covered, "shaft": shaft })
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
        "second": { "run": d.scenarios[1].name, "at": second },
    })
}
