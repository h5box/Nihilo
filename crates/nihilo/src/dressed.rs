//! The links of a machine as what they are made of, for its films.

use crate::apart;
use crate::hits::solids_and_skins;
use crate::made_by::SKINS;
use nihilo_ir::assembly::AssemblySpec;
use nihilo_ir::machine::Machine;
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::SolidSpec;
use nihilo_lab::kept::{self, Kept};
use nihilo_lang::Bodies;
use nihilo_motion::film::{Film, Skin, Worn};
use nihilo_motion::machine::Moving;
use nihilo_motion::space::{Pose, V3};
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
    /// The ways apart are those of the whole machine, from all links at once, and not of each link by itself.
    pub whole: bool,
}

fn surface(skin: &Skin) -> apart::Surface {
    let corners = skin.corners_mm();
    skin.faces().iter().map(|t| t.map(|i| corners[i as usize])).collect::<Vec<_>>().into()
}

/// How far from its place in the whole machine a solid of a link may stand to be the same one, mm.
const SAME_MM: f64 = 1.0;

/// If the source says how the whole machine is put together: by that how far each solid of each link goes, in the axes of its link. None if a
/// link has something that is not there.
fn together(m: &Machine, all: &[AssemblySpec], shape: &dyn Fn(&str) -> Option<apart::Surface>) -> Option<Vec<Vec<Vec<V3>>>> {
    let whole = m.body.as_ref()?;
    let mut there: Vec<Option<_>> = solids_and_skins(whole, all).into_iter().zip(apart::ways(whole, all, shape)).map(Some).collect();
    let stand = m.at_zero();
    let mut out = Vec::new();
    for (l, at) in m.links.iter().zip(&stand) {
        let Some(body) = &l.body else { continue };
        let back = nihilo_ir::solid::Pose { at_mm: [0.0; 3], quat: [at.quat[0], -at.quat[1], -at.quat[2], -at.quat[3]] };
        let own = solids_and_skins(body, all).into_iter().map(|s| {
            let here = s.pose.then(at).at_mm;
            let near = there.iter().enumerate().filter_map(|(i, x)| {
                let p = &x.as_ref().filter(|x| x.0.name == s.name)?.0.pose.at_mm;
                Some(((0..3).map(|k| (p[k] - here[k]).powi_(2)).sum::<f64>().sqrt(), i))
            });
            let (mm, i) = near.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?;
            let (_, ways) = there[i].take().filter(|_| mm <= SAME_MM)?;
            Some(ways.into_iter().map(|w| back.direction(w)).collect())
        });
        out.push(own.collect::<Option<Vec<Vec<V3>>>>()?);
    }
    Some(out)
}

impl Wardrobe {
    pub fn new(m: &Machine, moving: &Moving, bodies: Option<&Bodies>) -> Wardrobe {
        let mut out = Wardrobe { shapes: Vec::new(), links: Vec::new(), plain: Vec::new(), whole: false };
        let within = |body: &String| bodies.map(|b| solids_and_skins(body, &b.assemblies)).unwrap_or_default();
        let specs: BTreeMap<&str, &SolidSpec> =
            bodies.iter().flat_map(|b| b.solids.iter().chain(&b.scenery)).map(|s| (s.name.as_str(), s)).collect();
        let mut wanted: Vec<&SolidSpec> = Vec::new();
        let in_scene = m.loose_things().iter().filter_map(|l| l.body.as_ref());
        for piece in m.links.iter().filter_map(|l| l.body.as_ref()).chain(in_scene).flat_map(within) {
            if let Some(s) = specs.get(piece.name.as_str()).filter(|s| wanted.iter().all(|w| w.name != s.name)) {
                wanted.push(s);
            }
        }
        let kept = bodies.map_or_else(Kept::nowhere, |b| Kept::made_by(b.project.build_dir(), "skins", SKINS));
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
        let surfaces: BTreeMap<&str, apart::Surface> = place.iter().map(|(name, i)| (*name, surface(&out.shapes[*i]))).collect();
        let shape = |name: &str| surfaces.get(name).cloned();
        let all_assemblies = bodies.map_or(&[][..], |b| &b.assemblies);
        let mut together = together(m, all_assemblies, &shape).map(Vec::into_iter);
        out.whole = together.is_some();
        for (l, &link) in m.links.iter().zip(&moving.links) {
            let Some(body) = &l.body else {
                out.plain.push(match l.shapes.is_empty() {
                    true => format!("{} not at all, for nobody says what shape it has", l.name),
                    false => format!("{} as the box or cylinder of its source, for it has no `body`", l.name),
                });
                continue;
            };
            let by_whole = together.as_mut().and_then(Iterator::next);
            let solids = within(body);
            let lost: Vec<&str> = solids.iter().map(|s| s.name.as_str()).filter(|n| !place.contains_key(n)).collect();
            if solids.is_empty() || !lost.is_empty() {
                out.plain.push(format!("{} not as its `body`, for no solid can be made of {}", l.name, lost.join(", ")));
                continue;
            }
            let ways = by_whole.unwrap_or_else(|| apart::ways(body, all_assemblies, &shape));
            let worn = solids.iter().zip(ways).map(|(s, ways)| Worn {
                shape: place[s.name.as_str()],
                pose: s.pose.into(),
                colour: Some(specs[s.name.as_str()].color.clone()).filter(|c| !c.is_empty()),
                cover: s.skin,
                out: ways.into_iter().map(|w| w.map(|x| x * 1e-3)).collect(),
            });
            out.links.push((link, worn.collect()));
        }
        for (l, &link) in m.loose_things().iter().zip(&moving.things) {
            let Some(body) = &l.body else { continue };
            let Some(&shape) = place.get(body.as_str()) else {
                out.plain.push(format!("{} not as its `body`, for no solid can be made of {body}", l.name));
                continue;
            };
            // One cup, and several of it in other colours.
            let colour = l.color.clone().or(Some(specs[body.as_str()].color.clone()).filter(|c| !c.is_empty()));
            out.links.push((link, vec![Worn { shape, pose: Pose::NONE, colour, cover: false, out: Vec::new() }]));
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
        film.whole = self.whole;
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
    use nihilo_ir::solid;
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
                let (here, there): (Pose, solid::Pose) = (worn.pose, *at);
                assert!((0..3).all(|a| (here.at[a] * 1e3 - there.at_mm[a]).abs() < 1e-9), "{name} of {}", l.name);
            }
        }
    }

    /// The cups of examples/fetch are hollow and have their colours, and nobody is asked to make one.
    #[test]
    fn what_is_loose_wears_what_it_looks_like() {
        let at = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/fetch");
        let Ok(Found::Machine(project)) = Found::load(&at) else { panic!("examples/fetch is a machine") };
        let c = compile_machine(&project);
        let (m, bodies) = (c.machine.unwrap(), c.bodies.unwrap());
        assert!(bodies.solids.iter().all(|s| s.name != "Cup") && bodies.scenery.iter().map(|s| &s.name).eq(["Cup"]));
        let (moving, _) = Moving::new(&m, |_| None);
        let one = Wardrobe::new(&m, &moving, Some(&bodies));
        let mut film = Film::new(&moving.bodies, 1.0, &[moving.bodies.poses(&moving.bodies.at_start())]);
        one.dress(&mut film);
        let worn: Vec<&Worn> = moving.things.iter().flat_map(|t| &film.links[*t].skins).collect();
        assert!(worn.len() == 2 && worn[0].shape == worn[1].shape && worn[0].colour != worn[1].colour, "{worn:?}");
        // It looks as large as what the fingers meet, and holds something.
        let skin = &one.shapes[worn[0].shape];
        let Some(nihilo_motion::model::Solid { shape: nihilo_motion::model::Shape::Cylinder { radius, half }, .. }) =
            moving.bodies.links[moving.things[0]].solids.first()
        else {
            panic!("the cup is a cylinder");
        };
        let corners = skin.corners_mm();
        let across = corners.iter().map(|p| p[0].hypot_(p[1])).fold(0.0, f64::max);
        let high = corners.iter().map(|p| p[2]).fold(0.0, f64::max);
        assert!((across - radius * 1e3).abs() < 0.3 && (high - half * 2e3).abs() < 0.3, "{across} {high}");
        assert!(corners.iter().any(|p| p[2] < 10.0 && p[2] > 0.5 && p[0].hypot_(p[1]) < radius * 1e3 - 1.0), "it is full");
    }

    /// The blower says how all of it is put together, so its wheel leaves along its axle although it is a link of its own, the cells leave
    /// with the tray through the open end of the handle, and nothing goes sideways.
    #[test]
    fn a_whole_machine_comes_apart_as_it_was_put_together() {
        let at = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/blower");
        let Ok(Found::Machine(project)) = Found::load(&at) else { panic!("examples/blower is a machine") };
        let c = compile_machine(&project);
        let (m, bodies) = (c.machine.unwrap(), c.bodies.unwrap());
        let (moving, _) = Moving::new(&m, |_| None);
        let one = Wardrobe::new(&m, &moving, Some(&bodies));
        assert!(one.whole);
        let ways = |link: &str, solid: &str| {
            let i = m.links.iter().position(|l| l.name == link).unwrap();
            let which = solids_of(m.links[i].body.as_ref().unwrap(), &bodies.assemblies).iter().position(|p| p.0 == solid).unwrap();
            let worn = &one.links.iter().find(|l| l.0 == moving.links[i]).unwrap().1[which];
            worn.out.iter().fold([0.0; 3], |s, v| [0, 1, 2].map(|k| s[k] + v[k] * 1e3))
        };
        // The outlet of the shell is at the end of y, the grille at its beginning.
        let order = [("handle", "Stator"), ("wheel", "Bell"), ("wheel", "Impeller"), ("handle", "Guard")].map(|(l, s)| ways(l, s));
        for w in &order {
            assert!(w[1] < 0.0 && w[0].abs() < 1e-6 && w[2].abs() < 1e-6, "{order:?}");
        }
        assert!(order.windows(2).all(|w| w[1][1] < w[0][1]), "{order:?}");
        let (tray, foot) = (ways("handle", "Tray"), ways("handle", "Foot"));
        assert!(tray[2] < -80.0 && foot[2] < tray[2], "{tray:?} {foot:?}");
    }
}
