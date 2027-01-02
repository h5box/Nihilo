//! What goes through floor and lid.

use super::Case;
use crate::device::{Taken, away, bar, gap, show, spot, tenth, webs};
use crate::print::WALL_MM;
use nihilo_geom::Point;
use nihilo_geom::exact::{self, Area, circle};
use nihilo_geom::plunger::Plunger;
use nihilo_ir::math::Exact as _;
use nihilo_ir::{BoardHole, Diag, Diags, OpeningKind, PartId, Polygon};

/// Width of an air slot and of the web to the next one.
const SLOT_MM: f64 = 1.2;
/// Diameter of a sound hole, and the way from one to the next.
const SOUND_MM: (f64, f64) = (1.2, 2.2);
/// Share of light, air and sound that may be lost to a wall, a screw or another
/// opening.
const LOSS: f64 = 0.5;

pub(super) struct Hole {
    pub part: PartId,
    pub kind: OpeningKind,
    /// Through the floor.
    pub below: bool,
    /// Its middle in the frame of the footprint, and on the board.
    at: Point,
    pub centre: Point,
    size: (f64, f64),
    /// Where a shaft ends above the surface that its part stands on.
    tip: Option<f64>,
    /// What goes through it, if a button is out of reach.
    pub plunger: Option<Plunger>,
    /// Outline of all of it.
    whole: Area,
    /// The outline and the web that has to stay around it.
    around: Area,
    /// What is cut out.
    open: Vec<Area>,
}

impl Hole {
    /// Light, air and sound also get out when a corner is missing.
    fn is_soft(&self) -> bool {
        matches!(self.kind, OpeningKind::Light | OpeningKind::Vent | OpeningKind::Sound)
    }

    /// Hard ones first, then light, then patterns.
    fn rank(&self) -> usize {
        match self.kind {
            _ if !self.is_soft() => 0,
            OpeningKind::Light => 1,
            _ => 2,
        }
    }
}

impl Case<'_> {
    pub(super) fn openings(&mut self) -> Vec<Hole> {
        let mut holes: Vec<Hole> = Vec::new();
        for item in &self.items {
            for o in &item.body.openings {
                if o.kind == OpeningKind::Plug && item.plug_direction(o).is_some() {
                    continue;
                }
                let centre = item.opening_centre(o);
                let (w, h) = o.clear_mm();
                let outline = |by: f64| match o.kind {
                    kind if kind.is_round() => circle(centre, w / 2.0 + by),
                    _ => item.rect((o.at_mm.0, o.at_mm.1), (w + 2.0 * by, h + 2.0 * by)),
                };
                holes.push(Hole {
                    part: item.part,
                    kind: o.kind,
                    below: item.is_below(),
                    at: (o.at_mm.0, o.at_mm.1),
                    centre,
                    size: (w, h),
                    tip: (o.kind == OpeningKind::Shaft).then_some(o.at_mm.2),
                    plunger: Plunger::of(self.d, item.part, o),
                    whole: outline(0.0),
                    around: outline(WALL_MM),
                    open: vec![outline(0.0)],
                });
            }
        }
        holes.sort_by_key(Hole::rank);
        for i in 0..holes.len() {
            if holes[i].is_soft() {
                self.clip(&mut holes, i);
            } else {
                self.check_place(&holes[i]);
                self.check_webs(&mut holes, i);
            }
        }
        for below in [true, false] {
            let open: Vec<Area> = holes.iter().filter(|h| h.below == below).flat_map(|h| &h.open).cloned().collect();
            let half = if below { &mut self.base } else { &mut self.lid };
            half.cut(half.inside, half.outside, &open);
            // An opening right at the wall goes on through it.
            half.cut(half.height(0.0), half.inside, &exact::intersect(&open, &self.ring));
        }
        holes
    }

    /// What a screw needs of floor or lid.
    fn screw(&self, h: &BoardHole, below: bool) -> Area {
        let wall = if below { self.well.radius } else { 0.0 };
        circle(spot(h), wall.max(h.keepout_mm / 2.0))
    }

    fn check_place(&mut self, h: &Hole) {
        let (name, whole) = (self.d.parts[h.part].path.clone(), std::slice::from_ref(&h.whole));
        let outside = if h.below { self.base.outside } else { self.lid.outside };
        if let Some(short) = h.tip.map(|tip| outside - tip).filter(|short| *short > -1e-9) {
            let half = if h.below { "floor" } else { "lid" };
            let message = format!("the shaft of {name} ends {short:.1} mm below the outside of the {half}: nobody can turn it");
            let why = self
                .d
                .highest()
                .filter(|who| !h.below && *who != name)
                .map_or(String::new(), |who| format!("; {who} makes the case as high as it is"));
            self.refuse(Some(h.part), message, format!("take one with a longer shaft, or a lower case{why}"));
            return;
        }
        let r = h.whole.bounds();
        if !exact::subtract(whole, &[self.outline(WALL_MM)]).is_empty() {
            let (o, corner) = (self.outline(WALL_MM).bounds(), self.spec.corner_mm);
            let over = [o.min.0 - r.min.0, o.min.1 - r.min.1, r.max.0 - o.max.0, r.max.1 - o.max.1].into_iter().fold(0.0, f64::max);
            let by = if over > 0.0 { over } else { corner / 3.0 };
            let message = format!("the opening for {name} would break through the edge of the case");
            self.refuse(Some(h.part), message, format!("move {name} {} mm inwards", tenth(by)));
            return;
        }
        let cut = self.d.board.holes.iter().find(|s| !exact::intersect(whole, &[self.screw(s, h.below)]).is_empty());
        if let Some(s) = cut.copied() {
            let by = away(&h.whole, h.centre, &self.screw(&s, h.below), spot(&s));
            let message = format!("the opening for {name} would cut through the screw post at {}", show(spot(&s)));
            self.refuse(Some(h.part), message, format!("move {name} {by} mm away from the screw, or the screw"));
        }
    }

    /// Between two hard openings there has to stay a web that can be printed.
    /// Two windows become one instead.
    fn check_webs(&mut self, holes: &mut [Hole], i: usize) {
        for j in 0..i {
            let (a, b) = (&holes[j], &holes[i]);
            if a.below != b.below {
                continue;
            }
            if [a, b].iter().all(|h| !matches!(h.kind, OpeningKind::Button | OpeningKind::Shaft)) {
                let webs = webs(&a.whole, &b.whole);
                holes[i].open.extend(webs);
                continue;
            }
            let web = gap(&a.whole, &b.whole);
            if web >= WALL_MM {
                continue;
            }
            let names = [a, b].map(|h| self.d.parts[h.part].path.clone());
            let message = format!("only {web:.1} mm would be left between the openings for {} and {}", names[0], names[1]);
            let by = tenth(away(&b.around, b.centre, &a.whole, a.centre));
            let help = if a.part == b.part {
                format!("in the package of {} put them {by} mm farther apart", names[0])
            } else {
                format!("move {} {by} mm away from {}", names[1], names[0])
            };
            self.refuse(Some(b.part), message, help);
        }
    }

    /// Sounders so far below their holes that the way sideways, all around under the lid, is wider than
    /// their own opening: pi D h against pi D^2 / 4.
    pub(super) fn muffled(&self, holes: &[Hole]) -> Diags {
        let far = |h: &Hole| {
            let item = self.items.iter().find(|i| i.part == h.part)?;
            let height = item.body.openings.iter().find(|o| o.kind == h.kind && (o.at_mm.0, o.at_mm.1) == h.at)?.at_mm.2;
            let deep = if h.below { self.base.inside } else { self.lid.inside } - height;
            let (name, half) = (&*self.d.parts[h.part].path, if h.below { "floor" } else { "lid" });
            (deep > h.size.0 / 4.0).then(|| {
                let message = format!(
                    "{name} sounds {deep:.1} mm away from its holes in the {half}: around it {:.0} mm² lead into the case, the holes have {:.0} mm²",
                    std::f64::consts::PI * h.size.0 * deep,
                    h.open.iter().map(Area::size).sum::<f64>()
                );
                let ring = format!("a ring of foam {deep:.1} mm high and {} mm wide inside", h.size.0);
                Diag::note("M012", message).about(name).help(format!("lead the sound to the {half}: {ring}, or bring the two closer together"))
            })
        };
        Diags(holes.iter().filter(|h| h.kind == OpeningKind::Sound).filter_map(far).collect())
    }

    /// Makes a soft opening as large as walls, posts and the openings before it
    /// allow. Lights in a row share a slot.
    fn clip(&mut self, holes: &mut [Hole], i: usize) {
        let (before, rest) = holes.split_at_mut(i);
        let h = &mut rest[0];
        let mut taken: Vec<Polygon> = self.d.board.holes.iter().map(|s| Polygon::from(&self.screw(s, h.below))).collect();
        let mut bars = Vec::new();
        for o in before.iter().filter(|o| o.below == h.below) {
            if h.kind != OpeningKind::Light || o.kind != OpeningKind::Light {
                taken.push(Polygon::from(&o.around));
            } else if gap(&h.whole, &o.whole) < WALL_MM {
                bars.push((o.centre, h.size.0.min(o.size.0)));
            }
        }
        let taken = Taken { inside: Polygon::from(&self.cavity()), things: taken };
        let room = |p: Point| taken.room(p);
        let (w, l) = h.size;
        let (open, wanted) = match h.kind {
            OpeningKind::Light => {
                let r = room(h.centre).min(w / 2.0);
                (if r > 0.0 { vec![circle(h.centre, r)] } else { Vec::new() }, h.whole.size())
            }
            OpeningKind::Sound => {
                let all = pattern(h.centre, w / 2.0 - SOUND_MM.0 / 2.0);
                let hole = |p: &Point| circle(*p, SOUND_MM.0 / 2.0);
                let free = all.iter().filter(|p| room(**p) >= SOUND_MM.0 / 2.0).map(hole).collect();
                (free, all.iter().map(hole).map(|a| a.size()).sum())
            }
            _ => {
                let item = self.items.iter().find(|i| i.part == h.part).expect("every hole belongs to a part");
                let n = ((w + SLOT_MM) / (2.0 * SLOT_MM) + 1e-9).floor().max(1.0);
                let width = SLOT_MM.min(w);
                let across = (0..n as usize).map(|k| h.at.0 + (2.0 * k as f64 + 1.0 - n) * SLOT_MM);
                let slots = across.flat_map(|x| {
                    let free = |y: f64| [-0.5, 0.0, 0.5].iter().all(|s| room(item.at.apply((x + s * width, y))) > 0.05);
                    runs(h.at.1 - l / 2.0, h.at.1 + l / 2.0, free).into_iter().map(move |(a, b)| ((x, (a + b) / 2.0), (width, b - a)))
                });
                (slots.map(|(at, size)| item.rect(at, size)).collect(), n * width * l)
            }
        };
        h.open = open;
        let left: f64 = h.open.iter().map(Area::size).sum();
        // A slot is no wider than what stands beside it allows, all the way from light to light.
        h.open.extend(bars.into_iter().map(|(to, width)| bar(h.centre, to, width.min(2.0 * taken.room_along(h.centre, to)))));
        if left < LOSS * wanted {
            let (part, name) = (h.part, self.d.parts[h.part].path.clone());
            let what = match h.kind {
                OpeningKind::Light => "light",
                OpeningKind::Sound => "sound",
                _ => "air",
            };
            let message = format!("walls, screws or other openings leave no way for the {what} of {name}");
            self.refuse(Some(part), message, format!("move {name} away from them, {} mm or more", tenth(h.size.0 / 4.0)));
        }
    }
}

/// Holes for sound, in rows like the cells of a honeycomb.
fn pattern(centre: Point, reach: f64) -> Vec<Point> {
    let pitch = SOUND_MM.1;
    let rows = (reach / pitch).ceil().max(0.0) as i32 + 1;
    let at = |i: i32, j: i32| ((f64::from(i) + f64::from(j) / 2.0) * pitch, f64::from(j) * 0.75f64.sqrt() * pitch);
    let all = (-rows..=rows).flat_map(|j| (-2 * rows..=2 * rows).map(move |i| at(i, j)));
    all.filter(|p| p.0.hypot_(p.1) <= reach.max(0.0) + 1e-9).map(|p| (centre.0 + p.0, centre.1 + p.1)).collect()
}

/// The stretches between two values that are free, with a wall between them. Those
/// too short for a hole are left out.
fn runs(from: f64, to: f64, free: impl Fn(f64) -> bool) -> Vec<(f64, f64)> {
    const STEP: f64 = 0.1;
    let n = ((to - from) / STEP).round().max(1.0) as usize;
    let at = |k: usize| from + (to - from) * k as f64 / n as f64;
    let mut whole: Vec<(usize, usize)> = Vec::new();
    for k in (0..=n).filter(|k| free(at(*k))) {
        match whole.last_mut() {
            Some((_, end)) if *end + 1 == k => *end = k,
            _ => whole.push((k, k)),
        }
    }
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (a, b) in whole {
        let start = out.last().map_or(at(a), |before| at(a).max(before.1 + WALL_MM));
        if at(b) - start >= SLOT_MM - 1e-9 {
            out.push((start, at(b)));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A screw that a slot only grazes interrupts it by a wall, too, not by a hair.
    #[test]
    fn a_slot_is_parted_by_a_wall_or_not_at_all() {
        for (from, to, pieces) in [(3.0, 3.2, 2), (2.0, 5.0, 1), (5.0, 5.1, 1), (0.3, 0.4, 1), (9.0, 9.0, 1)] {
            let left = runs(0.0, 6.0, |y| !(from..to).contains(&y));
            assert_eq!(left.len(), pieces, "{from} to {to}: {left:?}");
            assert!(left.windows(2).all(|w| w[1].0 - w[0].1 >= WALL_MM - 1e-9), "{from} to {to}: {left:?}");
            assert!(left.iter().all(|r| r.1 - r.0 >= SLOT_MM - 1e-9), "{from} to {to}: {left:?}");
        }
    }
}
