//! What cannot be seen from outside: threads, and the comparison of attempts.

use super::*;
use nihilo_geom::place;
use nihilo_ir::{PlacementHint, Unrouted};

fn bytes(d: &Design, seed: u64, threads: usize) -> String {
    let o = LayoutOptions { seed, effort: 3 };
    let l = layout_on(d, &Flows::default(), &o, &mut Crew::quiet(threads)).unwrap_or_else(|e| panic!("{e:?}"));
    serde_json::to_string(&l).unwrap()
}

#[test]
fn threads_change_nothing_and_seeds_do() {
    let recipes = devices::recipes();
    let d = recipes.iter().find(|r| r.name == "blinker-crowded").unwrap().design();
    let one = bytes(&d, 7, 1);
    for threads in [2, 4] {
        assert!(one == bytes(&d, 7, threads), "{threads} threads make another board");
    }
    assert!(one != bytes(&d, 8, 4), "another seed makes the same board");
}

#[test]
fn connections_count_before_wishes_and_wishes_before_length() {
    let s = |unrouted, faults, missed, untidy, length| Score { unrouted, warm: 0.0, faults, missed, untidy, length };
    let order =
        [s(0, 0, 0, 0, 90.0), s(0, 0, 0, 0, 100.0), s(0, 0, 0, 1, 50.0), s(0, 0, 1, 0, 40.0), s(0, 1, 0, 0, 30.0), s(1, 0, 0, 0, 10.0)];
    assert!(order.windows(2).all(|w| w[0] < w[1]));
}

/// Two layers that lack one connection after minutes said how many, and not which.
#[test]
fn what_is_missing_has_a_name() {
    let d = devices::recipes()[0].design();
    let open = |nets: &[usize]| {
        let unrouted = nets.iter().map(|n| Unrouted::new(*n, (0.0, 0.0), (1.0, 1.0))).collect();
        lacks(&d, &Layout { unrouted, ..Layout::default() })
    };
    let name = |n: usize| &d.nets[n].name;
    assert_eq!(open(&[1]), format!("1 connection is missing, of {}", name(1)));
    assert_eq!(open(&[2, 0, 2]), format!("3 connections are missing, of {}, {}", name(0), name(2)));
    let many: Vec<usize> = (0..d.nets.len()).cycle().take(d.nets.len() * 2).collect();
    assert!(d.nets.len() > 5 && open(&many).ends_with(&format!("{} and {} more", name(4), d.nets.len() - 5)), "{}", open(&many));
}

/// That a part stood 0.46 mm too far from another was told after 67 minutes of tracks, though it stood there after five.
#[test]
fn a_missed_wish_is_told_before_the_tracks() {
    let project = nihilo_lang::Project::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel").as_ref()).unwrap();
    let d = nihilo_lang::compile(&project).design.unwrap();
    let placer = Placer::new(&d).unwrap();
    let good = (0..8).map(|k| placer.search(k)).find(Found::is_right).unwrap();
    let near = |h: &PlacementHint| matches!(h, PlacementHint::Near { .. });
    let part = d.real_parts().find(|(_, p)| p.hints.iter().any(near)).expect("it has such a wish").0;
    // Two arrangements: the one that misses less is told of.
    let moved = |by: f64| {
        let mut f = good.clone();
        f.placements.iter_mut().find(|p| p.part == part).unwrap().x_mm += by;
        (f.missed, f.cost) = (place::misses(&d, &Layout { placements: f.placements.clone(), ..Layout::default() }).len(), by);
        assert!(f.missed > 0);
        f
    };
    let told = missing_wish(&d, &[moved(90.0), moved(80.0)]).unwrap();
    let other = missing_wish(&d, &[moved(90.0)]).unwrap();
    assert!(told.contains(&format!("{} at ", d.parts[part].path)) && told.contains(" misses its place by "), "{told}");
    assert!(told != other && told.ends_with("such a board is refused, and the tracks are laid all the same"), "{told}");
    assert_eq!(missing_wish(&d, &[moved(90.0), good.clone()]), None);
}

#[test]
fn a_race_ends_as_if_all_were_finished() {
    let recipes = devices::recipes();
    let d = recipes.iter().find(|r| r.name == "bare").unwrap().design();
    let placer = Placer::new(&d).unwrap();
    let found: Vec<Found> = (0..4).map(|k| placer.search(k)).collect();
    // Wishes missed, and groups that do not stand in rows.
    let cases = [
        [(0, 0), (0, 0), (0, 0), (0, 0)],
        [(1, 0), (0, 2), (0, 0), (0, 0)],
        [(2, 0), (1, 1), (1, 1), (3, 0)],
        [(0, 1), (1, 0), (0, 1), (0, 2)],
    ];
    for case in cases {
        let mut marked = found.clone();
        for (f, (missed, untidy)) in marked.iter_mut().zip(case) {
            (f.missed, f.untidy) = (missed, untidy);
        }
        let (some, others) = marked.split_at(2);
        let mut crew = Crew::quiet(2);
        let first = race(&d, &Flows::default(), &mut crew, None, some);
        let best = race(&d, &Flows::default(), &mut crew, first, others).unwrap();
        let all = marked.iter().map(|f| Attempt::finish(&d, &Flows::default(), f));
        let expected = all.reduce(|a, b| if b.score < a.score { b } else { a }).unwrap();
        assert_eq!((best.found.seed, best.score), (expected.found.seed, expected.score), "{case:?}");
    }
}

#[test]
fn what_almost_fits_is_tried_again() {
    let recipes = devices::recipes();
    let d = recipes.iter().find(|r| r.name == "bare").unwrap().design();
    let one = Placer::new(&d).unwrap().search(1);
    // Searches that come to so many clashes, missed wishes and displays on their side: how
    // many are made.
    let made = |effort: usize, all: &[(usize, usize, usize)]| {
        let search = |k: usize| {
            let mut f = one.clone();
            (f.clashes, f.missed, f.turned) = all[k];
            f
        };
        let found = fresh(&mut Crew::quiet(2), effort, search);
        assert!(found.iter().zip(all).all(|(f, a)| (f.clashes, f.missed, f.turned) == *a));
        found.len()
    };
    let (good, hopeless) = ((0, 0, 0), (3, 0, 0));
    assert_eq!(made(5, &[(2, 0, 0), (5, 1, 0), (9, 0, 0), (1, 0, 0), good]), 5);
    assert_eq!(made(4, &[(0, 1, 0), hopeless, good, good]), 4);
    // It fits, or it is hopeless.
    assert_eq!(made(4, &[(2, 0, 0), good]), 2);
    assert_eq!(made(4, &[hopeless, (4, 0, 0)]), 2);
    // The least effort is not enough for a tight board, nor for one on which the display
    // lies on its side.
    assert_eq!(made(1, &[good]), 1);
    assert_eq!(made(1, &[hopeless]), 1);
    assert_eq!(made(1, &[(1, 0, 0), good, good, good]), 4);
    assert_eq!(made(2, &[(0, 0, 1), good, good, good]), 4);
}

/// The rule check is asked whether every word found its room: where it misses one, the board is not taken for finished.
#[test]
fn words_that_come_last_are_all_there_or_refused() {
    let mut taken = [0; 2];
    // Which boards have the room changes with their parts, so more seeds are asked until both kinds were there.
    let boards = (1..=8).flat_map(|seed| ["sentinel", "blind/busbar-thermometer"].map(|name| (name, seed)));
    for (name, seed) in boards {
        if !taken.contains(&0) {
            break;
        }
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/");
        let project = nihilo_lang::Project::load(format!("{root}{name}").as_ref()).unwrap();
        let d = nihilo_lang::compile(&project).design.unwrap();
        let bare = unlettered(&d).expect("it has words beside its parts");
        assert!(unlettered(&bare).is_none(), "nothing is left to take off");
        let o = LayoutOptions { seed, effort: 2 };
        let l = layout(&bare, &o).unwrap();
        let missed = |l: &Layout| drc(&d, l).0.iter().filter(|x| x.code == "F021" && x.is_error()).count();
        let with = Layout { texts: letters::letters(&d, &l).texts, ..l.clone() };
        let missing = missed(&with);
        let made = lettered(&d, l.clone());
        assert_eq!(made.is_some(), missing == 0, "{name} {seed}: {missing}");
        if let Some(made) = made {
            assert_eq!((&made.placements, &made.tracks), (&l.placements, &l.tracks));
        }
        taken[usize::from(missing == 0)] += 1;
    }
    assert!(!taken.contains(&0), "both kinds are wanted here: {taken:?}");
}
