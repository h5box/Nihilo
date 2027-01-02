//! The `board`, `enclosure`, `limits` and `evolve` blocks of a device.

use crate::elab::{Elab, PartBuild};
use crate::parser::{Arg, Node as Syntax, Value};
use crate::partdef::{ParamValue, SIDES, same};
use crate::read::{Args, Words, each_node, quantity, range, unknown, wrong};
use crate::scenario::{find_part, measured_net};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use std::collections::BTreeMap;

const BOARD_WORDS: &[&str] = &[
    "size",
    "circle",
    "corner",
    "thickness",
    "layers",
    "stackup",
    "copper",
    "color",
    "finish",
    "screws",
    "outline",
    "hole",
    "cutout",
    "heatsink",
    "rules",
    "place",
    "text",
    "magnet",
    "body",
    "test-points",
    "vias",
];

const FINISHES: &Words<Finish> = &[("hasl", Finish::Hasl), ("leaded-hasl", Finish::LeadedHasl), ("enig", Finish::Enig)];

/// Boards are cut from sheets that exist: `value` if it is one of them.
fn sold(n: &Syntax, value: f64, all: &[f64], unit: &str) -> Result<f64, Diag> {
    let nearest = all.iter().copied().min_by(|a, b| (a - value).abs().total_cmp(&(b - value).abs())).unwrap_or(value);
    if (nearest - value).abs() < 1e-3 {
        return Ok(nearest);
    }
    let (word, value) = (&n.head.text, (value * 1000.0).round() / 1000.0);
    let all: Vec<String> = all.iter().map(f64::to_string).collect();
    let text = format!("no factory sells boards of `{word} {value}{unit}`");
    let help = format!("the nearest is `{word} {nearest}{unit}`; there are {} {unit}", all.join(", "));
    Err(Diag::error("E021", text).at(&n.head.span).help(help))
}

/// `on base`, and otherwise what is usual.
const HALVES: &Words<Face> = &[("base", Face::Bottom), ("lid", Face::Top)];

/// `text "plus" at 10mm 20mm rot 90deg size 6mm on base` or `text "RESET" beside sw`
fn case_text(d: &Design, a: &mut Args) -> Result<CaseText, Diag> {
    let arg = a.next("a text in quotes")?;
    let text = arg.str().filter(|t| !t.trim().is_empty()).ok_or_else(|| wrong(arg, "a text in quotes"))?;
    let mut t = CaseText { text: text.into(), face: Face::Top, x_mm: 0.0, y_mm: 0.0, rot_deg: 0.0, size_mm: 5.0, beside: None };
    if a.eat("beside") {
        t.beside = Some(BesidePart { part: find_part(d, a.next("a part")?)?, face: None });
    } else {
        a.expect("at")?;
        (t.x_mm, t.y_mm) = (a.mm()?, a.mm()?);
    }
    while let Some(at) = a.peek() {
        match at.word() {
            _ if a.eat("rot") => t.rot_deg = a.quantity(Unit::Degree)?,
            _ if a.eat("size") => t.size_mm = a.size()?,
            _ if a.eat("on") => {
                t.face = a.one_of("a half of the case", HALVES)?;
                if let Some(b) = &mut t.beside {
                    b.face = Some(t.face);
                }
            }
            _ => return Err(wrong(at, "what belongs to a text").help("known are `rot 90deg`, `size 6mm` and `on base`")),
        }
    }
    Ok(t)
}

/// `magnet 10mm x 2mm at 10mm 15mm 30mm 15mm on lid`
fn magnets(a: &mut Args) -> Result<Vec<Magnet>, Diag> {
    let (across_mm, thick_mm) = a.size2()?;
    a.expect("at")?;
    let mut middles = vec![(a.mm()?, a.mm()?)];
    while a.peek().is_some_and(|p| p.num().is_some()) {
        middles.push((a.mm()?, a.mm()?));
    }
    let face = if a.eat("on") { a.one_of("a half of the case", HALVES)? } else { Face::Bottom };
    Ok(middles.into_iter().map(|(x_mm, y_mm)| Magnet { across_mm, thick_mm, face, x_mm, y_mm }).collect())
}

/// `door 50mm x 24mm at 30mm 20mm on lid`
fn door(a: &mut Args) -> Result<Door, Diag> {
    let (wide_mm, high_mm) = a.size2()?;
    a.expect("at")?;
    let (x_mm, y_mm) = (a.mm()?, a.mm()?);
    let face = if a.eat("on") { a.one_of("a half of the case", HALVES)? } else { Face::Bottom };
    Ok(Door { wide_mm, high_mm, face, x_mm, y_mm })
}

/// `"M2.5"`: thread, clearance hole and room for the head of an ISO 7380 or
/// DIN 912 screw.
fn screw(a: &mut Args) -> Result<BoardHole, Diag> {
    let arg = a.next("a screw size in quotes")?;
    let (thread_mm, drill_mm, keepout_mm) = match arg.str() {
        Some("M2") => (2.0, 2.2, 4.4),
        Some("M2.5") => (2.5, 2.7, 5.4),
        Some("M3") => (3.0, 3.2, 6.4),
        _ => return Err(wrong(arg, "\"M2\", \"M2.5\" or \"M3\"")),
    };
    Ok(BoardHole { x_mm: 0.0, y_mm: 0.0, thread_mm, drill_mm, keepout_mm })
}

/// `at 60mm 0mm corner 3mm` for every corner. Whether it can be drawn and milled is judged where
/// there is geometry.
fn outline(n: &Syntax, b: &mut BoardSpec, stated: &mut Stated, diags: &mut Diags) {
    let before = diags.0.len();
    let mut corners: Vec<Corner> = Vec::new();
    each_node(n.block.as_deref().unwrap_or(&[]), "`outline`", &["at"], diags, |c, at, _| {
        if c.head.text != "at" {
            return Ok(false);
        }
        if corners.len() == MOST_CORNERS {
            let text = format!("an outline has {MOST_CORNERS} corners at most");
            return Err(Diag::error("E021", text).at(at).help("an arc needs no corners of its own: `corner` rounds one off"));
        }
        let mut a = Args::new(c);
        let (x_mm, y_mm) = (a.mm()?, a.mm()?);
        let r_mm = if a.eat("corner") { a.gap()? } else { 0.0 };
        corners.push(Corner { x_mm, y_mm, r_mm });
        a.done()?;
        Ok(true)
    });
    if diags.0.len() > before {
        return;
    }
    let least = |f: fn(&Corner) -> f64| corners.iter().map(f).fold(f64::INFINITY, f64::min);
    let (left, low) = (least(|c| c.x_mm), least(|c| c.y_mm));
    if corners.len() < 3 {
        let help = "write `at 0mm 0mm`, `at 60mm 0mm corner 3mm` and so on, once around the board";
        diags.push(Diag::error("E021", "an outline has three corners at least").at(&n.head.span).help(help));
        return;
    }
    if left != 0.0 || low != 0.0 {
        let text = format!("the outline begins at {left} mm from the left and {low} mm from below");
        let help = "coordinates count from the lower left corner of the rectangle around the board, so the smallest are 0mm";
        diags.push(Diag::error("E021", text).at(&n.head.span).help(help));
        return;
    }
    // Twice the area, positive if they run counter-clockwise.
    let twice = |(p, q): (&Corner, &Corner)| p.x_mm * q.y_mm - q.x_mm * p.y_mm;
    let area: f64 = corners.iter().zip(corners.iter().cycle().skip(1)).map(twice).sum();
    if area < 0.0 {
        corners.reverse();
    }
    let most = |f: fn(&Corner) -> f64| corners.iter().map(f).fold(0.0, f64::max);
    (b.width_mm, b.height_mm, b.corner_mm) = (most(|c| c.x_mm), most(|c| c.y_mm), 0.0);
    stated.insert("size".into(), n.head.span.clone());
    b.outline = corners;
}

pub fn board_statement(n: &Syntax, at: &Span, b: &mut BoardSpec, stated: &mut Stated, diags: &mut Diags) -> Result<(), Diag> {
    let mut a = Args::new(n);
    let holes = b.holes.len();
    stated.insert(n.head.text.clone(), at.clone());
    match n.head.text.as_str() {
        "size" | "circle" | "outline" if ["size", "circle", "outline"].iter().filter(|w| stated.contains_key(**w)).count() > 1 => {
            let text = "a board has a `size`, or it is a `circle`, or it has an `outline`";
            return Err(Diag::error("E021", text).at(at).help("leave all but one of them out"));
        }
        "outline" => {
            outline(n, b, stated, diags);
            return a.done();
        }
        "size" => (b.width_mm, b.height_mm) = a.size2()?,
        "circle" => {
            let across = a.size()?;
            (b.width_mm, b.height_mm, b.corner_mm) = (across, across, across / 2.0);
        }
        "corner" if stated.contains_key("outline") => {
            let help = "write it behind the corner it is for: `at 60mm 0mm corner 3mm`";
            return Err(Diag::error("E021", "a board with an `outline` has a radius for each corner").at(at).help(help));
        }
        "corner" if stated.contains_key("circle") => {
            return Err(Diag::error("E021", "a board that is a `circle` has no corners").at(at).help("leave `corner` out"));
        }
        "corner" => b.corner_mm = a.gap()?,
        "cutout" => {
            let round = a.eat("circle");
            let (w_mm, h_mm) = if round { a.size().map(|across| (across, across))? } else { a.size2()? };
            let (x_mm, y_mm) = if a.eat("at") { (a.mm()?, a.mm()?) } else { (b.width_mm / 2.0, b.height_mm / 2.0) };
            let corner_mm = match round {
                true => w_mm / 2.0,
                false if a.eat("corner") => a.size()?,
                false => Cutout::CUTTER_MM / 2.0,
            };
            let rot_deg = if !round && a.eat("rot") { a.quantity(Unit::Degree)? } else { 0.0 };
            stated.insert(format!("cutout {}", b.cutouts.len()), at.clone());
            b.cutouts.push(Cutout { x_mm, y_mm, w_mm, h_mm, corner_mm, rot_deg });
        }
        "thickness" => b.thickness_mm = sold(n, a.size()?, BOARD_THICKNESSES_MM, "mm")?,
        "layers" => {
            let arg = a.next("a layer count")?;
            match arg.num() {
                Some(q) if [2.0, 4.0, 6.0].contains(&q.value) => b.layers = q.value as u8,
                _ => return Err(wrong(arg, "2, 4 or 6")),
            }
        }
        "stackup" => {
            let arg = a.next("the name of a build in quotes")?;
            let known = arg.str().and_then(|name| Stackup::ALL.iter().find(|s| s.name == name));
            let names: Vec<String> = Stackup::ALL.iter().map(|s| format!("\"{}\"", s.name)).collect();
            b.stackup = Some(known.ok_or_else(|| wrong(arg, &format!("one of {}", names.join(", "))))?.name.into());
        }
        "copper" => b.copper_um = sold(n, a.positive(Unit::Metre)? * 1e6, &COPPERS_UM.map(|c| c.0), "um")?,
        "color" => {
            let words: Vec<(&'static str, &'static str)> = MASK_COLORS.iter().map(|c| (*c, *c)).collect();
            b.color = a.one_of("a solder-mask colour", &words)?.into();
        }
        "finish" => b.finish = a.one_of("a finish", FINISHES)?,
        // screws "M2.5" inset 3.5mm: one in every corner
        "screws" => {
            let hole = screw(&mut a)?;
            if a.eat("circle") {
                let across = a.size()?;
                a.eat("count");
                let count = a.some("a number of screws")?;
                let from = if a.eat("from") { a.quantity(Unit::Degree)? } else { 0.0 };
                for i in 0..count.min(MOST_SCREWS) {
                    let (s, c) = sin_cos_deg(from + 360.0 * f64::from(i) / f64::from(count));
                    // A thousandth is less than any drill keeps, and reads better.
                    let at = |middle: f64, way: f64| ((middle + across / 2.0 * way) * 1e3).round() / 1e3;
                    b.holes.push(BoardHole { x_mm: at(b.width_mm / 2.0, c), y_mm: at(b.height_mm / 2.0, s), ..hole });
                }
                for i in holes..b.holes.len() {
                    stated.insert(hole_name(i), n.head.span.clone());
                }
                return a.done();
            }
            a.eat("inset");
            let d = a.size()?;
            // `size` may come later, so remember the inset as negative corners.
            for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
                b.holes.push(BoardHole { x_mm: sx * d, y_mm: sy * d, ..hole });
            }
        }
        "hole" => {
            let hole = screw(&mut a)?;
            a.eat("at");
            b.holes.push(BoardHole { x_mm: a.size()?, y_mm: a.size()?, ..hole });
        }
        // heatsink bottom 30mm x 30mm at 25mm 20mm 4C/W through 0.5C/W with 8W weighs 40g of aluminium
        "heatsink" => {
            let side = a.one_of("the side that it lies on", &[("top", Face::Top), ("bottom", Face::Bottom)])?;
            let (width_mm, height_mm) = a.size2()?;
            a.eat("at");
            let (x_mm, y_mm) = (a.size()?, a.size()?);
            let to_air = a.positive(Unit::CelsiusPerWatt)?;
            // heatsink bottom 56mm x 56mm at 38mm 38mm 4.5C/W gap 3mm on brass spacers 5.5mm
            let gap = if a.eat("gap") {
                let mm = a.size()?;
                let spacers = if a.eat("on") {
                    // W/mK at 20 C of the usual kinds: CuZn39Pb3, EN AW-6061, 1.4301, polyamide 6.6.
                    let kinds = [("brass", 120.0), ("aluminium", 167.0), ("steel", 15.0), ("nylon", 0.25)];
                    let conductivity = a.one_of("what the spacers are made of", &kinds)?;
                    a.expect("spacers")?;
                    Some(Spacers { across_mm: a.size()?, conductivity })
                } else {
                    None
                };
                Some(Gap { mm, spacers })
            } else {
                None
            };
            if gap.is_none() && !a.eat("through") {
                return Err(Diag::error("E021", "a heat sink says what lies between it and the board").at(&n.head.span).help(
                    "add the pad's thickness divided by its conductivity and area: `through 0.5C/W`; or how thick the air is: `gap 3mm`",
                ));
            }
            let through = if gap.is_none() { a.positive(Unit::CelsiusPerWatt)? } else { 0.0 };
            let watts = if a.eat("with") { a.positive(Unit::Watt)? } else { 0.0 };
            let stores = if a.eat("weighs") {
                let grams = a.positive(Unit::Gram)?;
                if !a.eat("of") {
                    return Err(Diag::error("E021", "a heat sink that weighs something says what it is made of")
                        .at(&n.head.span)
                        .help("each metal holds another amount of heat: `weighs 40g of aluminium`, or `copper`, or `steel`"));
                }
                // Joules per gram and kelvin at 25 C.
                grams * a.one_of("its metal", &[("aluminium", 0.897), ("copper", 0.385), ("steel", 0.46)])?
            } else {
                0.0
            };
            stated.insert(sink_name(b.heatsinks.len()), at.clone());
            b.heatsinks.push(HeatSink { side, x_mm, y_mm, width_mm, height_mm, to_air, through, gap, watts, stores });
        }
        // body "18650 cell" 65mm x 18mm x 18mm at 30mm 20mm rot 90 above 3mm weighs 47g
        "body" => {
            let name = a.string("what it is, in quotes")?.to_string();
            let (w, h) = a.size2()?;
            a.eat("x");
            let size_mm = (w, h, a.size()?);
            a.expect("at")?;
            let (x_mm, y_mm) = (a.mm()?, a.mm()?);
            let rot_deg = if a.eat("rot") { a.quantity(Unit::Degree)? } else { 0.0 };
            let side = a.one_of("the side of the board that it lies on", &[("above", Face::Top), ("below", Face::Bottom)])?;
            let above_mm = a.gap()?;
            let mass_g = if a.eat("weighs") { Some(a.positive(Unit::Gram)?) } else { None };
            b.bodies.push(LooseBody { name, side, size_mm, x_mm, y_mm, rot_deg, above_mm, mass_g });
            stated.insert(LooseBody::said(b.bodies.len() - 1), at.clone());
        }
        "rules" => {
            const WORDS: &[&str] = &[
                "track",
                "power-track",
                "clearance",
                "via",
                "edge",
                "hole-to-hole",
                "hole-clearance",
                "part-gap",
                "mask-margin",
                "silk-width",
                "silk-text",
            ];
            let rules = &mut b.rules;
            each_node(n.block.as_deref().unwrap_or(&[]), "`rules`", WORDS, diags, |r, at, _| {
                let mut a = Args::new(r);
                stated.insert(r.head.text.clone(), at.clone());
                match r.head.text.as_str() {
                    "track" => rules.track_mm = a.size()?,
                    "power-track" => rules.power_track_mm = a.size()?,
                    "clearance" => rules.clearance_mm = a.size()?,
                    // via 0.6mm drill 0.3mm
                    "via" => {
                        rules.via_mm = a.size()?;
                        a.eat("drill");
                        rules.via_drill_mm = a.size()?;
                    }
                    "edge" => rules.edge_mm = a.size()?,
                    "hole-to-hole" => rules.hole_to_hole_mm = a.size()?,
                    "hole-clearance" => rules.hole_clearance_mm = a.size()?,
                    "part-gap" => rules.part_gap_mm = a.size()?,
                    "mask-margin" => rules.mask_margin_mm = a.gap()?,
                    "silk-width" => rules.silk_width_mm = a.size()?,
                    "silk-text" => rules.silk_text_mm = a.size()?,
                    _ => return Ok(false),
                }
                a.done()?;
                Ok(true)
            });
            if rules.via_drill_mm >= rules.via_mm {
                return Err(Diag::error("E021", "a via needs copper around its hole")
                    .at(&n.head.span)
                    .help("for example `via 0.6mm drill 0.3mm`"));
            }
        }
        _ => return Err(unknown(&n.head, "`board`", BOARD_WORDS)),
    }
    for i in holes..b.holes.len() {
        stated.insert(hole_name(i), at.clone());
    }
    a.done()
}

/// Where the usual rules would only just let tracks out from between pins, or not at all, others that
/// cost no more are taken, unless the source has its own.
pub fn finer_rules(d: &mut Design, stated: &Stated) -> Option<Diag> {
    // From one pin to the next. With the usual rules 0.4 mm take a track beside a track and nothing else.
    const ROOM_MM: f64 = 0.05;
    if ["track", "clearance", "via"].iter().any(|word| stated.contains_key(*word)) {
        return None;
    }
    let finer = d.board.finer()?;
    let narrow = d.board.rules.track_mm + d.board.rules.clearance_mm + ROOM_MM;
    let pitch = |id: PartId| {
        let pads = &d.footprint(id).pads;
        let apart = |a: &Pad, b: &Pad| ((a.x - b.x).powi_(2) + (a.y - b.y).powi_(2)).sqrt();
        let pairs = pads.iter().enumerate().flat_map(|(i, a)| pads[i + 1..].iter().map(move |b| (a, b)));
        pairs.filter(|(a, b)| a.num != b.num).map(|(a, b)| apart(a, b)).fold(f64::INFINITY, f64::min)
    };
    let (id, mm) = d.real_parts().map(|(id, _)| (id, pitch(id))).min_by(|a, b| a.1.total_cmp(&b.1)).filter(|x| x.1 < narrow - 1e-6)?;
    d.board.rules = finer;
    let mm = (mm * 1000.0).round() / 1000.0;
    let text = format!("took `{}`: the pins of {} are {mm} mm apart", finer.words(), d.parts[id].path);
    let help = "the factory asks no more for it; `rules` in `board` with a `track`, `clearance` or `via` of your own say otherwise";
    Some(Diag::note("I006", text).at_opt(d.parts[id].origin.as_ref()).about(d.parts[id].path.clone()).help(help))
}

/// More than any board has, and few enough to compare every side with every other.
const MOST_CORNERS: usize = 200;
/// More would not fit on any board.
const MOST_SCREWS: u32 = 100;

type Stated = BTreeMap<String, Span>;

fn hole_name(i: usize) -> String {
    format!("hole {i}")
}

fn sink_name(i: usize) -> String {
    format!("heatsink {i}")
}

const SMALLEST_MM: f64 = 5.0;
/// Shorter and longer side of the largest board that a machine puts parts on, see
/// docs/FAB.md.
const LARGEST_MM: (f64, f64) = (470.0, 500.0);

/// Whether somebody presses a board of these layers. The words may come in any order, so
/// this is looked at when all of them are read.
fn check_build(b: &mut BoardSpec, stated: &Stated, diags: &mut Diags) {
    let mut wrong = |word: &str, text: String, help: String| {
        let at = stated.get(word).or_else(|| stated.get("layers")).or_else(|| stated.get("board"));
        diags.push(Diag::error("C060", text).at_opt(at).help(help));
    };
    let layers = b.layers;
    if let Some(name) = b.stackup.take_if(|name| Stackup::of(layers).all(|s| s.name != *name)) {
        let names: Vec<String> = Stackup::of(layers).map(|s| format!("`stackup \"{}\"`", s.name)).collect();
        let help =
            if names.is_empty() { "leave `stackup` out, or write `layers 4`".into() } else { format!("write {}", names.join(" or ")) };
        wrong("stackup", format!("{name} is no build of {layers} layers"), help);
    }
    let Some(build) = b.pressed() else { return };
    if (b.thickness_mm - build.board_mm).abs() > 1e-6 {
        let text = format!("of a board with {layers} layers and {} mm nobody here knows how far its layers are apart", b.thickness_mm);
        wrong("thickness", text, format!("write `thickness {}mm`", build.board_mm));
        b.thickness_mm = build.board_mm;
    }
    if !OUTER_COPPERS_UM.iter().any(|um| (um - b.copper_um).abs() < 1e-3) {
        let text = format!("boards with {layers} layers are not sold with {} um of copper outside", b.copper_um);
        wrong("copper", text, format!("write {}", OUTER_COPPERS_UM.map(|um| format!("`copper {um}um`")).join(" or ")));
        b.copper_um = OUTER_COPPERS_UM[OUTER_COPPERS_UM.len() - 1];
    }
    if layers >= 6 && b.finish != Finish::Enig {
        wrong("finish", format!("no factory puts tin on boards with {layers} layers"), "write `finish enig`, which is gold".into());
        b.finish = Finish::Enig;
    }
}

/// Turns corner-relative holes into board coordinates and checks the outline.
pub fn finish_board(b: &mut BoardSpec, stated: &Stated, diags: &mut Diags) {
    check_build(b, stated, diags);
    let said = |words: &[&str]| words.iter().find_map(|w| stated.get(*w));
    for h in &mut b.holes {
        if h.x_mm < 0.0 {
            h.x_mm += b.width_mm;
        }
        if h.y_mm < 0.0 {
            h.y_mm += b.height_mm;
        }
    }
    let (short, long) = (b.width_mm.min(b.height_mm), b.width_mm.max(b.height_mm));
    let size = format!("{} x {} mm", b.width_mm, b.height_mm);
    if short < SMALLEST_MM || short > LARGEST_MM.0 || long > LARGEST_MM.1 {
        let help = format!("a side may have {SMALLEST_MM} to {} mm, one of the two up to {} mm", LARGEST_MM.0, LARGEST_MM.1);
        diags.push(
            Diag::error("C030", format!("a board of {size} does not fit the machines of a factory"))
                .at_opt(said(&["size", "board"]))
                .help(help),
        );
        return;
    }
    if 2.0 * b.corner_mm > short {
        let help = format!("`corner` may have up to {} mm here", short / 2.0);
        diags.push(
            Diag::error("C030", format!("corners of {} mm do not fit on a board of {size}", b.corner_mm))
                .at_opt(said(&["corner", "size", "board"]))
                .help(help),
        );
        return;
    }
    const ROUNDING_MM: f64 = 1e-6;
    let short = |mm: f64| (mm * 100.0).round() / 100.0;
    let spot = |h: &BoardHole| format!("{}, {} mm", short(h.x_mm), short(h.y_mm));
    for (i, s) in b.heatsinks.iter().enumerate() {
        let (at, area) = (stated.get(&sink_name(i)), s.area());
        if area.x0 < -ROUNDING_MM || area.y0 < -ROUNDING_MM || area.x1 > b.width_mm + ROUNDING_MM || area.y1 > b.height_mm + ROUNDING_MM {
            let text = format!("the area of the heat sink at {}, {} mm goes beyond the board", short(s.x_mm), short(s.y_mm));
            let help = "state the area that touches the board; the heat sink itself may be larger";
            diags.push(Diag::error("C030", text).at_opt(at).help(help));
        }
        let shared = |o: &&HeatSink| {
            let (o, on) = (o.area(), o.side == s.side);
            on && o.x0 < area.x1 - ROUNDING_MM
                && area.x0 < o.x1 - ROUNDING_MM
                && o.y0 < area.y1 - ROUNDING_MM
                && area.y0 < o.y1 - ROUNDING_MM
        };
        if let Some(other) = b.heatsinks[..i].iter().find(shared) {
            let text = format!(
                "the heat sinks at {}, {} mm and {}, {} mm overlap",
                short(other.x_mm),
                short(other.y_mm),
                short(s.x_mm),
                short(s.y_mm)
            );
            diags.push(Diag::error("C030", text).at_opt(at).help("move one of them, or put it on the other side"));
        }
    }
    let rim = b.rules.edge_mm.max(BoardSpec::HOLE_TO_EDGE_MM);
    let web = b.rules.hole_to_hole_mm.max(b.finest().hole_to_hole_mm);
    for (i, h) in b.holes.iter().enumerate() {
        let left = b.depth_mm(h.x_mm, h.y_mm) - h.drill_mm / 2.0;
        if left < rim - ROUNDING_MM {
            let what =
                if left <= 0.0 { "breaks through the edge of the board".into() } else { format!("is {} mm from the edge", short(left)) };
            let help =
                format!("{rim} mm of the board have to stay beside it: move it {} mm inwards", ((rim - left) * 100.0).ceil() / 100.0);
            diags.push(Diag::error("C030", format!("the hole at {} {what}", spot(h))).at_opt(stated.get(&hole_name(i))).help(help));
        }
        for (k, other) in b.holes.iter().enumerate().skip(i + 1) {
            let left = (h.x_mm - other.x_mm).hypot_(h.y_mm - other.y_mm) - (h.drill_mm + other.drill_mm) / 2.0;
            if left < web - ROUNDING_MM {
                let what = if left <= 0.0 { "run into each other".into() } else { format!("are {} mm apart", short(left)) };
                let help = format!("the wall between them needs {web} mm: leave one of them out, or move it");
                diags.push(
                    Diag::error("C030", format!("the holes at {} and {} {what}", spot(h), spot(other)))
                        .at_opt(stated.get(&hole_name(k)))
                        .help(help),
                );
            }
        }
    }
}

pub fn deferred(e: &mut Elab, d: &mut Design) {
    for n in std::mem::take(&mut e.deferred) {
        let block = n.block.clone().unwrap_or_default();
        let mut diags = Diags::default();
        match n.head.text.as_str() {
            "enclosure" => {
                let mut s = d.enclosure.take().unwrap_or_default();
                const WORDS: &[&str] = &[
                    "wall",
                    "gap",
                    "below",
                    "above",
                    "corner",
                    "material",
                    "color",
                    "ears",
                    "stands-out",
                    "stands",
                    "feet",
                    "opens",
                    "text",
                    "magnet",
                    "door",
                ];
                let mut opened = std::collections::BTreeSet::new();
                each_node(&block, "`enclosure`", WORDS, &mut diags, |n, _, _| {
                    let mut a = Args::new(n);
                    match n.head.text.as_str() {
                        "wall" => s.wall_mm = a.size()?,
                        "gap" => s.gap_mm = a.gap()?,
                        "below" => s.below_mm = a.gap()?,
                        "above" => s.above_mm = a.gap()?,
                        "corner" => s.corner_mm = a.gap()?,
                        "material" => {
                            let arg = a.next("a plastic in quotes")?;
                            let known = arg.str().and_then(Plastic::named).ok_or_else(|| {
                                let names = PLASTICS.map(|p| format!("\"{}\"", p.name)).join(", ");
                                wrong(arg, &format!("a plastic whose data are known: {names}"))
                            })?;
                            s.material = known.name.into();
                        }
                        "color" => s.color = a.colour()?,
                        "ears" => {
                            let hole_mm = a.size()?;
                            let mut sides = Vec::new();
                            while a.peek().is_some() {
                                let side = a.one_of("a side of the case", SIDES)?;
                                if !sides.contains(&side) {
                                    sides.push(side);
                                }
                            }
                            if sides.is_empty() {
                                sides = vec![Side::Left, Side::Right];
                            }
                            s.ears = Some(Ears { hole_mm, sides });
                        }
                        "text" => s.texts.push(case_text(d, &mut a)?),
                        "magnet" => s.magnets.extend(magnets(&mut a)?),
                        "door" => s.doors.push(door(&mut a)?),
                        "feet" => {
                            let (across_mm, thick_mm) = a.size2()?;
                            s.feet = Some(Feet { across_mm, thick_mm });
                        }
                        "stands" => {
                            a.expect("on")?;
                            s.stands_on = Some(a.one_of("a side of the case", SIDES)?);
                        }
                        // opens rgb 8mm; opens screen 24mm x 13mm
                        "opens" => {
                            let arg = a.next("a part")?;
                            let part = find_part(d, arg)?;
                            let wide = a.size()?;
                            let size = if a.eat("x") { (wide, a.size()?) } else { (wide, wide) };
                            if !opened.insert(part) {
                                let text = format!("the opening for {} has a size already", d.parts[part].path);
                                return Err(Diag::error("M022", text).at(&arg.span));
                            }
                            opens(d, part, size).map_err(|e| e.at(&arg.span))?;
                        }
                        "stands-out" => {
                            s.stands_out.push(find_part(d, a.next("a part")?)?);
                            while a.peek().is_some() {
                                s.stands_out.push(find_part(d, a.next("a part")?)?);
                            }
                        }
                        _ => return Ok(false),
                    }
                    a.done()?;
                    Ok(true)
                });
                d.enclosure = Some(s);
            }
            "limits" => {
                let l = &mut d.limits;
                d.stated.insert("limits".into(), n.head.span.clone());
                const WORDS: &[&str] = &["quantity", "cost", "ambient", "supply-current", "size", "mass", "board-temperature", "lasts"];
                each_node(&block, "`limits`", WORDS, &mut diags, |n, at, _| {
                    let mut a = Args::new(n);
                    match n.head.text.as_str() {
                        // `size` is that of the board.
                        word @ ("cost" | "lasts") => d.stated.insert(word.into(), at.clone()),
                        _ => None,
                    };
                    match n.head.text.as_str() {
                        "quantity" => l.quantity = a.some("a number of pieces")?,
                        // `cost 8USD` or `cost 8USD from 100`
                        "cost" => {
                            l.cost_usd = Some(a.positive(Unit::Usd)?);
                            l.cost_pieces = if a.eat("from") { Some(a.some("a number of pieces")?) } else { None };
                        }
                        "ambient" => {
                            let arg = a.next("a range of temperatures")?;
                            l.ambient_c = range(arg, Unit::Celsius)?;
                            if !l.ambient_c.min.is_finite() || !l.ambient_c.max.is_finite() {
                                return Err(wrong(arg, "a range with both ends, such as -10C..50C"));
                            }
                        }
                        "supply-current" => l.supply_amps = Some(a.positive(Unit::Ampere)?),
                        "size" => {
                            let (x, y) = a.size2()?;
                            a.eat("x");
                            l.size_mm = Some((x, y, a.size()?));
                        }
                        // `lasts 10h in NAME`; the scenarios are read later, see `lasting`.
                        "lasts" => {
                            let seconds = a.positive(Unit::Second)?;
                            a.expect("in")?;
                            l.lasts.push((seconds, a.word("a scenario")?.to_string()));
                        }
                        "mass" => l.mass_g = Some(a.positive(Unit::Gram)?),
                        "board-temperature" => l.board_c = Some(a.quantity(Unit::Celsius)?),
                        _ => return Ok(false),
                    }
                    a.done()?;
                    Ok(true)
                });
            }
            "evolve" => {
                let mut space = SearchSpace::default();
                const WORDS: &[&str] = &["vary", "minimize", "maximize", "require"];
                each_node(&block, "`evolve`", WORDS, &mut diags, |n, span, _| {
                    match n.head.text.as_str() {
                        "vary" => {
                            let v = vary(n, span, d, &e.parts)?;
                            if d.search.vars.iter().chain(&space.vars).any(|x| x.part == v.part) {
                                return Err(Diag::error("E041", format!("{} is varied twice", d.parts[v.part].path)).at(span));
                            }
                            space.vars.push(v);
                        }
                        "minimize" | "maximize" => {
                            let mut a = Args::new(n);
                            let metric = metric(&mut a, d)?;
                            a.done()?;
                            let sense = if n.head.text == "minimize" { Sense::Minimize } else { Sense::Maximize };
                            space.goals.push(Goal { metric, sense });
                        }
                        "require" => {
                            let mut a = Args::new(n);
                            let metric = metric(&mut a, d)?;
                            let unit = match metric {
                                Metric::Cost => Unit::Usd,
                                Metric::BomLines => Unit::One,
                                Metric::SupplyCurrent | Metric::PartCurrent { .. } | Metric::PartPeakCurrent { .. } => Unit::Ampere,
                                Metric::RiseTime { .. } => Unit::Second,
                                Metric::Ripple { .. } => Unit::Volt,
                            };
                            let r = a.range(unit)?;
                            a.done()?;
                            space.goals.push(Goal { metric, sense: Sense::Within(r) });
                        }
                        _ => return Ok(false),
                    }
                    Ok(true)
                });
                d.search.vars.extend(space.vars);
                d.search.goals.extend(space.goals);
            }
            _ => unreachable!("only these are deferred"),
        }
        e.diags.extend(diags);
    }
}

/// Gives the opening above a part another size than its package says. The part has a definition of its own then: others of its kind keep theirs.
fn opens(d: &mut Design, part: PartId, (w, h): (f64, f64)) -> Result<(), Diag> {
    let name = d.parts[part].path.clone();
    let wrong = |text: String, help: String| Err(Diag::error("M022", text).help(help));
    let above: Vec<Opening> = d.body(part).openings.iter().filter(|o| o.kind != OpeningKind::Plug).copied().collect();
    let [old] = above[..] else {
        return match (above.len(), d.body(part).openings.is_empty()) {
            (0, true) => wrong(format!("nothing opens the case for {name}"), "its package has no `opening`".into()),
            (0, false) => {
                wrong(format!("the opening for {name} is that of its plug"), "`gap` and `wall` say how it lies in the wall".into())
            }
            (n, _) => wrong(format!("{name} has {n} openings"), "their sizes stand in its package".into()),
        };
    };
    let new = Opening { size_mm: (w, h), ..old };
    let (has, needs) = (new.clear_mm(), old.clear_mm());
    let is_round = matches!(old.kind, OpeningKind::Button | OpeningKind::Light | OpeningKind::Sound);
    if is_round && w != h {
        return wrong(format!("the opening for {name} is round"), format!("one number is its diameter: `opens {name} {w}mm`"));
    }
    if has.0 < needs.0 || has.1 < needs.1 {
        let size = if is_round { format!("{}mm", needs.0) } else { format!("{}mm x {}mm", needs.0, needs.1) };
        return wrong(
            format!("{name} needs an opening of {size}"),
            format!("its package says so; a larger one is possible, and without `opens {name}` it has this one"),
        );
    }
    let mut own = d.def(part).clone();
    let bodies = own.footprints.iter_mut().filter_map(|f| f.body.as_mut());
    for o in bodies.chain([&mut own.body]).flat_map(|b| &mut b.openings).filter(|o| **o == old) {
        *o = new;
    }
    d.defs.push(own);
    d.parts[part].def = d.defs.len() - 1;
    Ok(())
}

/// `vary rled in 220ohm..4.7k` or `vary rled in [330, 470]`
fn vary(n: &Syntax, span: &Span, d: &Design, builds: &[PartBuild]) -> Result<SearchVar, Diag> {
    let mut a = Args::new(n);
    let arg = a.next("a part")?;
    let part = find_part(d, arg)?;
    a.eat("in");
    let domain = a.next("a range or a list of values")?;
    a.done()?;
    let build = builds.iter().find(|b| b.path == d.parts[part].path).expect("every design part was built");
    let t = &build.template;
    let unit = t.params.first().and_then(|p| p.unit);
    let (Some(unit), false) = (unit, t.catalog.rows.is_empty()) else {
        return Err(Diag::error("E080", format!("{} has no catalog of values to choose from", t.def.name)).at(&arg.span));
    };
    // At which temperature the device is used decides the check of the source that comes out of the search, and no run.
    let judged = |def: &PartDef| {
        let mut def = def.clone();
        def.ratings.ambient_c = None;
        def
    };
    if t.variants.windows(2).any(|pair| judged(&pair[0]) != judged(&pair[1])) {
        let text = format!("the limits of {} differ from value to value, and `vary` cannot follow that", t.def.name);
        return Err(Diag::error("E080", text).at(&arg.span).help("build the device once with each of them"));
    }
    let principal = t.params[0].name.clone();
    // Whatever else the circuit asks of the part, e.g. its voltage, stays.
    let choose = |v: f64| {
        let mut given = build.given.clone();
        given.insert(principal.clone(), ParamValue::Num(Quantity::new(v, unit)));
        let r = t.resolve_values(given, span, &build.minimums)?;
        Ok(SearchChoice { value: Quantity::new(v, unit), source: r.source, footprint: r.footprint, elements: r.elements })
    };
    let stocked = t.values();
    let mut choices: Vec<SearchChoice> = Vec::new();
    match &domain.value {
        Value::Range(..) => {
            let r = range(domain, unit)?;
            choices.extend(stocked.iter().filter(|v| r.contains(**v)).filter_map(|v| choose(*v).ok()));
        }
        // A value asked for by name has to be there.
        Value::List(items) => {
            for i in items {
                let v = quantity(i, unit)?;
                if !stocked.iter().any(|s| same(*s, v)) {
                    return Err(Diag::error("E032", format!("{} is not in the catalog", format_si(v, unit))).at(&i.span));
                }
                let choice = choose(v).map_err(|mut e: Diag| {
                    e.span = Some(i.span.clone());
                    e
                })?;
                if !choices.contains(&choice) {
                    choices.push(choice);
                }
            }
        }
        _ => return Err(wrong(domain, "a range or a list")),
    }
    if choices.len() < 2 {
        return Err(Diag::error("E080", "fewer than two stocked values in this range, so there is nothing to vary").at(&domain.span));
    }
    Ok(SearchVar { part, choices, origin: Some(span.clone()) })
}

fn metric(a: &mut Args, d: &Design) -> Result<Metric, Diag> {
    let arg: &Arg = a.next("a metric")?;
    Ok(match arg.word().unwrap_or("") {
        "cost" => Metric::Cost,
        "bom-lines" => Metric::BomLines,
        "supply-current" => Metric::SupplyCurrent,
        "current" => Metric::PartCurrent { part: find_part(d, a.next("a part")?)? },
        "peak-current" => Metric::PartPeakCurrent { part: find_part(d, a.next("a part")?)? },
        "rise-time" => Metric::RiseTime { net: measured_net(d, a.next("a net")?)? },
        "ripple" => Metric::Ripple { net: measured_net(d, a.next("a net")?)? },
        _ => {
            return Err(wrong(arg, "a metric")
                .help("cost, bom-lines, supply-current, current PART, peak-current PART, rise-time NET or ripple NET"));
        }
    })
}

/// Scenarios that `lasts` of `limits` names and nobody wrote.
pub fn lasting(d: &Design, diags: &mut Diags) {
    let there = || d.scenarios.iter().map(|s| s.name.as_str());
    for (_, name) in d.limits.lasts.iter().filter(|(_, name)| !there().any(|s| s == name)) {
        if d.torn.iter().any(|s| s.name == *name) {
            let e = Diag::error("E040", format!("`{name}` is no ordinary day: a pin comes off in it")).at_opt(d.stated.get("lasts"));
            diags.push(e.help("name a scenario without `cut`"));
            continue;
        }
        let e = Diag::error("E040", format!("there is no scenario `{name}`")).at_opt(d.stated.get("lasts"));
        diags.push(match crate::closest(name, there()) {
            Some(near) => e.help(format!("did you mean `{near}`?")),
            None => e.help("`lasts 10h in NAME` names a scenario of this file that shows an ordinary day of the device"),
        });
    }
}
