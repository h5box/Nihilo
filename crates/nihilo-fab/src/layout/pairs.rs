//! Lays signals that belong together side by side, before everything else is routed. What it
//! lays stays where it is; the router goes around it and joins what is left of the two nets.
//!
//! The two are searched as one line in their middle, see [`search`], and become two tracks
//! afterwards, see [`draw`]. On the way the one stays to the left of the other, so it is known
//! before from which side the pads at the other end can be reached.

mod draw;
mod field;
mod search;

use super::route::scene::{Kind, Role, Scene, Terminal};
use field::Field;
use nihilo_geom::classes::{PairForm, pair_form};
use nihilo_geom::{Point, Shape, place};
use nihilo_ir::{Copper, Design, NetId, NetKind, NetPair, Placement, RectMm, Track, Via};
use search::Search;

/// Ohms may be off by this part, as the rule check has it.
const SAME_OHMS: f64 = 0.1;
/// How often what could not be laid is tried before the others.
const ROUNDS: usize = 6;
/// Pads of one part that are farther apart than its closest two by this factor do not
/// belong together.
const NEIGHBOURS: f64 = 1.6;

/// What is laid.
#[derive(Clone, Debug, Default)]
pub struct Laid {
    pub tracks: Vec<Track>,
    /// Those of the pairs, and of ground beside them.
    pub vias: Vec<Via>,
}

/// How a pair runs in one layer.
#[derive(Clone, Copy, Debug)]
struct Form {
    layer: usize,
    width: f64,
    /// From the line in the middle to the middle of each track.
    half: f64,
}

/// Two pads next to each other, one of each net.
#[derive(Clone, Copy, Debug)]
struct Couple {
    /// Numbers in the scene.
    pads: [usize; 2],
    middle: Point,
    /// Towards the pad of the second net.
    across: Point,
    /// Between their middles.
    apart: f64,
}

/// One way that a pair has to go: from any couple of the first group to any of the second.
struct Job<'a> {
    pair: &'a NetPair,
    forms: Vec<Form>,
    from: Vec<Couple>,
    to: Vec<Couple>,
    mm: f64,
}

/// All pairs of the source that can be laid as such. The others are left to the router.
pub fn lay(d: &Design, s: &Scene, placements: &[Placement]) -> Laid {
    let body = |p: &Placement| {
        let b = d.body(p.part);
        let ((x, y, _), (w, h, _)) = (b.offset_mm, b.size_mm);
        let area = RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 };
        (d.board.copper(p.face).index(), place::rect(p, &area))
    };
    let covered: Vec<(usize, Shape)> = placements.iter().map(body).collect();
    let mut jobs: Vec<Job> = d.pairs.iter().flat_map(|p| jobs(d, s, p)).collect();
    // The short ones have the least choice.
    jobs.sort_by(|a, b| a.mm.total_cmp(&b.mm));
    let mut order: Vec<usize> = (0..jobs.len()).collect();
    let mut best: Option<(usize, Laid)> = None;
    for _ in 0..ROUNDS {
        let (laid, failed) = in_order(s, &covered, &jobs, &order);
        if best.as_ref().is_none_or(|(least, _)| failed.len() < *least) {
            best = Some((failed.len(), laid));
        }
        let before = order.clone();
        order.sort_by_key(|j| !failed.contains(j));
        if failed.is_empty() || order == before {
            break;
        }
    }
    best.map(|(_, laid)| laid).unwrap_or_default()
}

fn in_order(s: &Scene, covered: &[(usize, Shape)], jobs: &[Job], order: &[usize]) -> (Laid, Vec<usize>) {
    let (mut laid, mut failed) = (Laid::default(), Vec::new());
    for j in order {
        let field = Field::new(s, &laid);
        let job = &jobs[*j];
        let laid_by = |is_close: bool| {
            let way = Search { s, field: &field, covered, forms: &job.forms, nets: job.pair.nets, is_close }.best(&job.from, &job.to)?;
            draw::draw(s, &field, job.pair, &way)
        };
        match laid_by(false).or_else(|| laid_by(true)) {
            Some(more) => {
                laid.tracks.extend(more.tracks);
                laid.vias.extend(more.vias);
            }
            None => failed.push(*j),
        }
    }
    let mut pairs: Vec<&Job> = Vec::new();
    jobs.iter().for_each(|j| {
        if pairs.iter().all(|p| p.pair.nets != j.pair.nets) {
            pairs.push(j)
        }
    });
    pairs.into_iter().for_each(|j| cross(s, j, &mut laid));
    (laid, failed)
}

/// Where a pair comes to a part on one side and goes on from another, as with a protector, the pads
/// of each net are joined straight, below the part. Left to the router one of them might go around.
fn cross(s: &Scene, job: &Job, laid: &mut Laid) {
    let nets = job.pair.nets;
    for station in stations(s, nets) {
        let ends_at = |net: NetId, pad: usize| {
            let at = s.pads[pad].at;
            let near = |p: Point| length(minus(p, at)) < 1e-6;
            laid.tracks.iter().find(|t| t.net == net && (near(t.from) || near(t.to))).map(|t| t.layer)
        };
        let reached = |c: &&Couple| (0..2).all(|k| ends_at(nets[k], c.pads[k]).is_some());
        let used: Vec<&Couple> = station.iter().filter(reached).collect();
        let field = Field::new(s, laid);
        let mut more = Vec::new();
        for w in used.windows(2) {
            let layers = [ends_at(nets[0], w[0].pads[0]), ends_at(nets[0], w[1].pads[0])];
            let Some(form) = job.forms.iter().find(|f| layers.iter().all(|l| l.is_some_and(|l| l.index() == f.layer))) else { continue };
            let line = |k: usize| (s.pads[w[0].pads[k]].at, s.pads[w[1].pads[k]].at);
            let apart = (0..2).all(|k| w[0].pads[k] != w[1].pads[k]);
            if apart && (0..2).all(|k| field.takes_track(form.layer, nets[k], line(k), form.width)) {
                more.extend([0, 1].map(|k| Track {
                    net: nets[k],
                    layer: Copper(form.layer as u8),
                    width_mm: form.width,
                    from: line(k).0,
                    to: line(k).1,
                }));
            }
        }
        laid.tracks.extend(more);
    }
}

/// Layers in which a pair can run, and how: those with an unbroken plane of ground as their
/// closest neighbour. With two layers there is none; what counts then lies beside the tracks.
fn forms(s: &Scene, ohms: f64) -> Vec<Form> {
    let sheets = s.board.dielectrics();
    let layers = s.roles.len();
    let over_ground = |layer: usize| {
        let near = match (layer.checked_sub(1), Some(layer + 1).filter(|n| *n < layers)) {
            (Some(up), Some(_)) if sheets[up].mm < sheets[layer].mm => up,
            (_, Some(down)) => down,
            (up, None) => up.unwrap_or(0),
        };
        layers < 3 || s.roles[near] == Role::Ground
    };
    let usable = (0..layers).filter(|l| s.roles[*l] == Role::Signals && over_ground(*l));
    let form = |layer: usize| (layer, pair_form(s.board, Copper(layer as u8), ohms));
    let right = |(_, f): &(usize, PairForm)| (f.ohms / ohms - 1.0).abs() <= SAME_OHMS;
    usable.map(form).filter(right).map(|(layer, f)| Form { layer, width: f.width_mm, half: (f.width_mm + f.gap_mm) / 2.0 }).collect()
}

/// The ways that join all places where a pair ends or passes, the shortest ones.
fn jobs<'a>(d: &Design, s: &Scene, pair: &'a NetPair) -> Vec<Job<'a>> {
    if pair.nets.iter().any(|n| d.nets[*n].kind != NetKind::Signal) {
        return Vec::new();
    }
    let stations = stations(s, pair.nets);
    if stations.len() < 2 {
        return Vec::new();
    }
    let forms = forms(s, pair.ohms);
    let far = |a: usize, b: usize| {
        let all = stations[a].iter().flat_map(|x| stations[b].iter().map(move |y| length(minus(x.middle, y.middle))));
        all.fold(f64::INFINITY, f64::min)
    };
    let mut joined = vec![0];
    let mut out = Vec::new();
    while joined.len() < stations.len() {
        let open = (0..stations.len()).filter(|b| !joined.contains(b));
        let ways = open.flat_map(|b| joined.iter().map(move |a| (*a, b)));
        let (a, b) = ways.min_by(|x, y| far(x.0, x.1).total_cmp(&far(y.0, y.1))).expect("one is still open");
        joined.push(b);
        out.push(Job { pair, forms: forms.clone(), from: stations[a].clone(), to: stations[b].clone(), mm: far(a, b) });
    }
    out
}

/// Couples of pads, those of one part together. Where each net has a part of its own, as with
/// resistors in series, the two closest make a couple.
fn stations(s: &Scene, nets: [NetId; 2]) -> Vec<Vec<Couple>> {
    let of = |net: NetId| (0..s.pads.len()).filter(move |i| s.pads[*i].net == Some(net) && s.pads[*i].kind != Kind::Via);
    let part = |i: usize| s.pads[i].part;
    let mut parts: Vec<usize> = of(nets[0]).map(part).filter(|p| of(nets[1]).any(|i| part(i) == *p)).collect();
    parts.sort_unstable();
    parts.dedup();
    let mut out: Vec<Vec<Couple>> = Vec::new();
    for p in &parts {
        let on = |net: NetId| of(net).filter(|i| part(*i) == *p).collect::<Vec<_>>();
        let (first, second) = (on(nets[0]), on(nets[1]));
        let mut couples: Vec<Couple> = first.iter().flat_map(|a| second.iter().filter_map(|b| couple(s, *a, *b))).collect();
        let least = couples.iter().map(|c| c.apart).fold(f64::INFINITY, f64::min);
        couples.retain(|c| c.apart <= NEIGHBOURS * least);
        out.extend(Some(couples).filter(|c| !c.is_empty()));
    }
    let alone = |net: NetId| of(net).filter(|i| !parts.contains(&part(*i))).collect::<Vec<_>>();
    let (mut first, mut second) = (alone(nets[0]), alone(nets[1]));
    loop {
        let all = first.iter().flat_map(|a| second.iter().filter_map(|b| couple(s, *a, *b)));
        let Some(c) = all.min_by(|a, b| a.apart.total_cmp(&b.apart)) else { return out };
        first.retain(|i| part(*i) != part(c.pads[0]));
        second.retain(|i| part(*i) != part(c.pads[1]));
        out.push(vec![c]);
    }
}

fn couple(s: &Scene, a: usize, b: usize) -> Option<Couple> {
    let (p, q): (&Terminal, &Terminal) = (&s.pads[a], &s.pads[b]);
    let to = minus(q.at, p.at);
    let apart = length(to);
    let same_side = (0..s.roles.len()).any(|l| p.on.has(l) && q.on.has(l));
    (same_side && apart > 1e-6).then(|| Couple {
        pads: [a, b],
        middle: ((p.at.0 + q.at.0) / 2.0, (p.at.1 + q.at.1) / 2.0),
        across: (to.0 / apart, to.1 / apart),
        apart,
    })
}

fn minus(a: Point, b: Point) -> Point {
    (a.0 - b.0, a.1 - b.1)
}

/// `p`, and from there `by` along `way`.
fn along(p: Point, way: Point, by: f64) -> Point {
    (p.0 + by * way.0, p.1 + by * way.1)
}

fn dot(a: Point, b: Point) -> f64 {
    a.0 * b.0 + a.1 * b.1
}

/// Turned to the left by a right angle.
fn left(a: Point) -> Point {
    (-a.1, a.0)
}

/// No `hypot`: machines round it differently.
fn length(a: Point) -> f64 {
    dot(a, a).sqrt()
}
