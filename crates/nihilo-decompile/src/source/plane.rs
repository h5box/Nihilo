//! The `board` of the source: outline, holes, places and texts.

use super::Sheet;
use crate::geometry::to_ring;
use nihilo_geom::Point;
use nihilo_ir::{Cutout, DesignRules, Face};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// Properties of the bare board, where the files tell them.
#[derive(Clone, Debug, Default)]
pub struct Look {
    pub thickness: Option<f64>,
    pub color: Option<&'static str>,
    pub finish: Option<&'static str>,
    /// Height of the letters on the silkscreen, unless it is the usual one.
    pub letters: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScrewHole {
    pub size: &'static str,
    pub at: Point,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub text: String,
    pub at: Point,
    pub rot: f64,
    pub height: f64,
    /// Read without a doubt.
    pub sure: bool,
    /// Part (and pin, if a pad is what stands nearest) on the solder side that this text belongs
    /// beside, if printed on the bottom.
    pub near: Option<(usize, Option<usize>)>,
}

/// Millimetres with at most three decimals.
pub fn mm(v: f64) -> String {
    let v = (v * 1000.0).round() / 1000.0;
    format!("{}mm", v + 0.0)
}

fn deg(v: f64) -> String {
    let v = (v * 1000.0).round() / 1000.0;
    format!("{}deg", v.rem_euclid(360.0) + 0.0)
}

impl Sheet<'_> {
    pub(super) fn layout(&self, out: &mut String, order: &[usize]) {
        let b = &self.board.outline;
        out.push_str("    board {\n");
        self.shape(out);
        self.build(out);
        self.look(out);
        self.screws(out);
        out.push_str("        // The board has the test points it had.\n        test-points none\n\n");
        let width = self.names.parts.iter().map(String::len).max().unwrap_or(0);
        for p in order {
            let part = &self.found.parts[*p];
            let (x, y) = (part.fit.at.0 - b.min.0, part.fit.at.1 - b.min.1);
            let rot = if (part.fit.rot).rem_euclid(360.0) == 0.0 { String::new() } else { format!(" rot {}", deg(part.fit.rot)) };
            let _ = writeln!(out, "        place {:width$} at {} {}{rot}", self.names.parts[*p], mm(x), mm(y));
        }
        let below: Vec<&usize> = order.iter().filter(|p| self.found.parts[**p].fit.layer == Face::Bottom).collect();
        if !below.is_empty() {
            out.push_str("\n        // On the solder side.\n");
            for p in below {
                let _ = writeln!(out, "        place {} bottom", self.names.parts[*p]);
            }
        }
        if !self.texts.is_empty() {
            out.push('\n');
        }
        for t in &self.texts {
            let text = t.text.replace('\\', "\\\\").replace('"', "\\\"");
            let doubt = if t.sure { "" } else { "    // ASSUMED: read from the drawing of its letters" };
            if let Some((part, pin)) = t.near {
                let target = match pin {
                    Some(pin) => format!("{}.{}", self.names.parts[part], super::path_pin(&self.def(part).pins[pin].name)),
                    None => self.names.parts[part].clone(),
                };
                let _ = writeln!(out, "        text \"{text}\" near {target}{doubt}");
            } else {
                let rot = if t.rot == 0.0 { String::new() } else { format!(" rot {}", deg(t.rot)) };
                let _ = writeln!(out, "        text \"{text}\" at {} {}{rot}{doubt}", mm(t.at.0 - b.min.0), mm(t.at.1 - b.min.1));
            }
        }
        out.push_str("    }\n");
    }

    /// The outline and what is cut out of it.
    fn shape(&self, out: &mut String) {
        let b = &self.board.outline;
        let radius = |r: f64| if r == 0.0 { String::new() } else { format!(" corner {}", mm(r)) };
        if !b.corners.is_empty() {
            out.push_str("        outline {\n");
            for c in &b.corners {
                let _ = writeln!(out, "            at {} {}{}", mm(c.x_mm), mm(c.y_mm), radius(c.r_mm));
            }
            out.push_str("        }\n");
        } else if b.width == b.height && 2.0 * b.corner == b.width {
            let _ = writeln!(out, "        circle {}", mm(b.width));
        } else {
            let _ = writeln!(out, "        size {} x {}\n        corner {}", mm(b.width), mm(b.height), mm(b.corner));
        }
        for c in b.cutouts.iter().chain(&self.cutouts) {
            let at = format!("at {} {}", mm(c.x_mm), mm(c.y_mm));
            if c.is_round() {
                let _ = writeln!(out, "        cutout circle {} {at}", mm(c.w_mm));
                continue;
            }
            let rot = if c.rot_deg == 0.0 { String::new() } else { format!(" rot {}", deg(c.rot_deg)) };
            // Narrower corners than the cutter has nobody mills.
            let r = radius(c.corner_mm.max(Cutout::CUTTER_MM / 2.0));
            let _ = writeln!(out, "        cutout {} x {} {at}{r}{rot}", mm(c.w_mm), mm(c.h_mm));
        }
    }

    /// Copper inside of the board. The language fills it by itself.
    fn build(&self, out: &mut String) {
        let old = self.board.inner.len() + 2;
        if old == 2 {
            return;
        }
        let new = old.next_multiple_of(2).min(6);
        let about = if new == old { String::new() } else { format!("    // ASSUMED: the old board has {old}, which is not sold here") };
        let _ = writeln!(out, "        layers {new}{about}");
        let pin_on = crate::parts::pin_on(self.board, self.found, self.library);
        let name = |copper: &usize| {
            let net = pin_on.get(copper).and_then(|(p, pin)| self.wiring.of[*p][*pin]);
            net.and_then(|n| self.wiring.nets[n].name.as_deref()).unwrap_or("a wire without a name")
        };
        let widest = self.board.nets.widest();
        let inside = widest[1..old - 1].iter().map(|n| n.as_ref().map_or("nothing", name)).collect::<Vec<_>>();
        let _ = writeln!(out, "        // Inside, the old board has most copper of {}, from the top downwards.", inside.join(", "));
    }

    /// What the files tell of the bare board, and what the language takes for the rest.
    fn look(&self, out: &mut String) {
        // The factory presses only this for more than two layers, and puts gold on six.
        let layers = self.board.inner.len() + 2;
        let look = &Look {
            thickness: self.look.thickness.filter(|t| layers == 2 || (t - 1.6).abs() < 0.001),
            finish: if layers > 4 { Some("enig") } else { self.look.finish },
            ..self.look.clone()
        };
        if let Some(t) = self.look.thickness.filter(|_| look.thickness.is_none()) {
            let _ = writeln!(out, "        // ASSUMED: 1.6 mm thick. The old board has {} and is not sold here so.", mm(t));
        }
        let rules = [look.letters.map(|h| format!("silk-text {}", mm(h))), self.rim().map(|r| format!("edge {}", mm(r)))];
        let rules: Vec<String> = rules.into_iter().flatten().collect();
        let told = [
            look.thickness.map(|t| format!("thickness {}", mm(t))),
            look.color.map(|c| format!("color {c}")),
            look.finish.map(|f| format!("finish {f}")),
            (!rules.is_empty()).then(|| format!("rules {{ {} }}", rules.join("; "))),
        ];
        for line in told.into_iter().flatten() {
            let _ = writeln!(out, "        {line}");
        }
        let usual = [
            self.look.thickness.is_none().then_some("1.6 mm thick"),
            look.color.is_none().then_some("green"),
            look.finish.is_none().then_some("lead-free tin on the pads"),
        ];
        let usual: Vec<&str> = usual.into_iter().flatten().collect();
        if !usual.is_empty() {
            let _ = writeln!(out, "        // ASSUMED, as the files do not say: {}.", usual.join(", "));
        }
    }

    /// How near pads come to the edge of the board, if that is nearer than usual and the factory allows it.
    fn rim(&self) -> Option<f64> {
        let edge = self.board.outline.ring();
        let inside = |p: &Point| nihilo_geom::contains(&[edge.clone().into()], *p);
        let pads = self.found.parts.iter().flat_map(|p| p.fit.lands.iter().flatten()).map(|l| &self.board.lands.pads[*l]);
        let rims = pads.filter(|l| l.ring.iter().all(inside)).flat_map(|l| &l.ring).map(|p| to_ring(*p, &edge));
        let least = (rims.fold(f64::INFINITY, f64::min) * 100.0 + 0.1).floor() / 100.0;
        (DesignRules::LIMIT.edge_mm..DesignRules::default().edge_mm).contains(&least).then_some(least)
    }

    /// One statement for a hole in every corner, else each by itself.
    fn screws(&self, out: &mut String) {
        let b = &self.board.outline;
        let mut left: Vec<&ScrewHole> = self.holes.iter().collect();
        let corner = |h: &ScrewHole| {
            let (x, y) = (h.at.0 - b.min.0, h.at.1 - b.min.1);
            (x.min(b.width - x), y.min(b.height - y), x < b.width / 2.0, y < b.height / 2.0)
        };
        let mut groups: BTreeMap<(&str, i64), Vec<usize>> = BTreeMap::new();
        for (i, h) in left.iter().enumerate() {
            let (dx, dy, ..) = corner(h);
            if (dx - dy).abs() < 0.01 {
                groups.entry((h.size, (dx * 100.0).round() as i64)).or_default().push(i);
            }
        }
        for ((size, _), four) in groups {
            let sides: BTreeSet<(bool, bool)> = four.iter().map(|i| (corner(left[*i]).2, corner(left[*i]).3)).collect();
            if four.len() == 4 && sides.len() == 4 {
                let inset = corner(left[four[0]]).0;
                let _ = writeln!(out, "        screws \"{size}\" inset {}", mm(inset));
                left = left.iter().enumerate().filter(|(i, _)| !four.contains(i)).map(|(_, h)| *h).collect();
                break;
            }
        }
        for h in left {
            let _ = writeln!(out, "        hole \"{}\" at {} {}", h.size, mm(h.at.0 - b.min.0), mm(h.at.1 - b.min.1));
        }
    }
}
