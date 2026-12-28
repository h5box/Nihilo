//! `nihilo solids`: the parts of the source that carry load.

use crate::beds::{self, Bed};
use crate::check::checked;
use crate::made_by::SOLIDS;
use crate::stages::{currents_of, laid_out, unplayed};
use crate::steps::{self, Drawn};
use crate::weighed::compile_machine;
use crate::words::{Table, Words};
use crate::{Context, Done, Outcome, bones, frame, labels, openings, pieces, prints, record, wiring};
use nihilo_fab::{LayoutOptions, OwnSolid};
use nihilo_ir::assembly::{AssemblySpec, Step};
use nihilo_ir::gear::{Cycloid, GearPart};
use nihilo_ir::solid::{Load, Made as Way, Material, Push, SolidSpec, Work};
use nihilo_ir::{Design, Diag, Diags};
use nihilo_lab::kept::{self, Kept};
use nihilo_lang::{Found, MachineProject, Project};
use nihilo_solid::{Assembled, Holds, Mass, Mesh, Solid, gear};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Solids {
    /// The bed of your printer in millimetres: all that is printed is put together on beds of this size [default: 220x220]
    #[arg(long, value_name = "WIDTHxDEPTH")]
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    bed: Option<Bed>,
    /// Also write the page of the steps in the language of this table, words.zh.csv: build/solids/words.csv has all that is to be translated
    #[arg(long, value_name = "FILE")]
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    words: Option<Table>,
}

pub struct Made {
    pub spec: SolidSpec,
    pub solid: Solid,
    /// What each of its loads does.
    pub holds: Vec<Holds>,
    /// How much of it hangs over in a printer that needs supports, and where most of that is.
    pub hangs: Option<(f64, String)>,
}

/// Of the solids that need supports so many are named, those with the most. Up to that number each has a finding of its own.
const HANGING: usize = 3;

/// How far the triangles for a printer lie from the solid: a tenth of what the finest one resolves.
const ERROR_MM: f64 = 0.01;

/// What the loads of a solid do. It takes seconds, so it is computed once.
#[derive(Serialize, Deserialize)]
struct Answer {
    holds: Vec<Holds>,
    /// Each with the load beside which it stands in the source, which may lie on another line the next time.
    said: Vec<(Diag, Option<usize>)>,
}

fn strength(spec: &SolidSpec, solid: &Solid, kept: &Kept) -> (Vec<Holds>, Diags) {
    if spec.loads.is_empty() {
        return Default::default();
    }
    let name = kept::name(&[&kept::without_places(spec)]);
    let answer = kept.get(&name).unwrap_or_else(|| {
        let (holds, diags) = nihilo_solid::strength(spec, solid).unwrap_or_else(|d| (Vec::new(), Diags(vec![d])));
        let beside = |mut d: Diag| {
            let load = spec.loads.iter().position(|l| d.span.is_some() && l.span == d.span);
            d.span = d.span.filter(|_| load.is_none());
            (d, load)
        };
        let answer = Answer { holds, said: diags.0.into_iter().map(beside).collect() };
        kept.put(&name, &answer);
        answer
    });
    let placed = |(d, load): (Diag, Option<usize>)| d.at_opt(load.and_then(|i| spec.loads.get(i)?.span.as_ref()));
    (answer.holds, Diags(answer.said.into_iter().map(placed).collect()))
}

/// All solids that there can be, and what is wrong with the others or keeps somebody from making them.
pub fn made(specs: &[SolidSpec], project: &Project) -> (Vec<Made>, Diags) {
    let kept = Kept::made_by(project.build_dir(), "strength", SOLIDS);
    let one = |spec: &SolidSpec| {
        let solid = nihilo_solid::build(spec)?;
        let mut found = nihilo_solid::judge(spec, &solid)?;
        // A load that cannot be answered leaves the solid what it is.
        let (holds, weak) = strength(spec, &solid, &kept);
        found.extend(weak);
        let hangs = found.0.iter().find_map(|d| Some((d.data.get("supports_mm2")?.as_f64()?, d.subject.first()?.clone())));
        Ok::<_, Diag>((Made { spec: spec.clone(), solid, holds, hangs }, found))
    };
    let all: Vec<_> = std::thread::scope(|s| {
        let running: Vec<_> = specs.iter().map(|spec| s.spawn(|| one(spec))).collect();
        running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    let mut diags = Diags::default();
    let mut out = Vec::new();
    for one in all {
        match one {
            Ok((made, found)) => {
                out.push(made);
                diags.extend(found);
            }
            Err(d) => diags.push(d),
        }
    }
    hanging(&out, &mut diags);
    (out, diags)
}

/// Many that need supports are one line with the worst of them: `nihilo solids` has the others.
fn hanging(all: &[Made], diags: &mut Diags) {
    let mut most: Vec<(&str, f64)> = all.iter().filter_map(|m| Some((m.spec.name.as_str(), m.hangs.as_ref()?.0))).collect();
    if most.len() <= HANGING {
        return;
    }
    most.sort_by(|a, b| b.1.total_cmp(&a.1));
    let named: Vec<String> = most[..HANGING].iter().map(|(name, mm2)| format!("{name} below {mm2:.0} mm2")).collect();
    let text = format!("{} solids need supports, most of all {}", most.len(), named.join(", "));
    let first = diags.0.iter().position(|d| d.data.get("supports_mm2").is_some());
    diags.0.retain(|d| d.data.get("supports_mm2").is_none());
    let mut one = Diag::note("M006", text)
        .help("z is up in the printer: turn a solid, or let what hangs over rise by 45 degrees; `nihilo solids` says of each how much hangs over, and where")
        .data(json!({ "solids": most.iter().map(|(name, mm2)| json!({ "name": name, "supports_mm2": mm2 })).collect::<Vec<_>>() }));
    one.subject = most.iter().map(|x| x.0.to_string()).collect();
    diags.0.insert(first.unwrap_or(0).min(diags.0.len()), one);
}

fn grams(a: &Assembled) -> String {
    a.mass.as_ref().map_or("of unknown mass".into(), |m| format!("{:.1} g", m.kg * 1000.0))
}

/// A line for each, and its steps.
pub fn steps(all: &[Assembled]) -> String {
    let mut out = String::new();
    for a in all {
        let _ = writeln!(out, "  {}  {}, put together in {} steps:", a.name, grams(a), a.steps.len());
        for (i, s) in a.steps.iter().enumerate() {
            let _ = writeln!(out, "    {}. {}", i + 1, s.text);
        }
    }
    out
}

pub fn assembled_numbers(all: &[Assembled]) -> Value {
    let list = |l: &[(String, usize)]| l.iter().map(|(name, count)| json!({ "name": name, "count": count })).collect::<Vec<_>>();
    all.iter()
        .map(|a| {
            json!({
                "name": a.name, "kg": a.mass.map(|m| m.kg), "centre_mm": a.mass.map(|m| m.centre_mm),
                "inertia_kgm2": a.mass.map(|m| m.inertia), "made": list(&a.made), "bought": list(&a.bought),
                "steps": a.steps.iter().map(|s| json!({ "name": s.name, "text": s.text })).collect::<Vec<_>>(),
            })
        })
        .collect()
}

/// For whoever puts it together: what to have at hand, and the steps.
pub fn sheet(a: &Assembled, drawn: &Drawn) -> String {
    let mut out = format!("# {}\n\n{} together. Directions are the axes of the assembly.\n", a.name, grams(a));
    for (title, list) in [("Made", &a.made), ("Bought", &a.bought)] {
        if !list.is_empty() {
            let _ = write!(out, "\n## {title}\n\n| pieces | what |\n| ---: | --- |\n");
            for (name, count) in list {
                let _ = writeln!(out, "| {count} | {name} |");
            }
        }
    }
    out.push_str("\n## Steps\n\n");
    out + &drawn.list(a)
}

/// Its files by name; what is bought has none. What came from a file goes out as it came in.
pub fn files(m: &Made) -> Result<Vec<(String, Vec<u8>)>, Diags> {
    if m.spec.stock.is_some() {
        return Ok(Vec::new());
    }
    let name = &m.solid.name;
    let mut out = Vec::new();
    if m.solid.is_exact() {
        let step = m.spec.drawn().map_or_else(|| m.solid.step().map(String::into_bytes), |d| Ok(d.data.clone()))?;
        out.push((format!("{name}.step"), step));
    }
    // Whoever prints an STL takes its numbers for millimetres.
    let stl = match m.spec.drawn() {
        Some(d) if d.unit_mm == Some(1.0) => d.data.clone(),
        _ => m.solid.mesh(ERROR_MM)?.stl(name),
    };
    out.push((format!("{name}.stl"), stl));
    Ok(out)
}

/// For the bill: how many of each there are in what is put together, and one of each that nobody puts anywhere.
pub fn bodies(all: &[Made], together: &[Assembled]) -> Vec<OwnSolid> {
    let whole = together.iter().filter(|a| !together.iter().any(|b| b.within.contains(&a.name)));
    let lists: Vec<&Assembled> = whole.collect();
    let one = |m: &Made| {
        let (list, name): (fn(&Assembled) -> &nihilo_solid::List, &str) = match &m.spec.stock {
            Some(stock) => (|a| &a.bought, &stock.what),
            None => (|a| &a.made, &m.spec.name),
        };
        let count: usize = lists.iter().flat_map(|a| list(a)).filter(|x| x.0 == name).map(|x| x.1).sum();
        OwnSolid {
            name: m.spec.name.clone(),
            how: how(m),
            count: count.max(1) as u32,
            cm3: m.solid.volume() / 1000.0,
            material: m.spec.material.clone(),
            printed: m.spec.made == Way::Printed && m.spec.stock.is_none(),
            bought: m.spec.stock.is_some(),
            exact: m.solid.is_exact(),
        }
    };
    // What an assembly turns in is no solid, and has to be bought all the same.
    let mut screws: BTreeMap<&str, usize> = BTreeMap::new();
    let drawn = |what: &str| all.iter().any(|m| m.spec.stock.as_ref().is_some_and(|s| s.what == what));
    lists.iter().flat_map(|a| &a.bought).filter(|x| !drawn(&x.0)).for_each(|(what, n)| *screws.entry(what).or_default() += n);
    let screw = |(what, n): (&str, usize)| OwnSolid {
        name: what.into(),
        how: "bought".into(),
        count: n as u32,
        cm3: 0.0,
        material: String::new(),
        printed: false,
        bought: true,
        exact: false,
    };
    all.iter().map(one).chain(screws.into_iter().map(screw)).collect()
}

/// How many of each solid that is made go into one device.
pub fn counts(all: &[Made], together: &[Assembled]) -> BTreeMap<String, usize> {
    bodies(all, together).into_iter().filter(|b| !b.bought).map(|b| (b.name, b.count as usize)).collect()
}

/// The same in kg, as far as it is known: whole assemblies, and one of each solid that nobody puts anywhere.
pub fn weights(all: &[Made], together: &[Assembled]) -> Vec<(String, Option<f64>)> {
    let whole = together.iter().filter(|a| !together.iter().any(|b| b.within.contains(&a.name)));
    let used = |m: &Made| {
        let name = m.spec.stock.as_ref().map_or(&m.spec.name, |s| &s.what);
        together.iter().any(|a| a.made.iter().chain(&a.bought).any(|x| x.0 == *name))
    };
    let alone = all.iter().filter(|m| !used(m)).map(|m| (m.spec.name.clone(), mass(m).map(|x| x.kg)));
    whole.map(|a| (a.name.clone(), a.mass.map(|m| m.kg))).chain(alone).collect()
}

/// `printed, PLA`
pub fn how(m: &Made) -> String {
    if let Some(stock) = &m.spec.stock {
        return format!("bought: {}", stock.what);
    }
    let way = match m.spec.made {
        Way::Printed => "printed",
        Way::Milled => "milled",
        Way::Sheet => "cut from a sheet",
    };
    let from = m.spec.drawn().map_or(String::new(), |d| format!(", as in {}", d.file));
    if m.spec.material.is_empty() { format!("{way}{from}") } else { format!("{way}, {}{from}", m.spec.material) }
}

pub fn size(m: &Made) -> [f64; 3] {
    let (low, high) = m.solid.bounds().unwrap_or_default();
    [0, 1, 2].map(|i| ((high[i] - low[i]) * 1000.0).round() / 1000.0)
}

/// `towards -z`, or how far to each side if it is no axis: somebody has to see that a load was written the wrong way round.
fn towards(v: [f64; 3]) -> String {
    let long = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let main = (0..3).find(|i| v[*i].abs() > 0.95 * long);
    match main {
        Some(i) => format!("towards {}{}", if v[i] < 0.0 { "-" } else { "+" }, ["x", "y", "z"][i]),
        None => format!("towards {:+.2} {:+.2} {:+.2}", v[0] / long, v[1] / long, v[2] / long),
    }
}

/// `: 300 N towards -z`, and all that act with it.
fn pushes(spec: &SolidSpec, load: &str) -> String {
    let one = |l: &Load| match l.push {
        Push::Force(v) => format!("{} N {}", size_of(v), towards(v)),
        Push::Torque(v) => format!("{} Nm around {}", size_of(v), towards(v).trim_start_matches("towards ")),
    };
    let all: Vec<String> = spec.loads.iter().filter(|l| l.name == load).map(one).collect();
    if all.is_empty() { String::new() } else { format!(": {}", all.join(" and ")) }
}

fn size_of(v: [f64; 3]) -> f64 {
    let long = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    (long * 1000.0).round() / 1000.0
}

/// `screw M4 x 12`, but not a plug `with screws`: of a screw that holds something its size is said.
fn is_screw(what: &str) -> bool {
    let words: Vec<String> = what.split(|c: char| !c.is_alphanumeric() && c != '.').map(str::to_lowercase).collect();
    let screw = |i: usize| matches!(&*words[i], "screw" | "screws" | "bolt" | "bolts") && (i == 0 || words[i - 1] != "with");
    // Also `M4x12`.
    let size = |w: &String| w.strip_prefix('m').is_some_and(|n| n.starts_with(|c: char| c.is_ascii_digit()));
    (0..words.len()).any(screw) && words.iter().any(size)
}

/// Screws that are bought, or holes that are called after them, and no `assembly` that says what they go into: nobody could look
/// whether they fit. Without a design it is about a machine, which buys none.
pub fn loose_screws(specs: &[SolidSpec], together: &[AssemblySpec], d: Option<&Design>) -> Diags {
    let steps = || together.iter().flat_map(|a| &a.steps);
    let put = |s: &SolidSpec| steps().any(|x| matches!(x, Step::Put(p) if p.what == s.name));
    let mut bought: Vec<String> = Vec::new();
    let along = |d: &Design| -> Vec<String> {
        d.delivered_parts().flat_map(|(i, _)| d.def(i).accessories.iter().map(|a| a.brief.clone())).collect()
    };
    let parts = d.map(along).unwrap_or_default().into_iter();
    for what in parts.chain(specs.iter().filter_map(|s| s.stock.as_ref()).map(|s| s.what.clone())).filter(|w| is_screw(w)) {
        if !bought.contains(&what) {
            bought.push(what);
        }
    }
    // Where one goes is said, so somebody has thought of the others.
    if steps().any(|s| matches!(s, Step::Screws(_))) {
        bought.clear();
    }
    let mut out = Diags::default();
    for s in specs.iter().filter(|s| s.stock.is_none() && !put(s)) {
        // Those of a motor are its own, and `hold .. with` has said what is in them.
        let called =
            |n: &str| ["screw", "bolt"].iter().any(|w| n.starts_with(w)) && !n.contains('.') && s.screwed.iter().all(|x| x.on != n);
        let hole = s.features.iter().find(|f| matches!(f.work, Work::Cut { .. }) && called(&f.name));
        if hole.is_none() && bought.is_empty() {
            continue;
        }
        let which = if bought.is_empty() { "its screws".into() } else { format!("\"{}\"", bought.join("\", \"")) };
        let holes = hole.map_or(String::new(), |h| format!(" in {}", h.name));
        let text = format!("nobody has looked whether {which} fit{holes}: no `assembly` says what {} is screwed to", s.name);
        let help = format!(
            "write `assembly NAME {{ put WHAT; put {}; screws a \"M4\" 12mm in {}.{} }}`; what is bought and meets it is a `solid` with `bought`",
            s.name,
            s.name,
            hole.map_or("HOLE", |h| &h.name)
        );
        let mut d = Diag::warning("M015", text).about(&*s.name).help(help);
        d.span = hole.or(s.features.first()).and_then(|f| f.span.clone());
        out.push(d);
    }
    out
}

/// Which solids nobody has put anywhere, so that nobody could look, and which assemblies wait for the board.
pub fn not_looked_at(all: &[Made], specs: &[AssemblySpec], together: &[Assembled]) -> String {
    let put = |name: &str| specs.iter().flat_map(|a| &a.steps).any(|s| matches!(s, Step::Put(p) if p.what == name));
    let alone: Vec<&str> = all.iter().map(|m| m.spec.name.as_str()).filter(|n| !put(n)).collect();
    let mut out = String::new();
    if !alone.is_empty() {
        let _ = writeln!(
            out,
            "  not looked at: whether {} goes through a board, the case or another solid; `put` it into an `assembly`, beside the device",
            alone.join(", ")
        );
    }
    let waiting: Vec<&str> = pieces::waiting(specs).into_iter().filter(|n| !together.iter().any(|a| a.name == *n)).collect();
    if !waiting.is_empty() {
        let _ = writeln!(
            out,
            "  {}: with the device in it, so only `solids` and `fab` go through it, once every part has its place",
            waiting.join(", ")
        );
    }
    out
}

/// A line for each: `Bracket  60 x 40 x 60 mm, 34.10 cm3, 92.1 g, milled, 6061`
/// `hangs`: also how much of each needs supports. `check` has one line for that in its findings.
pub fn list(all: &[Made], hangs: bool) -> String {
    let mut out = String::new();
    for m in all {
        let [x, y, z] = size(m);
        let _ = write!(out, "  {}  {x} x {y} x {z} mm, {:.2} cm3", m.solid.name, m.solid.volume() / 1000.0);
        if let Some(mass) = mass(m) {
            let _ = write!(out, ", {:.1} g", mass.kg * 1000.0);
        }
        let _ = writeln!(out, ", {}", how(m));
        if let Some(b) = blank(m) {
            let [w, h] = b.size_mm;
            let bends = if b.bends == 1 { "1 bend".into() } else { format!("{} bends", b.bends) };
            let _ = writeln!(out, "    from a sheet of about {w:.1} x {h:.1} x {} mm, {bends}", b.thick_mm);
        }
        if let Some((mm2, at)) = m.hangs.as_ref().filter(|_| hangs) {
            let _ = writeln!(out, "    needs supports below {mm2:.0} mm2, most of it at {at}");
        }
        for h in &m.holds {
            let _ = writeln!(out, "    holds {:.1} times the load {}{}", h.safety, h.load, pushes(&m.spec, &h.load));
            let [x, y, z] = h.gives_at_mm;
            let _ = writeln!(out, "      it gives way most at {x:.1} {y:.1} {z:.1}: by {:.3} mm {}", h.moves_mm(), towards(h.gives_mm));
            for s in &h.screws {
                let _ = writeln!(
                    out,
                    "      its screws {} hold {:.1} times that: {:.0} N along one and {:.0} N across one",
                    s.on, s.safety, s.along_n, s.across_n
                );
            }
        }
    }
    out
}

fn blank(m: &Made) -> Option<nihilo_solid::Blank> {
    if m.spec.made == Way::Sheet { nihilo_solid::blank(&m.spec) } else { None }
}

/// What is bought is taken as equally heavy throughout.
pub fn mass(m: &Made) -> Option<Mass> {
    mass_of(&m.spec, &m.solid)
}

pub fn mass_of(spec: &SolidSpec, solid: &Solid) -> Option<Mass> {
    let density = match &spec.stock {
        Some(stock) => Some(stock.kg / (solid.volume() * 1e-6)),
        None => Material::named(&spec.material).map(|of| of.density),
    };
    density.map(|d| solid.mass(d))
}

pub fn numbers(all: &[Made]) -> Value {
    let one = |m: &Made| {
        let mass = mass(m);
        json!({
            "name": m.solid.name, "size_mm": size(m), "volume_mm3": m.solid.volume(), "area_mm2": m.solid.area(),
            "centre_mm": m.solid.centre(), "material": m.spec.material, "made": m.spec.made, "stock": m.spec.stock,
            "kg": mass.map(|x| x.kg), "inertia_kgm2": mass.map(|x| x.inertia), "bought": m.spec.bought,
            "supports_mm2": m.hangs.as_ref().map(|h| h.0),
            "blank": blank(m).map(|b| json!({ "size_mm": b.size_mm, "thick_mm": b.thick_mm, "bends": b.bends })),
            "loads": m.holds.iter().map(|h| json!({
                "name": h.load, "safety": h.safety, "stress_mpa": h.stress_mpa, "at_mm": h.at_mm,
                "between_layers": h.between_layers, "moves_mm": h.moves_mm(), "gives_at_mm": h.gives_at_mm, "gives_mm": h.gives_mm, "unsettled": h.unsettled,
                "screws": h.screws.iter().map(|s| json!({
                    "on": s.on, "safety": s.safety, "along_n": s.along_n, "across_n": s.across_n,
                    "weakest": format!("{:?}", s.weakest).to_lowercase(),
                })).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "strength_from": Material::named(&m.spec.material).map(|of| of.source),
        })
    };
    all.iter().map(one).collect()
}

/// Below this the material of a disc is asked for too much, and below 1 it gives way.
const SAFE: f64 = 2.0;

/// Of its torque, where a gear tells how much it loses.
const PARTS: [f64; 4] = [1.0, 0.5, 0.25, 0.125];

/// What the gears of the source do: lines, numbers, and what is wrong.
pub fn gears(gears: &[Cycloid], solids: &[SolidSpec]) -> (String, Value, Diags) {
    let (mut text, mut all, mut diags) = (String::new(), Vec::new(), Diags::default());
    for g in gears {
        let [least, most] = gear::backlash_deg(g, g.play_mm);
        let _ = write!(text, "  {}  {}:1, backlash {least:.2} to {most:.2} deg", g.name, g.lobes);
        let disc = solids.iter().find(|s| s.geared.iter().any(|x| x.gear == g.name && x.part == GearPart::Disc));
        let material = disc.and_then(|s| Material::named(&s.material));
        let soft = material.filter(Material::is_soft);
        if let Some(m) = soft {
            let what = format!(
                "the discs of {} are of {}, which gives way like rubber: the rollers sink into it, and nothing is computed",
                g.name, m.name
            );
            diags.push(
                Diag::error("M005", what).about(&g.name).at_opt(g.span.as_ref()).help("make them of something stiff, PA12 or a metal"),
            );
        }
        let material = if soft.is_some() { None } else { material };
        let load = g.torque_nm.zip(material).map(|(torque, m)| (torque, m, gear::load(g, &m, torque)));
        if let Some((torque, m, l)) = &load {
            let _ = write!(text, ", {torque} Nm turn it by {:.2} deg more, {} holds {:.1} times that", l.twist_deg, m.name, l.safety);
            if let Some(d) = weak(g, *torque, m, l) {
                diags.push(d);
            }
        }
        let load = load.map(|(_, _, l)| l);
        let mut works = Vec::new();
        if let Some((torque, m)) = g.torque_nm.zip(material).filter(|_| g.friction.is_some()) {
            for part in PARTS {
                works.extend(gear::load(g, &m, torque * part).efficiency.map(|e| (torque * part, e)));
            }
            let told: Vec<String> = works.iter().map(|(t, e)| format!("{:.0} % at {t} Nm", e * 100.0)).collect();
            let _ = write!(text, "\n    of the work at the crank comes out {}", told.join(", "));
        }
        if let Some((turns, torque)) = load.and_then(|l| l.turns).zip(g.torque_nm) {
            let _ = write!(text, "\n    its bearings last {:.1} million turns of the output at {torque} Nm", turns / 1e6);
        }
        text.push('\n');
        all.push(json!({
            "name": g.name, "ratio": g.lobes, "backlash_deg": [least, most], "torque_nm": g.torque_nm,
            "disc": material.map(|m| m.name), "strength_from": material.map(|m| m.source),
            "load": load.map(|l| json!({
                "roller_n": l.roller_n, "pin_n": l.pin_n, "bearing_n": l.bearing_n, "pressure_mpa": l.pressure_mpa,
                "safety": l.safety, "twist_deg": l.twist_deg, "efficiency": l.efficiency, "bearing_turns": l.turns,
            })),
            "efficiency_at": works.iter().map(|(t, e)| json!({ "torque_nm": t, "efficiency": e })).collect::<Vec<_>>(),
            "drag_nm": g.drag_nm,
        }));
    }
    (text, all.into(), diags)
}

fn weak(g: &Cycloid, torque: f64, m: &Material, l: &gear::Load) -> Option<Diag> {
    if l.safety >= SAFE {
        return None;
    }
    let what = format!(
        "the discs of {} are pressed with {:.0} MPa at {torque} Nm, and {} holds only {:.1} times that torque",
        g.name, l.pressure_mpa, m.name, l.safety
    );
    let d = if l.safety < 1.0 { Diag::error("M005", what) } else { Diag::warning("M005", what) };
    Some(d.about(&g.name).at_opt(g.span.as_ref()).help(
        "thicker discs, a wider ring, less `play` so that more rollers carry, or a stronger material; twice the torque is what it should hold",
    ))
}

/// `build/solids`, empty at first: what the source no longer has must not lie there as if it had.
struct Written {
    dir: PathBuf,
    names: Vec<String>,
}

impl Written {
    fn new(build: &Path) -> Result<Written, Diag> {
        let out = Written { dir: build.join("solids"), names: Vec::new() };
        if out.dir.exists() {
            std::fs::remove_dir_all(&out.dir).map_err(|e| out.failed(&e))?;
        }
        std::fs::create_dir_all(&out.dir).map_err(|e| out.failed(&e))?;
        Ok(out)
    }

    fn failed(&self, e: &std::io::Error) -> Diag {
        Diag::error("T001", format!("cannot write {}: {e}", self.dir.display()))
    }

    fn put(&mut self, name: &str, bytes: Vec<u8>) -> Result<(), Diag> {
        let path = self.dir.join(name);
        path.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(|e| self.failed(&e))?;
        nihilo_lang::replace_file(&path, bytes).map_err(|e| self.failed(&e))?;
        self.names.push(format!("build/solids/{name}"));
        Ok(())
    }
}

/// A line for each file, and one for all pictures of steps.
fn wrote(names: &[String]) -> String {
    let (pictures, others): (Vec<_>, Vec<_>) = names.iter().partition(|n| n.starts_with("build/solids/steps/"));
    let mut out: String = others.iter().map(|name| format!("wrote {name}\n")).collect();
    if !pictures.is_empty() {
        let _ = writeln!(out, "wrote {} pictures of steps below build/solids/steps", pictures.len());
    }
    out
}

/// The links of a machine, each solid by itself and all at their places.
fn of_machine(project: &MachineProject, bed: Bed, words: Option<&Words>) -> Done {
    let c = compile_machine(project);
    let mut diags = c.diags;
    // What is wrong with the devices is for `check` to say, but without them there is no machine.
    let broken = c.devices.iter().filter(|u| u.compiled.design.is_none());
    broken.for_each(|u| {
        diags.push(Diag::error("E010", format!("{} has errors", u.place)).help(format!("`nihilo -C {} check` tells them", u.place)))
    });
    let english = Words::english();
    let of = |m: &nihilo_ir::machine::Machine| {
        // Where the sockets of a board are nobody knows before it is laid out: `fab` has its picture.
        let pages = [labels::files(m, &english, words), wiring::files(m, &[], &english, words), record::files(m, &english, words)];
        pages.into_iter().flatten().collect::<Vec<_>>()
    };
    let labels = c.machine.as_ref().map(of).unwrap_or_default();
    let list = || ("words.csv".to_string(), words.unwrap_or(&english).csv().into_bytes());
    let Some(bodies) = &c.bodies else {
        let mut text = String::new();
        let mut result = Value::Null;
        if !diags.has_errors() {
            text += "nothing says what the links are made of; `nihilo explain language` shows how: `use` a package with solids, and `body` in a link\n";
        }
        if !labels.is_empty() {
            let mut out = Written::new(&project.root.join("build"))?;
            labels.into_iter().chain([list()]).try_for_each(|(name, bytes)| out.put(&name, bytes))?;
            diags.extend(words.map(Words::missing).unwrap_or_default());
            text += &wrote(&out.names);
            result = json!({ "files": out.names });
        }
        return Ok(Outcome { diags, sources: c.sources, text, result, ..Outcome::default() });
    };
    let (frame, wrong) = frame::made(bodies, c.machine.as_ref());
    diags.extend(wrong);
    let mut out = Written::new(&project.root.join("build"))?;
    for m in &frame.solids {
        files(m)?.into_iter().try_for_each(|(name, bytes)| out.put(&name, bytes))?;
    }
    let order = c.machine.as_ref().map_or_else(|| frame.together.iter().collect(), |m| frame.order(m));
    let beside = c.machine.as_ref().map(|m| frame.beside(m)).unwrap_or_default();
    let drawn = Drawn::new(&[&order[..], &beside].concat());
    for a in &frame.together {
        out.put(&format!("{}.md", a.name), sheet(a, &drawn).into_bytes())?;
    }
    let prints = prints::all(&frame.solids, &c.machine.as_ref().map(|m| frame.counts(m)).unwrap_or_default())?;
    prints::files(&prints, bed)?.into_iter().try_for_each(|(name, bytes)| out.put(&name, bytes))?;
    let mut text = frame::told(bodies, &frame, true) + &prints::told(&prints);
    if let Some(m) = &c.machine {
        diags.extend(frame.compared(m));
        for (name, bytes) in bones::files(&frame, m)? {
            out.put(&name, bytes)?;
        }
        for (a, behind) in frame.openings(m).iter().filter(|(_, b)| !b.cut.triangles.is_empty()) {
            out.put(&openings::file(a), behind.cut.stl(&a.name))?;
        }
        let (found, skipped) = crate::hits::ranges(m, Some(bodies));
        diags.extend(found);
        text += &skipped;
        if let Some(step) = frame.step(m)? {
            out.put("machine.step", step.into_bytes())?;
        }
        if m.links.iter().any(|l| l.body.is_some()) {
            out.put("machine.md", frame.sheet(m, &drawn).into_bytes())?;
        }
        if !order.is_empty() || !beside.is_empty() {
            let pages = steps::pages(&drawn, &m.name, &order, &beside, &english, words);
            pages.into_iter().try_for_each(|(name, bytes)| out.put(&name, bytes))?;
        }
        let told = !labels.is_empty();
        labels.into_iter().try_for_each(|(name, bytes)| out.put(&name, bytes))?;
        if told || !order.is_empty() || !beside.is_empty() {
            let (name, bytes) = list();
            out.put(&name, bytes)?;
            diags.extend(words.map(Words::missing).unwrap_or_default());
        }
    }
    text += &wrote(&out.names);
    let printed: Vec<Value> = prints.iter().map(prints::Print::numbers).collect();
    let result = json!({ "solids": numbers(&frame.solids), "prints": printed, "gears": frame.gears.1, "assemblies": assembled_numbers(&frame.together), "files": out.names });
    Ok(Outcome { diags, sources: c.sources, text, result, ..Outcome::default() })
}

impl Solids {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let bed = self.bed.unwrap_or(beds::USUAL);
        let words = self.words.as_ref().map(|w| Words::read(&ctx.dir, w)).transpose()?;
        let project = match Found::load(&ctx.dir)? {
            Found::Device(p) => *p,
            Found::Machine(m) => return of_machine(&m, bed, words.as_ref()),
        };
        let (compiled, _) = checked(&project);
        let mut diags = compiled.diags;
        // What is wrong with the device is for `check` to say.
        diags.0.retain(Diag::is_error);
        let (all, unmade) = made(&compiled.solids, &project);
        diags.extend(unmade);
        diags.extend(loose_screws(&compiled.solids, &compiled.assemblies, compiled.design.as_ref()));
        let mut out = Written::new(&project.build_dir())?;
        for m in &all {
            files(m)?.into_iter().try_for_each(|(name, bytes)| out.put(&name, bytes))?;
        }
        let (gears, gear_numbers, weak) = gears(&compiled.gears, &compiled.solids);
        diags.extend(weak);
        let (mut together, wrong) = pieces::assembled(&compiled.assemblies, &all, compiled.design.as_ref(), None);
        diags.extend(wrong);
        let mut reach = Vec::new();
        let mut guessed = None;
        let mut cuts: Vec<(String, Mesh)> = Vec::new();
        if let Some(d) = compiled.design.as_ref().filter(|_| pieces::has_device(&compiled.assemblies) && !diags.has_errors()) {
            // As `fab` lays it out unless it is told otherwise.
            let shown = currents_of(&project);
            guessed = unplayed(&project, d);
            match laid_out(
                &project,
                d,
                &shown.unwrap_or_default(),
                &LayoutOptions::default(),
                &crate::stages::Taken::default(),
                &mut ctx.watch(),
            ) {
                Ok(layout) => {
                    let enclosure = pieces::enclosure(d, &layout, &mut diags);
                    let there = pieces::Placed { design: d, layout: &layout, enclosure: enclosure.as_ref() };
                    reach = there.reach();
                    let said = Diags(diags.0.clone());
                    together = pieces::finished(&compiled.assemblies, &all, there, &said, &mut diags);
                    cuts = pieces::openings_of(&together, &there).into_iter().map(|(a, b)| (openings::file(a), b.cut)).collect();
                }
                Err(e) => diags.extend(e),
            }
        }
        let order: Vec<&Assembled> = together.iter().collect();
        let drawn = Drawn::new(&order);
        for a in &together {
            out.put(&format!("{}.md", a.name), sheet(a, &drawn).into_bytes())?;
        }
        let title = compiled.design.as_ref().map_or("it", |d| &d.name);
        steps::files(&drawn, title, &order, words.as_ref()).into_iter().try_for_each(|(name, bytes)| out.put(&name, bytes))?;
        diags.extend(words.as_ref().map(Words::missing).unwrap_or_default());
        let prints = prints::all(&all, &counts(&all, &together))?;
        prints::files(&prints, bed)?.into_iter().try_for_each(|(name, bytes)| out.put(&name, bytes))?;
        for (name, cut) in cuts.iter().filter(|c| !c.1.triangles.is_empty()) {
            out.put(name, cut.stl(name))?;
        }
        let written = out.names;
        let mut text =
            list(&all, true) + &prints::told(&prints) + &not_looked_at(&all, &compiled.assemblies, &together) + &gears + &steps(&together);
        for (piece, [x, y, z]) in &reach {
            let to = |r: &[f64; 2]| format!("{} to {}", r[0], r[1]);
            let _ = writeln!(text, "  {piece} of the device: x {}, y {}, z {} mm", to(x), to(y), to(z));
        }
        if let Some(why) = guessed {
            let _ = writeln!(text, "  {why}: with the currents that the runs show, `nihilo fab` may place parts otherwise");
        }
        if compiled.solids.is_empty() && !diags.has_errors() {
            text = "the source has no `solid`; `nihilo explain language` says how to write one\n".into();
        }
        text += &wrote(&written);
        Ok(Outcome {
            diags,
            sources: compiled.sources,
            text,
            result: json!({ "solids": numbers(&all), "prints": prints.iter().map(prints::Print::numbers).collect::<Vec<_>>(), "gears": gear_numbers, "assemblies": assembled_numbers(&together), "files": written,
                "device_mm": reach.iter().map(|(p, r)| (p.to_string(), json!(r))).collect::<serde_json::Map<_, _>>() }),
            ..Outcome::default()
        })
    }
}
