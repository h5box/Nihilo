//! Puts the project together and compiles it, to see that it says what the board
//! says.

mod extras;
mod review;

use crate::board::Board;
use crate::firmware;
use crate::intake::{File, Kind};
use crate::library::Library;
use crate::modules::{self, Placed};
use crate::packages;
use crate::parts::{self, Found, own::pin_name, some};
use crate::source::{self, Look, Sheet};
use crate::tables;
use crate::wiring::{self, Wiring};
use nihilo_ir::{Diag, Diags, PinKind};
use nihilo_lang::{Package, Project, Registry};
use review::Review;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

type Files = Vec<(String, Vec<u8>)>;

pub const MAIN: &str = "hw/main.nhl";
const FIRMWARE: &str = "fw/firmware.bin";

pub fn project(files: &[File], registry: &Registry, notes: &mut Diags) -> Result<Files, Diags> {
    let mut others = BTreeSet::new();
    loop {
        let mut told = Diags::default();
        let result = attempt(files, registry, &others, &mut told);
        // Value and size of a capacitor do not say what it bears; what the board puts on it does, and that is
        // known only once all is wired. Then it is another product than the one of the catalog.
        if let Ok((_, weak)) = &result
            && !weak.is_subset(&others)
        {
            others.extend(weak.iter().cloned());
            continue;
        }
        notes.extend(told);
        return result.map(|(project, _)| project);
    }
}

/// The project, and the designators of parts that would have to bear more than the catalog has.
fn attempt(files: &[File], registry: &Registry, others: &BTreeSet<String>, notes: &mut Diags) -> Result<(Files, BTreeSet<String>), Diags> {
    let board = Board::from_files(files, notes)?;
    let mut base = Project::detached();
    base.registry = registry.clone();
    let mut library = Library::new(&base, notes);
    library.others.clone_from(others);
    let writings = extras::writings(&board);
    let mut lists = tables::read(files, notes);
    let before = notes.clone();
    let mut found = parts::find(&board, lists.clone(), &writings, &mut library, notes);
    if found.parts.is_empty() {
        return Err(no_pads());
    }
    strangers(&found, &library, notes);
    let mut wiring = wiring::wire(&board, &found, &library, notes);
    if too_weak(&found, &library, &wiring, &mut lists) {
        *notes = before;
        // Its own notes are in those already.
        library = Library::new(&base, &mut Diags::default());
        found = parts::find(&board, lists, &writings, &mut library, notes);
        strangers(&found, &library, notes);
        wiring = wiring::wire(&board, &found, &library, notes);
    }
    extras::pierced(&board, &found, &library, &wiring, notes);
    own_grounds(&found, &mut library, &wiring);
    let image = firmware::find(files, notes);
    let title = title(&board, files);
    let modules = modules::find(&base, &library, &found, &wiring);
    let texts = extras::texts(&board.outline, &writings, &found, notes);
    let look = Look { letters: extras::letters(&texts, notes), ..extras::look(files) };
    let (holes, cutouts) = extras::screw_holes(&board, &found, notes);
    let mut sheet = Sheet {
        holes,
        cutouts,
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
    let weak = review.weak.iter().map(|p| found.parts[*p].designator.clone()).filter(|d| !d.is_empty()).collect();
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
    Ok((project, weak))
}

/// A list that says `22uF` leaves open for how many volts, and only the wires tell what stands across it. True if a
/// product was taken that the compiler refuses there: it wants twice what stands across a capacitor, and
/// takes a wire of which nobody knows for the highest supply.
fn too_weak(found: &Found, library: &Library, wiring: &Wiring, lists: &mut tables::Lists) -> bool {
    let known = |n: &wiring::Net| match n.kind {
        wiring::Kind::Supply(volts) => volts,
        wiring::Kind::Ground => Some(0.0),
        wiring::Kind::Signal => None,
    };
    let highest = wiring.nets.iter().filter_map(known).fold(0.0, f64::max);
    let volts = |n: Option<usize>| n.map_or(0.0, |n| known(&wiring.nets[n]).unwrap_or(highest));
    let mut any = false;
    for (part, nets) in found.parts.iter().zip(&wiring.of) {
        let t = &library.types[part.ty];
        let [a, b] = nets[..] else { continue };
        if part.certain || part.rows.is_empty() || !t.params.iter().any(|p| p.name == "volts" && p.at_least) {
            continue;
        }
        let wanted = 2.0 * (volts(a) - volts(b)).abs();
        let bears = |r: &usize| nihilo_ir::Quantity::parse(t.rows[*r].get("volts")).map_or(true, |q| q.value >= wanted);
        if let Some(l) = part.listed.and_then(|i| lists.parts.get_mut(i)).filter(|_| !part.rows.iter().any(bears)) {
            l.bears = Some(wanted);
            any = true;
        }
    }
    any
}

/// The reader finds parts by their pads. Copper alone, such as an antenna, has none.
fn no_pads() -> Diags {
    Diag::error("D021", "the copper has no pads, so there are no parts and no wires to describe")
        .help("pads lie in the openings of the solder mask: is that layer missing, empty or of another board?")
        .into()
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
