//! What the thing weighs that somebody gets. Few datasheets tell the mass of a part, so it is known only between two bounds.

use crate::pieces::Placed;
use crate::solids;
use nihilo_ir::assembly::{AssemblySpec, Step};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Copper, Diag, PartClass, PartId, Plastic, Unit, format_si};
use nihilo_mech::Solid;
use nihilo_solid::Assembled;

/// Laminate and copper, g/mm3. That of the laminate is an estimate: makers of FR-4 give 1.8 to 1.9 g/cm3.
const LAMINATE: f64 = 1.85e-3;
const COPPER: f64 = 8.96e-3;
/// Of sintered neodymium, 7.4 to 7.6 g/cm3, and of steel.
const MAGNET: f64 = 7.5e-3;
const STEEL: f64 = 7.85e-3;
/// Of rubber and soft polyurethane. An estimate.
const RUBBER: f64 = 1.2e-3;
/// An estimate: no part fills the box around it with anything heavier. Ferrite and barium titanate have 5 to 6 g/cm3.
const DENSEST: f64 = 6e-3;
/// How many are named that weigh most.
const NAMED: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Weight {
    /// Of what is known, and with parts as heavy as they can be.
    pub grams: [f64; 2],
    /// Parts of which no document gives the mass, those that may weigh most first.
    guessed: Vec<String>,
    /// Of these not even an upper bound is known.
    unknown: Vec<String>,
}

/// Which pieces of the device the assemblies put together; without one it is all of them.
fn delivered(specs: &[AssemblySpec], piece: &str) -> bool {
    let puts = specs.iter().flat_map(|a| &a.steps).filter_map(|s| if let Step::Put(p) = s { Some(p) } else { None });
    let mut pieces = puts.filter(|p| p.device).map(|p| p.what.split_once('.').map(|x| x.1)).peekable();
    pieces.peek().is_none() || pieces.any(|p| p.is_none_or(|p| p == piece))
}

pub fn weight(there: &Placed, specs: &[AssemblySpec], all: &[solids::Made], together: &[Assembled]) -> Weight {
    let d = there.design;
    let mut out = Weight { grams: [0.0; 2], guessed: Vec::new(), unknown: Vec::new() };
    let mut sure = 0.0;

    let plate = crate::view::board(d, there.layout).volume();
    let copper_mm = (0..d.board.layers).map(|l| d.board.copper_um_of(Copper(l)) / 1000.0).sum::<f64>();
    sure += plate * LAMINATE;
    // No layer has more copper than one that is covered with it.
    let mut unsure = plate / d.board.thickness_mm * copper_mm * COPPER;

    let mut guessed: Vec<(f64, PartId)> = Vec::new();
    for (id, _) in d.delivered_parts() {
        // What is not on the board has no footprint.
        let (w, h, z) = if d.def(id).on_board() { d.body(id) } else { &d.def(id).body }.size_mm;
        match d.def(id).mass_g {
            Some(grams) => sure += grams,
            None if w * h * z > 0.0 => guessed.push((w * h * z * DENSEST, id)),
            // Copper of the board.
            None if d.def(id).class == PartClass::TestPoint => {}
            None => out.unknown.push(d.parts[id].path.clone()),
        }
    }
    for body in &d.board.bodies {
        match body.mass_g {
            Some(grams) => sure += grams,
            None => out.unknown.push(body.name.clone()),
        }
    }
    unsure += guessed.iter().map(|g| g.0).sum::<f64>();
    guessed.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    out.guessed = guessed.iter().map(|g| d.parts[g.1].path.clone()).collect();

    if let (Some(e), Some(spec)) = (there.enclosure, &d.enclosure) {
        let density = Plastic::named(&spec.material).map_or(0.0, |p| p.density * 1e-3);
        let of = |name: &str, volume: f64| if delivered(specs, name) { volume * density } else { 0.0 };
        let sum = |s: &[Solid]| s.iter().map(Solid::volume).sum::<f64>();
        sure += of("base", e.base.volume()) + of("lid", e.lid.volume()) + of("doors", sum(&e.doors)) + of("buttons", sum(&e.plungers));
        sure += of("stand", e.stand.as_ref().map_or(0.0, Solid::volume));
        if delivered(specs, "base") {
            sure += spec.magnets.iter().map(|m| std::f64::consts::FRAC_PI_4 * m.across_mm.powi_(2) * m.thick_mm * MAGNET).sum::<f64>();
            unsure += spec.feet.map_or(0.0, |f| std::f64::consts::PI * f.across_mm.powi_(2) * f.thick_mm * RUBBER);
        }
        if delivered(specs, "lid") {
            // The head of a pan head screw fits into a cylinder twice as wide as the thread and as high as it.
            let screw = |thread: f64, long: f64| std::f64::consts::FRAC_PI_4 * thread.powi_(2) * (long + 4.0 * thread) * STEEL;
            unsure += d.board.holes.len() as f64 * screw(e.screws.thread_mm, e.screws.length_mm);
            unsure += e.door_screws.as_ref().map_or(0.0, |s| 2.0 * e.doors.len() as f64 * screw(s.thread_mm, s.length_mm));
        }
    }

    // As with the size, the last assembly with the device in it is what is delivered.
    match together.iter().rev().find_map(Assembled::beside_device) {
        Some(beside) => {
            for (name, kg) in beside {
                match kg {
                    Some(kg) => sure += kg * 1000.0,
                    None => out.unknown.push(name.into()),
                }
            }
        }
        None => {
            for (name, kg) in solids::weights(all, together) {
                match kg {
                    Some(kg) => sure += kg * 1000.0,
                    None => out.unknown.push(name),
                }
            }
        }
    }
    out.grams = [sure, sure + unsure];
    out
}

impl Weight {
    /// `41 to 63 g`
    pub fn shown(&self) -> String {
        let [least, most] = self.grams;
        // Rounded away from what is between them.
        let mut text = if self.unknown.is_empty() {
            format!("{:.0} to {:.0} g", least.floor(), most.ceil())
        } else {
            format!("{:.0} g or more", least.floor())
        };
        if !self.unknown.is_empty() {
            text += &format!(", not counting {}", first(&self.unknown));
        }
        text
    }

    pub fn against(&self, limit_g: Option<f64>) -> Option<Diag> {
        let limit = limit_g?;
        let allowed = format_si(limit, Unit::Gram);
        let [least, most] = self.grams;
        if least > limit {
            let text = format!("the device weighs {least:.1} g or more, the limit is {allowed}");
            return Some(Diag::error("C066", text).help("make walls and solids thinner or of something lighter, or the board smaller"));
        }
        if !self.unknown.is_empty() {
            let text = format!("nobody says what {} weighs, so the limit of {allowed} is not shown to hold", first(&self.unknown));
            return Some(
                Diag::warning("C066", text)
                    .help("`mass 17.5g` in the package of a part, `weighs 47g` behind a `body`, `material` in a solid"),
            );
        }
        (most > limit).then(|| {
            let text = format!("the device weighs between {least:.1} and {most:.1} g, the limit is {allowed}");
            let help = format!("write `mass 17.5g` into the package of what may weigh most: {}", first(&self.guessed));
            Diag::warning("C066", text).help(help)
        })
    }
}

/// `a, b, c and 4 more`
fn first(names: &[String]) -> String {
    let more = names.len().saturating_sub(NAMED);
    let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
    names[..names.len() - more].join(", ") + &rest
}
