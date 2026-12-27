//! A label for each board of a machine: from outside two of one kind look alike, and what is set on them, where they go and what is plugged
//! in differs. One page to be printed on A4, read as well without colours.

use crate::prints::File;
use crate::steps::escaped;
use crate::words::Words;
use nihilo_ir::machine::{Machine, Unit, UnitId};
use nihilo_ir::{Design, PartId, StimulusDef, format_si};
use std::fmt::Write as _;

pub const PAGE: &str = "labels.html";

/// What somebody sets by hand on at least one of the boards of this design, in the order of the source. What stands for the world in a test is
/// not there to be set.
pub fn settings(m: &Machine, design: usize) -> Vec<(PartId, &StimulusDef)> {
    let d = &m.designs[design];
    let mut out: Vec<(PartId, &StimulusDef)> = Vec::new();
    for x in m.units.iter().filter(|u| u.design == design).flat_map(|u| &u.set) {
        let def = d.def(x.part);
        let known = out.iter().any(|(part, s)| (*part, &s.name) == (x.part, &x.stimulus));
        if let Some(s) = def.stimuli.iter().find(|s| s.name == x.stimulus && !known && !def.is_virtual()) {
            out.push((x.part, s));
        }
    }
    out
}

/// What it is set to on this one, with its unit; as it comes if nobody says anything.
pub fn value(u: &Unit, part: PartId, s: &StimulusDef) -> String {
    let own = u.set.iter().find(|x| x.part == part && x.stimulus == s.name);
    format_si(own.map_or(s.default.value, |x| x.value), s.default.unit)
}

/// `J2 (out)`: what stands on the board, and what the source calls it.
pub fn part(d: &Design, part: PartId) -> String {
    format!("{} ({})", d.parts[part].refdes, d.parts[part].path)
}

pub fn socket(m: &Machine, (unit, of): (UnitId, PartId)) -> String {
    part(m.design(unit), of)
}

/// By which `row2/tile9` comes before `row2/tile10`: texts and the numbers between them.
pub fn natural(name: &str) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut rest = name;
    while !rest.is_empty() {
        let digits = rest.find(|c: char| c.is_ascii_digit()).unwrap_or(rest.len());
        let end = rest[digits..].find(|c: char| !c.is_ascii_digit()).map_or(rest.len(), |n| digits + n);
        out.push((rest[..digits].to_string(), rest[digits..end].parse().unwrap_or(0)));
        rest = &rest[end..];
    }
    out
}

/// Whether a board can be taken for another, or a cable plugged into the wrong one.
pub fn wanted(m: &Machine) -> bool {
    m.units.len() > 1
}

/// The page, with a table also in its language.
pub fn files(m: &Machine, english: &Words, other: Option<&Words>) -> Vec<File> {
    if !wanted(m) {
        return Vec::new();
    }
    let own = other.map(|w| (format!("labels.{}.html", w.lang), page(m, w).into_bytes()));
    [(PAGE.to_string(), page(m, english).into_bytes())].into_iter().chain(own).collect()
}

fn page(m: &Machine, words: &Words) -> String {
    // Two beside each other, and none is torn apart where a sheet ends.
    const LOOKS: &str = "@page{size:A4;margin:10mm}body{font:10pt/1.3 system-ui,sans-serif;color:#000;background:#fff;margin:0 auto;width:190mm}\
                         .row{display:flex;break-inside:avoid}section{box-sizing:border-box;width:95mm;padding:3mm;border:.2mm dashed #000;margin:0 0 -.2mm -.2mm}\
                         h2{font-size:18pt;line-height:1.1;margin:0;overflow-wrap:anywhere}p{margin:1mm 0 0;overflow-wrap:anywhere}\
                         .set b{font-size:18pt;line-height:1}small{display:block;font-size:8pt}";
    words.at("labels");
    let title = escaped(&words.fill("Labels for the boards of {what}", &[("what", &m.name)]));
    let mut s = format!(
        "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{title}</title><style>{LOOKS}</style></head><body>\n",
        words.lang
    );
    let all: Vec<String> = (0..m.units.len()).map(|id| label(m, id, words)).collect();
    for two in all.chunks(2) {
        let _ = writeln!(s, "<div class=\"row\">{}</div>", two.concat());
    }
    s + "</body></html>\n"
}

fn label(m: &Machine, id: UnitId, words: &Words) -> String {
    let u = &m.units[id];
    let d = m.design(id);
    let mut s = format!("<section><h2>{}</h2><p>{}</p>", escaped(&u.name), escaped(&m.places[u.design]));
    if let Some((link, at)) = &u.mount {
        let place = at.at_mm.map(|v| ((v * 10.0).round() / 10.0 + 0.0).to_string()).join(" ");
        let text = words.fill("On {link}, at {place} mm", &[("link", &m.links[*link].name), ("place", &place)]);
        let _ = write!(s, "<p>{}</p>", escaped(&text));
    }
    for (part, x) in settings(m, u.design) {
        let value = value(u, part, x);
        let how = match &x.hand {
            None => words.say(&x.brief),
            // The package has it in Chinese itself.
            Some(h) if words.lang == "zh" || words.lang.starts_with("zh-") => h.does_zh.replace("{}", &value),
            Some(h) if words.lang == "en" => h.does.replace("{}", &value),
            Some(h) => words.fill(&h.does.replace("{}", "{value}"), &[("value", &value)]),
        };
        let what = format!("{} {}:", self::part(d, part), x.name);
        let _ = write!(s, "<p class=\"set\">{} <b>{}</b><small>{}</small></p>", escaped(&what), escaped(&value), escaped(&how));
    }
    if !u.defines.is_empty() {
        let macros = u.defines.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
        let _ = write!(s, "<p>{}</p>", escaped(&words.fill("Firmware with {macros}", &[("macros", &macros)])));
    }
    let ends = m.cables.iter().flat_map(|c| [(c, c.from, c.to), (c, c.to, c.from)]);
    let mut plugs: Vec<_> = ends.filter(|(_, here, _)| here.0 == id).collect();
    plugs.sort_by_key(|(_, here, _)| here.1);
    for (c, here, there) in plugs {
        let far = format!("{}, {}", m.units[there.0].name, socket(m, there));
        let text = words.fill("{here}: cable {cable} to {there}", &[("here", &socket(m, here)), ("cable", &c.name), ("there", &far)]);
        let _ = write!(s, "<p>{}</p>", escaped(&text));
    }
    s + "</section>"
}
