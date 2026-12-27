//! A picture for every step in which solids are put together: what comes is orange, what is there is grey, screws are blue and stand before
//! their holes. It is seen from where most of what comes is seen, and what still hides it becomes glass.

use crate::board_picture::{Rgb, encode_drawing};
use crate::scene::{Eye, V, View, along, dot, unit};
use nihilo_solid::{Assembled, Mesh};

/// Of a picture, in pixels, and of the small one in its corner that shows where the large one is.
const SIZE: [usize; 2] = [880, 640];
const SMALL: [usize; 2] = [230, 170];
const FREE: f64 = 22.0;
/// Of the pictures that only choose the way of looking.
const ROUGH: [usize; 2] = [360, 270];

const PAPER: Rgb = [1.0; 3];
const THERE: Rgb = [0.78, 0.80, 0.83];
const COMES: Rgb = [0.97, 0.56, 0.14];
const SCREW: Rgb = [0.16, 0.42, 0.86];
const LEAVES: Rgb = [0.80, 0.10, 0.14];
const ARROW: Rgb = [0.70, 0.30, 0.0];
const WAY: Rgb = [0.05, 0.22, 0.60];
const FRAME: Rgb = [0.55, 0.57, 0.6];

pub struct Picture {
    pub png: Vec<u8>,
    /// What is drawn as glass, by its name in the assembly.
    pub glass: Vec<String>,
}

/// One solid or screw.
struct Thing {
    path: String,
    /// Where it belongs.
    mesh: Mesh,
    step: usize,
    /// A screw that comes out again: in which step, its way in, and how far it is drawn out.
    leaves: Option<(usize, V, f64)>,
    /// The steps in which something is done to it later.
    touched: Vec<usize>,
    /// Which of several alike it is.
    place: usize,
    /// Its way in and how far it is pulled out for the picture in which it comes: screws, and small things that sink into something.
    out: Option<(V, f64)>,
    is_screw: bool,
}

impl Thing {
    /// Whether the picture of this step is about it.
    fn is_new(&self, step: usize) -> bool {
        self.step == step || self.touched.contains(&step) || self.leaves(step)
    }

    fn leaves(&self, step: usize) -> bool {
        self.leaves.is_some_and(|l| l.0 == step)
    }

    /// Whether it is there in this step, as it comes and as it leaves too.
    fn is_there(&self, step: usize) -> bool {
        self.step <= step && self.leaves.is_none_or(|l| l.0 >= step)
    }
}

/// What an arrow goes along.
struct Arrow {
    from: V,
    to: V,
    /// Of a screw it is a thin line to its hole, or from it.
    screw: bool,
    leaves: bool,
}

struct Scene {
    things: Vec<Thing>,
    /// By step.
    arrows: Vec<Vec<Arrow>>,
}

/// All ways of looking that are tried. The first is the usual one.
fn eyes() -> Vec<V> {
    /// Up by some 26 degrees, by 58, and from below.
    const HIGH: [f64; 3] = [1.1, 3.6, -1.1];
    const AROUND: [[f64; 2]; 8] = [[-1.0, -2.0], [1.0, -2.0], [-2.0, -1.0], [2.0, -1.0], [-2.0, 1.0], [2.0, 1.0], [-1.0, 2.0], [1.0, 2.0]];
    HIGH.iter().flat_map(|z| AROUND.map(|[x, y]| [x, y, *z])).collect()
}

fn bounds(meshes: &[&Mesh]) -> Option<(V, V)> {
    let corners = meshes.iter().flat_map(|m| &m.corners);
    corners.fold(None, |b: Option<(V, V)>, c| {
        let (low, high) = b.unwrap_or((*c, *c));
        Some(([0, 1, 2].map(|i| low[i].min(c[i])), [0, 1, 2].map(|i| high[i].max(c[i]))))
    })
}

/// The corners of the box around a mesh.
fn around(low: V, high: V) -> [V; 8] {
    std::array::from_fn(|k| [0, 1, 2].map(|i| if k >> i & 1 == 0 { low[i] } else { high[i] }))
}

impl Scene {
    fn new(a: &Assembled) -> Scene {
        let one = |s: nihilo_solid::Stands| {
            Thing {
                path: s.path.into(),
                mesh: s.mesh,
                step: s.step.0,
                leaves: s.gone.zip(s.screw).map(|(step, (way, out_mm))| (step, way, out_mm)),
                touched: s.touched,
                place: s.step.1,
                // One that comes with an assembly is in already.
                out: s.screw.filter(|_| !s.path.contains('.')),
                is_screw: s.screw.is_some(),
            }
        };
        let things: Vec<Thing> = a.stands().into_iter().map(one).collect();
        let mut out = Scene { things, arrows: Vec::new() };
        a.steps.iter().enumerate().for_each(|(i, s)| out.pull(i, s));
        out.arrows = a.steps.iter().enumerate().map(|(i, s)| out.arrows_of(i, s.moves)).collect();
        out
    }

    /// Something small that sinks into something else is drawn before it.
    fn pull(&mut self, step: usize, s: &nihilo_solid::Done) {
        /// Of the whole as it is then, across.
        const SMALL: f64 = 0.3;
        let (Some(way), Some(clear_mm)) = (s.moves, s.clear_mm) else { return };
        let across = |(low, high): (V, V)| {
            let size = [0, 1, 2].map(|i| high[i] - low[i]);
            (dot(size, size).sqrt(), (0..3).map(|i| (size[i] * way[i]).abs()).sum::<f64>())
        };
        let of = |scene: &Scene, wanted: &dyn Fn(&Thing) -> bool| {
            bounds(&scene.things.iter().filter(|t| wanted(t)).map(|t| &t.mesh).collect::<Vec<_>>()).map(across)
        };
        let Some((whole, _)) = of(self, &|t| t.step <= step) else { return };
        let Some((wide, long)) = of(self, &|t| t.step == step && t.place == 0) else { return };
        if wide > SMALL * whole || clear_mm < 0.3 * long {
            return;
        }
        let out_mm = clear_mm + 0.8 * long + 0.03 * whole;
        self.things.iter_mut().filter(|t| t.step == step).for_each(|t| t.out = Some((way, out_mm)));
    }

    fn arrows_of(&self, step: usize, moves: Option<V>) -> Vec<Arrow> {
        /// Of what comes many times so many arrows are enough.
        const MOST: usize = 8;
        let new: Vec<usize> = (0..self.things.len()).filter(|i| self.things[*i].step == step || self.things[*i].leaves(step)).collect();
        let mut out = Vec::new();
        for i in &new {
            let t = &self.things[*i];
            let leaves = t.leaves(step);
            let Some((way, out_mm)) = (if leaves { t.leaves.map(|l| (l.1, l.2)) } else { t.out }) else { continue };
            let mesh = self.mesh(*i, step);
            // The lowest point of the screw along its way is its tip, and its axis goes through the middle of it.
            let ends = mesh.corners.iter().map(|c| dot(*c, way));
            let (head, tip) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)));
            let Some((low, high)) = bounds(&[&mesh]) else { continue };
            let middle = [0, 1, 2].map(|i| (low[i] + high[i]) / 2.0);
            let tip = along(middle, (tip - head) / 2.0, way);
            let long = dot(tip, way) - head;
            let hole = along(tip, out_mm - 0.6 * long, way);
            let [from, to] = if leaves { [hole, tip] } else { [tip, hole] };
            out.push(Arrow { from, to, screw: true, leaves });
        }
        let Some(way) = moves.filter(|_| out.is_empty()) else { return out };
        let Some((low, high)) = bounds(&self.things.iter().filter(|t| t.is_there(step)).map(|t| &t.mesh).collect::<Vec<_>>()) else {
            return out;
        };
        let new: Vec<&Thing> = new.into_iter().map(|i| &self.things[i]).collect();
        let whole = [0, 1, 2].map(|i| high[i] - low[i]);
        let whole = dot(whole, whole).sqrt();
        let places = new.iter().map(|t| t.place).max().map_or(0, |p| p + 1);
        for place in 0..places.min(MOST) {
            let own: Vec<&Mesh> = new.iter().filter(|t| t.place == place).map(|t| &t.mesh).collect();
            let Some((low, high)) = bounds(&own) else { continue };
            let size = [0, 1, 2].map(|i| high[i] - low[i]);
            let long = (0.4 * dot(size, size).sqrt()).clamp(0.07 * whole, 0.3 * whole);
            let middle = [0, 1, 2].map(|i| (low[i] + high[i]) / 2.0);
            let half = (0..3).map(|i| (size[i] * way[i]).abs()).sum::<f64>() / 2.0;
            let tip = along(middle, -(half + 0.12 * long), way);
            out.push(Arrow { from: along(tip, -long, way), to: tip, screw: false, leaves: false });
        }
        out
    }

    fn colour(&self, step: usize, of: u32) -> Rgb {
        let t = &self.things[of as usize];
        if t.leaves(step) {
            return LEAVES;
        }
        match (t.is_new(step), t.is_screw && t.step == step && t.out.is_some()) {
            (false, _) => THERE,
            (true, true) => SCREW,
            (true, false) => COMES,
        }
    }

    /// As it is in the picture of a step: what comes or leaves may stand before its hole.
    fn mesh(&self, i: usize, step: usize) -> Mesh {
        let t = &self.things[i];
        let mut mesh = Mesh { corners: t.mesh.corners.clone(), triangles: t.mesh.triangles.clone() };
        let out = if t.leaves(step) { t.leaves.map(|l| (l.1, l.2)) } else { t.out.filter(|_| t.step == step) };
        if let Some((way, out_mm)) = out {
            mesh.corners.iter_mut().for_each(|c| *c = along(*c, -out_mm, way));
        }
        mesh
    }

    fn add(&self, view: &mut View, i: usize, step: usize) {
        view.add(&self.mesh(i, step), |_, _| i as u32);
    }

    /// How good each step is seen from one side: the share of what comes that is seen, how large that is, and what else counts.
    fn seen_from(&self, to: V, usual: f64) -> Vec<f64> {
        let to = unit(to).expect("a direction");
        let boxes: Vec<V> =
            (0..self.things.len()).filter_map(|i| bounds(&[&self.mesh(i, self.things[i].step)])).flat_map(|(a, b)| around(a, b)).collect();
        let eye = Eye::new(to, boxes.iter().copied(), ROUGH, 4.0);
        let mut there = View::with(eye, 1);
        let mut out = Vec::new();
        for (step, arrows) in self.arrows.iter().enumerate() {
            let new: Vec<usize> = (0..self.things.len()).filter(|i| self.things[*i].is_new(step)).collect();
            let mut alone = View::with(eye, 1);
            new.iter().for_each(|i| self.add(&mut alone, *i, step));
            let (mut all, mut seen) = (0.0, 0.0);
            for (a, b) in alone.seen.iter().zip(&there.seen) {
                let Some(a) = a else { continue };
                all += 1.0;
                seen += if b.is_none_or(|b| b.near < a.near + 1e-6) { 1.0 } else { 0.0 };
            }
            let shares = if all > 0.0 { seen / all } else { 0.0 };
            // A way that is seen from its side is a line, and one that comes from behind ends behind something.
            let sides = arrows.iter().filter_map(|a| unit([0, 1, 2].map(|i| a.to[i] - a.from[i]))).map(|way| {
                let toward = -dot(way, to);
                let flat = if toward.abs() > 0.88 { -0.6 } else { 0.0 };
                flat + if toward > 0.12 {
                    0.35
                } else if toward < -0.12 {
                    -0.35
                } else {
                    0.0
                }
            });
            let sides = sides.sum::<f64>() / arrows.len().max(1) as f64;
            // How much of the most that any box of its size could show: a disc from its edge is a line.
            let own: Vec<&Mesh> = new.iter().map(|i| &self.things[*i].mesh).collect();
            let large = bounds(&own).map_or(0.0, |(a, b)| {
                let s = [0, 1, 2].map(|i| (b[i] - a[i]) * eye.scale);
                let most = (s[0] * s[1]).max(s[1] * s[2]).max(s[0] * s[2]).max(1.0);
                (seen / most).min(1.0)
            });
            out.push(shares + 0.35 * large + sides + usual);
            let came = (0..self.things.len()).filter(|i| self.things[*i].step == step);
            came.for_each(|i| there.add(&self.things[i].mesh, |_, _| i as u32));
        }
        out
    }

    /// Which of the ways of looking each step is drawn from.
    fn chosen(&self, eyes: &[V]) -> Vec<usize> {
        /// Whoever follows the steps shall not have to turn the thing for little.
        const SAME: f64 = 0.18;
        // From above and ahead people know things best.
        let usual = |i: usize| match i {
            0 => 0.1,
            1..8 => 0.05,
            8..16 => 0.0,
            _ => -0.12,
        };
        let scores: Vec<Vec<f64>> = std::thread::scope(|s| {
            let running: Vec<_> = eyes.iter().enumerate().map(|(i, to)| s.spawn(move || self.seen_from(*to, usual(i)))).collect();
            running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });
        let mut last = 0;
        let best = |step: usize| {
            let worth = |i: usize| scores[i][step] + if i == last { SAME } else { 0.0 };
            last = (1..eyes.len()).fold(0, |best, i| if worth(i) > worth(best) { i } else { best });
            last
        };
        (0..self.arrows.len()).map(best).collect()
    }

    /// What has to become glass for the most of what comes to be seen.
    fn glass(&self, step: usize, eye: Eye) -> Vec<usize> {
        /// So much of it is enough, and so many things of glass are the most.
        const ENOUGH: f64 = 0.7;
        const MOST: usize = 8;
        let rough = Eye { size: ROUGH, scale: eye.scale * ROUGH[0] as f64 / eye.size[0] as f64, ..eye };
        let mut alone = View::with(rough, 1);
        let new = |i: &usize| self.things[*i].is_new(step);
        (0..self.things.len()).filter(new).for_each(|i| self.add(&mut alone, i, step));
        let all = alone.seen.iter().flatten().count();
        let mut glass: Vec<usize> = Vec::new();
        while glass.len() < MOST {
            let mut there = View::with(rough, 1);
            let stands = |i: &usize| self.things[*i].is_there(step) && !new(i) && !glass.contains(i);
            (0..self.things.len()).filter(stands).for_each(|i| self.add(&mut there, i, step));
            let mut hides = vec![0usize; self.things.len()];
            for (a, b) in alone.seen.iter().zip(&there.seen) {
                if let (Some(a), Some(b)) = (a, b)
                    && b.near > a.near
                {
                    hides[b.of as usize] += 1;
                }
            }
            let hidden: usize = hides.iter().sum();
            if (all - hidden) as f64 >= ENOUGH * all as f64 {
                break;
            }
            // The first of the worst.
            let worst = (0..hides.len()).fold(0, |a, b| if hides[b] > hides[a] { b } else { a });
            glass.push(worst);
        }
        glass.sort_unstable();
        glass
    }

    fn picture(&self, step: usize, to: V) -> Picture {
        /// Smaller than this share of the whole, what comes is drawn from nearer.
        const NEAR: f64 = 0.4;
        /// Of what is around it so much is drawn as well.
        const AROUND: f64 = 2.6;
        const LEAST: f64 = 0.4;
        let shown = |i: &usize| self.things[*i].is_there(step);
        let new = |i: &usize| self.things[*i].is_new(step);
        let all: Vec<usize> = (0..self.things.len()).filter(shown).collect();
        let mut points: Vec<V> = all.iter().flat_map(|i| self.mesh(*i, step).corners).collect();
        let mut own: Vec<V> = all.iter().filter(|i| new(i)).flat_map(|i| self.mesh(*i, step).corners).collect();
        for a in &self.arrows[step] {
            points.extend([a.from, a.to]);
            own.extend([a.from, a.to]);
        }
        // Where nobody says to what something is done, all of it is meant.
        if own.is_empty() {
            own.clone_from(&points);
        }
        let whole = Eye::new(to, points.iter().copied(), SIZE, FREE);
        let span = |points: &[V], axis: V| {
            let at = points.iter().map(|p| dot(*p, axis));
            at.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)))
        };
        let [every, mine] = [&points, &own].map(|p| [span(p, whole.right), span(p, whole.up)]);
        let long = |r: &[(f64, f64); 2]| (r[0].1 - r[0].0).max(r[1].1 - r[1].0);
        let is_near = long(&mine) < NEAR * long(&every);
        let eye = if is_near {
            let half = (AROUND * long(&mine)).max(LEAST * long(&every)) / 2.0;
            let room = mine.map(|(a, b)| ((a + b) / 2.0 - half, (a + b) / 2.0 + half));
            whole.on(room, FREE)
        } else {
            whole
        };
        let glass = self.glass(step, eye);
        let mut view = View::new(eye);
        all.iter().filter(|i| !glass.contains(i)).for_each(|i| self.add(&mut view, *i, step));
        let clear = (!glass.is_empty()).then(|| {
            let mut clear = View::new(eye);
            glass.iter().for_each(|i| self.add(&mut clear, *i, step));
            clear
        });
        let mut pixels = view.draw(|of| self.colour(step, of), |_| PAPER, clear.as_ref());
        self.arrows[step].iter().for_each(|a| a.draw(&eye, &mut pixels));
        if is_near {
            self.corner(step, whole, eye, &all, &mut pixels);
        }
        Picture { png: encode_drawing(SIZE[0], SIZE[1], &pixels), glass: glass.into_iter().map(|i| self.things[i].path.clone()).collect() }
    }

    /// The whole in the corner where the least is lost, with a frame around what the large picture shows.
    fn corner(&self, step: usize, whole: Eye, eye: Eye, all: &[usize], pixels: &mut [Rgb]) {
        let share = (SMALL[0] as f64 / SIZE[0] as f64).min(SMALL[1] as f64 / SIZE[1] as f64);
        let small = Eye { size: SMALL, scale: whole.scale * share, ..whole };
        let mut view = View::new(small);
        all.iter().for_each(|i| self.add(&mut view, *i, step));
        let mut drawn = view.draw(|of| self.colour(step, of), |_| PAPER, None);
        let half = [0, 1].map(|k| eye.size[k] as f64 / 2.0 / eye.scale * small.scale);
        let middle = [
            (eye.middle[0] - small.middle[0]) * small.scale + SMALL[0] as f64 / 2.0,
            SMALL[1] as f64 / 2.0 - (eye.middle[1] - small.middle[1]) * small.scale,
        ];
        let on_frame = |x: f64, y: f64| {
            let far = [(x - middle[0]).abs() - half[0], (y - middle[1]).abs() - half[1]];
            far[0] < 1.0 && far[1] < 1.0 && (far[0] > -1.0 || far[1] > -1.0)
        };
        for (i, p) in drawn.iter_mut().enumerate() {
            let (x, y) = (i % SMALL[0], i / SMALL[0]);
            if on_frame(x as f64 + 0.5, y as f64 + 0.5) {
                *p = ARROW;
            }
            if x < 1 || y < 1 || x + 1 >= SMALL[0] || y + 1 >= SMALL[1] {
                *p = FRAME;
            }
        }
        let full = |left: usize, top: usize| {
            let at = (0..SMALL[0] * SMALL[1]).map(|i| pixels[(top + i / SMALL[0]) * SIZE[0] + left + i % SMALL[0]]);
            // What comes counts most.
            at.map(|p| {
                if p == PAPER {
                    0
                } else if p[2] < p[0] - 0.2 || p[0] < p[2] - 0.2 {
                    20
                } else {
                    1
                }
            })
            .sum::<usize>()
        };
        let [left, top] = [SIZE[0] - SMALL[0] - 1, SIZE[1] - SMALL[1] - 1];
        let corners = [[left, top], [1, top], [left, 1], [1, 1]];
        let [x, y] = corners.into_iter().min_by_key(|[x, y]| full(*x, *y)).unwrap_or([left, top]);
        for (i, p) in drawn.into_iter().enumerate() {
            pixels[(y + i / SMALL[0]) * SIZE[0] + x + i % SMALL[0]] = p;
        }
    }
}

impl Arrow {
    /// Over everything: where it ends may lie behind something.
    fn draw(&self, eye: &Eye, pixels: &mut [Rgb]) {
        let [a, b] = [self.from, self.to].map(|p| eye.sees(p)).map(|[x, y, _]| [x, y]);
        let way = [b[0] - a[0], b[1] - a[1]];
        let long = (way[0] * way[0] + way[1] * way[1]).sqrt();
        if long < 2.0 {
            return;
        }
        let way = way.map(|v| v / long);
        let (thick, head, wide, colour) =
            if self.screw { (1.3, 11.0, 5.5, if self.leaves { LEAVES } else { WAY }) } else { (5.0, 24.0, 15.0, ARROW) };
        let head = f64::min(head, 0.6 * long);
        // How far a point is outside of the arrow, along it and beside it.
        let outside = |p: [f64; 2]| {
            let q = [p[0] - a[0], p[1] - a[1]];
            let (on, beside) = (q[0] * way[0] + q[1] * way[1], (q[1] * way[0] - q[0] * way[1]).abs());
            let shaft = (beside - thick).max(-on).max(on - (long - head));
            // A line to a hole is dashed.
            let shaft = if self.screw && on.rem_euclid(10.0) > 6.0 { shaft.max(1.0) } else { shaft };
            let tip = (beside - wide * (long - on) / head).max(long - head - on);
            shaft.min(tip)
        };
        let halo = if self.screw { 1.2 } else { 2.5 };
        let reach = wide + halo + 1.0;
        let span = |k: usize| {
            let (low, high) = (a[k].min(b[k]) - reach, a[k].max(b[k]) + reach);
            (low.max(0.0) as usize)..((high.max(0.0) as usize) + 1).min(eye.size[k])
        };
        for y in span(1) {
            for x in span(0) {
                let far = outside([x as f64 + 0.5, y as f64 + 0.5]);
                let p = &mut pixels[y * eye.size[0] + x];
                for (edge, c) in [(halo, PAPER), (0.0, colour)] {
                    let cover = (edge - far + 0.5).clamp(0.0, 1.0) as f32;
                    *p = [0, 1, 2].map(|k| p[k] + (c[k] - p[k]) * cover);
                }
            }
        }
    }
}

/// One for every step.
pub fn pictures(a: &Assembled) -> Vec<Picture> {
    let scene = Scene::new(a);
    let eyes = eyes();
    let chosen = scene.chosen(&eyes);
    let at_once = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let mut out = Vec::new();
    for some in (0..chosen.len()).collect::<Vec<_>>().chunks(at_once) {
        out.extend(std::thread::scope(|s| {
            let running: Vec<_> = some.iter().map(|i| s.spawn(|| scene.picture(*i, eyes[chosen[*i]]))).collect();
            running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect::<Vec<_>>()
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box with a room, something that ends up deep in it, a lid with two screws from above, a nut that sinks into the floor from below.
    const SOURCE: &str = r#"
solid Box { material "PLA"; box body 60mm x 40mm x 30mm; hole room 24mm in body.top depth 24mm; hole seat 6mm in body.bottom depth 5mm at 20mm 12mm
    hole screws 3.3mm in body.top depth 12mm at -24mm 0mm, 24mm 0mm }
solid Core { bought "a core" 10g; cylinder all 20mm x 8mm }
solid Lid { material "PLA"; box plate 60mm x 40mm x 4mm; hole screws 4.5mm in plate.top through at -24mm 0mm, 24mm 0mm }
solid Nut { bought "a nut" 1g; cylinder all 5.9mm x 4mm }
assembly Whole {
    put Box
    put Core at 0mm 0mm 6mm glued
    put Nut at 20mm 12mm 1mm from back z pressed
    put Lid at 0mm 0mm 30mm glued
    screws lid "M4" 10mm in Lid.screws
    do "Shake it." at Core
    out lid
}
device Lamp { net V 3.3V; net GND ground; V -- r: Res(1k) -- GND }
"#;

    fn whole() -> Assembled {
        let mut project = nihilo_lang::Project::detached();
        project.overlay.insert("hw/main.nhl".into(), SOURCE.into());
        let c = nihilo_lang::compile(&project);
        assert!(!c.diags.has_errors(), "{:#?}", c.diags.0);
        let solids: Vec<_> = c.solids.iter().map(|s| (s, nihilo_solid::build(s).unwrap())).collect();
        let (mut all, diags) = nihilo_solid::assemble(&c.assemblies, &solids.iter().map(|(a, b)| (*a, b)).collect::<Vec<_>>(), Vec::new());
        assert!(diags.0.is_empty(), "{:#?}", diags.0);
        all.remove(0)
    }

    /// Rows and columns of a picture where it has a colour of this kind.
    fn places(png: &[u8], is: impl Fn([u8; 3]) -> bool) -> Vec<[usize; 2]> {
        let mut d = png::Decoder::new(std::io::Cursor::new(png));
        d.set_transformations(png::Transformations::EXPAND);
        let mut r = d.read_info().unwrap();
        let mut bytes = vec![0; r.output_buffer_size().unwrap()];
        let info = r.next_frame(&mut bytes).unwrap();
        assert_eq!([info.width as usize, info.height as usize], SIZE);
        let all = bytes.as_chunks::<3>().0;
        all.iter().enumerate().filter(|(_, c)| is(**c)).map(|(i, _)| [i / SIZE[0], i % SIZE[0]]).collect()
    }

    fn orange([r, g, b]: [u8; 3]) -> bool {
        r > 140 && u32::from(r) * 3 > u32::from(g) * 4 && b < 90 && g > 80
    }

    fn red([r, g, b]: [u8; 3]) -> bool {
        r > 120 && g < 50 && b < 60
    }

    fn blue([r, _, b]: [u8; 3]) -> bool {
        b > 120 && r < 70
    }

    #[test]
    fn a_picture_shows_what_the_step_is_about() {
        let a = whole();
        let all = pictures(&a);
        assert_eq!(all.len(), a.steps.len());
        let glass: Vec<Vec<&str>> = all.iter().map(|p| p.glass.iter().map(String::as_str).collect()).collect();
        // The core lies deep in the room, so the walls become glass; what lies open needs none.
        assert_eq!(&glass[..5], [vec![], vec!["Box"], vec![], vec![], vec![]]);
        assert!(glass[5].contains(&"Lid"), "{glass:?}");
        for (i, p) in all.iter().enumerate() {
            let (new, screws) = (places(&p.png, orange).len(), places(&p.png, blue).len());
            println!("step {}: {new} orange, {screws} blue", i + 1);
            assert!(!(i == 4 || i == 6) == (new > 1500), "step {} has {new} orange pixels", i + 1);
            // Only what comes out is red.
            assert_eq!(places(&p.png, red).len() > 1500, i == 6, "step {}", i + 1);
            assert!(i != 4 || screws > 1500, "{screws} blue pixels");
        }
        assert!(pictures(&a).iter().zip(&all).all(|(a, b)| a.png == b.png), "the same steps give other pictures");
    }

    /// Screws and what sinks in stand before their holes, on the side that they come from, and the arrow ends in the hole.
    #[test]
    fn what_sinks_in_stands_before_its_hole() {
        let scene = Scene::new(&whole());
        let of = |step: usize| (0..scene.things.len()).filter(|i| scene.things[*i].step == step).collect::<Vec<_>>();
        let span = |i: &usize| {
            let (low, high) = bounds(&[&scene.mesh(*i, scene.things[*i].step)]).unwrap();
            [low[2], high[2]]
        };
        for t in &of(4) {
            // The lid ends at 34 mm, the holes begin there.
            assert!(scene.things[*t].is_screw && span(t)[0] > 34.0, "{:?}", span(t));
        }
        let ends: Vec<f64> = scene.arrows[4].iter().map(|a| a.to[2]).collect();
        assert!(ends.len() == 2 && ends.iter().all(|z| (24.0..34.0).contains(z)), "{ends:?}");
        assert!(of(2).iter().all(|t| !scene.things[*t].is_screw && span(t)[1] < 0.0), "the nut comes from below");
        // They come out the way they went in, and then they are not there.
        for a in &scene.arrows[6] {
            assert!(a.leaves && a.from[2] < 34.0 && a.to[2] > 34.0);
        }
        assert!(scene.arrows[6].len() == 2 && of(4).iter().all(|t| scene.things[*t].is_there(6) && !scene.things[*t].is_there(7)));
        // The core is too large for that and is drawn in its place.
        assert!(of(1).iter().all(|t| span(t) == [6.0, 14.0]));
        // Seen from where the screws come from.
        let chosen = scene.chosen(&eyes());
        assert!(eyes()[chosen[4]][2] > 0.0 && eyes()[chosen[2]][2] < 0.0, "{chosen:?}");
        // Later everything is where it belongs.
        let nut = scene.things.iter().position(|t| t.path == "Nut").unwrap();
        let (low, high) = bounds(&[&scene.mesh(nut, 3)]).unwrap();
        assert!((low[2] - 1.0).abs() < 1e-9 && (high[2] - 5.0).abs() < 1e-9);
    }
}
