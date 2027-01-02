//! Footprints from the drawing of the case: against the library of KiCad, which only this test
//! reads, and against what datasheets say about numbers and places.

use nihilo_ir::*;
use nihilo_lang::{Compiled, Package, Project, compile};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// One part with this footprint and a pin for each of its pads.
fn compiled(drawing: &str, pads: &[String]) -> Compiled {
    let pins: String = pads.iter().map(|p| format!("pin {p} P{p} passive\n")).collect();
    let mut project = Project::detached();
    let source = format!(
        "part Case {{\n class other\n {pins} body 1mm x 1mm x 1mm\n source {{ by-hand }}\n footprint \"X\" {{\n{drawing}\n}}\n}}\ndevice D {{\n net GND ground\n u: Case\n board {{ size 60mm x 60mm }}\n}}\n"
    );
    project.overlay.insert("hw/main.nhl".into(), source);
    compile(&project)
}

fn drawn(drawing: &str, pads: &[String]) -> Footprint {
    let c = compiled(drawing, pads);
    let d = c.design.unwrap_or_else(|| panic!("{drawing}: {:#?}", c.diags.0));
    d.def(0).footprints[0].clone()
}

fn numbers(count: usize) -> Vec<String> {
    (1..=count).map(|n| n.to_string()).collect()
}

fn refused(drawing: &str) -> String {
    let c = compiled(drawing, &numbers(1));
    let first = c.diags.0.iter().find(|d| d.is_error()).unwrap_or_else(|| panic!("{drawing} was taken"));
    format!("{} {}; {}", first.code, first.message, first.help.as_deref().unwrap_or(""))
}

const KICAD: &str = "/usr/share/kicad/footprints";

/// Number, place and size of the pads with copper; KiCad counts y downwards.
fn theirs(file: &str) -> BTreeMap<String, [f64; 4]> {
    let text = std::fs::read_to_string(Path::new(KICAD).join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let after = |line: &str, word: &str| -> Vec<f64> {
        let rest = &line[line.find(word).unwrap() + word.len()..];
        rest[..rest.find(')').unwrap()].split_whitespace().map(|n| n.parse().unwrap()).collect()
    };
    let mut out = BTreeMap::new();
    for line in text.lines().filter(|l| l.trim_start().starts_with("(pad ") && l.contains("F.Cu") && !l.contains("thru_hole")) {
        let num = line.split_whitespace().nth(1).unwrap().trim_matches('"').to_string();
        let (at, size) = (after(line, "(at "), after(line, "(size "));
        out.insert(num, [at[0], -at[1], size[0], size[1]]);
    }
    out
}

/// Dimensions are those of the JEDEC outlines MS-012, MS-026, MO-153, MO-220 and MO-178.
#[test]
fn lands_are_those_of_kicad() {
    if !Path::new(KICAD).is_dir() {
        eprintln!("no KiCad library in {KICAD}: nothing compared");
        return;
    }
    let soic = "span 5.8mm..6.2mm lead 0.4mm..1.27mm x 0.31mm..0.51mm";
    let lqfp = "lead 0.45mm..0.75mm x 0.17mm..0.27mm";
    let all = [
        ("Package_SO.pretty/SOIC-8_3.9x4.9mm_P1.27mm.kicad_mod", format!("dual 8 pitch 1.27mm {soic}"), 8),
        ("Package_SO.pretty/SOIC-16_3.9x9.9mm_P1.27mm.kicad_mod", format!("dual 16 pitch 1.27mm {soic}"), 16),
        ("Package_QFP.pretty/LQFP-48_7x7mm_P0.5mm.kicad_mod", format!("quad 48 pitch 0.5mm span 8.8mm..9.2mm {lqfp}"), 48),
        ("Package_QFP.pretty/LQFP-64_10x10mm_P0.5mm.kicad_mod", format!("quad 64 pitch 0.5mm span 11.8mm..12.2mm {lqfp}"), 64),
        (
            "Package_SO.pretty/TSSOP-20_4.4x6.5mm_P0.65mm.kicad_mod",
            "dual 20 pitch 0.65mm span 6.2mm..6.6mm lead 0.45mm..0.75mm x 0.19mm..0.3mm".into(),
            20,
        ),
        (
            "Package_DFN_QFN.pretty/QFN-24-1EP_4x4mm_P0.5mm_EP2.6x2.6mm.kicad_mod",
            "quad 24 pitch 0.5mm span 3.9mm..4.1mm flat 0.3mm..0.5mm x 0.18mm..0.3mm\nthermal 25 2.6mm x 2.6mm".into(),
            25,
        ),
        ("Package_TO_SOT_SMD.pretty/SOT-23-5.kicad_mod", "sot 5 pitch 0.95mm span 2.6mm..3mm lead 0.3mm..0.6mm x 0.3mm..0.5mm".into(), 5),
    ];
    for (file, drawing, count) in all {
        let (ours, theirs) = (drawn(&drawing, &numbers(count)), theirs(file));
        assert_eq!((ours.pads.len(), theirs.len()), (count, count), "{file}");
        for p in &ours.pads {
            let [x, y, w, h] = theirs[&p.num];
            let (place, size) = ((p.x - x).abs().max((p.y - y).abs()), (p.w - w).abs().max((p.h - h).abs()));
            assert!(place <= 0.013 && size <= 0.0751, "{file}, pad {}: {p:?}, KiCad {:?}", p.num, theirs[&p.num]);
        }
    }
}

#[test]
fn pins_are_counted_against_the_clock() {
    let at = |fp: &Footprint| fp.pads.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>();
    // A place for every pin that can be told from the numbers alone.
    let fp = drawn("quad 2 x 1 pitch 1mm span 4mm x 6mm pad 1mm x 0.5mm rect", &numbers(6));
    assert_eq!(at(&fp), [(-2.0, 0.5), (-2.0, -0.5), (0.0, -3.0), (2.0, -0.5), (2.0, 0.5), (0.0, 3.0)]);
    assert_eq!([(fp.pads[0].w, fp.pads[0].h), (fp.pads[2].w, fp.pads[2].h)], [(1.0, 0.5), (0.5, 1.0)]);
    let fp = drawn("sot 3 pitch 0.95mm span 2mm pad 1mm x 0.6mm", &numbers(3));
    assert_eq!(at(&fp), [(-1.0, 0.95), (-1.0, -0.95), (1.0, 0.0)]);
    let fp = drawn("sot 4 pitch 2.3mm span 6.7mm..7.3mm lead 0.75mm..1mm x 0.6mm..0.82mm tab 2.9mm..3.15mm", &numbers(4));
    let (lead, tab) = (&fp.pads[0], &fp.pads[3]);
    assert!(lead.y == 2.3 && (tab.x, tab.y) == (-lead.x, 0.0) && tab.w == lead.w, "{fp:?}");
    assert!((3.0..3.4).contains(&tab.h) && (0.8..1.1).contains(&lead.h), "{fp:?}");
}

/// JEDEC leaves out I, O, Q, S, X and Z: after Y comes AA.
#[test]
fn balls_have_the_letters_of_jedec() {
    let names: Vec<String> = ["A", "H", "J", "P", "R", "T", "U", "Y", "AA", "AB"].iter().map(|r| format!("{r}1")).collect();
    let taken: BTreeSet<&String> = names.iter().collect();
    let gone: Vec<String> =
        "A B C D E F G H J K L M N P R T U V W Y AA AB".split(' ').map(|r| format!("{r}1")).filter(|n| !taken.contains(n)).collect();
    let fp = drawn(&format!("grid 1 x 22 pitch 0.8mm pad 0.4mm without {}", gone.join(" ")), &names);
    assert_eq!(fp.pads.iter().map(|p| p.num.clone()).collect::<Vec<_>>(), names);
    let fp = drawn("grid 2 x 2 pitch 0.4mm x 0.5mm pad 0.2mm without A1", &["A2", "B1", "B2"].map(String::from));
    let all: Vec<_> = fp.pads.iter().map(|p| (p.num.as_str(), p.x, p.y, p.shape)).collect();
    let round = PadShape::Circle;
    assert_eq!(all, [("A2", 0.2, 0.25, round), ("B1", -0.2, -0.25, round), ("B2", 0.2, -0.25, round)]);
}

#[test]
fn heat_goes_through_the_board_and_paste_beside_the_holes() {
    let fp = drawn("thermal 1 4.5mm x 3mm at 1mm 0mm vias", &numbers(1));
    let (pad, vias) = (&fp.pads[0], &fp.pads[1..]);
    assert!(pad.kind == PadKind::Smd && !pad.paste && (pad.w, pad.h) == (4.5, 3.0), "{pad:?}");
    let places: Vec<_> = vias.iter().map(|v| (v.num.as_str(), v.kind, v.x, v.y, v.w, v.drill)).collect();
    let drill = Some((0.3, 0.3));
    assert_eq!(places, [("1", PadKind::Via, 0.25, 0.0, 0.6, drill), ("1", PadKind::Via, 1.75, 0.0, 0.6, drill)]);
    let area: f64 = fp.windows.iter().map(|w| w.area.width() * w.area.height()).sum();
    assert_eq!(fp.windows.len(), 6);
    assert!((area / (4.5 * 3.0) - 0.6).abs() < 1e-4, "{area}");
    for w in &fp.windows {
        assert!(w.pad == 0 && w.area.x0 >= -1.25 && w.area.x1 <= 3.25 && w.area.y0 >= -1.5 && w.area.y1 <= 1.5, "{w:?}");
        for v in vias {
            let (dx, dy) = ((w.area.x0 - v.x).max(v.x - w.area.x1).max(0.0), (w.area.y0 - v.y).max(v.y - w.area.y1).max(0.0));
            assert!(dx.hypot(dy) >= 0.15, "paste over the hole at {} {}", v.x, v.y);
        }
    }
    let fp = drawn("thermal 1 3mm x 3mm paste 1 x 1 cover 50% vias 3 x 2 pitch 1mm drill 0.2mm", &numbers(1));
    assert_eq!((fp.windows.len(), fp.pads.len()), (1, 7));
    assert_eq!((fp.pads[1].x, fp.pads[1].y, fp.pads[1].w), (-1.0, 0.5, 0.5));
}

#[test]
fn what_cannot_be_drawn_is_refused() {
    for (drawing, says) in [
        ("dual 7 pitch 1mm span 5mm pad 1mm x 0.5mm", "E021 expected an even pin count"),
        ("quad 10 pitch 1mm span 5mm pad 1mm x 0.5mm", "E021 expected a pin count that four sides can share"),
        ("sot 6 pitch 1mm span 5mm pad 1mm x 0.5mm", "E021 expected 3 or 5 pins"),
        ("dual 8 pitch 1mm span 5mm..6mm pad 1mm x 0.5mm", "E021 expected one length"),
        ("dual 8 pitch 1mm span 5mm lead 3mm x 0.5mm", "E021 expected leads that end before they meet"),
        ("dual 8 pitch 1mm span ..5mm lead 1mm x 0.5mm", "E021 expected the smallest and the largest length"),
        ("dual 8 pitch 1mm", "E021 `dual` needs the distance"),
        ("dual 100000 pitch 1mm span 5mm pad 1mm x 0.5mm", "E021 expected no more than 4000 pins"),
        ("grid 3000 x 3000 pitch 1mm pad 0.5mm", "E021 expected no more than 4000 balls"),
        ("grid 2 x 2 pitch 1mm pad 0.5mm without C1", "E021 expected a ball of this grid"),
        ("thermal 1 1mm x 1mm vias", "E021 there is no place for vias"),
        ("thermal 1 1mm x 1mm vias 3 x 3 pitch 1mm", "E021 expected a pad that holds its vias"),
        ("thermal 1 1mm x 1mm cover 150%", "E021 expected a share of the pad"),
        ("thermal 1 3mm x 3mm vias pitch 1mm", "E021 `pitch` needs to know how many vias"),
    ] {
        let found = refused(drawing);
        assert!(found.starts_with(says), "{drawing}: {found}");
    }
}

/// Packages with a text each, and the only error of a device that has a `Case`.
fn sharing(packages: &[(&str, &str)], main: &str) -> Result<Design, String> {
    let mut project = Project::detached();
    for (path, text) in packages {
        let files = [("package.nhl".to_string(), format!("package \"1.0.0\"\n{text}").into_bytes().into())].into();
        project.registry.insert(Package { path: path.to_string(), files });
    }
    project.overlay.insert("hw/main.nhl".into(), main.into());
    let c = compile(&project);
    let errors: Vec<&Diag> = c.diags.0.iter().filter(|d| d.is_error()).collect();
    match (c.design, &errors[..]) {
        (Some(d), []) => Ok(d),
        (_, [one, ..]) => Err(format!("{} {}; {}", one.code, one.message, one.help.as_deref().unwrap_or(""))),
        _ => panic!("no design and no error"),
    }
}

/// One part in two lengths: what the case opens for the one is not what it opens for the other.
#[test]
fn a_footprint_has_openings_of_its_own() {
    let pads = "dual 2 pitch 1mm span 4mm pad 1mm x 1mm";
    let part = |long: &str| {
        format!(
            "part Turn {{ class switch; pin 1 A passive; pin 2 B passive; param long number 0; source {{ by-hand }}
             footprint \"SHORT\" {{ {pads} }}
             footprint \"LONG\" {{ {pads}; {long} }}
             body 3mm x 3mm x 2mm; opening shaft 7mm x 7mm at 0mm 0mm 15mm }}
             device D {{ net GND ground; u: Turn; board {{ size 30mm x 30mm }} }}"
        )
    };
    let tips = |long: &str| {
        sharing(&[], &part(long)).map(|d| {
            let of = |i: usize| d.def(0).footprints[i].body.as_ref().unwrap_or(&d.def(0).body).clone();
            [of(0).tip_mm(), of(1).tip_mm(), of(1).top_mm()]
        })
    };
    assert_eq!(tips("body 3mm x 3mm x 4mm"), Ok([15.0, 15.0, 4.0]));
    // In whatever order they stand.
    for long in
        ["body 3mm x 3mm x 4mm; opening shaft 7mm x 7mm at 0mm 0mm 20mm", "opening shaft 7mm x 7mm at 0mm 0mm 20mm; body 3mm x 3mm x 4mm"]
    {
        assert_eq!(tips(long), Ok([15.0, 20.0, 4.0]), "{long}");
    }
    let bare = tips("opening shaft 7mm x 7mm at 0mm 0mm 20mm").unwrap_err();
    assert!(bare.starts_with("E022 footprint LONG has an `opening`, and no `body`"), "{bare}");
}

#[test]
fn a_footprint_is_shared() {
    let two = |d: &str| format!("footprint \"TWO\" {{ dual 2 pitch 1mm span {d} pad 1mm x 1mm }}");
    let part = "part Case { class other; pin 1 A passive; pin 2 B passive; body 1mm x 1mm x 1mm; source { by-hand }; footprint \"TWO\" }";
    let device = "device D { net GND ground; u: Case; board { size 30mm x 30mm } }";
    let span = |d: Result<Design, String>| d.map(|d| d.def(0).footprints[0].pads[1].x * 2.0);
    let cases = ("cases/a", &two("4mm")[..]);
    // From another package, from the same file, and through the package of the part.
    assert_eq!(span(sharing(&[cases], &format!("use cases/a\n{part}\n{device}"))), Ok(4.0));
    assert_eq!(span(sharing(&[], &format!("{part}\n{}\n{device}", two("6mm")))), Ok(6.0));
    let of_part = format!("use cases/a\n{part}");
    assert_eq!(span(sharing(&[cases, ("chip/x", &of_part)], &format!("use chip/x\n{device}"))), Ok(4.0));
    // What is meant has to be clear, and has to be there.
    let both = sharing(&[cases, ("cases/b", &two("5mm"))], &format!("use cases/a cases/b\n{part}\n{device}")).unwrap_err();
    assert!(both.starts_with("E041 footprint \"TWO\" is defined in cases/a and in cases/b"), "{both}");
    let none = sharing(&[], &format!("{part}\n{device}")).unwrap_err();
    assert!(none.starts_with("E040 there is no footprint \"TWO\""), "{none}");
    let twice = sharing(&[], &format!("{part}\n{}\n{}\n{device}", two("6mm"), two("6mm"))).unwrap_err();
    assert!(twice.starts_with("E041 footprint \"TWO\" is defined twice"), "{twice}");
}
