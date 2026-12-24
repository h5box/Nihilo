//! Ears on the floor, to screw the case onto something.

use super::{AIR_MM, Case};
use crate::device::{self, tenth};
use nihilo_geom::exact::{self, Area, circle};

/// Thinner ones would bend under the head of a screw. An estimate.
const THICK_MM: f64 = 3.0;

impl Case<'_> {
    /// Adds them, level with the floor so that the base still lies flat in the printer, and
    /// gives their plan.
    pub(super) fn ears(&mut self) -> Vec<Area> {
        let Some(ears) = self.spec.ears.clone() else { return Vec::new() };
        let (hole, radius) = (ears.hole_mm / 2.0, ears.radius_mm());
        let wall = self.spec.gap_mm + self.spec.wall_mm;
        let out = wall + ears.middle_mm();
        let (floor, low) = (self.base.inside, self.base.outside);
        let top = floor.min(low - THICK_MM);
        let mut plan = Vec::new();
        for side in &ears.sides {
            let length = self.length_of(*side);
            // The straight part of the wall, between the round corners.
            let ends = (self.spec.corner_mm - wall + radius, length + wall - self.spec.corner_mm - radius);
            let middles = if ends.1 - ends.0 >= 3.0 * radius { vec![ends.0, ends.1] } else { vec![length / 2.0] };
            for at in middles {
                let along = (at - radius, at + radius);
                if ends.1 < ends.0 {
                    let message = format!("the case is too short for an ear with a hole of {} mm", ears.hole_mm);
                    self.refuse(None, message, "give `ears` a smaller hole or a longer side, or make `corner` smaller".into());
                    return plan;
                }
                let clash = self.ways.iter().find(|w| {
                    let beside = w.along.0 < along.1 + AIR_MM && w.along.1 > along.0 - AIR_MM;
                    w.side == *side && beside && self.base.height(w.z.0) > top - AIR_MM
                });
                if let Some(w) = clash {
                    let lower = tenth(self.spec.below_mm + self.base.height(w.z.0) - top + AIR_MM);
                    let message = format!("the plug of {} would hit an ear of the case", self.d.parts[w.part].path);
                    let help = format!("write `below {lower}mm` in `enclosure`, or put the ears on other sides");
                    self.refuse(Some(w.part), message, help);
                    continue;
                }
                let end = device::spot_beside(self.d, *side, at, out);
                let shape = |from: f64| {
                    let whole = exact::union(&[device::patch(self.d, *side, along, (from, out))], &[circle(end, radius)]);
                    exact::subtract(&whole, &[circle(end, hole)])
                };
                let (inner, outer) = (shape(self.spec.gap_mm), shape(wall));
                self.base.add(floor, low, &inner);
                // Above the floor nothing goes back into an opening of the wall.
                self.base.add(top, floor, &outer);
                plan.extend(inner);
            }
        }
        plan
    }
}
