//! A machine on its way as a page of its own: `film.html` of `nihilo sim --frames` and of `nihilo motion --play`. It is the page of
//! `nihilo view` with one run in it and nothing else.

use crate::page::{self, NO_SCRIPTS, Page};
use crate::things::{self, How, thing};
use crate::view::escaped;
use crate::view::runs::Played;
use nihilo_ir::machine::{JointKind, Machine};
use nihilo_ir::{Diag, Diags, Severity};
use nihilo_motion::film::{Film, Shown};
use serde_json::{Value, json};

/// `found`: what is wrong with this way.
pub(crate) fn page(m: &Machine, film: &Film, played: &Played, found: &Diags) -> String {
    let of = |link: usize| format!("link {}", film.links[link].name);
    let joint = |link: usize| m.joints.iter().find(|j| j.kind != JointKind::Fixed && m.links[j.child].name == film.links[link].name);
    let mut things = Vec::new();
    for (link, shown) in film.links.iter().enumerate() {
        if let Some(j) = joint(link) {
            let how = How { driven: j.drive.is_some(), start: None, max_speed: j.max_speed, max_torque: j.max_torque };
            things.push(things::joint(j, &of(link), &how));
        }
        things.push(thing(json!({ "id": of(link), "kind": "link", "of": shown.parent.map(of) })));
    }
    let tree = |(i, l): (usize, &Shown)| {
        let at = json!({ "link": i });
        json!({ "id": of(i), "name": l.name, "kind": "link", "joint": joint(i).map(|j| &j.name), "at": at, "from": null, "children": [] })
    };
    let links = film.links.iter().zip(film.poses(0.0)).map(|(l, stands)| {
        let mut link = json!(l);
        link["stands"] = json!(stands);
        link
    });
    let bad = found.0.iter().filter(|d| d.severity > Severity::Note).map(|d: &Diag| json!(d));
    let data = json!({
        "arranged": null,
        "about": { "kind": "machine", "name": m.name, "brief": m.brief },
        "words": { "lang": "en", "table": {} },
        "scene": { "links": links.collect::<Vec<_>>(), "whole": film.whole, "rods": film.rods, "around": film.around, "shapes": film.shapes, "models": [], "boards": [] },
        "what": { "things": things, "scenarios": [], "tree": film.links.iter().enumerate().map(tree).collect::<Vec<_>>() },
        "own": null,
        "found": bad.collect::<Vec<Value>>(),
        "played": played,
        "report": null,
    });
    let still = format!("<h1>{}</h1><p>{NO_SCRIPTS}</p>", escaped(&m.name));
    page::document(&Page { name: m.name.clone(), data, worker: "", wasm: Vec::new(), still, wrong: Diags::default() }, "'none'")
}
