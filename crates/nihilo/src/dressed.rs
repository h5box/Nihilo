//! The links of a machine as what they are made of, for its films.

use crate::apart;
use crate::hits::solids_and_skins;
use nihilo_ir::machine::Machine;
use nihilo_ir::solid::SolidSpec;
use nihilo_lab::kept::{self, Kept};
use nihilo_lang::Bodies;
use nihilo_motion::film::{Film, Skin, Worn};
use nihilo_motion::machine::Moving;
use nihilo_motion::space::V3;
use std::collections::BTreeMap;

/// How far the triangles of a picture may lie from the solid: less than a pixel, where half a metre fills the page.
const ERROR_MM: f64 = 0.2;

/// Triangles of one shape in a page: what 14 skins of a machine have together, some 10 MB, a phone still turns.
pub const MOST: usize = 25_000;

/// What the links wear, once for all films of a machine.
pub struct Wardrobe {
    /// Each solid once, however many links have it.
    pub shapes: Vec<Skin>,
    /// By the index of the link in the bodies.
    links: Vec<(usize, Vec<Worn>)>,
    /// Links that are shown as something else, and why.
    pub plain: Vec<String>,
}

impl Wardrobe {
    pub fn new(m: &Machine, moving: &Moving, bodies: Option<&Bodies>) -> Wardrobe {
        let mut out = Wardrobe { shapes: Vec::new(), links: Vec::new(), plain: Vec::new() };
        let within = |body: &String| bodies.map(|b| solids_and_skins(body, &b.assemblies)).unwrap_or_default();
        let specs: BTreeMap<&str, &SolidSpec> = bodies.iter().flat_map(|b| &b.solids).map(|s| (s.name.as_str(), s)).collect();
        let mut wanted: Vec<&SolidSpec> = Vec::new();
        for piece in m.links.iter().filter_map(|l| l.body.as_ref()).flat_map(within) {
            if let Some(s) = specs.get(piece.name.as_str()).filter(|s| wanted.iter().all(|w| w.name != s.name)) {
                wanted.push(s);
            }
        }
        let kept = bodies.map_or_else(Kept::nowhere, |b| Kept::new(&b.project, "skins"));
        let made: Vec<Option<(Skin, f64)>> = std::thread::scope(|s| {
            let kept = &kept;
            let one = move |spec: &SolidSpec| {
                let name = kept::name(&[&kept::without_places(spec)]);
                kept.get(&name).or_else(|| {
                    let mesh = nihilo_solid::build(spec).ok()?.mesh(ERROR_MM).ok()?;
                    let skin = Skin::thinned(&mesh.corners, &mesh.triangles, MOST);
                    kept.put(&name, &skin);
                    Some(skin)
                })
            };
            let running: Vec<_> = wanted.iter().map(|spec| s.spawn(move || one(spec))).collect();
            running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });
        let mut place: BTreeMap<&str, usize> = BTreeMap::new();
        for (spec, skin) in wanted.iter().zip(made) {
            if let Some((skin, far_mm)) = skin {
                if far_mm > 0.0 {
                    out.plain.push(format!("{} with fewer triangles than it has, up to {far_mm:.2} mm beside the full shape", spec.name));
                }
                place.insert(&spec.name, out.shapes.len());
                out.shapes.push(skin);
            }
        }
        for (l, &link) in m.links.iter().zip(&moving.links) {
            let Some(body) = &l.body else {
                out.plain.push(match l.shapes.is_empty() {
                    true => format!("{} not at all, for nobody says what shape it has", l.name),
                    false => format!("{} as the box or cylinder of its source, for it has no `body`", l.name),
                });
                continue;
            };
            let solids = within(body);
            let lost: Vec<&str> = solids.iter().map(|s| s.name.as_str()).filter(|n| !place.contains_key(n)).collect();
            if solids.is_empty() || !lost.is_empty() {
                out.plain.push(format!("{} not as its `body`, for no solid can be made of {}", l.name, lost.join(", ")));
                continue;
            }
            let ends = |name: &str| {
                let corners = out.shapes[*place.get(name)?].corners_mm();
                let both = |(l, h): (V3, V3), p: V3| ([0, 1, 2].map(|a| l[a].min(p[a])), [0, 1, 2].map(|a| h[a].max(p[a])));
                Some(corners.into_iter().fold(([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]), both))
            };
            let ways = apart::ways(body, bodies.map_or(&[][..], |b| &b.assemblies), &ends);
            let worn = solids.iter().zip(ways).map(|(s, ways)| Worn {
                shape: place[s.name.as_str()],
                pose: s.pose.into(),
                colour: Some(specs[s.name.as_str()].color.clone()).filter(|c| !c.is_empty()),
                cover: s.skin,
                out: ways.into_iter().map(|w| w.map(|x| x * 1e-3)).collect(),
            });
            out.links.push((link, worn.collect()));
        }
        out
    }

    /// What the pictures show as less than it is.
    pub fn told(&self) -> String {
        let plain = self.plain.iter().map(|p| format!("  drawn     {p}\n")).collect::<String>();
        if self.links.is_empty() { plain } else { plain + "  drawn     links as their solids without the screws; boards as plates\n" }
    }

    /// The film knows the numbers of the shapes; the shapes go beside it, or into [`Film::shapes`].
    pub fn dress(&self, film: &mut Film) {
        for (link, worn) in &self.links {
            film.dress(*link, worn.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hits::solids_of;
    use crate::weighed::compile_machine;
    use nihilo_ir::solid::Pose;
    use nihilo_lang::Found;
    use std::path::Path;

    /// The largest machine here: all that its links wear fits into a page many times, each solid once, and is as large as the
    /// solids that go into its STEP files, to the error of a triangle.
    #[test]
    fn the_arm_wears_its_solids() {
        let at = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/arm6");
        let Ok(Found::Machine(project)) = Found::load(&at) else { panic!("examples/arm6 is a machine") };
        let c = compile_machine(&project);
        let (m, bodies) = (c.machine.unwrap(), c.bodies.unwrap());
        let (moving, _) = Moving::new(&m, |_| None);
        let one = Wardrobe::new(&m, &moving, Some(&bodies));
        let mut film = Film::new(&moving.bodies, 1.0, &[moving.bodies.poses(&moving.bodies.at_start())]);
        one.dress(&mut film);
        assert_eq!(one.plain, ["grip not at all, for nobody says what shape it has"]);
        let bytes = serde_json::to_string(&one.shapes).unwrap().len();
        assert!((10_000..4_000_000).contains(&bytes), "{bytes} bytes of shapes");
        for (i, a) in one.shapes.iter().enumerate() {
            assert!(one.shapes[..i].iter().all(|b| a != b), "shape {i} is there twice");
        }
        for (l, &link) in m.links.iter().zip(&moving.links).filter(|(l, _)| l.body.is_some()) {
            let shown = &film.links[link];
            assert!(shown.solids.is_empty() && !shown.skins.is_empty(), "{}", l.name);
            let parts = solids_of(l.body.as_ref().unwrap(), &bodies.assemblies);
            assert_eq!(parts.len(), shown.skins.len());
            for ((name, at), worn) in parts.iter().zip(&shown.skins) {
                let spec = bodies.solids.iter().find(|s| s.name == *name).unwrap();
                let (low, high) = nihilo_solid::build(spec).unwrap().bounds().unwrap();
                let seen = one.shapes[worn.shape].corners_mm();
                for a in 0..3 {
                    let ends = seen.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| (l.min(p[a]), h.max(p[a])));
                    let near = |x: f64, y: f64| (x - y).abs() < ERROR_MM + 0.01;
                    assert!(near(ends.0, low[a]) && near(ends.1, high[a]), "{name} of {}: {ends:?} {low:?} {high:?}", l.name);
                }
                let (here, there): (nihilo_motion::space::Pose, Pose) = (worn.pose, *at);
                assert!((0..3).all(|a| (here.at[a] * 1e3 - there.at_mm[a]).abs() < 1e-9), "{name} of {}", l.name);
            }
        }
    }
}
