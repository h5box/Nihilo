//! The duck of the examples in its shells, and copies of them that somebody has spoilt: `check` refuses each, and says where.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

type V = [f64; 3];
type Triangle = [V; 3];

const TRUNK: [&str; 6] = ["trunk_back", "trunk_front", "trunk_belly", "trunk_hatch", "wing_left", "wing_right"];
/// Where the hole for the button LEVEL goes through the breast, along x: y and z in the axes of the trunk, and its radius.
const LEVEL: ([f64; 2], f64) = ([-42.5, 17.0], 2.1);

struct Duck(PathBuf);

impl Drop for Duck {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for f in std::fs::read_dir(from).unwrap().map(Result::unwrap).filter(|f| f.file_name() != "build") {
        let to = to.join(f.file_name());
        if f.file_type().unwrap().is_dir() {
            copy(&f.path(), &to);
        } else {
            std::fs::copy(f.path(), to).unwrap();
        }
    }
}

fn read(stl: &[u8]) -> Vec<Triangle> {
    let number = |b: &[u8]| f64::from(f32::from_le_bytes(b.try_into().unwrap()));
    stl[84..].as_chunks::<50>().0.iter().map(|t| [0, 1, 2].map(|k| [0, 1, 2].map(|i| number(&t[12 + 12 * k + 4 * i..][..4])))).collect()
}

fn write(all: &[Triangle]) -> Vec<u8> {
    let mut out = vec![0u8; 80];
    out.extend((all.len() as u32).to_le_bytes());
    for t in all {
        // Readers take the way a triangle looks from the order of its corners.
        out.extend([0u8; 12]);
        t.iter().flatten().for_each(|v| out.extend((*v as f32).to_le_bytes()));
        out.extend([0u8; 2]);
    }
    out
}

impl Duck {
    fn new() -> Duck {
        let duck = Duck(std::env::temp_dir().join(format!("nihilo-duck-{}", std::process::id())));
        copy(&source(), &duck.0);
        duck
    }

    /// The findings of `check`, each as its severity, its code and its message.
    fn check(&self) -> Vec<String> {
        let out = Command::new(env!("CARGO_BIN_EXE_nihilo"))
            .args(["--json", "check"])
            .env("NIHILO_CACHE", self.0.join("cache"))
            .env("NIHILO_REGISTRY", Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry"))
            .current_dir(&self.0)
            .output()
            .unwrap();
        let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
        let word = |d: &Value, key: &str| d[key].as_str().unwrap().to_string();
        let all = v["diagnostics"].as_array().unwrap().iter();
        all.map(|d| format!("{} {} {}", word(d, "severity"), word(d, "code"), word(d, "message"))).collect()
    }

    /// The errors with some of the shells changed.
    fn spoilt(&self, which: &[&str], how: impl Fn(&mut Vec<Triangle>)) -> Vec<String> {
        for name in which {
            let mut all = read(&std::fs::read(source().join(format!("skins/{name}.stl"))).unwrap());
            how(&mut all);
            std::fs::write(self.0.join(format!("skins/{name}.stl")), write(&all)).unwrap();
        }
        let found = self.check();
        for name in which {
            std::fs::copy(source().join(format!("skins/{name}.stl")), self.0.join(format!("skins/{name}.stl"))).unwrap();
        }
        found.into_iter().filter(|f| f.starts_with("error ")).collect()
    }
}

/// How it is screwed together: each screw finds its hole and its thread, and one that is as long as somebody first thought does not.
#[test]
fn the_whole_duck_goes_together() {
    let duck = Duck(std::env::temp_dir().join(format!("nihilo-duckling-{}", std::process::id())));
    copy(&source(), &duck.0);
    let main = std::fs::read_to_string(source().join("hw/main.nhl")).unwrap();
    let cases = [
        // The shells of the shank stand 9 mm before the case of the servo.
        ("shank-outer \"M2\" 12mm", "shank-outer \"M2\" 8mm", "M010 LeftLeg: the screws shank-outer find no thread in their 8 mm"),
        // Below the inner shell of the thigh is no room for the higher heads.
        ("knee-right \"M3\" 5mm button in", "knee-right \"M3\" 5mm in", "M009 LeftLeg: SkinThighInnerLeft would be up to "),
        // The bracket of the leg passes before this one.
        ("in left-seat.servo-1", "in left-seat.servo-2", "M009 Duckling: left-leg.bracket would be up to "),
        // The knee comes along the shank and not along an axis.
        ("as shank from 0.673 0 -0.74", "as shank from x", "M009 LeftLeg: shank.KneeToAnkleLeftSheet does not get to its place"),
    ];
    // All at once, for one look at the duck takes long.
    let mut spoilt = main;
    for (from, to, _) in cases {
        assert!(spoilt.contains(from), "{from}");
        spoilt = spoilt.replace(from, to);
    }
    std::fs::write(duck.0.join("hw/main.nhl"), spoilt).unwrap();
    let found = duck.check();
    for (_, to, says) in cases {
        assert!(found.iter().any(|f| f.starts_with(&format!("error {says}"))), "{to}: {found:#?}");
    }
}

fn source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/duck")
}

fn corners(all: &mut [Triangle]) -> impl Iterator<Item = &mut V> {
    all.iter_mut().flatten()
}

/// How far it is from a point along a way to a triangle.
fn meets([a, b, c]: &Triangle, from: V, way: V) -> Option<f64> {
    let sub = |a: V, b: V| [0, 1, 2].map(|i| a[i] - b[i]);
    let dot = |a: V, b: V| (0..3).map(|i| a[i] * b[i]).sum::<f64>();
    let cross = |a: V, b: V| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let (u, v, s) = (sub(*b, *a), sub(*c, *a), sub(from, *a));
    let p = cross(way, v);
    let det = dot(u, p);
    let q = cross(s, u);
    let (x, y, far) = (dot(s, p) / det, dot(way, q) / det, dot(v, q) / det);
    (det.abs() > 1e-9 && x >= 0.0 && y >= 0.0 && x + y <= 1.0 && far > 0.0).then_some(far)
}

/// The hole of the button with another radius.
fn level(radius: f64) -> impl Fn(&mut Vec<Triangle>) {
    move |all| {
        let ([y, z], was) = LEVEL;
        let mut n = 0;
        for p in corners(all) {
            let away = [p[1] - y, p[2] - z];
            let far = (away[0] * away[0] + away[1] * away[1]).sqrt();
            if (far - was).abs() < 0.03 {
                (p[1], p[2]) = (y + away[0] * radius / far, z + away[1] * radius / far);
                n += 1;
            }
        }
        assert!(n > 500, "only {n} corners are at the hole");
    }
}

/// One after the other: each keeps all cores busy.
#[test]
fn the_skin_passes_and_seven_spoilt_copies_do_not() {
    let duck = Duck::new();
    let good = duck.check();
    let of = |code: &str| good.iter().filter(|f| f.split(' ').nth(1) == Some(code)).count();
    assert!(good.iter().all(|f| !f.starts_with("error ")), "{good:#?}");
    // Nothing is told once for each of its 76 prints.
    assert_eq!(["M006", "M017", "M018"].map(of), [1, 0, 0], "{good:#?}");
    assert!(good.iter().any(|f| f.starts_with("note M006 65 solids need supports, most of all SkinTrunkBack below ")), "{good:#?}");

    // Each of `says`, words that stand in one error, and no error with another code than these.
    let refused = |what: &str, found: Vec<String>, codes: &[&str], says: &[&[&str]]| {
        println!("{what}: {found:#?}");
        assert!(found.iter().all(|f| codes.contains(&f.split(' ').nth(1).unwrap())), "{what}: {found:#?}");
        for words in says {
            assert!(found.iter().any(|f| words.iter().all(|w| f.contains(w))), "{what}: nothing says {words:?}: {found:#?}");
        }
    };

    let names: Vec<String> = std::fs::read_dir(source().join("skins"))
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect::<Vec<_>>()
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "stl"))
        .map(|p| p.file_stem().unwrap().to_str().unwrap().to_string())
        .collect();
    let all: Vec<&str> = names.iter().map(String::as_str).collect();
    assert_eq!(all.len(), 49);

    let small = duck.spoilt(&all, |s| corners(s).for_each(|p| *p = p.map(|v| 0.9 * v)));
    // Its holes are not where the source says, and the screws find that out as well.
    let says: [&[&str]; 5] = [
        &["M016 SkinTrunkBack has no hole keel of 3.4 mm"],
        &["M010 Duckling: the screws belly do not go into SkinTrunkBelly"],
        &["M009 Trunk: SkinTrunkBack would be ", " deep in Keel"],
        &["M017 duck: Head.HeadRollMount sticks out of all skins"],
        &["J028 neck_pitch cannot go as far"],
    ];
    refused("10 % smaller", small, &["M009", "M010", "M016", "M017", "M018", "J028"], &says);

    let moved = duck.spoilt(&TRUNK, |s| corners(s).for_each(|p| p[0] += 5.0));
    let says: [&[&str]; 2] =
        [&["M009 Trunk: SkinTrunkBack would be ", " deep in Keel along -x"], &["J028 neck_pitch", "SkinTrunkBack of trunk"]];
    refused("5 mm ahead", moved, &["M009", "M010", "M016", "J028"], &says);

    let main = std::fs::read_to_string(source().join("hw/main.nhl")).unwrap();
    let line = |l: &str| if l.contains("file \"skins/") { l.replace("\" in mm;", "\" in m;") } else { l.into() };
    std::fs::write(duck.0.join("hw/main.nhl"), main.lines().map(|l| line(l) + "\n").collect::<String>()).unwrap();
    let metres = duck.spoilt(&[], |_| ());
    std::fs::write(duck.0.join("hw/main.nhl"), &main).unwrap();
    assert_eq!(metres.len(), 49, "{metres:#?}");
    refused("in metres", metres, &["M016"], &[&["skins/trunk_back.stl is 187241 x 159966 x 156933 mm large, so its unit is wrong"]]);

    let torn = duck.spoilt(&["head_top"], |s| drop(s.drain(500..506)));
    assert_eq!(torn.len(), 1, "{torn:#?}");
    refused("some triangles missing", torn, &["M016"], &[&["skins/head_top.stl is not closed: it has 2 holes"]]);

    // The inside of the breast comes nearer to the outside, 30 mm across.
    let thin = duck.spoilt(&["trunk_front"], |s| {
        let still = s.clone();
        let near = |p: &V| (p[1] * p[1] + (p[2] - 40.0) * (p[2] - 40.0)).sqrt() < 15.0;
        let mut n = 0;
        for p in corners(s).filter(|p| near(p)) {
            let from = [p[0] + 1e-3, p[1] + 1.3e-4, p[2] + 1.7e-4];
            let wall = still.iter().filter_map(|t| meets(t, from, [1.0, 0.0, 0.0])).fold(f64::INFINITY, f64::min);
            if wall > 0.6 && wall < 4.0 {
                p[0] += wall - 0.5;
                n += 1;
            }
        }
        println!("{n} corners are moved");
    });
    refused("a wall of 0.5 mm", thin, &["M006"], &[&["SkinTrunkFront has a wall of 0."]]);

    let says: [&[&str]; 1] = [&["M018 Trunk: SkinTrunkFront is before board/lvl (button)", "from 37.1 -42.5 17 towards 1 0 0"]];
    let shut = duck.spoilt(&["trunk_front"], level(0.05));
    assert_eq!(shut.len(), 1, "{shut:#?}");
    refused("an opening closed", shut, &["M018"], &says);
    // As it was drawn at first: 3.1 mm for a button that needs 4.
    let narrow = duck.spoilt(&["trunk_front"], level(1.55));
    assert_eq!(narrow.len(), 1, "{narrow:#?}");
    refused("an opening too narrow", narrow, &["M018"], &says);

    let wide = duck.spoilt(&TRUNK, |s| corners(s).for_each(|p| p[1] += 10.0 * (p[1] / 40.0).clamp(-1.0, 1.0)));
    let says: [&[&str]; 3] = [
        &["J040 SkinTrunkBack of trunk and SkinThighInnerLeft of left_thigh stand in each other"],
        &["J040 SkinTrunkBack of trunk and SkinThighInnerRight of right_thigh stand in each other"],
        &["J028 left_hip_roll cannot go as far"],
    ];
    refused("10 mm wider at each side", wide, &["J040", "J028", "M009", "M010", "M016", "M018"], &says);
}
