//! Boards for the tests.
#![allow(dead_code)]

use nihilo_ir::*;
use nihilo_lang::{Project, compile};

/// A single land of the given size, for a current or for heat.
pub fn lug(name: &str, width: f64, height: f64) -> String {
    format!(
        "part {name} {{ class connector; pin 1 P passive; footprint \"{name}\" {{ pad 1 rect {width}mm x {height}mm at 0mm 0mm }}
            body 1mm x 1mm x 1mm }}\n"
    )
}

pub fn design(source: &str) -> Design {
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

pub fn part(d: &Design, path: &str) -> PartId {
    d.part_by_path(path).unwrap_or_else(|| panic!("no part {path}"))
}

pub fn net(d: &Design, name: &str) -> NetId {
    d.net_by_name(name).unwrap_or_else(|| panic!("no net {name}"))
}

pub fn pin(d: &Design, path: &str) -> PinRef {
    let (part_path, name) = path.rsplit_once('.').expect("a pin is `part.PIN`");
    let part = part(d, part_path);
    PinRef { part, pin: d.def(part).pin(name).unwrap_or_else(|| panic!("no pin {path}")) }
}

/// Puts parts on the component side, by path, centre and angle.
pub fn place(d: &Design, l: &mut Layout, parts: &[(&str, f64, f64, f64)]) {
    for (path, x_mm, y_mm, rot_deg) in parts {
        l.placements.push(Placement { part: part(d, path), x_mm: *x_mm, y_mm: *y_mm, rot_deg: *rot_deg, layer: Layer::Top });
    }
    l.placements.sort_by_key(|p| p.part);
}

pub fn rectangle(x: f64, y: f64, w: f64, h: f64) -> Polygon {
    vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)].into()
}
