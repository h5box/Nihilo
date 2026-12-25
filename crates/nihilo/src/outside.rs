//! How large the thing is that somebody gets: the board with its parts, the case, and what an assembly puts around it.

use crate::pieces::Placed;
use nihilo_geom::plug;
use nihilo_ir::{Design, Diag};
use nihilo_solid::Assembled;

/// Measured in the axes of the board, on the shapes that the case and the assemblies are checked with.
#[derive(Clone, Debug, PartialEq)]
pub struct Outside {
    pub mm: [f64; 3],
    /// The assembly that was measured, if there is one with the device in it.
    pub with: Option<String>,
    /// The same with the plugs in their sockets, of which a package tells how far they stand out, and the names of those.
    pub plugged: Option<([f64; 3], Vec<String>)>,
    /// What reaches out farthest, on the lower and the upper end of each axis.
    ends: [[String; 2]; 3],
}

/// Finer than any printer or saw, coarser than the rounding of a mesh.
const FINE_MM: f64 = 0.005;

/// The last assembly with the device in it is what is delivered; without one it is the device.
pub fn outside(there: &Placed, together: &[Assembled]) -> Option<Outside> {
    let found = together.iter().rev().find_map(|a| Some((Some(a.name.clone()), a.reach_around_device()?)));
    let alone = there.whole();
    let (with, all) = match found {
        Some(found) => found,
        None => (None, alone.reach_around_device()?),
    };
    let farthest = |axis: usize, up: bool| {
        let far = |x: &(&str, [f64; 3], [f64; 3])| if up { x.2[axis] } else { -x.1[axis] };
        // Of several that end at the same height, the first.
        all.iter().map(|x| (far(x), x.0)).reduce(|a, b| if b.0 > a.0 + FINE_MM { b } else { a })
    };
    let ends = |axis| Some([farthest(axis, false)?, farthest(axis, true)?]);
    let ends = [ends(0)?, ends(1)?, ends(2)?];
    let plugged = plugged(there, [0, 1, 2].map(|i| [0, 1].map(|k| ends[i][k].0)));
    let named = |name: &str| if name.is_empty() { "the board".to_string() } else { name.to_string() };
    Some(Outside {
        mm: [0, 1, 2].map(|i| ends[i][0].0 + ends[i][1].0),
        with,
        plugged,
        ends: [0, 1, 2].map(|i| [0, 1].map(|k| named(ends[i][k].1))),
    })
}

pub fn shown(mm: [f64; 3]) -> String {
    mm.map(|v| format!("{}", (v * 100.0).round() / 100.0)).join(" x ")
}

/// `ends` are how far it all reaches down and up along each axis of the board.
fn plugged(there: &Placed, mut ends: [[f64; 2]; 3]) -> Option<([f64; 3], Vec<String>)> {
    let mut who = Vec::new();
    for at in &there.layout.placements {
        let mut any = false;
        for o in &there.design.body(at.part).openings {
            let (Some(out), Some(way)) = (o.plugged_mm, plug::direction(there.design, at, o)) else { continue };
            let mouth = at.apply((o.at_mm.0, o.at_mm.1));
            let tip = (mouth.0 + out * way.0, mouth.1 + out * way.1);
            for (ends, v) in ends.iter_mut().zip([tip.0, tip.1]) {
                *ends = [ends[0].max(-v), ends[1].max(v)];
            }
            any = true;
        }
        if any {
            who.push(there.design.parts[at.part].path.clone());
        }
    }
    who.sort();
    (!who.is_empty()).then(|| (ends.map(|e| e[0] + e[1]), who))
}

impl Outside {
    /// Whether it is another size than the source alone tells.
    pub fn differs(&self, d: &Design) -> bool {
        let (x, y, z) = d.size_mm();
        [x, y, z].iter().zip(self.mm).any(|(a, b)| (a - b).abs() > 0.05)
    }

    pub fn shown(&self) -> String {
        shown(self.mm)
    }

    /// `check` has told already what the source alone makes too large.
    pub fn too_large(&self, d: &Design) -> Option<Diag> {
        let (x, y, z) = d.limits.size_mm.filter(|_| !d.is_too_large())?;
        let limit = [x, y, z];
        let over: Vec<usize> = (0..3).filter(|i| self.mm[*i] > limit[*i] + FINE_MM).collect();
        let what = self.with.as_ref().map_or("the device".to_string(), |a| format!("the device in the assembly {a}"));
        let ends = over.iter().map(|i| {
            let [low, high] = &self.ends[*i];
            let axis = ["wide", "deep", "high"][*i];
            let by = self.mm[*i] - limit[*i];
            if low == high {
                format!("{by:.2} mm too {axis}, all of it {low}")
            } else {
                format!("{by:.2} mm too {axis}, from {low} to {high}")
            }
        });
        let ends: Vec<String> = ends.collect();
        if ends.is_empty() {
            return None;
        }
        let limit = limit.map(|v| format!("{v}")).join(" x ");
        let help = if self.with.is_some() {
            "the limit holds for everything that the last assembly with the device puts together"
        } else {
            "the limit holds for the board with everything that stands on it and over its edges, and for the case"
        };
        Some(Diag::error("C032", format!("{what} becomes {} mm, the limit is {limit} mm: {}", self.shown(), ends.join("; "))).help(help))
    }
}
