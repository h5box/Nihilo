//! What the skins of a whole machine leave bare. The skin of one link often covers what belongs to the next, so whatever a skin
//! does not cover itself is looked at once more with all of them on: with every joint at 0, and with each joint at its ends.

use crate::bones::ends_of;
use nihilo_ir::machine::{JointKind, Machine};
use nihilo_ir::solid::Pose;
use nihilo_ir::{Diag, Diags, Span};
use nihilo_solid::{Assembled, Cover, Filled, Mesh, Out};
use std::collections::BTreeMap;

type V = [f64; 3];

/// Of what looks out at one end of a joint so many are named.
const NAMED: usize = 6;
/// Each of them holds the room around the whole machine in its memory.
const AT_ONCE: usize = 4;

/// Something that the skin of its own link does not cover.
pub struct Bare<'a> {
    pub link: usize,
    /// `Trunk.servo` or `the board of hub`
    pub what: String,
    /// As the finding names it, and `shows` if it may be seen.
    pub name: String,
    pub is_solid: bool,
    pub openings_mm: f64,
    /// In the axes of the link.
    pub mesh: Mesh,
    pub origin: Option<&'a Span>,
}

struct Room {
    low: V,
    high: V,
}

impl Room {
    fn of<'a>(all: impl IntoIterator<Item = &'a Mesh>, at: &Pose) -> Option<Room> {
        let corners = all.into_iter().flat_map(|m| &m.corners).map(|c| at.point(*c));
        corners.fold(None, |r: Option<Room>, c| {
            let r = r.unwrap_or(Room { low: c, high: c });
            Some(Room { low: [0, 1, 2].map(|i| r.low[i].min(c[i])), high: [0, 1, 2].map(|i| r.high[i].max(c[i])) })
        })
    }

    fn is_near(&self, other: &Room, mm: f64) -> bool {
        (0..3).all(|i| self.low[i] - mm <= other.high[i] && other.low[i] - mm <= self.high[i])
    }
}

/// The skins of the links, each in the axes of its own.
pub struct Skins<'a> {
    m: &'a Machine,
    zero: Vec<Pose>,
    of: BTreeMap<usize, Vec<Mesh>>,
    rooms: BTreeMap<usize, Room>,
}

/// One end of one joint, and where that leaves the links.
struct Turned {
    told: String,
    joint: usize,
    poses: Vec<Pose>,
}

/// All skins with every joint at 0, by link, in cells as large as they are for the whole of them. At the end of a joint only what
/// hangs on it is somewhere else.
struct Rest {
    cell: f64,
    skins: BTreeMap<usize, Vec<Filled>>,
}

impl<'a> Skins<'a> {
    pub fn new(m: &'a Machine, body: impl Fn(usize) -> Option<&'a Assembled>) -> Skins<'a> {
        let zero = m.at_zero();
        let skins = |l: usize| Some((l, body(l)?.skins())).filter(|(_, s)| !s.is_empty());
        let of: BTreeMap<usize, Vec<Mesh>> = (0..m.links.len()).filter_map(skins).collect();
        let room = |(l, all): (&usize, &Vec<Mesh>)| Some((*l, Room::of(all, &zero[*l])?));
        let rooms = of.iter().filter_map(room).collect();
        Skins { m, zero, of, rooms }
    }

    /// Links whose skin comes so close to something, or to the skin of its own link, that they may cover it.
    fn beside(&self, b: &Bare) -> Vec<usize> {
        let own = Room::of([&b.mesh], &self.zero[b.link]);
        let near = |r: &Room| own.iter().chain(self.rooms.get(&b.link)).any(|o| o.is_near(r, b.openings_mm));
        self.rooms.iter().filter(|(l, r)| **l != b.link && near(r)).map(|(l, _)| *l).collect()
    }

    /// Whether the skin of another link may cover this: then it is judged by [`Skins::judge`], and by nobody else.
    pub fn may_cover(&self, b: &Bare) -> bool {
        !self.beside(b).is_empty()
    }

    /// The skins of a link with the links in some poses, as cells.
    fn filled(&self, link: usize, poses: &[Pose], cell: f64) -> Vec<Filled> {
        self.of[&link].iter().filter_map(|s| Filled::new(&s.clone().placed(&poses[link]), cell)).collect()
    }

    fn filled_at_rest(&self) -> Rest {
        let all: Vec<Mesh> = self.of.iter().flat_map(|(l, skins)| skins.iter().map(|s| s.clone().placed(&self.zero[*l]))).collect();
        let cell = Filled::cell_mm(&all);
        Rest { cell, skins: self.of.keys().map(|l| (*l, self.filled(*l, &self.zero, cell))).collect() }
    }

    /// Which links hang on a joint.
    fn behind(&self, joint: usize) -> Vec<bool> {
        let mut out = vec![false; self.zero.len()];
        out[self.m.joints[joint].child] = true;
        for _ in &self.m.joints {
            self.m.joints.iter().for_each(|j| out[j.child] |= out[j.parent]);
        }
        out
    }

    fn ends(&self, joint: usize) -> Vec<Turned> {
        let j = &self.m.joints[joint];
        let behind = self.behind(joint);
        let (over, axis) = (self.zero[j.child].at_mm, self.zero[j.child].direction(j.axis));
        let slides = j.kind == JointKind::Slide;
        let ends = match ends_of(j) {
            _ if j.kind == JointKind::Fixed => Vec::new(),
            None => Vec::new(),
            // One that turns without end.
            Some([from, to]) if to - from >= 360.0 && !slides => vec![-90.0, 90.0, 180.0],
            Some(ends) => ends.into_iter().filter(|v| *v != 0.0).collect(),
        };
        let one = |by: f64| {
            let moved = |p: &Pose| match slides {
                true => Pose { at_mm: [0, 1, 2].map(|i| p.at_mm[i] + axis[i] * by), ..*p },
                false => p.swung(over, axis, by),
            };
            let poses = self.zero.iter().zip(&behind).map(|(p, b)| if *b { moved(p) } else { *p }).collect();
            let unit = if slides { " mm" } else { "°" };
            Turned { told: format!("{} at {}{unit}", j.name, (by * 10.0).round() / 10.0), joint, poses }
        };
        ends.into_iter().map(one).collect()
    }

    /// What no skin covers, as `M017`.
    pub fn judge(&self, all: Vec<Bare>) -> Diags {
        let mut diags = Diags::default();
        let mut widths: Vec<f64> = all.iter().map(|b| b.openings_mm).collect();
        widths.sort_by(f64::total_cmp);
        widths.dedup();
        if widths.is_empty() {
            return diags;
        }
        let rest = self.filled_at_rest();
        for openings in widths {
            let some: Vec<&Bare> = all.iter().filter(|b| b.openings_mm == openings).collect();
            diags.extend(self.at_rest(openings, &some, &rest));
        }
        diags
    }

    /// With all joints at 0, and what is covered there at the ends.
    fn at_rest(&self, openings: f64, all: &[&Bare], rest: &Rest) -> Diags {
        let mut diags = Diags::default();
        let Some(cover) = Cover::of(rest.skins.values().flatten(), openings) else { return diags };
        let name = &self.m.name;
        let mut hidden: Vec<&Bare> = Vec::new();
        let mut open: BTreeMap<usize, Vec<&Bare>> = BTreeMap::new();
        let mut worst: Vec<(&Bare, Out)> = Vec::new();
        for b in all {
            let mesh = b.mesh.clone().placed(&self.zero[b.link]);
            match cover.out(&mesh) {
                None => hidden.push(b),
                Some(out) => match cover.hollow(&mesh) {
                    Some(hollow) => {
                        let names = open.entry(hollow).or_default();
                        if names.iter().all(|n| n.what != b.what) {
                            names.push(b);
                        }
                    }
                    None => match worst.iter_mut().find(|w| w.0.what == b.what) {
                        Some(w) if w.1.mm < out.mm => *w = (b, out),
                        Some(_) => {}
                        None => worst.push((b, out)),
                    },
                },
            }
        }
        for (hollow, behind) in open {
            let names: Vec<&str> = behind.iter().map(|b| b.what.as_str()).collect();
            let (what, help) = cover.told(hollow, &names);
            let text = format!("{name}: with all skins on and every joint at 0 the skin {what}");
            let help = format!("the places are in the axes of the link that stands still; {help}");
            let mut said = Diag::error("M017", text).at_opt(behind[0].origin).help(help);
            said.subject = behind.iter().map(|b| b.name.clone()).collect();
            diags.push(said);
        }
        for (b, out) in worst {
            let text = format!(
                "{name}: {} sticks out of all skins {}, in the axes of {}",
                b.what,
                self.of_link(b, &self.zero, out).told(),
                self.link(b)
            );
            let help = match b.is_solid {
                true => cover.help(&b.name),
                false => "move the board (`on LINK at ..`), or make the skin larger there; what lies behind an opening wider than `openings` of the `skin` counts as outside".into(),
            };
            diags.push(Diag::error("M017", text).about(&b.name).at_opt(b.origin).help(help));
        }
        diags.extend(self.at_the_ends(openings, &hidden, rest));
        diags
    }

    fn link(&self, b: &Bare) -> &str {
        &self.m.links[b.link].name
    }

    /// The place in the axes of the link, where whoever draws its skin looks for it.
    fn of_link(&self, b: &Bare, poses: &[Pose], out: Out) -> Out {
        let (p, m) = (poses[b.link], poses[b.link].matrix());
        let away = [0, 1, 2].map(|i| out.at_mm[i] - p.at_mm[i]);
        Out { at_mm: [0, 1, 2].map(|k| (0..3).map(|i| m[i][k] * away[i]).sum()), ..out }
    }

    /// Covered while every joint is at 0. Of each part the end of a joint at which it looks out most.
    fn at_the_ends(&self, openings: f64, hidden: &[&Bare], rest: &Rest) -> Diags {
        let beside: Vec<Vec<usize>> = hidden.iter().map(|b| self.beside(b)).collect();
        // A joint matters to a part if it lies between its link and one whose skin may cover it.
        let parts = |behind: &[bool]| -> Vec<usize> {
            (0..hidden.len()).filter(|i| beside[*i].iter().any(|l| behind[*l] != behind[hidden[*i].link])).collect()
        };
        let concerns: Vec<Vec<usize>> = (0..self.m.joints.len()).map(|j| parts(&self.behind(j))).collect();
        let turned: Vec<Turned> = (0..concerns.len()).filter(|j| !concerns[*j].is_empty()).flat_map(|j| self.ends(j)).collect();
        let look = |t: &Turned| -> Vec<(usize, Out)> {
            let behind = self.behind(t.joint);
            let moved = |l: &usize| (*l, self.filled(*l, &t.poses, rest.cell));
            let turned: BTreeMap<usize, Vec<Filled>> = rest.skins.keys().filter(|l| behind[**l]).map(moved).collect();
            let skins = rest.skins.iter().flat_map(|(l, still)| turned.get(l).unwrap_or(still));
            let Some(cover) = Cover::of(skins, openings) else { return Vec::new() };
            let one = |i: &usize| Some((*i, cover.out(&hidden[*i].mesh.clone().placed(&t.poses[hidden[*i].link]))?));
            concerns[t.joint].iter().filter_map(one).collect()
        };
        let mut found: Vec<Vec<(usize, Out)>> = Vec::new();
        for some in turned.chunks(AT_ONCE) {
            found.extend(std::thread::scope(|s| {
                let running: Vec<_> = some.iter().map(|t| s.spawn(move || look(t))).collect();
                running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect::<Vec<_>>()
            }));
        }
        let mut most: Vec<Option<(usize, Out)>> = vec![None; hidden.len()];
        for (at, seen) in found.into_iter().enumerate() {
            for (i, out) in seen {
                if most[i].is_none_or(|m| out.mm > m.1.mm) {
                    most[i] = Some((at, out));
                }
            }
        }
        let mut diags = Diags::default();
        for (at, t) in turned.iter().enumerate() {
            let mut all: Vec<(&Bare, Out)> =
                most.iter().zip(hidden).filter_map(|(m, b)| m.filter(|m| m.0 == at).map(|m| (*b, m.1))).collect();
            all.sort_by(|a, b| b.1.mm.total_cmp(&a.1.mm));
            let mut names: Vec<&str> = Vec::new();
            all.retain(|(b, _)| {
                !names.contains(&b.what.as_str()) && {
                    names.push(&b.what);
                    true
                }
            });
            let Some((first, _)) = all.first() else { continue };
            let one =
                |(b, out): &(&Bare, Out)| format!("{} {}, in the axes of {}", b.what, self.of_link(b, &t.poses, *out).told(), self.link(b));
            let mut told: Vec<String> = all.iter().take(NAMED).map(one).collect();
            if all.len() > NAMED {
                told.push(format!("{} more", all.len() - NAMED));
            }
            let text =
                format!("{}: with {} something looks out of the skins that they cover at 0: {}", self.m.name, t.told, told.join("; "));
            let help = "let the two skins overlap more there, or narrow the `range` of the joint; what may be seen then stands behind `shows` of its `skin`";
            let mut said = Diag::warning("M017", text).at_opt(first.origin).help(help);
            said.subject = all.iter().map(|(b, _)| b.name.clone()).collect();
            diags.push(said);
        }
        diags
    }
}
