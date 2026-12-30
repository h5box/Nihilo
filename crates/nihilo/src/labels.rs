//! A label for each board of a machine: from outside two of one kind look alike, and what is set on them, where they go and what is plugged
//! in differs. One page to be printed on A4, read as well without colours.

use crate::prints::File;
use crate::steps::escaped;
use crate::words::Words;
use nihilo_ir::machine::{CableEnd, Machine, Unit, UnitId};
use nihilo_ir::{Design, ElementKind, PartClass, PartId, StimulusDef, format_si};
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
    format_si(set_to(u, part, s), s.default.unit)
}

fn set_to(u: &Unit, part: PartId, s: &StimulusDef) -> f64 {
    u.set.iter().find(|x| x.part == part && x.stimulus == s.name).map_or(s.default.value, |x| x.value)
}

/// Which levers of a row are ON for this number, counted from 1, if this is one: each has two contacts of its own, and together they
/// make every number that fits in so many bits. The first counts 1, each next one twice as much, as `number` of `switch/dip` says.
fn levers(d: &Design, part: PartId, s: &StimulusDef, number: f64) -> Option<Vec<usize>> {
    let row = &d.parts[part].elements;
    let mut ends: Vec<_> = row.iter().flat_map(|e| &e.nodes).collect();
    ends.dedup();
    let alone = (0..ends.len()).all(|i| !ends[..i].contains(&ends[i]));
    let is_row = d.def(part).class == PartClass::Switch
        && s.name == "number"
        && (2..=16).contains(&row.len())
        && row.iter().all(|e| e.kind == ElementKind::Switch)
        && ends.len() == 2 * row.len()
        && alone
        && s.range.is_some_and(|r| r.min == 0.0 && r.max == f64::from((1u32 << row.len()) - 1) && r.contains(number));
    is_row.then(|| (0..row.len()).filter(|i| number as u32 >> i & 1 == 1).map(|i| i + 1).collect())
}

/// `1, 3, 4 ON, the others off`: how the levers stand that make this number. None for what is no row of levers.
pub fn stand(d: &Design, u: &Unit, part: PartId, s: &StimulusDef, words: &Words) -> Option<String> {
    let on = levers(d, part, s, set_to(u, part, s))?;
    let all = on.len() == d.parts[part].elements.len();
    let which = on.iter().map(usize::to_string).collect::<Vec<_>>();
    // English and Chinese are here, as in a package. Only another language needs a line in its table.
    let own = |s: &str| if words.lang == "en" { s.to_string() } else { words.say(s) };
    Some(match words.lang.as_str() {
        zh if zh == "zh" || zh.starts_with("zh-") => match on.len() {
            0 => "全部拨到 OFF".into(),
            _ if all => "全部拨到 ON".into(),
            _ => format!("{} 拨到 ON，其余拨到 OFF", which.join("、")),
        },
        _ if on.is_empty() => own("all off"),
        _ if all => own("all ON"),
        "en" => format!("{} ON, the others off", which.join(", ")),
        _ => words.fill("{which} ON, the others off", &[("which", &which.join(", "))]),
    })
}

/// `J2 (out)`: what stands on the board, and what the source calls it.
pub fn part(d: &Design, part: PartId) -> String {
    format!("{} ({})", d.parts[part].refdes, d.parts[part].path)
}

/// All parts where a cable ends.
pub fn socket(m: &Machine, end: &CableEnd) -> String {
    end.parts.iter().map(|p| part(m.design(end.unit), *p)).collect::<Vec<_>>().join(", ")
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
                         .set b{font-size:18pt;line-height:1}small{display:block;font-size:11pt}";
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
        let how = match (stand(d, u, part, x, words), &x.hand) {
            (Some(levers), _) => levers,
            (None, hand) => match hand {
                None => words.say(&x.brief),
                // The package has it in Chinese itself.
                Some(h) if words.lang == "zh" || words.lang.starts_with("zh-") => h.does_zh.replace("{}", &value),
                Some(h) if words.lang == "en" => h.does.replace("{}", &value),
                Some(h) => words.fill(&h.does.replace("{}", "{value}"), &[("value", &value)]),
            },
        };
        let what = format!("{} {}:", self::part(d, part), x.name);
        let _ = write!(s, "<p class=\"set\">{} <b>{}</b><small>{}</small></p>", escaped(&what), escaped(&value), escaped(&how));
    }
    if !u.defines.is_empty() {
        let macros = u.defines.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" ");
        let _ = write!(s, "<p>{}</p>", escaped(&words.fill("Firmware with {macros}", &[("macros", &macros)])));
    }
    let ends = m.cables.iter().flat_map(|c| [(c, &c.from, &c.to), (c, &c.to, &c.from)]);
    let mut plugs: Vec<_> = ends.filter(|(_, here, _)| here.unit == id).collect();
    plugs.sort_by_key(|(_, here, _)| &here.parts);
    for (c, here, there) in plugs {
        let far = format!("{}, {}", m.units[there.unit].name, socket(m, there));
        let text = words.fill("{here}: cable {cable} to {there}", &[("here", &socket(m, here)), ("cable", &c.name), ("there", &far)]);
        let _ = write!(s, "<p>{}</p>", escaped(&text));
    }
    s + "</section>"
}
