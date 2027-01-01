//! What the links of a machine are made of: every solid at its place while all joints are at 0, and what somebody needs who
//! puts the whole together.

use crate::bare::{Bare, Skins};
use crate::openings::{self, Behind};
use crate::pieces;
use crate::sight;
use crate::solids::{self, Made};
use crate::steps::{self, Drawn};
use crate::words::Words;
use nihilo_ir::assembly::AssemblySpec;
use nihilo_ir::machine::{Link, Machine, Rod, Unit};
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::{Form, Loop, Outline, Pose, SolidSpec};
use nihilo_ir::{Design, Diag, Diags, PartClass};
use nihilo_lang::Bodies;
use nihilo_solid::{Assembled, Hard, Mass, Mesh, Solid};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// The source and the solids may differ by so much of the mass, and of the largest moment of inertia: its numbers are rounded.
const SAME: f64 = 0.02;
const SAME_INERTIA: f64 = 0.05;
const SAME_MM: f64 = 1.0;
/// Between a link and the same solid in the whole body. Printed parts are no more exact.
const APART_MM: f64 = 0.2;
/// How far triangles lie from a solid, and what two solids may share that only touch.
const ERROR_MM: f64 = 0.02;
const DEEP_MM: f64 = 0.1;
/// As the solid for a board is drawn before there is one, so far the board may look out of it: an estimate.
const STAND_IN_MM: f64 = 1.0;
/// Of what is larger than that so many are named.
const NAMED: usize = 6;

pub struct Frame {
    pub solids: Vec<Made>,
    pub together: Vec<Assembled>,
    /// Lines and numbers of the gears.
    pub gears: (String, serde_json::Value),
    /// Assemblies of the source of a machine itself, not of a package: whoever wrote them wants them put together.
    own: Vec<String>,
}

/// Everything that can be made, and what is wrong with it. What the skins of a machine's links do not cover, [`Frame::compared`] says.
pub fn made(b: &Bodies, m: Option<&Machine>) -> (Frame, Diags) {
    let (all, mut diags) = solids::made(&b.solids, &b.project);
    let (text, numbers, weak) = solids::gears(&b.gears, &b.solids);
    diags.extend(weak);
    diags.extend(solids::loose_screws(&b.solids, &b.assemblies, None));
    let (together, wrong) = pieces::put_together(&b.assemblies, &all, None, None);
    diags.extend(wrong);
    let of_link = |a: &&Assembled| m.is_some_and(|m| m.links.iter().any(|l| l.body.as_deref() == Some(&*a.name)));
    together.iter().filter(|a| !of_link(a)).for_each(|a| diags.extend(a.uncovered(|_| true, &BTreeMap::new())));
    let own = |a: &&AssemblySpec| a.span.as_ref().is_some_and(|s| !s.file.ends_with("package.nhl"));
    let own = b.assemblies.iter().filter(own).map(|a| a.name.clone()).collect();
    (Frame { solids: all, together, gears: (text, numbers), own }, diags)
}

/// Every rod of which the source says how thick it is, from ball to ball and without them: its name, and where it is while all joints are at 0.
pub fn rods(m: &Machine) -> Result<Vec<(String, Solid, Pose)>, Diag> {
    let zero = m.at_zero();
    let one = |r: &Rod| {
        let form = Form::Cylinder { radius: r.round_mm? / 2.0, height: r.length_mm };
        let name = format!("rod {}", r.name);
        let solid = nihilo_solid::build(&SolidSpec::new(&name, r.material.as_deref().unwrap_or("")).add("form", form, &[Pose::default()]));
        Some(solid.map(|solid| (name, solid, r.stands(&zero))))
    };
    m.rods.iter().filter_map(one).collect()
}

/// What there is of what: first the made, then the bought.
type Lists = [BTreeMap<String, usize>; 2];

/// What somebody puts together in the end: the machine, or each of its links.
fn whole_of(m: &Machine) -> Vec<&str> {
    match &m.body {
        Some(b) => vec![b],
        None => m.links.iter().filter_map(|l| l.body.as_deref()).collect(),
    }
}

impl Frame {
    fn assembled(&self, name: &str) -> Option<&Assembled> {
        self.together.iter().find(|a| a.name == name)
    }

    fn solid(&self, name: &str) -> Option<usize> {
        self.solids.iter().position(|m| m.spec.name == name)
    }

    fn mass(&self, name: &str) -> Option<Mass> {
        match self.assembled(name) {
            Some(a) => a.mass,
            None => solids::mass(self.solids.get(self.solid(name)?)?),
        }
    }

    /// The solids of a body, in its axes.
    fn places(&self, name: &str) -> Vec<(usize, Pose)> {
        match self.assembled(name) {
            Some(a) => a.solids_at(),
            None => self.solid(name).map(|i| (i, Pose::default())).into_iter().collect(),
        }
    }

    /// Of a link, each by its name and in its axes: solids without its skin, simple shapes if it has no body, boards and those of
    /// their parts of which the source says where they stand.
    pub fn bones(&self, m: &Machine, link: usize, error_mm: f64) -> Result<Vec<(String, Mesh)>, Diag> {
        let l = &m.links[link];
        let places = match l.body.as_deref() {
            Some(b) => self.assembled(b).map_or_else(|| self.places(b), Assembled::behind_skin),
            None => Vec::new(),
        };
        let mut out = Vec::new();
        for (i, at) in places {
            out.push((self.solids[i].spec.name.clone(), self.solids[i].solid.mesh(error_mm)?.placed(&at)));
        }
        if l.body.is_none() {
            for (i, s) in l.shapes.iter().enumerate() {
                let name = format!("{} {}", l.name, i + 1);
                let solid = nihilo_solid::build(&SolidSpec::new(&name, "").add("form", s.form.clone(), &[s.at]))?;
                out.push((name, solid.mesh(error_mm)?));
            }
        }
        for u in &m.units {
            if let Some((_, at)) = u.mount.as_ref().filter(|(on, _)| *on == link) {
                let d = &m.designs[u.design];
                out.extend(plate(d).map(|mesh| (u.name.clone(), mesh.placed(at))));
                out.extend(parts(u, d).into_iter().map(|t| (t.name, t.mesh.placed(at))));
            }
        }
        Ok(out)
    }

    fn lists(&self, name: &str) -> Lists {
        let mut out = Lists::default();
        match (self.assembled(name), self.solid(name)) {
            (Some(a), _) => [&a.made, &a.bought].into_iter().zip(&mut out).for_each(|(l, out)| out.extend(l.iter().cloned())),
            (None, Some(i)) => {
                let m = &self.solids[i];
                let (list, what) = m.spec.stock.as_ref().map_or((0, &m.spec.name), |s| (1, &s.what));
                out[list].insert(what.clone(), 1);
            }
            (None, None) => {}
        }
        out
    }

    /// Solids of a file of triangles, for which STEP has no surfaces.
    fn only_triangles(&self) -> Vec<&str> {
        self.solids.iter().filter(|m| !m.solid.is_exact()).map(|m| m.spec.name.as_str()).collect()
    }

    /// The machine as one STEP file, a group for each link. None if no link says what it is made of. What is only triangles is
    /// not in it.
    pub fn step(&self, m: &Machine) -> Result<Option<String>, Diag> {
        let rods = rods(m)?;
        let mut bodies: Vec<&Solid> = Vec::new();
        let new: Vec<Option<usize>> = (self.solids.iter())
            .map(|m| {
                bodies.push(m.solid.is_exact().then_some(&m.solid)?);
                Some(bodies.len() - 1)
            })
            .collect();
        let exact = |all: Vec<(usize, Pose)>| all.into_iter().filter_map(|(i, at)| Some((new[i]?, at))).collect::<Vec<_>>();
        let group = |(l, at): (&Link, Pose)| Some((l.name.clone(), at, exact(self.places(l.body.as_ref()?))));
        let mut groups: Vec<_> = m.links.iter().zip(m.at_zero()).filter_map(group).filter(|g| !g.2.is_empty()).collect();
        if groups.is_empty() {
            return Ok(None);
        }
        for (name, solid, at) in &rods {
            bodies.push(solid);
            groups.push((name.clone(), *at, vec![(bodies.len() - 1, Pose::default())]));
        }
        Solid::scene(&m.name, &bodies, &groups).map(Some)
    }

    /// Where the solids are not what the machine is computed with.
    pub fn compared(&self, m: &Machine) -> Diags {
        let mut out = Diags::default();
        for l in m.links.iter().filter(|l| l.weighed.is_none()) {
            let Some((name, own)) = l.body.as_ref().and_then(|b| Some((b, self.mass(b)?))) else { continue };
            let far = (0..3).map(|i| (l.centre_mm[i] - own.centre_mm[i]).powi_(2)).sum::<f64>().sqrt();
            let most = own.inertia.iter().fold(0.0_f64, |a, b| a.max(b.abs()));
            let turns = (0..6).map(|i| (l.inertia[i] - own.inertia[i]).abs()).fold(0.0, f64::max);
            if (l.mass_kg - own.kg).abs() > SAME * own.kg || far > SAME_MM || turns > SAME_INERTIA * most {
                let text = format!("link {} is not as heavy as {name}, or not in the same place: {name} has {}", l.name, numbers(&own));
                out.push(Diag::warning("J018", text).about(&l.name).at_opt(l.origin.as_ref()).help(format!("write `{}`", numbers(&own))));
            }
        }
        if let Some(whole) = &m.body
            && m.links.iter().all(|l| l.body.is_some() || self.is_not_ours(m, l))
        {
            out.0.extend(self.whole(m, whole));
        }
        out.0.extend(m.units.iter().filter_map(|u| self.stands_in(m, u)));
        out.0.extend(m.units.iter().filter_map(|u| self.holds(m, u)));
        out.extend(self.behind_skins(m));
        for a in self.together.iter().filter(|a| m.links.iter().any(|l| l.body.as_deref() == Some(&*a.name))) {
            out.extend(sight::judge(m, a, &self.stand_ins(m, &a.name)));
        }
        out
    }

    /// Whether the body of a link, if it has one, could be made.
    fn is_there(&self, m: &Machine, link: usize) -> bool {
        m.links[link].body.as_ref().is_none_or(|b| self.assembled(b).is_some() || self.solid(b).is_some())
    }

    /// Of the solids in this body those that hold the place of a board.
    fn stand_ins(&self, m: &Machine, body: &str) -> Vec<usize> {
        let on = |u: &&Unit| u.mount.as_ref().is_some_and(|(l, _)| m.links[*l].body.as_deref() == Some(body));
        m.units.iter().filter(on).filter_map(|u| self.solid(u.stand_in.as_ref()?)).collect()
    }

    /// What is wrong with the solid that holds the place of a board: the board is not there, or it is no such solid.
    fn stands_in(&self, m: &Machine, u: &Unit) -> Option<Diag> {
        let name = u.stand_in.as_ref()?;
        let wrong = |text: String, help: &str| Some(Diag::error("M009", text).about(&u.name).at_opt(u.origin.as_ref()).help(help));
        let Some((link, at)) = &u.mount else {
            return wrong(format!("{name} stands in for {}, which is on no link", u.name), "say where the board is: `on LINK at ..`");
        };
        if !self.is_there(m, *link) {
            return None;
        }
        let link = &m.links[*link];
        let which = self.solid(name).filter(|i| self.solids[*i].spec.stock.is_some());
        let there: Vec<Pose> =
            link.body.iter().flat_map(|b| self.places(b)).filter(|(i, _)| Some(*i) == which).map(|(_, pose)| pose).collect();
        let Some(which) = which.filter(|_| !there.is_empty()) else {
            let text = format!("no solid {name} that is bought is in the body of {}, to stand in for {}", link.name, u.name);
            return wrong(text, "`stand-in` names a solid with `bought \"..\" 90g` that the assembly of the link has where the board goes");
        };
        let (low, high) = self.solids[which].solid.bounds().unwrap_or_default();
        let d = &m.designs[u.design];
        // How far a corner of something on the board is out of the box around the solid.
        let out_of = |mesh: &Mesh, pose: &Pose| {
            let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|a| pose.direction(a));
            let far = |p: &[f64; 3]| {
                let p = at.point(*p);
                let own = axes.map(|a| (0..3).map(|i| a[i] * (p[i] - pose.at_mm[i])).sum::<f64>());
                (0..3).map(|i| (low[i] - own[i]).max(own[i] - high[i])).fold(0.0, f64::max)
            };
            mesh.corners.iter().map(far).fold(0.0, f64::max)
        };
        let board = plate(d)?;
        let (mm, pose) = there.iter().map(|pose| (out_of(&board, pose), pose)).min_by(|a, b| a.0.total_cmp(&b.0))?;
        if mm > STAND_IN_MM {
            let text =
                format!("the board of {} is {mm:.1} mm outside of {name}, which stands in for it in the body of {}", u.name, link.name);
            return wrong(text, "put both in the same place: what the assembly was looked at with is the solid, not the board");
        }
        let mut larger: Vec<(f64, String)> = parts(u, d).into_iter().map(|t| (out_of(&t.mesh, pose), t.name)).collect();
        larger.retain(|x| x.0 > STAND_IN_MM);
        larger.sort_by(|a, b| b.0.total_cmp(&a.0));
        let told: Vec<String> = larger.iter().take(NAMED).map(|(mm, name)| format!("{name} by {mm:.1} mm")).collect();
        let more = if larger.len() > NAMED { format!(" and {} more", larger.len() - NAMED) } else { String::new() };
        let text = format!("{name}, which stands in for {}, is smaller than that: beyond it reach {}{more}", u.name, told.join(", "));
        let help = "make the solid larger: whether the board gets to its place was looked at with that, not with these parts";
        (!larger.is_empty()).then(|| Diag::warning("M009", text).about(&u.name).at_opt(u.origin.as_ref()).help(help))
    }

    /// What is wrong with the solid that is said to hold a board: it is nowhere near it.
    fn holds(&self, m: &Machine, u: &Unit) -> Option<Diag> {
        let by = &u.held.as_ref()?.by;
        let (text, help) = match &u.mount {
            None => (format!("{by} holds {}, which is on no link", u.name), "say where the board is: `on LINK at ..`"),
            Some((link, _)) if !self.is_there(m, *link) => return None,
            Some((link, _)) => {
                let body = m.links[*link].body.as_deref();
                let all = body.map(|b| self.places(b)).unwrap_or_default();
                // An assembly in it is there with all its solids.
                let its = self.places(by);
                let there = body == Some(by) || !its.is_empty() && its.iter().all(|(i, _)| all.iter().any(|(other, _)| other == i));
                if there {
                    return None;
                }
                let text = format!("{by}, which holds the board of {}, is not in the body of {}", u.name, m.links[*link].name);
                (text, "`held by` names a solid that the assembly of the link puts in, or the body of the link itself")
            }
        };
        Some(Diag::error("M009", text).about(&u.name).at_opt(u.origin.as_ref()).help(help))
    }

    fn body_of(&self, m: &Machine, link: usize) -> Option<&Assembled> {
        m.links[link].body.as_deref().and_then(|b| self.assembled(b))
    }

    /// Links whose body has a skin: whether its solids and boards lie behind that or behind the skin of another link, and the boards
    /// in nothing.
    fn behind_skins(&self, m: &Machine) -> Diags {
        let mut out = Diags::default();
        for (_, behind) in self.openings(m) {
            out.extend(behind.said);
        }
        let skins = Skins::new(m, |l| self.body_of(m, l));
        // What another skin may cover.
        let mut bare: Vec<Bare> = Vec::new();
        // What only its own skin can cover, by the body of each link.
        let mut alone: Vec<(&Assembled, Vec<usize>)> = Vec::new();
        for link in 0..m.links.len() {
            let Some((body, skin)) = self.body_of(m, link).and_then(|a| Some((a, a.skin()?))) else { continue };
            let one = |b: &nihilo_solid::Bare| Bare {
                link,
                what: format!("{}.{}", body.name, b.path),
                name: b.path.split('.').next().unwrap_or(&b.path).into(),
                is_solid: true,
                openings_mm: skin.openings_mm,
                mesh: b.mesh.clone(),
                origin: skin.span.as_ref(),
            };
            // The board itself is looked at below.
            let stand_ins = self.stand_ins(m, &body.name);
            let real = body.bare().iter().enumerate().filter(|(_, b)| !b.solid.is_some_and(|i| stand_ins.contains(&i)));
            let (theirs, own): (Vec<_>, Vec<_>) = real.map(|(i, b)| (i, one(b))).partition(|(_, b)| skins.may_cover(b));
            alone.push((body, own.into_iter().map(|o| o.0).collect()));
            bare.extend(theirs.into_iter().map(|x| x.1));
        }
        // Of the boards what lies behind an opening that is too wide, by the body.
        let mut open: BTreeMap<&str, BTreeMap<usize, Vec<[String; 2]>>> = BTreeMap::new();
        for u in &m.units {
            let Some((link, at)) = &u.mount else { continue };
            let Some((body, skin)) = self.body_of(m, *link).and_then(|a| Some((a, a.skin()?))) else { continue };
            let d = &m.designs[u.design];
            let mut things: Vec<Thing> = plate(d)
                .map(|mesh| Thing { name: u.name.clone(), what: format!("the board of {}", u.name), mesh, open: false })
                .into_iter()
                .collect();
            things.extend(parts(u, d));
            let stand_ins = self.stand_ins(m, &body.name);
            let others: Vec<(Hard, Pose, &str)> = (body.solids_at().into_iter())
                .filter(|(i, _)| !stand_ins.contains(i))
                .filter_map(|(i, pose)| {
                    Some((Hard::new(self.solids[i].solid.mesh(ERROR_MM).ok()?), pose, self.solids[i].spec.name.as_str()))
                })
                .collect();
            for t in things {
                let told = |code: &'static str, what: String, help: &str| {
                    Diag::error(code, format!("{} {what}", t.what)).about(&t.name).at_opt(u.origin.as_ref()).help(help)
                };
                let there = Hard::new(t.mesh.clone());
                let mut deepest: Option<(f64, [f64; 3], &str)> = None;
                for (other, pose, name) in &others {
                    let Some(c) = there.common(at, other, pose).filter(|c| c.thick_mm > DEEP_MM) else { continue };
                    if deepest.is_none_or(|d| c.thick_mm > d.0) {
                        deepest = Some((c.thick_mm, c.at_mm, name));
                    }
                }
                if let Some((mm, [x, y, z], name)) = deepest {
                    let what = format!("is {mm:.1} mm deep in {name} at {x:.1} {y:.1} {z:.1} of {}", body.name);
                    out.push(told("M009", what, "move the board (`on LINK at ..`), or make room for it in the skin or in what holds it"));
                }
                // What somebody presses or plugs in may look out.
                if t.open {
                    continue;
                }
                let mesh = t.mesh.placed(at);
                if let Some(o) = body.sticks_out(&mesh) {
                    let one = Bare {
                        link: *link,
                        what: t.what.clone(),
                        name: t.name.clone(),
                        is_solid: false,
                        openings_mm: skin.openings_mm,
                        mesh: mesh.clone(),
                        origin: u.origin.as_ref(),
                    };
                    if skins.may_cover(&one) {
                        bare.push(one);
                        continue;
                    }
                    if let Some(hollow) = body.hollow(&mesh) {
                        open.entry(&body.name).or_default().entry(hollow).or_default().push([t.what, u.name.clone()]);
                        continue;
                    }
                    let help = "move the board (`on LINK at ..`), or make the skin larger there; what lies behind an opening wider than `openings` of the `skin` counts as outside";
                    out.push(told("M017", format!("sticks out of the skin of {} {}", body.name, o.told()), help));
                }
            }
        }
        // Each opening is told once, with all that lies behind it. Two links may have the same body.
        let mut told: Vec<Diag> = Vec::new();
        for (body, own) in alone {
            for d in body.uncovered(|i| own.contains(&i), open.get(&*body.name).unwrap_or(&BTreeMap::new())).0 {
                if !told.contains(&d) {
                    told.push(d);
                }
            }
        }
        out.0.extend(told);
        // What a skin covers that cannot be put on nobody knows, and why it cannot has been said.
        if (0..m.links.len()).all(|l| self.is_there(m, l)) {
            out.extend(skins.judge(bare));
        }
        out
    }

    /// What the skins have to leave open for the boards behind them, by the name of the assembly.
    pub fn openings(&self, m: &Machine) -> Vec<(&Assembled, Behind)> {
        let is_body = |a: &&Assembled| m.links.iter().any(|l| l.body.as_deref() == Some(&*a.name));
        self.together
            .iter()
            .filter(is_body)
            .filter_map(|a| Some((a, openings::behind(m, a, a.skin()?, &self.stand_ins(m, &a.name)))))
            .collect()
    }

    /// Whether the drawing of the links and the body that somebody puts together are the same thing: the joints say where the
    /// links stand, the assembly says it once more.
    fn whole(&self, m: &Machine, whole: &str) -> Option<Diag> {
        let there = self.places(whole);
        let mut left: Vec<Option<&(usize, Pose)>> = there.iter().map(Some).collect();
        let mut worst: Option<(f64, String)> = None;
        let mut lacking: BTreeMap<&str, usize> = BTreeMap::new();
        for (l, at) in m.links.iter().zip(m.at_zero()) {
            for (which, own) in l.body.iter().flat_map(|b| self.places(b)) {
                let place = own.then(&at);
                let name = self.solids[which].spec.name.as_str();
                let near = left.iter().enumerate().filter_map(|(i, x)| x.filter(|x| x.0 == which).map(|x| (apart(&place, &x.1), i)));
                match near.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))) {
                    Some((mm, i)) => {
                        left[i] = None;
                        if worst.as_ref().is_none_or(|w| mm > w.0) {
                            worst = Some((mm, format!("{name} of link {}", l.name)));
                        }
                    }
                    None => *lacking.entry(name).or_default() += 1,
                }
            }
        }
        let list = |all: BTreeMap<&str, usize>| all.iter().map(|(name, n)| format!("{n} {name}")).collect::<Vec<_>>().join(", ");
        // What is bought and goes in last may hold a joint, and belongs to neither link.
        let mut more: BTreeMap<&str, usize> = BTreeMap::new();
        for (which, _) in left.into_iter().flatten().filter(|x| self.solids[x.0].spec.stock.is_none()) {
            *more.entry(self.solids[*which].spec.name.as_str()).or_default() += 1;
        }
        let what = match (lacking.is_empty(), more.is_empty(), worst) {
            (false, ..) => format!("the links have {} that {whole} has not", list(lacking)),
            (_, false, _) => format!("{whole} has {} that no link has", list(more)),
            (_, _, Some((mm, name))) if mm > APART_MM => {
                format!("{name} stands {mm:.1} mm from where it is in {whole} while all joints are at 0")
            }
            _ => return None,
        };
        let help = "`body` of the machine is put together with all joints at 0, in the axes of the link that stands still";
        Some(Diag::warning("J019", what).at_opt(m.links.iter().find_map(|l| l.origin.as_ref())).help(help))
    }

    /// The last link is often a tool that somebody else brings: it says so by weighing something without a body.
    fn is_not_ours(&self, m: &Machine, l: &Link) -> bool {
        let id = m.links.iter().position(|x| x.name == l.name);
        l.body.is_none() && !m.joints.iter().any(|j| Some(j.parent) == id)
    }

    /// An assembly and those that are in it, however deep.
    fn within(&self, name: &str) -> BTreeSet<&str> {
        let mut out = BTreeSet::new();
        let mut open: Vec<&Assembled> = self.assembled(name).into_iter().collect();
        while let Some(a) = open.pop() {
            if out.insert(a.name.as_str()) {
                open.extend(a.within.iter().filter_map(|n| self.assembled(n)));
            }
        }
        out
    }

    fn lists_of(&self, whole: &[&str]) -> Lists {
        let mut lists = Lists::default();
        for name in whole {
            for (sum, own) in lists.iter_mut().zip(self.lists(name)) {
                own.into_iter().for_each(|(what, n)| *sum.entry(what).or_default() += n);
            }
        }
        lists
    }

    /// How many of each solid that is made go into one machine.
    pub fn counts(&self, m: &Machine) -> BTreeMap<String, usize> {
        let [made, _] = self.lists_of(&whole_of(m));
        made
    }

    /// For whoever builds one machine: what to have at hand, and in which order it goes together.
    /// What is put together for this machine, each after what goes into it.
    pub fn order(&self, m: &Machine) -> Vec<&Assembled> {
        steps::order(&self.together, &whole_of(m))
    }

    /// Those that the source puts together and no link has, such as a stand or a hood beside the machine, with what goes into them.
    pub fn beside(&self, m: &Machine) -> Vec<&Assembled> {
        let links: Vec<&str> = m.links.iter().filter_map(|l| l.body.as_deref()).chain(whole_of(m)).collect();
        let known: Vec<&str> = steps::order(&self.together, &links).iter().map(|a| a.name.as_str()).collect();
        let own: Vec<&str> = self.own.iter().map(String::as_str).filter(|n| !known.contains(n)).collect();
        steps::order(&self.together, &own).into_iter().filter(|a| !known.contains(&a.name.as_str())).collect()
    }

    /// All files about how it is put together, by their names beside each other.
    pub fn steps(&self, m: &Machine, english: &Words, other: Option<&Words>) -> Vec<(String, Vec<u8>)> {
        let order = self.order(m);
        let beside = self.beside(m);
        let drawn = Drawn::new(&[&order[..], &beside].concat());
        let sheet = ("machine.md".to_string(), self.sheet(m, &drawn).into_bytes());
        [sheet].into_iter().chain(steps::pages(&drawn, &m.name, &order, &beside, english, other)).collect()
    }

    pub fn sheet(&self, m: &Machine, drawn: &Drawn) -> String {
        let whole = whole_of(m);
        let lists = self.lists_of(&whole);
        let mut s = format!("# Putting {} together\n\nFor one machine.\n", m.name);
        let [made, bought] = &lists;
        if !made.is_empty() {
            s += "\n## To be made\n\n| Pieces | What | How | Size mm | File |\n| ---: | --- | --- | --- | --- |\n";
            for (name, n) in made {
                let Some(m) = self.solid(name).map(|i| &self.solids[i]) else { continue };
                let size = solids::size(m).map(|v| format!("{v:.1}")).join(" x ");
                let step = if m.solid.is_exact() { format!("`{name}.step`, ") } else { String::new() };
                let _ = writeln!(s, "| {n} | {name} | {} | {size} | {step}`{name}.stl` |", solids::how(m));
            }
        }
        if !bought.is_empty() {
            s += "\n## To be bought\n\nBeside what stands on the boards. Nobody has looked up what it costs.\n\n| Pieces | What |\n| ---: | --- |\n";
            bought.iter().for_each(|(name, n)| s += &format!("| {n} | {name} |\n"));
        }
        s += &steps::screw_table(&self.order(m));
        if !m.units.is_empty() {
            s += "\n## Boards\n\n| Unit | Device | On | Middle of its underside, mm | Holes for |\n| --- | --- | --- | --- | --- |\n";
            for u in &m.units {
                let (on, at) = match &u.mount {
                    Some((l, p)) => (m.links[*l].name.as_str(), p.at_mm.map(|v| format!("{}", round(v))).join(" ")),
                    None => ("nothing, says the source", String::new()),
                };
                let _ = writeln!(s, "| {} | {} | {on} | {at} | {} |", u.name, m.places[u.design], holes(&m.designs[u.design]));
            }
        }
        if !m.cables.is_empty() {
            s += "\n## Cables\n\n| Cable | From | To | Length mm | Wires | Over the joints |\n| --- | --- | --- | ---: | --- | --- |\n";
            for c in &m.cables {
                let over: Vec<&str> = c.over.iter().map(|j| m.joints[*j].name.as_str()).collect();
                let mut wires: BTreeMap<String, usize> = BTreeMap::new();
                c.wires.iter().for_each(|w| *wires.entry(format!("{} mm2", round(w.section_mm2))).or_default() += 1);
                let wires: Vec<String> = wires.iter().map(|(w, n)| format!("{n} x {w}")).collect();
                let ends = [&c.from, &c.to].map(|e| e.parts.iter().map(|p| m.part_name(e.unit, *p)).collect::<Vec<_>>().join(", "));
                let _ = writeln!(
                    s,
                    "| {} | {} | {} | {} | {} | {} |",
                    c.name,
                    ends[0],
                    ends[1],
                    round(c.length_mm),
                    wires.join(", "),
                    over.join(" ")
                );
            }
        }
        s += "\n## Order\n";
        // What goes into something is put together before it.
        let parts: BTreeSet<&str> = whole.iter().flat_map(|w| self.within(w)).collect();
        let inside = |a: &Assembled| parts.contains(a.name.as_str());
        let mut steps = self.together.iter().filter(|a| inside(a)).peekable();
        if steps.peek().is_none() {
            s += "\nThe source has no `assembly` for it.\n";
        }
        for a in steps {
            let _ = writeln!(s, "\n### {}\n\nDirections are the axes of this one.\n", a.name);
            s += &drawn.list(a);
        }
        if m.body.is_none() && !m.joints.is_empty() {
            s += "\n### The joints\n\nThe source has no `body` of the whole machine, so no order is known.\n\n";
            for j in &m.joints {
                let _ = writeln!(s, "- `{}` joins `{}` to `{}`", j.name, m.links[j.child].name, m.links[j.parent].name);
            }
        }
        if !m.units.is_empty() {
            s += "\n### Boards and cables\n\n";
            if crate::labels::wanted(m) {
                s += "`wiring.html` has it as steps with a picture of who is joined to whom.\n\n";
            }
            for u in &m.units {
                if let Some((l, _)) = &u.mount {
                    let with = match holes(&m.designs[u.design]).as_str() {
                        "" => ", which has no holes for screws".into(),
                        some => format!(" with {some}, as long as what lies below asks"),
                    };
                    let _ = writeln!(s, "- Fix `{}` to `{}`{with}.", u.name, m.links[*l].name);
                }
            }
            for c in &m.cables {
                let how = match [&c.from, &c.to].map(|e| crate::cables::is_soldered(m, e)) {
                    [true, true] => format!("Solder `{}` in at both ends", c.name),
                    [false, false] => format!("Plug `{}` in at both ends", c.name),
                    _ => format!("Solder `{}` in at one end and plug it in at the other", c.name),
                };
                let _ = writeln!(s, "- {how}.");
            }
        }
        s += "\n## What nobody has worked out\n\n";
        s += "- What the screws of the boards go into, on which spacers, whether they can still go in when the links are together, and where the cables run.\n";
        s += "- `machine.step` has no screws, and nothing that is put in between two links to hold their joint.\n";
        let bare = self.only_triangles();
        if !bare.is_empty() {
            let _ = writeln!(s, "- Nor has it {}: their files are triangles, and STEP wants surfaces.", bare.join(", "));
        }
        s += "- Preload of bearings, torque of screws, glue.\n";
        s += "- How far the links bend, unless a solid has a `load`, and what the play of the joints makes of it at the end.\n";
        if m.units
            .iter()
            .any(|u| m.designs[u.design].parts.iter().enumerate().any(|(p, _)| m.designs[u.design].def(p).class == PartClass::Motor))
        {
            s += "- Motors that a board lists as its own and that sit in a link as a bought solid are in both lists: buy them once.\n";
        }
        s
    }
}

/// Something of a board that takes room, in the axes of its `mount`.
struct Thing {
    /// `hub/usb`
    name: String,
    what: String,
    mesh: Mesh,
    /// Somebody presses it, sees it or plugs something in.
    open: bool,
}

/// The parts of a board of which its source says where they stand, as the boxes and leads that a case makes room for.
fn parts(u: &Unit, d: &Design) -> Vec<Thing> {
    let to = openings::board(d);
    let one = |item: &nihilo_mech::Item| {
        let name = format!("{}/{}", u.name, item.path());
        let mut mesh = Mesh::default();
        for b in item.blocks(0.0) {
            let mut s = nihilo_mech::Solid::new("part", "");
            s.add(b.low, b.high, &b.plan);
            let more = pieces::mesh(&s);
            let first = mesh.corners.len() as u32;
            mesh.corners.extend(more.corners);
            mesh.triangles.extend(more.triangles.iter().map(|t| t.map(|i| i + first)));
        }
        Thing { what: name.clone(), name, mesh: mesh.placed(&to), open: !d.body(item.part).openings.is_empty() }
    };
    openings::known(d).0.iter().map(one).collect()
}

/// The bare board with the holes for its screws, in the axes of its `mount`: the middle of its underside. None if its outline is
/// no outline, which others say.
fn plate(d: &Design) -> Option<Mesh> {
    let b = &d.board;
    let [w, h] = [b.width_mm, b.height_mm];
    let corners: Vec<([f64; 2], f64)> = if b.outline.is_empty() {
        [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]].map(|p| (p, b.corner_mm)).to_vec()
    } else {
        b.outline.iter().map(|c| ([c.x_mm, c.y_mm], c.r_mm)).collect()
    };
    let holes = b.holes.iter().map(|h| Loop::circle([h.x_mm, h.y_mm], h.drill_mm / 2.0)).collect();
    let outline = Outline { outer: Loop::rounded(&corners).ok()?, holes };
    let form = Form::Prism { outline, height: b.thickness_mm };
    nihilo_solid::build(&SolidSpec::new("board", "").add("plate", form, &[Pose::at(-w / 2.0, -h / 2.0, 0.0)])).ok()?.mesh(ERROR_MM).ok()
}

/// What a board is screwed down with.
pub fn holes(d: &Design) -> String {
    let mut all: BTreeMap<String, usize> = BTreeMap::new();
    d.board.holes.iter().for_each(|h| *all.entry(format!("M{}", h.thread_mm)).or_default() += 1);
    all.iter().map(|(size, n)| format!("{n} screws {size}")).collect::<Vec<_>>().join(", ")
}

/// How far a point of a hand's breadth is from where it should be, mm.
fn apart(a: &Pose, b: &Pose) -> f64 {
    let far = |p: [f64; 3]| {
        let (a, b) = (a.point(p), b.point(p));
        (0..3).map(|i| (a[i] - b[i]).powi_(2)).sum::<f64>().sqrt()
    };
    [[0.0; 3], [50.0, 0.0, 0.0], [0.0, 50.0, 0.0]].map(far).into_iter().fold(0.0, f64::max)
}

/// As the source of a link says it: `mass 1760g; centre 0mm -0.1mm 76.6mm; inertia ..`
pub fn numbers(m: &Mass) -> String {
    let [x, y, z] = m.centre_mm.map(|v| format!("{}mm", round(v)));
    let inertia: Vec<String> = m.inertia.iter().map(|v| format!("{}kgm2", three(*v))).collect();
    // Grams, below 100 of them with a tenth: SAME is a share of the mass.
    let parts = if m.kg < 0.1 { 10.0 } else { 1.0 };
    format!("mass {}g; centre {x} {y} {z}; inertia {}", (m.kg * 1000.0 * parts).round() / parts, inertia.join(" "))
}

fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0 + 0.0
}

/// Three digits, and nothing where there is only rounding.
fn three(v: f64) -> f64 {
    if v.abs() < 1e-12 { 0.0 } else { format!("{v:.2e}").parse().unwrap_or(v) }
}

/// Lines for `check` and `solids`.
pub fn told(b: &Bodies, f: &Frame, hangs: bool) -> String {
    let mut s = solids::list(&f.solids, hangs) + &solids::not_looked_at(&f.solids, &b.assemblies, &f.together) + &f.gears.0;
    for a in &f.together {
        let _ = writeln!(
            s,
            "  {}: {}",
            a.name,
            a.mass.as_ref().map_or("something in it has no material, so its mass is unknown".into(), numbers)
        );
    }
    s
}
