//! Packages of the project's own, for parts that the registry does not know.

use crate::library::{Own, Type};
use crate::parts::own::Numbers;
use crate::source::mm;
use crate::tables::Listed;
use nihilo_ir::{Footprint, PadKind, PadShape, PartClass};
use std::fmt::Write;

/// The files of a package, by name.
pub fn files(t: &Type, own: &Own) -> Vec<(String, String)> {
    let mut out = vec![("package.nhl".to_string(), text(t, own))];
    if has_catalog(t) {
        out.push(("values.csv".into(), catalog(t)));
    }
    out
}

/// Whether the lists give numbers for the values.
fn has_catalog(t: &Type) -> bool {
    t.rows.iter().any(|r| !r.get("mpn").is_empty() || !r.get("lcsc").is_empty())
}

fn catalog(t: &Type) -> String {
    let columns = ["value", "maker", "mpn", "lcsc"];
    let cell = |s: &str| if s.contains([',', '"']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let mut out = columns.join(",") + "\n";
    for r in &t.rows {
        out += &(columns.map(|c| cell(r.get(c))).join(",") + "\n");
    }
    out
}

fn class_word(c: PartClass) -> &'static str {
    match c {
        PartClass::Resistor => "resistor",
        PartClass::Capacitor => "capacitor",
        PartClass::Inductor => "inductor",
        PartClass::Fuse => "fuse",
        PartClass::Diode => "diode",
        PartClass::Led => "led",
        PartClass::Transistor => "transistor",
        PartClass::Connector => "connector",
        PartClass::Switch => "switch",
        PartClass::Sounder => "sounder",
        PartClass::TestPoint => "test-point",
        _ => "other",
    }
}

/// Text in quotes, without what would end it.
pub fn quoted(text: &str) -> String {
    let clean: String = text.chars().filter(|c| !c.is_control()).collect();
    format!("\"{}\"", clean.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The name of a pin as a source writes it: in quotes if it has other signs than a word, like `SCL/SPC`.
pub fn spelled(name: &str) -> String {
    let word = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if word { name.to_string() } else { quoted(name) }
}

/// One line for a comment.
pub fn plain(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

fn text(t: &Type, own: &Own) -> String {
    let def = &t.def;
    let mut out = String::new();
    let brief = brief(t, own);
    let _ = writeln!(out, "package \"1.0.0\"\nbrief {}\n", quoted(&brief));
    comment(&mut out, t, own);
    let _ = writeln!(out, "part {} {{\n    class {}\n    brief {}", def.name, class_word(def.class), quoted(&brief));
    if let Some(p) = t.params.first() {
        let _ = writeln!(out, "    param {} {}", p.name, p.kind);
        if has_catalog(t) {
            out.push_str("    catalog \"values.csv\"\n");
        }
    }
    out.push('\n');
    let wide = def.pins.iter().map(|p| p.pads.join(" ").len()).max().unwrap_or(0);
    for p in &def.pins {
        let kind = if p.kind == nihilo_ir::PinKind::Ground { "ground" } else { "passive" };
        let _ = writeln!(out, "    pin {:wide$} {} {kind}", p.pads.join(" "), p.name);
    }
    if let Some((a, b)) = def.through {
        let _ = writeln!(out, "    through {} {}", def.pins[a].name, def.pins[b].name);
        if own.series {
            let (element, name, unit) = match def.class {
                PartClass::Resistor => ("resistor", "r", "ohms"),
                PartClass::Capacitor => ("capacitor", "c", "farads"),
                _ => ("inductor", "l", "henries"),
            };
            let _ = writeln!(out, "    model {{ {element} {name} {} {} {unit} value }}", def.pins[a].name, def.pins[b].name);
        }
    }
    let link = crate::values::written(crate::values::LINK_OHM, PartClass::Resistor);
    if def.class == PartClass::Resistor && t.rows.iter().any(|r| r.get("value") == link) {
        let _ = writeln!(out, "    // ASSUMED: {link} stands for a link of 0 ohm.");
    }
    if let Some(s) = source(t, own) {
        let _ = writeln!(out, "    {s}");
    }
    out.push('\n');
    footprint(&mut out, t.footprint(0));
    let (b, at) = (def.body.size_mm, def.body.offset_mm);
    let place = if at.0 == 0.0 && at.1 == 0.0 { String::new() } else { format!(" at {} {} 0mm", mm(at.0), mm(at.1)) };
    let leads = if def.body.leads_mm > 0.0 { format!(" leads {}", mm(def.body.leads_mm)) } else { String::new() };
    let _ = writeln!(out, "    // QUESTION: how large is it? This is the area of its pads, 1 mm high.");
    let _ = writeln!(out, "    body {} x {} x {}{place}{leads}\n}}", mm(b.0), mm(b.1), mm(b.2));
    out
}

fn brief(t: &Type, own: &Own) -> String {
    let l = &own.listed;
    let what = [&l.value, &l.mpn, &l.lcsc, &l.footprint].into_iter().find(|s| !s.is_empty());
    match (own.fitted, own.series, what) {
        (false, ..) => "A place for a part that was not fitted".into(),
        (_, true, _) => format!("{} of the old board, footprint {}", class_word(t.def.class), plain(&l.footprint)),
        (_, _, Some(w)) => format!("{} of the old board", plain(w)),
        _ => match t.footprint(0).pads.iter().filter(|p| p.kind.is_land()).count() {
            1 => "A pad that no list explains".into(),
            n => format!("Something with {n} pads that no list explains"),
        },
    }
}

/// Where this comes from and what is left to find out.
fn comment(out: &mut String, t: &Type, own: &Own) {
    let told = said(&own.listed);
    let _ = writeln!(out, "// Read back from factory files, which tell where the pads are and little more.");
    if !told.is_empty() {
        let _ = writeln!(out, "// The lists say: {told}.");
    }
    let counted = match own.numbers {
        Numbers::Told => None,
        Numbers::FromFirst => Some("the list tells which is the first, and the others are\n// counted counter-clockwise or along the row"),
        Numbers::FromAnchor => {
            Some("the list places the part by one of them, which is\n// taken for the first, and the others are counted from there")
        }
        Numbers::FromCorner => Some("they are counted here, counter-clockwise from\n// the upper left or along the row"),
    };
    if let Some(how) = counted.filter(|_| t.def.pins.len() > 2) {
        let _ = writeln!(out, "// The files do not number the pads; {how}.");
    }
    if own.doubtful {
        out.push_str("// QUESTION: are these all of its pads, and no others? The files do not say which ones\n// belong together; compare with the old board.\n");
    }
    if !own.approximate.is_empty() {
        let _ = writeln!(
            out,
            "// QUESTION: pads {} had a shape that a footprint cannot have. Is the one below\n// good enough?",
            own.approximate.join(", ")
        );
    }
    if !own.fitted {
        out.push_str("// Its pads were empty. To fit it, replace it in hw/main.nhl by the real part.\n");
    } else if !own.series {
        out.push_str(
            "//\n// QUESTION: what does it do? A pin that is not known to be ground is `passive` for\n\
             // now, which no check minds. Take names and kinds from its datasheet (`power-in`,\n\
             // `input supply ..`, `output`) and add a `model` or a `behavior` if the simulation is\n\
             // to know it: `nihilo explain packages` says how.\n",
        );
    }
    out.push('\n');
}

fn said(l: &Listed) -> String {
    let named = [
        ("value", &l.value),
        ("footprint", &l.footprint),
        ("maker", &l.maker),
        ("part number", &l.mpn),
        ("LCSC", &l.lcsc),
        ("description", &l.description),
    ];
    let one = |(n, v): &(&str, &String)| (!v.is_empty()).then(|| format!("{n} {}", plain(v)));
    named.iter().filter_map(one).collect::<Vec<_>>().join(", ")
}

fn source(t: &Type, own: &Own) -> Option<String> {
    let l = &own.listed;
    // The drawing follows the angle that the list gave the assembler.
    let placed = "cpl 0deg";
    if has_catalog(t) {
        return Some(format!("source {{ {placed} }}"));
    }
    if own.series || !own.fitted || l.mpn.is_empty() && l.lcsc.is_empty() {
        return None;
    }
    let mut items = Vec::new();
    if !l.maker.is_empty() {
        items.push(format!("maker {}", quoted(&l.maker)));
    }
    if !l.mpn.is_empty() {
        items.push(format!("mpn {}", quoted(&l.mpn)));
    }
    if !l.lcsc.is_empty() {
        items.push(format!("lcsc {}", quoted(&l.lcsc)));
        items.push(if l.rot.is_some() { placed.to_string() } else { "by-hand".into() });
    }
    Some(format!("source {{ {} }}", items.join("; ")))
}

fn footprint(out: &mut String, f: &Footprint) {
    let _ = writeln!(out, "    footprint {} {{", quoted(&f.name));
    for p in &f.pads {
        let at = format!("at {} {}", mm(p.x), mm(p.y));
        let size = |(w, h): (f64, f64)| if w == h { mm(w) } else { format!("{} x {}", mm(w), mm(h)) };
        if p.kind == PadKind::Npth {
            let _ = writeln!(out, "        hole {} {at}", size(p.drill.unwrap_or((p.w, p.h))));
            continue;
        }
        let shape = match p.shape {
            PadShape::Rect => "rect",
            PadShape::RoundRect => "roundrect",
            PadShape::Oval => "oval",
            PadShape::Circle => "circle",
        };
        let kind = if p.kind == PadKind::Tht { "tht " } else { "" };
        let drill = p.drill.map_or(String::new(), |d| format!(" drill {}", size(d)));
        let paste = if p.kind == PadKind::Smd && !p.paste { " no-paste" } else { "" };
        let _ = writeln!(out, "        pad {} {kind}{shape} {} x {} {at}{drill}{paste}", p.num, mm(p.w), mm(p.h));
    }
    let r = f.courtyard;
    let _ = writeln!(
        out,
        "        courtyard {} x {} at {} {}\n    }}",
        mm(r.x1 - r.x0),
        mm(r.y1 - r.y0),
        mm((r.x0 + r.x1) / 2.0),
        mm((r.y0 + r.y1) / 2.0)
    );
}
