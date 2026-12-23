//! What a board shows beside its parts and wires: texts, holes for screws, and how it
//! was made.

use crate::board::Board;
use crate::geometry::distance;
use crate::intake::{File, Kind};
use crate::library::Library;
use crate::outline::Outline;
use crate::parts::Found;
use crate::silk::{self, Writing};
use crate::source::{Look, ScrewHole, Text};
use crate::wiring::Wiring;
use nihilo_ir::{Diag, Diags, Layer};
use std::collections::{BTreeMap, BTreeSet};

/// What is written on both sides.
pub fn writings(board: &Board) -> Vec<Writing> {
    let of = |side: Layer| board.layers.silk[side as usize].iter().flat_map(move |i| silk::read(i, side));
    Layer::ALL.into_iter().flat_map(of).collect()
}

/// Whether a reading is a text, and not lines and circles that look like letters.
fn is_text(text: &str) -> bool {
    let telling = text.chars().filter(|c| c.is_alphanumeric() && !"Il1Oo0".contains(*c)).count();
    let marks = text.chars().filter(|c| "_|°~^`".contains(*c)).count();
    telling >= if marks > 0 { 3 } else { 1 }
}

/// Texts of the board itself: neither designators nor values, nor what is written
/// beside it.
pub fn texts(board: &Board, writings: &[Writing], found: &Found, notes: &mut Diags) -> Vec<Text> {
    let Outline { min, width, height, .. } = board.outline;
    let on_board = |w: &&Writing| (min.0..=min.0 + width).contains(&w.at.0) && (min.1..=min.1 + height).contains(&w.at.1);
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let designators = || found.parts.iter().map(|p| &p.designator).chain(found.list.iter().map(|l| &l.designator));
    let says =
        |text: &str| designators().any(|d| same(d, text)) || found.list.iter().any(|l| same(&l.value, text) || same(&l.footprint, text));
    let of_part = |w: &Writing| {
        says(&w.text)
            || designators().any(|d| silk::may_say(w, d))
            // Of neighbours in a row.
            || w.text.contains(' ') && w.text.split(' ').all(says)
            // Of a part that was not found.
            || !w.exact && silk::designator(w).is_some()
    };
    let mut out = Vec::new();
    let mut below: Vec<&str> = Vec::new();
    for w in writings.iter().filter(on_board).filter(|w| !of_part(w) && (w.exact || is_text(&w.text))) {
        if w.layer == Layer::Bottom {
            below.push(&w.text);
        } else {
            out.push(Text { text: w.text.clone(), at: w.at, rot: w.rot, height: w.height, sure: w.exact });
        }
    }
    if !below.is_empty() {
        let text = format!("the solder side says {}, which the language has no word for", quoted(&below));
        notes.push(Diag::warning("D020", text).help("`text` prints on the component side; give the text a place there if it matters"));
    }
    let unsure: Vec<&str> = out.iter().filter(|t| !t.sure).map(|t| t.text.as_str()).collect();
    if !unsure.is_empty() {
        let text = format!("the silkscreen was read as {}; its letters are not ours", quoted(&unsure));
        notes.push(Diag::note("D020", text).help("compare these texts with the old board"));
    }
    out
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
/// their size.
pub fn screw_holes(board: &Board, found: &Found, notes: &mut Diags) -> Vec<ScrewHole> {
    const SIZES: [(&str, f64); 3] = [("M2", 2.2), ("M2.5", 2.7), ("M3", 3.2)];
    let used: BTreeSet<usize> = found.parts.iter().flat_map(|p| p.fit.holes.iter().copied()).collect();
    let mut out = Vec::new();
    let Outline { min, .. } = board.outline;
    let bare = board.holes.iter().enumerate().filter(|(i, h)| !used.contains(i) && is_screw_hole(board, *i, h.plated));
    for h in bare.map(|(_, h)| h).chain(&board.outline.holes) {
        let at = crate::search::middle(h);
        let shown = format!("{:.2}, {:.2} mm", at.0 - min.0, at.1 - min.1);
        if out.iter().any(|o: &ScrewHole| distance(o.at, at) < 0.05) {
            continue;
        }
        let nearest = SIZES.iter().min_by(|a, b| (a.1 - h.diameter).abs().total_cmp(&(b.1 - h.diameter).abs())).expect("three sizes");
        let off = (nearest.1 - h.diameter).abs();
        if distance(h.from, h.to) > 0.01 || off > 0.35 {
            let size = if distance(h.from, h.to) > 0.01 {
                format!("slot of {:.2} mm", h.diameter)
            } else {
                format!("hole of {:.2} mm", h.diameter)
            };
            let text = format!("the {size} at {shown} has no counterpart in the language and is left out");
            notes.push(Diag::warning("D008", text).help("`hole` knows M2, M2.5 and M3"));
            continue;
        }
        if off > 0.06 {
            let text = format!("the hole of {:.2} mm at {shown} becomes one for {}, {} mm wide", h.diameter, nearest.0, nearest.1);
            notes.push(Diag::note("D008", text));
        }
        out.push(ScrewHole { size: nearest.0, at });
    }
    out
}

/// Holes without plating in copper: whatever goes through them touches it, and may
/// join nets that are to be kept apart.
pub fn pierced(board: &Board, found: &Found, library: &Library, wiring: &Wiring, notes: &mut Diags) {
    // Copper by its number, with a pin on it.
    let mut pin_on: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    for (p, part) in found.parts.iter().enumerate() {
        let t = &library.types[part.ty];
        for (pad, land) in t.footprint(part.footprint).pads.iter().zip(&part.fit.lands) {
            let copper = land.and_then(|l| board.lands.pads[l].net);
            let pin = t.def.pins.iter().position(|pin| pin.pads.contains(&pad.num));
            if let (Some(copper), Some(pin)) = (copper, pin) {
                pin_on.entry(copper).or_insert((p, pin));
            }
        }
    }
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
    let bare_via = via && board.holes[i].diameter > 1.5 && board.nets.of_hole(&board.holes[i]).is_empty();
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

    #[test]
    fn drawings_are_no_texts() {
        for text in ["_ I", "II I", "_ |", "°e", "O", "10", "", "|| _ X"] {
            assert!(!is_text(text), "{text}");
        }
        for text in ["IN", "TX", "5V", "GND", "REV_A2", "Relay 1"] {
            assert!(is_text(text), "{text}");
        }
    }
}
