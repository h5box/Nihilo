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
    let s = |unrouted, missed, length| Score { unrouted, missed, length };
    let order = [s(0, 0, 90.0), s(0, 0, 100.0), s(0, 1, 50.0), s(1, 0, 10.0)];
    assert!(order.windows(2).all(|w| w[0] < w[1]));
}
