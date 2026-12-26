//! A fine raster over the board that knows for every node which net may lead
//! copper through it. Tracks run along the raster and across its cells; what it
//! allows keeps every distance exactly.

use super::lines::Lines;
use super::scene::{CLEAR_OF_KEEPOUT, Kind, Role, Scene, Sheets, Terminal, VIA_TO_OWN_PAD};
use nihilo_geom::classes::PIN_RELIEF_MM;
use nihilo_geom::{Point, Shape};
use nihilo_ir::NetId;

/// Everybody may use it.
pub const FREE: u16 = 0;
/// Nobody may.
pub const CLOSED: u16 = u16::MAX;
/// Distances that are exactly kept must not fail by rounding.
const ROUNDING: f64 = 1e-6;

/// What a track of one width finds at a node.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spot {
    /// `FREE`, `CLOSED`, or the only net that may pass, plus one.
    pub owner: u16,
    /// The same for a diagonal through the cell to the upper right.
    pub cell_owner: u16,
    /// Number of nets whose tracks and vias are too close.
    pub busy: u16,
    pub cell_busy: u16,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ViaSpot {
    pub owner: u16,
    pub busy: u16,
}

pub struct Raster {
    pub nx: usize,
    pub ny: usize,
    /// Layers of copper, and which of them take no tracks.
    pub layers: usize,
    pub shut: Vec<bool>,
    pub pitch: f64,
    /// Where the second column and the second row are; the first ones lie beyond the board.
    pub first: [f64; 2],
    /// Half the width of a thin and of a wide track, and of a via as others see it.
    pub half: [f64; 3],
    /// Between the middles of two vias, for the sake of their holes.
    pub via_apart: f64,
    /// By net, see [`Apart::level`](super::apart::Apart::level).
    pub levels: Vec<u8>,
    /// By [`Raster::class`], thin and wide tracks of each level; the component side first, then
    /// the layers below it.
    pub tracks: Vec<Vec<Spot>>,
    /// By level.
    pub vias: Vec<Vec<ViaSpot>>,
}

pub fn owner(net: Option<NetId>) -> u16 {
    net.map_or(CLOSED, |n| n as u16 + 1)
}

/// How far the middle of thin tracks, wide tracks and vias stays from something;
/// `None` where it does not matter.
type Reach = [Option<f64>; 3];

impl Raster {
    pub fn new(s: &Scene) -> Raster {
        Raster::around_pads(s, |_| true)
    }

    /// As if nothing had been laid before the others.
    pub fn without_laid(s: &Scene) -> Raster {
        Raster::around_pads(s, |p| !p.is_laid())
    }

    fn around_pads(s: &Scene, counts: impl Fn(&Terminal) -> bool) -> Raster {
        let (b, r) = (s.board, &s.board.rules);
        let Lines { pitch, first } = s.lines;
        // One line beyond the board on each side, so that neighbours always exist.
        let lines = |size: f64| (size.max(0.0) / pitch).ceil() as usize + 3;
        let (nx, ny) = (lines(b.width_mm), lines(b.height_mm));
        let layers = s.roles.len();
        let nodes = layers * nx * ny;
        let mut a = Raster {
            nx,
            ny,
            layers,
            shut: s.roles.iter().map(|r| *r == Role::Ground).collect(),
            pitch,
            first,
            half: [r.track_mm / 2.0, r.power_track_mm.max(r.track_mm) / 2.0, s.via_reach()],
            via_apart: r.via_drill_mm + r.hole_to_hole_mm,
            levels: (0..s.kinds.len()).map(|n| s.apart.level(n) as u8).collect(),
            tracks: vec![vec![Spot::default(); nodes]; 2 * s.apart.levels()],
            vias: vec![vec![ViaSpot::default(); nx * ny]; s.apart.levels()],
        };
        a.edge(s);
        a.pads(s, counts);
        a.holes(s);
        a.keepouts(s);
        for (layer, gap) in &s.gaps {
            let touching = Some(2.0 * ROUNDING);
            a.close(gap, Sheets::one(*layer), [touching, touching, None], CLOSED, |_| false);
        }
        a
    }

    /// Whether a thin track of this owner may run through a node.
    pub fn may_pass(&self, node: usize, who: u16) -> bool {
        let o = self.tracks[Raster::class(self.level(who), false)][node].owner;
        !self.shut[node / self.side()] && (o == FREE || o == who)
    }

    /// The level of the net to which an owner number belongs.
    pub fn level(&self, who: u16) -> usize {
        who.checked_sub(1).and_then(|n| self.levels.get(usize::from(n))).map_or(0, |l| usize::from(*l))
    }

    /// Where tracks of this level and width are in `tracks`.
    pub fn class(level: usize, wide: bool) -> usize {
        2 * level + usize::from(wide)
    }

    /// Nodes of one layer.
    pub fn side(&self) -> usize {
        self.nx * self.ny
    }

    pub fn nodes(&self) -> usize {
        self.layers * self.side()
    }

    /// The same place in every layer.
    pub fn column(&self, node: usize) -> impl Iterator<Item = usize> + use<> {
        let side = self.side();
        (0..self.layers).map(move |layer| layer * side + node % side)
    }

    /// From a node to its neighbours, counter-clockwise from positive x.
    pub fn steps(&self) -> [isize; 8] {
        let nx = self.nx as isize;
        [1, nx + 1, nx, nx - 1, -1, -nx - 1, -nx, 1 - nx]
    }

    /// Direction of a step, `None` for one through the board.
    pub fn direction(&self, a: usize, b: usize) -> Option<usize> {
        self.steps().iter().position(|s| *s == b as isize - a as isize)
    }

    /// Whether the holes of two vias would leave too little board between them.
    pub fn too_close(&self, a: usize, b: usize) -> bool {
        let (p, q) = (self.place(a), self.place(b));
        nihilo_geom::length((f64::from(p.0 - q.0), f64::from(p.1 - q.1))) * self.pitch < self.via_apart - ROUNDING
    }

    /// Column and row of a node.
    pub fn place(&self, node: usize) -> (i32, i32) {
        let k = node % self.side();
        ((k % self.nx) as i32, (k / self.nx) as i32)
    }

    /// The node of the first layer next to a point.
    pub fn nearest(&self, p: Point) -> Option<usize> {
        let line = |x: f64, axis: usize, count: usize| {
            Some(((x - self.first[axis]) / self.pitch + 1.0).round()).filter(|i| (0.0..count as f64).contains(i)).map(|i| i as usize)
        };
        Some(line(p.1, 1, self.ny)? * self.nx + line(p.0, 0, self.nx)?)
    }

    pub fn point(&self, node: usize) -> Point {
        let k = node % self.side();
        (self.at(k % self.nx, 0), self.at(k / self.nx, 1))
    }

    fn at(&self, line: usize, axis: usize) -> f64 {
        (((line as f64 - 1.0) * self.pitch + self.first[axis]) / ROUNDING).round() * ROUNDING
    }

    /// Lines that lie between two coordinates.
    fn lines(&self, axis: usize, (from, to): (f64, f64), count: usize) -> std::ops::Range<usize> {
        let first = ((from - self.first[axis]) / self.pitch).ceil() + 1.0;
        let last = ((to - self.first[axis]) / self.pitch).floor() + 1.0;
        (first.max(0.0) as usize).min(count)..((last + 1.0).max(0.0) as usize).min(count)
    }

    /// Nodes of one layer within the bounds of a shape grown by `by`.
    pub fn around(&self, shape: &Shape, by: f64) -> impl Iterator<Item = usize> + use<> {
        let b = shape.bounds().grown(by);
        let (nx, columns) = (self.nx, self.lines(0, (b.min.0, b.max.0), self.nx));
        self.lines(1, (b.min.1, b.max.1), self.ny).flat_map(move |j| columns.clone().map(move |i| j * nx + i))
    }

    fn edge(&mut self, s: &Scene) {
        for k in 0..self.side() {
            let p = self.point(k);
            for class in 0..self.tracks.len() {
                if !s.inside(p, self.half[class % 2]) {
                    for node in self.column(k) {
                        self.tracks[class][node].owner = CLOSED;
                        self.tracks[class][node].cell_owner = CLOSED;
                    }
                }
            }
            if !s.inside(p, self.half[2]) {
                self.vias.iter_mut().for_each(|v| v[k].owner = CLOSED);
            }
        }
    }

    fn pads(&mut self, s: &Scene, counts: impl Fn(&Terminal) -> bool) {
        let clearance = s.board.rules.clearance_mm;
        for p in s.pads.iter().filter(|p| counts(p)) {
            let reach = self.half.map(|h| Some(h + clearance));
            self.close(&p.shape, p.on, reach, owner(p.net), |_| false);
            if p.net.is_some() && s.apart.levels() > 1 {
                self.high(s, p);
            }
            if p.kind == Kind::Surface && !p.open {
                self.close(&p.shape, p.on, [None, None, Some(self.half[2] + VIA_TO_OWN_PAD)], CLOSED, |_| false);
            }
        }
    }

    /// Around a pad: what nets of more than 30 V keep beyond `clearance`, but for the places where
    /// tracks leave the pins beside it.
    fn high(&mut self, s: &Scene, p: &Terminal) {
        let beside = s.apart.neighbours(&s.pads, p, 2.0 * self.half[0]);
        let spared = |q: Point| beside.iter().any(|o| o.shape.distance_to(q) < PIN_RELIEF_MM);
        for level in 0..s.apart.levels() {
            let gap = |layer: usize| {
                let own = s.apart.between(p.net, p.net, layer);
                own.max(s.apart.between_levels(level, 0, layer))
            };
            for layer in (0..self.layers).filter(|l| p.on.has(*l) && gap(*l) > s.board.rules.clearance_mm) {
                for wide in [false, true] {
                    let r = self.half[usize::from(wide)] + gap(layer);
                    self.close_tracks(Raster::class(level, wide), &p.shape, Sheets(1 << layer), r, owner(p.net), spared);
                }
            }
            let widest = (0..self.layers).filter(|l| p.on.has(*l)).map(gap).fold(0.0, f64::max);
            self.close_vias(level, &p.shape, self.half[2] + widest, owner(p.net));
        }
    }

    fn holes(&mut self, s: &Scene) {
        let r = &s.board.rules;
        for h in &s.holes {
            self.close(&h.shape, Sheets::ALL, [None, None, Some(r.via_drill_mm / 2.0 + r.hole_to_hole_mm)], CLOSED, |_| false);
            let reach = self.half.map(|half| h.keep.map(|keep| half + keep));
            self.close(&h.shape, Sheets::ALL, reach, owner(h.net), |_| false);
        }
    }

    fn keepouts(&mut self, s: &Scene) {
        for k in &s.closed {
            let reach = |meant: bool, half: f64| meant.then_some(half + CLEAR_OF_KEEPOUT);
            let reach = [reach(k.tracks, self.half[0]), reach(k.tracks, self.half[1]), reach(k.vias, self.half[2])];
            // Pads of the part itself have to be reached. Those that have a place
            // for a track outside need no exception.
            let own = s.pads.iter().filter(|p| Some(p.part) == k.part).map(|p| p.core(self.half[0] - 0.01));
            let far = |p: Point| k.area.distance_to(p) >= self.half[0] + CLEAR_OF_KEEPOUT;
            let inside = |core: &Shape| self.around(core, 0.0).map(|n| self.point(n)).any(|p| core.distance_to(p) == 0.0 && far(p));
            let shut: Vec<Shape> = own.filter(|core| !inside(core)).collect();
            self.close(&k.area, k.on, reach, CLOSED, |p| shut.iter().any(|c| c.distance_to(p) == 0.0));
        }
    }

    /// Marks what is closer to the shape than `reach` as belonging to `who`, for nets of any level.
    fn close(&mut self, shape: &Shape, on: Sheets, reach: Reach, who: u16, spared: impl Fn(Point) -> bool) {
        for (class, r) in reach.iter().take(2).enumerate() {
            if let Some(r) = r {
                (0..self.vias.len()).for_each(|level| self.close_tracks(2 * level + class, shape, on, *r, who, &spared));
            }
        }
        if let Some(r) = reach[2] {
            (0..self.vias.len()).for_each(|level| self.close_vias(level, shape, r, who));
        }
    }

    fn close_vias(&mut self, level: usize, shape: &Shape, r: f64, who: u16) {
        for k in self.around(shape, r) {
            if shape.distance_to(self.point(k)) < r - ROUNDING {
                claim(&mut self.vias[level][k].owner, who);
            }
        }
    }

    fn close_tracks(&mut self, class: usize, shape: &Shape, on: Sheets, r: f64, who: u16, spared: impl Fn(Point) -> bool) {
        let (pitch, side, layers) = (self.pitch, self.side(), self.layers);
        let sides = || (0..layers).filter(|l| on.has(*l)).map(|l| l * side);
        // Between two nodes that are far enough away a side of the raster can
        // still pass a corner too closely, by no more than this.
        let graze = pitch * pitch / (2.0 * r.max(pitch)) + ROUNDING;
        let near = r - ROUNDING;
        let next = |p: Point, dx: f64, dy: f64| (p.0 + dx * pitch, p.1 + dy * pitch);
        for k in self.around(shape, r + graze) {
            let p = self.point(k);
            if spared(p) {
                continue;
            }
            let d = shape.distance_to(p);
            let grazed = |q: Point| shape.distance_to(q) >= near && shape.distance_to_segment(p, q) < near;
            if d < near || d < near + graze && (grazed(next(p, 1.0, 0.0)) || grazed(next(p, 0.0, 1.0))) {
                sides().for_each(|first| claim(&mut self.tracks[class][first + k].owner, who));
            }
        }
        for k in self.around(&shape.grown(pitch), r + graze) {
            let p = self.point(k);
            let middle = next(p, 0.5, 0.5);
            if spared(middle) {
                continue;
            }
            let d = shape.distance_to(middle);
            let crossed = |a: Point, b: Point| shape.distance_to_segment(a, b) < near;
            let either = || crossed(p, next(p, 1.0, 1.0)) || crossed(next(p, 1.0, 0.0), next(p, 0.0, 1.0));
            if d < near || d < near + graze && either() {
                sides().for_each(|first| claim(&mut self.tracks[class][first + k].cell_owner, who));
            }
        }
    }
}

/// A place that two want belongs to nobody.
fn claim(owner: &mut u16, who: u16) {
    *owner = if *owner == FREE || *owner == who { who } else { CLOSED };
}

#[cfg(test)]
mod tests {
    use super::super::trial::{Random, device, high, scene, unequal};
    use super::*;
    use nihilo_geom::Shape;

    /// How much room a track of a net has beyond what it needs; negative where
    /// it is too close to something. `spare`: keep-outs do not count within the
    /// pads of their own part.
    fn room(s: &Scene, net: NetId, side: usize, (a, b): (Point, Point), half: f64, spare: bool) -> f64 {
        let rules = &s.board.rules;
        let to = |shape: &Shape, gap: f64| shape.distance_to_segment(a, b) - half - gap;
        let on_core = |k: &super::super::scene::Closed| {
            let own = s.pads.iter().filter(|p| Some(p.part) == k.part).map(|p| p.core(half - 0.01));
            spare && own.into_iter().any(|core| core.distance_to_segment(a, b) == 0.0)
        };
        let pads =
            s.pads.iter().filter(|p| p.on.has(side) && p.net != Some(net)).map(|p| to(&p.shape, s.apart.between(p.net, Some(net), side)));
        let holes = s.holes.iter().filter(|h| !h.plated).map(|h| to(&h.shape, rules.hole_clearance_mm));
        let closed = s.closed.iter().filter(|k| k.tracks && k.on.has(side) && !on_core(k)).map(|k| to(&k.area, CLEAR_OF_KEEPOUT));
        let gaps =
            s.gaps.iter().filter(|g| g.0.index() == side).map(|g| if g.1.distance_to_segment(a, b) == 0.0 { -1.0 } else { f64::MAX });
        let edge = if s.inside(a, half) && s.inside(b, half) { f64::MAX } else { -1.0 };
        pads.chain(holes).chain(closed).chain(gaps).fold(edge, f64::min)
    }

    #[test]
    fn allows_what_has_room_and_nothing_else() {
        allows_what_has_room(&device());
        allows_what_has_room(&high());
        allows_what_has_room(&unequal());
    }

    fn allows_what_has_room(d: &nihilo_ir::Design) {
        let mut rng = Random(1);
        let (mut allowed, mut denied) = (0, 0);
        for _ in 0..8 {
            let (s, r) = scene(d, &mut rng);
            for _ in 0..20_000 {
                let (net, class) = (rng.below(d.nets.len()), rng.below(2));
                let (x, y) = (1 + rng.below(r.nx - 2), 1 + rng.below(r.ny - 2));
                let (side, k) = (rng.below(2), rng.below(8));
                let a = side * r.side() + y * r.nx + x;
                let b = a.wrapping_add_signed(r.steps()[k]);
                let level = r.level(owner(Some(net)));
                let spots = &r.tracks[Raster::class(level, class == 1)];
                let mine = |o: u16| o == FREE || o == owner(Some(net));
                let cell = super::super::zone::crossed(a, b, r.nx).is_none_or(|c| mine(spots[c].cell_owner));
                let may = mine(spots[a].owner) && mine(spots[b].owner) && cell;
                let (p, q) = (r.point(a), r.point(b));
                // At the pins of one part `clearance` is enough, which the drawing looks after.
                let pads = s.pads.iter().filter(|x| x.shape.distance_to_segment(p, q) < 2.0);
                let mut beside = pads.flat_map(|x| s.apart.neighbours(&s.pads, x, 2.0 * r.half[0]));
                if s.apart.levels() > 1 && beside.any(|o| o.shape.distance_to_segment(p, q) < PIN_RELIEF_MM + r.pitch) {
                    continue;
                }
                let room = room(&s, net, side, (p, q), r.half[class], may);
                if may {
                    allowed += 1;
                    assert!(room > -2e-6, "net {net} class {class} from {p:?} to {q:?} on side {side}: {room}");
                } else {
                    denied += 1;
                    // A node is closed as a whole where one of its sides is, and so is a cell of
                    // which one corner lies over the edge.
                    let over = super::super::zone::crossed(a, b, r.nx).is_some_and(|c| !s.inside(r.point(c % r.side()), r.half[class]));
                    assert!(room < 0.5 * r.pitch || over, "net {net} class {class} from {p:?} to {q:?} on side {side}: {room}");
                }
            }
        }
        assert!(allowed > 20_000 && denied > 20_000, "{allowed} {denied}");
    }

    #[test]
    fn allows_vias_where_they_fit() {
        allows_vias(&device());
        allows_vias(&high());
        allows_vias(&unequal());
    }

    fn allows_vias(d: &nihilo_ir::Design) {
        let mut rng = Random(2);
        let mut allowed = 0;
        for _ in 0..8 {
            let (s, r) = scene(d, &mut rng);
            let rules = &s.board.rules;
            for _ in 0..10_000 {
                let net = rng.below(d.nets.len());
                let k = rng.below(r.side());
                let p = r.point(k);
                let half = r.half[2];
                let pads = s.pads.iter().map(|x| {
                    let own = if x.kind != Kind::Surface || x.open { f64::MIN } else { VIA_TO_OWN_PAD };
                    x.shape.distance_to(p) - half - if x.net == Some(net) { own } else { s.apart.at_via(x.net, Some(net)) }
                });
                let holes = s.holes.iter().map(|h| {
                    let wall = h.shape.distance_to(p) - rules.via_drill_mm / 2.0 - rules.hole_to_hole_mm;
                    if h.plated { wall } else { wall.min(h.shape.distance_to(p) - half - rules.hole_clearance_mm) }
                });
                let closed = s.closed.iter().filter(|c| c.vias).map(|c| c.area.distance_to(p) - half - CLEAR_OF_KEEPOUT);
                let edge = if s.inside(p, half) { f64::MAX } else { -1.0 };
                let room = pads.chain(holes).chain(closed).fold(edge, f64::min);
                let may = [FREE, owner(Some(net))].contains(&r.vias[r.level(owner(Some(net)))][k].owner);
                assert!(if may { room > -2e-6 } else { room < 2e-6 }, "net {net} at {p:?}: {room}");
                allowed += usize::from(may);
            }
        }
        assert!(allowed > 10_000, "{allowed}");
    }
}
