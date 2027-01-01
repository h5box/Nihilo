//! Base, lid and plungers around a board; see "Enclosure" in docs/FAB.md.
//!
//! To close it, lay the lid on its face, drop the plungers into their holes, the
//! board onto the posts and the base onto the board, and drive in the screws.

use nihilo_ir::math::Exact as _;
mod buttons;
mod doors;
mod ears;
mod marks;
mod openings;
mod plugs;
mod screws;
mod stand;

use crate::Solid;
use crate::device::{self, Block, Item, away, meets, show, spot, tenth};
use crate::half::Half;
use crate::print::{self, Bed, WALL_MM};
use nihilo_geom::Point;
use nihilo_geom::exact::{self, Area, circle, rounded_rect};
use nihilo_geom::plunger;
use nihilo_ir::{BoardHole, Design, Diag, Diags, EnclosureSpec, Layout, PartId};
use screws::Well;

#[derive(Clone, Debug)]
pub struct Enclosure {
    pub base: Solid,
    pub lid: Solid,
    /// `button-<refdes>`, one for every button below the lid. That of the second button of
    /// a part is `button-<refdes>-2`.
    pub plungers: Vec<Solid>,
    pub screws: Screws,
    /// `base-door`, `lid-door-2`: the number is that of the door in the source.
    pub doors: Vec<Solid>,
    pub door_screws: Option<Screws>,
    /// `stand`: what a case that stands on one of its sides stands in.
    pub stand: Option<Solid>,
    /// It can be made so, but somebody may want it otherwise.
    pub notes: Diags,
}

impl Enclosure {
    /// Everything that is printed.
    pub fn printed(&self) -> impl Iterator<Item = &Solid> {
        [&self.base, &self.lid].into_iter().chain(&self.plungers).chain(&self.doors).chain(&self.stand)
    }
}

/// What to buy to close it: screws with a flat round head (ISO 7380), whose length
/// is counted without the head.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screws {
    pub count: u32,
    /// 2.5 for M2.5.
    pub thread_mm: f64,
    pub length_mm: f64,
}

/// Least air between the case and everything it must not touch.
pub const AIR_MM: f64 = 0.2;

/// What a [`Trouble`] is about, for whoever has checked some of it already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Parts or leads reach too far down.
    Below,
    /// Too few screws.
    Screws,
    /// A part reaches through a wall.
    StandsOut(PartId),
    Other,
}

/// Why no enclosure can be made: the message and the help.
#[derive(Clone, Debug)]
pub struct Trouble {
    pub reason: Reason,
    pub message: String,
    pub help: String,
}

/// What is wrong with the enclosure wherever the parts are going to lie.
pub fn troubles(d: &Design) -> Vec<Trouble> {
    let Some(spec) = &d.enclosure else { return Vec::new() };
    let mut out = wrong_sizes(d, spec);
    if out.is_empty()
        && let Err((message, help)) = screws::choose(d, spec, |_| true)
    {
        out.push(Trouble { reason: Reason::Other, message, help });
    }
    out
}

/// None when the source asks for none.
pub fn enclosure(d: &Design, l: &Layout) -> Result<Option<Enclosure>, Diags> {
    let Some(spec) = &d.enclosure else { return Ok(None) };
    let mut case = Case::new(d, l, spec)?;
    let screws = case.screws();
    case.plugs();
    let holes = case.openings();
    let plungers = case.plungers(&holes);
    let ears = case.ears();
    case.break_edges(&ears);
    let (doors, door_screws) = case.doors();
    case.marks();
    case.feet();
    let stand = case.stand();
    if !case.found.has_errors() {
        case.inspect(&plungers);
    }
    let notes = case.muffled(&holes);
    let plungers = plungers.into_iter().map(|p| p.solid).collect();
    match screws {
        Some(screws) if !case.found.has_errors() => {
            Ok(Some(Enclosure { base: case.base.solid, lid: case.lid.solid, plungers, screws, doors, door_screws, stand, notes }))
        }
        _ => Err(case.found),
    }
}

/// Walls, air and screws that cannot be, whatever stands where.
fn wrong_sizes(d: &Design, s: &EnclosureSpec) -> Vec<Trouble> {
    let (b, stack) = (&d.board, d.stack());
    let mut out: Vec<Trouble> = Vec::new();
    let mut need = |ok: bool, reason: Reason, message: String, word: &str, value: f64| {
        if !ok {
            out.push(Trouble { reason, message, help: format!("write `{word} {}mm` in `enclosure`", tenth(value)) });
        }
    };
    let other = Reason::Other;
    if let Some(e) = &s.ears {
        let small = format!("a hole of {} mm in the ears is too small for a screw", e.hole_mm);
        need(e.hole_mm >= 2.0, other, small, "ears", 3.4);
        let large = format!("a hole of {} mm in the ears is too large for a printed case", e.hole_mm);
        need(e.hole_mm <= 8.5, other, large, "ears", 8.5);
    }
    need(s.wall_mm >= WALL_MM, other, format!("a wall of {} mm is thinner than a printer makes it", s.wall_mm), "wall", 2.0);
    let stuck = format!("with a gap of {} mm the board gets stuck: its edge may be off by {AIR_MM} mm", s.gap_mm);
    need(s.gap_mm >= AIR_MM, other, stuck, "gap", 0.4);
    need(s.above_mm >= AIR_MM, other, format!("with {} mm above the parts the lid presses on them", s.above_mm), "above", 0.8);
    let below = stack.below_mm + AIR_MM;
    let deep = format!("parts and leads reach {:.1} mm below the board, the case leaves {:.1} mm", stack.below_mm, s.below_mm);
    need(s.below_mm >= below, Reason::Below, deep, "below", below + 0.3);
    let widest = widest_corner(d, s);
    let round = format!("with corners of {} mm the wall gets too thin around those of the board", s.corner_mm);
    need(s.corner_mm.min(half_width(d, s)) <= widest + 1e-9, other, round, "corner", (widest * 10.0).floor() / 10.0);
    out.extend(marks::troubles(s));
    out.extend(stand::troubles(d, s));
    out.extend(doors::troubles(d, s));
    for (part, side, by) in d.out_of_walls_mm() {
        if !d.looks_out(part) && !s.stands_out.contains(&part) {
            let (message, help) = stands_out(d, s, part, &format!("{side:?}").to_lowercase(), by);
            out.push(Trouble { reason: Reason::StandsOut(part), message, help });
        }
    }
    if b.holes.len() < 2 {
        out.push(Trouble {
            reason: Reason::Screws,
            message: "at least two screws hold the lid, the board has room for fewer".into(),
            help: "add `screws \"M2.5\" inset 3.5mm` to `board`".into(),
        });
    }
    if let Some(h) = b.holes.iter().find(|h| h.thread_mm != b.holes[0].thread_mm) {
        let (one, two) = (b.holes[0].thread_mm, h.thread_mm);
        out.push(Trouble {
            reason: other,
            message: format!("the lid is closed with one kind of screw, the board has holes for M{one} and M{two}"),
            help: "use the same screw for all holes of the board".into(),
        });
        return out;
    }
    let apart = b.holes.first().map_or(0.0, screws::apart);
    if let Some((message, help)) = device::crowded(&b.holes, apart) {
        out.push(Trouble { reason: other, message: format!("the screws {message}, their heads need {apart:.1} mm"), help });
    }
    out
}

fn stands_out(d: &Design, s: &EnclosureSpec, part: PartId, side: &str, by: f64) -> (String, String) {
    let name = &d.parts[part].path;
    let gap = tenth(s.gap_mm + s.wall_mm + by + AIR_MM);
    (
        format!("{name} stands {by:.1} mm out of the {side} wall of the case, and nobody asked for that"),
        format!("write `gap {gap}mm` in `enclosure` to have it inside, or `stands-out {name}` if it may, such as an antenna"),
    )
}

fn half_width(d: &Design, s: &EnclosureSpec) -> f64 {
    d.board.width_mm.min(d.board.height_mm) / 2.0 + s.gap_mm + s.wall_mm
}

/// Largest outer radius that leaves the wall thick enough in the corners.
fn widest_corner(d: &Design, s: &EnclosureSpec) -> f64 {
    let (r, diagonal) = (d.board.corner_mm + s.gap_mm, std::f64::consts::SQRT_2);
    r + (diagonal * s.wall_mm - WALL_MM) / (diagonal - 1.0)
}

struct Case<'a> {
    d: &'a Design,
    spec: &'a EnclosureSpec,
    items: Vec<Item<'a>>,
    base: Half,
    lid: Half,
    /// Cross-section of the walls, before anything is cut out.
    ring: Vec<Area>,
    /// Where the plugs go in.
    ways: Vec<device::Way>,
    /// The same around every screw.
    well: Well,
    found: Diags,
}

/// The part it is about, the message and the help.
type Complaint = (Option<PartId>, String, String);

/// A plunger and the part it presses on.
struct Plunger {
    solid: Solid,
    part: PartId,
    bed: Bed,
}

impl<'a> Case<'a> {
    fn new(d: &'a Design, l: &Layout, spec: &'a EnclosureSpec) -> Result<Case<'a>, Diags> {
        let items = device::items(d, l, "M001")?;
        let t = d.board.thickness_mm;
        let half = |name: &str, below: bool| {
            let inside = plunger::inside(d, below).expect("there is an enclosure");
            Half { solid: Solid::new(name, &spec.color), below, face: if below { -t } else { 0.0 }, inside, outside: inside + spec.wall_mm }
        };
        let mut case = Case {
            d,
            spec,
            items,
            well: Well::flush(d, spec),
            base: half("base", true),
            lid: half("lid", false),
            ring: Vec::new(),
            ways: Vec::new(),
            found: Diags::default(),
        };
        let wrong = wrong_sizes(d, spec);
        if !wrong.is_empty() {
            for x in wrong {
                let part = if let Reason::StandsOut(part) = x.reason { Some(part) } else { None };
                case.refuse(part, x.message, x.help);
            }
            return Err(case.found);
        }
        case.shells();
        Ok(case)
    }

    fn refuse(&mut self, about: Option<PartId>, message: String, help: String) {
        let mut d = Diag::error("M001", message).help(help);
        if let Some(part) = about {
            d = d.about(&*self.d.parts[part].path);
        }
        self.found.push(d);
    }

    /// Radius of the inside corners: as the outside asks for, but never so round
    /// that the board does not go in.
    fn inner_corner(&self, outer: f64) -> f64 {
        (outer - self.spec.wall_mm).max(0.0).min(self.d.board.corner_mm + self.spec.gap_mm)
    }

    /// Outside of the case, smaller by `inset` all round.
    fn outline(&self, inset: f64) -> Area {
        let (b, s) = (&self.d.board, self.spec);
        let out = s.gap_mm + s.wall_mm - inset;
        rounded_rect((-out, -out), (b.width_mm + out, b.height_mm + out), (s.corner_mm - inset).max(0.0))
    }

    /// Inside of the walls.
    fn cavity(&self) -> Area {
        let (b, g) = (&self.d.board, self.spec.gap_mm);
        let r = self.inner_corner(self.spec.corner_mm.min(half_width(self.d, self.spec)));
        rounded_rect((-g, -g), (b.width_mm + g, b.height_mm + g), r)
    }

    fn shells(&mut self) {
        let outer = self.outline(0.0);
        self.ring = exact::subtract(std::slice::from_ref(&outer), &[self.cavity()]);
        for half in [&mut self.base, &mut self.lid] {
            half.add(half.inside, half.outside, std::slice::from_ref(&outer));
            half.add(half.height(0.0), half.inside, &self.ring);
        }
    }

    /// Takes the edge off both faces that lie on the printer: the first layer
    /// spreads there, and it is pleasant to the hand. Two steps of a layer each.
    /// Not where an ear goes on.
    fn break_edges(&mut self, ears: &[Area]) {
        let steps = [1.0, 2.0].map(|k| k * print::STEP_MM);
        // Across a sharp corner the steps would be too wide, and an opening may lie
        // right at the inside of a wall that has nothing to give away.
        if self.spec.corner_mm < steps[1] || self.spec.wall_mm < WALL_MM + steps[1] {
            return;
        }
        let rims = steps.map(|inset| exact::subtract(&[self.outline(0.0)], &[self.outline(inset)]));
        for half in [&mut self.base, &mut self.lid] {
            // Where a plug has thinned the edge there is nothing to give away.
            let (low, high) = half.span(half.outside - WALL_MM - steps[1], half.outside);
            let layers = half.solid.layers().iter().filter(|l| l.from < high - 1e-6 && l.to > low + 1e-6);
            let whole = layers.map(|l| l.area.clone()).reduce(|a, b| exact::intersect(&a, &b)).unwrap_or_default();
            let whole = if half.below { exact::subtract(&whole, ears) } else { whole };
            for (rim, up_to) in rims.iter().zip([steps[0], 0.0]) {
                half.cut(half.outside - up_to - print::STEP_MM, half.outside - up_to, &exact::intersect(rim, &whole));
            }
        }
    }

    /// The parts that stand where a screw goes, or the ring around its head.
    fn beside_screws(&self) -> Vec<Complaint> {
        let (holes, well) = (&self.d.board.holes, self.well);
        let mut found = Vec::new();
        for item in &self.items {
            let (part, name) = (Some(item.part), item.path());
            let blocks = item.blocks(0.75 * AIR_MM);
            let pairs = || holes.iter().flat_map(|h| blocks.iter().map(move |b| (h, b)));
            let meet = |b: &Block, a: Area| !exact::intersect(&b.plan, &[a]).is_empty();
            if let Some((h, b)) = pairs().find(|(h, b)| meet(b, post(h))) {
                let r = b.plan[0].bounds();
                let middle = ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0);
                let by = tenth(away(&b.plan[0], middle, &post(h), spot(h)));
                let message = format!("{name} stands where the screw post at {} goes", show(spot(h)));
                found.push((part, message, format!("move {name} {by} mm away from the screw, or the screw")));
            } else if let Some((h, b)) = pairs().find(|(h, b)| b.low < well.top && meet(b, circle(spot(h), well.radius))) {
                let below = tenth(self.spec.below_mm + well.top - b.low);
                let message = format!("{name} reaches into the ring around the head of the screw at {}", show(spot(h)));
                found.push((part, message, format!("write `below {below}mm` in `enclosure`")));
            }
        }
        found
    }

    /// Looks for everything that the steps before could not foresee.
    fn inspect(&mut self, plungers: &[Plunger]) {
        let mut found = self.beside_screws();
        // What the source places was looked at before; the rest may have come to lie anywhere.
        let (d, s) = (self.d, self.spec);
        let outside = |i: &&Item| !d.looks_out(i.part) && !s.stands_out.contains(&i.part);
        for item in self.items.iter().filter(outside) {
            let far = item.blocks(0.0).iter().flat_map(|b| &b.plan).map(Area::bounds).fold(0.0, |far: f64, r| {
                let over = [-r.min.0, -r.min.1, r.max.0 - d.board.width_mm, r.max.1 - d.board.height_mm];
                over.into_iter().fold(far, f64::max)
            });
            let by = far - s.gap_mm - s.wall_mm;
            if by > 1e-6 {
                let (what, help) = stands_out(d, s, item.part, "outer", by);
                found.push((Some(item.part), what, help));
            }
        }
        if !found.is_empty() {
            found.into_iter().for_each(|(part, what, help)| self.refuse(part, what, help));
            return;
        }
        let halves = [&self.base, &self.lid].map(|h| (&h.solid, h.bed(), None));
        let printed = || halves.into_iter().chain(plungers.iter().map(|p| (&p.solid, p.bed, Some(p.part))));
        for item in &self.items {
            for (solid, _, part) in printed() {
                // A plunger is meant to come close to its own button.
                let air = if part == Some(item.part) { 0.0 } else { 0.75 * AIR_MM };
                if let Some(at) = item.blocks(air).iter().find_map(|b| meets(solid, b)) {
                    let path = item.path();
                    let help = if part == Some(item.part) {
                        format!(
                            "the button lies inside of {path}: in its package raise the z of `opening button` to the top of what is pressed"
                        )
                    } else {
                        format!("move {path} away from there")
                    };
                    found.push((Some(item.part), format!("{path} and the {} need the same place at {}", solid.name, show(at)), help));
                    break;
                }
            }
        }
        for (solid, bed, part) in printed() {
            let Some(f) = print::fault(solid, bed) else { continue };
            let at = (f.at[0], f.at[1]);
            let near = part.or_else(|| self.nearest(at));
            let what = f.about(&solid.name);
            let help = near.map_or("make `wall` in `enclosure` larger".into(), |p| format!("move {} a little", self.d.parts[p].path));
            found.push((near, what, help));
        }
        for (part, what, help) in found {
            self.refuse(part, what, help);
        }
    }

    /// The part with an opening, or else any, that is closest to a point, unless it
    /// is so far away that it cannot have to do with it.
    fn nearest(&self, at: Point) -> Option<PartId> {
        const FAR_MM: f64 = 10.0;
        let gap = |i: &Item| (i.at.x_mm - at.0).hypot_(i.at.y_mm - at.1) - i.body.size_mm.0.hypot_(i.body.size_mm.1) / 2.0;
        let closest = |open: bool| {
            let some = self.items.iter().filter(|i| i.body.openings.is_empty() != open && gap(i) < FAR_MM);
            some.min_by(|a, b| gap(a).total_cmp(&gap(b))).map(|i| i.part)
        };
        closest(true).or(closest(false))
    }
}

/// What stands around a screw: standoff below the board, post above it. A part
/// may come up to the edge of the keepout.
fn post(h: &BoardHole) -> Area {
    circle(spot(h), h.keepout_mm / 2.0 - AIR_MM)
}
