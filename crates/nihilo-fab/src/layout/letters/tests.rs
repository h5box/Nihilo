use super::*;
use crate::layout::devices::{Recipe, design_of};
use crate::layout::legible;
use crate::layout::place::Random;

/// A few labels with a few places each, close enough to be in each other's way.
/// The first ones name parts that stand in a row.
fn some(r: &mut Random) -> Vec<Label> {
    let choice = |r: &mut Random, home: Point| {
        let at = (home.0 + r.below(5) as f64 - 2.0, home.1 + 2.0 * r.below(2) as f64);
        let bounds = Text::new(at, (3.0, 1.0)).bounds;
        Choice { at, rot_deg: 0.0, bounds, cost: r.below(20) as f64 / 10.0 }
    };
    let in_row = r.below(5);
    let label = |k: usize, r: &mut Random| {
        let home = (2.0 * k as f64, 0.0);
        let mut choices: Vec<Choice> = (0..r.below(5)).map(|_| choice(r, home)).collect();
        choices.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        let row = if k < in_row { (0..in_row).filter(|n| n.abs_diff(k) == 1).collect() } else { Vec::new() };
        let layer = if k < in_row { Face::Top } else { Face::ALL[r.below(2)] };
        Label { text: String::new(), layer, worth: WORTH[1 + r.below(3)], choices, home, row }
    };
    (0..6).map(|k| label(k, r)).collect()
}

/// What an assignment costs; `None` if two texts run into each other.
fn price(labels: &[Label], chosen: &[Option<usize>]) -> Option<f64> {
    let taken: Vec<(Face, &Rect)> = labels.iter().zip(chosen).filter_map(|(l, c)| Some((l.layer, &l.choices[(*c)?].bounds))).collect();
    let apart = |(i, a): (usize, &(Face, &Rect))| taken[..i].iter().all(|b| a.0 != b.0 || !a.1.grown(TEXT_GAP_MM).touches(b.1));
    let cost = |(l, c): (&Label, &Option<usize>)| c.map_or(l.worth, |c| l.choices[c].cost);
    let from_home = |k: usize| chosen[k].map(|c| (labels[k].choices[c].at.0 - labels[k].home.0, labels[k].choices[c].at.1));
    let odd = |k: usize| {
        let next = labels[k].row.iter().filter(|n| **n > k && from_home(k).zip(from_home(**n)).is_some_and(|(a, b)| a != b));
        next.count() as f64 * ODD
    };
    taken.iter().enumerate().all(apart).then(|| labels.iter().zip(chosen).map(cost).sum::<f64>() + (0..labels.len()).map(odd).sum::<f64>())
}

/// By trying everything.
fn least(labels: &[Label], chosen: &mut Vec<Option<usize>>) -> f64 {
    let Some(next) = labels.get(chosen.len()) else { return price(labels, chosen).unwrap_or(f64::INFINITY) };
    let choices = (0..next.choices.len()).map(Some).chain([None]);
    let mut least_so_far = f64::INFINITY;
    for c in choices {
        chosen.push(c);
        least_so_far = least_so_far.min(least(labels, chosen));
        chosen.pop();
    }
    least_so_far
}

#[test]
fn places_are_shared_almost_as_well_as_possible() {
    let mut r = Random::new(5);
    let (mut perfect, mut sum, mut best_sum) = (0, 0.0, 0.0);
    const CASES: usize = 300;
    for _ in 0..CASES {
        let labels = some(&mut r);
        let cost = price(&labels, &assign(&labels)).expect("no text runs into another");
        let best = least(&labels, &mut Vec::new());
        assert!(cost >= best - 1e-9);
        perfect += usize::from(cost < best + 1e-9);
        (sum, best_sum) = (sum + cost, best_sum + best);
    }
    assert!(perfect * 10 > CASES * 9 && sum < 1.02 * best_sum, "{perfect} of {CASES}, {sum} instead of {best_sum}");
}

#[test]
fn a_text_is_as_large_as_its_ink() {
    let rules = DesignRules::default();
    for text in ["R1", "SW12", "Sentinel", "(gjpqy)", "3V3", "-", "."] {
        let ((w, h), above) = size(text, &rules);
        let half = rules.silk_width_mm / 2.0;
        let t = SilkText { text: text.into(), face: Face::Top, x_mm: 0.0, y_mm: -above, rot_deg: 0.0 };
        for (a, b) in nihilo_geom::surface::letters(&t, &rules) {
            for (x, y) in [a, b] {
                assert!(x.abs() + half <= w / 2.0 + 1e-9 && y.abs() + half <= h / 2.0 + 1e-9, "{text} {x} {y} {w} {h}");
            }
        }
    }
}

/// Of the texts "A" and "B" beside a button at 10 mm, 8 mm.
fn lost(a: &str, b: &str) -> usize {
    let board = format!("place sw0 at 10mm 8mm\n text \"A\" at {a}\n text \"B\" at {b}");
    let d = design_of(&Recipe { buttons: 1, board: board.leak(), ..Recipe::default() }.source((40.0, 30.0)));
    let button = place::fixed(&d, d.part_by_path("sw0").unwrap()).unwrap();
    let found = letters(&d, &Layout { placements: vec![button], ..Layout::default() });
    assert!(["A", "B", &d.parts[button.part].refdes].iter().all(|t| found.texts.iter().any(|x| x.text == *t)));
    found.lost
}

#[test]
fn texts_that_nobody_can_read_are_counted() {
    assert_eq!(lost("20mm 8mm", "20mm 12mm rot 45deg"), 0);
    // Below the button, and half beyond the edge of the board.
    assert_eq!(lost("10mm 8mm", "20mm 0.3mm"), 2);
    // Too close to the edge only when it stands upright: letters are higher than
    // wide.
    assert_eq!(lost("1mm 20mm", "39.35mm 20mm"), 0);
    assert_eq!(lost("1mm 20mm", "39.35mm 20mm rot 90deg"), 1);
}

#[test]
fn the_names_of_a_row_stand_alike() {
    let row = "place sw0 at 8mm 15mm\n place sw1 at 18mm 15mm\n place sw2 at 28mm 15mm";
    let d = design_of(&Recipe { buttons: 3, board: row, ..Recipe::default() }.source((40.0, 30.0)));
    let placements = ["sw0", "sw1", "sw2"].map(|p| place::fixed(&d, d.part_by_path(p).unwrap()).unwrap()).to_vec();
    let alike = |vias: Vec<Via>| {
        let texts = letters(&d, &Layout { placements: placements.clone(), vias, ..Layout::default() }).texts;
        let from = |(t, p): (&SilkText, &Placement)| (t.x_mm - p.x_mm, t.y_mm - p.y_mm, t.rot_deg);
        let all: Vec<(f64, f64, f64)> = texts.iter().zip(&placements).map(from).collect();
        let same = |a: &(f64, f64, f64)| (a.0 - all[0].0).abs() < 1e-9 && (a.1 - all[0].1).abs() < 1e-9 && a.2 == all[0].2;
        assert!(all.len() == 3 && all.iter().all(same), "{all:?}");
        texts
    };
    let free = alike(Vec::new());
    // On its own the second one would avoid it.
    alike(vec![Via { net: d.ground, x_mm: free[1].x_mm, y_mm: free[1].y_mm, drill_mm: 0.3, diameter_mm: 0.6 }]);
}

/// Parts of a design wherever there is room, without any sense.
fn scattered(d: &Design, r: &mut Random) -> Vec<Placement> {
    let mut out: Vec<Placement> = Vec::new();
    for (part, _) in d.real_parts() {
        for _ in 0..30 {
            let share = |r: &mut Random, most: f64| (r.share() * most * 4.0).round() / 4.0;
            let (x_mm, y_mm) = (share(r, d.board.width_mm), share(r, d.board.height_mm));
            out.push(Placement { part, x_mm, y_mm, rot_deg: 90.0 * r.below(4) as f64, face: Face::Top });
            if place::clashes(d, &out).is_empty() {
                break;
            }
            out.pop();
        }
    }
    out
}

/// Where a label can stand.
fn offered(label: &Label) -> impl Iterator<Item = SilkText> + '_ {
    let there = |c: &Choice| SilkText { text: label.text.clone(), face: label.layer, x_mm: c.at.0, y_mm: c.at.1, rot_deg: c.rot_deg };
    label.choices.iter().map(there)
}

#[test]
fn designators_are_closest_to_their_parts() {
    let d = design_of(&Recipe { dividers: 6, lights: 4, links: 1, ..Recipe::default() }.source((34.0, 26.0)));
    let mut r = Random::new(3);
    let (mut count, mut wrong) = (0, Vec::new());
    for _ in 0..5 {
        let l = Layout { placements: scattered(&d, &mut r), ..Layout::default() };
        let sides = Face::ALL.map(|layer| Side::new(&d, &l, layer));
        for label in designators(&d, &l, &sides, 0) {
            for t in offered(&label) {
                count += 1;
                wrong.extend(legible::rivals(&d, &l, &t).into_iter().map(|r| format!("{} {r}", t.text)));
            }
        }
    }
    assert!(count > 1000 && wrong.is_empty(), "{} of {count}: {:?}", wrong.len(), &wrong[..wrong.len().min(9)]);
}

#[test]
fn a_name_is_as_visible_as_its_part() {
    let d = design_of(&Recipe { display: true, lights: 1, ..Recipe::default() }.source((60.0, 40.0)));
    let part = |path: &str| d.part_by_path(path).unwrap();
    let at = |part: PartId, x_mm: f64| Placement { part, x_mm, y_mm: 20.0, rot_deg: 0.0, face: Face::Top };
    let display = at(part("oled"), 30.0);
    let (plan, low, _) = place::needs(&d, display.part).body.unwrap();
    let body = place::rect(&display, &plan);
    assert!(low >= place::AIR_MM, "something fits below it");
    let mut below = 0;
    // A resistor comes out from below it, a tenth of a millimetre at a time.
    for k in -20..=20 {
        let r = at(part("rl0"), body.bounds().max.0 + 0.1 * f64::from(k));
        let l = Layout { placements: vec![display, r], ..Layout::default() };
        let sides = Face::ALL.map(|layer| Side::new(&d, &l, layer));
        let covered = offered(&designators(&d, &l, &sides, 0)[1]).filter(|t| legible::is_below(&d, t, &body)).count();
        assert!(k <= 0 || covered == 0, "{covered} places below the display for the name of what stands beside it, step {k}");
        below += covered;
    }
    assert!(below > 0, "what is below it is named there");
}

#[test]
fn names_of_pins_are_closest_to_their_pads() {
    let board = "text \"GND\" near link0.P1\n text \"TX\" near link0.P2\n text \"7V\" near link0.P3\n text \"L\" near link0.P4";
    let d = design_of(&Recipe { dividers: 6, lights: 4, links: 1, board, ..Recipe::default() }.source((34.0, 26.0)));
    let mut r = Random::new(4);
    let (mut count, mut wrong) = (0, 0);
    for _ in 0..5 {
        let l = Layout { placements: scattered(&d, &mut r), ..Layout::default() };
        let sides = Face::ALL.map(|layer| Side::new(&d, &l, layer));
        for (label, t) in texts(&d, &l, &sides).iter().zip(&d.board.texts) {
            let TextPlace::Near { part, pin: Some(pin) } = t.place else { panic!("{t:?} names a pin") };
            // The best ones: farther away there are hundreds.
            for t in offered(label).take(300) {
                count += 1;
                wrong += usize::from(legible::misnames(&d, &l, &t, PinRef { part, pin }));
            }
        }
    }
    assert!(count > 500 && wrong == 0, "{wrong} of {count}");
}

#[test]
fn a_word_can_stand_at_two_pins() {
    let board = "place link0 at 20mm 15mm\n text \"GND\" near link0.P1\n text \"GND\" near link0.P4";
    let d = design_of(&Recipe { links: 1, board, ..Recipe::default() }.source((40.0, 30.0)));
    let header = place::fixed(&d, d.part_by_path("link0").unwrap()).unwrap();
    let mut l = Layout { placements: vec![header], ..Layout::default() };
    l.texts = letters(&d, &l).texts;
    assert_eq!(legible::faults(&d, &l), [""; 0]);
    // Whoever judges them notices when one is lost, or at the pin of the other.
    let [first, second] = [0, 1].map(|n| l.texts.iter().enumerate().filter(|(_, t)| t.text == "GND").nth(n).unwrap().0);
    let with = |change: &dyn Fn(&mut Vec<SilkText>)| {
        let mut l = l.clone();
        change(&mut l.texts);
        legible::faults(&d, &l)
    };
    assert_eq!(with(&|t| drop(t.remove(second))), ["\"GND\" is missing"]);
    let twice = with(&|t| t[second] = SilkText { x_mm: t[first].x_mm - 5.0, ..t[first].clone() });
    assert_eq!(twice, ["\"GND\" is closer to another pad"]);
}

#[test]
fn the_name_of_a_pad_on_the_other_side_finds_a_place() {
    let d = design_of(&Recipe { board: "text \"N97\" near tp.pd1.P", ..Recipe::default() }.source((40.0, 30.0)));
    let at = |path: &str, x_mm: f64, y_mm: f64, layer: Face| Placement {
        part: d.part_by_path(path).expect("there is such a part"),
        x_mm,
        y_mm,
        rot_deg: 0.0,
        face: layer,
    };
    // Below a pad of the chip, which is closer to all there is room for.
    let placements = vec![at("mcu0", 20.0, 15.0, Face::Top), at("tp.pd1", 23.0, 16.75, Face::Bottom)];
    let found = letters(&d, &Layout { placements, ..Layout::default() });
    let text = found.texts.iter().find(|t| t.text == "N97").expect("it is printed");
    assert!(found.lost == 0 && (text.x_mm - 23.0).abs() < 4.0 && (text.y_mm - 16.75).abs() < 4.0, "{text:?}");
}

/// Round boards, corners that are not there and slots: a name that lies over nothing is gone.
#[test]
fn names_stay_on_the_board() {
    let boards = [
        "circle 40mm",
        "outline { at 0mm 0mm; at 40mm 0mm; at 40mm 40mm; at 20mm 40mm; at 20mm 20mm; at 0mm 20mm }",
        "size 40mm x 40mm; cutout 4mm x 30mm at 20mm 20mm",
    ];
    let mut r = Random::new(7);
    for board in boards {
        let source = Recipe { dividers: 8, lights: 4, ..Recipe::default() }.source((40.0, 40.0));
        let d = design_of(&source.replace("size 40mm x 40mm", board).replace("corner 1mm", ""));
        let (mut count, mut near) = (0, 0);
        for _ in 0..5 {
            let mut l = Layout { placements: scattered(&d, &mut r), ..Layout::default() };
            l.texts = letters(&d, &l).texts;
            let gone = place::gone(&d.board);
            for t in &l.texts {
                let strokes: Vec<nihilo_geom::Shape> =
                    surface::letters(t, &d.board.rules).into_iter().map(|(a, b)| nihilo_geom::Shape::stroke(a, b, 0.15)).collect();
                let gap = strokes.iter().flat_map(|s| gone.iter().map(|g| g.distance(s))).fold(f64::INFINITY, f64::min);
                // To the rim of the rectangle with round corners, which is the circle too.
                let within =
                    |rim: f64| strokes.iter().flat_map(|s| s.polygon(0.01)).all(|p| place::outline(&d.board, rim).distance_to(p) == 0.0);
                assert!(gap > 0.1 && within(0.1), "{t:?} on a board with {board}");
                count += 1;
                near += usize::from(gap < 1.0 || !within(1.0));
            }
        }
        assert!(count > 20 && near > 0, "{near} of {count} close to {board}");
    }
}

/// Holes for two wires with a word at each need no `TP1`; as long as one wire has no word, they do.
#[test]
fn holes_with_words_of_their_own_have_no_designator() {
    let source = |second: &str| {
        format!(
            "part Wires {{
                class test-point
                brief \"two holes for wires\"
                pin 1 A passive
                pin 2 B passive
                footprint \"HOLES-2\" {{
                    pad 1 tht circle 1.6mm x 1.6mm at -2mm 0mm drill 0.9mm
                    pad 2 tht circle 1.6mm x 1.6mm at 2mm 0mm drill 0.9mm
                    courtyard 6mm x 2mm
                }}
                body 5mm x 0.4mm x 0.05mm leads 2mm color \"#1c1c1f\"
            }}
            device Two {{
                net G ground
                net V 5V
                w: Wires
                w.A -- V
                w.B -- G
                board {{ size 30mm x 20mm; test-points none; place w at 15mm 10mm; text \"IN\" near w.A; {second} }}
            }}"
        )
    };
    for (second, there) in
        [("", true), ("text \"FAR\" at 5mm 3mm", true), ("text \"OUT\" near w.B", false), ("text \"OUT\" at 17mm 12.2mm", false)]
    {
        let d = design_of(&source(second));
        let placements = vec![Placement { part: 0, x_mm: 15.0, y_mm: 10.0, rot_deg: 0.0, face: Face::Top }];
        let found = letters(&d, &Layout { placements, ..Layout::default() });
        let refdes = &d.parts[0].refdes;
        assert_eq!(found.texts.iter().any(|t| t.text == *refdes), there, "{second}: {:?}", found.texts);
        assert_eq!(found.lost, 0, "{second}");
    }
}
