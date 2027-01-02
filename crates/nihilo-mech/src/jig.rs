//! The fixture that holds a finished board on spring contacts while it is tested.
//!
//! Five printed parts, no screws, nothing to drill:
//!
//! - `jig-foot`, a frame for the bed to lie in, so high that the contacts and
//!   their wires have room below; the wires leave through the gap at its back,
//! - `jig-bed` with a pocket for the board, which rests around its screw holes and
//!   on pillars; pins go through the holes, the contacts stand in between,
//! - `jig-clamp`, which presses the board down at the same places,
//! - `jig-key-1` and `jig-key-2`, bars that hold the clamp down.
//!
//! To put it together, press a receptacle into every hole of the bed from above,
//! until it is flush with the ring around the hole. A drop of glue holds one that
//! is loose. Solder the wires on, lead them through the gap in the foot, lay the bed
//! into the foot and push the contacts into the receptacles. Contacts that touch the
//! component side go into the clamp in the same way.
//!
//! To test a board, lay it into the pocket, component side up, put the clamp over
//! the four posts, press it down and push the keys through the posts from the front.
//!
//! The contacts are those for a grid of 0.075 inch, sold as P75 with receptacles R75.
//! Two makers state what a jig depends on (Smiths Interconnect, "Standard Spring
//! Probes", pages 3 and 8: S-1 in R-1; ECT, "Pogo" catalogue, page 9: IP40 in SR40):
//!
//! | mm | S-1, R-1 | IP40, SR40 |
//! |---|---|---|
//! | tip above the receptacle | 4.57 | 4.06 |
//! | travel, at best and at most | 1.78, 2.54 | 1.70, 2.54 |
//! | widest tip | 1.52 | 1.52 |
//! | receptacle, and the ring that holds it | 1.32, 1.45 to 1.53 | 1.32, 1.42 to 1.52 |
//! | from its upper end to the ring | 3.81 | 4.06 |
//! | length for a soldered wire | 17.65 | 17.53 |
//! | length for a wrapped wire | 28.55 | 30.22 |

mod contacts;
mod frame;
mod hold;

use crate::Solid;
use crate::device::{self, Block, Item, Taken, bar, between, meets, show};
use crate::half::Half;
use crate::print::{self, STEP_MM};
use contacts::Contact;
pub use contacts::{Reach, obstacle};
use frame::Frame;
use nihilo_geom::Point;
use nihilo_geom::exact::{Area, circle, rounded_rect};
use nihilo_ir::{Design, Diag, Diags, Layout, Opening, OpeningKind, PartId, Polygon, TestPlan};

/// Between the edge of the board and the rim around it.
const CLEAR_MM: f64 = 0.3;
/// Between the parts of the board and those of the jig.
const AIR_MM: f64 = 0.5;
/// What is kept free on every side of a part and its leads, and looked at once more when all is made.
const SPARE_MM: f64 = 0.5 * AIR_MM;
/// Thickness of the bed: receptacles need a long hole to stand upright.
const PLATE_MM: f64 = 8.0;
/// Thickness of the clamp, and the share of its length that it needs so as not to
/// bend.
const CLAMP_MM: (f64, f64) = (4.0, 1.0 / 16.0);

const PLASTIC: &str = "#c9ccd1";
const PLASTIC_ABOVE: &str = "#e2a13a";

/// The printed parts of the jig for the probes of `plan`; none without any.
pub fn jig(d: &Design, l: &Layout, plan: &TestPlan) -> Result<Vec<Solid>, Diags> {
    let items = device::items(d, l, "M002")?;
    if plan.probes.is_empty() {
        return Ok(Vec::new());
    }
    let apart = d.board.holes.iter().map(frame::apart).fold(0.0, f64::max);
    if let Some((message, help)) = device::crowded(&d.board.holes, apart) {
        let message = format!("the screw holes {message}, the pins of the jig need {apart:.1} mm");
        return Err(Diag::error("M002", message).help(help).into());
    }
    let contacts = contacts::contacts(d, &items, plan)?;
    // Smaller openings over the buttons leave more room for what holds the board.
    let has_buttons = items.iter().any(|i| !i.is_below() && i.body.openings.iter().any(|o| o.kind == OpeningKind::Button));
    let sizes = &frame::FINGER_HOLES_MM[if has_buttons { 0 } else { 2 }..];
    let mut made = Err(Diags::default());
    for finger in sizes {
        let jig = Jig::new(d, &items, &contacts, *finger);
        if *finger == 0.0 || jig.is_stiff() {
            made = jig.make();
        }
        if made.is_ok() {
            break;
        }
    }
    made
}

struct Jig<'a> {
    d: &'a Design,
    items: &'a [Item<'a>],
    contacts: &'a [Contact],
    frame: Frame,
    bed: Plate,
    clamp: Plate,
    /// Width of the openings over buttons.
    finger: f64,
    /// Openings of the clamp.
    views: Vec<Area>,
    found: Diags,
}

/// Bed or clamp: a plate, and columns on it that end at the board.
struct Plate {
    half: Half,
    columns: Vec<Column>,
    /// What stands on this side of the board, and what else is in the way.
    taken: Taken,
}

#[derive(Clone, Copy)]
struct Column {
    at: Point,
    radius: f64,
    /// Distance of its end from the surface of the board.
    end: f64,
}

impl Plate {
    fn add(&mut self, at: Point, radius: f64, end: f64) {
        self.half.add(end, self.half.inside, &[circle(at, radius)]);
        for o in &self.columns {
            // Where two columns barely touch they get a proper joint.
            if (between(o.at, at) - o.radius - radius).abs() < 0.4 {
                let joint = bar(at, o.at, 1.6 * radius.min(o.radius));
                self.half.add(end.max(o.end), self.half.inside, &[joint]);
            }
        }
        self.columns.push(Column { at, radius, end });
        self.taken.things.push(Polygon::from(&circle(at, radius)));
    }

    /// From a point to the closest column that holds the board there.
    fn hold(&self, p: Point) -> f64 {
        self.columns.iter().filter(|c| c.end == 0.0).map(|c| between(c.at, p)).fold(f64::INFINITY, f64::min)
    }
}

/// What stands off one side of the board: the part, its outline, and how far.
fn standing(d: &Design, items: &[Item], below: bool, air: f64) -> Vec<(PartId, Area, f64)> {
    let mut out = Vec::new();
    for item in items {
        // A shaft goes through the clamp, which comes as close to the board as the bodies let it.
        for b in item.room(air).into_iter().chain(item.leads(air)) {
            let height = if below { -d.board.thickness_mm - b.low } else { b.high };
            if height > 1e-6 {
                out.extend(b.plan.into_iter().map(|a| (item.part, a, height)));
            }
        }
    }
    out
}

impl<'a> Jig<'a> {
    fn new(d: &'a Design, items: &'a [Item<'a>], contacts: &'a [Contact], finger: f64) -> Jig<'a> {
        let frame = Frame::new(d, items);
        let whole = |v: f64| (v / STEP_MM - 1e-6).ceil() * STEP_MM;
        let thick = whole((frame.length() * CLAMP_MM.1).clamp(CLAMP_MM.0, PLATE_MM));
        let plate = |below: bool| {
            let side = standing(d, items, below, 0.0);
            let mine = || contacts.iter().filter(|c| c.below == below);
            let parts = side.iter().map(|s| s.2 + AIR_MM);
            let mouths = mine().map(|c| if below { c.mouth } else { c.mouth + PLATE_MM - thick });
            let others = if below { frame::FINGER_MM } else { frame.clear_above() };
            let inside = whole(parts.chain(mouths).fold(others, f64::max));
            let (name, color) = if below { ("jig-bed", PLASTIC) } else { ("jig-clamp", PLASTIC_ABOVE) };
            let half = Half {
                solid: Solid::new(name, color),
                below,
                face: if below { -d.board.thickness_mm } else { 0.0 },
                inside,
                outside: inside + if below { PLATE_MM } else { thick },
            };
            let b = &d.board;
            let tips = mine().map(|c| circle(c.at, contacts::TIP_MM / 2.0));
            let above = |w: &device::Way| (w.z.0 + w.z.1 > -b.thickness_mm) != below;
            let ways = items.iter().flat_map(Item::ways).filter(above);
            let plugs = ways.flat_map(|w| frame::channel(d, &w, 0.0).plan);
            let screws = b.holes.iter().map(|h| circle(device::spot(h), h.keepout_mm / 2.0));
            let things = side.iter().map(|s| s.1.clone()).chain(tips).chain(plugs).chain(screws).map(|a| Polygon::from(&a));
            let cut = nihilo_geom::place::gone(b).into_iter().map(|c| c.polygon(nihilo_geom::TOLERANCE_MM).into());
            let things = things.chain(cut).collect();
            let inside = Polygon::from(&rounded_rect((0.0, 0.0), (b.width_mm, b.height_mm), b.corner_mm));
            Plate { half, columns: Vec::new(), taken: Taken { inside, things } }
        };
        let (bed, clamp) = (plate(true), plate(false));
        let mut jig = Jig { d, items, contacts, frame, bed, clamp, finger, views: Vec::new(), found: Diags::default() };
        jig.views = jig.views(0.0);
        jig
    }

    fn make(mut self) -> Result<Vec<Solid>, Diags> {
        self.plugs();
        self.rim();
        self.hold();
        self.allow_one_way();
        if self.found.has_errors() {
            return Err(self.found);
        }
        self.posts();
        self.holes();
        let mut solids = vec![self.foot()];
        solids.extend(self.keys());
        self.inspect(&solids);
        if self.found.has_errors() {
            return Err(self.found);
        }
        solids.splice(1..1, [self.bed.half.solid, self.clamp.half.solid]);
        Ok(solids)
    }

    fn refuse(&mut self, about: Option<PartId>, message: String, help: String) {
        let mut d = Diag::error("M002", message).help(help);
        if let Some(part) = about {
            d = d.about(&*self.d.parts[part].path);
        }
        self.found.push(d);
    }

    /// Plugs come along the board, straight through the rim.
    fn plugs(&mut self) {
        for i in 0..self.items.len() {
            let item = self.items[i];
            let slants = |o: &Opening| o.kind == OpeningKind::Plug && item.plug_direction(o).is_some() && item.way(o).is_none();
            if item.body.openings.iter().any(slants) {
                let message = format!("the plug of {} comes at a slant, the jig has no way for it", item.path());
                self.refuse(Some(item.part), message, "turn it so that it faces an edge of the board".into());
            }
        }
    }

    /// Looks for everything that the steps before could not foresee.
    fn inspect(&mut self, others: &[Solid]) {
        // Beyond that no contact is the reason for anything.
        const FAR_MM: f64 = 10.0;
        let plates = [&self.bed.half, &self.clamp.half].map(|h| (&h.solid, h.bed()));
        let printed: Vec<_> = plates.into_iter().chain(others.iter().map(|s| (s, print::Bed::Lowest))).collect();
        let mut found = Vec::new();
        for item in self.items {
            let path = item.path();
            let blocks = item.blocks(SPARE_MM);
            let plugs: Vec<Block> = item.ways().map(|w| frame::channel(self.d, &w, 0.0)).collect();
            let hit = |all: &[Block]| printed.iter().find_map(|(s, _)| Some((s.name.clone(), all.iter().find_map(|b| meets(s, b))?)));
            if let Some((name, at)) = hit(&blocks) {
                let help = format!("move {path} a little");
                found.push((Some(item.part), format!("{path} and the {name} need the same place at {}", show(at)), help));
            } else if let Some((name, at)) = hit(&plugs) {
                let help = format!("move {path} away from the corner of the board");
                found.push((Some(item.part), format!("the {name} is in the way of the plug of {path} at {}", show(at)), help));
            }
        }
        for (solid, bed) in printed {
            let Some(f) = print::fault(solid, bed) else { continue };
            let gap = |c: &&Contact| between(c.at, (f.at[0], f.at[1]));
            let near = self.contacts.iter().min_by(|a, b| gap(a).total_cmp(&gap(b))).expect("a jig has contacts");
            found.push(if gap(&near) < FAR_MM {
                (near.part, f.about(&solid.name), format!("move {}, which {} touches, a little", self.name_of(near), near.name))
            } else {
                (None, f.about(&solid.name), "change the outline of the board or its screw holes a little".into())
            });
        }
        found.into_iter().for_each(|(part, what, help)| self.refuse(part, what, help));
    }

    /// The part that a contact touches.
    fn name_of(&self, c: &Contact) -> String {
        c.part.map_or("the pad".into(), |p| self.d.parts[p].path.clone())
    }
}
