//! What surrounds the board: rim, posts, clamp plate, keys and foot.

use super::contacts::{self, Contact};
use super::{AIR_MM, CLEAR_MM, Jig, PLASTIC};
use crate::Solid;
use crate::device::{self, Block, Item, Way, between, local, patch, spot};
use crate::print::{STEP_MM, WALL_MM};
use nihilo_geom::exact::{self, Area, circle, polygon, rounded_rect};
use nihilo_geom::{Point, Rect};
use nihilo_ir::{BoardHole, Design, Opening, OpeningKind, Polygon, Side};

/// Thickness of the rim, and how far it reaches over the component side.
const RIM_MM: (f64, f64) = (2.0, 1.0);
/// From the board to the outer face of the rim.
const OUT_MM: f64 = CLEAR_MM + RIM_MM.0;
/// Room below the edge of the board for the tips of two fingers.
pub(super) const FINGER_MM: f64 = 3.0;
/// Around a plug.
const PLUG_AIR_MM: f64 = 0.3;

/// Width and thickness of a key, and its play to the sides and upwards. The contacts
/// push the clamp up against the keys, so the play above costs travel.
const KEY_MM: (f64, f64) = (6.0, 3.0);
const PLAY_MM: (f64, f64) = (0.2, 0.3);
/// Thickness of a post on both sides of the key and above it.
const CHEEK_MM: (f64, f64) = (2.0, 3.0);
/// Size of the posts along the key. One is wider than the others, so that the clamp
/// goes on in one way only.
const POST_MM: (f64, f64) = (4.0, 7.0);
/// The same across.
const ACROSS_MM: f64 = KEY_MM.0 + 2.0 * (PLAY_MM.0 + CHEEK_MM.0);
/// Between the posts and the clamp.
const LOOSE_MM: f64 = 0.3;
/// The plates end this far beyond the posts, with corners as round.
const EDGE_MM: f64 = 2.0;

/// Thickness of the foot, and how deep the bed sits in it.
const FOOT_MM: (f64, f64) = (2.4, 3.0);
/// Side of the blocks in the corners of the foot that the bed lies on.
const LEG_MM: f64 = 9.0;
/// Width and height of the gap for the wires.
const WIRES_MM: (f64, f64) = (8.0, 8.0);
/// Below the bed: the longest receptacle, and a bend of its wire.
const TAIL_MM: f64 = 30.22 - super::PLATE_MM + 5.0;

/// Openings over a button, from comfortable to just as wide as the button.
pub(super) const FINGER_HOLES_MM: [f64; 3] = [12.0, 8.0, 0.0];

/// The pins that go through the screw holes: how much thinner they are, how far
/// they reach over the board, and the play of the clamp around them.
const PIN_MM: (f64, f64, f64) = (0.3, 1.2, 0.2);

/// The plan. The posts stand beyond two opposite edges of the board, its ends; `u`
/// counts from one end to the other, `v` along them, from the front to the back.
pub(super) struct Frame {
    turned: bool,
    u: f64,
    v: f64,
    /// Where the two posts of either end stand along it.
    posts: [[(f64, f64); 2]; 2],
    gaps: Vec<Gap>,
}

/// An opening in the rim: for a plug, or for a part that stands out over the edge.
struct Gap {
    side: Side,
    along: (f64, f64),
    z: (f64, f64),
}

impl Frame {
    pub(super) fn new(d: &Design, items: &[Item]) -> Frame {
        let gaps: Vec<Gap> = items.iter().flat_map(|i| gaps(d, i)).collect();
        let at = |sides: [Side; 2]| gaps.iter().filter(|g| sides.contains(&g.side)).count();
        let (u, v) = (d.board.width_mm, d.board.height_mm);
        // Rather where no plug is in the way.
        let turned = match at([Side::Left, Side::Right]).cmp(&at([Side::Bottom, Side::Top])) {
            std::cmp::Ordering::Equal => v > u,
            o => o.is_gt(),
        };
        let (u, v) = if turned { (v, u) } else { (u, v) };
        let mut f = Frame { turned, u, v, posts: [[(0.0, 0.0); 2]; 2], gaps };
        f.posts = [0, 1].map(|end| f.posts_at(end));
        f
    }

    /// The edges that the posts stand at, and the other two.
    fn sides(&self) -> ([Side; 2], [Side; 2]) {
        let (across, along) = ([Side::Left, Side::Right], [Side::Bottom, Side::Top]);
        if self.turned { (along, across) } else { (across, along) }
    }

    /// At the corners, or so far outside that plugs pass between them.
    fn posts_at(&self, end: usize) -> [(f64, f64); 2] {
        let wide = (if end == 0 { POST_MM.1 } else { POST_MM.0 }, POST_MM.0);
        let gaps = || self.gaps.iter().filter(|g| g.side == self.sides().0[end]).map(|g| g.along);
        let front = gaps().map(|g| g.0 - wide.0).fold(-OUT_MM, f64::min);
        let back = gaps().map(|g| g.1 + wide.1).fold(self.v + OUT_MM, f64::max);
        // The clamp needs some width between them.
        let more = (POST_MM.0 + 2.0 * LOOSE_MM - (back - wide.1 - front - wide.0)).max(0.0) / 2.0;
        [(front - more, front - more + wide.0), (back + more - wide.1, back + more)]
    }

    fn rect(&self, u: (f64, f64), v: (f64, f64), corner: f64) -> Area {
        let p = |u, v| if self.turned { (v, u) } else { (u, v) };
        rounded_rect(p(u.0, v.0), p(u.1, v.1), corner)
    }

    /// `across` from one end inwards if positive, outwards if negative.
    fn at_end(&self, end: usize, across: (f64, f64), v: (f64, f64), corner: f64) -> Area {
        let u = if end == 0 { across } else { (self.u - across.1, self.u - across.0) };
        self.rect(u, v, corner)
    }

    /// Around the posts: `u` and `v`.
    fn span(&self) -> [(f64, f64); 2] {
        let out = OUT_MM + ACROSS_MM + EDGE_MM;
        let front = self.posts.iter().map(|p| p[0].0).fold(-OUT_MM, f64::min);
        let back = self.posts.iter().map(|p| p[1].1).fold(self.v + OUT_MM, f64::max);
        [(-out, self.u + out), (front, back)]
    }

    /// The plate of the clamp, with a tongue under either key.
    fn plate(&self) -> Vec<Area> {
        let [u, v] = self.span();
        let middle = self.rect((LOOSE_MM - OUT_MM, self.u + OUT_MM - LOOSE_MM), v, EDGE_MM);
        let tongue = |end: usize| {
            let [front, back] = self.posts[end];
            self.at_end(end, (u.0, 0.0), (front.1 + LOOSE_MM, back.0 - LOOSE_MM), EDGE_MM)
        };
        exact::union(&[middle], &[tongue(0), tongue(1)])
    }

    /// Between the middles of the keys.
    pub(super) fn length(&self) -> f64 {
        self.u + 2.0 * OUT_MM + ACROSS_MM
    }

    /// Least height of the clamp over the board: above the rim and all plugs.
    pub(super) fn clear_above(&self) -> f64 {
        self.gaps.iter().map(|g| g.z.1).fold(RIM_MM.1 + AIR_MM, f64::max)
    }

    /// Where the rim is open on one side, and down to which height.
    fn openings(&self, side: Side, below: f64) -> Vec<((f64, f64), f64)> {
        let (ends, flanks) = self.sides();
        let length = if ends.contains(&side) { self.v } else { self.u };
        let mut all: Vec<_> = self.gaps.iter().filter(|g| g.side == side).map(|g| (g.along, g.z.0)).collect();
        if flanks.contains(&side) {
            let half = (0.2 * length).clamp(5.0, 10.0);
            all.push(((length / 2.0 - half, length / 2.0 + half), below - FINGER_MM));
        }
        all.sort_by(|a, b| a.0.0.total_cmp(&b.0.0));
        // What would be left between two of them, or beside a corner, has to be
        // worth its while.
        let mut out: Vec<((f64, f64), f64)> = Vec::new();
        for (along, low) in all {
            match out.last_mut() {
                Some(o) if along.0 - o.0.1 < RIM_MM.0 => *o = ((o.0.0, o.0.1.max(along.1)), o.1.min(low)),
                _ => out.push((along, low)),
            }
        }
        let corner = |v: f64| {
            if v > RIM_MM.0 {
                v
            } else if v > -OUT_MM + WALL_MM {
                v.min(-CLEAR_MM)
            } else {
                -OUT_MM - 1.0
            }
        };
        out.into_iter().map(|((a, b), low)| ((corner(a), length - corner(length - b)), low)).collect()
    }
}

/// The way of a plug from the mouth of its socket until it is clear of the jig.
pub(super) fn channel(d: &Design, w: &Way, air: f64) -> Block {
    let plan = patch(d, w.side, (w.along.0 - air, w.along.1 + air), (w.mouth.min(0.0) - air, 60.0));
    Block { plan: vec![plan], low: w.z.0 - air, high: w.z.1 + air }
}

fn gaps(d: &Design, item: &Item) -> Vec<Gap> {
    let air = |(a, b): (f64, f64)| (a - PLUG_AIR_MM, b + PLUG_AIR_MM);
    let mut out: Vec<Gap> = item.ways().map(|w| Gap { side: w.side, along: air(w.along), z: air(w.z) }).collect();
    for b in item.blocks(AIR_MM) {
        let Some(r) = Rect::around(b.plan.iter().map(Area::bounds).flat_map(|r| [r.min, r.max])) else { continue };
        for side in [Side::Left, Side::Right, Side::Bottom, Side::Top] {
            let (p, q) = (local(d, side, r.min), local(d, side, r.max));
            if p.1.max(q.1) > CLEAR_MM {
                out.push(Gap { side, along: (p.0.min(q.0), p.0.max(q.0)), z: (b.low, b.high) });
            }
        }
    }
    out
}

/// Radius of the pin through a screw hole.
pub(super) fn pin(h: &BoardHole) -> f64 {
    (h.drill_mm - PIN_MM.0) / 2.0
}

/// From one such pin to the next: the clamp needs a wall between their holes.
pub(super) fn apart(h: &BoardHole) -> f64 {
    2.0 * (pin(h) + PIN_MM.2) + WALL_MM
}

/// What has to stay open in the clamp for an opening of the case, `by` larger all
/// round than it has to be. The opening over a button is `finger` wide, unless a
/// contact stands beside it.
fn view(item: &Item, o: &Opening, by: f64, finger: f64, contacts: &[Contact]) -> Option<Area> {
    let (at, (w, h), by) = (item.opening_centre(o), o.clear_mm(), by + AIR_MM);
    let room = || contacts.iter().filter(|c| !c.below).map(|c| between(c.at, at) - contacts::RING_MM - 2.0 * WALL_MM);
    match o.kind {
        // A plug without a direction comes from above.
        OpeningKind::Plug if item.plug_direction(o).is_some() => None,
        OpeningKind::Window | OpeningKind::Plug => Some(item.rect((o.at_mm.0, o.at_mm.1), (w + 2.0 * by, h + 2.0 * by))),
        OpeningKind::Light | OpeningKind::Shaft => Some(circle(at, w / 2.0 + by)),
        OpeningKind::Button => Some(circle(at, room().fold(finger / 2.0, f64::min).max(w / 2.0) + by)),
        OpeningKind::Vent | OpeningKind::Sound => None,
    }
}

impl Jig<'_> {
    /// The bed with the rim around the pocket.
    pub(super) fn rim(&mut self) {
        let (b, f) = (&self.d.board, &self.frame);
        let [u, v] = f.span();
        let bed = &mut self.bed.half;
        bed.add(bed.inside, bed.outside, &[f.rect(u, v, EDGE_MM)]);
        let outer = f.rect((-OUT_MM, f.u + OUT_MM), (-OUT_MM, f.v + OUT_MM), 0.0);
        let c = CLEAR_MM;
        let pocket = rounded_rect((-c, -c), (b.width_mm + c, b.height_mm + c), b.corner_mm + c);
        bed.add(bed.height(RIM_MM.1), bed.inside, &exact::subtract(&[outer], &[pocket]));
        for side in [Side::Left, Side::Right, Side::Bottom, Side::Top] {
            for (along, low) in f.openings(side, bed.face) {
                let whole = patch(self.d, side, along, (-b.corner_mm - 1.0, OUT_MM + 1.0));
                bed.solid.cut(low.max(bed.z(bed.inside)), RIM_MM.1, &[whole]);
            }
        }
        for item in self.items {
            for w in item.ways() {
                let c = channel(self.d, &w, PLUG_AIR_MM);
                self.bed.half.solid.cut(c.low, RIM_MM.1, &c.plan);
            }
        }
    }

    /// The plate of the clamp and the posts that go through it.
    pub(super) fn posts(&mut self) {
        let f = &self.frame;
        let clamp = &mut self.clamp.half;
        clamp.add(clamp.inside, clamp.outside, &f.plate());
        let (top, floor) = (clamp.outside, self.bed.half.z(self.bed.half.inside));
        let key = top + KEY_MM.1 + PLAY_MM.1;
        for (end, posts) in f.posts.iter().enumerate() {
            for v in posts {
                let across = (-OUT_MM - ACROSS_MM, -OUT_MM);
                self.bed.half.solid.add(floor, key + CHEEK_MM.1, &[f.at_end(end, across, *v, 0.0)]);
                let slot = (across.0 + CHEEK_MM.0, across.1 - CHEEK_MM.0);
                self.bed.half.solid.cut(top - AIR_MM, key, &[f.at_end(end, slot, (v.0 - 1.0, v.1 + 1.0), 0.0)]);
            }
        }
    }

    /// What is cut out last: holes for receptacles, for the pins that center the
    /// clamp, and openings over all that has to be seen or pressed.
    pub(super) fn holes(&mut self) {
        for c in self.contacts {
            let half = if c.below { &mut self.bed.half } else { &mut self.clamp.half };
            half.cut(c.mouth, half.outside, &[circle(c.at, contacts::BORE_MM / 2.0)]);
        }
        for h in &self.d.board.holes {
            let (at, r) = (spot(h), pin(h));
            self.clamp.half.cut(0.0, PIN_MM.1 + WALL_MM, &[circle(at, r + PIN_MM.2)]);
            // Thinner at the tip, to find its way.
            let steps = PIN_MM.1 - 4.0 * STEP_MM;
            self.bed.half.solid.add(self.bed.half.face, steps, &[circle(at, r)]);
            self.bed.half.solid.add(steps, PIN_MM.1, &[circle(at, r - STEP_MM)]);
        }
        let columns: Vec<Area> = self.clamp.columns.iter().map(|c| circle(c.at, c.radius)).collect();
        let mut open = exact::subtract(&self.views, &columns);
        open.retain(|a| a.size() > 1.0);
        let clamp = &mut self.clamp.half;
        clamp.cut(clamp.inside, clamp.outside, &open);
    }

    /// Openings of the clamp for what has to be seen or pressed during the test,
    /// each `by` larger all round than it has to be.
    pub(super) fn views(&self, by: f64) -> Vec<Area> {
        let openings =
            |i: &'_ Item| i.body.openings.iter().filter_map(|o| view(i, o, by, self.finger, self.contacts)).collect::<Vec<Area>>();
        let shapes: Vec<Area> = self.items.iter().filter(|i| !i.is_below()).flat_map(openings).collect();
        // Little plastic between two of them goes as well, and so does an island.
        let pairs = shapes.iter().enumerate().flat_map(|(i, a)| shapes[..i].iter().map(move |b| (a, b)));
        let webs: Vec<Area> = pairs.flat_map(|(a, b)| device::webs(a, b)).collect();
        let mut shapes = exact::union(&shapes, &webs);
        shapes.iter_mut().for_each(|a| a.holes.clear());
        // A border has to stay.
        let (b, e) = (&self.d.board, CLEAR_MM);
        exact::intersect(&shapes, &[rounded_rect((-e, -e), (b.width_mm + e, b.height_mm + e), 0.0)])
    }

    /// Whether the openings leave half of the clamp everywhere, so that it does not
    /// bend.
    pub(super) fn is_stiff(&self) -> bool {
        let polygons = |a: &[Area]| a.iter().map(Polygon::from).collect::<Vec<Polygon>>();
        let (plate, views) = (polygons(&self.frame.plate()), polygons(&self.views));
        let slice = |k: usize| Polygon::from(&self.frame.rect((k as f64, k as f64 + 1.0), (-100.0, self.frame.v + 100.0), 0.0));
        (0..self.frame.u as usize).map(slice).all(|s| {
            let whole = nihilo_geom::intersect(&plate, &[s]);
            2.0 * nihilo_geom::area(&nihilo_geom::subtract(&whole, &views)) > nihilo_geom::area(&whole)
        })
    }

    /// The frame under the bed.
    pub(super) fn foot(&self) -> Solid {
        let f = &self.frame;
        let [u, v] = f.span();
        let bed = self.bed.half.z(self.bed.half.outside);
        let table = bed - (TAIL_MM / STEP_MM).ceil() * STEP_MM;
        let ring = |by: f64| f.rect((u.0 - by, u.1 + by), (v.0 - by, v.1 + by), EDGE_MM + by);
        let (inner, outer) = (ring(CLEAR_MM), ring(CLEAR_MM + FOOT_MM.0));
        let mut s = Solid::new("jig-foot", PLASTIC);
        s.add(table, bed + FOOT_MM.1, &exact::subtract(std::slice::from_ref(&outer), &[inner]));
        let out = FOOT_MM.0 + 1.0;
        let across = |v0, v1| [0, 1].map(|end| f.at_end(end, (u.0 - out, u.0 + LEG_MM), (v0, v1), 0.0));
        let legs = [across(v.0 - out, v.0 + LEG_MM), across(v.1 - LEG_MM, v.1 + out)].concat();
        s.add(table, bed, &exact::intersect(&exact::union(&legs, &[]), &[outer]));
        let middle = f.u / 2.0;
        let gap = f.rect((middle - WIRES_MM.0 / 2.0, middle + WIRES_MM.0 / 2.0), (v.1 - 1.0, v.1 + 10.0), 0.0);
        s.cut(table, table + WIRES_MM.1, &[gap]);
        s
    }

    pub(super) fn keys(&self) -> Vec<Solid> {
        let (f, z) = (&self.frame, self.clamp.half.outside);
        let key = |end: usize| {
            let middle = -OUT_MM - ACROSS_MM / 2.0;
            let (from, tip) = (f.posts[end][0].0, f.posts[end][1].1 + 6.0);
            let across = |half: f64, v: (f64, f64), corner: f64| f.at_end(end, (middle - half, middle + half), v, corner);
            let mut s = Solid::new(&format!("jig-key-{}", end + 1), PLASTIC);
            let (half, cut) = (KEY_MM.0 / 2.0, 1.5);
            let bar =
                [(-half, from - 3.0), (half, from - 3.0), (half, tip - cut), (half - cut, tip), (cut - half, tip), (-half, tip - cut)];
            s.add(z, z + KEY_MM.1, &[f.polygon(end, middle, &bar)]);
            s.add(z, z + KEY_MM.1, &[across(half + 3.0, (from - 14.0, from - 1.5), 2.0)]);
            // Thinner at the tip, to find its way under the first post.
            for k in 1..=3 {
                let k = f64::from(k);
                s.cut(z + KEY_MM.1 - 2.0 * STEP_MM * k, z + KEY_MM.1, &[across(half + 1.0, (tip - 2.0 * (4.0 - k), tip + 1.0), 0.0)]);
            }
            s
        };
        [0, 1].map(key).to_vec()
    }
}

impl Frame {
    /// Corners given across from the middle of a key and along it.
    fn polygon(&self, end: usize, middle: f64, corners: &[Point]) -> Area {
        let across = |u: f64| if end == 0 { middle + u } else { self.u - middle - u };
        let mut p: Vec<Point> =
            corners.iter().map(|c| (across(c.0), c.1)).map(|(u, v)| if self.turned { (v, u) } else { (u, v) }).collect();
        if self.turned != (end == 1) {
            p.reverse();
        }
        polygon(&p)
    }
}
