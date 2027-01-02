//! What somebody plugs in, presses, sees or hears of a board, and whether the skin around it leaves that open.

use nihilo_geom::place;
use nihilo_ir::assembly::Skin;
use nihilo_ir::machine::{Machine, Unit};
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::Pose;
use nihilo_ir::{Design, Diag, Diags, Face, Layout, OpeningKind, PartId};
use nihilo_mech::{Item, placed};
use nihilo_solid::{Assembled, Mesh};

/// From one line that is looked along to the next.
const LINES_MM: f64 = 0.5;
/// Beside the outline nobody looks: a body subtracted by another program ends within this.
const EDGE_MM: f64 = 0.1;
/// Of the area of holes for air and sound so much has to be open: they are patterns. An estimate; those of our own cases have more.
const PATTERN: f64 = 0.2;
/// Of a hole for a lamp.
const LIGHT: f64 = 0.8;
/// How far a body to be cut out goes on behind the skin, so that no film stays.
const BEYOND_MM: f64 = 2.0;
/// Of a list so many are named.
const NAMED: usize = 6;

/// An opening that a part wants, as a straight body from the part outwards.
pub struct Wanted {
    /// `hub/usb`
    pub part: String,
    pub kind: OpeningKind,
    /// In the axes of the body of the link: where it begins, and three axes: across, across and outwards.
    pub at_mm: [f64; 3],
    pub axes: [[f64; 3]; 3],
    pub size_mm: (f64, f64),
    pub round: bool,
}

fn word(kind: OpeningKind) -> &'static str {
    match kind {
        OpeningKind::Plug => "plug",
        OpeningKind::Window => "window",
        OpeningKind::Button => "button",
        OpeningKind::Shaft => "shaft",
        OpeningKind::Light => "light",
        OpeningKind::Vent => "air",
        OpeningKind::Sound => "sound",
    }
}

impl Wanted {
    pub fn word(&self) -> &'static str {
        word(self.kind)
    }

    fn point(&self, a: f64, b: f64, out: f64) -> [f64; 3] {
        let [x, y, z] = self.axes;
        [0, 1, 2].map(|i| self.at_mm[i] + a * x[i] + b * y[i] + out * z[i])
    }

    /// Points of its outline, counter-clockwise as seen from outside.
    fn outline(&self, more: f64) -> Vec<[f64; 2]> {
        let (w, h) = (self.size_mm.0 / 2.0 + more, self.size_mm.1 / 2.0 + more);
        if !self.round {
            return vec![[-w, -h], [w, -h], [w, h], [-w, h]];
        }
        const CORNERS: u32 = 48;
        // Around the circle and not in it, so that nothing is left at its rim.
        let r = w / (std::f64::consts::PI / f64::from(CORNERS)).cos_();
        (0..CORNERS).map(|i| (std::f64::consts::TAU * f64::from(i) / f64::from(CORNERS)).sin_cos_()).map(|(s, c)| [r * c, r * s]).collect()
    }

    /// Where lines outwards begin that have to be free.
    fn lines(&self) -> Vec<[f64; 3]> {
        let (w, h) = (self.size_mm.0 / 2.0 - EDGE_MM, self.size_mm.1 / 2.0 - EDGE_MM);
        let steps = |half: f64| {
            let n = (2.0 * half / LINES_MM).ceil().max(1.0) as usize;
            (0..=n).map(move |i| -half + 2.0 * half * i as f64 / n as f64)
        };
        let all = steps(w).flat_map(|a| steps(h).map(move |b| [a, b]));
        all.filter(|[a, b]| !self.round || a * a + b * b <= w * w).map(|[a, b]| self.point(a, b, 0.0)).collect()
    }

    /// What to subtract from a skin that ends `far` from here.
    fn body(&self, far: f64) -> Mesh {
        let outline = self.outline(0.0);
        let n = outline.len() as u32;
        let corners = [0.0, far].iter().flat_map(|out| outline.iter().map(move |[a, b]| self.point(*a, *b, *out))).collect();
        let mut triangles = Vec::new();
        for i in 0..n {
            let j = (i + 1) % n;
            triangles.extend([[i, j, n + j], [i, n + j, n + i]]);
            if i > 0 && j > 0 {
                triangles.extend([[0, j, i], [n, n + i, n + j]]);
            }
        }
        Mesh { corners, triangles }
    }
}

/// The parts of a unit of which the source says where they stand, and the paths of those with openings of which it does not.
pub fn known<'a>(d: &'a Design) -> (Vec<Item<'a>>, Vec<PartId>) {
    let (mut places, mut lost) = (Vec::new(), Vec::new());
    for (part, _) in d.real_parts() {
        match place::fixed(d, part) {
            Some(p) => places.push(p),
            None if !d.body(part).openings.is_empty() => lost.push(part),
            None => {}
        }
    }
    (placed(d, &Layout { placements: places, ..Layout::default() }), lost)
}

/// From the axes of the board, whose z begins at its upper side, to those of its `mount`.
pub fn board(d: &Design) -> Pose {
    Pose::at(-d.board.width_mm / 2.0, -d.board.height_mm / 2.0, d.board.thickness_mm)
}

/// What a part wants open, in the axes of the link.
fn wanted(d: &Design, part: &str, item: &Item, mount: &Pose) -> Vec<Wanted> {
    let to = board(d).then(mount);
    let below = item.at.face == Face::Bottom;
    let one = |o: &nihilo_ir::Opening| {
        let (x, y) = item.opening_centre(o);
        // A shaft wants its way from the body on, not from its tip.
        let from = if o.kind == OpeningKind::Shaft { item.body.top_mm() } else { o.at_mm.2 };
        let z = if below { -d.board.thickness_mm - from } else { from };
        let up = if below { -1.0 } else { 1.0 };
        let axes = match item.plug_direction(o).filter(|_| o.kind == OpeningKind::Plug) {
            // Its width lies along the board, its height across.
            Some((a, b)) => [[-b, a, 0.0], [0.0, 0.0, 1.0], [a, b, 0.0]],
            None => {
                let (from, to) = (item.at.apply((0.0, 0.0)), item.at.apply((1.0, 0.0)));
                let (a, b) = (to.0 - from.0, to.1 - from.1);
                [[a, b, 0.0], [-b * up, a * up, 0.0], [0.0, 0.0, up]]
            }
        };
        let round = o.kind.is_round();
        Wanted {
            part: part.into(),
            kind: o.kind,
            at_mm: to.point([x, y, z]),
            axes: axes.map(|a| to.direction(a)),
            size_mm: o.clear_mm(),
            round,
        }
    };
    item.body.openings.iter().map(one).collect()
}

/// What the parts of a unit want open if no cable of the machine goes to them, for a board that is mounted there.
pub fn of_unit(m: &Machine, id: usize, mount: &Pose) -> Vec<Wanted> {
    let u = &m.units[id];
    let d = &m.designs[u.design];
    let items = known(d).0;
    items.iter().filter(|i| !is_cabled(m, id, i.part)).flat_map(|i| wanted(d, &format!("{}/{}", u.name, i.path()), i, mount)).collect()
}

pub fn is_cabled(m: &Machine, unit: usize, part: PartId) -> bool {
    m.cables.iter().any(|c| [&c.from, &c.to].iter().any(|e| e.has(unit, part)))
}

/// Whether a name of the source, `hub` or `hub/usb`, means this part.
fn means(name: &str, part: &str) -> bool {
    part.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '.']))
}

/// What a skin says about the boards behind it.
pub struct Behind {
    pub wanted: Vec<Wanted>,
    /// To be cut out of the skin, all of them in one file.
    pub cut: Mesh,
    pub said: Diags,
}

/// The openings of all boards on links with this body, in which some solids only hold the place of one.
pub fn behind(m: &Machine, body: &Assembled, skin: &Skin, stand_ins: &[usize]) -> Behind {
    let mut out = Behind { wanted: Vec::new(), cut: Mesh::default(), said: Diags::default() };
    let on = |u: &&Unit| u.mount.as_ref().is_some_and(|(l, _)| m.links[*l].body.as_deref() == Some(&*body.name));
    let mut names: Vec<String> = Vec::new();
    let mut seen: Vec<([f64; 3], String)> = Vec::new();
    for (id, u) in m.units.iter().enumerate().filter(|(_, u)| on(u)) {
        let Some((_, mount)) = &u.mount else { continue };
        let d = &m.designs[u.design];
        let name = |p: PartId| format!("{}/{}", u.name, d.parts[p].path);
        names.extend(d.real_parts().map(|(p, _)| name(p)));
        let inside = |p: PartId| is_cabled(m, id, p) || skin.hides.iter().any(|h| means(h, &name(p)));
        let mut lost = known(d).1;
        for w in of_unit(m, id, mount).into_iter().filter(|w| !skin.hides.iter().any(|h| means(h, &w.part))) {
            // Two links may have the same body and the same board.
            let key = (w.at_mm.map(|v| (v * 1e3).round()), format!("{:?}", w.kind));
            if !seen.contains(&key) {
                seen.push(key);
                out.wanted.push(w);
            }
        }
        lost.retain(|p| !inside(*p));
        if !lost.is_empty() {
            let all: Vec<String> = lost.iter().map(|p| name(*p)).collect();
            let more = if all.len() > NAMED { format!(" and {} more", all.len() - NAMED) } else { String::new() };
            let text = format!("nobody knows yet where the openings for {}{more} have to be", all[..all.len().min(NAMED)].join(", "));
            let help = format!(
                "the program puts these parts where it likes: say where they stand with `at` or `edge .. at` in {}, or behind `hides` of the `skin` that nobody needs them from outside: `skin .. hides {}`",
                m.places[u.design],
                all.join(" ")
            );
            out.said.push(Diag::warning("M018", text).about(&u.name).at_opt(u.origin.as_ref()).help(help));
        }
    }
    let example = if names.is_empty() { "no board is mounted there" } else { "a unit, or a part of one: `hides hub hub/led`" };
    judge(&mut out, &names, example, body, skin, stand_ins);
    out
}

/// The same around a device whose layout is known, whose parts have their own names: `hides usb`.
pub fn behind_device(d: &Design, l: &Layout, body: &Assembled, skin: &Skin) -> Behind {
    let mut out = Behind { wanted: Vec::new(), cut: Mesh::default(), said: Diags::default() };
    let names: Vec<String> = d.real_parts().map(|(_, p)| p.path.clone()).collect();
    // `put` counts from the corner of the board and its upper side, a `mount` from the middle of its underside.
    let back = Pose::at(d.board.width_mm / 2.0, d.board.height_mm / 2.0, -d.board.thickness_mm);
    for at in body.boards() {
        for item in placed(d, l).iter().filter(|i| !skin.hides.iter().any(|h| means(h, i.path()))) {
            out.wanted.extend(wanted(d, item.path(), item, &back.then(&at)));
        }
    }
    judge(&mut out, &names, "a part of the board: `hides led usb.j`", body, skin, &[]);
    out
}

fn judge(out: &mut Behind, names: &[String], example: &str, body: &Assembled, skin: &Skin, stand_ins: &[usize]) {
    for h in skin.hides.iter().filter(|h| !names.iter().any(|n| means(h, n))) {
        let text = format!("`hides {h}`: no board behind the skin of {} has that", body.name);
        out.said.push(Diag::error("M018", text).about(&body.name).at_opt(skin.span.as_ref()).help(example));
    }
    let mut closed = Diags::default();
    for w in &out.wanted {
        let lines = w.lines();
        let way = w.axes[2];
        let hits = body.before(&lines, way, stand_ins);
        let far = hits.iter().flatten().map(|h| h.last_mm).fold(0.0, f64::max);
        if far > 0.0 {
            let b = w.body(far + BEYOND_MM);
            let first = out.cut.corners.len() as u32;
            out.cut.corners.extend(b.corners);
            out.cut.triangles.extend(b.triangles.iter().map(|t| t.map(|i| i + first)));
        }
        let open = hits.iter().filter(|h| h.is_none()).count() as f64 / lines.len() as f64;
        let least = match w.kind {
            OpeningKind::Plug | OpeningKind::Window | OpeningKind::Button | OpeningKind::Shaft => 1.0,
            OpeningKind::Light => LIGHT,
            OpeningKind::Vent | OpeningKind::Sound => PATTERN,
        };
        let Some(first) = hits.iter().flatten().reduce(|a, b| if b.first_mm < a.first_mm { b } else { a }).filter(|_| open < least) else {
            continue;
        };
        let round = |v: f64| (v * 10.0).round() / 10.0 + 0.0;
        let size =
            if w.round { format!("{} mm wide", round(w.size_mm.0)) } else { format!("{} x {} mm", round(w.size_mm.0), round(w.size_mm.1)) };
        let share = ((1.0 - open) * 100.0).ceil();
        let [x, y, z] = w.at_mm.map(round);
        let [a, b, c] = way.map(|v| (v * 100.0).round() / 100.0 + 0.0);
        let text = format!(
            "{}: {} is before {} ({}), which needs {size} open from {x} {y} {z} towards {a} {b} {c}: {share} % of that is closed, first after {:.1} mm",
            body.name,
            first.name,
            w.part,
            w.word(),
            first.first_mm
        );
        let help = format!(
            "`nihilo solids` writes {} with all that has to be cut out: subtract it from the skin in the program that drew it. If nobody needs {} from outside: `skin .. hides {}`",
            file(body),
            w.part,
            w.part
        );
        closed.push(Diag::error("M018", text).about(&w.part).at_opt(skin.span.as_ref()).help(help));
    }
    out.said.extend(closed);
}

pub fn file(body: &Assembled) -> String {
    format!("{}-openings.stl", body.name)
}
