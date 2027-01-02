//! All results of `fab` in words.

use crate::fab::Results;
use crate::outside::Outside;
use crate::redteam::{judged, word};
use crate::weight::Weight;
use crate::{answers, assumed};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Lines of the tables of heat, edges and emissions.
const WORST: usize = 8;

fn si(v: f64, unit: Unit) -> String {
    format_si(format!("{v:.2e}").parse().unwrap_or(v), unit)
}

/// The few lines a command prints.
pub fn short(d: &Design, r: &Results) -> String {
    let mut s = String::new();
    let checks = r.runs.iter().map(|r| r.checks.len()).sum::<usize>();
    let _ = writeln!(s, "{} {}: {} scenarios passed, {checks} promises kept", d.name, d.version, r.runs.len());
    let open = r.attacks.unjudged();
    let not_judged = if open > 0 { format!(", {open} not judged") } else { String::new() };
    let _ = writeln!(s, "attacks   {} survived{not_judged}", r.attacks.attacks.iter().filter(|a| a.survived()).count());
    judged(&r.attacks).lines().for_each(|l| {
        let _ = writeln!(s, "          {l}");
    });
    if let Some(f) = &r.faults {
        let _ = writeln!(s, "faults    {}", f.summary().lines().nth(1).unwrap_or_default());
    }
    s.push_str(&warmest(d, &r.physics));
    match &r.test {
        Some(t) => {
            s += &found_by_test(d, &t.coverage, Some(&t.plan));
            if !t.no_jig.is_empty() {
                let _ = writeln!(
                    s,
                    "          THERE IS NO JIG for it, and the package has none: hold the contacts by hand, see test/jig.md, or"
                );
                t.no_jig.iter().for_each(|x| {
                    let _ = writeln!(s, "          {}", with_help(x));
                });
            }
        }
        None => s += "test      not worked out yet\n",
    }
    s + &size_and_cost(d, &r.cost, r.outside.as_ref(), r.weight.as_ref(), r.enclosure.is_some())
}

/// What is wrong and what would help, in one line.
pub fn with_help(x: &Diag) -> String {
    match &x.help {
        Some(help) => format!("{help} ({})", x.message),
        None => x.message.clone(),
    }
}

/// Whole parts that a board may lack and pass all the same, by their names in the source. Of
/// resistors and capacitors there are many, and the report has them.
fn unnoticed(d: &Design, c: &Coverage) -> Option<String> {
    const NAMED: usize = 6;
    let missed = c.faults.iter().enumerate().filter(|(i, (_, step))| step.is_none() && !c.harmless.contains(i));
    let names: Vec<&str> = missed
        .filter_map(|(_, (f, _))| if let Fault::Missing { part } = f { Some(*part) } else { None })
        .filter(|part| !matches!(d.def(*part).class, PartClass::Resistor | PartClass::Capacitor))
        .map(|part| d.parts[part].path.as_str())
        .collect();
    let more = names.len().saturating_sub(NAMED);
    let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
    (!names.is_empty()).then(|| format!("a board passes even without {}{rest}", names[..names.len() - more].join(", ")))
}

/// The mistakes that the test does not find, by what a person looks at to find them: the largest group first,
/// each with the parts that have most of them.
pub fn unfound(d: &Design, c: &Coverage) -> Vec<String> {
    const NAMED: usize = 8;
    let looks = [
        ("Contacts of plugs that are loose or soldered together", "Plug a real cable into"),
        ("Capacitors that are missing or not soldered, which others beside them hide", "Look at"),
        ("Parts against surges that are missing, turned around or not soldered", "Look at"),
        ("Mistakes that no instrument shows, for the board works with them", "Look at"),
        ("Solder between two leads", "Look at"),
        ("Leads that are not soldered", "Look at"),
        ("Other parts that are missing or turned around", "Look at"),
    ];
    type Group = ((&'static str, &'static str), BTreeMap<PartId, usize>);
    let mut groups: Vec<Group> = looks.into_iter().map(|look| (look, BTreeMap::new())).collect();
    for (i, (fault, step)) in c.faults.iter().enumerate() {
        if step.is_some() || c.harmless.contains(&i) {
            continue;
        }
        let class = |part: PartId| d.def(part).class;
        let is_plug = |part: PartId| class(part) == PartClass::Connector;
        let (group, part) = match *fault {
            Fault::Open { pin } if is_plug(pin.part) => (0, pin.part),
            Fault::Bridge { a, b } if is_plug(a.part) || is_plug(b.part) => (0, if is_plug(a.part) { a.part } else { b.part }),
            Fault::Bridge { a, .. } => (4, a.part),
            Fault::Missing { part } | Fault::Reversed { part } | Fault::Open { pin: PinRef { part, .. } } => {
                let guard = class(part) == PartClass::Diode && d.def(part).ratings.esd_contact_volts.is_some();
                let group = match (class(part), fault) {
                    (PartClass::Capacitor, _) => 1,
                    _ if guard => 2,
                    (_, Fault::Open { .. }) => 5,
                    _ => 6,
                };
                (group, part)
            }
        };
        let group = if c.unseen.contains(&i) { 3 } else { group };
        *groups[group].1.entry(part).or_default() += 1;
    }
    let all = |parts: &BTreeMap<PartId, usize>| parts.values().sum::<usize>();
    groups.retain(|g| !g.1.is_empty());
    groups.sort_by_key(|g| std::cmp::Reverse(all(&g.1)));
    let told = |((what, look), parts): &Group| {
        let mut most: Vec<(PartId, usize)> = parts.iter().map(|(part, n)| (*part, *n)).collect();
        most.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        let names: Vec<&str> = most.iter().take(NAMED).map(|(part, _)| d.parts[*part].refdes.as_str()).collect();
        let rest = if most.len() > NAMED { format!(" and {} more", most.len() - NAMED) } else { String::new() };
        let n = all(parts);
        format!("{what}: {n} possible mistake{}. {look} {}{rest}.", if n == 1 { "" } else { "s" }, names.join(", "))
    };
    groups.iter().map(told).collect()
}

/// `9 contacts and 3 plugs`
fn contacts(plan: &TestPlan) -> String {
    let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let probes = count(plan.probes.len(), "contact");
    if plan.plugs.is_empty() { probes } else { format!("{probes} and {}", count(plan.plugs.len(), "plug")) }
}

/// What the test of finished boards is worth.
pub fn found_by_test(d: &Design, c: &Coverage, plan: Option<&TestPlan>) -> String {
    let mut s = format!("test      finds {:.0} % of {} assembly mistakes", 100.0 * c.share(), c.faults.len());
    if let Some(plan) = plan {
        let _ = write!(s, " in {:.0} s, with {}", plan.seconds, contacts(plan));
    }
    s.push('\n');
    let (visible, share) = c.of_visible();
    if !c.unseen.is_empty() {
        let _ = writeln!(
            s,
            "          {:.0} % of the {visible} that an instrument can show; only looking finds {}",
            100.0 * share,
            c.unseen.len()
        );
    }
    if let Some(line) = unnoticed(d, c) {
        let _ = writeln!(s, "          {line}");
    }
    s
}

/// Outer size, where there is an enclosure, and price. `housed`: the enclosure could be
/// made, so its price is in it.
pub fn size_and_cost(d: &Design, c: &CostReport, outside: Option<&Outside>, weight: Option<&Weight>, housed: bool) -> String {
    let mut s = String::new();
    if let Some((x, y, z)) = d.outer_mm() {
        let _ = write!(s, "outside   {x:.1} x {y:.1} x {z:.1} mm{}", standing_out(d));
        if let Some(name) = d.highest() {
            let _ = write!(s, ", no lower because of {name}");
        }
        for (p, deep) in d.windows_mm() {
            let path = &d.parts[p].path;
            let _ = match deep {
                0.0.. => write!(s, "; {path} lies {deep:.1} mm deep in its window"),
                _ => write!(s, "; {path} stands {:.1} mm out of its window", -deep),
            };
        }
        s += &hidden_lights(d).unwrap_or_default();
        s.push('\n');
    }
    if let Some(o) = outside.filter(|o| o.with.is_some() || o.differs(d)) {
        let with = o.with.as_ref().map_or("with all that stands over its edges".into(), |a| format!("as {a} is put together"));
        let _ = writeln!(s, "size      {} mm {with}", o.shown());
    }
    let plugged = outside.and_then(|o| o.plugged.as_ref());
    if s.is_empty() && (plugged.is_some() || plugs(d).is_some()) {
        let (x, y, z) = d.size_mm();
        let _ = writeln!(s, "size      {x:.1} x {y:.1} x {z:.1} mm");
    }
    if let Some((mm, who)) = plugged {
        let _ = writeln!(s, "          {} mm with the plugs in {}, without their cables", crate::outside::shown(*mm), who.join(", "));
    }
    if let Some(plugs) = plugs(d) {
        let _ = writeln!(s, "          without what is plugged into {plugs}: a plug in its socket makes it larger");
    }
    if let Some(w) = weight {
        let _ = writeln!(s, "weight    {}", w.shown());
    }
    let missing = match &d.enclosure {
        Some(_) if !housed => "its enclosure, ",
        // Of a print only the plastic is in the price: at home nobody pays for the work, a service asks for it.
        Some(_) => "the work of printing, ",
        None => "",
    };
    let _ = writeln!(s, "cost      {:.2} USD per device at {} pieces, {missing}shipping and taxes not included", c.total_usd, c.quantity);
    if let Some((pieces, usd)) = c.judged {
        let limit = d.limits.cost_usd.map(|l| format!(", the limit is {l:.2} USD")).unwrap_or_default();
        let _ = writeln!(s, "          {usd:.2} USD at {pieces} pieces{limit}");
    }
    let items = std::iter::once(("parts", c.parts_usd)).chain(c.extras.iter().map(|x| (x.what.as_str(), x.usd)));
    let worth_a_word = items.filter(|(_, usd)| *usd >= 0.01).map(|(what, usd)| format!("{what} {usd:.2}"));
    let _ = writeln!(s, "          {}", worth_a_word.collect::<Vec<_>>().join(", "));
    for x in c.extras.iter().filter(|x| x.what == nihilo_fab::OWNED) {
        let _ = writeln!(s, "          {}: {}", x.what, x.basis);
    }
    s
}

/// Sockets of which nobody knows how far the plug stands out, by their names in the source.
pub fn plugs(d: &Design) -> Option<String> {
    // The slider of a switch comes through the wall like a plug, and is in the size.
    let socket = |id: PartId| {
        d.def(id).class != PartClass::Switch && d.body(id).openings.iter().any(|o| o.kind == OpeningKind::Plug && o.plugged_mm.is_none())
    };
    let names: Vec<&str> = d.real_parts().filter(|(id, _)| socket(*id)).map(|(_, p)| p.path.as_str()).collect();
    (!names.is_empty()).then(|| names.join(", "))
}

/// What is not in the size of the enclosure.
fn standing_out(d: &Design) -> String {
    let mut out = match d.stands_out_mm() {
        0.0 => String::new(),
        mm => format!(", and {mm:.1} mm stand out of the lid"),
    };
    let through = d.out_of_walls_mm();
    for (part, side, mm) in &through {
        let side = format!("{side:?}").to_lowercase();
        let _ = write!(out, ", {} stands {mm:.1} mm out of the {side} wall", d.parts[*part].path);
    }
    if !through.is_empty() {
        let (x, y, z) = d.size_mm();
        let _ = write!(out, ": {x:.1} x {y:.1} x {z:.1} mm with all of it");
    }
    out
}

/// Who looks from the side at a light at the bottom of a hole does not see it. About the
/// lights that hide first.
fn hidden_lights(d: &Design) -> Option<String> {
    let lights: Vec<(PartId, f64, f64)> = d.lights_mm().into_iter().filter(|l| l.1 > 0.0).collect();
    let steep = |l: &(PartId, f64, f64)| (l.2 / 2.0 / l.1).atan_().to_degrees();
    let (part, deep, hole) = *lights.iter().min_by(|a, b| steep(a).total_cmp(&steep(b)))?;
    let degrees = steep(&(part, deep, hole));
    let alike = lights.iter().filter(|l| steep(l) < degrees + 0.5).count() - 1;
    let who = if alike > 0 { format!("{} and {alike} more lie", d.parts[part].path) } else { format!("{} lies", d.parts[part].path) };
    Some(format!("; {who} {deep:.1} mm deep in a hole of {hole} mm: out of sight from {degrees:.0} degrees aside"))
}

/// The document in the package. `remarks` are the warnings of all stages: nothing
/// that stopped the package, but whoever pays should know.
pub fn full(d: &Design, r: &Results, remarks: &Diags) -> String {
    let mut s = format!("# {} {}\n\n{}\n", d.name, d.version, d.brief);
    scenarios(d, r, &mut s);
    attacks(r, &mut s);
    board(d, r, &mut s);
    physics(d, &r.physics, &mut s);
    cost(&r.cost, &mut s);
    test(d, r, &mut s);
    s.push_str(&answers::section(d));
    s.push_str(&assumed::section(d));
    if !remarks.0.is_empty() {
        s.push_str("\n## Remarks\n\n");
        s.extend(remarks.0.iter().map(|x| format!("- {}: {}\n", x.code, x.message)));
    }
    s
}

fn scenarios(d: &Design, r: &Results, s: &mut String) {
    let ran = match d.firmware.is_empty() {
        true => "The device has no firmware; its circuit was simulated",
        false => "The real firmware ran on the simulated device",
    };
    let _ = writeln!(s, "\n## Promises\n\n{ran}, with the fine tolerances.\n");
    s.push_str("| scenario | expected | seen |\n|---|---|---|\n");
    for run in &r.runs {
        for c in &run.checks {
            // A bar in a text that the terminal shows would begin another cell.
            let [text, seen] = [&c.text, &c.measured].map(|t| t.replace('|', "\\|"));
            let _ = writeln!(s, "| {} | `{text}` | {seen} |", run.scenario);
        }
    }
    let supply = || r.runs.iter().flat_map(|r| r.nodes.iter().map(|n| (r.scenario.as_str(), n.supply)));
    let average = supply().map(|(_, x)| x.avg_amps).fold(0.0, f64::max);
    // Of several the first.
    let most = supply().reduce(|a, b| if b.1.peak_amps > a.1.peak_amps { b } else { a });
    if let Some((scenario, x)) = most {
        let _ = writeln!(
            s,
            "\nSupply current: {} on average in the hungriest scenario, {} at most, over 1us, at {} of `{scenario}`. \
             Such a peak when a supply comes on charges the capacitors. The inductance of a real cable is not counted \
             and keeps it lower.",
            si(average, Unit::Ampere),
            si(x.peak_amps, Unit::Ampere),
            si(x.peak_at, Unit::Second)
        );
    }
    for chip in d.mcus() {
        let used = r.runs.iter().flat_map(|r| &r.nodes).flat_map(|n| &n.firmware).filter(|f| f.chip == chip);
        let Some(f) = used.max_by_key(|f| f.ram_bytes) else { continue };
        let whose = if d.firmware.len() > 1 { format!(" of {}", d.parts[chip].path) } else { String::new() };
        let _ = writeln!(
            s,
            "Firmware{whose}: {} of {} bytes flash, {} of {} bytes RAM.",
            f.flash_bytes, f.flash_total, f.ram_bytes, f.ram_total
        );
    }
    let mut said: Vec<(&LogLine, Vec<&str>)> = Vec::new();
    for (run, line) in r.runs.iter().flat_map(|run| run.nodes.iter().flat_map(move |n| n.log.iter().map(move |l| (run, l)))) {
        match said.iter_mut().find(|(l, _)| (&l.part, &l.text) == (&line.part, &line.text)) {
            Some((_, runs)) if runs.last() == Some(&run.scenario.as_str()) => {}
            Some((_, runs)) => runs.push(&run.scenario),
            None => said.push((line, vec![&run.scenario])),
        }
    }
    if !said.is_empty() {
        s.push_str("\nWhat parts, and the world around the device, remarked, and in which scenarios:\n\n");
        s.extend(said.iter().map(|(l, runs)| format!("- {}: {} ({})\n", l.part, l.text, runs.join(", "))));
    }
}

fn attacks(r: &Results, s: &mut String) {
    s.push_str("\n## Attacks\n\n");
    let judged = judged(&r.attacks);
    if !judged.is_empty() {
        let lines: Vec<&str> = judged.lines().map(str::trim).collect();
        let _ = writeln!(s, "The attacks were {}.\n", lines.join("; "));
    }
    s.push_str("| kind | attacks | worst result | tolerated |\n|---|---|---|---|\n");
    let mut kinds: Vec<&str> = r.attacks.attacks.iter().map(|a| a.category.as_str()).collect();
    kinds.sort_unstable();
    kinds.dedup();
    for kind in kinds {
        let of = || r.attacks.attacks.iter().filter(|a| a.category == kind);
        let worst = of().map(|a| a.verdict).max().unwrap_or(Verdict::Unharmed);
        let tolerated = of().map(|a| a.tolerated).max().unwrap_or(Verdict::Unharmed);
        let _ = writeln!(s, "| {kind} | {} | {} | {} |", of().count(), word(worst), word(tolerated));
    }
    let open = r.attacks.unjudged();
    if open > 0 {
        let were = if open == 1 { "attack was" } else { "attacks were" };
        let _ = writeln!(s, "\n{open} {were} not judged: no scenario would notice, or it could not be simulated.");
    }
}

fn board(d: &Design, r: &Results, s: &mut String) {
    let (b, l) = (&d.board, &r.layout);
    let _ = writeln!(
        s,
        "\n## Board\n\n{} x {} x {} mm, {} layers of {}, {} parts, {} vias. Our own check found no error against the rules that the package's KiCad project states, letters included; KiCad itself was not asked.",
        b.width_mm,
        b.height_mm,
        b.thickness_mm,
        b.layers,
        match b.pressed() {
            None => format!("{} um copper", b.copper_um),
            Some(s) => format!("copper, {} um outside and {} um inside, built as {}", b.copper_um, s.inner_um, s.name),
        },
        l.placements.len(),
        l.vias.len()
    );
    classes(d, s);
    if let Some((x, y, z)) = d.outer_mm() {
        let _ = writeln!(s, "\nEnclosure: {x:.1} x {y:.1} x {z:.1} mm outside{}.", standing_out(d));
    }
}

/// What nets ask of their copper, and why.
fn classes(d: &Design, s: &mut String) {
    use nihilo_geom::classes::{Between, HIGH_VOLTS, WARMER_K, pair_form, spacing_mm, via_amps, vias_for, width_for_mm};
    let b = &d.board;
    let mut lines = Vec::new();
    for n in &d.nets {
        if let Some(amps) = n.class.amps {
            let copper = b.copper_um_of(Copper(0));
            lines.push(format!(
                "{}: {} ask for {:.2} mm of copper {copper} um thick outside, which gets {WARMER_K} K warmer than the board (IPC-2221), and for {} vias of {} each wherever all of it changes the layer",
                n.name,
                si(amps, Unit::Ampere),
                width_for_mm(b, Copper(0), amps),
                vias_for(b, amps),
                si(via_amps(b.rules.via_drill_mm), Unit::Ampere)
            ));
        }
        if let Some(volts) = n.reaches_volts().filter(|v| v.abs() > HIGH_VOLTS) {
            let mm = spacing_mm(volts.abs(), Between::Covered);
            lines.push(format!("{}: {} ask for {mm} mm to other nets under the solder mask", n.name, si(volts, Unit::Volt)));
        }
    }
    for p in &d.pairs {
        let f = pair_form(b, Copper(0), p.ohms);
        lines.push(format!(
            "{} and {}: tracks {} mm wide and {} mm apart have {:.0} ohm between them, {} mm above ground and with ground beside them; {} are asked for",
            d.nets[p.nets[0]].name,
            d.nets[p.nets[1]].name,
            f.width_mm,
            f.gap_mm,
            f.ohms,
            b.dielectrics()[0].mm,
            p.ohms
        ));
    }
    for t in &d.taps {
        lines.push(format!("{} takes its voltage at {} alone", d.pin_path(t.pin), d.pin_path(t.at)));
    }
    if !lines.is_empty() {
        let _ = writeln!(s, "\nWhat nets ask of their copper:\n\n- {}", lines.join("\n- "));
    }
}

/// How hot the hottest part gets.
pub fn warmest(d: &Design, p: &PhysicsReport) -> String {
    let Some(t) = p.warmest() else { return String::new() };
    let Some(h) = t.parts.iter().max_by(|a, b| a.junction_c.total_cmp(&b.junction_c)) else { return String::new() };
    let path = &d.parts[h.part].path;
    let air = if t.air > 0.0 { format!(" and air of {} along the board", si(t.air, Unit::MetrePerSecond)) } else { String::new() };
    let mut s = format!("heat      {path} at {:.0} C inside, with {:.0} C around the device{air}\n", h.junction_c, t.ambient_c);
    for line in by_air(d, p) {
        let _ = writeln!(s, "          {line}");
    }
    if let Some(line) = while_it_lasts(d, p) {
        let _ = writeln!(s, "          {line}");
    }
    s
}

/// How much too high each thermometer reads, and in which scenario. Whoever wrote these knows which of them is an ordinary day.
pub fn own_warmth(d: &Design, all: &[nihilo_physics::OwnWarmth]) -> String {
    /// Of more the two ends; all of them are in what `--json` prints.
    const SHOWN: usize = 8;
    let mut s = String::new();
    for x in all {
        let rises: Vec<String> = x.rises.iter().map(|(name, k)| format!("`{name}` {k:.1} K")).collect();
        let told = if rises.len() <= SHOWN + 1 {
            rises.join(", ")
        } else {
            let (first, last) = (rises[..SHOWN / 2].join(", "), rises[rises.len() - SHOWN / 2..].join(", "));
            format!("{first}, .. {} more .., {last}", rises.len() - SHOWN)
        };
        let _ = writeln!(
            s,
            "warmth    {} reads too high by the heat of the device itself, if a scenario went on for good: {told}",
            d.parts[x.part].path
        );
    }
    s
}

/// What was judged in moving air, and what it would be without. Nobody but the author knows of that air, so whoever builds the device
/// has to read it.
pub fn by_air(d: &Design, p: &PhysicsReport) -> Vec<String> {
    let hottest = |t: &ThermalReport| t.parts.iter().max_by(|a, b| a.junction_c.total_cmp(&b.junction_c)).cloned();
    let one = |w: &Wind| {
        let (with, without) = (hottest(&w.thermal)?, hottest(&w.without)?);
        let name = |part: PartId| &d.parts[part].path;
        let speed = si(w.air, Unit::MetrePerSecond);
        let first = w.until.parts.iter().map(|(part, s)| (name(*part).as_str(), *s)).chain(w.until.board.map(|s| ("the board", s)));
        let soon = match first.min_by(|a, b| a.1.total_cmp(&b.1)) {
            Some((who, s)) if s < 1.0 => format!(", and {who} is too hot within a second after the air has stopped"),
            Some((who, s)) => format!(", and {who} is too hot {} after the air has stopped", nihilo_physics::time(s)),
            None => ", which nothing suffers from".into(),
        };
        Some(format!(
            "judged in air of {speed} along the board, as `{}` say{} it is: {} at {:.0} C. Without it {} would get {:.0} C{soon}. \
             Nobody has computed or measured that air",
            w.scenarios.join("`, `"),
            if w.scenarios.len() == 1 { "s" } else { "" },
            name(with.part),
            with.junction_c,
            name(without.part),
            without.junction_c
        ))
    };
    p.winds.iter().filter_map(one).collect()
}

/// The hottest part when the busiest second goes on, unless that is no warmer than what is usual.
fn while_it_lasts(d: &Design, p: &PhysicsReport) -> Option<String> {
    let hottest = |t: &ThermalReport| t.parts.iter().max_by(|a, b| a.junction_c.total_cmp(&b.junction_c)).map(|h| (h.part, h.junction_c));
    let (soon, good) = (hottest(p.ten_minutes.as_ref()?)?, hottest(p.lasting.as_ref()?)?);
    let usual = hottest(p.thermal.as_ref()?)?;
    let name = |part: PartId| &d.parts[part].path;
    (good.1 >= usual.1 + 1.0).then(|| {
        let same = if soon.0 == good.0 { String::new() } else { format!("{} at ", name(good.0)) };
        format!("busiest second lasting: {} at {:.0} C after ten minutes, {same}{:.0} C for good", name(soon.0), soon.1, good.1)
    })
}

fn physics(d: &Design, p: &PhysicsReport, s: &mut String) {
    if let Some(t) = &p.thermal {
        let hottest = t.board_c.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let _ = writeln!(
            s,
            "\n## Heat\n\nSteady state with {:.0} C around the device{}: {:.0} C air inside, {hottest:.0} C at the hottest spot of the board.\n",
            t.ambient_c,
            if p.winds.is_empty() { "" } else { " in the scenarios with still air" },
            t.inside_c
        );
        if t.copper_watts > 0.0 {
            let _ = writeln!(s, "Currents make {} of heat in the copper of the board.\n", si(t.copper_watts, Unit::Watt));
        }
        for (sink, h) in d.board.heatsinks.iter().zip(&t.sinks) {
            let _ = writeln!(
                s,
                "The heat sink at {} mm {} mm takes {} out of the board and gets {:.0} C.\n",
                sink.x_mm,
                sink.y_mm,
                si(h.watts, Unit::Watt),
                h.sink_c
            );
        }
        s.push_str("| part | heat | board below | chip | limit |\n|---|---|---|---|---|\n");
        let mut parts: Vec<&PartHeat> = t.parts.iter().filter(|p| p.watts > 1e-6).collect();
        parts.sort_by(|a, b| b.junction_c.total_cmp(&a.junction_c));
        for h in parts.iter().take(WORST) {
            let limit = match (h.limit_c, h.without_own_c) {
                (Some(l), Some(around)) => format!("{l:.0} C around it, where it gets {around:.0} C"),
                (limit, _) => limit.map_or("-".into(), |l| format!("{l:.0} C")),
            };
            let path = &d.parts[h.part].path;
            let _ = writeln!(s, "| {path} | {} | {:.0} C | {:.0} C | {limit} |", si(h.watts, Unit::Watt), h.board_c, h.junction_c);
        }
        if let Some(line) = while_it_lasts(d, p) {
            let _ = writeln!(s, "\nThe {line}.");
        }
        for line in by_air(d, p) {
            let _ = writeln!(s, "\nThe heat was {line}.");
        }
        for x in &p.seldom {
            let Some(h) = x.thermal.parts.iter().max_by(|a, b| a.junction_c.total_cmp(&b.junction_c)) else { continue };
            let [seconds, every] = [x.seconds, x.every].map(|t| si(t, Unit::Second));
            let path = &d.parts[h.part].path;
            let _ = writeln!(
                s,
                "\nThe heat of `{}` is spread over {every}. At the end of its {seconds} {path} is hottest, {:.0} C.",
                x.scenario, h.junction_c
            );
        }
    }
    if !p.rails.is_empty() || p.said_of_ground.is_some() {
        s.push_str("\n## Supplies\n\n| net | current | lost in copper | at | densest |\n|---|---|---|---|---|\n");
        let said = p.said_of_ground.iter().map(|x| (&x.rail, " as the source states"));
        for (x, by) in p.rails.iter().map(|x| (x, "")).chain(said) {
            let (net, at) = (&d.nets[x.net].name, d.pin_path(x.at));
            let (amps, lost) = (si(x.amps, Unit::Ampere), si(x.worst_volts, Unit::Volt));
            let _ = writeln!(s, "| {net} | {amps}{by} | {lost} | {at} | {} per mm |", si(x.amps_per_mm, Unit::Ampere));
        }
        if let Some(x) = &p.said_of_ground {
            let seen = match x.seen_amps {
                0.0 => "no more than any track carries".to_string(),
                amps => format!("only {}", si(amps, Unit::Ampere)),
            };
            let _ = writeln!(
                s,
                "\nThe scenarios bring {seen} to {}. The board is laid out and judged for up to {}, which follow from `amps` in the source; the \
                 table has the way that warms the copper most.",
                d.nets[x.rail.net].name,
                si(x.amps, Unit::Ampere)
            );
        }
    }
    if !p.shunts.is_empty() {
        s.push_str("\n## Measured currents\n\n| through | current | its volts | from copper | error |\n|---|---|---|---|---|\n");
        for x in &p.shunts {
            let (amps, own, extra) = (si(x.amps, Unit::Ampere), si(x.amps * x.ohms, Unit::Volt), si(x.extra_volts, Unit::Volt));
            let _ = writeln!(s, "| {} | {amps} | {own} | {extra} | {:.1} % |", d.parts[x.shunt].path, 100.0 * x.error());
        }
    }
    if !p.hot_loops.is_empty() {
        s.push_str("\n## Switching loops\n\n| transistors | inductance | turned off | in | peak | limit |\n|---|---|---|---|---|---|\n");
        for x in &p.hot_loops {
            let (high, low) = (&d.parts[x.high].path, &d.parts[x.low].path);
            let henries = x.henries.map_or("open".into(), |h| si(h, Unit::Henry));
            let [seconds, peak, limit] = x.peak.map_or(["-".into(), "-".into(), "-".into()], |p| {
                [si(p.seconds, Unit::Second), si(p.volts, Unit::Volt), si(p.limit_volts, Unit::Volt)]
            });
            let _ = writeln!(s, "| {high}, {low} | {henries} | {} | {seconds} | {peak} | {limit} |", si(x.amps, Unit::Ampere));
        }
    }
    if !p.edges.is_empty() {
        s.push_str("\n## Signals\n\n| net | rise | fall | allowed | margin high | margin low |\n|---|---|---|---|---|---|\n");
        let mut all: Vec<&EdgeReport> = p.edges.iter().collect();
        let margin = |e: &EdgeReport| e.least_margin().unwrap_or(f64::INFINITY);
        let volts = |v: Option<f64>| v.map_or("-".into(), |v| si(v, Unit::Volt));
        all.sort_by(|a, b| margin(a).total_cmp(&margin(b)));
        for e in all.iter().take(WORST) {
            let limit = e.limit_seconds.map_or("-".into(), |l| si(l, Unit::Second));
            let (rise, fall) = (si(e.rise_seconds, Unit::Second), si(e.fall_seconds, Unit::Second));
            let (high, low) = (volts(e.high_margin_volts), volts(e.low_margin_volts));
            let _ = writeln!(s, "| {} | {rise} | {fall} | {limit} | {high} | {low} |", d.nets[e.net].name);
        }
    }
    if !p.emissions.is_empty() {
        s.push_str("\n## Emissions\n\nAn estimate from loops and edges, not a measurement.\n\n");
        s.push_str("| net | frequency | at 3 m | limit |\n|---|---|---|---|\n");
        let mut all: Vec<&EmissionReport> = p.emissions.iter().collect();
        all.sort_by(|a, b| (b.dbuv_per_m - b.limit_dbuv_per_m).total_cmp(&(a.dbuv_per_m - a.limit_dbuv_per_m)));
        for e in all.iter().take(WORST) {
            let (net, f) = (&d.nets[e.net].name, si(e.hertz, Unit::Hertz));
            let _ = writeln!(s, "| {net} | {f} | {:.0} dBuV/m | {:.0} dBuV/m |", e.dbuv_per_m, e.limit_dbuv_per_m);
        }
    }
}

fn cost(c: &CostReport, s: &mut String) {
    let as_of = c.as_of.as_deref().unwrap_or("an unknown day");
    let _ = writeln!(s, "\n## Cost\n\nPer device, {} pieces, prices of {as_of} or later.\n", c.quantity);
    s.push_str("| item | USD | how it came about |\n|---|---|---|\n");
    let _ = writeln!(s, "| parts | {:.2} | electronics/purchase.csv |", c.parts_usd);
    for x in &c.extras {
        let _ = writeln!(s, "| {} | {:.2} | {} |", x.what, x.usd, x.basis);
    }
    let _ = writeln!(s, "| **total** | **{:.2}** | without shipping, customs and taxes |", c.total_usd);
}

fn test(d: &Design, r: &Results, s: &mut String) {
    let Some(t) = &r.test else {
        s.push_str(
            "\n## Production test\n\nNot worked out yet, and what it finds is not counted yet: this was written as soon as the board had passed \
             everything. `nihilo fab` adds the test when it is run to its end.\n",
        );
        return;
    };
    let (steps, coverage) = (t.plan.steps.len(), &t.coverage);
    let share = 100.0 * coverage.share();
    let _ = writeln!(
        s,
        "\n## Production test\n\n{steps} steps, {}, {:.0} s for a good board. The test finds {share:.0} % of {} mistakes of an assembly line.",
        contacts(&t.plan),
        t.plan.seconds,
        coverage.faults.len()
    );
    if !coverage.unseen.is_empty() {
        let (visible, share) = coverage.of_visible();
        let _ = writeln!(s, "Of the {visible} that an instrument can show at all it finds {:.0} %.", 100.0 * share);
    }
    if let Some(line) = unnoticed(d, coverage) {
        let _ = writeln!(s, "\nWhole parts are among the rest: {line}.");
    }
    let missed = coverage.faults.iter().enumerate().filter(|(_, (_, step))| step.is_none());
    let (idle, passes): (Vec<_>, Vec<_>) = missed.partition(|(i, _)| coverage.harmless.contains(i));
    let (unseen, passes): (Vec<_>, Vec<_>) = passes.into_iter().partition(|(i, _)| coverage.unseen.contains(i));
    if !passes.is_empty() {
        s.push_str("\nA board with one of these passes:\n\n");
    }
    for (i, (f, _)) in passes {
        let why = coverage.reasons.get(i).filter(|why| !why.is_empty()).map_or(String::new(), |why| format!(": {why}"));
        let _ = writeln!(s, "- {}{why}", fault(d, f));
    }
    if !unseen.is_empty() {
        s.push_str(
            "\nWith one of these a board reads as a good one at every net, touched or not, and does all that the scenarios tell. Only \
             somebody who looks at it finds them:\n\n",
        );
        unseen.iter().for_each(|(_, (f, _))| {
            let _ = writeln!(s, "- {}", fault(d, f));
        });
    }
    if !idle.is_empty() {
        let _ = writeln!(s, "\n{} more would pass, too, without harm: nothing that works is connected there.", idle.len());
    }
}

pub fn fault(d: &Design, f: &Fault) -> String {
    match *f {
        Fault::Missing { part } => format!("{} ({}) is missing", d.parts[part].refdes, d.parts[part].path),
        Fault::Reversed { part } => format!("{} ({}) is turned around", d.parts[part].refdes, d.parts[part].path),
        Fault::Open { pin } => format!("{} is not soldered", d.pin_path(pin)),
        Fault::Bridge { a, b } => format!("solder between {} and {}", d.pin_path(a), d.pin_path(b)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fab::Tested;
    use nihilo_lang::{Project, compile};

    /// A board that only carries a computer has none that could have run.
    #[test]
    fn no_firmware_has_run_where_there_is_none() {
        let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel");
        let mut d = compile(&Project::load(sample.as_ref()).unwrap()).design.unwrap();
        let r = results(&d);
        assert!(full(&d, &r, &Diags::default()).contains("The real firmware ran"));
        d.firmware.clear();
        let text = full(&d, &r, &Diags::default());
        assert!(!text.contains("firmware ran") && text.contains("The device has no firmware; its circuit was simulated"), "{text}");
    }

    /// A percentage says nothing of a sensor that may be missing.
    #[test]
    fn whole_parts_that_nobody_misses() {
        let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel");
        let d = compile(&Project::load(sample.as_ref()).unwrap()).design.unwrap();
        let missing = |path: &str| Fault::Missing { part: d.part_by_path(path).unwrap() };
        let faults = vec![
            (missing("env"), None),
            (missing("oled"), Some(3)),
            (missing("rbleed"), None),
            (missing("sw"), None),
            (missing("link"), None),
        ];
        let c = Coverage { reasons: vec![String::new(); 5], faults, harmless: vec![4], ..Coverage::default() };
        assert_eq!(unnoticed(&d, &c).unwrap(), "a board passes even without env, sw");
        assert_eq!(unnoticed(&d, &Coverage::default()), None);
        let many = d.real_parts().map(|(part, _)| (Fault::Missing { part }, None)).collect();
        let many = unnoticed(&d, &Coverage { faults: many, ..Coverage::default() }).unwrap();
        assert!(many.split(", ").count() == 6 && many.ends_with(" more"), "{many}");
    }

    /// Whoever holds a board that passed looks where most mistakes are left.
    #[test]
    fn what_the_test_does_not_find_has_places() {
        let sample = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel");
        let d = compile(&Project::load(sample.as_ref()).unwrap()).design.unwrap();
        let of = |class: PartClass| d.real_parts().map(|(id, _)| id).find(|id| d.def(*id).class == class).unwrap();
        let (plug, cap, chip) = (of(PartClass::Connector), of(PartClass::Capacitor), d.mcus().next().unwrap());
        let open = |part, pin| Fault::Open { pin: PinRef { part, pin } };
        let bridge = |pin| Fault::Bridge { a: PinRef { part: chip, pin }, b: PinRef { part: chip, pin: pin + 1 } };
        let faults = vec![
            (Fault::Missing { part: cap }, None),
            (open(plug, 0), None),
            (open(plug, 1), None),
            (open(chip, 3), None),
            (open(chip, 4), Some(2)),
            (bridge(1), None),
            (bridge(2), None),
            (bridge(3), None),
            (bridge(4), None),
            (open(cap, 0), None),
            (open(cap, 1), None),
        ];
        let c = Coverage { reasons: vec![String::new(); faults.len()], faults, harmless: vec![8], ..Coverage::default() };
        let told = unfound(&d, &c);
        let name = |part: PartId| d.parts[part].refdes.as_str();
        assert_eq!(told.len(), 4, "{told:?}");
        assert!(told[3].contains(": 1 possible mistake. ") && told[3].ends_with(&format!("{}.", name(chip))), "{told:?}");
        assert!(
            told[0].starts_with("Capacitors that are missing or not soldered, which others beside them hide: 3 ")
                && told[0].ends_with(&format!("{}.", name(cap))),
            "{told:?}"
        );
        assert!(told[1].starts_with("Solder between two leads: 3 ") && told[1].ends_with(&format!("{}.", name(chip))), "{told:?}");
        assert!(
            told[2].starts_with("Contacts of plugs that are loose or soldered together: 2 ")
                && told[2].ends_with(&format!("{}.", name(plug))),
            "{told:?}"
        );
        assert!(unfound(&d, &Coverage::default()).is_empty());
    }

    fn results(d: &Design) -> Results {
        let part = |path: &str| d.part_by_path(path).unwrap();
        let v3 = d.net_by_name("V3V3").unwrap();
        let check = CheckResult {
            text: "volts V3V3 3.2V..3.4V from 400ms".into(),
            node: 0,
            passed: true,
            measured: "3.297V..3.303V".into(),
            at: Some(2.5),
            span: None,
        };
        let bar =
            CheckResult { text: "term \"T | RH\"".into(), measured: "after 1.2s".into(), node: 0, passed: true, at: Some(1.2), span: None };
        let said = |at| LogLine { at, part: "host".into(), text: "VBUS is at 2.0 V before the source switches on".into(), fault: false };
        let node = NodeReport {
            log: vec![said(0.155), said(1.7)],
            supply: SupplyUse { avg_amps: 0.0213, peak_amps: 0.18, peak_at: 0.155, joules: 0.27, ..SupplyUse::default() },
            firmware: vec![FirmwareUse { flash_bytes: 9123, flash_total: 16384, ram_bytes: 811, ram_total: 2048, ..Default::default() }],
            ..NodeReport::default()
        };
        let run = SimReport {
            scenario: "boot".into(),
            fidelity: Fidelity::Exact,
            passed: true,
            seconds: 2.5,
            host_seconds: 0.4,
            checks: vec![check, bar],
            nodes: vec![node],
        };
        let again = SimReport { scenario: "too-hot".into(), checks: Vec::new(), ..run.clone() };
        let heat = |path: &str, watts, junction_c| PartHeat {
            part: part(path),
            watts,
            board_c: 55.0,
            junction_c,
            limit_c: Some(125.0),
            without_own_c: None,
        };
        let sda = d.net_of(part("env"), "SDA").unwrap();
        let attack = AttackResult {
            name: "esd +8kV on link.P2".into(),
            category: "esd".into(),
            verdict: Verdict::Recovered,
            tolerated: Verdict::Recovered,
            judged_by: None,
            also_in: Vec::new(),
            words: Vec::new(),
            findings: Vec::new(),
            at: 0.0,
            reproduce: String::new(),
            waves: Vec::new(),
        };
        let pin = PinRef { part: part("mcu"), pin: 0 };
        Results {
            laid: d.clone(),
            layout: Layout::default(),
            enclosure: None,
            assembled: Vec::new(),
            outside: None,
            weight: None,
            firmware: Vec::new(),
            runs: vec![run, again],
            physics: PhysicsReport {
                seldom: Vec::new(),
                winds: Vec::new(),
                calms: Vec::new(),
                thermal: Some(ThermalReport {
                    ambient_c: 50.0,
                    air: 0.0,
                    inside_c: 54.2,
                    copper_watts: 0.0,
                    sinks: Vec::new(),
                    cell_mm: 1.0,
                    columns: 2,
                    rows: 1,
                    board_c: vec![55.0, 57.5],
                    parts: vec![heat("mcu", 0.03, 60.1), heat("usb.ldo", 0.043, 68.9)],
                    imbalance: 0.0,
                }),
                lasting: None,
                endurance: None,
                ten_minutes: None,
                rails: vec![RailDrop {
                    net: v3,
                    amps: 0.09,
                    worst_volts: 0.0021,
                    at: pin,
                    tightest: Some((pin, 0.0021)),
                    amps_per_mm: 0.31,
                    dense_amps: 0.09,
                    dense_at: None,
                    second_per_mm: 0.0,
                    second_amps: 0.0,
                    second_at: None,
                    via: None,
                    second_via: None,
                    solved_kelvin: None,
                    second_solved_kelvin: None,
                    paths: Paths::Fed,
                }],
                said_of_ground: None,
                shunts: Vec::new(),
                stated: Vec::new(),
                from_nowhere: Vec::new(),
                hot_loops: Vec::new(),
                spacings: Vec::new(),
                contacts: Vec::new(),
                edges: vec![EdgeReport {
                    net: sda,
                    rise_seconds: 210e-9,
                    fall_seconds: 12e-9,
                    limit_seconds: Some(300e-9),
                    high_margin_volts: Some(0.9),
                    low_margin_volts: Some(0.7),
                    swings: 0,
                }],
                emissions: vec![EmissionReport { net: sda, hertz: 30e6, dbuv_per_m: 21.0, limit_dbuv_per_m: 40.0 }],
            },
            cost: CostReport {
                quantity: 100,
                parts_usd: 4.1,
                extras: vec![CostItem {
                    what: "bare board".into(),
                    usd: 0.5,
                    basis: "price list of 2026-12-23".into(),
                    basis_zh: String::new(),
                }],
                total_usd: 4.6,
                as_of: Some("2026-12-23".into()),
                ..CostReport::default()
            },
            faults: None,
            attacks: RedteamReport {
                attacks: vec![attack],
                seconds: 5.0,
                host_seconds: 1.0,
                judged_by: Some("start".into()),
                judged_seconds: 1.0,
                passed_over: Vec::new(),
                after_power_up: Vec::new(),
                at_work: Vec::new(),
                nothing_of: Vec::new(),
            },
            test: Some(Tested {
                plan: TestPlan::default(),
                coverage: Coverage {
                    faults: vec![
                        (Fault::Missing { part: part("mcu") }, Some(1)),
                        (Fault::Open { pin }, None),
                        (Fault::Bridge { a: pin, b: PinRef { pin: 1, ..pin } }, None),
                    ],
                    reasons: vec!["no text".into(), "every step reads the same".into(), "nothing is connected there".into()],
                    harmless: vec![2],
                    unseen: Vec::new(),
                },
                jig: Vec::new(),
                no_jig: Vec::new(),
            }),
        }
    }

    #[test]
    fn only_sockets_take_plugs() {
        let mut p = Project::detached();
        let source = "use connector/jst-gh\nuse switch/msk12c02\ndevice X {\nnet A\nnet GND ground\nj: Gh3\nj.P1 -- A\nj.P2 -- GND\nj.P3 -- GND\n\
                      s: SWITCH\nboard { size 40mm x 30mm }\n}";
        let switch = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../registry/switch/msk12c02/package.nhl")).unwrap();
        let name = switch.split("\npart ").nth(1).unwrap().split_whitespace().next().unwrap();
        p.overlay.insert(p.manifest.device.hardware.clone(), source.replace("SWITCH", name));
        let c = compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        assert_eq!(plugs(&d).as_deref(), Some("j"));
    }

    #[test]
    fn lights_in_deep_holes() {
        let seen = |lamps: usize, below: &str| {
            let mut p = Project::detached();
            let row = |i| format!("d{i}: Ws2812b\nd{i}.VDD -- V\nd{i}.VSS -- GND\n");
            let source = format!(
                "use led/ws2812b\nuse sounder/mlt8530\ndevice X {{\nnet V 5V\nnet GND ground\nV -- bz: Mlt8530 -- GND\n{}
                 board {{ size 60mm x 40mm; {below} }}\nenclosure {{ }}\n}}",
                (1..=lamps).map(row).collect::<String>()
            );
            p.overlay.insert(p.manifest.device.hardware.clone(), source);
            let c = compile(&p);
            let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
            hidden_lights(&d)
        };
        // Sounder 3.3 mm, 0.8 mm of air and 2 mm of lid, and the light 1.62 mm above the board.
        assert_eq!(seen(0, ""), None);
        assert_eq!(seen(1, "").unwrap(), "; d1 lies 4.5 mm deep in a hole of 5 mm: out of sight from 29 degrees aside");
        assert_eq!(seen(8, "").unwrap(), "; d1 and 7 more lie 4.5 mm deep in a hole of 5 mm: out of sight from 29 degrees aside");
        // Without the sounder they are the tallest.
        assert_eq!(seen(1, "place bz bottom").unwrap(), "; d1 lies 2.8 mm deep in a hole of 5 mm: out of sight from 42 degrees aside");
        assert_eq!(seen(1, "place d1 bottom"), None);
    }

    /// Nobody can say of an attack without a judge that the device survived it.
    #[test]
    fn what_nobody_judged_is_not_survived() {
        let c = compile(&Project::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel").as_ref()).unwrap());
        let d = c.design.unwrap();
        let mut r = results(&d);
        assert!(short(&d, &r).contains("\nattacks   1 survived\n"));
        let known = r.attacks.attacks[0].clone();
        r.attacks.attacks.push(AttackResult { verdict: Verdict::Unknown, tolerated: Verdict::Unknown, ..known });
        assert!(short(&d, &r).contains("\nattacks   1 survived, 1 not judged\n"), "{}", short(&d, &r));
        let text = full(&d, &r, &Diags::default());
        assert!(text.contains("\n1 attack was not judged: no scenario would notice, or it could not be simulated.\n"), "{text}");
    }

    /// Whoever builds the device has to know that it was judged in a wind.
    #[test]
    fn a_wind_is_named() {
        let c = compile(&Project::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel").as_ref()).unwrap());
        let d = c.design.unwrap();
        let mut r = results(&d);
        assert!(by_air(&d, &r.physics).is_empty());
        let still = r.physics.thermal.clone().unwrap();
        let hot = |by: f64, air: f64| {
            let parts = still.parts.iter().map(|p| PartHeat { junction_c: p.junction_c + by, ..*p }).collect();
            ThermalReport { parts, air, ..still.clone() }
        };
        let ldo = d.part_by_path("usb.ldo").unwrap();
        let wind = |soon: Option<f64>| Wind {
            air: 5.0,
            scenarios: vec!["turbo".into()],
            thermal: hot(10.0, 5.0),
            lasting: None,
            endurance: None,
            seldom: Vec::new(),
            without: hot(80.0, 0.0),
            until: Endurance { parts: soon.map(|s| (ldo, s)).into_iter().collect(), board: None },
        };
        r.physics.winds = vec![wind(Some(192.0))];
        let line = "judged in air of 5m/s along the board, as `turbo` says it is: usb.ldo at 79 C. Without it usb.ldo would get 149 C, \
                    and usb.ldo is too hot 3.2 min after the air has stopped. Nobody has computed or measured that air";
        assert_eq!(by_air(&d, &r.physics), [line]);
        let (few, all) = (short(&d, &r), full(&d, &r, &Diags::default()));
        assert!(few.contains("heat      usb.ldo at 79 C inside, with 50 C around the device and air of 5m/s along the board\n"), "{few}");
        assert!(few.contains(line) && all.contains(&format!("\nThe heat was {line}.\n")), "{all}");
        assert!(all.contains("Steady state with 50 C around the device in the scenarios with still air: 54 C air inside"), "{all}");
        r.physics.winds = vec![wind(None)];
        assert!(by_air(&d, &r.physics)[0].contains("would get 149 C, which nothing suffers from. Nobody"));
    }

    #[test]
    fn what_the_designer_answers_for() {
        let c = compile(&Project::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel").as_ref()).unwrap());
        let mut d = c.design.unwrap();
        let r = results(&d);
        assert!(!full(&d, &r, &Diags::default()).contains("answers for"));
        assert_eq!((answers::lines(&d), answers::numbers(&d)), (String::new(), serde_json::json!([])));
        let boot = d.scenarios.iter_mut().find(|s| s.name == "boot").unwrap();
        boot.seldom = Some(Often { every: 600.0, reason: "nobody | plugs it in more often".into() });
        let text = full(&d, &r, &Diags::default());
        let line = "| `boot` happens once in 600s at most | its heat is spread over that time | nobody \\| plugs it in more often |\n";
        assert!(text.contains("## What the designer answers for\n") && text.contains(line), "{text}");
        assert!(answers::lines(&d).ends_with("\n  `boot` happens once in 600s at most: nobody | plugs it in more often\n"));
    }

    #[test]
    fn everything_is_said_in_words() {
        let c = compile(&Project::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel").as_ref()).unwrap());
        let d = c.design.unwrap();
        let r = results(&d);
        let doubt = Diag::warning("S006", "sw.A left the guaranteed level 2 times in `boot` without switching");
        let text = full(&d, &r, &doubt.into());
        if std::env::var_os("SHOW").is_some() {
            println!("{}\n{text}", short(&d, &r));
        }
        for line in [
            "| boot | `volts V3V3 3.2V..3.4V from 400ms` | 3.297V..3.303V |",
            "| boot | `term \"T \\| RH\"` | after 1.2s |",
            "- host: VBUS is at 2.0 V before the source switches on (boot, too-hot)\n",
            "\nSupply current: 21.3mA on average in the hungriest scenario, 180mA at most, over 1us, at 155ms of `boot`. Such",
            "| esd | 1 | recovered | recovered |",
            "Steady state with 50 C around the device: 54 C air inside, 58 C at the hottest spot of the board.",
            "| usb.ldo | 43mW | 55 C | 69 C | 125 C |",
            "| V3V3 | 90mA | 2.1mV | mcu.PD4 | 310mA per mm |",
            "| BUS_SDA | 210ns | 12ns | 300ns | 900mV | 700mV |",
            "| **total** | **4.60** | without shipping, customs and taxes |",
            "- mcu.PD4 is not soldered: every step reads the same\n",
            "\n1 more would pass, too, without harm: nothing that works is connected there.\n",
            "- S006: sw.A left the guaranteed level 2 times in `boot` without switching",
        ] {
            assert!(text.contains(line), "{line}\n{text}");
        }
        assert!(!text.contains("solder between"), "what does no harm is only counted: {text}");
        for line in [
            "heat      usb.ldo at 69 C inside, with 50 C around the device",
            "cost      4.60 USD per device at 100 pieces, its enclosure, shipping and taxes not included\n",
            "\n          parts 4.10, bare board 0.50\n",
            "outside   ",
            " mm stand out of the lid, no lower because of ",
            "; oled lies ",
        ] {
            assert!(short(&d, &r).contains(line), "{line}");
        }
        let printed = size_and_cost(&d, &r.cost, None, None, true);
        assert!(printed.contains(" at 100 pieces, the work of printing, shipping and taxes not included\n"), "{printed}");
        // What a busy second leads to is said where it is more than usual.
        assert!(!text.contains("lasting"));
        let mut r = r;
        // Ground carries what the source states, where no scenario brings as much, and the report tells which of the two it is.
        let rail = RailDrop { net: d.ground, amps: 2.0, amps_per_mm: 1.0, ..r.physics.rails[0] };
        for (seen_amps, words) in [(0.0, "no more than any track carries"), (0.6, "only 600mA")] {
            r.physics.said_of_ground = Some(SaidOfGround { amps: 3.0, rail, seen_amps });
            let text = full(&d, &r, &Diags::default());
            for line in [
                "| GND | 2A as the source states | 2.1mV | mcu.PD4 | 1A per mm |",
                &format!("\nThe scenarios bring {words} to GND. The board is laid out and judged for up to 3A, "),
            ] {
                assert!(text.contains(line), "{line}\n{text}");
            }
        }
        r.physics.said_of_ground = None;
        let hotter = |more: [f64; 2]| {
            let mut t = r.physics.thermal.clone().unwrap();
            t.parts.iter_mut().zip(more).for_each(|(p, more)| p.junction_c += more);
            Some(t)
        };
        let cases = [
            ([0.4, 0.4], [0.5, 0.5], None),
            ([1.0, 9.0], [2.0, 30.0], Some("busiest second lasting: usb.ldo at 78 C after ten minutes, 99 C for good")),
            ([1.0, 9.0], [90.0, 30.0], Some("busiest second lasting: usb.ldo at 78 C after ten minutes, mcu at 150 C for good")),
        ];
        for (ten, good, wanted) in cases.map(|(ten, good, wanted)| (hotter(ten), hotter(good), wanted)) {
            (r.physics.ten_minutes, r.physics.lasting) = (ten, good);
            assert_eq!(while_it_lasts(&d, &r.physics).as_deref(), wanted);
            assert_eq!(short(&d, &r).matches("          busiest").count(), usize::from(wanted.is_some()));
        }
        // Tables have as many cells in every row as in the head.
        let mut width = None;
        for line in text.lines() {
            let cells = line.starts_with('|').then(|| line.replace("\\|", "").matches('|').count());
            assert!(width.is_none() || cells.is_none() || width == cells, "{line}");
            width = cells;
        }
    }
}
