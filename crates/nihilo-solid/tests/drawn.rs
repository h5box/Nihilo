//! Forms from files: what other programs write comes in with the numbers that they give it, and what is wrong is refused at
//! its place.

mod common;

use common::skin::{Shell, stl};
use nihilo_ir::solid::{Drawn, Feature, Form, Pose, SolidSpec, Work};
use nihilo_ir::{Diag, Severity};
use nihilo_solid::{Mesh, build, judge};
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;

fn from(file: &str, unit_mm: Option<f64>, data: Vec<u8>) -> SolidSpec {
    let work = Work::File(Drawn { file: file.into(), unit_mm, data });
    let features = vec![Feature { name: "file".into(), work, span: None }];
    SolidSpec { features, material: "PLA".into(), ..SolidSpec::new("Trunk", "") }
}

fn refused(spec: &SolidSpec) -> Diag {
    let e = build(spec).expect_err("it should be refused");
    assert_eq!((e.code.as_str(), e.severity), ("M016", Severity::Error), "{e:?}");
    assert_eq!(e.subject, ["Trunk/file"]);
    assert!(e.help.is_some());
    e
}

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn files_of_others_have_the_numbers_of_others() {
    let dir = Dir(std::env::temp_dir().join(format!("nihilo-drawn-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    std::fs::write(dir.0.join("skin.stl"), stl(&Shell::default().mesh())).unwrap();
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    let run = Command::new(python).arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/drawn.py")).arg(&dir.0).output();
    let Ok(run) = run else { return eprintln!("skipped: no Python (set NIHILO_PYTHON)") };
    let text = String::from_utf8(run.stdout).unwrap();
    if text.trim() == "missing" {
        return eprintln!("skipped: no Python with cadquery-ocp and trimesh (set NIHILO_PYTHON)");
    }
    // The writer of STEP talks as well.
    let Some(all) = text.lines().find(|l| l.starts_with('{')) else {
        panic!("no answer, {}: {text}{}", run.status, String::from_utf8_lossy(&run.stderr));
    };
    let all: Value = serde_json::from_str(all).unwrap();
    assert_eq!(all.as_object().unwrap().len(), 10, "{all:#}");
    for (file, theirs) in all.as_object().unwrap() {
        let step = file.ends_with(".step");
        let spec = from(file, (!step).then_some(1.0), std::fs::read(dir.0.join(file)).unwrap());
        // One free form in another: the reader would not finish, and says so.
        if file == "hollow.step" {
            assert!(refused(&spec).message.contains("its free forms are more than"));
            continue;
        }
        let s = build(&spec).unwrap_or_else(|e| panic!("{file}: {}", e.render(None)));
        assert_eq!(s.is_exact(), step);
        let number = |v: &Value| v.as_f64().unwrap();
        // An STL has numbers of seven digits, and what is neither round nor flat is measured by triangles.
        let error = if file == "egg.step" { 5e-4 } else { 2e-6 };
        let near = |ours: f64, theirs: f64, scale: f64, what: &str| {
            assert!((ours - theirs).abs() < error * scale, "{file}, {what}: {ours} instead of {theirs}");
        };
        near(s.volume(), number(&theirs["volume"]), s.volume(), "volume");
        near(s.area(), number(&theirs["area"]), s.area(), "area");
        (0..3).for_each(|i| near(s.centre()[i], number(&theirs["centre"][i]), 30.0, "centre"));
        // In g/cm3, mm3 and mm2 it comes in 1e-12 kg m2.
        let own = s.mass(1.0).inertia.map(|v| v * 1e12);
        let most = own.iter().fold(0.0_f64, |a, b| a.max(b.abs()));
        (0..6).for_each(|i| near(own[i], number(&theirs["inertia"][i]), most, "inertia"));
        // Its triangles enclose the same.
        let mesh = s.mesh(0.01).unwrap();
        assert!((mesh.volume() / s.volume() - 1.0).abs() < 3e-3, "{file}: {} instead of {}", mesh.volume(), s.volume());
    }
}

/// What this program writes itself it reads again as the same.
#[test]
fn a_solid_of_ours_comes_back() {
    let here = [Pose::default()];
    let ours = SolidSpec::new("Bracket", "#8090a0")
        .add("foot", Form::Box { low: [0.0; 3], high: [60.0, 40.0, 8.0] }, &here)
        .add("wall", Form::Box { low: [0.0; 3], high: [8.0, 40.0, 50.0] }, &here)
        .cut("hole", Form::Cylinder { radius: 2.75, height: 10.0 }, &[Pose::at(40.0, 20.0, -1.0)])
        .round("bend", 4.0, &[("wall.right", "foot.top")]);
    let ours = build(&ours).unwrap();
    let back = build(&from("bracket.step", None, ours.step().unwrap().into_bytes())).unwrap();
    assert!((back.volume() / ours.volume() - 1.0).abs() < 1e-9 && (back.area() / ours.area() - 1.0).abs() < 1e-9);
    (0..3).for_each(|i| assert!((back.centre()[i] - ours.centre()[i]).abs() < 1e-9));
    let mesh = ours.mesh(0.01).unwrap();
    let back = build(&from("bracket.stl", Some(1.0), mesh.stl("Bracket"))).unwrap();
    assert!((back.volume() / mesh.volume() - 1.0).abs() < 1e-6);
    assert_eq!(back.mesh(0.01).unwrap().triangles.len(), mesh.triangles.len());
}

#[test]
fn a_good_skin_passes_and_a_unit_is_only_a_scale() {
    let shell = Shell::default();
    let spec = from("trunk.stl", Some(1.0), stl(&shell.mesh()));
    let s = build(&spec).unwrap();
    let found = judge(&spec, &s).unwrap();
    // It hangs over, and somebody has to know that; nothing else is wrong.
    assert!(found.0.iter().all(|d| d.severity == Severity::Note), "{:#?}", found.0);
    let small: Vec<_> = shell.mesh().corners.iter().map(|c| c.map(|v| v / 25.4)).collect();
    let inches = build(&from("trunk.stl", Some(25.4), stl(&Mesh { corners: small, ..shell.mesh() }))).unwrap();
    assert!((inches.volume() / s.volume() - 1.0).abs() < 1e-5);
}

#[test]
fn a_wrong_unit_is_seen_by_the_size() {
    let mesh = Shell::default().mesh();
    let metres = Mesh { corners: mesh.corners.iter().map(|c| c.map(|v| v / 1000.0)).collect(), ..mesh.clone() };
    let e = refused(&from("trunk.stl", Some(1.0), stl(&metres)));
    assert!(e.message.contains("0.168") && e.message.contains("its unit is wrong"), "{}", e.message);
    assert!(e.help.as_ref().unwrap().starts_with("`in m` would make it 168"), "{:?}", e.help);
    let e = refused(&from("trunk.stl", Some(1000.0), stl(&mesh)));
    assert!(e.help.unwrap().starts_with("`in mm` would make it 168"));
}

#[test]
fn a_hole_in_the_mesh_is_found_where_it_is() {
    let mut mesh = Shell::default().mesh();
    // Those near the highest point.
    let near = |t: &[u32; 3]| t.iter().all(|i| mesh.corners[*i as usize][2] > 118.0);
    let (gone, left): (Vec<_>, Vec<_>) = mesh.triangles.iter().partition(|t| near(t));
    assert!(!gone.is_empty());
    mesh.triangles = left;
    let e = refused(&from("trunk.stl", Some(1.0), stl(&mesh)));
    assert!(e.message.contains("is not closed: it has "), "{}", e.message);
    let z: f64 = e.message.split_whitespace().last().unwrap().parse().unwrap();
    assert!((115.0..125.0).contains(&z), "{}", e.message);
}

#[test]
fn a_mesh_that_faces_the_wrong_way_is_told_apart() {
    let mesh = Shell::default().mesh();
    let turned = |some: &dyn Fn(usize) -> bool| {
        let one = |(i, t): (usize, &[u32; 3])| if some(i) { [t[0], t[2], t[1]] } else { *t };
        Mesh { triangles: mesh.triangles.iter().enumerate().map(one).collect(), ..mesh.clone() }
    };
    let of = |m: &Mesh| refused(&from("trunk.stl", Some(1.0), stl(m))).message;
    assert!(of(&turned(&|_| true)).contains("is inside out"));
    assert!(of(&turned(&|i| (100..110).contains(&i))).contains("has triangles that face the wrong way"));
    // The hollow of a ball that faces like the ball: a second ball in the first one.
    let ball = |radius: f64, back: bool| {
        let m = Mesh::rod(radius, 2.0 * radius, 0.1).placed(&Pose::at(0.0, 0.0, -radius));
        let one = |t: &[u32; 3]| if back { [t[0], t[2], t[1]] } else { *t };
        Mesh { triangles: m.triangles.iter().map(one).collect(), ..m }
    };
    let both = |a: &Mesh, b: &Mesh| {
        let first = a.corners.len() as u32;
        let corners = a.corners.iter().chain(&b.corners).copied().collect();
        Mesh { corners, triangles: a.triangles.iter().copied().chain(b.triangles.iter().map(|t| t.map(|i| i + first))).collect() }
    };
    assert!(build(&from("trunk.stl", Some(1.0), stl(&both(&ball(20.0, false), &ball(15.0, true))))).is_ok());
    let text = of(&both(&ball(20.0, false), &ball(15.0, false)));
    assert!(text.contains("lie in one another, 30."), "{text}");
    let beside = ball(5.0, true).placed(&Pose::at(60.0, 0.0, 0.0));
    assert!(of(&both(&ball(20.0, false), &beside)).contains("is inside out in a part: 10.0 mm at 60"));
    let beside = ball(5.0, false).placed(&Pose::at(60.0, 0.0, 0.0));
    let text = of(&both(&ball(20.0, false), &beside));
    assert!(text.contains("holds 2 bodies that do not touch") && text.contains("at 60.0 0.0 0.0"), "{text}");
}

#[test]
fn a_broken_file_is_told_by_what_is_missing() {
    let whole = stl(&Shell::default().mesh());
    let of = |file: &str, data: &[u8]| refused(&from(file, file.ends_with(".stl").then_some(1.0), data.to_vec())).message;
    assert!(of("a.stl", &whole[..whole.len() / 2]).contains("triangles and ends after"));
    assert!(of("a.stl", &whole[..50]).contains("too short"));
    assert!(of("a.stl", b"").contains("too short"));
    let mut empty = vec![0; 84];
    assert!(of("a.stl", &empty).contains("has no triangles"));
    empty.extend([[0; 12], [255; 12], [0; 12], [0; 12]].concat());
    empty.extend([0, 0]);
    empty[80] = 1;
    assert!(of("a.stl", &empty).contains("is no number"));
    let text = "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 zero\nendloop\nendfacet\nendsolid";
    assert!(of("a.stl", text.as_bytes()).contains("line 6 has no three numbers"));
    assert!(of("a.stl", text.replace("zero", "0").replace("endsolid", "").as_bytes()).contains("before its `endsolid`"));
    assert!(of("a.step", b"ISO-10303-21; HEADER;").contains("cannot be read"));
    assert!(of("a.step", &[0xff; 200]).contains("cannot be read"));
}

#[test]
fn a_thin_wall_is_refused_at_its_place() {
    // Half a millimetre all around: nobody prints that.
    let thin = Shell { wall_mm: 0.5, ..Shell::default() };
    let mut spec = from("trunk.stl", Some(1.0), stl(&thin.mesh()));
    let of = |spec: &SolidSpec| judge(spec, &build(spec).unwrap()).unwrap().0.into_iter().find(|d| d.severity != Severity::Note);
    let d = of(&spec).unwrap();
    assert_eq!((d.code.as_str(), d.severity), ("M006", Severity::Error), "{d:?}");
    assert!(d.message.contains("has a wall of 0.4") || d.message.contains("has a wall of 0.5"), "{}", d.message);
    // In one place only, where the outside has a dent.
    let dent = Shell { dent_mm: 2.0, ..Shell::default() };
    let d = of(&from("trunk.stl", Some(1.0), stl(&dent.mesh()))).unwrap();
    let place: Vec<f64> =
        d.message.split(" mm at ").nth(1).unwrap().split(';').next().unwrap().split(' ').map(|v| v.parse().unwrap()).collect();
    assert!(place[0] > 60.0 && place[1].abs() < 12.0, "{}", d.message);
    // Who means it says so.
    spec.thin = vec![("file".into(), 0.4)];
    assert!(of(&spec).is_none(), "{:?}", of(&spec));
}

/// Free forms run out in lips, creases and splinters. None of them is a wall, and a wall behind them is still told.
#[test]
fn a_lip_is_no_thin_wall_and_does_not_hide_one() {
    // A plate 3 mm thick and 60 mm wide, with a lip of 0.2 mm so far beyond its right side and a tongue of 0.4 mm on its left.
    let thing = |lip: f64, tongue: f64| {
        let outline = [
            (0.0, 0.0),
            (60.0 + lip, 0.0),
            (60.0 + lip, 0.2),
            (60.0, 0.2),
            (60.0, 3.0),
            (0.0, 3.0),
            (0.0, 0.4),
            (-tongue, 0.4),
            (-tongue, 0.0),
        ];
        let corners = [0.0, 60.0].iter().flat_map(|y| outline.map(|(x, z)| [x, *y, z])).collect();
        // The front, then the back.
        let front = [[0, 1, 3], [1, 2, 3], [0, 3, 6], [3, 4, 5], [3, 5, 6], [0, 6, 7], [0, 7, 8]];
        let mut triangles: Vec<[u32; 3]> = front.to_vec();
        triangles.extend(front.map(|[a, b, c]| [a + 9, c + 9, b + 9]));
        triangles.extend((0..9).flat_map(|i| [[i, i + 9, (i + 1) % 9], [(i + 1) % 9, i + 9, (i + 1) % 9 + 9]]));
        let spec = from("skins/plate.stl", Some(1.0), stl(&Mesh { corners, triangles }));
        let said = judge(&spec, &build(&spec).unwrap()).unwrap().0;
        said.into_iter().filter(|d| d.code == "M006" && d.message.contains("wall")).collect::<Vec<_>>()
    };
    assert!(thing(2.0, 3.0).is_empty(), "{:?}", thing(2.0, 3.0));
    let [d] = &thing(2.0, 15.0)[..] else { panic!("{:?}", thing(2.0, 15.0)) };
    assert!(d.message.contains("a wall of 0.40 mm at -"), "{d:?}");
}

/// A hole beside a file is one that the file has: whoever measures wrong is told so.
#[test]
fn the_holes_of_a_file_are_where_the_source_says() {
    let dir = Dir(std::env::temp_dir().join(format!("nihilo-holes-{}", std::process::id())));
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    // A hole of 4 mm from below, one of 3 mm with a cone of 7 mm from the right.
    let plain = |r: f64, h: f64| Form::Cylinder { radius: r, height: h };
    let across = Pose { at_mm: [20.0, 0.0, 12.0], ..Pose::facing(0, false) };
    let cone = nihilo_ir::solid::Loop::polygon(&[[0.0, 0.0], [3.5, 0.0], [1.5, 2.0], [1.5, 9.0], [0.0, 9.0]]);
    let block = SolidSpec::new("Block", "")
        .add("body", Form::Box { low: [-20.0, -15.0, 0.0], high: [20.0, 15.0, 20.0] }, &[Pose::default()])
        .cut("below", plain(2.0, 8.0), &[Pose::at(-8.0, 3.0, 0.0)])
        .cut("side", Form::Turned { outline: cone.into() }, &[across]);
    std::fs::write(dir.0.join("block.stl"), build(&block).unwrap().mesh(0.01).unwrap().stl("Block")).unwrap();
    std::fs::write(dir.0.join("nihilo.toml"), "[device]\nname = \"lamp\"\n").unwrap();
    let as_drawn = build(&from("block.stl", Some(1.0), std::fs::read(dir.0.join("block.stl")).unwrap())).unwrap().volume();
    let told = |holes: &str| {
        let text = format!(
            "solid Block {{ file \"block.stl\" in mm; material \"PLA\"; {holes} }}\n\
             device Lamp {{\nnet V 3.3V\nnet GND ground\nV -- r: Res(1k) -- GND\n}}\n"
        );
        std::fs::write(dir.0.join("hw/main.nhl"), text).unwrap();
        let c = nihilo_lang::compile(&nihilo_lang::Project::load(&dir.0).unwrap());
        if c.diags.has_errors() {
            return c.diags.0.iter().map(|d| format!("{} {}", d.code, d.message)).collect::<Vec<_>>();
        }
        let solid = build(&c.solids[0]).unwrap();
        // The file stays what it is.
        assert_eq!(solid.volume(), as_drawn);
        let found = judge(&c.solids[0], &solid).unwrap().0;
        found.into_iter().filter(|d| d.code == "M016").map(|d| format!("{} {}", d.subject[0], d.message)).collect()
    };
    let good = "hole below 4mm from back z at -8mm 3mm 0mm depth 7.5mm; hole side 3mm from x at 20mm 0mm 12mm depth 8.5mm cone 7mm";
    assert_eq!(told(good), [""; 0]);
    let wrong = [
        ("hole below 4mm from back z at -8mm 4mm 0mm", "Block/below Block has no hole below of 4 mm at -8 4 0 mm: there is material in it"),
        (
            "hole below 4mm from back z at -8mm 3mm 0mm depth 9mm",
            "Block/below Block has no hole below of 4 mm at -8 3 0 mm: there is material in it",
        ),
        (
            "hole below 2mm from back z at -8mm 3mm 0mm",
            "Block/below Block has no hole below of 2 mm at -8 3 0 mm: there is no wall around it",
        ),
        ("hole side 3mm from 0 1 0 at 20mm 0mm 12mm", "Block/side Block has no hole side of 3 mm at 20 0 12 mm: there is material in it"),
        ("hole side 3mm in body.top through", "E020"),
        ("hole side 3mm from 0 0 0 at 20mm 0mm 12mm", "E021"),
        ("hole side 3mm from x at 20mm 0mm 12mm cone 2mm", "E021"),
        ("box more 3mm x 3mm x 3mm", "E020"),
    ];
    for (hole, says) in wrong {
        let found = told(hole);
        assert!(found.len() == 1 && found[0].starts_with(says), "{hole}: {found:#?}");
    }
}
