//! Devices to test, and places for their parts.

use nihilo_ir::*;
use nihilo_lang::{Project, compile};
use std::path::{Path, PathBuf};

pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// A device of the repository, compiled into a directory of this build.
pub fn device(name: &str) -> (Project, Design) {
    let dir = if name == "sentinel" { root().join("examples/sentinel") } else { root().join("crates/nihilo-lab/tests/plan").join(name) };
    let p = Project::load(&dir).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{name}: {:?}", c.diags));
    (p, d)
}

/// An empty directory of this process.
pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("nihilo-plan-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Parts in rows with a little air between them, those of the solder side on
/// the solder side.
pub fn rows(d: &Design) -> Layout {
    let mut placements = Vec::new();
    for layer in Face::ALL {
        let (mut x, mut y, mut high) = (1.0, 1.0, 0.0f64);
        for (part, _) in d.real_parts().filter(|(id, _)| d.is_below(*id) == (layer == Face::Bottom)) {
            let c = d.footprint(part).courtyard;
            // The contacts of a jig need 2.4 mm from middle to middle.
            let air = if d.def(part).class == PartClass::TestPoint { 0.5 } else { 0.1 };
            if x + c.width() > d.board.width_mm {
                (x, y, high) = (1.0, y + high, 0.0);
            }
            let left = if layer == Face::Bottom { c.x1 } else { -c.x0 };
            placements.push(Placement { part, x_mm: x + left, y_mm: y - c.y0, rot_deg: 0.0, face: layer });
            x += c.width() + air;
            high = high.max(c.height() + air);
        }
    }
    placements.sort_by_key(|p| p.part);
    Layout { placements, ..Layout::default() }
}
