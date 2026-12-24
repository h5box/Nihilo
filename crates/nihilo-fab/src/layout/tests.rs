//! What cannot be seen from outside: threads, and the comparison of attempts.

use super::*;

fn bytes(d: &Design, seed: u64, threads: usize) -> String {
    let o = LayoutOptions { seed, effort: 3 };
    let l = layout_on(d, &[], &o, threads, &mut |_| {}).unwrap_or_else(|e| panic!("{e:?}"));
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
fn results_come_in_order() {
    for threads in [1, 3, 8] {
        assert_eq!(side_by_side(threads, 20, |k| k * k), (0..20).map(|k| k * k).collect::<Vec<usize>>());
        assert!(side_by_side(threads, 0, |k| k).is_empty());
    }
}

#[test]
fn connections_count_before_wishes_and_wishes_before_length() {
    let s = |unrouted, faults, missed, untidy, length| Score { unrouted, warm: 0.0, faults, missed, untidy, length };
    let order =
        [s(0, 0, 0, 0, 90.0), s(0, 0, 0, 0, 100.0), s(0, 0, 0, 1, 50.0), s(0, 0, 1, 0, 40.0), s(0, 1, 0, 0, 30.0), s(1, 0, 0, 0, 10.0)];
    assert!(order.windows(2).all(|w| w[0] < w[1]));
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
        let best = race(&d, &[], 2, race(&d, &[], 2, None, some), others).unwrap();
        let all = marked.iter().map(|f| Attempt::finish(&d, &[], f));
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
        let found = fresh(2, effort, search);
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
