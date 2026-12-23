use super::*;
use crate::layout::devices::{Recipe, design_of};
use crate::layout::place::Random;

/// A few labels with a few places each, close enough to be in each other's way.
fn some(r: &mut Random) -> Vec<Label> {
    let choice = |r: &mut Random| {
        let at = (r.below(12) as f64, r.below(8) as f64);
        let bounds = Text::new(at, (3.0, 1.0)).bounds;
        Choice { at, rot_deg: 0.0, bounds, cost: r.below(40) as f64 / 10.0 }
    };
    let label = |r: &mut Random| {
        let mut choices: Vec<Choice> = (0..r.below(5)).map(|_| choice(r)).collect();
        choices.sort_by(|a, b| a.cost.total_cmp(&b.cost));
        Label { text: String::new(), layer: Layer::ALL[r.below(2)], worth: WORTH[1 + r.below(2)], choices }
    };
    (0..6).map(|_| label(r)).collect()
}

/// What an assignment costs; `None` if two texts run into each other.
fn price(labels: &[Label], chosen: &[Option<usize>]) -> Option<f64> {
    let taken: Vec<(Layer, &Rect)> = labels.iter().zip(chosen).filter_map(|(l, c)| Some((l.layer, &l.choices[(*c)?].bounds))).collect();
    let apart = |(i, a): (usize, &(Layer, &Rect))| taken[..i].iter().all(|b| a.0 != b.0 || !a.1.grown(TEXT_GAP_MM).touches(b.1));
    let cost = |(l, c): (&Label, &Option<usize>)| c.map_or(l.worth, |c| l.choices[c].cost);
    taken.iter().enumerate().all(apart).then(|| labels.iter().zip(chosen).map(cost).sum())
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
        let t = SilkText { text: text.into(), layer: Layer::Top, x_mm: 0.0, y_mm: -above, rot_deg: 0.0 };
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
