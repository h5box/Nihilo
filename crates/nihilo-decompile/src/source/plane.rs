//! The `board` of the source: outline, holes, places and texts.

use super::Sheet;
use nihilo_geom::Point;
use nihilo_ir::Layer;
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
        let _ = writeln!(out, "    board {{\n        size {} x {}", mm(b.width), mm(b.height));
        let _ = writeln!(out, "        corner {}", mm(b.corner));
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
        let below: Vec<&usize> = order.iter().filter(|p| self.found.parts[**p].fit.layer == Layer::Bottom).collect();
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
            let rot = if t.rot == 0.0 { String::new() } else { format!(" rot {}", deg(t.rot)) };
            let text = t.text.replace('\\', "\\\\").replace('"', "\\\"");
            let doubt = if t.sure { "" } else { "    // ASSUMED: read from the drawing of its letters" };
            let _ = writeln!(out, "        text \"{text}\" at {} {}{rot}{doubt}", mm(t.at.0 - b.min.0), mm(t.at.1 - b.min.1));
        }
        out.push_str("    }\n");
    }

    /// What the files tell of the bare board, and what the language takes for the rest.
    fn look(&self, out: &mut String) {
        let look = &self.look;
        let told = [
            look.thickness.map(|t| format!("thickness {}", mm(t))),
            look.color.map(|c| format!("color {c}")),
            look.finish.map(|f| format!("finish {f}")),
            look.letters.map(|h| format!("rules {{ silk-text {} }}", mm(h))),
        ];
        for line in told.into_iter().flatten() {
            let _ = writeln!(out, "        {line}");
        }
        let usual = [
            look.thickness.is_none().then_some("1.6 mm thick"),
            look.color.is_none().then_some("green"),
            look.finish.is_none().then_some("lead-free tin on the pads"),
        ];
        let usual: Vec<&str> = usual.into_iter().flatten().collect();
        if !usual.is_empty() {
            let _ = writeln!(out, "        // ASSUMED, as the files do not say: {}.", usual.join(", "));
        }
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
