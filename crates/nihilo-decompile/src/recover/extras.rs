//! What a board shows beside its parts and wires: texts, holes for screws, and how it
//! was made.

use crate::board::Board;
use crate::geometry::distance;
use crate::intake::{File, Kind};
use crate::lands::SCREW_MM;
use crate::library::Library;
use crate::outline::Outline;
use crate::parts::{self, Found};
use crate::silk::{self, Writing};
use crate::source::{Look, ScrewHole, Text};
use crate::wiring::Wiring;
use nihilo_geom::{Point, Rect, Shape, font};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Cutout, Diag, Diags, Face, Pad, PadKind};
use std::collections::{BTreeMap, BTreeSet};

/// What is written on both sides.
pub fn writings(board: &Board) -> Vec<Writing> {
    let of = |side: Face| board.layers.silk[side as usize].iter().flat_map(move |i| silk::read(i, side));
    Face::ALL.into_iter().flat_map(of).collect()
}

/// Whether a reading is a text, and not lines and circles that look like letters.
fn is_text(text: &str) -> bool {
    let telling = |t: &str| t.chars().filter(|c| c.is_alphanumeric() && !"Il1Oo0".contains(*c)).count();
    let word = |w: &str| w.chars().count() > 1 && telling(w) > 0;
    let marks = text.contains(['_', '|', '°', '~', '^', '`', '\\', '{', '}', '@']);
    telling(text) >= 3 || !marks && text.split(|c: char| !c.is_alphanumeric()).any(word)
}

/// Texts of the board itself: neither designators nor values, nor what is written
/// beside it.
/// `near` finds what a text on the solder side stands by.
pub fn texts(
    outline: &Outline,
    writings: &[Writing],
    found: &Found,
    near: impl Fn(&Writing) -> Option<(usize, Option<usize>)>,
    notes: &mut Diags,
) -> Vec<Text> {
    let Outline { min, width, height, .. } = *outline;
    let on_board = |w: &&Writing| (min.0..=min.0 + width).contains(&w.at.0) && (min.1..=min.1 + height).contains(&w.at.1);
    let designators = found.parts.iter().map(|p| &p.designator).chain(found.list.iter().map(|l| &l.designator));
    let listed: BTreeSet<&str> =
        designators.chain(found.list.iter().flat_map(|l| [&l.value, &l.footprint])).map(String::as_str).filter(|t| !t.is_empty()).collect();
    let says = |text: &str| listed.iter().any(|l| l.eq_ignore_ascii_case(text));
    let of_part = |w: &Writing| {
        says(&w.text)
            || listed.iter().any(|l| silk::may_say(w, l))
            // Of neighbours in a row.
            || w.text.contains(' ') && w.text.split(' ').all(says)
            // Of a part that was not found.
            || !w.exact && silk::designator(w).is_some()
    };
    let mut out = Vec::new();
    let (mut moved, mut lost): (Vec<&str>, Vec<&str>) = Default::default();
    for w in writings.iter().filter(on_board).filter(|w| !of_part(w) && (w.exact || is_text(&w.text))) {
        let near = if w.layer == Face::Bottom { near(w) } else { None };
        // Beside a part that no file names this is its name, as of a test point whose own text had to stand apart from it.
        if near.is_some_and(|(p, _)| found.parts[p].designator.is_empty()) && silk::designator(w).is_some() {
            continue;
        }
        if w.layer == Face::Bottom {
            if near.is_some() { &mut moved } else { &mut lost }.push(&w.text);
        }
        if w.layer == Face::Top || near.is_some() {
            out.push(Text { text: w.text.clone(), at: w.at, rot: w.rot, height: w.height, sure: w.exact, near });
        }
    }
    if !moved.is_empty() {
        let text = format!("the solder side says {}, which the source prints near a part there", quoted(&moved));
        notes.push(Diag::note("D020", text).help("where exactly the layout chooses: compare it with the old board"));
    }
    if !lost.is_empty() {
        let text = format!("the solder side says {}, where no part stands that a text could be near to", quoted(&lost));
        notes
            .push(Diag::warning("D020", text).help("`text .. at` prints on the component side; give the text a place there if it matters"));
    }
    let unsure: Vec<&str> = out.iter().filter(|t| !t.sure).map(|t| t.text.as_str()).collect();
    if !unsure.is_empty() {
        let text = format!("the silkscreen was read as {}; its letters are not ours", quoted(&unsure));
        notes.push(Diag::note("D020", text).help("compare these texts with the old board"));
    }
    out
}

/// The part of the solder side that a text there stands by, and its pin if it is about one pad.
pub fn beside(w: &Writing, board: &Board, found: &Found, library: &Library) -> Option<(usize, Option<usize>)> {
    /// From the text to the pads of a part. Its body may reach beyond them.
    const NEAR_MM: f64 = 5.0;
    /// From the text to the pad that it names.
    const NAMES_MM: f64 = 1.5;
    let text = Shape::rect(w.at, (font::width(&w.text) * w.height, w.height), w.rot, 0.0);
    let pads = |p: usize| {
        let part = &found.parts[p];
        let pattern = library.types[part.ty].footprint(part.footprint);
        pattern.pads.iter().zip(&part.fit.lands).filter_map(|(pad, land)| Some((pad, &board.lands.pads[(*land)?])))
    };
    let around = |p: usize| {
        let r = Rect::around(pads(p).flat_map(|(_, l)| l.ring.iter().copied()))?;
        Some(Shape::rect(r.middle(), (r.max.0 - r.min.0, r.max.1 - r.min.1), 0.0, 0.0).distance(&text))
    };
    let below = (0..found.parts.len()).filter(|p| found.parts[*p].fit.layer == Face::Bottom);
    let (p, off) = below.filter_map(|p| Some((p, around(p)?))).min_by(|a, b| a.1.total_cmp(&b.1))?;
    if off > NEAR_MM {
        return None;
    }
    // The name of a pin with a hole is printed on the component side.
    let named = |pad: &Pad| {
        let pin = library.types[found.parts[p].ty].def.pins.iter().position(|pin| pin.pads.contains(&pad.num));
        pin.filter(|_| pad.kind != PadKind::Tht)
    };
    let mut by_pin: Vec<(f64, Option<usize>)> =
        pads(p).map(|(pad, l)| (Shape::convex(l.ring.clone()).distance(&text), named(pad))).collect();
    by_pin.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (nearest, pin) = by_pin[0];
    let next = by_pin.iter().find(|o| o.1 != pin).map_or(f64::INFINITY, |o| o.0);
    Some((p, pin.filter(|_| nearest < NAMES_MM && next > nearest + 0.5)))
}

/// The height that most letters of the texts have. The language has one for all.
pub fn letters(texts: &[Text], notes: &mut Diags) -> Option<f64> {
    const USUAL: f64 = 1.0;
    let step = |t: &Text| (t.height * 20.0).round() as i64;
    let mut count: BTreeMap<i64, usize> = BTreeMap::new();
    texts.iter().for_each(|t| *count.entry(step(t)).or_default() += t.text.chars().count());
    // Smaller ones than the usual do not print well.
    let most = count.iter().rev().max_by_key(|(_, n)| **n).map_or(USUAL, |(h, _)| *h as f64 / 20.0).max(USUAL);
    let others: Vec<&str> = texts.iter().filter(|t| (t.height - most).abs() > 0.15 * most).map(|t| t.text.as_str()).collect();
    if !others.is_empty() {
        let text = format!("{} had letters of another height; the language has one for all, here {most} mm", quoted(&others));
        notes.push(Diag::note("D020", text));
    }
    (most != USUAL).then_some(most)
}

/// `"REV A", "24V" and 3 more`
fn quoted(texts: &[&str]) -> String {
    let shown: Vec<String> = texts.iter().take(5).map(|t| format!("{t:?}")).collect();
    let more = texts.len() - shown.len();
    if more == 0 { shown.join(", ") } else { format!("{} and {more} more", shown.join(", ")) }
}

/// Holes without copper that no part has: for screws, as far as the language knows
/// their size, and others, which are cut out.
pub fn screw_holes(board: &Board, found: &Found, notes: &mut Diags) -> (Vec<ScrewHole>, Vec<Cutout>) {
    const SIZES: [(&str, f64); 3] = [("M2", 2.2), ("M2.5", 2.7), ("M3", 3.2)];
    let used: BTreeSet<usize> = found.parts.iter().flat_map(|p| p.fit.holes.iter().copied()).collect();
    let (mut out, mut cut) = (Vec::new(), Vec::new());
    let min = board.outline.min;
    let bare = board.holes.iter().enumerate().filter(|(i, h)| !used.contains(i) && is_screw_hole(board, *i, h.plated));
    for h in bare.map(|(_, h)| h).chain(&board.outline.holes) {
        let at = crate::search::middle(h);
        let place = |at: Point| format!("{:.2}, {:.2} mm", at.0 - min.0, at.1 - min.1);
        let shown = place(at);
        if out.iter().any(|o: &ScrewHole| distance(o.at, at) < 0.05) {
            continue;
        }
        if let Some(o) = out.iter().find(|o| distance(o.at, at) < h.diameter) {
            let text = format!("the holes at {} and {shown} overlap", place(o.at));
            notes.push(Diag::warning("D007", text).help("one of them may be damaged in the files, or be of another version of the board"));
        }
        let nearest = SIZES.iter().min_by(|a, b| (a.1 - h.diameter).abs().total_cmp(&(b.1 - h.diameter).abs())).expect("three sizes");
        let off = (nearest.1 - h.diameter).abs();
        if (distance(h.from, h.to) > 0.01 || off > 0.35) && h.plated != Some(true) && h.diameter >= Cutout::CUTTER_MM {
            let (d, long) = ((h.to.0 - h.from.0, h.to.1 - h.from.1), distance(h.from, h.to));
            let rot_deg = if long > 0.01 { d.1.atan2_(d.0).to_degrees().rem_euclid(180.0) } else { 0.0 };
            cut.push(Cutout {
                x_mm: at.0 - min.0,
                y_mm: at.1 - min.1,
                w_mm: h.diameter + if long > 0.01 { long } else { 0.0 },
                h_mm: h.diameter,
                corner_mm: h.diameter / 2.0,
                rot_deg,
            });
            continue;
        }
        if distance(h.from, h.to) > 0.01 || off > 0.35 {
            let size = if distance(h.from, h.to) > 0.01 {
                format!("slot of {:.2} mm", h.diameter)
            } else {
                format!("hole of {:.2} mm", h.diameter)
            };
            let text = format!("the {size} at {shown} has no counterpart in the language and is left out");
            notes.push(Diag::warning("D008", text).help("`hole` knows M2, M2.5 and M3, and `cutout` begins at 1 mm"));
            continue;
        }
        if off > 0.06 {
            let text = format!("the hole of {:.2} mm at {shown} becomes one for {}, {} mm wide", h.diameter, nearest.0, nearest.1);
            notes.push(Diag::note("D008", text));
        }
        out.push(ScrewHole { size: nearest.0, at });
    }
    (out, cut)
}

/// Holes without plating in copper: whatever goes through them touches it, and may
/// join nets that are to be kept apart.
pub fn pierced(board: &Board, found: &Found, library: &Library, wiring: &Wiring, notes: &mut Diags) {
    let pin_on = parts::pin_on(board, found, library);
    let name = |(p, pin): (usize, usize)| {
        let net = wiring.of[p][pin].and_then(|n| wiring.nets[n].name.clone());
        net.unwrap_or_else(|| format!("{}.{}", found.parts[p].designator, library.types[found.parts[p].ty].def.pins[pin].name))
    };
    let min = board.outline.min;
    for h in board.holes.iter().filter(|h| h.plated == Some(false)) {
        let mut nets: Vec<String> = board.nets.of_hole(h).iter().filter_map(|n| pin_on.get(n)).map(|at| name(*at)).collect();
        nets.sort();
        nets.dedup();
        let at = crate::search::middle(h);
        let place = format!("the hole of {:.2} mm at {:.2}, {:.2} mm", h.diameter, at.0 - min.0, at.1 - min.1);
        let help = "a hole without plating needs copper to stay away from it; look at this place on the old board";
        match nets.len() {
            0 => {}
            1 => notes.push(Diag::note("D007", format!("{place} has no plating but touches the copper of {}", nets[0])).help(help)),
            _ => {
                let text = format!("{place} has no plating but touches the copper of {}, which it does not join", nets.join(" and "));
                notes.push(Diag::warning("D007", text).help(help));
            }
        }
    }
}

fn is_screw_hole(board: &Board, i: usize, plated: Option<bool>) -> bool {
    let in_pad = board.lands.pads.iter().any(|l| l.hole == Some(i));
    let via = board.lands.vias.contains(&i);
    // A plated hole without any copper is no via.
    let bare_via = via && board.holes[i].diameter > SCREW_MM && board.nets.of_hole(&board.holes[i]).is_empty();
    !in_pad && (plated == Some(false) || !via || bare_via)
}

/// Thickness, colour and finish from the job file.
pub fn look(files: &[File]) -> Look {
    let mut out = Look::default();
    for f in files.iter().filter(|f| f.kind == Kind::Job) {
        let after = |key: &str| {
            f.text.find(&format!("\"{key}\"")).map(|i| f.text[i + key.len() + 2..].trim_start_matches([':', ' ', '\t', '\r', '\n']))
        };
        let word =
            |key: &str| after(key).and_then(|t| t.strip_prefix('"')).and_then(|t| t.split('"').next()).unwrap_or("").to_ascii_lowercase();
        let thickness =
            after("BoardThickness").and_then(|t| t.split(|c: char| !c.is_ascii_digit() && c != '.').next()?.parse::<f64>().ok());
        out.thickness = thickness.filter(|t| (0.4..=3.2).contains(t));
        out.finish = match word("Finish") {
            w if w.contains("enig") => Some("enig"),
            w if w.contains("hal lead-free") || w.contains("hasl lead-free") => Some("hasl"),
            w if w.contains("hal snpb") || w.contains("hasl") => Some("leaded-hasl"),
            _ => None,
        };
        let mask = f.text.find("\"SolderMask\"").map(|i| f.text[i..].to_ascii_lowercase());
        let color = mask.as_deref().and_then(|m| m.split("\"color\"").nth(1)?.split('"').nth(1));
        out.color = nihilo_ir::MASK_COLORS.iter().copied().find(|c| Some(*c) == color);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::Listed;

    #[test]
    fn drawings_are_no_texts() {
        for text in ["_ I", "II I", "_ |", "°e", "O", "10", "", "|| _ X"] {
            assert!(!is_text(text), "{text}");
        }
        for text in ["IN", "TX", "5V", "GND", "REV_A2", "Relay 1"] {
            assert!(is_text(text), "{text}");
        }
    }

    #[test]
    fn values_are_no_texts_of_the_board() {
        let writing = |readings: &[&str], y: f64| Writing {
            text: readings.iter().map(|r| r.chars().next().unwrap()).collect(),
            at: (5.0, y),
            rot: 0.0,
            height: 1.0,
            layer: Face::Top,
            exact: false,
            readings: readings.iter().map(|r| r.chars().collect()).collect(),
        };
        let written =
            [writing(&["5S", "U", "P", "P", "4", "0O"], 1.0), writing(&["5S", "P", "A", "R", "E"], 2.0), writing(&["R", "1"], 3.0)];
        let listed = Listed { designator: "P3".into(), value: "SUPP40".into(), ..Default::default() };
        let found = Found { parts: Vec::new(), list: vec![listed] };
        let outline = Outline {
            min: (0.0, 0.0),
            width: 10.0,
            height: 10.0,
            corner: 0.0,
            corners: Vec::new(),
            cutouts: Vec::new(),
            holes: Vec::new(),
        };
        let texts = texts(&outline, &written, &found, |_| None, &mut Diags::default());
        assert_eq!(texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["5PARE"]);
    }
}
