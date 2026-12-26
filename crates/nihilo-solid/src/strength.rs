//! What a solid holds: the loads of its source, one after the other, on the grid of `fem`.

use crate::fem::{Bent, Elastic, Grid, Patch, V};
use crate::making::{Spot, spots};
use crate::rays::{Rays, add, cross, length, scale, sub};
use crate::screws::{self, Pull, ScrewsHold, Weakest};
use crate::{Mesh, Solid, build};
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::{Made, Material, Push, SolidSpec};
use nihilo_ir::{Diag, Diags};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// How far the triangles may lie from the solid: in the finest grid the corners between
/// coarser ones would count as notches.
const ERROR_MM: f64 = 0.002;
/// About so many cells in the solid.
const CELLS: f64 = 3000.0;
/// So many places are looked at closer, each in a box that reaches so many cells to every side,
/// with cells so many times finer.
const PLACES: usize = 3;
const BOX: f64 = 3.0;
const FINER: f64 = 2.0;
/// Below this a load is too much to be trusted, and below 1 the solid gives way.
const SAFE: f64 = 2.0;
/// The stress of the last two grids may differ by so much.
const SETTLED: f64 = 0.2;

/// What a load does.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Holds {
    pub load: String,
    /// So many times the load is what the material gives way at.
    pub safety: f64,
    /// The stress there: von Mises, or what pulls the layers apart.
    pub stress_mpa: f64,
    pub at_mm: [f64; 3],
    pub between_layers: bool,
    /// The point of the surface that moves farthest, and how far to each side.
    pub gives_at_mm: [f64; 3],
    pub gives_mm: [f64; 3],
    /// By which part the stress differs from that of a grid with cells twice as long.
    pub unsettled: f64,
    /// The screws that hold it, each group as if it were alone.
    pub screws: Vec<ScrewsHold>,
}

impl Holds {
    /// The farthest that a point of the surface moves.
    pub fn moves_mm(&self) -> f64 {
        length(self.gives_mm)
    }
}

/// Under every load alone; loads of one name act together. Too little is `M007`.
pub fn strength(spec: &SolidSpec, solid: &Solid) -> Result<(Vec<Holds>, Diags), Diag> {
    let mut diags = Diags::default();
    let mut out = Vec::new();
    let Some(first) = spec.loads.first() else { return Ok((out, diags)) };
    let refuse = |what: &str| Diag::error("M007", format!("{} {what}", spec.name)).about(&spec.name).at_opt(first.span.as_ref());
    let Some(material) = Material::named(&spec.material) else {
        return Err(refuse("has loads and no material").help("say what it is made of, for example `material \"PA12\"`"));
    };
    if material.is_soft() {
        let mut d = refuse(&format!("is of {}, which gives way like rubber: what its loads do to it is not computed", material.name));
        d.severity = nihilo_ir::Severity::Warning;
        return Err(d.help("take the loads out and try it, or let something stiff carry them"));
    }
    if spec.held.is_empty() {
        return Err(refuse("has loads and nothing that holds it").help("say which sides do not move, for example `hold foot.bottom`"));
    }
    let wanted = |on: &[String], span: Option<&nihilo_ir::Span>| -> Result<Vec<_>, Diag> {
        let one = |path: &String| {
            build::wanted(&spec.features, path)
                .map_err(|(what, help)| Diag::error("M007", format!("{} {what}", spec.name)).about(&spec.name).at_opt(span).help(help))
        };
        on.iter().map(one).collect()
    };
    let mut sides = vec![wanted(&spec.held, first.span.as_ref())?];
    for l in &spec.loads {
        sides.push(wanted(&l.on, l.span.as_ref())?);
    }
    let (mesh, faces, fits) = solid.marked(ERROR_MM, &sides)?;
    let owners: Vec<(usize, usize)> = faces.iter().map(|f| (0, *f)).collect();
    let (low, high) = solid.bounds()?;
    let elastic = Elastic { modulus: material.modulus_mpa, poisson: material.poisson };
    let layers = spec.made == Made::Printed && material.across_mpa < material.strength_mpa;

    let mut names: Vec<&str> = Vec::new();
    for l in &spec.loads {
        if !names.contains(&l.name.as_str()) {
            names.push(&l.name);
        }
    }
    let rays = Rays::new(&mesh);
    let grid = Grid::new(&rays, low, high, (solid.volume() / CELLS).cbrt_(), elastic);
    let margin = grid.least();
    let part = Part { mesh, owners, fits, rays, low, high, elastic, material, layers, margin, grips: Vec::new() };
    let all = part.surface(&grid);
    if let Some(i) = (0..part.fits.len()).find(|i| part.on(&all, *i).next().is_none()) {
        let span = spec.loads[i.saturating_sub(1)].span.as_ref();
        let d = Diag::error("M007", format!("a side that {} is held or loaded at is not there any more", spec.name));
        return Err(d.about(&spec.name).at_opt(span).help("a later feature took it away: name a side that is left"));
    }
    let grips = thinned(part.on(&all, 0), margin / 2.0).iter().map(|s| s.at).collect();
    let part = Part { grips, ..part };

    let answers = side_by_side(&names, |name| {
        let pulls: Vec<(usize, Traction)> = (spec.loads.iter().enumerate())
            .filter(|(_, l)| l.name == *name)
            .map(|(i, l)| (i + 1, Traction::new(l.push, &part.on(&all, i + 1).collect::<Vec<_>>())))
            .collect();
        part.under(name, &grid, &all, &pulls)
    });
    for (name, answer) in names.into_iter().zip(answers) {
        let mut h = answer.ok_or_else(|| {
            refuse(&format!("has no answer for the load {name}")).help("hold it at a larger side, or make its thinnest wall thicker")
        })?;
        let span = spec.loads.iter().find(|l| l.name == name).and_then(|l| l.span.as_ref());
        let [x, y, z] = h.at_mm;
        if h.safety < SAFE {
            let how = if h.between_layers { "pull its layers apart" } else { "load it" };
            let what = format!(
                "{} holds only {:.1} times the load {name}: {:.0} MPa {how} at {x:.1} {y:.1} {z:.1}, in {}",
                spec.name, h.safety, h.stress_mpa, material.name
            );
            let d = if h.safety < 1.0 { Diag::error("M007", what) } else { Diag::warning("M007", what) };
            let help = "make it thicker there, round the edge, or take a stronger material; twice the load is what it should hold";
            diags.push(d.about(&spec.name).at_opt(span).help(help));
        }
        // Far from the limit nobody needs to know it better.
        if h.unsettled > SETTLED && h.safety < 3.0 * SAFE {
            let what = format!(
                "the stress in {} under {name} is not certain: a finer grid changes it by {:.0} % at {x:.1} {y:.1} {z:.1}",
                spec.name,
                h.unsettled * 100.0
            );
            let help = "in a sharp inner corner the stress has no limit: round it; or a wall is thin for the size of the solid";
            diags.push(Diag::note("M007", what).about(&spec.name).at_opt(span).help(help));
        }
        let pulls: Vec<Pull> = (spec.loads.iter().enumerate())
            .filter(|(_, l)| l.name == name)
            .map(|(i, l)| {
                let at = Traction::new(l.push, &part.on(&all, i + 1).collect::<Vec<_>>()).middle;
                match l.push {
                    Push::Force(force) => Pull { force, at, moment: [0.0; 3] },
                    Push::Torque(nm) => Pull { force: [0.0; 3], at, moment: scale(nm, 1000.0) },
                }
            })
            .collect();
        for s in &spec.screwed {
            match screws::hold(spec, s, name, &pulls) {
                Ok(held) => {
                    diags.0.extend(too_weak(spec, &held).map(|d| d.at_opt(span)));
                    h.screws.push(held);
                }
                Err((what, help)) => {
                    diags.push(Diag::warning("M008", format!("{} {what}", spec.name)).about(&spec.name).at_opt(span).help(help));
                }
            }
        }
        out.push(h);
    }
    Ok((out, diags))
}

fn too_weak(spec: &SolidSpec, h: &ScrewsHold) -> Option<Diag> {
    if h.safety >= SAFE {
        return None;
    }
    let (gives, help) = match h.weakest {
        Weakest::Screw => ("a screw breaks", "take more screws, thicker ones, or spread them wider"),
        Weakest::Thread => ("a thread is torn out", "let the screws go deeper, spread them wider, or take a nut"),
        Weakest::Hole => ("a hole is crushed", "take more screws, spread them wider, or make the wall thicker"),
    };
    let what = format!(
        "the screws at {} of {} hold only {:.2} times the load {}: then {gives}, with {:.0} N along one and {:.0} N across one at that load",
        h.on, spec.name, h.safety, h.load, h.along_n, h.across_n
    );
    let d = if h.safety < 1.0 { Diag::error("M008", what) } else { Diag::warning("M008", what) };
    Some(d.about(&spec.name).help(help))
}

/// How hard a side is pulled at each of its points: a force spreads evenly, a torque grows with
/// the distance from the axis through the middle of its sides.
struct Traction {
    even: V,
    middle: V,
    /// Along the axis; its length is what the pull grows by with every millimetre.
    turning: V,
}

impl Traction {
    fn new(push: Push, on: &[&Spot]) -> Traction {
        let area: f64 = on.iter().map(|s| s.area).sum();
        let middle = scale(on.iter().fold([0.0; 3], |sum, s| add(sum, scale(s.at, s.area))), 1.0 / area);
        match push {
            Push::Force(n) => Traction { even: scale(n, 1.0 / area), middle, turning: [0.0; 3] },
            Push::Torque(nm) => {
                let axis = scale(nm, 1.0 / length(nm));
                let lever = |s: &Spot| length(cross(axis, sub(s.at, middle))).powi_(2) * s.area;
                let turning = scale(nm, 1000.0 / on.iter().map(|s| lever(s)).sum::<f64>());
                Traction { even: [0.0; 3], middle, turning }
            }
        }
    }

    fn at(&self, p: V) -> V {
        add(self.even, cross(self.turning, sub(p, self.middle)))
    }
}

#[derive(Clone, Copy)]
struct Worst {
    /// Part of what the material holds.
    used: f64,
    stress_mpa: f64,
    at: V,
    between_layers: bool,
}

/// All that stays the same from one load and one grid to the next.
struct Part {
    mesh: Mesh,
    /// Of each triangle; the second number is its face.
    owners: Vec<(usize, usize)>,
    /// Which faces are held, and then which each load acts on.
    fits: Vec<Vec<bool>>,
    rays: Rays,
    low: V,
    high: V,
    elastic: Elastic,
    material: Material,
    layers: bool,
    /// So near to what is held nobody looks: it cannot give way there, and the edge around it
    /// is stiffer than any real one.
    margin: f64,
    grips: Vec<V>,
}

impl Part {
    /// The surface within a grid.
    fn surface(&self, grid: &Grid) -> Vec<Spot> {
        let (low, high) = (grid.low, grid.high);
        let near = |t: &[u32; 3]| {
            let c = t.map(|i| self.mesh.corners[i as usize]);
            (0..3).all(|a| c.iter().any(|p| p[a] >= low[a] - 1e-9) && c.iter().any(|p| p[a] <= high[a] + 1e-9))
        };
        let (triangles, owners) = self.mesh.triangles.iter().zip(&self.owners).filter(|(t, _)| near(t)).unzip::<_, _, Vec<_>, Vec<_>>();
        let mesh = Mesh { corners: self.mesh.corners.clone(), triangles };
        let step = grid.least();
        let within = |s: &Spot| (0..3).all(|a| s.at[a] >= low[a] - 1e-9 && s.at[a] <= high[a] + 1e-9);
        spots(&mesh, &owners, step / 2.0).into_iter().filter(within).collect()
    }

    /// What of it is held, or loaded.
    fn on<'a>(&'a self, surface: &'a [Spot], side: usize) -> impl Iterator<Item = &'a Spot> {
        surface.iter().filter(move |s| self.fits[side][s.feature])
    }

    fn forces(&self, surface: &[Spot], pulls: &[(usize, Traction)]) -> Vec<Patch> {
        pulls.iter().flat_map(|(side, t)| self.on(surface, *side).map(|s| Patch { at: s.at, area: s.area, pull: t.at(s.at) })).collect()
    }

    fn grip(&self, surface: &[Spot], pull: V) -> Vec<Patch> {
        self.on(surface, 0).map(|s| Patch { at: s.at, area: s.area, pull }).collect()
    }

    fn under(&self, load: &str, grid: &Grid, all: &[Spot], pulls: &[(usize, Traction)]) -> Option<Holds> {
        let bent = grid.bend(&self.grip(all, [0.0; 3]), &self.forces(all, pulls), 1e-9)?;
        let moved = thinned(all.iter(), self.margin / 2.0).into_iter().filter_map(|s| Some((s.at, bent.moved(s.at)?)));
        let (gives_at_mm, gives_mm) = moved.max_by(|a, b| length(a.1).total_cmp(&length(b.1)))?;
        let found = self.worst(&bent, all, |_| true);
        // The whole is too coarse to know how high a peak is: look closer at the highest ones.
        let mut places: Vec<Worst> = Vec::new();
        for w in &found {
            let apart = places.iter().all(|p| length(sub(p.at, w.at)) > 2.0 * self.margin);
            if apart && places.len() < PLACES && w.used > found[0].used / 2.0 {
                places.push(*w);
            }
        }
        let look = |p: &Worst| {
            let grid = self.boxed(grid, p.at);
            let (found, at) = self.closer(&bent, &grid, p.at, pulls)?;
            Some((found, grid, at))
        };
        let mut worst: Option<(Worst, Grid, Vec<V>)> = None;
        for one in side_by_side(&places, look) {
            let (found, grid, at) = one?;
            if worst.as_ref().is_none_or(|w| found.used > w.0.used) {
                worst = Some((found, grid, at));
            }
        }
        // And at the worst once more, to see whether the stress has settled.
        let (coarse, grid, at) = worst?;
        let (fine, _) = self.closer(&Bent::new(&grid, at), &self.boxed(&grid, coarse.at), coarse.at, pulls)?;
        Some(Holds {
            load: load.into(),
            safety: 1.0 / fine.used,
            stress_mpa: fine.stress_mpa,
            at_mm: fine.at,
            between_layers: fine.between_layers,
            gives_at_mm,
            gives_mm,
            unsettled: (fine.used / coarse.used - 1.0).abs(),
            screws: Vec::new(),
        })
    }

    /// Finer cells for a box around a place.
    fn boxed(&self, old: &Grid, around: V) -> Grid {
        let reach = BOX * old.least();
        let from = [0, 1, 2].map(|i| (around[i] - reach).max(old.low[i]));
        let to = [0, 1, 2].map(|i| (around[i] + reach).min(old.high[i]));
        Grid::new(&self.rays, from, to, old.least() / FINER, self.elastic)
    }

    /// The same again in such a box, with sides that move as they do in the whole.
    fn closer(&self, bent: &Bent, grid: &Grid, around: V, pulls: &[(usize, Traction)]) -> Option<(Worst, Vec<V>)> {
        let surface = self.surface(grid);
        // Counted from how far the place itself moves, which causes no stress and would hide what does.
        let base = bent.moved(around)?;
        let mut holds = self.grip(&surface, scale(base, -1.0));
        for (at, area) in grid.cut_sides(&self.rays, self.low, self.high) {
            holds.push(Patch { at, area, pull: sub(bent.moved(at)?, base) });
        }
        let nearer = grid.bend(&holds, &self.forces(&surface, pulls), 1e-12)?;
        // The sides of the box are as rough as the grid that they are from.
        let reach = BOX / 2.0 * bent.grid.least();
        let found = *self.worst(&nearer, &surface, |s| (0..3).all(|i| (s.at[i] - around[i]).abs() < reach)).first()?;
        Some((found, nearer.at.iter().map(|v| add(*v, base)).collect()))
    }

    /// Where the material is used most, the worst first.
    fn worst(&self, bent: &Bent, surface: &[Spot], look: impl Fn(&Spot) -> bool) -> Vec<Worst> {
        let step = bent.grid.least();
        let free: Vec<&Spot> = (thinned(surface.iter().filter(|s| look(s)), step / 2.0).into_iter())
            .filter(|s| self.grips.iter().all(|h| length(sub(*h, s.at)) > self.margin))
            .collect();
        let parts: Vec<_> = free.chunks(free.len().div_ceil(4).max(1)).collect();
        let stresses = side_by_side(&parts, |part| part.iter().map(|s| bent.stress(s.at)).collect::<Vec<_>>());
        let mut out = Vec::new();
        for (s, stress) in free.iter().zip(stresses.into_iter().flatten()) {
            let Some([x, y, z, xy, xz, yz]) = stress else { continue };
            let shear = xz * xz + yz * yz;
            let mises = (((x - y).powi_(2) + (y - z).powi_(2) + (z - x).powi_(2)) / 2.0 + 3.0 * (xy * xy + shear)).sqrt();
            // Layers lie in x and y. What presses on them does not part them.
            let apart = if self.layers { (z.max(0.0).powi_(2) + 3.0 * shear).sqrt() } else { 0.0 };
            let (along, across) = (mises / self.material.strength_mpa, apart / self.material.across_mpa);
            let between_layers = across > along;
            let (used, stress_mpa) = if between_layers { (across, apart) } else { (along, mises) };
            if used.is_finite() && used > 0.0 {
                out.push(Worst { used, stress_mpa, at: s.at, between_layers });
            }
        }
        out.sort_by(|a, b| b.used.total_cmp(&a.used));
        out
    }
}

/// All at the same time, and the answers in their order.
fn side_by_side<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    std::thread::scope(|scope| {
        let running: Vec<_> = all.iter().map(|one| scope.spawn(|| work(one))).collect();
        running.into_iter().map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    })
}

/// The first in every cube of this size.
fn thinned<'a>(all: impl Iterator<Item = &'a Spot>, size: f64) -> Vec<&'a Spot> {
    let mut seen = BTreeSet::new();
    all.filter(|s| seen.insert(s.at.map(|v| (v / size).floor() as i64))).collect()
}
