//! Measures a finished layout against the rules of docs/FAB.md. Trusts nothing the
//! layout says about itself: what makes no sense is reported and left out, nets are
//! read from the copper. Shares nothing with the router but the geometry.

mod claims;
pub(crate) mod factory;
mod fault;
mod gaps;
pub(crate) mod keepout;
mod nets;
mod pairs;
mod parts;
mod scene;
pub(crate) mod sound;
mod sparks;
mod surface;
pub(crate) mod width;

use fault::Faults;
use nihilo_ir::{Design, Diags, Layout, Placement};
use scene::Scene;
pub(crate) use sparks::OPENS;

/// The wishes of the source about places that these parts do not keep: it needs no tracks.
pub(crate) fn missed(d: &Design, placements: &[Placement]) -> Diags {
    let mut out = Diags::default();
    parts::wishes(d, &Layout { placements: placements.to_vec(), ..Layout::default() }, &mut out);
    out
}

/// Everything that keeps this layout from being made. Empty for a good one.
pub fn drc(d: &Design, l: &Layout) -> Diags {
    Judge::default().drc(d, l)
}

/// Judges one layout after another of the same design with its parts in the same places, and looks only at what has changed.
/// It finds the same as [`drc`].
#[derive(Default)]
pub(crate) struct Judge(nets::Seen);

impl Judge {
    pub fn drc(&mut self, d: &Design, l: &Layout) -> Diags {
        if let Some(unable) = d.one_ground_only("the judgement of a layout") {
            return unable.into();
        }
        let asked = &d.board.rules;
        let d = &factory::possible(d);
        let (l, mut out) = sound::sound(d, l);
        parts::clashes(d, &l, &mut out);
        parts::wishes(d, &l, &mut out);
        parts::texts(d, &l, &mut out);
        parts::brittle(d, &l, &mut out);
        let mut s = Scene::new(d, &l);
        let corrected = claims::corrected(&s);
        if let Some((l, found)) = &corrected {
            s = Scene::new(d, l);
            out.extend(found.clone());
        }
        let mut faults = Faults::default();
        gaps::copper(&s, &mut faults);
        self.0.check(&s, &mut faults, &mut out);
        nets::taps(&s, &mut out);
        pairs::check(&s, &mut out);
        sparks::check(&s, &mut out);
        sparks::kicks(&s, &mut out);
        gaps::holes(&s, &mut faults);
        gaps::edge(&s, &mut faults);
        gaps::holes_at_the_edge(&s, &mut faults);
        gaps::between_holes(&s, &mut faults);
        width::tracks(&s, &mut faults);
        width::vias(&s, &mut faults);
        width::packages(&s, &mut faults);
        keepout::check(&s, &mut faults);
        surface::mask(&s, &mut faults);
        surface::silk(&s, &mut faults);
        out.extend(faults.findings(d, asked));
        out
    }
}
