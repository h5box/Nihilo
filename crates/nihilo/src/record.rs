//! An empty table with a line for each board of a machine, to be filled in by hand while it is built: what was done and whether it passed.

use crate::prints::File;
use crate::steps::escaped;
use crate::words::Words;
use crate::{cables, labels};
use nihilo_ir::machine::{Machine, UnitId};
use nihilo_ir::{PartId, StimulusDef};
use std::fmt::Write as _;

pub const PAGE: &str = "record.html";

/// The page, with a table also in its language.
pub fn files(m: &Machine, english: &Words, other: Option<&Words>) -> Vec<File> {
    if !labels::wanted(m) {
        return Vec::new();
    }
    let own = other.map(|w| (format!("record.{}.html", w.lang), page(m, w).into_bytes()));
    [(PAGE.to_string(), page(m, english).into_bytes())].into_iter().chain(own).collect()
}

fn page(m: &Machine, words: &Words) -> String {
    const LOOKS: &str = "@page{size:A4 landscape;margin:10mm}body{font:10pt/1.3 system-ui,sans-serif;color:#000;background:#fff;margin:0 auto;max-width:277mm}\
                         h1{font-size:16pt;margin:0 0 2mm}table{border-collapse:collapse;width:100%}thead{display:table-header-group}tr{break-inside:avoid}\
                         th,td{border:.2mm solid #000;padding:1.5mm;text-align:left;overflow-wrap:anywhere}td.name{white-space:nowrap}td.open{min-width:16mm}td.none{text-align:center}td.by{min-width:40mm}";
    words.at("record");
    let say = |s: &str| escaped(&words.say(s));
    let title = escaped(&words.fill("Record of the boards of {what}", &[("what", &m.name)]));
    let which =
        words.fill("Machine ____ of {n}. Tick what is done and good, write down what is not.", &[("n", &m.limits.quantity.to_string())]);
    let plugged = |id: UnitId| m.cables.iter().any(|c| c.from.unit == id || c.to.unit == id);
    let soldered = m.cables.iter().any(|c| cables::is_soldered(m, &c.from) || cables::is_soldered(m, &c.to));
    // Whether there is anything to tick for this board.
    type Asked<'a> = (&'a str, Box<dyn Fn(UnitId) -> bool + 'a>);
    let columns: Vec<Asked> = vec![
        ("Tested alone", Box::new(|_| true)),
        ("Firmware in it", Box::new(|id| !m.design(id).firmware.is_empty())),
        ("Set as said here", Box::new(|id| !labels::settings(m, m.units[id].design).is_empty())),
        ("Fixed", Box::new(|id| m.units[id].mount.is_some())),
        (if soldered { "Cables plugged in or soldered" } else { "Cables plugged in" }, Box::new(plugged)),
        ("Works in the machine", Box::new(|_| true)),
    ];
    // Nothing is asked that no board has.
    let columns: Vec<Asked> = columns.into_iter().filter(|(_, has)| (0..m.units.len()).any(has)).collect();
    let mut s = format!(
        "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{title}</title><style>{LOOKS}</style></head><body>\n<h1>{title}</h1>\n<p>{}</p>\n<table><thead><tr><th>{}</th><th>{}</th>",
        words.lang,
        escaped(&which),
        say("Board"),
        say("Set to")
    );
    columns.iter().for_each(|(what, _)| s += &format!("<th>{}</th>", say(what)));
    let _ = writeln!(s, "<th>{}</th></tr></thead><tbody>", say("Who, and when"));
    for (id, u) in m.units.iter().enumerate() {
        let d = m.design(id);
        let set = labels::settings(m, u.design);
        let one = |(part, x): &(PartId, &StimulusDef)| {
            let levers = labels::stand(d, u, *part, x, words).map(|l| format!(" ({l})")).unwrap_or_default();
            escaped(&format!("{}: {}{levers}", d.parts[*part].refdes, labels::value(u, *part, x)))
        };
        let set: Vec<String> = set.iter().map(one).collect();
        let _ = write!(s, "<tr><td class=\"name\"><b>{}</b></td><td class=\"name\">{}</td>", escaped(&u.name), set.join("<br>"));
        for (_, has) in &columns {
            s += if has(id) { "<td class=\"open\"></td>" } else { "<td class=\"none\">\u{2013}</td>" };
        }
        s += "<td class=\"by\"></td></tr>\n";
    }
    s + "</tbody></table></body></html>\n"
}
