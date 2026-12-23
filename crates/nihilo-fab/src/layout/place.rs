//! Finds a place for every part.

mod cost;
mod model;
mod random;
mod room;
mod search;

use cost::Arrangement;
use model::Model;
use nihilo_ir::{Design, Diag, Diags, Placement};
use random::Random;
use search::{Plan, Search};

/// One placement per real part, ascending by part.
pub fn place(d: &Design, seed: u64) -> Result<Vec<Placement>, Diags> {
    let m = Model::new(d);
    let mut s = Search::new(&m, Random::new(seed));
    s.anneal(&Plan { stages: 100, steps: 100, hot: 12.0, cold: 0.05, strict: (2.0, 100.0), raster: 4.0 });
    let c = s.now.total();
    if std::env::var("LAB").is_ok() {
        eprintln!("hard {:.3} soft {:.1}", c.hard, c.soft);
        let a = &s.now;
        let name = |i: usize| &d.parts[m.items[i].part].path;
        for i in 0..m.items.len() {
            if a.with_board(i) > 0.0 {
                eprintln!("  board {} {:.2}", name(i), a.with_board(i));
            }
            for j in i + 1..m.items.len() {
                if a.between(i, j).hard > 0.0 {
                    eprintln!("  {} {} {:.2}", name(i), name(j), a.between(i, j).hard);
                }
            }
        }
        for (k, t) in m.ties.iter().enumerate() {
            if a.tie(k).hard > 0.0 {
                eprintln!("  tie {} {} {:?} {:.2}", name(t.a), name(t.b), t.kind, a.tie(k).hard);
            }
        }
        return Ok(placements(&s.now));
    }
    if c.hard > 0.0 {
        return Err(Diag::error("F001", "the parts do not fit").into());
    }
    Ok(placements(&s.now))
}

fn placements(a: &Arrangement) -> Vec<Placement> {
    a.m.items.iter().zip(&a.poses).map(|(i, p)| i.placement(p)).collect()
}
