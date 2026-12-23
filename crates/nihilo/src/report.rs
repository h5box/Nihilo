//! All results of `fab` in words.

use crate::fab::Results;
use crate::redteam::word;
use nihilo_ir::*;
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
    let _ = writeln!(s, "attacks   {} survived", r.attacks.attacks.len());
    if let Some(t) = &r.physics.thermal {
        let hottest = r.physics.thermal.iter().flat_map(|t| &t.parts).max_by(|a, b| a.junction_c.total_cmp(&b.junction_c));
        if let Some(h) = hottest {
            let _ = writeln!(
                s,
                "heat      {} at {:.0} C inside, with {:.0} C around the device",
                d.parts[h.part].path, h.junction_c, t.ambient_c
            );
        }
    }
    let _ = writeln!(s, "test      finds {:.0} % of {} assembly mistakes", 100.0 * r.coverage.share(), r.coverage.faults.len());
    let _ = writeln!(s, "cost      {:.2} USD per device at {} pieces, shipping and taxes not included", r.cost.total_usd, r.cost.quantity);
    s
}

/// The document in the package.
pub fn full(d: &Design, r: &Results) -> String {
    let mut s = format!("# {} {}\n\n{}\n", d.name, d.version, d.brief);
    scenarios(r, &mut s);
    attacks(r, &mut s);
    board(d, r, &mut s);
    physics(d, &r.physics, &mut s);
    cost(&r.cost, &mut s);
    test(d, r, &mut s);
    s
}

fn scenarios(r: &Results, s: &mut String) {
    s.push_str("\n## Promises\n\nThe real firmware ran on the simulated device, with the fine tolerances.\n\n");
    s.push_str("| scenario | expected | seen |\n|---|---|---|\n");
    for run in &r.runs {
        for c in &run.checks {
            let _ = writeln!(s, "| {} | `{}` | {} |", run.scenario, c.text, c.measured);
        }
    }
    let supply = r.runs.iter().flat_map(|r| &r.nodes).map(|n| n.supply);
    let (average, peak) = supply.fold((0.0f64, 0.0f64), |(a, p), x| (a.max(x.avg_amps), p.max(x.peak_amps)));
    let _ = writeln!(
        s,
        "\nSupply current: {} on average in the hungriest scenario, {} at most.",
        si(average, Unit::Ampere),
        si(peak, Unit::Ampere)
    );
    if let Some(f) = r.runs.iter().flat_map(|r| &r.nodes).filter_map(|n| n.firmware).max_by_key(|f| f.ram_bytes) {
        let _ = writeln!(s, "Firmware: {} of {} bytes flash, {} of {} bytes RAM.", f.flash_bytes, f.flash_total, f.ram_bytes, f.ram_total);
    }
}

fn attacks(r: &Results, s: &mut String) {
    s.push_str("\n## Attacks\n\n| kind | attacks | worst result | tolerated |\n|---|---|---|---|\n");
    let mut kinds: Vec<&str> = r.attacks.attacks.iter().map(|a| a.category.as_str()).collect();
    kinds.sort_unstable();
    kinds.dedup();
    for kind in kinds {
        let of = || r.attacks.attacks.iter().filter(|a| a.category == kind);
        let worst = of().map(|a| a.verdict).max().unwrap_or(Verdict::Unharmed);
        let tolerated = of().map(|a| a.tolerated).max().unwrap_or(Verdict::Unharmed);
        let _ = writeln!(s, "| {kind} | {} | {} | {} |", of().count(), word(worst), word(tolerated));
    }
}

fn board(d: &Design, r: &Results, s: &mut String) {
    let (b, l) = (&d.board, &r.layout);
    let _ = writeln!(
        s,
        "\n## Board\n\n{} x {} x {} mm, {} layers of {} um copper, {} parts, {} vias. All rules in the package's KiCad project hold.",
        b.width_mm,
        b.height_mm,
        b.thickness_mm,
        b.layers,
        b.copper_um,
        l.placements.len(),
        l.vias.len()
    );
    if let Some((x, y, z)) = d.outer_mm() {
        let _ = writeln!(s, "\nEnclosure: {x:.1} x {y:.1} x {z:.1} mm outside.");
    }
}

fn physics(d: &Design, p: &PhysicsReport, s: &mut String) {
    if let Some(t) = &p.thermal {
        let hottest = t.board_c.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let _ = writeln!(
            s,
            "\n## Heat\n\nSteady state with {:.0} C around the device: {:.0} C air inside, {hottest:.0} C at the hottest spot of the board.\n",
            t.ambient_c, t.inside_c
        );
        s.push_str("| part | heat | board below | chip | limit |\n|---|---|---|---|---|\n");
        let mut parts: Vec<&PartHeat> = t.parts.iter().filter(|p| p.watts > 1e-6).collect();
        parts.sort_by(|a, b| b.junction_c.total_cmp(&a.junction_c));
        for h in parts.iter().take(WORST) {
            let limit = h.limit_c.map_or("-".into(), |l| format!("{l:.0} C"));
            let path = &d.parts[h.part].path;
            let _ = writeln!(s, "| {path} | {} | {:.0} C | {:.0} C | {limit} |", si(h.watts, Unit::Watt), h.board_c, h.junction_c);
        }
    }
    if !p.rails.is_empty() {
        s.push_str("\n## Supplies\n\n| net | current | lost in copper | at | densest |\n|---|---|---|---|---|\n");
        for x in &p.rails {
            let (net, at) = (&d.nets[x.net].name, d.pin_path(x.at));
            let (amps, lost) = (si(x.amps, Unit::Ampere), si(x.worst_volts, Unit::Volt));
            let _ = writeln!(s, "| {net} | {amps} | {lost} | {at} | {} per mm |", si(x.amps_per_mm, Unit::Ampere));
        }
    }
    if !p.edges.is_empty() {
        s.push_str("\n## Signals\n\n| net | rise | fall | allowed | margin high | margin low |\n|---|---|---|---|---|---|\n");
        let mut all: Vec<&EdgeReport> = p.edges.iter().collect();
        let margin = |e: &EdgeReport| e.high_margin_volts.min(e.low_margin_volts);
        all.sort_by(|a, b| margin(a).total_cmp(&margin(b)));
        for e in all.iter().take(WORST) {
            let limit = e.limit_seconds.map_or("-".into(), |l| si(l, Unit::Second));
            let (rise, fall) = (si(e.rise_seconds, Unit::Second), si(e.fall_seconds, Unit::Second));
            let (high, low) = (si(e.high_margin_volts, Unit::Volt), si(e.low_margin_volts, Unit::Volt));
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
    let steps = r.plan.steps.len();
    let share = 100.0 * r.coverage.share();
    let _ = writeln!(
        s,
        "\n## Production test\n\n{steps} steps, {} contacts. The test finds {share:.0} % of {} mistakes of an assembly line.",
        r.plan.probes.len(),
        r.coverage.faults.len()
    );
    let missed: Vec<String> = r.coverage.faults.iter().filter(|(_, step)| step.is_none()).map(|(f, _)| fault(d, f)).collect();
    if !missed.is_empty() {
        s.push_str("\nA board with one of these passes:\n\n");
        s.extend(missed.iter().map(|m| format!("- {m}\n")));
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
