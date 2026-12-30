//! What a maker would send back.

use nihilo_ir::Severity;
use nihilo_ir::solid::{Form, Made, Pose, SolidSpec};
use nihilo_solid::{build, judge};

fn cuboid(w: f64, d: f64, h: f64) -> Form {
    Form::Box { low: [0.0; 3], high: [w, d, h] }
}
fn round(across: f64, height: f64) -> Form {
    Form::Cylinder { radius: across / 2.0, height }
}
fn from(material: &str, made: Made) -> SolidSpec {
    SolidSpec { material: material.into(), made, ..SolidSpec::new("Part", "") }
}
/// What is said, shortest form: severity, subject, text.
fn said(s: &SolidSpec) -> Vec<(Severity, String, String)> {
    let found = judge(s, &build(s).unwrap()).unwrap();
    found.0.into_iter().map(|d| (d.severity, d.subject.join(" "), d.message)).collect()
}
#[track_caller]
fn one(s: &SolidSpec, severity: Severity, about: &str, text: &str) {
    let all = said(s);
    let [(level, subject, message)] = &all[..] else { panic!("{all:#?}") };
    assert!(*level == severity && subject == about && message.contains(text), "{all:#?}");
}
const ORIGIN: Pose = Pose { at_mm: [0.0; 3], quat: [1.0, 0.0, 0.0, 0.0] };

#[test]
fn walls_are_as_thick_as_they_are() {
    // A hole 1.2 mm from the edge of a block that is 60 mm long.
    let near = |material: &str, made: Made, wall: f64| {
        from(material, made).add("block", cuboid(60.0, 40.0, 10.0), &[ORIGIN]).cut(
            "bore",
            round(10.0, 10.0),
            &[Pose::at(5.0 + wall, 20.0, 0.0)],
        )
    };
    one(&near("PA12", Made::Printed, 1.2), Severity::Warning, "Part/bore", "a wall of 1.20 mm");
    // By the table 1.5 for 50 mm and 2.0 for 100.
    one(&near("PA12", Made::Printed, 1.2), Severity::Warning, "Part/bore", "needs 1.6 mm");
    assert_eq!(said(&near("PA12", Made::Printed, 1.7)), []);
    assert_eq!(said(&near("6061", Made::Milled, 1.2)), []);
    one(&near("6061", Made::Milled, 0.7), Severity::Warning, "Part/bore", "needs 0.8 mm");
    one(&near("6061", Made::Milled, 0.4), Severity::Error, "Part/bore", "a wall of 0.40 mm");
    // The floor below a pocket counts as well, and no edge is taken for a thin wall.
    let pocket = from("PA12", Made::Printed).add("block", cuboid(60.0, 40.0, 10.0), &[ORIGIN]).cut(
        "pocket",
        cuboid(20.0, 20.0, 9.3),
        &[Pose::at(20.0, 10.0, 0.7)],
    );
    one(&pocket, Severity::Warning, "Part/pocket", "a wall of 0.70 mm");
    // A window that is meant, but no thinner than it was meant, and only there.
    let window = |mm: f64| SolidSpec { thin: vec![("pocket".into(), mm)], ..pocket.clone() };
    assert_eq!(said(&window(0.7)), []);
    one(&window(0.8), Severity::Warning, "Part/pocket", "a wall of 0.70 mm");
    let two = window(0.7).cut("bore", round(10.0, 10.0), &[Pose::at(6.2, 20.0, 0.0)]);
    one(&two, Severity::Warning, "Part/bore", "a wall of 1.20 mm");
    // The rim of a cup and its side are two walls: both are named at once, not the second only when the first is allowed.
    let cup = from("PETG", Made::Printed).add("rim", round(12.0, 1.0), &[ORIGIN]).add("face", round(8.7, 3.0), &[ORIGIN]).cut(
        "hollow",
        round(7.0, 2.0),
        &[Pose::at(0.0, 0.0, 1.0)],
    );
    one(&cup, Severity::Warning, "Part/hollow", "a wall of 0.85 mm");
    one(&cup, Severity::Warning, "Part/hollow", ", and one of 1.00 mm at");
    one(&cup, Severity::Warning, "Part/hollow", "beside Part/rim; ");
    let thin = SolidSpec { thin: vec![("hollow".into(), 0.8), ("rim".into(), 0.9)], ..cup };
    assert_eq!(said(&thin), []);
    // What no mill leaves standing stays an error.
    let milled = SolidSpec { thin: vec![("bore".into(), 0.3)], ..near("6061", Made::Milled, 0.4) };
    one(&milled, Severity::Error, "Part/bore", "a wall of 0.40 mm");
    let wedge = from("PA12", Made::Printed).add(
        "cone",
        Form::Turned { outline: nihilo_ir::solid::Loop::polygon(&[[0.0, 0.0], [20.0, 0.0], [0.0, 20.0]]).into() },
        &[ORIGIN],
    );
    assert_eq!(said(&wedge), []);
}

#[test]
fn a_tool_has_to_get_there() {
    let block = || from("6061", Made::Milled).add("block", cuboid(60.0, 40.0, 20.0), &[ORIGIN]);
    // From above, from below, and from two sides.
    let plain = block().cut("bore", round(10.0, 20.0), &[Pose::at(10.0, 10.0, 0.0)]).cut(
        "cross",
        round(8.0, 40.0),
        &[Pose { at_mm: [40.0, 40.0, 10.0], ..Pose::facing(1, false) }],
    );
    assert_eq!(said(&plain), []);
    // A room inside with a hole from above: its ceiling faces down.
    let room =
        block().cut("room", round(20.0, 8.0), &[Pose::at(30.0, 20.0, 6.0)]).cut("neck", round(6.0, 10.0), &[Pose::at(30.0, 20.0, 12.0)]);
    one(&room, Severity::Warning, "Part/room", "that no tool reaches");
    // The ceiling is a ring, all of the wall and what of the floor lies below the ceiling.
    let ring = std::f64::consts::PI * (100.0 - 9.0);
    let hidden = 2.0 * ring + std::f64::consts::PI * 20.0 * 8.0;
    let (_, _, text) = said(&room).remove(0);
    let area: f64 = text.split(" mm2").next().unwrap().rsplit(' ').next().unwrap().parse().unwrap();
    assert!((area / hidden - 1.0).abs() < 0.03, "{text}: {hidden}");
    // Printed in powder nobody minds.
    assert_eq!(said(&SolidSpec { material: "PA12".into(), made: Made::Printed, ..room }), []);
}

#[test]
fn an_end_mill_is_round() {
    let block = || from("6061", Made::Milled).add("block", cuboid(60.0, 40.0, 20.0), &[ORIGIN]);
    let pocket = block().cut("pocket", cuboid(20.0, 20.0, 12.0), &[Pose::at(20.0, 10.0, 8.0)]);
    one(&pocket, Severity::Warning, "Part/pocket", "sharp inner corner 12.0 mm deep");
    let sides = [
        ("pocket.left", "pocket.front"),
        ("pocket.front", "pocket.right"),
        ("pocket.right", "pocket.back"),
        ("pocket.back", "pocket.left"),
    ];
    assert_eq!(said(&pocket.round("corners", 2.0, &sides)), []);
    // Open to a side, the end of the tool makes the corner.
    assert_eq!(said(&block().cut("step", cuboid(20.0, 40.0, 12.0), &[Pose::at(0.0, 0.0, 8.0)])), []);
}

#[test]
fn what_hangs_over_needs_support() {
    let table = |material: &str| {
        from(material, Made::Printed).add("leg", cuboid(10.0, 10.0, 20.0), &[ORIGIN]).add(
            "top",
            cuboid(30.0, 10.0, 5.0),
            &[Pose::at(0.0, 0.0, 20.0)],
        )
    };
    one(&table("PETG"), Severity::Note, "Part/top", "supports below 200 mm2");
    assert_eq!(said(&table("PA12")), []);
}

#[test]
fn too_large_for_the_machine() {
    let long = |material: &str, made: Made| from(material, made).add("bar", cuboid(400.0, 20.0, 20.0), &[ORIGIN]);
    one(&long("PLA", Made::Printed), Severity::Warning, "Part", "400 x 20 x 20 mm, and a filament printer takes 300 x 250 x 250");
    one(&long("PA12", Made::Printed), Severity::Warning, "Part", "370 x 360 x 276");
    assert_eq!(said(&long("ABS", Made::Printed)), []);
    assert_eq!(said(&long("6061", Made::Milled)), []);
}

/// `through` goes through the form it begins in, and not through the post that stands behind that.
#[test]
fn a_hole_that_ends_before_a_post() {
    let down = Pose { at_mm: [0.0; 3], quat: [0.0, 1.0, 0.0, 0.0] };
    let tray = |post: f64, through: bool| {
        let mut s = from("PETG", Made::Printed)
            .add("disc", round(100.0, 4.0), &[ORIGIN])
            .add("post", cuboid(20.0, 12.0, post), &[Pose::at(-10.0, -6.0, 3.0)])
            // From below, two of them, 10 mm apart.
            .cut("screws", round(4.4, 4.0), &[Pose::at(-5.0, 0.0, 0.0), Pose::at(5.0, 0.0, 0.0)]);
        if through {
            s.through.push("screws".into());
        }
        s
    };
    let found = |s: &SolidSpec| -> Vec<(Severity, String, String)> {
        let found = judge(s, &build(s).unwrap()).unwrap();
        found.0.into_iter().filter(|d| d.code == "M014").map(|d| (d.severity, d.message, d.help.unwrap())).collect()
    };
    let all = found(&tray(12.3, true));
    let [(Severity::Warning, what, help)] = &all[..] else { panic!("{all:#?}") };
    assert!(what.contains("Part/screws") && what.contains("ends 4.0 mm deep") && what.contains("11.3 mm more, as far as post"), "{what}");
    assert!(help.contains("`depth 15.3mm`"), "{help}");
    // Meant to end there.
    assert_eq!(found(&tray(12.3, false)), []);
    // A later cut opens the hole.
    let opened = tray(12.3, true).cut("more", round(5.0, 20.0), &[Pose::at(-5.0, 0.0, 0.0), Pose::at(5.0, 0.0, 0.0)]);
    assert_eq!(found(&opened), []);
    // From the top of the disc it begins below the post.
    let mut under = tray(12.3, false);
    under.features.pop();
    let mut under = under.cut("screws", round(4.4, 4.0), &[down.then(&Pose::at(5.0, 0.0, 4.0))]);
    under.through.push("screws".into());
    let all = found(&under);
    assert!(all.len() == 1 && all[0].1.contains("begins below 11.3 mm") && all[0].1.contains("post"), "{all:#?}");
}

/// One layer on the bed is a sheet. Walls of one line in two directions are nothing.
#[test]
fn a_sheet_may_be_thinner_than_a_shell() {
    let sheet = from("PETG", Made::Printed).add("s", cuboid(60.0, 50.0, 0.2), &[ORIGIN]);
    one(&sheet, Severity::Warning, "Part/s", "a wall of 0.20 mm");
    let shell = |wall: f64| {
        let room = cuboid(60.0 - 2.0 * wall, 50.0 - 2.0 * wall, 30.0);
        from("PETG", Made::Printed).add("block", cuboid(60.0, 50.0, 30.0), &[ORIGIN]).cut("room", room, &[Pose::at(wall, wall, 2.0)])
    };
    one(&shell(0.4), Severity::Error, "Part/room", "a wall of 0.40 mm");
    one(&shell(0.7), Severity::Warning, "Part/room", "a wall of 0.70 mm");
}
