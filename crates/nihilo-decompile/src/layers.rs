//! Finds out which file holds which layer, and reads those that matter.

use crate::excellon::{self, Drill, Format, Hole};
use crate::gerber::{self, Form, Image, Problem};
use crate::inner::{self, Inner, Inside, Span};
use crate::intake::{File, Kind};
use crate::locate::Ink;
use crate::names::{self, Role};
use nihilo_geom::area;
use nihilo_ir::{Diag, Diags, Face};
use std::collections::BTreeMap;

/// The layers of a board; those without a file are None.
#[derive(Default)]
pub struct Layers {
    /// Top and bottom, as everything that comes in pairs here.
    pub copper: [Image; 2],
    /// Copper between them, from the top downwards.
    pub inner: Vec<Inner>,
    /// How many layers of copper the files say there are.
    pub stated: Option<usize>,
    pub mask: [Option<Image>; 2],
    pub paste: [Option<Image>; 2],
    pub silk: [Option<Image>; 2],
    pub outline: Option<Image>,
    pub drills: Vec<DrillFile>,
}

pub struct DrillFile {
    pub name: String,
    pub holes: Vec<Hole>,
    pub span: Span,
    /// The text of the file when it does not state its number format, so that it
    /// can be read again.
    pub guessed: Option<(String, Format)>,
}

pub const SIDES: [Face; 2] = [Face::Top, Face::Bottom];

pub fn side_name(side: Face) -> &'static str {
    match side {
        Face::Top => "top",
        Face::Bottom => "bottom",
    }
}

fn role_name(role: Role) -> String {
    let of = |side| side_name(side);
    match role {
        Role::Copper(s) => format!("the copper of the {}", of(s)),
        Role::Mask(s) => format!("the solder mask of the {}", of(s)),
        Role::Paste(s) => format!("the solder paste of the {}", of(s)),
        Role::Silk(s) => format!("the silkscreen of the {}", of(s)),
        Role::Outline => "the outline".into(),
        Role::Drill => "the holes".into(),
        Role::Numbered(n) => format!("copper layer {n}"),
        Role::Inner(Inside { number: 0, .. }) => "a layer inside of the board".into(),
        Role::Inner(i) => format!("layer {} inside of the board", i.number),
        Role::Other => "nothing of interest".into(),
    }
}

struct Named<'a> {
    file: &'a File,
    role: Option<Role>,
    /// Said by the file itself, not only by its name.
    certain: bool,
}

pub fn sort(files: &[File], notes: &mut Diags) -> Result<Layers, Diags> {
    let mut errors = Diags::default();
    let mut named = named(files);
    if !named.iter().any(|n| n.file.kind == Kind::Gerber) {
        return Err(Diag::error("D001", "there is no Gerber file among what was given").help(NEEDED).into());
    }
    number_copper(&mut named);
    let mut images: BTreeMap<Role, (String, Image)> = BTreeMap::new();
    let mut drills = Vec::new();
    let mut unknown = Vec::new();
    for n in &named {
        let name = &n.file.path;
        match n.role {
            Some(Role::Other) => {}
            Some(Role::Drill) => drills.extend(drill_file(n.file, &named, notes, &mut errors)),
            Some(role) => {
                let image = read(&n.file.text, matches!(role, Role::Inner(_)));
                if !usable(name, role, &image, notes, &mut errors) {
                    continue;
                }
                match images.remove(&role) {
                    None => {
                        images.insert(role, (name.clone(), image));
                    }
                    Some(other) => {
                        let kept = one_of_two(role, other, (name.clone(), image), notes, &mut errors);
                        images.insert(role, kept);
                    }
                }
            }
            None => unknown.push((name.clone(), read(&n.file.text, false))),
        }
    }
    by_content(unknown, &mut images, &drills, notes, &mut errors);
    missing(&images, &drills, notes, &mut errors);
    if errors.has_errors() {
        return Err(errors);
    }
    let mut inner = Vec::new();
    for (role, (name, image)) in &images {
        if let Role::Inner(inside) = role {
            inner.push(Inner { name: name.clone(), inside: *inside, image: image.clone() });
        }
    }
    let stated = stated(&named);
    inner::complete(&inner, stated)?;
    let names: Vec<&str> = named.iter().map(|n| n.file.name()).collect();
    let common = names::common_prefix(&names);
    for d in &mut drills {
        let Some(n) = named.iter().find(|n| n.file.path == d.name) else { continue };
        let span = span(n.file, common, inner.len() + 2, inner::in_order(&inner))?;
        d.holes.iter_mut().for_each(|h| h.span = span);
        d.span = span;
    }
    let mut take = |role: Role| images.remove(&role).map(|(_, image)| image);
    Ok(Layers {
        copper: SIDES.map(|s| take(Role::Copper(s)).unwrap_or_default()),
        mask: SIDES.map(|s| take(Role::Mask(s))),
        paste: SIDES.map(|s| take(Role::Paste(s))),
        silk: SIDES.map(|s| take(Role::Silk(s))),
        outline: take(Role::Outline),
        inner,
        stated,
        drills,
    })
}

impl Layers {
    /// Pads tell which copper a mask belongs to: every opening has copper under it.
    /// Names of files, where they alone tell the side, are easily mixed up.
    pub fn unswap(&mut self, notes: &mut Diags) -> Result<(), Diags> {
        let copper = self.copper.each_ref().map(Ink::new);
        let wrong = |images: &[Option<Image>; 2]| {
            let (mut own, mut other) = (0, 0);
            for (side, image) in images.iter().enumerate() {
                for o in image.iter().flat_map(|i| &i.objects).filter(|o| o.dark) {
                    let Some(r) = nihilo_geom::bounds(&o.area) else { continue };
                    let at = ((r.min.0 + r.max.0) / 2.0, (r.min.1 + r.max.1) / 2.0);
                    match (copper[side].is_at(at), copper[1 - side].is_at(at)) {
                        (true, false) => own += 1,
                        (false, true) => other += 1,
                        _ => {}
                    }
                }
            }
            (own + other >= 4).then_some(other > 4 * own)
        };
        let text = |what: &str, by: &str| format!("the files for {what} are swapped: {by}");
        match (wrong(&self.mask), wrong(&self.paste)) {
            (Some(true), Some(true)) => {
                self.copper.swap(0, 1);
                let by = "the openings of mask and paste lie over the copper of the other side";
                notes.push(Diag::warning("D004", text("the copper of top and bottom", by)).help("they were exchanged"));
            }
            (Some(true), Some(false)) => {
                self.mask.swap(0, 1);
                let by = "its openings lie over the copper of the other side, those of the paste do not";
                notes.push(Diag::warning("D004", text("the solder mask", by)).help("they were exchanged"));
            }
            (Some(false), Some(true)) => {
                self.paste.swap(0, 1);
                let by = "its openings lie over the copper of the other side, those of the mask do not";
                notes.push(Diag::warning("D004", text("the solder paste", by)).help("they were exchanged"));
            }
            (Some(true), None) => {
                let by = "the openings of the solder mask lie over the copper of the other side";
                let help =
                    "rename them so that copper and mask of one side go together: .GTL and .GTS are the top, .GBL and .GBS the bottom";
                return Err(Diag::error("D004", text("copper or solder mask", by)).help(help).into());
            }
            _ => {}
        }
        Ok(())
    }
}

const NEEDED: &str = "give the archive that went to the factory: copper of both sides, solder mask, silkscreen, outline and drill files";

/// Only of a plane inside of the board it is known what a negative image is the opposite of.
fn read(text: &str, inner: bool) -> Image {
    let mut image = gerber::read(text);
    if let Some(line) = image.inverted.filter(|_| !inner) {
        image.problems.push(Problem { line, what: "the whole image is negative (IPNEG), which is not supported here".into(), fatal: true });
    }
    image
}

fn named(files: &[File]) -> Vec<Named<'_>> {
    let of_board = |f: &&File| matches!(f.kind, Kind::Gerber | Kind::Drill);
    let names: Vec<&str> = files.iter().filter(of_board).map(File::name).collect();
    let common = names::common_prefix(&names);
    let mut out: Vec<Named> = Vec::new();
    for file in files.iter().filter(of_board) {
        let said = function_in(&file.text).and_then(|f| role_of(&f));
        let by_name = if file.kind == Kind::Drill { Some(Role::Drill) } else { names::role(file.name(), common) };
        let role = said.or(by_name);
        // The same file may lie beside the archive that holds it. Those of two layers
        // are the same, too, when there is nothing on them.
        let again = |n: &&mut Named| n.file.text == file.text && (n.role == role || n.role.is_none() || role.is_none());
        let new = Named { file, role, certain: said.is_some() };
        match out.iter_mut().find(again) {
            Some(n) if n.role.is_none() => *n = new,
            Some(_) => {}
            None => out.push(new),
        }
    }
    out
}

/// The value of `.FileFunction`, from the head of the file.
fn function_in(text: &str) -> Option<Vec<String>> {
    let head: &str = &text[..(0..=text.len().min(20_000)).rev().find(|i| text.is_char_boundary(*i))?];
    let value = head.split("TF.FileFunction,").nth(1)?;
    let value = value.split(['*', '\n', '\r', '%']).next()?;
    Some(value.split(',').map(|f| f.trim().to_ascii_lowercase()).collect())
}

fn role_of(function: &[String]) -> Option<Role> {
    let words: Vec<&str> = function.iter().map(String::as_str).collect();
    let side = words.iter().find_map(|w| match *w {
        "top" => Some(Face::Top),
        "bot" | "bottom" => Some(Face::Bottom),
        _ => None,
    });
    match *words.first()? {
        "copper" if words.contains(&"inr") => {
            Some(Role::Inner(Inside { number: words.iter().find_map(|w| w.strip_prefix('l')?.parse().ok()).unwrap_or(0), plane: false }))
        }
        "copper" => side.map(Role::Copper),
        "soldermask" => side.map(Role::Mask),
        "paste" | "solderpaste" => side.map(Role::Paste),
        "legend" => side.map(Role::Silk),
        "profile" => Some(Role::Outline),
        "plated" | "nonplated" | "mixedplating" => Some(Role::Drill),
        _ => Some(Role::Other),
    }
}

/// Where copper layers are only numbered, the first is the top and the last the
/// bottom.
fn number_copper(named: &mut [Named]) {
    let numbers: Vec<u32> = named.iter().filter_map(|n| if let Some(Role::Numbered(i)) = n.role { Some(i) } else { None }).collect();
    let has = |side| named.iter().any(|n| n.role == Some(Role::Copper(side)));
    let (has_top, has_bottom) = (has(Face::Top), has(Face::Bottom));
    let (Some(first), Some(last)) = (numbers.iter().min().copied(), numbers.iter().max().copied()) else { return };
    for n in named.iter_mut() {
        if let Some(Role::Numbered(i)) = n.role {
            n.role = Some(match i {
                _ if i == first && !has_top => Role::Copper(Face::Top),
                _ if i == last && !has_bottom && first != last => Role::Copper(Face::Bottom),
                _ => Role::Inner(Inside { number: i, plane: false }),
            });
        }
    }
}

/// How many layers of copper the board has, where a file tells: the last one that holes go
/// through, or the number of the layer below.
fn stated(named: &[Named]) -> Option<usize> {
    let of = |n: &Named| {
        let f = function_in(&n.file.text)?;
        match n.role? {
            Role::Drill => f.get(2)?.parse().ok(),
            Role::Copper(_) | Role::Inner(_) => f.iter().find_map(|w| w.strip_prefix('l')?.parse().ok()),
            _ => None,
        }
    };
    named.iter().filter_map(of).max()
}

/// Which layers the holes of a file join, among `layers`.
fn span(file: &File, common: &str, layers: usize, in_order: bool) -> Result<Span, Diags> {
    let refuse = |what: &str| {
        let text = format!("the holes in `{}` end inside of the board, and {what}", file.path);
        Err(Diag::error("D005", text).help("write all files with attributes (Gerber X2), which say so").into())
    };
    let numbers = function_in(&file.text).and_then(|f| Some((f.get(1)?.parse::<usize>().ok()?, f.get(2)?.parse::<usize>().ok()?)));
    match numbers {
        Some((a, b)) if a.min(b) <= 1 && a.max(b) >= layers => Ok(None),
        Some(_) if !in_order => refuse("it is not known which layer lies above which"),
        Some((a, b)) => Ok(Some((a.min(b).max(1) - 1, a.max(b) - 1))),
        None if layers > 2 && names::ends_inside(file.name(), common, layers) => refuse("the file does not say at which layers"),
        None => Ok(None),
    }
}

/// Whether a layer can be used. Mistakes in copper end everything, those in other
/// layers cost what the layer would have told.
fn usable(name: &str, role: Role, image: &Image, notes: &mut Diags, errors: &mut Diags) -> bool {
    let fatal = image.problems.iter().find(|p| p.fatal);
    for p in image.problems.iter().filter(|p| !p.fatal) {
        notes.push(Diag::warning("D006", format!("`{name}`, line {}: {}", p.line, p.what)));
    }
    let Some(p) = fatal else { return true };
    let what = format!("`{name}`, {}, cannot be used. Line {}: {}", role_name(role), p.line, p.what);
    if matches!(role, Role::Copper(_) | Role::Inner(_)) {
        errors.push(Diag::error("D006", what).help("get the file again from where it came"));
    } else {
        notes.push(Diag::warning("D006", what).help("the board is read without it"));
    }
    false
}

/// Two files say they are the same layer.
fn one_of_two(role: Role, a: (String, Image), b: (String, Image), notes: &mut Diags, errors: &mut Diags) -> (String, Image) {
    if role == Role::Outline {
        // Programs write drawings to the layer beside the outline. The outline is
        // the one with the larger closed line.
        let size = |i: &Image| crate::outline::largest_ring(i);
        let (kept, dropped) = if size(&b.1) > size(&a.1) { (b, a) } else { (a, b) };
        if !dropped.1.objects.is_empty() {
            let text = format!(
                "`{}` and `{}` could both be the outline; the first is used, as it draws the larger closed line",
                kept.0, dropped.0
            );
            notes.push(Diag::warning("D004", text));
        }
        return kept;
    }
    let empty = |i: &Image| i.objects.is_empty();
    if empty(&a.1) != empty(&b.1) {
        return if empty(&a.1) { b } else { a };
    }
    let text = format!("`{}` and `{}` both claim to be {}", a.0, b.0, role_name(role));
    errors.push(Diag::error("D004", text).help("give only the files of one board, each layer once"));
    a
}

/// Reads a drill file, or a Gerber file that holds holes.
fn drill_file(file: &File, all: &[Named], notes: &mut Diags, errors: &mut Diags) -> Option<DrillFile> {
    let names: Vec<&str> = all.iter().map(|n| n.file.name()).collect();
    let by_name = names::plated(file.name(), names::common_prefix(&names));
    let said = function_in(&file.text).and_then(|f| match f.first()?.as_str() {
        "plated" => Some(true),
        "nonplated" => Some(false),
        _ => None,
    });
    let mut fail = |line: usize, what: &str| {
        let text = format!("`{}`, a drill file, cannot be used. Line {line}: {what}", file.path);
        errors.push(
            Diag::error("D006", text).help("without all holes the list of nets would be wrong; get the file again from where it came"),
        );
        None
    };
    if file.kind == Kind::Gerber {
        let certain = all.iter().any(|n| std::ptr::eq(n.file, file) && n.certain);
        // Drawings of the holes have the same names as files with holes.
        if !certain && all.iter().any(|n| n.file.kind == Kind::Drill) {
            return None;
        }
        let image = read(&file.text, false);
        if let Some(p) = image.problems.iter().find(|p| p.fatal) {
            return fail(p.line, &p.what);
        }
        let holes = holes_drawn(&image, said.or(by_name))?;
        return Some(DrillFile { name: file.path.clone(), holes, span: None, guessed: None });
    }
    let Drill { mut holes, format, guessed, problems, .. } = excellon::read(&file.text);
    if let Some(p) = problems.iter().find(|p| p.fatal) {
        if holes.is_empty() && is_milling(&file.text) {
            notes.push(Diag::note("D003", format!("`{}` tells how the board is cut out; it is not used", file.path)));
            return None;
        }
        return fail(p.line, &p.what);
    }
    for h in &mut holes {
        h.plated = h.plated.or(said).or(by_name);
    }
    Some(DrillFile { name: file.path.clone(), holes, span: None, guessed: guessed.then(|| (file.text.clone(), format)) })
}

/// A program that only cuts, with a tool it does not name.
fn is_milling(text: &str) -> bool {
    let lines = || text.lines().map(str::trim);
    lines().any(|l| l.starts_with("G00") || l.starts_with("G01")) && !lines().any(|l| l.starts_with(['X', 'Y']))
}

/// Holes drawn as discs and lines. None if the file draws something else.
fn holes_drawn(image: &Image, plated: Option<bool>) -> Option<Vec<Hole>> {
    let mut out = Vec::new();
    for o in &image.objects {
        let function = image.label(o).function.clone();
        let (from, to, diameter) = match &o.form {
            Form::Flash(p) => (*p, *p, (area(&o.area) * 4.0 / std::f64::consts::PI).sqrt()),
            Form::Stroke(e, width) => (e.from, e.to, *width),
            Form::Region(_) => return None,
        };
        if diameter > 0.0 {
            out.push(Hole { from, to, diameter, plated, function, span: None });
        }
    }
    Some(out)
}

/// Files whose name says nothing. What looks like copper must not be passed over.
fn by_content(
    unknown: Vec<(String, Image)>,
    images: &mut BTreeMap<Role, (String, Image)>,
    drills: &[DrillFile],
    notes: &mut Diags,
    errors: &mut Diags,
) {
    let mut unused = Vec::new();
    let mut copper = Vec::new();
    for (name, image) in unknown {
        if !images.contains_key(&Role::Outline) && crate::outline::is_outline(&image) {
            notes.push(Diag::warning("D004", format!("`{name}` is taken as the outline, because it draws one closed line")));
            images.insert(Role::Outline, (name, image));
        } else if looks_like_copper(&image, drills) {
            copper.push(name);
        } else {
            unused.push(name);
        }
    }
    if !copper.is_empty() {
        let names = copper.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
        errors.push(
            Diag::error("D004", format!("what layer is this? {names}: the content looks like copper, the name does not say of which side"))
                .help("rename the copper of the top to .GTL, that of the bottom to .GBL, inner layers to .G1, .G2, ..; leave out drawings"),
        );
    }
    if !unused.is_empty() {
        let names = unused.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
        notes.push(Diag::note("D003", format!("not used, because neither name nor content tell what layer it is: {names}")));
    }
}

/// Pads on most of the holes, and lines or areas between them.
fn looks_like_copper(image: &Image, drills: &[DrillFile]) -> bool {
    let flashes: Vec<_> = image.objects.iter().filter_map(|o| if let Form::Flash(p) = o.form { Some(p) } else { None }).collect();
    let holes: Vec<&Hole> = drills.iter().flat_map(|d| &d.holes).filter(|h| h.plated != Some(false)).collect();
    if holes.is_empty() || flashes.len() == image.objects.len() {
        return false;
    }
    let on_pad = |h: &&&Hole| flashes.iter().any(|f| crate::geometry::distance(*f, h.from) < 0.05);
    let sample: Vec<&&Hole> = holes.iter().step_by(1 + holes.len() / 200).collect();
    sample.iter().filter(|h| on_pad(h)).count() * 2 > sample.len()
}

fn missing(images: &BTreeMap<Role, (String, Image)>, drills: &[DrillFile], notes: &mut Diags, errors: &mut Diags) {
    // What was found, but could not be read, has been reported.
    if errors.has_errors() {
        return;
    }
    let has = |r: Role| images.contains_key(&r);
    let copper = SIDES.map(|s| has(Role::Copper(s)));
    match copper {
        [false, false] => {
            errors.push(Diag::error("D001", "none of the Gerber files is copper").help(NEEDED));
            return;
        }
        [true, true] => {
            if drills.is_empty() {
                errors.push(
                    Diag::error("D004", "there is no drill file, so it is not known what joins the copper of the two sides")
                        .help("add the drill files (.drl, .xln, .txt)"),
                );
            }
        }
        _ => {
            let (there, gone) = if copper[0] { SIDES.into() } else { (Face::Bottom, Face::Top) };
            let plated = drills.iter().flat_map(|d| &d.holes).any(|h| h.plated == Some(true));
            let text = format!("there is no file for the copper of the {}", side_name(gone));
            if plated {
                errors.push(Diag::error("D004", text + ", but plated holes that lead to it").help(NEEDED));
            } else {
                let text = format!("{text}; the board is taken to have copper on the {} only", side_name(there));
                notes.push(Diag::warning("D004", text));
            }
        }
    }
    for (role, cost) in [
        (Role::Outline, "size and shape of the board are guessed from the copper"),
        (Role::Mask(Face::Top), "every flashed piece of copper is taken for a pad there"),
        (Role::Mask(Face::Bottom), "every flashed piece of copper is taken for a pad there"),
        (Role::Silk(Face::Top), "names and marks printed there are not known"),
        (Role::Silk(Face::Bottom), "names and marks printed there are not known"),
    ] {
        let of_missing_side = matches!(role, Role::Mask(s) | Role::Silk(s) if !has(Role::Copper(s)));
        if !has(role) && !of_missing_side {
            notes.push(Diag::warning("D004", format!("there is no file for {}: {cost}", role_name(role))));
        }
    }
}
