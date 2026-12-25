//! Where the spring contacts stand, and whether they can.

use super::hold::rest;
use super::{AIR_MM, CLEAR_MM, SPARE_MM, standing};
use crate::device::{Item, away, between, nearest, placed, show, spot, tenth};
use crate::print::WALL_MM;
use nihilo_geom::Point;
use nihilo_geom::contains;
use nihilo_geom::exact::{Area, circle};
use nihilo_ir::{Design, Diag, Diags, Layout, OpeningKind, PartId, Polygon, Probe, TestPlan};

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
    let items = placed(d, l);
    room(d, &items, &Contact::new(d, &items, p)).err()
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
    for p in &plan.probes {
        let mut c = Contact::new(d, items, p);
        let refusal = match room(d, items, &c) {
            Ok(mouth) => {
                c.mouth = mouth;
                out.iter().filter(|o| o.below == c.below).find_map(|o| too_close(d, o, &c))
            }
            Err(refusal) => Some(refusal),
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
    let pads = d.footprint(item.part).pads.iter().filter(|p| p.drill.is_some() || item.is_below() == below);
    pads.map(|p| item.rect((p.x, p.y), (p.w, p.h))).any(|a| contains(&[Polygon::from(&a)], at))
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
fn room(d: &Design, items: &[Item], c: &Contact) -> Result<f64, (String, String)> {
    let (b, name, pad) = (&d.board, &c.name, pad_name(d, c));
    let around = TIP_MM / 2.0 + 0.3;
    let edge = [c.at.0, b.width_mm - c.at.0, c.at.1, b.height_mm - c.at.1].into_iter().fold(f64::INFINITY, f64::min);
    let least = around - CLEAR_MM;
    if edge < least {
        let message = format!("{name} at {} is not on the board, or right at its edge", show(c.at));
        return Err((message, format!("move {pad} {} mm inwards", tenth(least - edge))));
    }
    if let Some(h) = b.holes.iter().find(|h| between(spot(h), c.at) < rest(h) + around) {
        let by = tenth(rest(h) + around - between(spot(h), c.at));
        let message = format!("{name} is where the board rests around the screw hole at {}", show(spot(h)));
        return Err((message, format!("move {pad} {by} mm away from the hole")));
    }

    // The ring may hide some of a light, but not its middle.
    let openings = items.iter().filter(|i| !c.below && !i.is_below()).flat_map(|i| i.body.openings.iter().map(move |o| (i, o)));
    for (i, o) in openings.filter(|(_, o)| o.kind == OpeningKind::Light) {
        let gap = between(i.opening_centre(o), c.at);
        if gap < RING_MM - 1e-9 {
            let message = format!("{name} would hide the light of {}", i.path());
            return Err((message, format!("move {pad} {} mm away from {}", tenth(RING_MM - gap), i.path())));
        }
    }

    let far = |a: &Area, r: f64| {
        let q = a.bounds();
        tenth(away(&circle(c.at, r), c.at, a, ((q.min.0 + q.max.0) / 2.0, (q.min.1 + q.max.1) / 2.0)))
    };
    // On its own lead the contact stands deeper.
    let is_far = items.iter().any(|i| Some(i.part) == c.part && i.is_below() != c.below);
    let gap = |a: &Area| between(nearest(a, c.at), c.at);
    let (own, others): (Vec<_>, Vec<_>) =
        standing(d, items, c.below, 0.0).into_iter().partition(|(p, a, _)| is_far && Some(*p) == c.part && gap(a) == 0.0);
    let mut kept_free = standing(d, items, c.below, SPARE_MM);
    // What it touches is no obstacle.
    kept_free.retain(|(p, a, _)| !(is_far && Some(*p) == c.part && own.iter().any(|o| overlaps(&o.1, a))));
    let touches = own.iter().map(|o| o.2).fold(0.0, f64::max);
    let mut mouth = touches + MOUTH_MM.0;
    for (part, outline, _) in others {
        let (gap, path) = (gap(&outline), &d.parts[part].path);
        if gap < around {
            let place = if gap == 0.0 { "under" } else { "right beside" };
            let message = format!("{name} is {place} {path} and does not get to its pad");
            let help = if c.part == Some(part) {
                format!("give the net a `TestPoint` instead: the leads of {path} are too close to each other")
            } else {
                format!("move {pad} {} mm away from {path}", far(&outline, around))
            };
            return Err((message, help));
        }
    }
    for (part, outline, height) in kept_free {
        if gap(&outline) < RING_MM + BESIDE_MM {
            let (height, path) = (height - SPARE_MM, &d.parts[part].path);
            mouth = mouth.max(height + AIR_MM);
            if mouth > touches + MOUTH_MM.1 + 1e-9 {
                let message = format!("{path} reaches {height:.1} mm out of the board and leaves no room for the receptacle of {name}");
                return Err((message, format!("move {pad} {} mm away from {path}", far(&outline, RING_MM + BESIDE_MM))));
            }
        }
    }
    Ok(mouth)
}
