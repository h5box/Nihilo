//! From the text of a source to a solid, against closed formulas.

use nihilo_ir::Diag;
use nihilo_ir::solid::{Form, Made, Pose, SolidSpec, Work};
use nihilo_lang::{Compiled, Project, compile};
use nihilo_solid::{Solid, build, judge, strength};
use std::f64::consts::PI;

const DEVICE: &str = "
device Lamp {
    net V 3.3V
    net GND ground
    V -- r: Res(1k) -- GND
}
part Motor {
    class connector
    pin 1 A passive max 3A
    pin 2 B passive max 3A
    source { maker \"none\"; mpn \"M1\"; price 1USD from 1; as-of \"2026-12-24\" }
    footprint \"Two\" {
        pad 1 tht circle 1.7mm x 1.7mm at -1.27mm 0mm drill 1mm
        pad 2 tht circle 1.7mm x 1.7mm at 1.27mm 0mm drill 1mm
        courtyard 6mm x 3mm
    }
    body 5mm x 2.5mm x 8.6mm leads 3mm
    mount {
        hole collar 12mm depth 2mm
        hole shaft 6mm through
        hole screws 3mm through ring 4 across 20mm start 45deg
        cut box key from -1mm 5mm -2mm to 1mm 8mm 0mm
    }
}
";

fn compiled(text: &str) -> Compiled {
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), format!("{DEVICE}{text}"));
    compile(&project)
}

fn solid(text: &str) -> Solid {
    let c = compiled(text);
    assert!(!c.diags.has_errors(), "{:#?}", c.diags.0);
    build(&c.solids[0]).unwrap_or_else(|e| panic!("{e:#?}"))
}

#[track_caller]
fn volume(text: &str, want: f64) -> Solid {
    let s = solid(text);
    assert!((s.volume() / want - 1.0).abs() < 1e-9, "{} instead of {want}", s.volume());
    s
}

fn disc(across: f64, height: f64) -> f64 {
    PI * across * across / 4.0 * height
}

const BRACKET: &str = r##"
solid Bracket {
    brief "Holds a motor"
    material "6061"
    made milled
    color "#a0a0a0"
    box foot from 0mm 0mm 0mm to 60mm 40mm 8mm
    box wall from 0mm 0mm 0mm to 8mm 40mm 60mm
    hole screws 5.5mm in foot.top through head 10mm depth 3mm at 30mm 8mm, 52mm 8mm, 30mm 32mm, 52mm 32mm
    round bend 4mm wall.right foot.top
    motor: Motor { in wall.left at 20mm 36mm }
    bevel rim 0.5mm screws.side foot.top
}
"##;

#[test]
fn a_bracket_with_a_motor() {
    let block = 60.0 * 40.0 * 8.0 + 8.0 * 40.0 * 52.0;
    let screws = 4.0 * (disc(10.0, 3.0) + disc(5.5, 5.0));
    let bend = (1.0 - PI / 4.0) * 16.0 * 40.0;
    // What the key way takes beyond the collar, which reaches up to y = sqrt(36 - x2).
    let key = 2.0 * (16.0 - 35.0_f64.sqrt() - 36.0 * (1.0_f64 / 6.0).asin());
    let motor = disc(12.0, 2.0) + disc(6.0, 6.0) + 4.0 * disc(3.0, 8.0) + key;
    let rims = 4.0 * 2.0 * PI * (5.0 + 0.5 / 3.0) * 0.125;
    let s = volume(BRACKET, block - screws + bend - motor - rims);
    let c = compiled(BRACKET);
    let spec = &c.solids[0];
    assert_eq!((spec.material.as_str(), spec.made, spec.color.as_str()), ("6061", Made::Milled, "#a0a0a0"));
    let motor = &spec.bought[0];
    assert_eq!((motor.name.as_str(), motor.part.as_str(), motor.pose.at_mm), ("motor", "Motor", [0.0, 20.0, 36.0]));
    assert_eq!(motor.pose.direction([0.0, 0.0, 1.0]), [-1.0, 0.0, 0.0]);
    // Up on the side is up outside, so the key is above the shaft.
    assert_eq!(motor.pose.point([0.0, 8.0, 0.0]), [0.0, 20.0, 44.0]);
    assert!(s.centre()[2] < 25.0);
}

#[test]
fn every_form() {
    volume("solid A { box a 10mm x 20mm x 3mm at 5mm 5mm 5mm }", 600.0);
    let s = volume("solid A { cylinder a 10mm x 20mm at 1mm 2mm 3mm along x }", disc(10.0, 20.0));
    assert_eq!(s.bounds().unwrap().0.map(|v| (v * 1e6).round() / 1e6), [1.0, -3.0, -2.0]);
    let s = volume("solid A { cylinder a 10mm x 20mm along back x turn y 90deg }", disc(10.0, 20.0));
    assert!((s.centre()[2] - 10.0).abs() < 1e-9, "{:?}", s.centre());
    // A link of 100 mm between two eyes, and a slot in its middle.
    let (ra, rb, d) = (15.0_f64, 10.0, 100.0);
    let half = ((ra - rb) / d).acos();
    let area = ra * ra * (PI - half) + rb * rb * half + (ra + rb) * d * half.sin();
    let slot = (40.0 * 6.0 + PI * 9.0) * 5.0;
    volume(
        "solid A {
            plate bar 5mm { circle 30mm; circle 20mm at 100mm 0mm }
            cut plate slot 5mm { circle 6mm at 30mm 0mm; circle 6mm at 70mm 0mm }
        }",
        area * 5.0 - slot,
    );
    // An angle with a round corner on each side.
    let corner = (1.0 - PI / 4.0) * 4.0;
    volume(
        "solid A {
            plate a 10mm {
                point 0mm 0mm; point 20mm 0mm; point 20mm 5mm; point 5mm 5mm round 2mm; point 5mm 20mm; point 0mm 20mm round 2mm
            }
        }",
        1750.0,
    );
    volume("solid A { plate a 10mm { point 0mm 0mm round 2mm; point 9mm 0mm; point 9mm 9mm; point 0mm 9mm } }", 810.0 - 10.0 * corner);
    // A pulley: a rim with a groove.
    volume(
        "solid A { turned a { point 0mm 0mm; point 10mm 0mm; point 8mm 3mm; point 10mm 6mm; point 0mm 6mm } }",
        disc(20.0, 6.0) - 2.0 * PI * (10.0 - 2.0 / 3.0) * 6.0,
    );
}

#[test]
fn holes_in_every_side() {
    let part = "box a from 0mm 0mm 0mm to 30mm 40mm 50mm";
    let full = 60000.0;
    for (side, depth, at, centre) in [
        ("top", 50.0, "5mm 10mm", [5.0, 10.0, 47.5]),
        ("bottom", 50.0, "5mm 10mm", [5.0, 10.0, 2.5]),
        ("left", 30.0, "10mm 20mm", [2.5, 10.0, 20.0]),
        ("right", 30.0, "10mm 20mm", [27.5, 10.0, 20.0]),
        ("front", 40.0, "5mm 20mm", [5.0, 2.5, 20.0]),
        ("back", 40.0, "5mm 20mm", [5.0, 37.5, 20.0]),
    ] {
        volume(&format!("solid A {{ {part}; hole h 4mm in a.{side} through at {at} }}"), full - disc(4.0, depth));
        let s = volume(&format!("solid A {{ {part}; hole h 4mm in a.{side} depth 5mm at {at} }}"), full - disc(4.0, 5.0));
        // The centre of the whole block, of which the hole takes a share.
        let hole = disc(4.0, 5.0);
        for i in 0..3 {
            let want = ([15.0, 20.0, 25.0][i] * full - centre[i] * hole) / (full - hole);
            assert!((s.centre()[i] - want).abs() < 1e-9, "{side} {i}");
        }
    }
    volume(
        &format!("solid A {{ {part}; hole h 3mm in a.top through cone 6mm }}"),
        full - disc(3.0, 50.0) - PI * (27.0 / 3.0 - 9.0 / 4.0 * 1.5 - 3.375 / 3.0),
    );
    volume(
        &format!("solid A {{ {part}; hole h 3mm in a.top depth 9mm grid 3 x 2 by 8mm x 10mm at 15mm 20mm }}"),
        full - 6.0 * disc(3.0, 9.0),
    );
}

#[track_caller]
fn wrong(body: &str, message: &str, help: &str) {
    let c = compiled(&format!("solid A {{ box a 10mm x 10mm x 5mm\n {body} }}"));
    let errors: Vec<&Diag> = c.diags.0.iter().filter(|d| d.is_error()).collect();
    let [e] = errors[..] else { panic!("one error, not {errors:#?}") };
    assert!(e.message.contains(message), "{}", e.message);
    assert!(e.help.as_ref().is_some_and(|h| h.contains(help)), "{:?}", e.help);
    assert!(e.span.as_ref().is_some_and(|s| s.line > 20));
}

#[test]
fn mistakes_are_answered() {
    wrong("hole h 3mm through", "expected `in` and the side", "in foot.top through");
    wrong("hole h 3mm in a through", "a side of a feature", "`a.top`");
    wrong("hole h 3mm in b.top through", "no feature before this one is called b", "before it are a");
    wrong("thin b 0.6mm", "no feature is called b", "so far there are a");
    wrong("thin a 0.6mm; thin a 0.5mm", "`thin a` is given twice", "keep one");
    wrong("hole h 3mm in a.side through", "a has no flat side side", "top, bottom, left");
    wrong("hole h 3mm in a.top through head 2mm depth 1mm", "leaves nothing of the hole", "wider");
    wrong("cut sphere b 3mm", "a form to cut away", "one of box");
    wrong("bax b 3mm x 3mm x 3mm", "`bax` means nothing in a solid", "`box`");
    wrong("box b from 0mm 0mm 0mm to 1mm 1mm -1mm", "not beyond the first", "smaller numbers first");
    wrong("plate b 3mm { point 0mm 0mm; point 1mm 0mm }", "needs an outline", "at least three");
    wrong("plate b 3mm { point 0mm 0mm round 9mm; point 5mm 0mm; point 0mm 5mm }", "no room for this round corner", "smaller");
    wrong("turned b { point 0mm 0mm; point -5mm 0mm; point 0mm 5mm }", "other side of the axis", "distance from the axis");
    wrong("material \"cheese\"", "a material", "PLA");
    wrong("m: Motor", "m needs exactly one place", "in plate.top");
    wrong("m: Res { in a.top }", "Res does not say how it is mounted", "`mount` block");
}

/// The example that people learn from can be made.
/// What a source says about a file, before anybody looks into it.
#[test]
fn mistakes_about_a_file_are_answered() {
    let said = |body: &str, code: &str, message: &str, help: &str| {
        let mut project = Project::detached();
        project.overlay.insert("hw/main.nhl".into(), format!("{DEVICE}solid Trunk {{\n{body}\n}}\n"));
        project.overlay.insert("skins/trunk.stl".into(), "solid".into());
        project.overlay.insert("skins/trunk.step".into(), "ISO".into());
        let c = compile(&project);
        let has = |d: &Diag| d.code == code && d.message.contains(message) && d.help.as_deref().unwrap_or("").contains(help);
        assert!(c.diags.0.iter().any(has), "{body}: {:#?}", c.diags.0);
    };
    said("file \"skins/trunk.stl\"", "E021", "does not know in what it is measured", "in mm");
    said("file \"skins/trunk.stl\" in yard", "E021", "", "inch");
    said("file \"skins/trunk.step\" in mm", "E021", "says itself", "leave out");
    said("file \"skins/trunk.obj\" in mm", "E021", "neither an STL nor a STEP", ".stl");
    said("file \"skins/trunk.stl\" in mm\nround edge 2mm a.top b.side", "E020", "taken as it is", "the program that drew the file");
    said("box b 10mm x 10mm x 10mm\nfile \"skins/trunk.stl\" in mm", "E020", "taken as it is", "");
    said("motor: Motor { in wall.left }\nfile \"skins/trunk.stl\" in mm", "E020", "taken as it is", "");
    let c = compiled("solid Trunk { file \"skins/none.stl\" in mm }");
    assert!(c.diags.0.iter().any(|d| d.is_error() && d.message.contains("skins/none.stl")), "{:#?}", c.diags.0);
}

#[test]
fn mistakes_about_a_skin_are_answered() {
    let said = |skin: &str, code: &str, message: &str| {
        let text = format!(
            "solid Shell {{ box b 90mm x 90mm x 90mm }}\nsolid Horn {{ box b 9mm x 9mm x 9mm }}\nassembly Whole {{\nput Shell\nput Horn at 0mm 0mm 90mm glued\n{skin}\n}}\n"
        );
        let c = compiled(&text);
        assert!(c.diags.0.iter().any(|d| d.code == code && d.message.contains(message)), "{skin}: {:#?}", c.diags.0);
    };
    said("skin", "E022", "names nothing");
    said("skin Shell shows", "E022", "names nothing");
    said("skin Shell\nskin Shell", "E041", "twice");
    said("skin Shel shows Horn", "E030", "called Shel");
    said("skin Shell shows Horn.b", "E021", "inside of a solid");
    let c = compiled("solid Shell { box b 90mm x 90mm x 90mm }\nassembly Whole {\nput Shell\nskin Shell openings 60mm\n}\n");
    assert!(!c.diags.has_errors(), "{:#?}", c.diags.0);
    assert_eq!(c.assemblies[0].skin.as_ref().map(|s| s.openings_mm), Some(60.0));
}

#[test]
fn the_solid_of_the_guide() {
    let guide = include_str!("../../../docs/LANGUAGE.md");
    let from = guide.find("solid Shoulder {").unwrap();
    let text = &guide[from..from + guide[from..].find("\n```").unwrap()];
    // foot, wall, boss and rib without what they share, then what is cut away.
    let added = 60.0 * 40.0 * 8.0 + 8.0 * 40.0 * 52.0 + disc(30.0, 6.0) + 22.8 * 9.5 / 2.0 * 6.0;
    let cut = (12.0 * 6.0 + PI * 9.0) * 8.0 + 2.0 * (disc(10.0, 4.0) + disc(5.5, 4.0)) + disc(12.0, 14.0) + 4.0 * disc(3.2, 8.0);
    let bevel = 2.0 * PI * (6.0 + 1.0 / 3.0) * 0.5;
    let corners = 2.0 * (1.0 - PI / 4.0) * 16.0 * 8.0;
    volume(text, added - cut - bevel - corners);
}

#[test]
fn mistakes_in_a_gear_are_answered() {
    let gear = |offset: &str, more: &str| {
        format!(
            "gear G {{\nlobes 15\nrollers 6mm x 24mm across 80mm\noffset {offset}\ndiscs 2 x 8mm gap 1mm\nbearing 25mm x 37mm x 7mm\n\
             outputs 6 x 6mm x 26mm across 54mm\n}}\nsolid S {{\nbox b 100mm x 100mm x 10mm\n{more}\n}}\n"
        )
    };
    let first = |text: String| {
        let d = compiled(&text).diags.0.remove(0);
        format!("{} {}; {}", d.code, d.message, d.help.unwrap_or_default())
    };
    assert!(first(gear("1.5mm", "")).starts_with("E021 gear G does not say its play"));
    let play = |offset: &str, more: &str| gear(offset, more).replace("offset", "play 0.1mm\noffset");
    assert!(first(play("3mm", "")).starts_with("M004 G has lobes with loops in them; an offset below 2.50 mm"));
    assert!(first(play("1.5mm", "gear r ring of H in b.top")).ends_with("there is no such gear; defined are G"));
    assert!(first(play("1.5mm", "gear r ring of G")).contains("say in which side"));
    for wrong in ["friction 2", "friction 1mm", "friction little"] {
        assert!(
            first(play("1.5mm", "").replace("play", &format!("{wrong}\nplay"))).contains("a coefficient of friction from 0 to 1"),
            "{wrong}"
        );
    }
    let drags = play("1.5mm", "").replace("play", "friction 0.1 drag 0.02Nm\nplay");
    assert_eq!((compiled(&drags).gears[0].friction, compiled(&drags).gears[0].drag_nm), (Some(0.1), 0.02));
    assert!(first(drags.replace("0.02Nm", "0.02N")).starts_with("E021"));
    let rated = |by: &str| play("1.5mm", "").replace("x 7mm", &format!("x 7mm rated {by}"));
    assert!(first(rated("4300mm")).starts_with("E021"));
    assert_eq!(compiled(&rated("4300N")).gears[0].bearing_n, Some(4300.0));
    let thin = first(play("1.5mm", "gear r ring of G in b.top"));
    assert_eq!(thin, "E021 r goes 24.0 mm deep and b.top is only 10.0 mm thick; make the form thicker, or the pins in the gear shorter");
}

const CLIP: &str = "
solid Clip {
    material \"5052\"
    made sheet
    box base from 0mm 0mm 0mm to 60mm 40mm 2mm
    flange wall 30mm on base.right up
    flange tab 20mm on base.back down radius 3mm turn 45deg wide 20mm at 15mm
    flange lip 14mm on wall.back down wide 30mm at 25mm
    hole screws 4mm in wall.top through at 10mm 18mm, 30mm 18mm
}
";

#[test]
fn a_sheet_with_flanges() {
    let c = compiled(CLIP);
    let spec = &c.solids[0];
    let s = solid(CLIP);
    assert_eq!(judge(spec, &s).unwrap().0, []);
    // What `at` means is where it stands: the tab from 5 to 25 mm along x, the lip from 10 to 40 mm along y.
    let inside = |p: [f64; 3]| {
        let probe = SolidSpec { features: spec.features.clone(), ..SolidSpec::new("Probe", "") };
        let probe = probe.cut("probe", Form::Cylinder { radius: 0.1, height: 0.1 }, &[Pose::at(p[0], p[1], p[2])]);
        build(&probe).is_ok()
    };
    let (low, high) = s.bounds().unwrap();
    // The lip goes out from the face of the wall that is 62 mm from the left.
    assert!((high[0] - 76.0).abs() < 1e-9 && (high[2] - 34.0).abs() < 1e-9 && low[2] < -10.0, "{low:?} {high:?}");
    assert!(inside([70.0, 11.0, 33.0]) && !inside([70.0, 9.0, 33.0]) && inside([70.0, 39.0, 33.0]));
    let y = 40.0 + 5.0 * 45.0_f64.to_radians().sin() + 3.0;
    let z = -3.0 + 4.0 * 45.0_f64.to_radians().cos() - 3.0 - 0.7;
    assert!(inside([6.0, y, z]) && inside([24.0, y, z]) && !inside([26.0, y, z]) && !inside([4.0, y, z]));
    let taken = "solid A { box a 20mm x 20mm x 2mm; flange b 10mm on a.left up; hole c 3mm in b.bottom through }";
    let (low, _) = solid(taken).bounds().unwrap();
    assert!((low[0] + 14.0).abs() < 1e-9);
}

#[test]
fn what_is_wrong_with_a_flange() {
    for (from, to, says) in [
        ("base.right", "base.top", "base.top is no edge of a sheet"),
        ("base.right", "base", "a side of a sheet"),
        ("base.right", "foot.right", "foot.right is no edge of a sheet"),
        ("40mm 2mm", "40mm 50mm", "base.right is no edge of a sheet"),
        ("wide 20mm at 15mm", "wide 20mm at 5mm", "reaches beyond the edge, which is 60 mm long"),
        ("wide 20mm at 15mm", "wide 61mm", "reaches beyond the edge"),
        ("wall 30mm", "wall 4mm", "its bend, which takes 4.00 mm"),
        ("turn 45deg", "turn 170deg", "1 to 135 degrees"),
        ("right up", "right", "which way it is bent"),
        ("right up", "right sideways", "which way it is bent"),
    ] {
        assert!(CLIP.contains(from), "{from}");
        let c = compiled(&CLIP.replacen(from, to, 1));
        let first = c.diags.0.iter().find(|d| d.is_error()).unwrap_or_else(|| panic!("{to} is taken"));
        assert!(format!("{} {}", first.message, first.help.as_deref().unwrap_or_default()).contains(says), "{to}: {first:#?}");
    }
    // At an edge that lies askew nobody can say where along x, y or z.
    let askew = "solid A { box a 20mm x 20mm x 2mm turn z 30deg; flange b 10mm on a.left up wide 5mm at 3mm }";
    assert!(compiled(askew).diags.0.iter().any(|d| d.message.contains("along none of the axes")));
}

const SHELF: &str = "
solid Shelf {
    material \"6061\"; made milled
    box back from 0mm 0mm 0mm to 6mm 60mm 60mm
    box board from 0mm 0mm 0mm to 80mm 60mm 6mm
    hole screws 4.5mm in back.right through grid 2 x 2 by 40mm x 30mm at 30mm 35mm
    hold screws with \"M4\" \"8.8\" into \"PA12\" 8mm
    load weight 200N along back z on board.right
}
";

/// The weight at the front edge of a shelf on a wall, 77 mm from the middle of its holes.
#[test]
fn screws_that_hold_a_shelf() {
    let c = compiled(SHELF);
    assert!(!c.diags.has_errors(), "{:#?}", c.diags.0);
    let (holds, diags) = strength(&c.solids[0], &solid(SHELF)).unwrap();
    let s = &holds[0].screws[0];
    // 50 N down at each; M z / sum z2 with M = 200 N x 80 mm and four at 15 mm. The holes begin at x = 6 and
    // the pattern counts from there: 74 mm.
    assert!((s.across_n - 50.0).abs() < 1e-6 && (s.along_n - 200.0 * 74.0 / 60.0).abs() < 0.01, "{s:?}");
    // Thread M4 in nylon, by FED-STD-H28/2: 0.577 x 48 MPa on 0.875 pi d L.
    let thread = 0.577 * 48.0 * 0.875 * PI * 4.0 * 8.0;
    assert!((s.safety / (thread / s.along_n) - 1.0).abs() < 0.01, "{s:?} {thread}");
    assert!(diags.0.iter().all(|d| d.code != "M008"));
    for (from, to, says) in [("200N", "2000N", "a thread is torn out"), ("into \"PA12\" 8mm", "", "")] {
        let text = SHELF.replace(from, to);
        let (_, diags) = strength(&compiled(&text).solids[0], &solid(&text)).unwrap();
        assert_eq!(diags.0.iter().any(|d| d.code == "M008" && d.message.contains(says)), !says.is_empty(), "{to}: {:#?}", diags.0);
    }
    let row = SHELF.replace("grid 2 x 2 by 40mm x 30mm", "grid 2 x 1 by 40mm x 30mm");
    let (_, diags) = strength(&compiled(&row).solids[0], &solid(&row)).unwrap();
    assert!(diags.0.iter().any(|d| d.code == "M008" && d.message.contains("do not keep it from turning")), "{:#?}", diags.0);
    for (from, to, says) in [("M4", "M7", "\"M2\", \"M2.5\""), ("8.8", "9.9", "\"A2-70\""), ("PA12", "oak", "\"PA12\"")] {
        let first = compiled(&SHELF.replace(from, to)).diags.0.into_iter().find(Diag::is_error).unwrap();
        assert!(first.help.as_deref().unwrap_or_default().contains(says), "{first:#?}");
    }
}

/// The same thing with its disc turned: what is not named stays, and as much is cut away.
#[test]
fn a_solid_is_like_another_with_a_part_of_it_turned() {
    let servo = "solid Servo {\nbought \"a servo\" 55g\nbox case 30mm x 20mm x 10mm\ncylinder disc 18mm x 3mm at 0mm 0mm 10mm\n\
                 hole horn 2.5mm in disc.top through ring 4 across 14mm\nhole gears 2mm in case.top depth 5mm at 12mm 8mm\n}\n";
    let c = compiled(&format!("{servo}solid Turned {{\nlike Servo turned horn 30deg\n}}"));
    assert!(!c.diags.has_errors(), "{:#?}", c.diags.0);
    let [servo_, turned] = &c.solids[..] else { panic!("{:#?}", c.solids) };
    assert_eq!((turned.name.as_str(), &turned.stock), ("Turned", &servo_.stock));
    let places = |s: &SolidSpec, name: &str| -> Vec<[f64; 3]> {
        let f = s.features.iter().find(|f| f.name == name).unwrap();
        let Work::Cut { places, .. } = &f.work else { panic!("{f:?}") };
        places.iter().map(|p| p.at_mm).collect()
    };
    assert_eq!(places(turned, "gears"), places(servo_, "gears"));
    for (i, at) in places(turned, "horn").iter().enumerate() {
        let angle = (30.0 + 90.0 * i as f64).to_radians();
        let there = [7.0 * angle.cos(), 7.0 * angle.sin(), 13.0];
        assert!((0..3).all(|k| (at[k] - there[k]).abs() < 1e-9), "{at:?} instead of {there:?}");
    }
    let (a, b) = (build(servo_).unwrap(), build(turned).unwrap());
    assert!((a.volume() - b.volume()).abs() < 1e-6 * a.volume());

    let said = |body: &str, code: &str, message: &str| {
        let c = compiled(&format!("{servo}solid Turned {{\n{body}\n}}"));
        assert!(c.diags.0.iter().any(|d| d.code == code && d.message.contains(message)), "{body}: {:#?}", c.diags.0);
    };
    said("like Nobody", "E030", "no solid before this one is called Nobody");
    said("like Servo turned arm 30deg", "E030", "Servo has no arm");
    said("like Servo turned horn", "E021", "");
    said("like Servo turned 30deg", "E022", "names nothing");
    said("like Servo\nbox more 1mm x 1mm x 1mm", "E020", "is what the other one is");
}
