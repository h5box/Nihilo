//! The device as what others are put together with: `put Lamp.board` in an `assembly`.

use crate::dressed;
use crate::known::take;
use crate::openings::{self, Behind};
use crate::solids::Made;
use crate::view::{self, Around, Beside};
use nihilo_geom::place;
use nihilo_ir::assembly::{AssemblySpec, Fast, PIECES, Put, Step};
use nihilo_ir::solid::{Material, Pose, SolidSpec};
use nihilo_ir::{Design, Diag, Diags, Face, Layout, NetId, PadKind, Plastic, Side};
use nihilo_mech::{Enclosure, Solid as Printed, placed};
use nihilo_motion::film::Skin;
use nihilo_solid::{Assembled, First, Mesh, Piece, Solid, device};
use std::collections::{BTreeMap, BTreeSet};

/// A device of which every part has its place.
#[derive(Clone, Copy)]
pub struct Placed<'a> {
    pub design: &'a Design,
    pub layout: &'a Layout,
    pub enclosure: Option<&'a Enclosure>,
}

pub fn mesh(s: &Printed) -> Mesh {
    let m = s.mesh();
    Mesh { corners: m.vertices.iter().map(|v| v.map(f64::from)).collect(), triangles: m.triangles }
}

fn part(name: &str, s: &Printed) -> Piece {
    Piece { name: name.into(), mesh: mesh(s), plate: false }
}

impl Placed<'_> {
    /// The plate and every part on it, a part as the box and the leads that the case makes room for, and what lies over it.
    fn board(&self) -> Vec<Piece> {
        let mut out = vec![Piece { name: String::new(), mesh: mesh(&crate::view::board(self.design, self.layout)), plate: true }];
        for item in placed(self.design, self.layout) {
            for b in item.blocks(0.0) {
                let mut s = Printed::new("part", "");
                s.add(b.low, b.high, &b.plan);
                out.push(part(item.path(), &s));
            }
        }
        out.extend(crate::view::loose(self.design).iter().map(|s| part(&s.name, s)));
        out
    }

    fn piece(&self, piece: &str) -> Vec<Piece> {
        let one = |s: &Printed| vec![part("", s)];
        match (piece, self.enclosure) {
            ("board", _) => self.board(),
            ("base", Some(e)) => one(&e.base),
            ("lid", Some(e)) => one(&e.lid),
            ("doors", Some(e)) => e.doors.iter().map(|p| part(&p.name, p)).collect(),
            ("buttons", Some(e)) => e.plungers.iter().map(|p| part(&p.name, p)).collect(),
            ("stand", Some(e)) => e.stand.iter().flat_map(one).collect(),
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

    /// The device with its case, if it has one.
    pub fn whole(&self) -> Assembled {
        self.ready(&self.design.name)
    }

    fn ready(&self, what: &str) -> Assembled {
        let bodies = match what.split_once('.') {
            Some((_, piece)) => self.piece(piece),
            None => {
                let whole = |piece: &str| {
                    let inner = move |p: Piece| {
                        let name = if p.name.is_empty() { piece.to_string() } else { format!("{piece}.{}", p.name) };
                        Piece { name, ..p }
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

/// An assembly beside a device that holds nothing of it: size and weight of the device cannot know what it stands for.
pub fn apart(specs: &[AssemblySpec], d: &Design) -> Option<Diag> {
    let a = specs.last().filter(|_| !has_device(specs))?;
    let text = format!(
        "no assembly has {} in it: its size is measured without {}, and what the assemblies put together is weighed on top of it",
        d.name, a.name
    );
    let help = format!(
        "`put {}` puts the device into an assembly, `put {0}.board` its board alone; a solid that only stands for them would count twice",
        d.name
    );
    Some(Diag::note("M019", text).at_opt(a.span.as_ref()).help(help))
}

/// What is wrong with the pieces, whatever place the parts get.
fn missing(specs: &[AssemblySpec], d: &Design) -> Diags {
    let lacks =
        |p: &&Put| d.enclosure.is_none() && ["base", "lid", "buttons", "doors", "stand"].iter().any(|x| p.what.ends_with(&format!(".{x}")));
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
    let (out, mut diags) = put_together(specs, all, d, there);
    out.iter().for_each(|a| diags.extend(a.uncovered(|_| true, &BTreeMap::new())));
    (out, diags)
}

/// The same without a word about what their skins do not cover.
pub fn put_together(specs: &[AssemblySpec], all: &[Made], d: Option<&Design>, there: Option<Placed>) -> (Vec<Assembled>, Diags) {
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
    if let Some(there) = there {
        diags.extend(Diags(out.iter().filter_map(|a| shorted(a, all, &there)).collect()));
        openings_of(&out, &there).into_iter().for_each(|(_, behind)| diags.extend(behind.said));
    }
    (out, diags)
}

/// What skins around the device have to leave open for its parts.
pub fn openings_of<'a>(together: &'a [Assembled], there: &Placed) -> Vec<(&'a Assembled, Behind)> {
    let skins = together.iter().filter_map(|a| Some((a, a.skin().filter(|_| !a.boards().is_empty())?)));
    skins.map(|(a, skin)| (a, openings::behind_device(there.design, there.layout, a, skin))).collect()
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
pub fn around(together: &[Assembled], all: &[Made], specs: &[AssemblySpec], there: &Placed) -> Beside {
    let Some((whole, beside)) = together.iter().rev().find_map(|a| Some((a, a.around_device()?))) else { return Beside::default() };
    let (ways, pieces) = ways(whole, all, specs, there, beside.iter().filter(|b| b.1.is_some()).count()).unzip();
    let mut ways = ways.map(|w| w.into_iter());
    // Screws go with what was put in last before them.
    let mut last = Vec::new();
    let one = |(name, solid, mut mesh): (&str, Option<usize>, Mesh)| {
        let coarse = (mesh.triangles.len() > dressed::MOST).then(|| name.to_string());
        if coarse.is_some() {
            let (thin, _) = Skin::thinned(&mesh.corners, &mesh.triangles, dressed::MOST);
            (mesh.corners, mesh.triangles) = (thin.corners_mm(), thin.faces());
        }
        let out = ways.as_mut().map(|ways| {
            if solid.is_some() {
                last = ways.next().unwrap_or_default();
            }
            last.clone()
        });
        Around {
            mesh: nihilo_mech::Mesh { vertices: mesh.corners.iter().map(|c| c.map(|v| v as f32)).collect(), triangles: mesh.triangles },
            metal: solid.and_then(|i| all.get(i)).is_none_or(|m| Plastic::named(&m.spec.material).is_none()),
            colour: solid.and_then(|i| all.get(i)).map(|m| m.spec.color.clone()).filter(|c| !c.is_empty()),
            coarse,
            out,
        }
    };
    Beside { solids: beside.into_iter().map(one).collect(), pieces: pieces.unwrap_or_default() }
}

/// The assemblies with the screws of the device, and with the device itself as one: closed it leaves in one piece as well, and comes apart outside.
fn with_screws(specs: &[AssemblySpec], device: &str, stands: Option<Side>) -> Vec<AssemblySpec> {
    // From above or below as the board lies there, a stand from the side that it is on.
    let towards = |axis: usize, up: bool| {
        [0, 1, 2].map(|i| {
            if i != axis {
                0.0
            } else if up {
                1.0
            } else {
                -1.0
            }
        })
    };
    let put_from = |piece: &str, places: Vec<Pose>, (axis, up): (usize, bool)| Put {
        name: piece.into(),
        what: format!("{device}.{piece}"),
        device: true,
        askew: Some(places[0].direction(towards(axis, up))),
        places,
        from: (axis, up),
        bends: Vec::new(),
        swung: None,
        tilted: false,
        fast: Fast::Loose,
        span: None,
    };
    let put = |piece: &str, places: Vec<Pose>, up: bool| put_from(piece, places, (2, up));
    let stand = |places: Vec<Pose>| {
        let from = match stands? {
            Side::Left => (0, false),
            Side::Right => (0, true),
            Side::Bottom => (1, false),
            Side::Top => (1, true),
        };
        Some(Step::Put(put_from("stand", places, from)))
    };
    let here = || vec![Pose::default()];
    let closed = [put("base", here(), true), put("board", here(), true), put("lid", here(), true), put("screws", here(), false)];
    let closed = AssemblySpec {
        name: device.into(),
        brief: String::new(),
        steps: closed.map(Step::Put).into_iter().chain(stand(here())).collect(),
        skin: None,
        span: None,
    };
    let base = format!("{device}.base");
    let one = |a: &AssemblySpec| {
        let mut steps = a.steps.clone();
        let at = steps.iter().rposition(|s| matches!(s, Step::Put(p) if p.device && !p.what.ends_with(".stand")));
        let has = steps.iter().any(|s| matches!(s, Step::Put(p) if p.device && p.what.ends_with(".stand")));
        let places = steps.iter().find_map(|s| if let Step::Put(p) = s { (p.what == base).then(|| p.places.clone()) } else { None });
        if let Some((at, places)) = at.zip(places) {
            steps.insert(at + 1, Step::Put(put("screws", places.clone(), false)));
            steps.extend(stand(places).filter(|_| !has));
        }
        AssemblySpec { steps, ..a.clone() }
    };
    std::iter::once(closed).chain(specs.iter().map(one)).collect()
}

/// The room that a piece of the device takes, with all that goes with it.
fn room(there: &Placed, piece: &str, buttons_alone: bool) -> Option<crate::apart::Ends> {
    let e = there.enclosure;
    let printed: Vec<&Printed> = match (piece, e) {
        ("base", Some(e)) => {
            let doors = e.doors.iter().filter(|p| !view::in_lid(p));
            [&e.base].into_iter().chain(e.plungers.iter().filter(|p| view::below(p))).chain(doors).collect()
        }
        ("lid", Some(e)) => {
            let buttons = e.plungers.iter().filter(|p| !buttons_alone && !view::below(p));
            [&e.lid].into_iter().chain(buttons).chain(e.doors.iter().filter(|p| view::in_lid(p))).collect()
        }
        ("buttons", Some(e)) => e.plungers.iter().filter(|p| !view::below(p)).collect(),
        ("stand", Some(e)) => e.stand.iter().collect(),
        _ => Vec::new(),
    };
    let join =
        |a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3])| ([0, 1, 2].map(|i| a.0[i].min(b.0[i])), [0, 1, 2].map(|i| a.1[i].max(b.1[i])));
    match (piece, e) {
        ("board", _) => device("board", there.piece("board")).bounds(),
        // Their heads lie in the floor or below it. As far as they are in the way of the case, they begin in its middle.
        ("screws", Some(e)) => {
            let all = view::screws(&there.design.board.holes, e);
            let (low, high) = all.iter().filter_map(Printed::bounds).reduce(join)?;
            Some(([low[0], low[1], (low[2] + high[2]) / 2.0], high))
        }
        _ => printed.into_iter().filter_map(Printed::bounds).reduce(join),
    }
}

/// How something goes away from the board, in the axes of the board.
type Way = Vec<[f64; 3]>;

/// How each of the solids beside the device goes away from its board, and how its own pieces do, by the order in which all of them were put
/// together. None if the solids are not `count`, or have no way.
fn ways(
    whole: &Assembled,
    all: &[Made],
    specs: &[AssemblySpec],
    there: &Placed,
    count: usize,
) -> Option<(Vec<Way>, BTreeMap<String, Way>)> {
    // As the source calls it, which need not be the name of the project.
    let name = of_device(specs).next()?.what.split('.').next()?;
    let own = format!("{name}.");
    let buttons_alone = of_device(specs).any(|p| p.what.ends_with(".buttons"));
    // Finer than anybody sees when it is apart.
    const ERROR_MM: f64 = 0.2;
    let shape = |name: &str| match name.strip_prefix(&own) {
        Some(piece) => room(there, piece, buttons_alone).map(crate::apart::box_of),
        None => {
            let mesh = all.iter().find(|m| m.spec.name == name)?.solid.mesh(ERROR_MM).ok()?;
            Some(mesh.triangles.iter().map(|t| t.map(|i| mesh.corners[i as usize])).collect::<Vec<_>>().into())
        }
    };
    let (solids, pieces) = crate::apart::ways_from(
        &|n| n.starts_with(&own),
        &whole.name,
        &with_screws(specs, name, there.design.enclosure.as_ref().and_then(|e| e.stands_on)),
        &shape,
    )?;
    let turned = |w: Way| w.into_iter().filter_map(|v| whole.way_of_device(v)).collect::<Way>();
    let pieces = pieces.into_iter().map(|(name, w)| (name[own.len()..].to_string(), turned(w))).collect();
    (solids.len() == count).then(|| (solids.into_iter().map(turned).collect(), pieces))
}

/// The solids that this picture does not show.
pub fn unseen(together: &[Assembled], all: &[Made]) -> Vec<String> {
    let shown: Vec<usize> = together
        .iter()
        .rev()
        .find_map(Assembled::around_device)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(_, solid, _)| solid)
        .collect();
    all.iter().enumerate().filter(|(i, _)| !shown.contains(i)).map(|(_, m)| m.spec.name.clone()).collect()
}

/// How far metal should stay away from bare contacts: solder stands up, prints warp, a plate is screwed on crooked. An estimate.
const NEAR_MM: f64 = 1.0;
/// Stiffer than any plastic and softer than any metal.
const METAL_MPA: f64 = 20e3;

/// Bare contacts of different nets with the same piece of metal right in front of them.
fn shorted(a: &Assembled, all: &[Made], there: &Placed) -> Option<Diag> {
    let (d, thick) = (there.design, there.design.board.thickness_mm);
    // What is bought may be of anything, unless `material` says of what; most of it is a bearing or a nut.
    let metal = |solid: Option<usize>| {
        solid.and_then(|i| all.get(i)).is_none_or(|m| match Material::named(&m.spec.material) {
            Some(of) => of.modulus_mpa > METAL_MPA,
            None => m.spec.stock.is_some(),
        })
    };
    let mut found: BTreeMap<&str, Vec<(f64, String, NetId)>> = BTreeMap::new();
    for board in a.boards() {
        for p in &there.layout.placements {
            for pad in d.footprint(p.part).pads.iter().filter(|p| p.kind != PadKind::Via) {
                let Some(pin) = d.pad_pin(p.part, pad) else { continue };
                let Some(net) = d.parts[p.part].pins[pin.pin] else { continue };
                for face in p.pad_faces(pad) {
                    // A lead ends beyond its pad.
                    let lead = if pad.drill.is_some() && *face != p.face { (d.body(p.part).leads_mm - thick).max(0.0) } else { 0.0 };
                    let (z, way) = if *face == Face::Top { (lead, 1.0) } else { (-thick - lead, -1.0) };
                    let shape = place::pad(p, pad);
                    let points = shape.polygon(0.05).into_iter().chain([shape.bounds().middle()]);
                    let nearest = points
                        .filter_map(|(x, y)| a.first(&board, [x, y, z], [0.0, 0.0, way]))
                        .filter_map(|(first, away)| match first {
                            First::Beside { name, solid } if away < NEAR_MM && metal(solid) => Some((away, name)),
                            _ => None,
                        })
                        .min_by(|a, b| a.0.total_cmp(&b.0));
                    if let Some((away, name)) = nearest {
                        found.entry(name).or_default().push((away, d.pin_path(pin), net));
                    }
                }
            }
        }
    }
    let (name, mut near) = found.into_iter().find(|(_, near)| near.iter().any(|x| x.2 != near[0].2))?;
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let other = near.iter().find(|x| x.2 != near[0].2)?;
    let text = format!(
        "{}: the metal of {name} is {:.2} mm away from the bare contact {} and {:.2} mm from {}: what makes it touch both is a short",
        a.name, near[0].0, near[0].1, other.0, other.1
    );
    let help = format!(
        "leave {NEAR_MM} mm at least, or `put` a sheet of plastic between them; of something bought that is plastic say so, `material \"PETG\"`"
    );
    Some(Diag::warning("M013", text).about(&near[0].1).about(&other.1).help(help))
}
