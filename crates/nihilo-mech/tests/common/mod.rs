//! Devices to try the printed parts on, a crude placer for them, and the way to
//! the referee.
#![allow(dead_code)]

use nihilo_geom::place::{self, Footing};
use nihilo_ir::{Design, Face, Layout, OpeningKind, PadKind, PartClass, PartId, Placement, PlacementHint, Side};
use nihilo_lang::Project;
use nihilo_mech::Solid;
use std::path::{Path, PathBuf};

pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Random {
        Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x5851_f42d_4c95_7f2d)
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn one_of<T: Copy>(&mut self, some: &[T]) -> T {
        some[(self.next() % some.len() as u64) as usize]
    }
    /// On a grid of 0.05 mm.
    pub fn within(&mut self, low: f64, high: f64) -> f64 {
        let steps = ((high - low) / 0.05).max(0.0) as u64 + 1;
        low + (self.next() % steps) as f64 * 0.05
    }
}

pub fn compile(project: &Project) -> Design {
    let c = nihilo_lang::compile(project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

pub fn sentinel() -> Design {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel");
    compile(&Project::load(Path::new(dir)).expect("the example is there"))
}

/// A device from the parts of the registry. `parts` and `board` are statements of
/// the language.
pub fn device(parts: &str, board: &str, enclosure: &str) -> Design {
    compile(&project(parts, board, enclosure))
}

fn project(parts: &str, board: &str, enclosure: &str) -> Project {
    let source = format!(
        "use sensor/sht40\nuse display/oled-096\nuse led/indicator\nuse led/ws2812b\nuse switch/ts1187a\nuse switch/ec11e\nuse switch/pec11r\nuse sounder/mlt8530\n\
         use connector/header\nuse connector/usb-c\nuse power/usb-c-3v3\nuse mcu/ch32v003\nuse passive\n\
         device Try {{\n net GND ground\n {parts}\n board {{\n {board}\n }}\n enclosure {{ {enclosure} }}\n}}\n"
    );
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source);
    project
}

/// A device thrown together: any parts on either side of any board, screws wherever they
/// come to lie, a test point on each side. `None` if the language does not want it.
fn thrown(k: u64) -> Option<Design> {
    let r = &mut Random::new(k);
    let (w, h) = (r.within(20.0, 90.0).round(), r.within(16.0, 70.0).round());
    let (thread, inset) = (r.one_of(&["M2", "M2.5", "M3"]), r.within(3.5, 6.0));
    let (corner, thickness) = (r.within(0.0, 5.0), r.one_of(&[0.8, 1.0, 1.2, 1.6, 2.0]));
    let mut parts = "t: TestPoint; s: TestPoint".to_string();
    let mut board = format!("size {w}mm x {h}mm; corner {corner:.2}mm; thickness {thickness}mm; place s bottom");
    if r.next().is_multiple_of(2) {
        board += &format!("; screws \"{thread}\" inset {inset:.2}mm");
    } else {
        let mut holes: Vec<(f64, f64)> = Vec::new();
        for _ in 0..r.within(2.0, 5.9) as u32 {
            let (x, y) = (r.within(inset, w - inset), r.within(inset, h - inset));
            if holes.iter().all(|h| (h.0 - x).hypot(h.1 - y) > 7.0) {
                holes.push((x, y));
                board += &format!("; hole \"{thread}\" at {x:.2}mm {y:.2}mm");
            }
        }
    }
    for k in 0..r.within(1.0, 8.9) as u32 {
        let kind = r.one_of(&["UsbC", "Oled096", "Header4", "Mlt8530", "Button", "Button", "Sht40", "Led(red)", "Ws2812b"]);
        parts += &format!("; p{k}: {kind}");
        if r.next().is_multiple_of(3) {
            board += &format!("; place p{k} bottom");
        }
        if kind == "UsbC" {
            board += &format!("; place p{k} edge {}", r.one_of(&["left", "right", "top", "bottom"]));
        }
    }
    nihilo_lang::compile(&project(&parts, &board, "below 9mm; above 2.4mm")).design
}

/// What `nihilo init` starts with.
pub fn template() -> Design {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../nihilo/templates/blank/hw/main.nhl");
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), std::fs::read_to_string(path).unwrap().replace("{{Name}}", "Blank"));
    compile(&project)
}

/// Devices of all shapes, each with a name that says what is special about it.
pub fn devices() -> Vec<(&'static str, Design)> {
    devices_with("", "")
}

/// The same with more statements for parts and board.
pub fn devices_with(more_parts: &str, more_board: &str) -> Vec<(&'static str, Design)> {
    let all = [
        (
            "tiny",
            "led: Led(red); sw: Button",
            "size 22mm x 16mm; corner 2mm; screws \"M2\" inset 2.5mm; place sw at 11mm 5mm; place led at 11mm 12mm",
            "",
        ),
        (
            "large",
            "u: UsbC; o: Oled096; h: Header4; s: Mlt8530; a: Button; b: Button; c: Button; e: Sht40; led: Led(green); x: Ws2812b",
            "size 110mm x 85mm; corner 5mm; screws \"M3\" inset 4mm; hole \"M3\" at 55mm 42mm; place u edge right at 40mm; place h edge top at 60mm; \
             place o at 30mm 50mm",
            "wall 2.4mm; corner 6mm",
        ),
        (
            "socket on every edge",
            "l: UsbC; r: UsbC; t: UsbC; b: UsbC; led: Led(red)",
            "size 50mm x 50mm; corner 3mm; screws \"M3\" inset 4mm; place l edge left at 20mm; place r edge right at 31mm; \
             place t edge top at 25mm; place b edge bottom at 18mm",
            "",
        ),
        (
            "two sockets close to each other",
            "a: UsbC; b: UsbC",
            "size 45mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place a edge bottom at 15.75mm; place b edge bottom at 29.25mm",
            "",
        ),
        (
            "two sockets apart",
            "a: UsbC; b: UsbC; h: Header4",
            "size 60mm x 25mm; screws \"M2\" inset 3mm; place a edge top at 16mm; place b edge top at 43mm",
            "wall 1.6mm; gap 0.3mm; above 1.3mm",
        ),
        (
            "socket on the solder side",
            "a: UsbC; b: UsbC; led: Led(red)",
            "size 40mm x 40mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place a edge left at 20mm; place a bottom; \
             place b edge right at 15mm; place led bottom",
            "below 5.5mm",
        ),
        (
            "parts below",
            "sw: Button; x: Ws2812b; y: Ws2812b; e: Sht40; s: Mlt8530; top: Button",
            "size 48mm x 34mm; corner 4mm; screws \"M2.5\" inset 4mm; place sw bottom; place x bottom; place y bottom; place e bottom; place s bottom",
            "below 5mm",
        ),
        (
            "display below",
            "o: Oled096; led: Led(red)",
            "size 46mm x 42mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place o bottom; place o at 23mm 20mm",
            "below 8mm; above 2.4mm",
        ),
        (
            "thin board",
            "u: UsbC; sw: Button; led: Led(red); o: Oled096",
            "size 42mm x 36mm; corner 2mm; thickness 0.8mm; screws \"M2.5\" inset 3.5mm; place u edge left at 18mm",
            "below 4mm",
        ),
        (
            "thick board",
            "u: UsbC; sw: Button; led: Led(red); h: Header4",
            "size 42mm x 36mm; corner 2mm; thickness 2mm; screws \"M2.5\" inset 3.5mm; place u edge top at 21mm",
            "",
        ),
        (
            "two screws",
            "u: UsbC; led: Led(red); e: Sht40",
            "size 30mm x 24mm; corner 1mm; hole \"M2.5\" at 3.5mm 3.5mm; hole \"M2.5\" at 26.5mm 20.5mm; place u edge bottom at 17mm",
            "corner 2mm",
        ),
        (
            "two displays",
            "a: Oled096; b: Oled096; sw: Button; t: Button",
            "size 75mm x 45mm; corner 3mm; screws \"M3\" inset 4mm; place a at 20mm 22mm; place b at 54mm 22mm rot 180deg",
            "",
        ),
        (
            "row of lights",
            "a: Led(red); b: Led(red); c: Led(red); d: Led(red); e: Led(red); f: Led(red)",
            "size 40mm x 18mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place a at 12mm 9mm rot 90deg; place b at 14.5mm 9mm rot 90deg; \
             place c at 17mm 9mm rot 90deg; place d at 19.5mm 9mm rot 90deg; place e at 22mm 9mm rot 90deg; place f at 27mm 9mm rot 45deg",
            "above 5mm",
        ),
        (
            "keypad",
            "a: Button; b: Button; c: Button; d: Button; e: Button; f: Button; h: Header4",
            "size 44mm x 34mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place a at 10mm 11mm; place b at 18mm 11mm; place c at 26mm 11mm; \
             place d at 10mm 22mm rot 90deg; place e at 18.5mm 22mm rot 90deg; place f at 27mm 22mm rot 90deg; place h at 33mm 17mm",
            "",
        ),
        (
            "colours",
            "a: Ws2812b; b: Ws2812b; c: Ws2812b; d: Ws2812b; u: UsbC",
            "size 60mm x 24mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place a at 15mm 12mm; place b at 25mm 12mm; place c at 35mm 12mm; \
             place d at 45mm 12mm; place u edge left at 12mm",
            "",
        ),
        (
            "sharp corners",
            "u: UsbC; sw: Button; e: Sht40",
            "size 35mm x 30mm; corner 0mm; screws \"M2.5\" inset 3.5mm; place u edge bottom at 17mm",
            "corner 0mm",
        ),
        (
            "round corners",
            "u: UsbC; sw: Button; o: Oled096",
            "size 60mm x 50mm; corner 12mm; screws \"M3\" inset 8mm; place u edge right at 25mm",
            "corner 14mm; wall 3mm",
        ),
        (
            "thin walls",
            "u: UsbC; sw: Button; led: Led(red); e: Sht40",
            "size 35mm x 30mm; corner 2mm; screws \"M2\" inset 3mm; place u edge bottom at 17mm; place e at 17mm 28.4mm",
            "wall 0.9mm; corner 2mm; gap 0.3mm; above 2mm; below 3.5mm",
        ),
        (
            "headers",
            "a: Header4; b: Header4; c: Header4; d: Header4",
            "size 50mm x 40mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place a edge left; place b edge right; place c edge top; place d edge bottom",
            "above 3mm",
        ),
        (
            "aslant",
            "o: Oled096; x: Ws2812b; e: Sht40; s: Mlt8530; sw: Button",
            "size 70mm x 60mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place o at 30mm 30mm rot 30deg; place x at 58mm 40mm rot 45deg; \
             place e at 58mm 20mm rot 60deg; place s at 58mm 30mm rot 10deg; place sw at 10mm 45mm rot 15deg",
            "",
        ),
        (
            "socket beside a screw",
            "u: UsbC; sw: Button; t: Button",
            "size 40mm x 30mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place u edge bottom at 12.8mm; place sw at 11mm 24mm; place t bottom; place t at 30mm 18mm",
            "below 4mm",
        ),
        (
            "high lid",
            "u: UsbC; sw: Button; e: Sht40; led: Led(red)",
            "size 34mm x 30mm; corner 2mm; screws \"M3\" inset 4mm; place u edge top at 17mm",
            "above 12mm; below 8mm",
        ),
        (
            "low lid, deep floor",
            "led: Led(red); s: Mlt8530; sw: Button",
            "size 38mm x 28mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place s bottom; place sw bottom",
            "above 2.4mm; below 9mm",
        ),
        (
            "knobs",
            "k: Knob; p: Pec11r(mpn: \"PEC11R-4215F-S0024\"); sw: Button; o: Oled096",
            "size 84mm x 40mm; corner 2mm; screws \"M2.5\" inset 3.5mm; place o at 20mm 20mm; place k at 46mm 20mm rot 90deg; \
             place p at 66mm 20mm rot 30deg",
            "",
        ),
        (
            "screws in the middle",
            "u: UsbC; sw: Button; t: Button; o: Oled096",
            "size 80mm x 40mm; corner 2mm; hole \"M3\" at 4mm 20mm; hole \"M3\" at 40mm 20mm; hole \"M3\" at 76mm 20mm; hole \"M3\" at 40mm 4mm; \
             place u edge bottom at 20mm; place o at 58mm 20mm",
            "",
        ),
    ];
    let both = |a: &str, b: &str| format!("{a}; {b}");
    all.map(|(name, parts, board, enclosure)| (name, device(&both(parts, more_parts), &both(board, more_board), enclosure)))
        .into_iter()
        .chain([("template", template())])
        .collect()
}

/// Keeps what the source fixes and scatters the rest until nothing is in the way
/// of anything else. `None` when that does not work out.
pub fn scatter(d: &Design, seed: u64) -> Option<Layout> {
    (0..60).find_map(|k| scatter_once(d, &mut Random::new(seed * 1000 + k)))
}

fn scatter_once(d: &Design, r: &mut Random) -> Option<Layout> {
    let mut done: Vec<Footing> = Vec::new();
    let mut rest: Vec<(i32, f64, PartId)> = Vec::new();
    for (id, _) in d.real_parts() {
        match place::fixed(d, id) {
            Some(p) => done.push(Footing::new(d, &p)),
            None => {
                let at_edge = d.parts[id].hints.iter().any(|h| matches!(h, PlacementHint::Edge { .. }));
                let room = Footing::new(d, &Placement { part: id, x_mm: 0.0, y_mm: 0.0, rot_deg: 0.0, face: place::face(d, id) }).room();
                let size = (room.max.0 - room.min.0) * (room.max.1 - room.min.1);
                rest.push((i32::from(!at_edge), -size, id));
            }
        }
    }
    rest.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    for (_, _, id) in rest {
        let one = (0..3000).find_map(|_| {
            let (x, y) = (r.within(0.0, d.board.width_mm), r.within(0.0, d.board.height_mm));
            let edge = d.parts[id].hints.iter().find_map(|h| match h {
                PlacementHint::Edge { side, .. } => Some(*side),
                _ => None,
            });
            let p = match edge {
                Some(side) => place::at_edge(d, id, side, if matches!(side, Side::Left | Side::Right) { y } else { x }),
                None => Placement { part: id, x_mm: x, y_mm: y, rot_deg: 90.0 * (r.next() % 4) as f64, face: place::face(d, id) },
            };
            let f = Footing::new(d, &p);
            let free = |o: &Footing| f.clash(o).is_none() && reachable(d, &f.at, &o.at) && reachable(d, &o.at, &f.at);
            (f.clash_with_board(d).is_none() && done.iter().all(free)).then_some(f)
        })?;
        done.push(one);
    }
    let mut placements: Vec<Placement> = done.iter().map(|f| f.at).collect();
    placements.sort_by_key(|p| p.part);
    Some(Layout { placements, ..Layout::default() })
}

pub fn placed(name: &str, d: &Design, seed: u64) -> Option<(String, Design, Layout)> {
    Some((format!("{name} {seed}"), d.clone(), scatter(d, seed)?))
}

/// Ten placements of every device and of the sample. `NIHILO_SEED` picks one of the
/// ten, `NIHILO_ONLY` one device. `NIHILO_LAYOUT` names the file of a finished layout
/// of the sample, or of the project in the directory `NIHILO_PROJECT`, which then is the
/// only case. `NIHILO_THROWN` adds as many devices whose parts and boards are thrown
/// together, all with "thrown" in their names.
pub fn campaign(devices: Vec<(&'static str, Design)>) -> Vec<(String, Design, Layout)> {
    if let Ok(path) = std::env::var("NIHILO_LAYOUT") {
        let project = |dir: String| compile(&Project::load(Path::new(&dir)).expect("a project is there"));
        let d = std::env::var("NIHILO_PROJECT").map_or_else(|_| sentinel(), project);
        let l = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        return vec![(d.name.clone(), d, l)];
    }
    let seeds = std::env::var("NIHILO_SEED").map_or(1..=10, |n| n.parse().map(|n| n..=n).unwrap());
    let only = std::env::var("NIHILO_ONLY").unwrap_or_default();
    let thrown_ones = std::env::var("NIHILO_THROWN").map_or(0, |n| n.parse().unwrap());
    let all = devices.into_iter().chain([("sentinel", sentinel())]).map(|(name, d)| (name.to_string(), d));
    let all = all.chain((0..thrown_ones).filter_map(|k| Some((format!("thrown {k}"), thrown(k)?))));
    all.filter(|(name, _)| name.contains(&only))
        .flat_map(|(name, d)| seeds.clone().filter_map(move |seed| placed(&name, &d, seed)))
        .collect()
}

/// What was refused, with everything one needs to know to see why.
pub fn print_refused(devices: &[(String, Design, Layout)], refused: &[(String, nihilo_ir::Diags)]) {
    for (name, e) in refused {
        let (_, d, l) = devices.iter().find(|d| d.0 == *name).unwrap();
        println!("refused: {name}: {}", e.render(&Default::default()));
        let b = &d.board;
        let holes: Vec<String> = b.holes.iter().map(|h| format!("M{} {:.2} {:.2}", h.thread_mm, h.x_mm, h.y_mm)).collect();
        println!("  board {} x {} x {}, corner {}, screws {}", b.width_mm, b.height_mm, b.thickness_mm, b.corner_mm, holes.join(", "));
        for p in &l.placements {
            let (path, name) = (&d.parts[p.part].path, &d.def(p.part).name);
            println!("  {path} {name} {:.2} {:.2} rot {} {:?}", p.x_mm, p.y_mm, p.rot_deg, p.face);
        }
    }
    println!("{} devices, {} refused", devices.len(), refused.len());
}

/// Whether a contact with its receptacle gets to `a`, if that is a test point, past
/// another part. Displays stand high enough for a test point under them.
fn reachable(d: &Design, a: &Placement, b: &Placement) -> bool {
    const ROOM_MM: f64 = 1.9;
    if d.def(a.part).class != PartClass::TestPoint {
        return true;
    }
    if d.def(b.part).class == PartClass::TestPoint {
        return a.face != b.face || (a.x_mm - b.x_mm).hypot(a.y_mm - b.y_mm) > 2.4;
    }
    let body = d.body(b.part);
    let away = |x: f64, y: f64, w: f64, h: f64| {
        let corners = [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(i, j)| b.apply((x + i / 2.0, y + j / 2.0)));
        nihilo_geom::distance(&[corners.to_vec().into()], &nihilo_geom::Shape::disc((a.x_mm, a.y_mm), 0.01)) > ROOM_MM
    };
    if a.face == b.face {
        let ((w, h, _), (x, y, _)) = (body.size_mm, body.offset_mm);
        return away(x, y, w, h);
    }
    body.leads_mm < d.board.thickness_mm + 1.0
        || d.footprint(b.part).pads.iter().filter(|q| q.drill.is_some()).all(|q| away(q.x, q.y, q.w, q.h))
}

/// Does what a diagnostic says: writes something else into the enclosure, or moves the
/// named part away from the other one it names, or else from `from`.
pub fn follow(help: &str, d: &mut Design, l: &mut Layout, from: (f64, f64)) {
    let number = |s: &str| s.trim_end_matches("mm").parse::<f64>().ok();
    if let Some(rest) = help.strip_prefix("write `") {
        let words: Vec<&str> = rest.split('`').next().unwrap().split(' ').collect();
        let (e, value) = (d.enclosure.as_mut().unwrap(), number(words[1]).unwrap());
        match words[0] {
            "wall" => e.wall_mm = value,
            "gap" => e.gap_mm = value,
            "above" => e.above_mm = value,
            "below" => e.below_mm = value,
            "corner" => e.corner_mm = value,
            "ears" => e.ears.as_mut().unwrap().hole_mm = value,
            other => panic!("{other}"),
        }
        return;
    }
    let words: Vec<&str> = help.strip_prefix("move ").unwrap_or_else(|| panic!("{help}")).split([' ', ',', ';']).collect();
    let part = |name: &str| d.parts.iter().position(|p| p.path == name);
    let moved = part(words[0]).unwrap_or_else(|| panic!("{help}"));
    let other = words.windows(2).find(|w| w[0] == "from").and_then(|w| part(w[1]));
    let by = words.iter().find_map(|w| number(w)).unwrap_or(1.0);
    let place = |l: &Layout, part| l.placement(part).map(|p| (p.x_mm, p.y_mm)).unwrap();
    let (at, from) = (place(l, moved), other.map_or(from, |o| place(l, o)));
    let length = (at.0 - from.0).hypot(at.1 - from.1);
    assert!(length > 0.1, "{help}: which way?");
    let p = l.placements.iter_mut().find(|p| p.part == moved).unwrap();
    (p.x_mm, p.y_mm) = (at.0 + (at.0 - from.0) / length * by, at.1 + (at.1 - from.1) / length * by);
}

/// Everything the referee has to know to build board and parts by itself.
pub fn describe(d: &Design, l: &Layout) -> serde_json::Value {
    let b = &d.board;
    let parts = l.placements.iter().map(|p| {
        let (body, fp) = (d.body(p.part), d.footprint(p.part));
        let kind = |k: OpeningKind| format!("{k:?}").to_lowercase();
        serde_json::json!({
            "name": d.parts[p.part].path, "refdes": d.parts[p.part].refdes,
            "x": p.x_mm, "y": p.y_mm, "rot": p.rot_deg, "below": p.face == Face::Bottom,
            "size": body.size_mm, "offset": body.offset_mm, "leads": body.leads_mm,
            "openings": body.openings.iter().map(|o| serde_json::json!({ "kind": kind(o.kind), "at": o.at_mm, "size": o.size_mm })).collect::<Vec<_>>(),
            "faces": fp.edge.map(|e| format!("{:?}", e.faces).to_lowercase()),
            "pads": fp.pads.iter().map(|q| serde_json::json!({
                "at": [q.x, q.y], "size": [q.w, q.h], "drill": q.drill, "plated": q.kind == PadKind::Tht,
            })).collect::<Vec<_>>(),
        })
    });
    let e = d.enclosure.as_ref();
    serde_json::json!({
        "width": b.width_mm, "height": b.height_mm, "corner": b.corner_mm, "thickness": b.thickness_mm,
        "holes": b.holes.iter().map(|h| serde_json::json!({ "x": h.x_mm, "y": h.y_mm, "thread": h.thread_mm, "drill": h.drill_mm, "keepout": h.keepout_mm })).collect::<Vec<_>>(),
        "parts": parts.collect::<Vec<_>>(),
        "case": e.map(|e| serde_json::json!({ "wall": e.wall_mm, "gap": e.gap_mm, "below": e.below_mm, "above": e.above_mm,
            "doors": e.doors.iter().map(|x| serde_json::json!({ "size": [x.wide_mm, x.high_mm], "at": [x.x_mm, x.y_mm], "below": x.face == Face::Bottom })).collect::<Vec<_>>(),
            "feet": e.feet.map(|f| [f.across_mm, f.thick_mm]), "stands": e.stands_on,
            "ears": e.ears.as_ref().map(|e| serde_json::json!({ "hole": e.hole_mm, "sides": e.sides })) })),
        "outer": d.outer_mm(),
        "stack": [d.stack().above_mm, d.stack().below_mm],
    })
}

/// Writes solids as STEP and STL, and beside them what the referee needs to know.
pub fn write(dir: &Path, mut about: serde_json::Value, solids: &[&Solid]) {
    std::fs::create_dir_all(dir).unwrap();
    let one = |s: &&Solid| {
        std::fs::write(dir.join(format!("{}.step", s.name)), s.step()).unwrap();
        std::fs::write(dir.join(format!("{}.stl", s.name)), s.stl()).unwrap();
        serde_json::json!({ "name": s.name, "volume": s.volume(), "color": s.color })
    };
    about["solids"] = solids.iter().map(one).collect();
    std::fs::write(dir.join("device.json"), about.to_string()).unwrap();
}

/// A directory for the files of one test, gone afterwards unless `NIHILO_KEEP`
/// names a place to keep them.
pub struct Dir(pub PathBuf, bool);

impl Dir {
    pub fn new(name: &str) -> Dir {
        match std::env::var("NIHILO_KEEP") {
            Ok(keep) => Dir(Path::new(&keep).join(name), true),
            Err(_) => Dir(std::env::temp_dir().join(format!("nihilo-{name}-{}", std::process::id())), false),
        }
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        if !self.1 {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// Runs a script beside the tests over the directories of the cases, and returns
/// what it says about each: a list of complaints and measurements. `None` when
/// OpenCASCADE is not installed.
pub fn referee(script: &str, dirs: &[PathBuf]) -> Option<Vec<serde_json::Value>> {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(script);
    let out = std::process::Command::new(python).arg("-B").arg(script).args(dirs).output().ok();
    let said = |out: &std::process::Output| String::from_utf8_lossy(&out.stdout).trim().to_string();
    let Some(out) = out.filter(|out| said(out) != "missing") else {
        eprintln!("skipped: no Python with cadquery-ocp (set NIHILO_PYTHON)");
        return None;
    };
    let text = said(&out);
    let found = serde_json::from_str(&text);
    Some(found.unwrap_or_else(|e| panic!("{e}: {text}\n{}", String::from_utf8_lossy(&out.stderr))))
}

/// Devices thrown together from packages that no registry has yet: bodies of other
/// heights, openings that are not square, not in the middle and not at the top.
/// `NIHILO_ONLY` picks one.
pub fn odd(count: u64) -> Vec<(String, Design, Layout)> {
    let one = |k: u64| {
        let (mut d, r) = (thrown(k)?, &mut Random::new(k + 77_777));
        for def in d.defs.iter_mut().filter(|d| !d.body.openings.is_empty()) {
            let body = &mut def.body;
            let by = r.within(0.6, 1.6);
            body.size_mm.2 *= by;
            for o in &mut body.openings {
                o.at_mm.2 *= by;
                // A cable or a tone does not fit through less than it does today, and an opening
                // as wide as the board leaves nothing that guides it.
                let (least, most) = match o.kind {
                    OpeningKind::Plug => (1.0, 1.2),
                    OpeningKind::Sound => (1.0, 1.6),
                    _ => (0.7, 1.6),
                };
                o.size_mm = (o.size_mm.0 * r.within(least, most), o.size_mm.1 * r.within(least, most));
                if o.kind != OpeningKind::Plug {
                    o.at_mm = (o.at_mm.0 + r.within(-1.0, 1.0), o.at_mm.1 + r.within(-1.0, 1.0), o.at_mm.2 + r.within(-0.3, 0.6));
                }
            }
        }
        let e = d.enclosure.as_mut()?;
        (e.above_mm, e.below_mm) = (r.within(0.8, 8.0), r.within(4.0, 11.0));
        placed(&format!("odd {k}"), &d, k)
    };
    let only = std::env::var("NIHILO_ONLY").unwrap_or_default();
    (0..count).filter_map(one).filter(|(name, ..)| name.contains(&only)).collect()
}
