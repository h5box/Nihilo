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

/// The same screws said from their threads: the head finds its seat in the sunk hole of the lid.
#[test]
fn screws_are_said_from_their_threads() {
    let from = |line: &str| put_together(&GOOD.replace("screws lid \"M4\" 12mm in Lid.screws", line));
    let (of_heads, _) = from("screws lid \"M4\" 12mm in Lid.screws");
    let (all, diags) = from("screws lid \"M4\" 12mm into Box.screws");
    assert!(diags.0.iter().all(|d| d.code != "M010"), "{:#?}", diags.0);
    assert_eq!(all[0].steps[3].text, "turn 4 screws M4 x 12 in through Lid, 10.4 mm into Box");
    assert_eq!(all[0].bought, of_heads[0].bought);
    let mass = |all: &[Assembled]| all[0].mass.unwrap();
    let (a, b) = (mass(&all), mass(&of_heads));
    assert!((a.kg - b.kg).abs() < 1e-9);
    assert!((0..3).all(|i| (a.centre_mm[i] - b.centre_mm[i]).abs() < 1e-3), "{a:?} {b:?}");

    // A lid over two of the four threads.
    let half = |line: &str| {
        let lid = "solid Strap { material \"6061\"; made milled; box plate 60mm x 10mm x 3mm; hole screws 4.5mm in plate.top through grid 2 x 1 by 48mm x 1mm }\nassembly Hub {";
        let text = GOOD.replace("assembly Hub {", lid);
        let text = text.replace("put Lid at 0mm 0mm 30mm", "put Strap at 0mm 24mm 30mm");
        let text = text.replace("screws lid \"M4\" 12mm in Lid.screws", line).replace("on Lid pressed", "on Box pressed");
        let (all, diags) = put_together(&text);
        let said = diags.0.iter().filter(|d| d.code == "M010").map(|d| format!("{} | {}", d.message, d.help.clone().unwrap_or_default()));
        (all.first().and_then(|a| Some(a.steps.get(3)?.text.clone())), said.collect::<Vec<_>>())
    };
    let (_, said) = half("screws strap \"M4\" 12mm into Box.screws");
    let told = "Hub: the screws strap go into Box.screws: before 2 of the 4 lies something for a head to hold | say `through` what they go, or `only 2` if the others stay empty or get theirs in another step";
    assert_eq!(said, [told]);
    let (step, said) = half("screws strap \"M4\" 12mm into Box.screws only 2");
    assert_eq!((step.as_deref(), said.len()), (Some("turn 2 screws M4 x 12 in through Strap, 9.0 mm into Box"), 0));
    let (_, said) = from("screws lid \"M4\" 12mm into Box.screws only 3");
    assert!(said.0.iter().any(|d| d.help.as_deref() == Some("leave out `only`")), "{:#?}", said.0);
    let (step, said) = half("screws strap \"M4\" 12mm into Box.screws through Strap");
    assert_eq!((step.as_deref(), said.len()), (Some("turn 2 screws M4 x 12 in through Strap, 9.0 mm into Box"), 0));
    let (_, said) = half("screws strap \"M4\" 12mm into Box.screws through Bearing");
    assert!(said.len() == 1 && said[0].contains("that belongs to Bearing"), "{said:#?}");
    // One corner alone: where its screw stands tells the centre of all.
    let (all, diags) = from("screws lid \"M4\" 12mm into Box.screws at 4");
    assert!(diags.0.iter().all(|d| d.code != "M010"), "{:#?}", diags.0);
    assert_eq!(all[0].steps[3].text, "turn 1 screw M4 x 12 in through Lid, 10.4 mm into Box");
    assert!(all[0].mass.unwrap().centre_mm[0] > 0.05 && all[0].mass.unwrap().centre_mm[1] > 0.05);
    // Where the strap has no hole it holds no head.
    let blind = GOOD.replace("hole screws 4.5mm in plate.top through head 8mm depth 4.4mm grid 2 x 2 by 48mm x 48mm", "");
    let (_, diags) = put_together(&blind.replace("in Lid.screws", "into Box.screws"));
    let said: Vec<_> = diags.0.iter().filter(|d| d.code == "M010").map(|d| d.message.as_str()).collect();
    assert!(said.len() == 1 && said[0].contains("the screws lid go into Box.screws, and nothing"), "{said:#?}");
    // A thread takes one screw.
    let (_, said) = half("screws strap \"M4\" 12mm into Box.screws only 2\nscrews again \"M4\" 12mm into Box.screws only 2");
    assert!(said.len() == 1 && said[0].contains("the screws again go into Box.screws, and nothing"), "{said:#?}");
    let (_, said) = half("screws strap \"M4\" 3mm into Box.screws only 2");
    assert!(said.len() == 1 && said[0].contains("within 3 mm"), "{said:#?}");
}

#[test]
fn notes_stand_between_the_steps() {
    let text =
        GOOD.replace("put Box\n", "note \"Wash your hands.\"\nput Box\n").replace("screws lid", "note \"Grease the bearing.\"\nscrews lid");
    let ((with, diags), (without, before)) = (put_together(&text), put_together(GOOD));
    assert_eq!(diags.0.len(), before.0.len(), "{:#?}", diags.0);
    let words = |all: &[Assembled]| -> Vec<String> { all[0].steps.iter().map(|s| s.text.clone()).collect() };
    let (mut said, plain) = (words(&with), words(&without));
    assert_eq!((said.remove(4).as_str(), said.remove(0).as_str()), ("Grease the bearing.", "Wash your hands."));
    assert_eq!(said, plain);
    assert_eq!((&with[0].bought, &with[0].made), (&without[0].bought, &without[0].made));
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
    assert_eq!(all[0].steps[1].text, "put Bearing, from +x, tilted on its way, until it meets Box");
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
        ("put Box; screws a \"M4\" 8mm sunk in Box.screws", "E021", "are called `sunk`"),
        ("put Box; screws a \"M4\" 8mm into Box.screws through Lid", "E030", "called Lid was put"),
        ("put Box; screws a \"M4\" 8mm into Box.screws at 5", "E021", "has 4 holes, and none is number 5"),
        ("put Box; screws a \"M4\" 8mm into Box.screws at 2 2", "E021", "named twice"),
        ("note \"Do nothing.\"", "E022", "has no steps"),
        ("put Box; note grease", "E021", ""),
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
    // Said from the thread the same, measured in the triangles of the lid.
    let sunk = |hole: &str| {
        let text = good.replace("through head 8mm depth 4.4mm", hole).replace("12mm in Lid.screws", "12mm sunk into Box.screws");
        put_together(&text)
    };
    for (cone, deep) in [("8.96mm", "6.0 mm into Box"), ("10.96mm", "7.0 mm into Box")] {
        let (all, diags) = sunk(&format!("through cone {cone}"));
        assert!(diags.0.is_empty(), "{:#?}", diags.0);
        assert!(all[0].steps[3].text.ends_with(deep), "{}", all[0].steps[3].text);
        assert_eq!(all[0].bought[1].0, "screw M4 x 12 ISO 10642 8.8");
    }
    assert!(sunk("through").1.0[0].message.contains("Lid has no cone of 90 degrees"));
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
