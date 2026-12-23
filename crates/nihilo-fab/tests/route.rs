//! The router and the areas of ground, judged by a search over all pairs and,
//! where it is installed, by KiCad.

#[path = "route/audit.rs"]
mod audit;
#[path = "route/boards.rs"]
mod boards;
#[path = "route/paper.rs"]
mod paper;

use boards::{Turns, placed, sentinel};
use nihilo_fab::route;

#[test]
fn sample() {
    let d = sentinel();
    let out = std::env::var("ROUTE_OUT").ok();
    for seed in 1..=8 {
        let t = std::time::Instant::now();
        let Some(p) = placed(&d, seed, Turns::Quarter, 150_000) else {
            println!("no place for everything with seed {seed}");
            continue;
        };
        println!("placed in {:?}", t.elapsed());
        let t = std::time::Instant::now();
        let l = route(&d, p, seed);
        println!("routed in {:?}", t.elapsed());
        let t = std::time::Instant::now();
        let found = audit::audit(&d, &l);
        println!("{:#?}\n{:?} in {:?}", found, audit::quality(&d, &l), t.elapsed());
        if let Some(out) = &out {
            std::fs::write(format!("{out}/sample{seed}.json"), paper::numbers(&d, &l).to_string()).unwrap();
        }
    }
}
