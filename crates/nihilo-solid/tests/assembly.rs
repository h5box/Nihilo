//! What goes together, in which order, and what does not.

mod common;

use nihilo_ir::Diags;
use nihilo_lang::{Project, compile};
use nihilo_solid::{Assembled, assemble, build};
use std::f64::consts::PI;

/// A box with a bearing in it, a lid on the bearing and four screws; a shaft through all.
const GOOD: &str = r#"
solid Box {
    material "6061"; made milled
    box body 60mm x 60mm x 30mm
    hole room 40mm in body.top depth 20mm
    hole eye 30mm in body.top through
    hole screws 3.3mm in body.top depth 12mm grid 2 x 2 by 48mm x 48mm
}
solid Lid {
    material "6061"; made milled
    box plate 60mm x 60mm x 6mm
    hole eye 30mm in plate.top through
    hole screws 4.5mm in plate.top through head 8mm depth 4.4mm grid 2 x 2 by 48mm x 48mm
}
solid Bearing {
    bought "a bearing 20 x 40 x 20" 100g
    cylinder ring 40mm x 20mm
    cut cylinder bore 20mm x 20mm
}
solid Shaft { material "7075"; made milled; cylinder rod 20mm x 60mm; cylinder collar 26mm x 4mm at 0mm 0mm 60mm }
assembly Hub {
    put Box
    put Bearing at 0mm 0mm 10mm
    put Lid at 0mm 0mm 30mm
    screws lid "M4" 12mm in Lid.screws
    put Shaft at 0mm 0mm -4mm turn x 0deg on Lid pressed
}
"#;

fn read(text: &str) -> nihilo_lang::Compiled {
    let mut project = Project::detached();
    let device = "device Lamp {\nnet V 3.3V\nnet GND ground\nV -- r: Res(1k) -- GND\n}\n";
    project.overlay.insert("hw/main.nhl".into(), format!("{text}\n{device}"));
    compile(&project)
}

fn put_together(text: &str) -> (Vec<Assembled>, Diags) {
    let c = read(text);
    assert!(!c.diags.has_errors(), "{:#?}", c.diags.0);
    let solids: Vec<_> = c.solids.iter().map(|s| (s, build(s).unwrap())).collect();
    let parts: Vec<_> = solids.iter().map(|(a, b)| (*a, b)).collect();
    assemble(&c.assemblies, &parts, Vec::new())
}

/// Under a roof and over a sill: along y first, and down behind the sill. Neither way alone gets there.
#[test]
fn a_part_goes_in_round_a_corner() {
    let case = |from: &str, more: &str| {
        format!(
            "solid Case {{ material \"PLA\"; box floor 60mm x 60mm x 4mm; box sill 60mm x 4mm x 6mm at 0mm 28mm 4mm\n\
             box roof 60mm x 60mm x 4mm at 0mm 0mm 20mm; box back 60mm x 4mm x 16mm at 0mm -28mm 4mm }}\n\
             solid Block {{ material \"PLA\"; box body 20mm x 20mm x 6mm }}\n\
             solid Door {{ material \"PLA\"; box leaf 60mm x 2mm x 10mm }}\n\
             assembly Hub {{ put Case; put Block at 0mm 0mm 4mm from {from}; {more} }}\n"
        )
    };
    let codes = |text: &str| {
        let (all, diags) = put_together(text);
        let said: Vec<String> = diags.0.iter().filter(|d| d.code != "M006").map(|d| format!("{} {}", d.code, d.message)).collect();
        (all[0].steps[1].text.clone(), said)
    };
    for (from, says) in [
        ("z glued", "Case is in the way when it comes from +z"),
        ("y glued", "Case is in the way when it comes from +y"),
        // The block is 6 mm high: 4 mm do not lift it over the sill, and with 12 mm it is in the roof.
        ("y then z 4mm glued", "Case is in the way when it comes from +y, then 4 mm from +z"),
        ("y then z 12mm glued", "Case is in the way when it comes from +y, then 12 mm from +z"),
        ("back y then z 8mm glued", "Case is in the way when it comes from -y, then 8 mm from +z"),
    ] {
        let said = codes(&case(from, "")).1;
        assert!(said.len() == 1 && said[0].starts_with("M009") && said[0].contains(says), "{from}: {said:?}");
    }
    let (text, said) = codes(&case("y then z 8mm glued", ""));
    assert_eq!((text.as_str(), said.len()), ("glue Block, from +y, then 8 mm from +z, until it meets Case", 0), "{said:?}");
    // Two corners: along x behind the sill as well.
    let (text, said) = codes(&case("y then x 5mm then z 8mm glued", ""));
    assert_eq!(
        (text.as_str(), said.len()),
        ("glue Block, from +y, then 5 mm from +x, then 8 mm from +z, until it meets Case", 0),
        "{said:?}"
    );
    // What came in this way goes out this way, until something closes it.
    let open = codes(&case("y then z 8mm", "")).1;
    assert!(open.len() == 1 && open[0].starts_with("M011") && open[0].contains("Block"), "{open:?}");
    let shut = codes(&case("y then z 8mm", "put Door at 0mm 31mm 10mm from y glued")).1;
    assert_eq!(shut, [""; 0]);
    for (from, says) in [
        ("y then z", "needs"),
        ("y then z 0mm", "greater than zero"),
        ("0.6 0.8 0 then z 8mm", "along the axes"),
        ("y then z 8mm tilted", "along the axes"),
    ] {
        let wrong = read(&case(from, "")).diags.0;
        assert!(wrong.len() == 1 && wrong[0].code == "E021" && wrong[0].message.contains(says), "{from}: {wrong:#?}");
    }
}

/// What has its weight elsewhere, such as a board that is a unit of the machine, weighs nothing here and is bought all the same.
#[test]
fn what_is_weighed_elsewhere_weighs_nothing() {
    let mass = |text: &str| put_together(text).0[0].mass.unwrap();
    let light = GOOD.replace("20\" 100g", "20\" 0g");
    let (with, without) = (mass(GOOD), mass(&light));
    assert!((with.kg - without.kg - 0.1).abs() < 1e-9, "{} {}", with.kg, without.kg);
    assert_eq!(put_together(&light).0[0].bought[0], ("a bearing 20 x 40 x 20".to_string(), 1));
    // Nothing but such things: no weight, and still a place.
    let alone = "solid Board { bought \"the board\" 0g; box plate 60mm x 60mm x 2mm }\nassembly Only { put Board at 10mm 0mm 0mm }\n";
    let none = mass(alone);
    assert!(none.kg == 0.0 && none.centre_mm.iter().chain(&none.inertia).all(|v| v.is_finite()), "{none:?}");
    let wrong = read(&GOOD.replace("20\" 100g", "20\" -1g")).diags.0;
    assert!(wrong.iter().any(|d| d.code == "E021"), "{wrong:#?}");
}

#[test]
fn a_hub_goes_together() {
    // The collar sits on the ring of the bearing: 10 + 20 mm up, 60 mm above the end of the shaft.
    let text = GOOD.replace("at 0mm 0mm -4mm turn x 0deg on Lid pressed", "at 0mm 0mm -60mm on Lid pressed");
    let (all, diags) = put_together(&text);
    assert!(diags.0.is_empty(), "{:#?}", diags.0);
    let hub = &all[0];
    let steps: Vec<&str> = hub.steps.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(
        steps,
        [
            "put Box",
            "put Bearing, from +z, until it meets Box",
            "put Lid, from +z, until it meets Box and Bearing",
            "turn 4 screws M4 x 12 in through Lid.screws, 10.4 mm into Box",
            "press Shaft, from +z, until it meets Bearing",
        ]
    );
    assert_eq!(hub.made, [("Box".to_string(), 1), ("Lid".into(), 1), ("Shaft".into(), 1)]);
    assert_eq!(hub.bought, [("a bearing 20 x 40 x 20".to_string(), 1), ("screw M4 x 12 ISO 4762 8.8".into(), 4)]);

    // Weighed by hand: 6061 has 2.70 g/cm3, 7075 2.81, steel 7.85.
    let disc = |across: f64, high: f64| PI / 4.0 * across * across * high * 1e-3;
    let box_g = 2.70 * (108.0 - disc(40.0, 20.0) - disc(30.0, 10.0) - 4.0 * disc(3.3, 12.0));
    let lid_g = 2.70 * (21.6 - disc(30.0, 6.0) - 4.0 * (disc(8.0, 4.4) + disc(4.5, 1.6)));
    let shaft_g = 2.81 * (disc(20.0, 60.0) + disc(26.0, 4.0));
    let screws_g = 4.0 * 7.85 * (disc(4.0, 12.0) + disc(7.0, 4.0));
    let mass = hub.mass.as_ref().unwrap();
    assert!((mass.kg * 1e3 - (box_g + lid_g + shaft_g + screws_g + 100.0)).abs() < 1e-6, "{}", mass.kg);
    assert!(mass.centre_mm[0].abs() < 1e-9 && mass.centre_mm[1].abs() < 1e-9);
}

#[test]
fn many_masses_turn_like_one() {
    // Two balls of a dumbbell as cubes: Steiner by hand, turned by 90 degrees and moved.
    let (all, _) = put_together(
        "solid Cube { material \"6061\"; made milled; box body 10mm x 20mm x 10mm }\n\
         assembly Bell { put Cube as a at 0mm 0mm -5mm; put Cube as b at 100mm 0mm -5mm }\n\
         assembly Turned { put Bell at 7mm 8mm 9mm turn z 90deg }",
    );
    let m = 2.70 * 2.0e-3;
    let [a, b] = [0, 1].map(|i| all[i].mass.unwrap());
    let (thin, long) = (0.01f64.powi(2), 0.02f64.powi(2));
    let want = [2.0 * m * (long + thin) / 12.0, 2.0 * m * (2.0 * thin / 12.0 + 0.0025), 2.0 * m * ((long + thin) / 12.0 + 0.0025)];
    for i in 0..3 {
        assert!((a.inertia[i] / want[i] - 1.0).abs() < 1e-9, "{:?} {want:?}", a.inertia);
        assert!((b.inertia[i] / want[[1, 0, 2][i]] - 1.0).abs() < 1e-9, "{:?} {want:?}", b.inertia);
    }
    assert!((b.centre_mm[0] - 7.0).abs() < 1e-9 && (b.centre_mm[1] - 58.0).abs() < 1e-9 && (b.centre_mm[2] - 9.0).abs() < 1e-9);
}

/// A lid that comes from the side has the wall in its way, turned in as well as not. Where it ends counts all the same.
#[test]
fn what_is_tilted_in_is_only_looked_at_in_its_place() {
    let good = GOOD.replace("at 0mm 0mm -4mm turn x 0deg on Lid pressed", "at 0mm 0mm -60mm on Lid pressed");
    let told = |to: &str| put_together(&good.replace("Bearing at 0mm 0mm 10mm", to));
    let blocked = |diags: &nihilo_ir::Diags| diags.0.iter().any(|d| d.message.contains("in the way when it comes from +x"));
    assert!(blocked(&told("Bearing at 0mm 0mm 10mm from x").1));
    let (all, diags) = told("Bearing at 0mm 0mm 10mm from x tilted");
    assert!(!blocked(&diags));
    assert_eq!(all[0].steps[1].text, "put Bearing, from +x, tilted on a way that nobody has looked at, until it meets Box");
    assert!(told("Bearing at 0mm 0mm 9.5mm from x tilted").1.0.iter().any(|d| d.code == "M009"));
    // What is said to be too large may be so along its way as well, and no more than that.
    assert!(told("Bearing at 0mm 0mm 9.9mm pressed 0.1mm").1.0.iter().all(|d| d.code != "M009"));
    assert!(told("Bearing at 0mm 0mm 9.8mm pressed 0.1mm").1.0.iter().any(|d| d.code == "M009"));
}

#[test]
fn what_is_wrong_is_said() {
    let good = GOOD.replace("at 0mm 0mm -4mm turn x 0deg on Lid pressed", "at 0mm 0mm -60mm on Lid pressed");
    let cases: &[(&str, &str, &str, &str)] = &[
        // Into the floor of the room.
        ("Bearing at 0mm 0mm 10mm", "Bearing at 0mm 0mm 9.5mm", "M009", "Bearing would be up to 0.50 mm deep in Box"),
        // To the side, into the wall.
        ("Bearing at 0mm 0mm 10mm", "Bearing at 0.2mm 0mm 10mm", "M009", "deep in Box"),
        // Through the wall of the box.
        ("Bearing at 0mm 0mm 10mm", "Bearing at 0mm 0mm 10mm from x", "M009", "Box is in the way when it comes from +x"),
        // 6 - 4.4 mm of lid are left under the head.
        ("\"M4\" 12mm", "\"M4\" 14mm", "M010", "meet Box after 13.6 of their 14 mm"),
        ("\"M4\" 12mm", "\"M4\" 3mm", "M010", "sit only 1.4 mm deep"),
        ("\"M4\" 12mm", "\"M4\" 1mm", "M010", "find no thread"),
        (
            "solid Box {\n    material \"6061\"",
            "solid Box {\n    material \"TPU\"",
            "M010",
            "have their thread in Box, and TPU gives way like rubber",
        ),
        ("\"M4\" 12mm", "\"M5\" 12mm", "M010", "their heads are 8.5 mm wide"),
        ("hole screws 4.5mm in plate.top through head 8mm depth 4.4mm", "hole screws 3.3mm in plate.top through", "M010", "cut into Lid"),
        ("grid 2 x 2 by 48mm x 48mm\n}\nsolid Bearing", "grid 2 x 2 by 47mm x 48mm\n}\nsolid Bearing", "M010", "meet Box after"),
        ("put Lid at 0mm 0mm 30mm\n", "put Lid at 0mm 0mm 30.5mm\n", "M010", "gap of 0.50 mm"),
        ("    screws lid \"M4\" 12mm in Lid.screws\n", "", "M011", "nothing holds Lid"),
        ("-60mm on Lid pressed", "-60mm on Lid", "M011", "nothing holds Shaft"),
        ("through head 8mm depth 4.4mm", "through cone 7mm", "M010", "their heads are 7.53 mm wide at least and the cone 7 mm"),
        // A roof 10 mm above: 0 + 4.4 + 4 + 12 mm are needed.
        ("    screws lid", "    put Lid as roof at 10mm 0mm 20mm on Lid glued\n    screws lid", "M010", "cannot be reached: roof is"),
    ];
    std::thread::scope(|s| {
        for (from, to, code, says) in cases {
            let good = &good;
            s.spawn(move || {
                assert!(good.contains(from), "{from}");
                let (_, diags) = put_together(&good.replace(from, to));
                assert!(diags.0.iter().any(|d| d.code == *code && d.message.contains(says)), "{to}: {:#?}", diags.0);
                assert!(diags.0.iter().all(|d| d.span.is_some() && d.help.is_some()), "{to}: {:#?}", diags.0);
            });
        }
    });
}

/// A lid with a foot that goes under a lip: straight down the foot meets the lip, tilted it passes, and the front comes down after it.
#[test]
fn a_lid_is_swung_into_its_place() {
    let parts = "solid Base {\n material \"PETG\"; made printed\n box floor 60mm x 20mm x 2mm\n box wall 2mm x 20mm x 8mm at -31mm 0mm 0mm\n\
                 box lip 4mm x 20mm x 2mm at -30mm 0mm 6mm\n}\n\
                 solid Lid {\n material \"PETG\"; made printed\n box body 54.5mm x 18mm x 10mm at -0.25mm 0mm 2mm\n box foot 4mm x 18mm x 3mm at -27.5mm 0mm 2mm\n}\n";
    let put = |how: &str| put_together(&format!("{parts}assembly Whole {{\n put Base\n put Lid {how} glued\n}}\n"));
    let refused = |how: &str| -> Vec<String> { put(how).1.0.into_iter().filter(|d| d.code == "M009").map(|d| d.message).collect() };
    assert!(refused("")[0].contains("Base is in the way when it comes from +z"), "{:?}", refused(""));
    let (all, diags) = put("swung y -8deg over -30mm 0mm 25mm");
    assert!(diags.0.iter().all(|d| d.code != "M009"), "{:#?}", diags.0);
    assert!(
        all[0].steps[1].text.ends_with("turned by -8 degrees about +y over -30, 0, 25 mm, and swing it back, until it meets Base"),
        "{}",
        all[0].steps[1].text
    );
    // Too little leaves the foot above the lip: 20 mm below the line it moves back by 1 mm in 3 degrees, and 1.5 mm are asked for.
    assert!(refused("swung y -3deg over -30mm 0mm 25mm")[0].contains("in the way"));
    // The other way its front would go through the floor first.
    assert!(!refused("swung y 8deg over -30mm 0mm 25mm").is_empty());
    // It gets there, and only while it turns something is in its way: a post behind its front.
    let post = parts.replace("box lip", "box post 2mm x 20mm x 14mm at 28.4mm 0mm 0mm\n box lip");
    let (_, diags) = put_together(&format!("{post}assembly Whole {{\n put Base\n put Lid swung y -8deg over -30mm 0mm 5mm glued\n}}\n"));
    assert!(diags.0.iter().any(|d| d.code == "M009"), "{:#?}", diags.0);
}

/// The advice named 0.02 mm where 0.13 were too much, and a designer guessed on.
#[test]
fn the_advice_names_how_tight_it_sits() {
    let tight = GOOD.replace("hole room 40mm in", "hole room 39.6mm in");
    assert_ne!(tight, GOOD);
    let refused = |text: &str| put_together(text).1.0.into_iter().find(|d| d.code == "M009");
    let told = refused(&tight).expect("0.2 mm all around").help.unwrap();
    let number = told.split("pressed ").nth(1).unwrap_or_else(|| panic!("{told}")).split('`').next().unwrap();
    let pressed = |mm: &str| tight.replace("put Bearing at 0mm 0mm 10mm", &format!("put Bearing at 0mm 0mm 10mm pressed {mm}"));
    assert_ne!(pressed(number), tight);
    assert!(refused(&pressed(number)).is_none_or(|d| !d.message.contains("Bearing would")), "{number}");
    assert!(refused(&pressed("0.1mm")).is_some_and(|d| d.message.contains("Bearing")), "{number}");
}

#[test]
fn what_cannot_be_read_is_said() {
    for (step, code, says) in [
        ("put Nobody", "E030", "called Nobody"),
        ("put Box; put Box", "E041", "a `put` before this one is called Box already"),
        ("put Box as left; screws left \"M3\" 10mm in left.a", "E041", "a `put` before this one is called left already"),
        ("put Box; screws a \"M4\" 12mm in Box.nothing", "E030", "no hole nothing"),
        ("put Box; screws a \"M4\" 12mm in Lid.screws", "E030", "called Lid was put"),
        ("put Box; put Lid on Box.body", "E021", "inside of a solid"),
        ("put Box ring 3 across 200mm; put Lid on Box", "E021", "stands at 3 places"),
        ("put Box; put Lid swung y 0deg over 0mm 0mm 0mm", "E021", "up to 90 degrees"),
        ("put Box; put Lid sideways", "E021", "how it is put"),
        ("put Box; screws a \"M2\" 8mm button in Box.screws", "E021", "no such screws M2"),
        ("put Box; screws a \"M5\" 8mm tapping in Box.screws", "E021", "no such screws M5"),
        ("weld Box", "E020", ""),
        ("", "E022", "has no steps"),
    ] {
        let text = format!("{}assembly Hub {{\n{step}\n}}", GOOD.split("assembly").next().unwrap());
        let c = read(&text);
        assert!(c.diags.0.iter().any(|d| d.code == code && d.message.contains(says)), "{step}: {:#?}", c.diags.0);
        assert!(c.assemblies.is_empty());
    }
}

#[test]
fn heads_sit_in_cones() {
    // ISO 10642 measures the length with the head: 6 mm of the 12 are in the lid. A cone 2 mm wider lets it in 1 mm deeper.
    let good = GOOD.replace("at 0mm 0mm -4mm turn x 0deg on Lid pressed", "at 0mm 0mm -60mm on Lid pressed");
    for (cone, deep) in [("8.96mm", "6.0 mm into Box"), ("10.96mm", "7.0 mm into Box")] {
        let (all, diags) = put_together(&good.replace("through head 8mm depth 4.4mm", &format!("through cone {cone}")));
        assert!(diags.0.is_empty(), "{:#?}", diags.0);
        assert!(all[0].steps[3].text.ends_with(deep), "{}", all[0].steps[3].text);
        assert_eq!(all[0].bought[1].0, "screw M4 x 12 ISO 10642 8.8");
    }
    let button = good.replace("through head 8mm depth 4.4mm", "through cone 9mm").replace("12mm in", "12mm button in");
    assert!(put_together(&button).1.0[0].message.contains("no head for the cone"));
}

#[test]
fn heads_may_come_from_the_far_end_of_a_hole() {
    let text = "solid Block { material \"6061\"; made milled; box body 20mm x 20mm x 20mm; hole thread 2.5mm in body.top depth 10mm }\n\
                solid Cap { material \"6061\"; made milled; cylinder disc 16mm x 5mm; cut cylinder screw 3.4mm x 6mm }\n\
                assembly Post { put Block; put Cap at 0mm 0mm 20mm; screws one \"M3\" 12mm in Cap.screw back }";
    let (all, diags) = put_together(text);
    assert!(diags.0.is_empty(), "{:#?}", diags.0);
    assert_eq!(all[0].steps[2].text, "turn 1 screw M3 x 12 in through Cap.screw, 7.0 mm into Block");
    let (_, diags) = put_together(&text.replace(" back", ""));
    assert!(diags.0[0].message.contains("cannot be reached: Block is 0.0 mm above them"), "{:#?}", diags.0);
}

/// A pin in a block that leans: along its own way it goes in, along an axis it does not.
#[test]
fn a_part_comes_along_any_way() {
    let text = |from: &str| {
        format!(
            "solid Block {{ material \"PLA\"; box body 40mm x 40mm x 30mm; cut cylinder bore 10mm x 40mm at 0mm 0mm 5mm turn y 30deg }}\n\
             solid Pin {{ material \"PLA\"; cylinder rod 9.8mm x 30mm }}\n\
             assembly Both {{ put Block; put Pin at 0.5mm 0mm 5.866mm turn y 30deg from {from} glued }}"
        )
    };
    let (all, diags) = put_together(&text("1 0 1.7320508"));
    assert!(diags.0.is_empty(), "{:#?}", diags.0);
    assert_eq!(all[0].steps[1].text, "glue Pin, from 0.5 0 0.866, no farther than its place: nothing stops it there");
    // The way in is the other way round, and of length 1.
    let moves = all[0].steps[1].moves.unwrap();
    assert!((moves[0] + 0.5).abs() < 1e-6 && (moves[2] + 0.75_f64.sqrt()).abs() < 1e-6, "{moves:?}");
    let (_, diags) = put_together(&text("z"));
    assert!(diags.0.iter().any(|d| d.code == "M009" && d.message.contains("is in the way when it comes from +z")), "{:#?}", diags.0);
    let (_, diags) = put_together(&text("0.5 0 0.5"));
    assert!(diags.0.iter().any(|d| d.message.contains("is in the way when it comes from 0.707 0 0.707")), "{:#?}", diags.0);
}

/// `do` is told in its order and binds nothing; what it is done to is known by its name, also within an assembly.
#[test]
fn what_hands_do_is_told() {
    let good = GOOD.replace("    screws lid", "    do \"Grease the ring.\" at Bearing\n    screws lid");
    let (all, diags) = put_together(&good.replace("at 0mm 0mm -4mm turn x 0deg on Lid pressed", "at 0mm 0mm -60mm on Lid pressed"));
    assert!(diags.0.is_empty(), "{:#?}", diags.0);
    assert_eq!((all[0].steps[3].text.as_str(), &all[0].steps[3].at[..]), ("Grease the ring.", &["Bearing".to_string()][..]));
    let touched: Vec<(String, Vec<usize>)> = all[0].stands().into_iter().take(3).map(|s| (s.path.into(), s.touched)).collect();
    assert_eq!(touched, [("Box".into(), vec![]), ("Bearing".into(), vec![3]), ("Lid".into(), vec![])]);
    let named =
        read(&GOOD.replace("    put Box\n", "    brief \"hub\"\n    put Box\n").replace("solid Lid {", "solid Lid { brief \"cover\";"));
    assert_eq!((&*named.assemblies[0].brief, &*named.solids[1].brief), ("hub", "cover"));
    for (wrong, code) in [
        ("brief \"a\"; brief \"b\"", "E041"),
        ("do \"\"", "E022"),
        ("do \"x\" at", "E022"),
        ("do \"x\" at Nobody", "E030"),
        ("do \"x\" at Lid.eye", "E021"),
    ] {
        let c = read(&GOOD.replace("    screws lid", &format!("    {wrong}\n    screws lid")));
        assert!(c.diags.0.iter().any(|d| d.code == code && d.span.is_some()), "{wrong}: {:#?}", c.diags.0);
    }
    assert!(read(&GOOD.replace("    put Box\n", "    do \"x\"\n    put Box\n")).diags.has_errors());
}

/// A disc that stands turned by 30 degrees: the screws of a plate find the holes of a copy that is turned as well.
#[test]
fn the_holes_of_a_ring_are_turned() {
    let text = |disc: &str| {
        format!(
            "solid Disc {{ material \"6061\"; cylinder body 30mm x 10mm at 5mm 0mm 0mm; hole ring 2.5mm in body.top depth 8mm ring 4 across 20mm }}\n{disc}\n\
             solid Plate {{ material \"6061\"; cylinder body 30mm x 3mm at 5mm 0mm 0mm; hole ring 3.4mm in body.top through ring 4 across 20mm start 30deg }}\n\
             assembly Both {{ put Turned; put Plate at 0mm 0mm 10mm; screws ring \"M3\" 8mm in Plate.ring }}"
        )
    };
    let (all, diags) = put_together(&text("solid Turned { like Disc; turn ring about z 30deg }"));
    assert!(diags.0.is_empty(), "{:#?}", diags.0);
    assert_eq!(all[0].made, [("Turned".to_string(), 1), ("Plate".into(), 1)]);
    for other in ["solid Turned { like Disc }", "solid Turned { like Disc; turn ring about back z 30deg }"] {
        assert!(put_together(&text(other)).1.0.iter().any(|d| d.code == "M010"), "{other}");
    }
    let wrong = [
        ("solid Turned { like Nobody }", "E030"),
        ("solid Turned { color \"#000000\"; like Disc }", "E020"),
        ("solid Turned { like Disc; turn body about z 30deg }", "E030"),
    ];
    for (wrong, code) in wrong {
        let diags = read(&text(wrong)).diags;
        assert!(diags.0.iter().any(|d| d.code == code && d.span.is_some()), "{wrong}: {:#?}", diags.0);
    }
}

/// How far a screw reaches counts from where its head sits: in a cone narrower than its sharp edge it stands out by half of what is missing.
#[test]
fn a_countersunk_head_sits_where_its_cone_is_as_wide() {
    // ISO 10642: the sharp edge of M4 is 8.96 mm across. 12 mm long and 6 mm of plate, with the head 0.48 mm above it.
    let text = GOOD
        .replace("at 0mm 0mm -4mm turn x 0deg on Lid pressed", "at 0mm 0mm -60mm on Lid pressed")
        .replace("through head 8mm depth 4.4mm", "through cone 8mm");
    let (all, diags) = put_together(&text);
    assert!(diags.0.is_empty(), "{:#?}", diags.0);
    assert_eq!(all[0].steps[3].text, "turn 4 screws M4 x 12 in through Lid.screws, 5.5 mm into Box");
}

/// Screws that hold something for a while make room for longer ones: the hole is free again, both are bought, and only one is there in the end.
#[test]
fn screws_come_out_again() {
    let hub = GOOD.replace("at 0mm 0mm -4mm turn x 0deg on Lid pressed", "at 0mm 0mm -60mm on Lid pressed");
    let whole = |after: &str| {
        let cover = "solid Cover { material \"6061\"; made milled; box plate 60mm x 60mm x 2mm; hole eye 30mm in plate.top through; hole screws 4.5mm in plate.top through grid 2 x 2 by 48mm x 48mm }";
        format!("{hub}\n{cover}\nassembly Whole {{ put Hub as hub; {after} }}")
    };
    let text = whole("out hub.lid; put Cover at 0mm 0mm 36mm; screws both \"M4\" 14mm in Cover.screws");
    let (all, diags) = put_together(&text);
    assert!(!diags.has_errors(), "{:#?}", diags.0);
    let a = &all[1];
    assert_eq!(a.steps[1].text, "take 4 screws M4 x 12 out again: hub.lid");
    let out = nihilo_solid::Act::Out { order: "screw M4 x 12 ISO 4762 8.8".into(), size: "M4 x 12".into(), n: 4, part: "Lid".into() };
    assert_eq!(a.steps[1].act, out);
    let bought = |what: &str| a.bought.iter().find(|x| x.0 == what).map(|x| x.1);
    assert_eq!([bought("screw M4 x 12 ISO 4762 8.8"), bought("screw M4 x 14 ISO 4762 8.8")], [Some(4), Some(4)]);
    let there: Vec<(String, Option<usize>)> =
        a.stands().into_iter().filter(|s| s.screw.is_some()).map(|s| (s.path.into(), s.gone)).collect();
    assert_eq!(there.iter().filter(|s| **s == ("both".into(), None)).count(), 4);
    assert_eq!(there.iter().filter(|s| **s == ("hub.lid".into(), Some(1))).count(), 4);
    // What is out weighs nothing: the hub, the cover and four screws of 14 mm.
    let only = put_together(&whole("put Cover at 0mm 0mm 40mm glued")).0;
    let (with, without) = (a.mass.unwrap().kg, only[1].mass.unwrap().kg);
    let longer = 4.0 * std::f64::consts::PI * 2.0 * 2.0 * 2.0 * 7.85e-6;
    assert!((with - without - longer).abs() < 0.01 * longer, "{with} {without} {longer}");

    // Left in they are in the way, and below the cover nobody reaches them.
    let left = put_together(&whole("put Cover at 0mm 0mm 36mm; screws both \"M4\" 14mm in Cover.screws")).1;
    assert!(left.0.iter().any(|d| d.code == "M010" && d.message.contains("both meet hub.lid after")), "{:#?}", left.0);
    let late = put_together(&whole("put Cover at 0mm 0mm 36mm turn z 10deg glued; out hub.lid")).1;
    assert!(late.0.iter().any(|d| d.code == "M010" && d.message.contains("hub.lid cannot be taken out again: Cover is")), "{:#?}", late.0);
    // Nothing else holds the lid then.
    let loose = hub.replace("    screws lid \"M4\" 12mm in Lid.screws\n", "    screws lid \"M4\" 12mm in Lid.screws\n    out lid\n");
    assert!(put_together(&loose).1.0.iter().any(|d| d.code == "M011" && d.message.contains("nothing holds Lid")));

    for (wrong, code) in [
        ("out hub", "E030"),
        ("out hub.Lid", "E030"),
        ("out hub.Lid.screws", "E021"),
        ("out hub.lid; out hub.lid", "E041"),
        ("out", "E020"),
    ] {
        let diags = read(&whole(wrong)).diags;
        assert!(diags.has_errors() && diags.0.iter().all(|d| d.span.is_some()), "{wrong}: {:#?}", diags.0);
        assert!(diags.0.iter().any(|d| d.code == code) || wrong == "out", "{wrong}: {:#?}", diags.0);
    }
}

/// The well of a cover is wider than the head of its screw, so below the head is air, but its rim soon stands on something: that gap counts.
#[test]
fn a_cover_is_pulled_until_its_rim_stands() {
    let told = |up: f64, base: &str| {
        let text = format!(
            "solid Base {{ material \"6061\"; box body {base} x 20mm; hole a 3.3mm in body.top depth 15mm }}\n\
             solid Cover {{ material \"PLA\"; box body 40mm x 40mm x 7mm; hole a 4.5mm in body.top through; cut cylinder well 14mm x 3mm }}\n\
             assembly Both {{ put Base; put Cover at 0mm 0mm {}mm; screws a \"M4\" 16mm in Cover.a }}",
            20.0 + up
        );
        let diags = put_together(&text).1;
        assert!(!diags.has_errors(), "{:#?}", diags.0);
        let gap = |d: &nihilo_ir::Diag| d.message.split_once("pull across a gap of ").map(|x| x.1.to_string());
        diags.0.iter().find_map(gap)
    };
    assert_eq!(told(0.0, "40mm x 40mm"), None);
    assert_eq!(told(0.08, "40mm x 40mm"), None);
    let gap: f64 = told(0.3, "40mm x 40mm").unwrap().trim_end_matches(" mm").parse().unwrap();
    assert!((gap - 0.3).abs() < 0.04, "{gap}");
    // On a block that is narrower than the well it never stands.
    assert_eq!(told(0.3, "9mm x 9mm").unwrap(), "3.30 mm");
}

/// A plate that is pressed onto a boss lies on it, whatever is below its screw. Without the press the slot is all that is there to pull across.
#[test]
fn what_is_pressed_onto_something_lies_on_it() {
    let told = |up: f64, how: &str| {
        let text = format!(
            "solid Base {{ material \"6061\"; box body 40mm x 40mm x 20mm; hole a 3.3mm in body.top depth 15mm; cut box slot from -5mm -25mm 19.1mm to 5mm 25mm 21mm }}\n\
             solid Plate {{ material \"PLA\"; box body 40mm x 40mm x 4mm; hole a 4.5mm in body.top through }}\n\
             assembly Both {{ put Base; put Plate at 0mm 0mm {}mm {how}; screws a \"M4\" 12mm in Plate.a }}",
            20.0 + up
        );
        let diags = put_together(&text).1;
        assert!(!diags.has_errors(), "{:#?}", diags.0);
        let gap = |d: &nihilo_ir::Diag| d.message.split_once("pull across a gap of ").map(|x| x.1.to_string());
        diags.0.iter().find_map(gap)
    };
    assert_eq!([told(0.0, ""), told(-0.3, "pressed 0.3mm")], [None, None]);
    // A plug that is pressed into a hole from all sides lies on nothing: its screw pulls it down.
    let plug = "solid Base { material \"6061\"; box body 40mm x 40mm x 20mm; hole well 20mm in body.top depth 10mm; hole a 3.3mm in body.top depth 19mm }\n\
                solid Plug { material \"PLA\"; cylinder body 20.2mm x 5mm; hole a 4.5mm in body.top through }\n\
                assembly Both { put Base; put Plug at 0mm 0mm 11mm pressed 0.2mm; screws a \"M4\" 12mm in Plug.a }";
    let (_, diags) = put_together(plug);
    assert!(diags.0.iter().any(|d| d.message.contains("pull across a gap of 1.00 mm")), "{:#?}", diags.0);
    // Above the boss by as much as the slot is deep, and nothing beside it to stand on.
    let narrow = "solid Base { material \"6061\"; box body 9mm x 9mm x 20mm; hole a 3.3mm in body.top depth 15mm }\n\
                  solid Plate { material \"PLA\"; box body 40mm x 40mm x 4mm; hole a 4.5mm in body.top through }\n\
                  assembly Both { put Base; put Plate at 0mm 0mm 20.9mm; screws a \"M4\" 12mm in Plate.a }";
    assert!(put_together(narrow).1.0.iter().any(|d| d.message.contains("pull across a gap of 0.90 mm")));
}
