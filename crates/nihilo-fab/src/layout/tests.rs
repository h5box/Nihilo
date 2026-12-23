//! What cannot be seen from outside: threads, and the comparison of attempts.

use super::*;

fn bytes(d: &Design, seed: u64, threads: usize) -> String {
    let o = LayoutOptions { seed, effort: 3 };
    let l = layout_on(d, &o, threads).unwrap_or_else(|e| panic!("{e:?}"));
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
    let s = |unrouted, missed, untidy, length| Score { unrouted, missed, untidy, length };
    let order = [s(0, 0, false, 90.0), s(0, 0, false, 100.0), s(0, 0, true, 50.0), s(0, 1, false, 40.0), s(1, 0, false, 10.0)];
    assert!(order.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn a_race_ends_as_if_all_were_finished() {
    let recipes = devices::recipes();
    let d = recipes.iter().find(|r| r.name == "bare").unwrap().design();
    let placer = Placer::new(&d).unwrap();
    let found: Vec<Found> = (0..4).map(|k| placer.search(k)).collect();
    // Wishes missed, and whether repeated circuits stand in rows.
    let cases = [
        [(0, true), (0, true), (0, true), (0, true)],
        [(1, true), (0, false), (0, true), (0, true)],
        [(2, true), (1, false), (1, false), (3, true)],
        [(0, false), (1, true), (0, false), (0, false)],
    ];
    for case in cases {
        let mut marked = found.clone();
        for (f, (missed, tidy)) in marked.iter_mut().zip(case) {
            (f.missed, f.tidy) = (missed, tidy);
        }
        let (some, others) = marked.split_at(2);
        let best = race(&d, 2, race(&d, 2, None, some), others).unwrap();
        let all = marked.iter().map(|f| Attempt::finish(&d, f));
        let expected = all.reduce(|a, b| if b.score < a.score { b } else { a }).unwrap();
        assert_eq!((best.found.seed, best.score), (expected.found.seed, expected.score), "{case:?}");
    }
}
