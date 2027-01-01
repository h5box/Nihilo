//! The cameras of a machine: where they look from, and what stands in their pictures, the solids of the link that carries them.

use crate::openings;
use nihilo_ir::machine::{LinkId, Machine, UnitId};
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::Pose;
use nihilo_ir::{Design, Diag, Diags, Face, Lens, PartId};
use nihilo_solid::Assembled;
use std::collections::BTreeMap;

/// Lines from one edge of the picture to the other.
const ACROSS: usize = 48;
const UP: usize = 32;
/// A maker says the angle to a degree and a hole to a tenth of a millimetre: less than this share of the picture is not told.
const LEAST: f64 = 0.002;
/// Nobody wants a camera whose picture is closed to this share.
const MOST: f64 = 0.5;

type V = [f64; 3];

/// A lens in the axes of the body of its link.
pub struct Eye<'a> {
    name: String,
    part: PartId,
    pub lens: &'a Lens,
    pub at: V,
    pub out: V,
    pub up: V,
}

impl Eye<'_> {
    /// Towards the right edge of the picture.
    pub fn right(&self) -> V {
        cross(self.out, self.up)
    }

    /// How far the picture reaches to the right and up, for each millimetre before the glass.
    pub fn reach(&self) -> (f64, f64) {
        let reach = |deg: f64| (deg.to_radians() / 2.0).tan_();
        (reach(self.lens.view_deg.0), reach(self.lens.view_deg.1))
    }
}

/// One camera of a unit, in the axes of the link that carries it. The `Err` says why nobody knows where it stands.
pub fn eye(m: &Machine, unit: UnitId, part: PartId) -> Result<(LinkId, Eye<'_>), String> {
    let u = &m.units[unit];
    let (link, mount) = u.mount.as_ref().ok_or_else(|| format!("nobody says on which link {} is", u.name))?;
    let eye = eyes(m.design(unit), &u.name, mount).into_iter().find(|e| e.part == part);
    Ok((
        *link,
        eye.ok_or(
            "nobody says where on its board the camera stands, or it hangs on a cable of a board: give it `place` or a device of its own",
        )?,
    ))
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The cameras of a device of which it is known where they stand. One that hangs on a cable stands where the device does, if that is all
/// there is of it.
fn eyes<'a>(d: &'a Design, unit: &str, mount: &Pose) -> Vec<Eye<'a>> {
    let v = |(x, y, z): (f64, f64, f64)| [x, y, z];
    let name = |path: &str| format!("{unit}/{path}");
    if d.real_parts().next().is_none() {
        let one = |(id, p): (usize, &nihilo_ir::Part)| {
            let lens = d.def(id).lens.as_ref().filter(|_| d.def(id).off_board)?;
            Some(Eye {
                name: name(&p.path),
                part: id,
                lens,
                at: mount.point(v(lens.at_mm)),
                out: mount.direction(v(lens.out)),
                up: mount.direction(v(lens.up)),
            })
        };
        let all: Vec<Eye> = d.parts.iter().enumerate().filter_map(one).collect();
        // Of two nobody has said how they stand to each other.
        return if all.len() == 1 { all } else { Vec::new() };
    }
    let to = openings::board(d).then(mount);
    let (items, _) = openings::known(d);
    let one = |i: &nihilo_mech::Item| {
        let lens = d.def(i.part).lens.as_ref()?;
        let below = i.at.face == Face::Bottom;
        let place = |[x, y, z]: V| {
            let (x, y) = i.at.apply((x, y));
            [x, y, if below { -d.board.thickness_mm - z } else { z }]
        };
        let zero = place([0.0; 3]);
        let way = |w: V| {
            let end = place(w);
            to.direction([0, 1, 2].map(|k| end[k] - zero[k]))
        };
        Some(Eye {
            name: name(i.path()),
            part: i.part,
            lens,
            at: to.point(place(v(lens.at_mm))),
            out: way(v(lens.out)),
            up: way(v(lens.up)),
        })
    };
    items.iter().filter_map(one).collect()
}

/// A lit room, if the scene does not say how bright it is there: an estimate.
const ROOM_LX: f64 = 300.0;

/// A camera of a machine, in the axes of its link, millimetres.
pub struct Camera<'a> {
    /// That of its unit, which is what a scenario calls it; of a unit with several, `UNIT/PART`.
    pub name: String,
    /// Which of the links of the machine.
    pub link: usize,
    pub lens: &'a Lens,
    /// s from when a picture is taken until whoever looks has it.
    pub late: f64,
    /// On what stands before it, lx.
    pub light: f64,
    pub at: V,
    pub out: V,
    pub up: V,
}

pub fn cameras(m: &Machine) -> Vec<Camera<'_>> {
    let mut all = Vec::new();
    for u in &m.units {
        let Some((link, mount)) = &u.mount else { continue };
        let found = eyes(&m.designs[u.design], &u.name, mount);
        // As `expect eye sees ..` has it.
        let d = &m.designs[u.design];
        let alone = (0..d.parts.len()).filter(|p| d.def(*p).lens.is_some()).count() == 1;
        all.extend(found.into_iter().map(|e| Camera {
            name: if alone { u.name.clone() } else { e.name },
            link: *link,
            lens: e.lens,
            late: u.late.unwrap_or(0.0),
            light: m.scene.as_ref().and_then(|s| s.light_lx).unwrap_or(ROOM_LX),
            at: e.at,
            out: e.out,
            up: e.up,
        }));
    }
    all
}

/// What a solid closes of a picture: how many of the lines, how far the first one goes, and the sum of where they are, -1 to 1 each way.
#[derive(Default)]
struct Closed {
    lines: usize,
    first_mm: f64,
    right: f64,
    up: f64,
}

/// What of a body stands before the cameras on links that have it.
pub fn judge(m: &Machine, body: &Assembled, stand_ins: &[usize]) -> Diags {
    let mut said = Diags::default();
    for u in &m.units {
        let Some((link, mount)) = &u.mount else { continue };
        if m.links[*link].body.as_deref() != Some(&*body.name) {
            continue;
        }
        for eye in eyes(&m.designs[u.design], &u.name, mount) {
            if let Some(d) = before(&eye, body, stand_ins) {
                said.push(d.about(&eye.name).at_opt(u.origin.as_ref()));
            }
        }
    }
    said
}

fn before(eye: &Eye, body: &Assembled, stand_ins: &[usize]) -> Option<Diag> {
    let (right, (wide, high)) = (eye.right(), eye.reach());
    // From the middle of each field, so that no line lies in the edge of the picture.
    let share = |i: usize, n: usize| (2.0 * i as f64 + 1.0) / n as f64 - 1.0;
    let mut closed: BTreeMap<&str, Closed> = BTreeMap::new();
    let mut all = 0;
    for (i, j) in (0..ACROSS).flat_map(|i| (0..UP).map(move |j| (i, j))) {
        let (a, b) = (share(i, ACROSS), share(j, UP));
        let way = [0, 1, 2].map(|k| eye.out[k] + a * wide * right[k] + b * high * eye.up[k]);
        let long = way.iter().map(|w| w * w).sum::<f64>().sqrt();
        let Some(hit) = body.before(&[eye.at], way.map(|w| w / long), stand_ins)[0] else { continue };
        all += 1;
        let c = closed.entry(hit.name).or_default();
        c.first_mm = if c.lines == 0 { hit.first_mm } else { c.first_mm.min(hit.first_mm) };
        c.lines += 1;
        (c.right, c.up) = (c.right + a, c.up + b);
    }
    let of_all = |n: usize| n as f64 / (ACROSS * UP) as f64;
    if of_all(all) < LEAST {
        return None;
    }
    let (name, most) = closed.iter().reduce(|a, b| if b.1.lines > a.1.lines { b } else { a })?;
    let (x, y) = (most.right / most.lines as f64, most.up / most.lines as f64);
    let edge = match (x, y) {
        _ if x.abs().max(y.abs()) < 0.3 => "in the middle",
        _ if x.abs() > y.abs() => ["at the left", "at the right"][usize::from(x > 0.0)],
        _ => ["at the lower edge", "at the upper edge"][usize::from(y > 0.0)],
    };
    let more = if closed.len() > 1 { format!(", most of that by {name}") } else { String::new() };
    let first = closed.values().map(|c| c.first_mm).fold(f64::INFINITY, f64::min);
    let what = if closed.len() > 1 { "solids of its own link stand".to_string() } else { format!("{name} of its own link stands") };
    let text = format!(
        "{}: {what} in its picture {edge}: {:.0} % of it{more}, from {first:.1} mm before the glass on",
        eye.name,
        (of_all(all) * 100.0).max(1.0)
    );
    let help =
        "move or turn the camera (`on LINK at .. turn ..`), or make the hole before it wider. A gripper that it is to watch may stay";
    let told = if of_all(all) > MOST { Diag::warning("M021", text) } else { Diag::note("M021", text) };
    Some(told.help(help))
}
