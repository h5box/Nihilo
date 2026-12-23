//! The quick calculations of the search against slow ones.

use super::cost::Arrangement;
use super::model::{Freedom, Model};
use super::random::Random;
use super::search::{Plan, Search};
use super::{placements, tests::devices::Recipe};
use nihilo_geom::place::{Footing, misses};
use nihilo_ir::{Design, Layout};

#[path = "../../../tests/layout/devices.rs"]
#[allow(dead_code)]
mod devices;

fn some() -> Vec<Design> {
    let wanted = ["below", "fixed-mixture", "clock-case", "strip-8"];
    let chosen: Vec<Recipe> = devices::recipes().into_iter().filter(|r| wanted.contains(&r.name)).collect();
    assert_eq!(chosen.len(), wanted.len());
    chosen.iter().map(Recipe::design).chain([devices::sentinel()]).collect()
}

#[test]
fn steps_agree_with_a_fresh_calculation() {
    for d in some() {
        let m = Model::new(&d);
        let mut s = Search::new(&m, Random::new(3));
        for _ in 0..5 {
            s.anneal(&Plan { stages: 3, steps: 20, hot: 30.0, cold: 5.0, strict: (1.0, 5.0), raster: 4.0 });
            let (quick, slow) = (s.now.total(), Arrangement::new(&m, s.now.poses.clone()).total());
            assert!((quick.hard - slow.hard).abs() < 1e-9 && (quick.soft - slow.soft).abs() < 1e-6, "{quick:?} {slow:?}");
        }
    }
}

#[test]
fn clashes_agree_with_the_rules() {
    let (mut free, mut clashing) = (0, 0);
    for d in some() {
        let m = Model::new(&d);
        for seed in 0..40 {
            let a = Search::new(&m, Random::new(seed)).now;
            let footings: Vec<Footing> = placements(&a).iter().map(|p| Footing::new(&d, p)).collect();
            for (i, f) in footings.iter().enumerate() {
                let odd = |f: &Footing| f.at.rot_deg % 90.0 != 0.0;
                let mut agree = |hard: f64, slow: bool, odd: bool, other: Option<&Footing>| {
                    // Slices may cover a little more than there is, never less.
                    assert!((hard > 0.0) == slow || (odd && hard > 0.0), "{hard} {slow} {:?} {:?}", f.at, other.map(|o| o.at));
                    *if slow { &mut clashing } else { &mut free } += 1;
                };
                if !m.items[i].is_fixed() {
                    agree(a.between(i, i).hard, f.clash_with_board(&d).is_some(), odd(f), None);
                }
                for (j, g) in footings.iter().enumerate().take(i) {
                    if !m.items[i].is_fixed() || !m.items[j].is_fixed() {
                        agree(a.between(i, j).hard, f.clash(g).is_some(), odd(f) || odd(g), Some(g));
                    }
                }
            }
        }
    }
    assert!(free > 1000 && clashing > 1000, "{free} {clashing}");
}

#[test]
fn wishes_agree_with_the_rules() {
    for d in some() {
        let m = Model::new(&d);
        for seed in 0..20 {
            let a = Search::new(&m, Random::new(seed)).now;
            let quick: f64 = (0..m.ties.len()).map(|t| a.tie(t).hard).sum();
            let l = Layout { placements: placements(&a), ..Layout::default() };
            let slow: f64 = misses(&d, &l).iter().map(|x| x.2).sum();
            let odd = m.items.iter().any(|i| matches!(i.freedom, Freedom::Fixed)) && l.placements.iter().any(|p| p.rot_deg % 90.0 != 0.0);
            assert!((quick - slow).abs() < if odd { 2.0 } else { 0.01 }, "{quick} {slow}");
        }
    }
}
