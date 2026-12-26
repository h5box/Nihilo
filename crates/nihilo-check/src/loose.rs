//! Whether what lies over the board has room there: beside screws, beside each other, and within the walls. Parts that are in its
//! way are found where their places are known, C035 and F020.

use crate::facts::Facts;
use nihilo_geom::{Shape, place};
use nihilo_ir::*;

/// Less is rounding.
const ROUNDING_MM: f64 = 1e-6;
const TOUCH_MM: f64 = 1e-3;

pub fn check(f: &Facts, out: &mut Diags) {
    let (d, b) = (f.d, &f.d.board);
    for (n, l) in b.bodies.iter().enumerate() {
        let (plan, at) = (place::loose(l), d.said(&[&LooseBody::said(n)]));
        let mut tell = |text: String, help: String| out.push(Diag::error("C077", text).at_opt(at).help(help));
        for h in &b.holes {
            // As high as its thread is wide, ISO 4762; other heads are lower.
            let head = h.thread_mm;
            let near = plan.distance(&Shape::disc((h.x_mm, h.y_mm), h.keepout_mm)) < ROUNDING_MM;
            let hole = format!("the hole at {}, {} mm", h.x_mm, h.y_mm);
            if near && d.enclosure.is_some() {
                let text = format!("{} lies over {hole}, where the enclosure is screwed together", l.name);
                tell(text, format!("move it or the hole: {} mm around its middle stay free", h.keepout_mm / 2.0));
            } else if near && l.above_mm < head - ROUNDING_MM {
                let text = format!(
                    "{} lies {} mm from the board, and the head of an M{head} screw in {hole} is {head} mm high",
                    l.name, l.above_mm
                );
                tell(text, format!("let it lie {head} mm from the board, or move it or the hole"));
            }
        }
        for other in &b.bodies[..n] {
            let (high, low) = (l.top_mm().min(other.top_mm()), l.above_mm.max(other.above_mm));
            // Side by side they may touch.
            let (w, h, z) = other.size_mm;
            let least = LooseBody { size_mm: (w - TOUCH_MM, h - TOUCH_MM, z), ..other.clone() };
            if l.side == other.side && high > low + ROUNDING_MM && plan.distance(&place::loose(&least)) <= 0.0 {
                let text = format!("{} and {} lie in the same place", other.name, l.name);
                tell(text, format!("move one of them, or let it lie {} mm from the board", other.top_mm()));
            }
        }
        if let Some(e) = &d.enclosure {
            let inside = place::outline(b, -e.gap_mm);
            let out_by = l.corners().into_iter().map(|p| inside.distance_to(p)).fold(0.0, f64::max);
            if out_by > ROUNDING_MM {
                let by = (out_by * 10.0).ceil() / 10.0;
                let text = format!("{} reaches {by} mm into the wall of the enclosure", l.name);
                tell(text, "move or turn it, make the board larger, or write a larger `gap` in `enclosure`".into());
            }
        }
    }
}
