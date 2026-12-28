//! Where the spring contacts stand, and whether they can.

use super::hold::rest;
use super::{AIR_MM, CLEAR_MM, SPARE_MM, standing};
use crate::device::{Item, away, between, nearest, placed, show, spot, tenth};
use crate::print::WALL_MM;
use nihilo_geom::Point;
use nihilo_geom::contains;
use nihilo_geom::exact::{Area, circle};
use nihilo_ir::{Design, Diag, Diags, Layout, OpeningKind, Pad, PartId, Polygon, Probe, TestPlan};

/// Diameter of the widest tip.
pub(super) const TIP_MM: f64 = 1.52;
/// Hole for a receptacle. Printed holes come out 0.1 to 0.2 mm narrower than drawn.
pub(super) const BORE_MM: f64 = 1.6;
/// Radius of the ring around that hole.
pub(super) const RING_MM: f64 = BORE_MM / 2.0 + WALL_MM;
/// Least distance between two contacts on the same side.
const APART_MM: f64 = BORE_MM + WALL_MM;
/// From that ring to what `inspect` keeps free around a part or a lead, which is measured here the same way: at a corner it is
/// farther from the part than at a side.
const BESIDE_MM: f64 = 0.05;
/// From what the tip touches to the receptacle: as it should be, so that both kinds
/// are pushed in by 1.5 to 2 mm, and at most, beside something high.
const MOUTH_MM: (f64, f64) = (2.6, 3.0);

#[derive(Clone)]
pub(super) struct Contact {
    pub name: String,
    pub at: Point,
    pub below: bool,
    /// Distance of the receptacle's upper end from the surface of the board.
    pub mouth: f64,
    /// The part whose pad it touches.
    pub part: Option<PartId>,
}

/// Why no contact gets to a place on the board whatever else is touched, and what
/// would help. The contact is called by the name of the probe.
pub fn obstacle(d: &Design, l: &Layout, p: &Probe) -> Option<(String, String)> {
    Reach::new(d, l).room(p).err().map(|why| why())
}

/// What is said of a refusal costs more to work out than the refusal, and whoever only looks for a place does not read it.
type Why<'a> = Box<dyn FnOnce() -> (String, String) + 'a>;

/// A board with all that stands off it, to ask about many places.
pub struct Reach<'a> {
    d: &'a Design,
    items: Vec<Item<'a>>,
    /// By side, the lower one first: as large as it is, and with [`SPARE_MM`] around it.
    off: [[Vec<(PartId, Area, f64)>; 2]; 2],
}

impl<'a> Reach<'a> {
    pub fn new(d: &'a Design, l: &Layout) -> Reach<'a> {
        Reach::of(d, placed(d, l))
    }

    fn of(d: &'a Design, items: Vec<Item<'a>>) -> Reach<'a> {
        let off = [true, false].map(|below| [0.0, SPARE_MM].map(|air| standing(d, &items, below, air)));
        Reach { d, items, off }
    }

    /// Whether a contact gets there. [`obstacle`] says why not.
    pub fn is_free(&self, p: &Probe) -> bool {
        self.room(p).is_ok()
    }

    fn room(&self, p: &Probe) -> Result<f64, Why<'_>> {
        room(self, Contact::new(self.d, &self.items, p))
    }
}

impl Contact {
    fn new(d: &Design, items: &[Item], p: &Probe) -> Contact {
        let part = items.iter().find(|i| has_pad(d, i, p.at_mm, p.from_below)).map(|i| i.part);
        Contact { name: p.name.clone(), at: p.at_mm, below: p.from_below, mouth: 0.0, part }
    }
}

/// A contact for every probe of the plan, or the reasons why there is none.
pub(super) fn contacts(d: &Design, items: &[Item], plan: &TestPlan) -> Result<Vec<Contact>, Diags> {
    let mut found = Diags::default();
    let mut out: Vec<Contact> = Vec::new();
    let reach = Reach::of(d, items.to_vec());
    for p in &plan.probes {
        let mut c = Contact::new(d, items, p);
        let refusal = match room(&reach, c.clone()) {
            Ok(mouth) => {
                c.mouth = mouth;
                out.iter().filter(|o| o.below == c.below).find_map(|o| too_close(d, o, &c))
            }
            Err(why) => Some(why()),
        };
        if let Some((message, help)) = refusal {
            let diag = Diag::error("M002", message).help(help);
            found.push(match c.part {
                Some(part) => diag.about(&*d.parts[part].path),
                None => diag,
            });
        }
        out.push(c);
    }
    if found.has_errors() { Err(found) } else { Ok(out) }
}

/// Whether a part has a pad there.
fn has_pad(d: &Design, item: &Item, at: Point, below: bool) -> bool {
    let near = |p: &&Pad| {
        let (x, y) = item.at.apply((p.x, p.y));
        between((x, y), at) <= p.w + p.h
    };
    let pads = d.footprint(item.part).pads.iter().filter(|p| p.drill.is_some() || item.is_below() == below).filter(near);
    pads.map(|p| item.rect((p.x, p.y), (p.w, p.h))).any(|a| contains(&[Polygon::from(&a)], at))
}

/// Whether an area ends so far from a point that its shape need not be looked at.
fn beyond(a: &Area, p: Point, far: f64) -> bool {
    let r = a.bounds();
    p.0 < r.min.0 - far || p.0 > r.max.0 + far || p.1 < r.min.1 - far || p.1 > r.max.1 + far
}

fn pad_name(d: &Design, c: &Contact) -> String {
    c.part.map_or("the pad".into(), |p| d.parts[p].path.clone())
}

/// Whether the middle of one lies in the other.
fn overlaps(inner: &Area, outer: &Area) -> bool {
    let r = inner.bounds();
    let middle = ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0);
    between(nearest(outer, middle), middle) == 0.0
}

fn too_close(d: &Design, a: &Contact, b: &Contact) -> Option<(String, String)> {
    let gap = between(a.at, b.at);
    (gap < APART_MM - 1e-9).then(|| {
        let message = format!("{} and {} are {gap:.1} mm apart, their receptacles need {APART_MM:.1} mm", a.name, b.name);
        (message, format!("move {} {} mm away from {}", pad_name(d, b), tenth(APART_MM - gap), pad_name(d, a)))
    })
}

/// How deep the receptacle sits, or what is in the way of the contact.
fn room<'a>(on: &'a Reach, c: Contact) -> Result<f64, Why<'a>> {
    let (d, items) = (on.d, &on.items);
    let b = &d.board;
    let around = TIP_MM / 2.0 + 0.3;
    let edge = [c.at.0, b.width_mm - c.at.0, c.at.1, b.height_mm - c.at.1].into_iter().fold(f64::INFINITY, f64::min);
    let least = around - CLEAR_MM;
    if edge < least {
        return Err(Box::new(move || {
            let message = format!("{} at {} is not on the board, or right at its edge", c.name, show(c.at));
            (message, format!("move {} {} mm inwards", pad_name(d, &c), tenth(least - edge)))
        }));
    }
    if let Some(h) = b.holes.iter().find(|h| between(spot(h), c.at) < rest(h) + around) {
        return Err(Box::new(move || {
            let by = tenth(rest(h) + around - between(spot(h), c.at));
            let message = format!("{} is where the board rests around the screw hole at {}", c.name, show(spot(h)));
            (message, format!("move {} {by} mm away from the hole", pad_name(d, &c)))
        }));
    }

    // The ring may hide some of a light, but not its middle.
    let openings = items.iter().filter(|i| !c.below && !i.is_below()).flat_map(|i| i.body.openings.iter().map(move |o| (i, o)));
    for (i, o) in openings.filter(|(_, o)| o.kind == OpeningKind::Light) {
        let gap = between(i.opening_centre(o), c.at);
        if gap < RING_MM - 1e-9 {
            return Err(Box::new(move || {
                let message = format!("{} would hide the light of {}", c.name, i.path());
                (message, format!("move {} {} mm away from {}", pad_name(d, &c), tenth(RING_MM - gap), i.path()))
            }));
        }
    }

    let far = |a: &Area, r: f64, at: Point| {
        let q = a.bounds();
        tenth(away(&circle(at, r), at, a, ((q.min.0 + q.max.0) / 2.0, (q.min.1 + q.max.1) / 2.0)))
    };
    // On its own lead the contact stands deeper.
    let is_far = items.iter().any(|i| Some(i.part) == c.part && i.is_below() != c.below);
    // Beyond that nothing is in the way of the tip or of the ring.
    let gap = |a: &Area, least: f64| if beyond(a, c.at, least) { f64::INFINITY } else { between(nearest(a, c.at), c.at) };
    let [bare, spaced] = &on.off[usize::from(!c.below)];
    let own: Vec<&(PartId, Area, f64)> = bare.iter().filter(|(p, a, _)| is_far && Some(*p) == c.part && gap(a, 0.0) == 0.0).collect();
    let is_own = |part: PartId, a: &Area| is_far && Some(part) == c.part && gap(a, 0.0) == 0.0;
    // What it touches is no obstacle.
    let is_touched = |part: PartId, a: &Area| is_far && Some(part) == c.part && own.iter().any(|o| overlaps(&o.1, a));
    let touches = own.iter().map(|o| o.2).fold(0.0, f64::max);
    let mut mouth = touches + MOUTH_MM.0;
    for (part, outline, _) in bare {
        let gap = gap(outline, around);
        if gap < around && !is_own(*part, outline) {
            return Err(Box::new(move || {
                let (path, name) = (&d.parts[*part].path, &c.name);
                let place = if gap == 0.0 { "under" } else { "right beside" };
                let message = format!("{name} is {place} {path} and does not get to its pad");
                let help = if c.part == Some(*part) {
                    format!("give the net a `TestPoint` instead: the leads of {path} are too close to each other")
                } else {
                    format!("move {} {} mm away from {path}", pad_name(d, &c), far(outline, around, c.at))
                };
                (message, help)
            }));
        }
    }
    for (part, outline, height) in spaced {
        if gap(outline, RING_MM + BESIDE_MM) < RING_MM + BESIDE_MM && !is_touched(*part, outline) {
            let height = height - SPARE_MM;
            mouth = mouth.max(height + AIR_MM);
            if mouth > touches + MOUTH_MM.1 + 1e-9 {
                return Err(Box::new(move || {
                    let (path, name) = (&d.parts[*part].path, &c.name);
                    let message = format!("{path} reaches {height:.1} mm out of the board and leaves no room for the receptacle of {name}");
                    (message, format!("move {} {} mm away from {path}", pad_name(d, &c), far(outline, RING_MM + BESIDE_MM, c.at)))
                }));
            }
        }
    }
    Ok(mouth)
}
