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
use nihilo_geom::Point;
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Cutout, Diag, Diags, Face, PadKind};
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

/// How far from a bottom-side part or its pads a solder-side text may sit (`nihilo-fab`'s reach).
const BOTTOM_TEXT_REACH_MM: f64 = 10.0;
/// Margin by which one pin's pad must stand closer than any other pin's pad on the same part
/// before a solder-side text is bound to that pin (`near PART.PIN`).
const PIN_TIE_MM: f64 = 0.15;

/// Nearest bottom-side part (and its nearest surface-mount pin, if one pad stands clearly closest)
/// within reach of a solder-side text.
fn nearest_bottom(w: &Writing, lands: &[crate::lands::Land], found: &Found, library: &Library) -> Option<(usize, Option<usize>)> {
    let reach = BOTTOM_TEXT_REACH_MM + 0.4 * w.height * w.text.chars().count() as f64;
    let far_from = |p: &parts::Part| {
        let pads = p.fit.lands.iter().flatten().filter_map(|&l| lands.get(l).map(|land| distance(w.at, land.at)));
        pads.fold(distance(w.at, p.fit.at), f64::min)
    };
    let (part, _) = found
        .parts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.fit.layer == Face::Bottom)
        .map(|(i, p)| (i, far_from(p)))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)))?;
    let p = &found.parts[part];
    let pin = library.types.get(p.ty).and_then(|t| {
        let fp = t.footprint(p.footprint);
        let mut by_pin: BTreeMap<usize, (f64, bool)> = BTreeMap::new();
        for (pad, land) in fp.pads.iter().zip(&p.fit.lands) {
            if pad.kind == PadKind::Npth {
                continue;
            }
            let Some(land) = land.and_then(|l| lands.get(l)) else { continue };
            let Some(pin_idx) = t.def.pins.iter().position(|pin| pin.pads.contains(&pad.num)) else { continue };
            let d = distance(w.at, land.at);
            let tht = pad.kind == PadKind::Tht;
            by_pin
                .entry(pin_idx)
                .and_modify(|(best, is_tht)| {
                    *best = best.min(d);
                    *is_tht |= tht;
                })
                .or_insert((d, tht));
        }
        // Through-hole pin labels print on the component side (`surface::pin_face`), so only
        // surface-mount pins keep a solder-side text on the bottom.
        let mut pins: Vec<(usize, f64, bool)> = by_pin.into_iter().map(|(i, (d, tht))| (i, d, tht)).collect();
        pins.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let (best_pin, best_d, best_tht) = *pins.first()?;
        if best_tht {
            return None;
        }
        let second_d = pins.get(1).map_or(f64::INFINITY, |(_, d, _)| *d);
        (second_d - best_d > PIN_TIE_MM).then_some(best_pin)
    });
    Some((part, pin))
}

/// Texts of the board itself: neither designators nor values, nor what is written
/// beside it.
pub fn texts(
    outline: &Outline,
    lands: &[crate::lands::Land],
    writings: &[Writing],
    found: &Found,
    library: &Library,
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
    let mut below: Vec<&str> = Vec::new();
    for w in writings.iter().filter(on_board).filter(|w| !of_part(w) && (w.exact || is_text(&w.text))) {
        if w.layer == Face::Bottom {
            if let Some(target) = nearest_bottom(w, lands, found, library) {
                out.push(Text { text: w.text.clone(), at: w.at, rot: w.rot, height: w.height, sure: w.exact, near: Some(target) });
            } else {
                below.push(&w.text);
            }
        } else {
            out.push(Text { text: w.text.clone(), at: w.at, rot: w.rot, height: w.height, sure: w.exact, near: None });
        }
    }
    let moved: Vec<&str> = out.iter().filter(|t| t.near.is_some()).map(|t| t.text.as_str()).collect();
    if !moved.is_empty() {
        let (is, its) = if moved.len() == 1 { ("is", "its") } else { ("are", "their") };
        let text = format!("{} on the solder side {is} written with `near`, so {its} place on the old board is not kept", quoted(&moved));
        notes.push(
            Diag::note("D020", text).help(
                "`text ... at` prints on the component side only; a new board places solder-side texts afresh beside the part or pin",
            ),
        );
    }
    if !below.is_empty() {
        let text = format!("the solder side says {}, with no part there to put it beside", quoted(&below));
        notes.push(
            Diag::warning("D020", text).help(
                "`text ... at` prints on the component side; `text ... near PART` or `near PART.PIN` prints on the solder side beside a part there",
            ),
        );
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
        let library = Library::new(&nihilo_lang::Project::detached(), &mut Diags::default());
        let texts = texts(&outline, &[], &written, &found, &library, &mut Diags::default());
        assert_eq!(texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["5PARE"]);
    }

    #[test]
    fn solder_side_text_near_bottom_part_and_pin() {
        let library = Library::new(&nihilo_lang::Project::detached(), &mut Diags::default());
        let ty = library.types.iter().position(|t| t.def.name == "Led" && t.def.pins.len() == 2).expect("Led in library");
        let fp = library.types[ty].footprint(0);
        assert_eq!(fp.pads.len(), 2);
        let land = |at: Point| crate::lands::Land {
            at,
            layer: Face::Bottom,
            hole: None,
            ring: Vec::new(),
            form: crate::lands::Measured { shape: nihilo_ir::PadShape::Rect, w: 0.8, h: 0.9, rot: 0.0, error: 0.0 },
            net: None,
            paste: true,
            label: Default::default(),
        };
        let lands = [land((9.2, 10.0)), land((10.8, 10.0))];
        let outline = Outline {
            min: (0.0, 0.0),
            width: 50.0,
            height: 30.0,
            corner: 0.0,
            corners: Vec::new(),
            cutouts: Vec::new(),
            holes: Vec::new(),
        };
        let bottom_part = parts::Part {
            designator: "D1".into(),
            listed: None,
            ty,
            footprint: 0,
            rows: Vec::new(),
            fit: crate::search::Fit {
                at: (10.0, 10.0),
                rot: 0.0,
                layer: Face::Bottom,
                lands: vec![Some(0), Some(1)],
                holes: Vec::new(),
                off: 0.0,
            },
            certain: true,
            turnable: false,
            side_assumed: false,
            by_pads: false,
        };
        let make = |text: &str, at: Point| Writing {
            text: text.into(),
            at,
            rot: 0.0,
            height: 1.0,
            layer: Face::Bottom,
            exact: true,
            readings: text.chars().map(|c| vec![c]).collect(),
        };
        let found = Found { parts: vec![bottom_part], list: Vec::new() };
        let written = [make("+", (9.2, 11.5)), make("BOT", (10.0, 11.5)), make("FAR", (45.0, 25.0))];
        let mut notes = Diags::default();
        let out = texts(&outline, &lands, &written, &found, &library, &mut notes);
        let pin0 = library.types[ty].def.pins.iter().position(|pin| pin.pads.contains(&fp.pads[0].num)).expect("pad 0 pin");
        assert_eq!(out.len(), 2);
        assert_eq!((out[0].text.as_str(), out[0].near), ("+", Some((0, Some(pin0)))));
        assert_eq!((out[1].text.as_str(), out[1].near), ("BOT", Some((0, None))));
        assert_eq!(notes.0.len(), 2, "{notes:?}");
        assert_eq!((notes.0[0].code.as_str(), notes.0[0].severity), ("D020", nihilo_ir::Severity::Note));
        assert!(notes.0[0].message.contains("place"), "{}", notes.0[0].message);
        assert_eq!((notes.0[1].code.as_str(), notes.0[1].severity), ("D020", nihilo_ir::Severity::Warning));
        assert!(notes.0[1].message.contains("\"FAR\""), "{}", notes.0[1].message);
        assert!(notes.0[1].help.as_deref().is_some_and(|h| h.contains("near PART.PIN")), "{:?}", notes.0[1].help);

        // A bottom-side through-hole part must stay `near PART` (not `near PART.PIN`), because
        // `surface::pin_face` prints through-hole pin names on the component side.
        let tht_ty = library.types.iter().position(|t| t.def.name == "Header4").expect("Header4 in library");
        let tht_lands = [land((20.0, 10.0)), land((20.0, 12.54)), land((20.0, 15.08)), land((20.0, 17.62))];
        let tht_part = parts::Part {
            designator: "J1".into(),
            listed: None,
            ty: tht_ty,
            footprint: 0,
            rows: Vec::new(),
            fit: crate::search::Fit {
                at: (20.0, 13.81),
                rot: 0.0,
                layer: Face::Bottom,
                lands: vec![Some(0), Some(1), Some(2), Some(3)],
                holes: Vec::new(),
                off: 0.0,
            },
            certain: true,
            turnable: false,
            side_assumed: false,
            by_pads: false,
        };
        let tht_out = texts(
            &outline,
            &tht_lands,
            &[make("LINK", (20.0, 8.5))],
            &Found { parts: vec![tht_part], list: Vec::new() },
            &library,
            &mut Diags::default(),
        );
        assert_eq!(tht_out.len(), 1);
        assert_eq!(tht_out[0].near, Some((0, None)));
    }
}
