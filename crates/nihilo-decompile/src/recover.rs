//! Puts the project together and compiles it, to see that it says what the board
//! says.

use crate::board::Board;
use crate::firmware;
use crate::geometry::distance;
use crate::intake::{File, Kind};
use crate::library::Library;
use crate::modules::{self, Placed};
use crate::outline::Outline;
use crate::packages;
use crate::parts::{self, Found, own::pin_name, some};
use crate::silk::{self, Writing};
use crate::source::{self, Look, ScrewHole, Sheet, Text};
use crate::tables;
use crate::wiring::{self, Wiring};
use nihilo_ir::{Design, Diag, Diags, Layer, PinKind, Severity};
use nihilo_lang::{Package, Project, Registry, compile};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

type Files = Vec<(String, Vec<u8>)>;

pub const MAIN: &str = "hw/main.nhl";
const FIRMWARE: &str = "fw/firmware.bin";

pub fn project(files: &[File], registry: &Registry, notes: &mut Diags) -> Result<Files, Diags> {
    let board = Board::from_files(files, notes)?;
    let mut base = Project::detached();
    base.registry = registry.clone();
    let mut library = Library::new(&base, notes);
    let writings = writings(&board);
    let found = parts::find(&board, tables::read(files, notes), &writings, &mut library, notes);
    strangers(&found, &library, notes);
    let wiring = wiring::wire(&board, &found, &library, notes);
    pierced(&board, &found, &library, &wiring, notes);
    own_grounds(&found, &mut library, &wiring);
    let image = firmware::find(files, notes);
    let title = title(&board, files);
    let modules = modules::find(&base, &library, &found, &wiring);
    let texts = texts(&writings, &found, notes);
    let look = Look { letters: letters(&texts, notes), ..look(files) };
    let mut sheet = Sheet {
        holes: screw_holes(&board, &found, notes),
        texts,
        look,
        names: source::names(&found, &library, &modules),
        modules,
        firmware: image.is_some(),
        insist: BTreeSet::new(),
        board: &board,
        found: &found,
        library: &library,
        wiring: &wiring,
        title: title.clone(),
    };
    let mut out = own_packages(&found, &library);
    base.manifest.device.name = title.to_ascii_lowercase();
    for (path, files) in &out {
        let files = files.iter().map(|(n, t)| (n.clone(), Cow::Owned(t.clone().into_bytes()))).collect();
        base.registry.insert(Package { path: path.clone(), files });
    }
    let review = loop {
        base.overlay.insert(MAIN.into(), sheet.text());
        let review = Review::of(&base, &sheet);
        if !improve(&mut sheet, &review) {
            break review;
        }
    };
    review.tell(&sheet, notes);
    let mut project: Files = Vec::new();
    let manifest = manifest(&base.manifest.device.name, image.is_some());
    project.push(("nihilo.toml".into(), manifest.into_bytes()));
    project.push((MAIN.into(), sheet.text().into_bytes()));
    for (path, files) in std::mem::take(&mut out) {
        project.extend(files.into_iter().map(|(n, t)| (format!("packages/{path}/{n}"), t.into_bytes())));
    }
    if let Some(i) = image {
        let text = format!("{} was taken along as the firmware; that it belongs to this board is an assumption", i.from);
        notes.push(Diag::note("D016", text));
        project.push((FIRMWARE.into(), i.data));
    }
    Ok(project)
}

/// Another way to say what the compiler did not take as it was meant. False if there
/// is none.
fn improve(sheet: &mut Sheet, review: &Review) -> bool {
    let foreign = |m: &Placed| m.parts.iter().any(|(p, _)| review.others.contains(p));
    let wrong = review.error.is_some() || review.difference.is_some();
    if sheet.modules.iter().any(|m| wrong || foreign(m)) {
        // A module chooses its parts by itself.
        sheet.modules.retain(|m| !wrong && !foreign(m));
        sheet.names = source::names(sheet.found, sheet.library, &sheet.modules);
        return true;
    }
    if review.others.is_empty() || !sheet.insist.is_empty() {
        return false;
    }
    // The compiler may prefer another product of the same value: then the number on
    // the list has to be named.
    sheet.insist = review.others.clone();
    true
}

fn manifest(name: &str, firmware: bool) -> String {
    let line = if firmware { format!("firmware = [\"{FIRMWARE}\"]\n") } else { String::new() };
    format!("[device]\nname = \"{name}\"\nversion = \"0.1.0\"\nhardware = \"{MAIN}\"\n{line}")
}

/// Asks for the meaning of what the registry does not know.
fn strangers(found: &Found, library: &Library, notes: &mut Diags) {
    let own = found.parts.iter().filter(|p| library.types[p.ty].own.as_ref().is_some_and(|o| o.fitted));
    let names: Vec<&str> =
        own.map(|p| if p.designator.is_empty() { library.types[p.ty].def.name.as_str() } else { &p.designator }).collect();
    let (are, their) = match names.len() {
        0 => return,
        1 => ("is not in the registry and got a package of its", "its"),
        _ => ("are not in the registry and got packages of their", "their"),
    };
    let text = format!("{} {are} own; what {their} pins do is for you to say", some(&names));
    notes.push(Diag::warning("D012", text).about(names[0]).help("answer the questions in packages/*/package.nhl from the data sheets"));
}

/// A pin of a new type that is called ground, and is on it, needs no question.
fn own_grounds(found: &Found, library: &mut Library, wiring: &Wiring) {
    let mut pins: BTreeMap<(usize, usize), bool> = BTreeMap::new();
    for (p, part) in found.parts.iter().enumerate().filter(|(_, p)| library.types[p.ty].own.is_some()) {
        for (pin, def) in library.types[part.ty].def.pins.iter().enumerate() {
            let grounded = wiring.of[p][pin].is_some() && wiring.of[p][pin] == wiring.ground;
            *pins.entry((part.ty, pin)).or_insert(true) &= grounded && wiring::is_ground(&def.name);
        }
    }
    for ((ty, pin), _) in pins.into_iter().filter(|(_, ground)| *ground) {
        library.types[ty].def.pins[pin].kind = PinKind::Ground;
    }
}

/// Files of every new type in use, by the path of its package.
fn own_packages(found: &Found, library: &Library) -> BTreeMap<String, Vec<(String, String)>> {
    let used: BTreeSet<usize> = found.parts.iter().map(|p| p.ty).collect();
    let own = used.into_iter().filter_map(|t| Some((&library.types[t], library.types[t].own.as_ref()?)));
    own.map(|(t, own)| (own.path.clone(), packages::files(t, own))).collect()
}

/// What the compiler makes of the source.
#[derive(Default)]
struct Review {
    /// Parts for which it took another product than the list.
    others: BTreeSet<usize>,
    /// The first error.
    error: Option<String>,
    added: Vec<String>,
    difference: Option<String>,
}

impl Review {
    fn of(project: &Project, sheet: &Sheet) -> Review {
        let compiled = compile(project);
        let error = compiled.diags.0.iter().find(|d| d.severity == Severity::Error);
        let mut review = Review { error: error.map(|d| format!("{} {}", d.code, d.message)), ..Default::default() };
        let Some(design) = compiled.design else { return review };
        for (p, name) in sheet.names.parts.iter().enumerate() {
            let part = &sheet.found.parts[p];
            let row = part.rows.first().map(|r| &sheet.library.types[part.ty].rows[*r]).filter(|_| part.certain);
            let (Some(row), Some(id)) = (row, design.part_by_path(name)) else { continue };
            let s = &design.parts[id].source;
            let same = if row.get("lcsc").is_empty() { s.mpn == row.get("mpn") } else { s.lcsc.as_deref() == Some(row.get("lcsc")) };
            if !same {
                review.others.insert(p);
            }
        }
        review.added = design.parts.iter().filter(|p| p.inferred.is_some()).map(|p| p.path.clone()).collect();
        review.difference = difference(&design, sheet);
        review
    }

    fn tell(&self, sheet: &Sheet, notes: &mut Diags) {
        if let Some(error) = &self.error {
            let text = format!("the source does not compile as it stands: {error}");
            notes.push(Diag::warning("D018", text).help("the board has something the language cannot say; correct the source by hand"));
        }
        if !self.added.is_empty() {
            let text = format!("compiling adds {}: a datasheet asks for it, and the board has nothing that serves", some(&self.added));
            notes.push(
                Diag::warning("D017", text).help("`nihilo check` gives the reason for each; a board like the old one would do without"),
            );
        }
        if let Some(what) = &self.difference {
            notes.push(Diag::warning("D018", format!("the source does not say the same as the board: {what}")));
        }
        let others: Vec<&str> = self.others.iter().map(|p| sheet.names.parts[*p].as_str()).collect();
        if !others.is_empty() {
            let text = format!("the compiler takes other products than the list for {}", some(&others));
            notes.push(Diag::warning("D018", text).help("compare the numbers in the new parts list with the old one"));
        }
    }
}

/// The first wire that the source has and the board has not, or the other way
/// round.
fn difference(design: &Design, sheet: &Sheet) -> Option<String> {
    let mut of_net: BTreeMap<usize, usize> = BTreeMap::new();
    for (p, name) in sheet.names.parts.iter().enumerate() {
        let Some(id) = design.part_by_path(name) else { return Some(format!("{name} is missing")) };
        for (pin, net) in sheet.wiring.of[p].iter().enumerate() {
            let theirs = design.parts[id].pins.get(pin).copied().flatten();
            let pin_name = &sheet.library.types[sheet.found.parts[p].ty].def.pins[pin].name;
            match (net, theirs) {
                (None, _) => {}
                (Some(_), None) => return Some(format!("{name}.{pin_name} is not connected")),
                (Some(ours), Some(theirs)) => {
                    if *of_net.entry(theirs).or_insert(*ours) != *ours {
                        return Some(format!("{name}.{pin_name} is on the net {}", design.nets[theirs].name));
                    }
                }
            }
        }
    }
    let mut seen: BTreeMap<usize, usize> = BTreeMap::new();
    for (theirs, ours) in of_net {
        if let Some(other) = seen.insert(ours, theirs) {
            return Some(format!("{} and {} are one net on the board", design.nets[other].name, design.nets[theirs].name));
        }
    }
    None
}

/// What is written on both sides.
fn writings(board: &Board) -> Vec<Writing> {
    let of = |side: Layer| board.layers.silk[side as usize].iter().flat_map(move |i| silk::read(i, side));
    Layer::ALL.into_iter().flat_map(of).collect()
}

/// Texts of the board itself: neither designators nor values.
fn texts(writings: &[Writing], found: &Found, notes: &mut Diags) -> Vec<Text> {
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let of_part = |w: &Writing| {
        let name = silk::designator(w);
        let known = |d: &str| same(d, &w.text) || name.as_deref().is_some_and(|n| same(d, n));
        found.parts.iter().any(|p| known(&p.designator))
            || found.list.iter().any(|l| known(&l.designator) || same(&l.value, &w.text) || same(&l.footprint, &w.text))
            // Of a part that was not found.
            || !w.exact && name.is_some()
    };
    let mut out = Vec::new();
    let mut below: Vec<&str> = Vec::new();
    for w in writings.iter().filter(|w| !of_part(w)) {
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
fn letters(texts: &[Text], notes: &mut Diags) -> Option<f64> {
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
fn screw_holes(board: &Board, found: &Found, notes: &mut Diags) -> Vec<ScrewHole> {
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
fn pierced(board: &Board, found: &Found, library: &Library, wiring: &Wiring, notes: &mut Diags) {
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
fn look(files: &[File]) -> Look {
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

/// A name for the device: what the files call the project, else what their names
/// have in common.
fn title(board: &Board, files: &[File]) -> String {
    let told = board.layers.copper.iter().filter_map(|i| i.attribute("ProjectId")?.first().cloned()).find(|n| !n.is_empty());
    let names: Vec<&str> = files.iter().filter(|f| matches!(f.kind, Kind::Gerber | Kind::Drill)).map(File::name).collect();
    let stem = told.unwrap_or_else(|| crate::names::common_prefix(&names).to_string());
    let words = stem.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty());
    let capital = |w: &str| w[..1].to_ascii_uppercase() + &w[1..];
    let name: String = words.map(capital).collect::<String>().chars().take(40).collect();
    let name = pin_name(&name);
    if name.len() < 3 { "Recovered".into() } else { name }
}
