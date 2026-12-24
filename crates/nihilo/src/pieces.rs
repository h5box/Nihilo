//! The device as what others are put together with: `put Lamp.board` in an `assembly`.

use crate::known::take;
use crate::solids::Made;
use crate::view::Around;
use nihilo_ir::assembly::{AssemblySpec, PIECES, Put, Step};
use nihilo_ir::solid::SolidSpec;
use nihilo_ir::{Design, Diag, Diags, Layout, Plastic};
use nihilo_mech::{Enclosure, Solid as Printed, placed};
use nihilo_solid::{Assembled, Mesh, Solid, device};
use std::collections::BTreeSet;

/// A device of which every part has its place.
#[derive(Clone, Copy)]
pub struct Placed<'a> {
    pub design: &'a Design,
    pub layout: &'a Layout,
    pub enclosure: Option<&'a Enclosure>,
}

type Bodies = Vec<(String, Mesh)>;

fn mesh(s: &Printed) -> Mesh {
    let m = s.mesh();
    Mesh { corners: m.vertices.iter().map(|v| v.map(f64::from)).collect(), triangles: m.triangles }
}

impl Placed<'_> {
    /// The plate and every part on it, a part as the box and the leads that the case makes room for.
    fn board(&self) -> Bodies {
        let mut out = vec![(String::new(), mesh(&crate::view::board(self.design, self.layout)))];
        for item in placed(self.design, self.layout) {
            for b in item.blocks(0.0) {
                let mut s = Printed::new("part", "");
                s.add(b.low, b.high, &b.plan);
                out.push((item.path().to_string(), mesh(&s)));
            }
        }
        out
    }

    fn piece(&self, piece: &str) -> Bodies {
        let one = |s: &Printed| vec![(String::new(), mesh(s))];
        match (piece, self.enclosure) {
            ("board", _) => self.board(),
            ("base", Some(e)) => one(&e.base),
            ("lid", Some(e)) => one(&e.lid),
            ("buttons", Some(e)) => e.plungers.iter().map(|p| (p.name.clone(), mesh(p))).collect(),
            _ => Vec::new(),
        }
    }

    /// Where its pieces begin and end, for whoever wants to put something beside them.
    pub fn reach(&self) -> Vec<(&'static str, [[f64; 2]; 3])> {
        let round = |v: f64| (v * 100.0).round() / 100.0 + 0.0;
        let one = |p: &'static str| {
            let (low, high) = device(p, self.piece(p)).bounds()?;
            Some((p, [0, 1, 2].map(|i| [round(low[i]), round(high[i])])))
        };
        PIECES.into_iter().filter_map(one).collect()
    }

    fn ready(&self, what: &str) -> Assembled {
        let bodies = match what.split_once('.') {
            Some((_, piece)) => self.piece(piece),
            None => {
                let whole = |piece: &str| {
                    let inner = move |(path, mesh): (String, Mesh)| match path.as_str() {
                        "" => (piece.to_string(), mesh),
                        path => (format!("{piece}.{path}"), mesh),
                    };
                    self.piece(piece).into_iter().map(inner).collect::<Vec<_>>()
                };
                PIECES.iter().flat_map(|p| whole(p)).collect()
            }
        };
        device(what, bodies)
    }
}

fn of_device(specs: &[AssemblySpec]) -> impl Iterator<Item = &Put> {
    specs.iter().flat_map(|a| &a.steps).filter_map(|s| match s {
        Step::Put(p) if p.device => Some(p),
        _ => None,
    })
}

pub fn has_device(specs: &[AssemblySpec]) -> bool {
    of_device(specs).next().is_some()
}

/// What is wrong with the pieces, whatever place the parts get.
fn missing(specs: &[AssemblySpec], d: &Design) -> Diags {
    let lacks = |p: &&Put| d.enclosure.is_none() && ["base", "lid", "buttons"].iter().any(|x| p.what.ends_with(&format!(".{x}")));
    let one = |p: &Put| {
        Diag::error("E030", format!("there is no {}: the device has no enclosure", p.what))
            .at_opt(p.span.as_ref())
            .help("write `enclosure { .. }` into the device, or put only its `.board`")
    };
    Diags(of_device(specs).filter(lacks).map(one).collect())
}

/// Names of the assemblies that wait for the places of the parts.
pub fn waiting(specs: &[AssemblySpec]) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for a in specs {
        let waits = |s: &Step| matches!(s, Step::Put(p) if p.device || out.contains(&p.what.as_str()));
        if a.steps.iter().any(waits) {
            out.push(&a.name);
        }
    }
    out
}

/// The assemblies of the source, step by step, and what is wrong with them. Those with the device in them are left out
/// as long as nobody knows where its parts are.
pub fn assembled(specs: &[AssemblySpec], all: &[Made], d: Option<&Design>, there: Option<Placed>) -> (Vec<Assembled>, Diags) {
    let mut diags = d.map(|d| missing(specs, d)).unwrap_or_default();
    let there = there.filter(|_| !diags.has_errors());
    let later: Vec<&str> = if there.is_some() { Vec::new() } else { waiting(specs) };
    // One whose solids could not be made cannot be looked at, nor what it is put into.
    let mut can: Vec<AssemblySpec> = Vec::new();
    for a in specs.iter().filter(|a| !later.contains(&a.name.as_str())) {
        let made = |what: &str| all.iter().any(|m| m.spec.name == what) || can.iter().any(|a| a.name == what);
        if a.steps.iter().all(|s| if let Step::Put(p) = s { p.device || made(&p.what) } else { true }) {
            can.push(a.clone());
        }
    }
    let parts: Vec<(&SolidSpec, &Solid)> = all.iter().map(|m| (&m.spec, &m.solid)).collect();
    let names: BTreeSet<&str> = of_device(&can).map(|p| p.what.as_str()).collect();
    let ready = there.iter().flat_map(|t| names.iter().map(|n| t.ready(n))).collect();
    let (out, wrong) = nihilo_solid::assemble(&can, &parts, ready);
    diags.extend(wrong);
    (out, diags)
}

/// All assemblies, once the board is known. `said` are the complaints that those without the device already got.
pub fn finished(specs: &[AssemblySpec], all: &[Made], there: Placed, said: &Diags, found: &mut Diags) -> Vec<Assembled> {
    let (out, mut wrong) = assembled(specs, all, Some(there.design), Some(there));
    wrong.0.retain(|d| !said.0.contains(d));
    found.extend(wrong);
    out
}

/// The enclosure for [`Placed`]; what is wrong with it is said where it is made.
pub fn enclosure(d: &Design, l: &Layout, found: &mut Diags) -> Option<Enclosure> {
    take(nihilo_mech::enclosure(d, l), found).flatten()
}

/// What the last assembly with the device in it puts beside it, for the page.
pub fn around(together: &[Assembled], all: &[Made]) -> Vec<Around> {
    let one = |(_, solid, mesh): (&str, Option<usize>, Mesh)| Around {
        mesh: nihilo_mech::Mesh { vertices: mesh.corners.iter().map(|c| c.map(|v| v as f32)).collect(), triangles: mesh.triangles },
        metal: solid.and_then(|i| all.get(i)).is_none_or(|m| m.spec.stock.is_some() || Plastic::named(&m.spec.material).is_none()),
    };
    together.iter().rev().find_map(Assembled::around_device).unwrap_or_default().into_iter().map(one).collect()
}
