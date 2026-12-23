//! Finds a place for every part.

mod cost;
mod model;
mod random;
mod room;
mod search;
mod wires;

use cost::Arrangement;
use model::{Freedom, Model};
use nihilo_ir::{Design, Diag, Diags, Placement};
use random::Random;
use search::{Plan, Search};

/// One placement per real part, ascending by part.
pub fn place(d: &Design, seed: u64) -> Result<Vec<Placement>, Diags> {
    let m = Model::new(d);
    let mut s = Search::new(&m, Random::new(seed));
    let plan = Plan { stages: 100, steps: 200, hot: 25.0, cold: 0.05, strict: (4.0, 200.0), raster: 4.0 };
    s.anneal(&plan);
    s.settle(&plan);
    let c = s.now.total();
    if std::env::var("LAB").is_ok() {
        eprintln!("hard {:.3} soft {:.1}", c.hard, c.soft);
        let a = &s.now;
        let name = |i: usize| m.items[i].part.map_or("letters", |p| &d.parts[p].path);
        for i in 0..m.items.len() {
            for j in i..m.items.len() {
                let c = a.between(i, j);
                if c.hard > 0.0 || (m.items[i].part.is_none() || m.items[j].part.is_none()) && c.soft > 1.0 {
                    eprintln!("  {} {} {:.2} {:.2}", name(i), name(j), c.hard, c.soft);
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
    let place = |(i, p): (&model::Item, &model::Pose)| {
        let part = i.part?;
        let fixed = nihilo_geom::place::fixed(a.m.d, part).filter(|_| matches!(i.freedom, Freedom::Fixed));
        Some(fixed.unwrap_or(Placement { part, x_mm: p.x, y_mm: p.y, rot_deg: 90.0 * p.turn as f64, layer: i.layer }))
    };
    a.m.items.iter().zip(&a.poses).filter_map(place).collect()
}

#[cfg(test)]
mod tests;
