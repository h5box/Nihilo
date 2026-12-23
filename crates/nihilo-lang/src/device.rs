//! The `board`, `enclosure`, `limits` and `evolve` blocks of a device.

use crate::elab::{Elab, PartBuild};
use crate::parser::{Arg, Node as Syntax, Value};
use crate::partdef::{ParamValue, same};
use crate::read::{Args, each_node, quantity, range, unknown, wrong};
use crate::scenario::{find_net, find_part};
use nihilo_ir::*;
use std::collections::BTreeMap;

const BOARD_WORDS: &[&str] =
    &["size", "corner", "thickness", "layers", "copper", "color", "screws", "hole", "rules", "place", "test-points"];

/// Clearance hole and head keep-out for ISO 7380 / DIN 912 screws.
fn screw(name: &str) -> Option<(f64, f64)> {
    Some(match name {
        "M2" => (2.2, 4.4),
        "M2.5" => (2.7, 5.4),
        "M3" => (3.2, 6.4),
        _ => return None,
    })
}

pub fn board_statement(n: &Syntax, b: &mut BoardSpec, diags: &mut Diags) -> Result<(), Diag> {
    let mut a = Args::new(n);
    match n.head.text.as_str() {
        "size" => {
            b.width_mm = a.mm()?;
            a.eat_x();
            b.height_mm = a.mm()?;
        }
        "corner" => b.corner_mm = a.mm()?,
        "thickness" => b.thickness_mm = a.mm()?,
        "layers" => {
            let arg = a.next("a layer count")?;
            match arg.num() {
                Some(q) if q.value == 2.0 => b.layers = 2,
                _ => return Err(wrong(arg, "2 (the only stack-up supported so far)")),
            }
        }
        "copper" => b.copper_um = a.quantity(Unit::Metre)? * 1e6,
        "color" => b.color = a.word("a solder-mask colour")?.into(),
        // screws "M2.5" inset 3.5mm: one in every corner
        "screws" => {
            let arg = a.next("a screw size in quotes")?;
            let (drill_mm, keepout_mm) =
                arg.str().and_then(screw).ok_or_else(|| wrong(arg, "\"M2\", \"M2.5\" or \"M3\""))?;
            a.eat("inset");
            let d = a.mm()?;
            // `size` may come later, so remember the inset as negative corners.
            for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                b.holes.push(BoardHole { x_mm: sx * d, y_mm: sy * d, drill_mm, keepout_mm });
            }
        }
        "hole" => {
            let arg = a.next("a screw size in quotes")?;
            let (drill_mm, keepout_mm) =
                arg.str().and_then(screw).ok_or_else(|| wrong(arg, "\"M2\", \"M2.5\" or \"M3\""))?;
            a.eat("at");
            b.holes.push(BoardHole { x_mm: a.mm()?, y_mm: a.mm()?, drill_mm, keepout_mm });
        }
        "rules" => {
            const WORDS: &[&str] = &["track", "power-track", "clearance", "via", "edge", "silk-text"];
            each_node(n.block.as_deref().unwrap_or(&[]), "`rules`", WORDS, diags, |r, _, _| {
                let mut a = Args::new(r);
                match r.head.text.as_str() {
                    "track" => b.rules.track_mm = a.mm()?,
                    "power-track" => b.rules.power_track_mm = a.mm()?,
                    "clearance" => b.rules.clearance_mm = a.mm()?,
                    // via 0.6mm drill 0.3mm
                    "via" => {
                        b.rules.via_mm = a.mm()?;
                        a.eat("drill");
                        b.rules.via_drill_mm = a.mm()?;
                    }
                    "edge" => b.rules.edge_mm = a.mm()?,
                    "silk-text" => b.rules.silk_text_mm = a.mm()?,
                    _ => return Ok(false),
                }
                a.done()?;
                Ok(true)
            });
        }
        _ => return Err(unknown(&n.head, "`board`", BOARD_WORDS)),
    }
    a.done()
}

/// Turns corner-relative holes into board coordinates and checks the outline.
pub fn finish_board(b: &mut BoardSpec, diags: &mut Diags) {
    for h in &mut b.holes {
        if h.x_mm < 0.0 {
            h.x_mm += b.width_mm;
        }
        if h.y_mm < 0.0 {
            h.y_mm += b.height_mm;
        }
        let r = h.drill_mm / 2.0 + b.rules.edge_mm;
        if h.x_mm < r || h.y_mm < r || h.x_mm > b.width_mm - r || h.y_mm > b.height_mm - r {
            diags.push(Diag::error("C030", format!("the hole at {:.2}, {:.2} mm breaks through the board edge", h.x_mm, h.y_mm)));
        }
    }
    if b.width_mm < 5.0 || b.height_mm < 5.0 || 2.0 * b.corner_mm > b.width_mm.min(b.height_mm) {
        diags.push(Diag::error("C030", "the board outline is not buildable").help("check `size` and `corner`"));
    }
}

pub fn deferred(e: &mut Elab, d: &mut Design) {
    for n in std::mem::take(&mut e.deferred) {
        let block = n.block.clone().unwrap_or_default();
        let mut diags = Diags::default();
        match n.head.text.as_str() {
            "enclosure" => {
                let mut s = EnclosureSpec::default();
                const WORDS: &[&str] = &["wall", "gap", "below", "above", "corner", "material", "color"];
                each_node(&block, "`enclosure`", WORDS, &mut diags, |n, _, _| {
                    let mut a = Args::new(n);
                    match n.head.text.as_str() {
                        "wall" => s.wall_mm = a.mm()?,
                        "gap" => s.gap_mm = a.mm()?,
                        "below" => s.below_mm = a.mm()?,
                        "above" => s.above_mm = a.mm()?,
                        "corner" => s.corner_mm = a.mm()?,
                        "material" => s.material = a.string("a material in quotes")?.into(),
                        "color" => s.color = a.string("a colour such as \"#202020\"")?.into(),
                        _ => return Ok(false),
                    }
                    a.done()?;
                    Ok(true)
                });
                d.enclosure = Some(s);
            }
            "limits" => {
                let l = &mut d.limits;
                const WORDS: &[&str] = &["quantity", "cost", "ambient", "supply-current", "size", "board-temperature"];
                each_node(&block, "`limits`", WORDS, &mut diags, |n, _, _| {
                    let mut a = Args::new(n);
                    match n.head.text.as_str() {
                        "quantity" => l.quantity = a.count("a number of pieces")?.max(1),
                        "cost" => l.cost_usd = Some(a.quantity(Unit::Usd)?),
                        "ambient" => l.ambient_c = a.range(Unit::Celsius)?,
                        "supply-current" => l.supply_amps = Some(a.quantity(Unit::Ampere)?),
                        "size" => {
                            let x = a.mm()?;
                            a.eat_x();
                            let y = a.mm()?;
                            a.eat_x();
                            l.size_mm = Some((x, y, a.mm()?));
                        }
                        "board-temperature" => l.board_c = Some(a.quantity(Unit::Celsius)?),
                        _ => return Ok(false),
                    }
                    a.done()?;
                    Ok(true)
                });
            }
            "evolve" => {
                let mut space = SearchSpace::default();
                const WORDS: &[&str] = &["vary", "minimize", "maximize", "require"];
                each_node(&block, "`evolve`", WORDS, &mut diags, |n, span, _| {
                    match n.head.text.as_str() {
                        "vary" => space.vars.push(vary(n, span, d, &e.parts)?),
                        "minimize" | "maximize" => {
                            let mut a = Args::new(n);
                            let metric = metric(&mut a, d)?;
                            a.done()?;
                            let sense = if n.head.text == "minimize" { Sense::Minimize } else { Sense::Maximize };
                            space.goals.push(Goal { metric, sense });
                        }
                        "require" => {
                            let mut a = Args::new(n);
                            let metric = metric(&mut a, d)?;
                            let unit = match metric {
                                Metric::Cost => Unit::Usd,
                                Metric::BomLines => Unit::One,
                                Metric::SupplyCurrent | Metric::PartCurrent { .. } | Metric::PartPeakCurrent { .. } => Unit::Ampere,
                                Metric::RiseTime { .. } => Unit::Second,
                                Metric::Ripple { .. } => Unit::Volt,
                            };
                            let r = a.range(unit)?;
                            a.done()?;
                            space.goals.push(Goal { metric, sense: Sense::Within(r) });
                        }
                        _ => return Ok(false),
                    }
                    Ok(true)
                });
                d.search = space;
            }
            _ => unreachable!("only these are deferred"),
        }
        e.diags.extend(diags);
    }
}

/// `vary rled in 220ohm..4.7k` or `vary rled in [330, 470]`
fn vary(n: &Syntax, span: &Span, d: &Design, builds: &[PartBuild]) -> Result<SearchVar, Diag> {
    let mut a = Args::new(n);
    let arg = a.next("a part")?;
    let part = find_part(d, arg)?;
    a.eat("in");
    let domain = a.next("a range or a list of values")?;
    a.done()?;
    let build = builds.iter().find(|b| b.path == d.parts[part].path).expect("every design part was built");
    let t = &build.template;
    let unit = t.params.first().and_then(|p| p.unit);
    let (Some(unit), false) = (unit, t.catalog.is_empty()) else {
        return Err(Diag::error("E080", format!("{} has no catalog of values to choose from", t.def.name)).at(&arg.span));
    };
    let stocked = t.values();
    let wanted: Vec<f64> = match &domain.value {
        Value::Range(..) => {
            let r = range(domain, unit)?;
            stocked.iter().copied().filter(|v| r.contains(*v)).collect()
        }
        Value::List(items) => {
            let mut out = Vec::new();
            for i in items {
                let v = quantity(i, unit)?;
                if !stocked.iter().any(|s| same(*s, v)) {
                    return Err(Diag::error("E032", format!("{} is not in the catalog", format_si(v, unit))).at(&i.span));
                }
                out.push(v);
            }
            out
        }
        _ => return Err(wrong(domain, "a range or a list")),
    };
    let principal = t.params[0].name.clone();
    let mut choices = Vec::new();
    for v in wanted {
        let mut given = build.given.clone();
        given.insert(principal.clone(), ParamValue::Num(Quantity::new(v, unit)));
        // Keep every other requirement the part already meets, e.g. voltage.
        let minimums: BTreeMap<String, f64> = t
            .params
            .iter()
            .filter(|p| p.at_least)
            .filter_map(|p| Some((p.name.clone(), d.parts[part].params.get(&p.name)?.value)))
            .collect();
        if let Ok(r) = t.resolve_values(given, span, &minimums) {
            choices.push(SearchChoice {
                value: Quantity::new(v, unit),
                source: r.source,
                footprint: r.footprint,
                elements: r.elements,
            });
        }
    }
    if choices.len() < 2 {
        return Err(Diag::error("E080", "fewer than two stocked values in this range, so there is nothing to vary").at(&domain.span));
    }
    Ok(SearchVar { part, choices, origin: Some(span.clone()) })
}

fn metric(a: &mut Args, d: &Design) -> Result<Metric, Diag> {
    let arg: &Arg = a.next("a metric")?;
    Ok(match arg.word().unwrap_or("") {
        "cost" => Metric::Cost,
        "bom-lines" => Metric::BomLines,
        "supply-current" => Metric::SupplyCurrent,
        "current" => Metric::PartCurrent { part: find_part(d, a.next("a part")?)? },
        "peak-current" => Metric::PartPeakCurrent { part: find_part(d, a.next("a part")?)? },
        "rise-time" => Metric::RiseTime { net: find_net(d, a.next("a net")?)? },
        "ripple" => Metric::Ripple { net: find_net(d, a.next("a net")?)? },
        _ => {
            return Err(wrong(arg, "a metric").help(
                "cost, bom-lines, supply-current, current PART, peak-current PART, rise-time NET or ripple NET",
            ));
        }
    })
}
