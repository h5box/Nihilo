//! The exported board, read back and measured by KiCad.

#[path = "drc/bench.rs"]
mod bench;
#[path = "drc/board.rs"]
mod board;
#[path = "kicad/referee.rs"]
mod referee;

use board::{Random, both_sides, compiled, finished, finished_at, sentinel};
use nihilo_geom::surface::{Mark, printed};
use nihilo_geom::{Point, Shape, area, copper, edges, grow, place, subtract, union};
use nihilo_ir::*;
use referee::{Scratch, cli, installed, script};
use serde_json::{Value, json};
use std::sync::OnceLock;

/// Seam by which an area may differ: KiCad and we draw arcs with corners.
const SEAM_MM: f64 = 0.001;
/// KiCad counts in nanometres, and turns footprints after it has rounded.
const ROUNDED_MM: f64 = 3e-6;

/// Finished boards: the example, one with parts on both sides at odd angles, and both with
/// ground inside, on four layers and on six. The last two are
/// round and an L, with pieces cut out.
fn boards() -> &'static [(Design, Layout)] {
    static BOARDS: OnceLock<Vec<(Design, Layout)>> = OnceLock::new();
    BOARDS.get_or_init(|| {
        let (one, two) = (sentinel(), both_sides());
        let (a, b) = (finished(&one, 1), finished_at(&two, 1, &[0.0, 37.0, 122.5, 211.0, 270.0]));
        // Pads below cases, with paste windows and holes.
        let three = compiled(include_str!("cooled.nhl").replace("PLACE", "place q bottom"));
        let c = finished(&three, 1);
        let (four, six) = (board::pressed(&one, &a, 4), board::pressed(&two, &b, 6));
        vec![(one, a), (two, b), (three, c), four, six, board::ring(), board::angle()]
    })
}

fn polygons(v: &Value) -> Vec<Polygon> {
    let ring = |r: &Value| -> Vec<Point> { r.as_array().unwrap().iter().map(point).collect() };
    let one = |p: &Value| Polygon { outer: ring(&p["outer"]), holes: p["holes"].as_array().unwrap().iter().map(ring).collect() };
    union(&v.as_array().unwrap().iter().map(one).collect::<Vec<_>>(), &[])
}

fn point(v: &Value) -> Point {
    (v[0].as_f64().unwrap(), v[1].as_f64().unwrap())
}

fn close(a: Point, b: Point) -> bool {
    (a.0 - b.0).abs() < ROUNDED_MM && (a.1 - b.1).abs() < ROUNDED_MM
}

/// How wide a seam would be that has the area by which the two differ.
fn seam(a: &[Polygon], b: &[Polygon]) -> f64 {
    let length: f64 = edges(b).map(|(a, b)| (a.0 - b.0).hypot(a.1 - b.1)).sum();
    (area(&subtract(a, b)) + area(&subtract(b, a))) / length.max(1e-3)
}

fn is(shape: &Shape, v: &Value) -> bool {
    seam(&[shape.polygon(1e-5).into()], &polygons(v)) < SEAM_MM
}

fn slot(v: &Value) -> Shape {
    Shape::stroke(point(&v[0]), point(&v[1]), v[2].as_f64().unwrap())
}

/// Every thing of the first list is once in the second, and nothing else is.
fn same_things<A: std::fmt::Debug, B: std::fmt::Debug>(ours: &[A], theirs: &[B], same: impl Fn(&A, &B) -> bool) {
    let mut left: Vec<&B> = theirs.iter().collect();
    for a in ours {
        let i = left.iter().position(|b| same(a, b));
        left.swap_remove(i.unwrap_or_else(|| panic!("{a:?} is missing")));
    }
    assert!(left.is_empty(), "too much: {left:?}");
}

/// What `read.py` calls a layer of copper.
fn called(b: &BoardSpec, layer: Copper) -> String {
    b.face(layer).map_or_else(|| format!("In{}", layer.0), |face| format!("{face:?}"))
}

/// Compares everything that KiCad finds in the export with the layout.
fn compare(d: &Design, l: &Layout, read: &Value) {
    let b = &d.board;
    assert_eq!(read["closed"], true);
    assert_eq!(read["copper"], serde_json::json!(b.coppers().map(|c| called(b, c)).collect::<Vec<_>>()));
    let cut: Vec<Polygon> = b.cutouts.iter().map(|c| place::cutout(c).polygon(1e-5).into()).collect();
    let whole = if b.outline.is_empty() { place::outline(b, 0.0).polygon(1e-5).into() } else { nihilo_geom::edge::polygon(b) };
    let outline = subtract(&[whole], &cut);
    assert!(seam(&outline, &polygons(&read["outline"])) < SEAM_MM);
    let mut nets: Vec<&str> = d.nets.iter().map(|n| n.name.as_str()).collect();
    nets.sort_unstable();
    let mut theirs: Vec<&str> = read["nets"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
    theirs.sort_unstable();
    assert_eq!(nets, theirs);

    let parts = read["parts"].as_array().unwrap();
    assert_eq!(parts.len(), l.placements.len() + b.holes.len() + l.spots.len());
    for p in &l.placements {
        let part = &d.parts[p.part];
        let found = parts.iter().find(|x| x["refdes"] == part.refdes.as_str());
        compare_part(d, p, found.unwrap_or_else(|| panic!("{} is missing", part.refdes)));
    }
    for (i, h) in b.holes.iter().enumerate() {
        let x = parts.iter().find(|x| x["refdes"] == format!("H{}", i + 1)).unwrap();
        assert!(close(point(&x["at"]), (h.x_mm, h.y_mm)));
        let pads = x["pads"].as_array().unwrap();
        assert!(pads.len() == 1 && pads[0]["plated"] == false && pads[0]["copper"].as_object().unwrap().is_empty());
        let hole = slot(&pads[0]["hole"]).polygon(1e-5);
        assert!(seam(&[Shape::disc((h.x_mm, h.y_mm), h.drill_mm).polygon(1e-5).into()], &[hole.into()]) < SEAM_MM);
        let head = Shape::disc((h.x_mm, h.y_mm), h.keepout_mm);
        assert!(Face::ALL.iter().all(|layer| is(&head, &x["yard"][format!("{layer:?}")])));
    }

    // Bare copper for the jig is one round pad, open to the contact and without paste.
    for (i, s) in l.spots.iter().enumerate() {
        let x = parts.iter().find(|x| x["refdes"] == format!("P{}", i + 1)).unwrap();
        assert!(close(point(&x["at"]), (s.x_mm, s.y_mm)));
        let pads = x["pads"].as_array().unwrap();
        let (pad, side) = (&pads[0], format!("{:?}", s.face));
        assert!(pads.len() == 1 && pad["hole"].is_null() && pad["test"] == true, "{pad}");
        assert_eq!((&pad["net"], &pad["mask"], &pad["paste"]), (&json!(d.nets[s.net].name), &json!([side]), &json!([])));
        let copper = pad["copper"].as_object().unwrap();
        let disc = Shape::disc((s.x_mm, s.y_mm), s.diameter_mm);
        assert!(copper.len() == 1 && is(&disc, &copper[&called(b, b.copper(s.face))]), "{pad}");
    }

    let name = |n: NetId| d.nets[n].name.as_str();
    let side = |s: &Value, layer: Copper| s == called(b, layer).as_str();
    let size = |v: &Value, mm: f64| (v.as_f64().unwrap() - mm).abs() < 6e-7;
    let web = if b.color == "white" { 0.13 } else { 0.1 };
    for (rule, mm) in b.rules.named().into_iter().chain([("mask-web", web)]).filter(|x| !["power-track", "part-gap"].contains(&x.0)) {
        assert!(size(&read["rules"][rule], mm), "{rule} is {}, not {mm}", read["rules"][rule]);
    }
    same_things(&l.tracks, read["tracks"].as_array().unwrap(), |t, x| {
        x[0] == name(t.net) && side(&x[1], t.layer) && size(&x[2], t.width_mm) && close(point(&x[3]), t.from) && close(point(&x[4]), t.to)
    });
    same_things(&l.vias, read["vias"].as_array().unwrap(), |v, x| {
        x[0] == name(v.net) && close(point(&x[1]), (v.x_mm, v.y_mm)) && size(&x[2], v.drill_mm) && size(&x[3], v.diameter_mm)
    });
    let ink: Vec<_> = Face::ALL.iter().flat_map(|layer| printed(d, l, *layer).into_iter().map(move |i| (*layer, i))).collect();
    same_things(&ink, read["strokes"].as_array().unwrap(), |(layer, i), x| {
        side(&x[0], d.board.copper(*layer))
            && close(point(&x[1]), i.from)
            && close(point(&x[2]), i.to)
            && (x[3].as_f64().unwrap() - i.width_mm).abs() < 1e-5
    });

    for layer in b.coppers() {
        for net in 0..d.nets.len() {
            let ours: Vec<Polygon> =
                l.pours.iter().filter(|p| p.net == net && p.layer == layer).flat_map(|p| p.polygons.iter().cloned()).collect();
            let theirs = read["areas"].as_array().unwrap().iter().filter(|a| a["net"] == name(net) && side(&a["side"], layer));
            let theirs: Vec<Polygon> = theirs.flat_map(|a| polygons(&a["filled"])).collect();
            let off = seam(&union(&ours, &[]), &union(&theirs, &[]));
            assert!(off < 1e-5, "the area of {} on {layer:?} is off by a seam of {off}", name(net));
        }
        compare_keepouts(d, l, layer, read["rule_areas"].as_array().unwrap());
    }
}

/// What is kept out, and where: under the heads of screws all copper, under parts what
/// the footprint says. A track may lie within 0.2 mm of a pad of the part.
fn compare_keepouts(d: &Design, l: &Layout, layer: Copper, areas: &[Value]) {
    let solid = |s: Shape| Polygon::from(s.polygon(1e-4));
    let heads: Vec<Polygon> = d.board.holes.iter().map(|h| solid(Shape::disc((h.x_mm, h.y_mm), h.keepout_mm))).collect();
    let ours = |of: fn(&Keepout) -> bool, beside: bool| -> Vec<Polygon> {
        let mut all = heads.clone();
        for p in &l.placements {
            let fp = d.footprint(p.part);
            // Where no copper at all may be, none may be inside either.
            let own = d.board.copper(p.face) == layer;
            let of = |k: &Keepout| of(k) && (own || if d.board.face(layer).is_some() { k.through } else { k.tracks && k.vias && k.pour });
            let pads: Vec<Polygon> = fp.pads.iter().filter(|_| beside).map(|x| solid(place::pad(p, x).grown(0.2))).collect();
            all.extend(fp.keepouts.iter().filter(|k| of(k)).flat_map(|k| subtract(&[solid(place::rect(p, &k.area))], &pads)));
        }
        union(&all, &[])
    };
    let theirs = |what: &str| -> Vec<Polygon> {
        let here = areas.iter().filter(|a| a[what] == true && a["layers"].as_array().unwrap().contains(&called(&d.board, layer).into()));
        union(&here.flat_map(|a| polygons(&a["area"])).collect::<Vec<_>>(), &[])
    };
    assert!(seam(&ours(|k| k.vias, false), &theirs("vias")) < SEAM_MM);
    assert!(seam(&ours(|k| k.pour, false), &theirs("pour")) < SEAM_MM);
    assert!(seam(&ours(|k| k.tracks, true), &theirs("tracks")) < SEAM_MM);
    assert!(theirs("pads").is_empty());
}

fn compare_part(d: &Design, p: &Placement, x: &Value) {
    let (part, fp) = (&d.parts[p.part], d.footprint(p.part));
    let who = &part.path;
    assert!(close(point(&x["at"]), (p.x_mm, p.y_mm)), "{who} is at {}", x["at"]);
    assert_eq!(x["side"], format!("{:?}", p.face), "{who}");
    let pads = x["pads"].as_array().unwrap();
    let (windows, pads): (Vec<&Value>, Vec<&Value>) =
        pads.iter().partition(|x| x["copper"].as_object().unwrap().is_empty() && x["hole"].is_null());
    assert_eq!((windows.len(), pads.len()), (fp.windows.len(), fp.pads.len()), "{who}");
    for (ours, theirs) in fp.windows.iter().zip(windows) {
        assert_eq!((&theirs["num"], &theirs["net"], &theirs["mask"]), (&json!(""), &json!(""), &json!([])), "{who}");
        assert_eq!(theirs["paste"], json!([format!("{:?}", p.face)]), "{who}");
        assert!(is(&place::rect(p, &ours.area), &theirs["shape"]), "{who}");
    }
    for (ours, theirs) in fp.pads.iter().zip(pads) {
        let who = format!("{who} pad {}", ours.num);
        assert_eq!(theirs["num"], ours.num.as_str());
        assert_eq!(theirs["net"], d.pad_net(p.part, ours).map_or("", |n| &d.nets[n].name), "{who}");
        assert_eq!(theirs["pin"], d.pad_pin(p.part, ours).map_or("", |r| &d.def(r.part).pins[r.pin].name), "{who}");
        assert_eq!(theirs["test"], d.def(p.part).class == PartClass::TestPoint, "{who}");
        assert_eq!(theirs["plated"], ours.kind != PadKind::Npth, "{who}");
        let sides = |layers: &[Face]| -> Vec<String> { layers.iter().map(|l| format!("{l:?}")).collect() };
        let list = |v: &Value| -> Vec<String> { v.as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect() };
        let copper = theirs["copper"].as_object().unwrap();
        let on: Vec<Copper> = d.board.coppers().filter(|c| p.has_copper(ours, &d.board, *c)).collect();
        assert_eq!(copper.len(), on.len(), "{who}");
        for layer in on {
            assert!(is(&place::pad(p, ours), &copper[&called(&d.board, layer)]), "{who}");
        }
        let open = match ours.kind {
            PadKind::Smd => sides(&[p.face]),
            PadKind::Via => Vec::new(),
            PadKind::Tht | PadKind::Npth => sides(&Face::ALL),
        };
        assert_eq!(list(&theirs["mask"]), open, "{who}");
        assert_eq!(list(&theirs["paste"]), if ours.paste { sides(&[p.face]) } else { Vec::new() }, "{who}");
        let margin = if ours.kind == PadKind::Npth { 0.1 } else { d.board.rules.mask_margin_mm };
        assert!((theirs["mask_margin"].as_f64().unwrap() - margin).abs() < ROUNDED_MM, "{who}");
        let hole = place::hole(p, ours).map(|h| Polygon::from(h.polygon(1e-5)));
        let theirs = (!theirs["hole"].is_null()).then(|| Polygon::from(slot(&theirs["hole"]).polygon(1e-5)));
        assert_eq!(hole.is_some(), theirs.is_some(), "{who}");
        assert!(hole.is_none() || seam(&[hole.unwrap()], &[theirs.unwrap()]) < SEAM_MM, "{who}");
    }
    // On its own side the courtyard and room around all pads, on the other side where
    // holes come out.
    let room = |x: &Pad| Polygon::from(place::pad(p, x).grown(place::excess_mm(&d.board)).polygon(1e-5));
    let yard = Polygon::from(place::rect(p, &fp.courtyard).polygon(1e-5));
    let own = union(&fp.pads.iter().map(room).collect::<Vec<_>>(), &[yard]);
    let other = union(&fp.pads.iter().filter(|x| matches!(x.kind, PadKind::Tht | PadKind::Npth)).map(room).collect::<Vec<_>>(), &[]);
    for (layer, ours) in [(p.face, own), (p.face.other(), other)] {
        let off = seam(&ours, &polygons(&x["yard"][format!("{layer:?}")]));
        assert!(off < SEAM_MM, "{who}: the courtyard is off by a seam of {off}");
    }
}

/// Any part anywhere, on both sides and at any angle, with copper that makes no sense.
fn scattered(d: &Design, seed: u64) -> Layout {
    let mut r = Random(seed);
    let (w, h) = (d.board.width_mm, d.board.height_mm);
    let layers = Face::ALL;
    let mut l = Layout::default();
    for (part, _) in d.real_parts() {
        let (x_mm, y_mm, rot_deg) = (r.within(0.0, w), r.within(0.0, h), r.within(-400.0, 400.0));
        l.placements.push(Placement { part, x_mm, y_mm, rot_deg, face: layers[r.below(2)] });
    }
    // KiCad gives copper that touches one net, unless the pads in it contradict each other.
    // So no track touches anything, and the areas leave room for it.
    let mut taken = layers.map(|layer| copper::pieces(d, &l, d.board.copper(layer)).into_iter().map(|p| p.shape).collect::<Vec<_>>());
    while l.tracks.len() < 100 {
        let from = (r.within(0.0, w), r.within(0.0, h));
        let to = (from.0 + r.within(-3.0, 3.0), from.1 + r.within(-3.0, 3.0));
        let t = Track { net: r.below(d.nets.len()), layer: Copper(r.below(2) as u8), width_mm: r.within(0.1, 1.0), from, to };
        let shape = Shape::stroke(from, to, t.width_mm);
        let taken = &mut taken[t.layer.index()];
        if taken.iter().all(|other| other.distance(&shape) > 0.01) {
            taken.push(shape);
            l.tracks.push(t);
        }
    }
    // Areas with holes in them, and others inside two of the holes.
    let middles: Vec<Point> = (0..40).map(|i| (3.0 + 5.0 * f64::from(i % 8), 4.0 + 6.0 * f64::from(i / 8))).collect();
    let mut blob = |c: Point, size: f64| Polygon::from(Shape::rect(c, (size, 0.7 * size), r.within(0.0, 90.0), 0.1 * size).polygon(0.01));
    let sieve: Vec<Polygon> = middles.iter().map(|c| blob(*c, 2.6)).collect();
    let islands: Vec<Polygon> = middles[..2].iter().map(|c| blob(*c, 1.2)).collect();
    let plate = [Polygon::from(place::outline(&d.board, 1.0).polygon(0.01))];
    for (net, layer) in [(0, Face::Top), (3, Face::Bottom)] {
        let tracks = l.tracks.iter().filter(|t| t.layer == d.board.copper(layer));
        let gaps: Vec<Polygon> = tracks.map(|t| Shape::stroke(t.from, t.to, t.width_mm + 0.1).polygon(0.01).into()).collect();
        l.pours.push(Pour { net, layer: d.board.copper(layer), polygons: subtract(&subtract(&plate, &sieve), &gaps) });
        l.pours.push(Pour { net: net + 1, layer: d.board.copper(layer), polygons: subtract(&islands, &gaps) });
    }
    // KiCad gives a via that touches something the net of it, so vias stand alone.
    for c in &middles[2..] {
        let (x_mm, y_mm, drill_mm) = (c.0 + r.within(-0.2, 0.2), c.1 + r.within(-0.2, 0.2), r.within(0.2, 0.5));
        let via = Via { net: r.below(d.nets.len()), x_mm, y_mm, drill_mm, diameter_mm: drill_mm + r.within(0.2, 0.5) };
        let shape = Shape::disc((x_mm, y_mm), via.diameter_mm);
        if layers.iter().all(|layer| copper::pieces(d, &l, d.board.copper(*layer)).iter().all(|p| p.shape.distance(&shape) > 0.01)) {
            l.vias.push(via);
        }
    }
    assert!(l.vias.len() > 5, "{}", l.vias.len());
    l.texts = vec![
        SilkText { text: "UP \"1\"".into(), face: Face::Top, x_mm: 12.0, y_mm: 9.0, rot_deg: 37.0 },
        SilkText { text: "DOWN".into(), face: Face::Bottom, x_mm: 30.0, y_mm: 20.0, rot_deg: -90.0 },
    ];
    l
}

#[test]
fn a_finished_board_comes_back_as_it_was() {
    if !installed() {
        return;
    }
    let scratch = Scratch::new("finished");
    for (i, (d, l)) in boards().iter().enumerate() {
        let read = script("read.py", &[&scratch.export(d, l, &i.to_string())]);
        compare(d, l, &read);
        assert_eq!(read["unconnected"], l.unrouted.len());
        // Only the strokes of texts are ours alone; everything else belongs to a part.
        let text = Face::ALL.iter().flat_map(|x| printed(d, l, *x)).filter(|i| matches!(i.mark, Mark::Text(_))).count();
        assert!(text > 100, "{text}");
    }
}

/// The ground of a board with 400 parts has as many corners. KiCad reads no line with more than a
/// million characters.
#[test]
fn kicad_opens_an_area_with_many_corners() {
    if !installed() {
        return;
    }
    let (scratch, mut b) = (Scratch::new("corners"), bench::bench());
    let turn = |i: u32| std::f64::consts::TAU * f64::from(i) / 60_000.0;
    // A gear: on a smooth round the corners would be too close to be told apart.
    let far = |i: u32| if i.is_multiple_of(2) { 9.0 } else { 8.9 };
    let outer: Vec<Point> = (0..60_000).map(|i| (20.0 + far(i) * turn(i).cos(), 15.0 + far(i) * turn(i).sin())).collect();
    let polygons = vec![Polygon { outer, holes: Vec::new() }];
    b.l.tracks.clear();
    b.l.pours = vec![Pour { net: b.d.ground, layer: Copper::TOP, polygons: polygons.clone() }];
    let read = script("read.py", &[&scratch.export(&b.d, &b.l, "gear")]);
    let theirs = filled(&b.d.board, &read, &b.d.nets[b.d.ground].name, Copper::TOP, &[]);
    assert!(seam(&polygons, &theirs) < SEAM_MM);
}

/// Copper of a net on a layer, as KiCad has it in its areas, without what is drilled away.
fn filled(b: &BoardSpec, read: &Value, net: &str, layer: Copper, holes: &[Polygon]) -> Vec<Polygon> {
    let all = read["areas"].as_array().unwrap().iter();
    let own = all.filter(|a| a["net"] == net && a["side"] == called(b, layer).as_str());
    subtract(&own.flat_map(|a| polygons(&a["filled"])).collect::<Vec<_>>(), holes)
}

/// Holes of an Excellon file: tool, and both ends of a slot.
fn drilled(text: &str) -> Vec<(f64, Point, Point)> {
    let at = |t: &str| -> Point {
        let (x, y) = t[1..].split_once('Y').unwrap();
        (x.parse().unwrap(), y.parse().unwrap())
    };
    let (mut tools, mut tool, mut out) = (std::collections::BTreeMap::new(), 0.0, Vec::new());
    for line in text.lines() {
        if let Some((name, size)) = line.strip_prefix('T').and_then(|t| t.split_once('C')) {
            tools.insert(name.to_string(), size.parse::<f64>().unwrap());
        } else if let Some(name) = line.strip_prefix('T') {
            tool = tools.get(name).copied().unwrap_or(0.0);
        } else if line.starts_with('X') {
            let (from, to) = line.split_once("G85").unwrap_or((line, line));
            out.push((tool, at(from), at(to)));
        }
    }
    out
}

#[test]
fn kicad_plots_the_board_without_a_complaint() {
    if !installed() {
        return;
    }
    let scratch = Scratch::new("plotted");
    let (d, l) = &boards()[1];
    let board = scratch.export(d, l, "board");
    let (board, out) = (board.to_str().unwrap(), scratch.dir.join("out"));
    std::fs::create_dir_all(&out).unwrap();
    let file = |name: &str| out.join(name).to_str().unwrap().to_string();
    let dir = format!("{}/", out.display());
    cli(&["pcb", "export", "gerbers", "--use-drill-file-origin", "-o", &dir, board]);
    cli(&["pcb", "export", "drill", "--drill-origin", "plot", "--excellon-separate-th", "-o", &dir, board]);
    for (side, name) in [("F", "top"), ("B", "bottom")] {
        let layers = format!("{side}.Cu,{side}.Mask,{side}.SilkS,{side}.Fab,{side}.CrtYd,Edge.Cuts");
        cli(&["pcb", "export", "svg", "--page-size-mode", "2", "--exclude-drawing-sheet", "--layers", &layers, "-o", &file(name), board]);
        assert!(std::fs::metadata(file(name)).unwrap().len() > 50_000);
    }
    cli(&["pcb", "export", "step", "--force", "--drill-origin", "--board-only", "-o", &file("board.step"), board]);
    assert!(std::fs::read_to_string(file("board.step")).unwrap().contains("MANIFOLD_SOLID_BREP"));
    let name = std::path::Path::new(board).file_stem().unwrap().to_str().unwrap();
    for layer in
        ["F_Cu.gtl", "B_Cu.gbl", "F_Mask.gts", "B_Mask.gbs", "F_Silkscreen.gto", "B_Silkscreen.gbo", "F_Paste.gtp", "Edge_Cuts.gm1"]
    {
        let text = std::fs::read_to_string(file(&format!("{name}-{layer}"))).unwrap();
        assert!(text.ends_with("M02*\n") && (text.contains("D01*") || text.contains("D03*")), "{layer}");
    }
    // The origin of the plots is that of the layout.
    let holes = copper::holes(d, l);
    for (plated, kind) in [(true, "PTH"), (false, "NPTH")] {
        let theirs = drilled(&std::fs::read_to_string(file(&format!("{name}-{kind}.drl"))).unwrap());
        let ours: Vec<&copper::Hole> = holes.iter().filter(|h| h.plated == plated).collect();
        same_things(&ours, &theirs, |h, (tool, from, to)| {
            let slot = Shape::stroke(*from, *to, *tool);
            seam(&[h.shape.polygon(1e-4).into()], &[slot.polygon(1e-4).into()]) < 0.001
        });
    }
}

/// Area of what `one` pour has and the `other` lacks. KiCad keeps a strip that is just as wide as
/// the narrowest one allowed, the crude pour of these tests drops it, and with it what hangs on the
/// rest by such a strip alone. Both may. What was joined widely counts, and what hangs on nothing.
fn disputed(track_mm: f64, one: &[Polygon], other: &[Polygon]) -> f64 {
    let half = track_mm / 2.0;
    let open = |p: &Polygon, by: f64| grow(&grow(std::slice::from_ref(p), -by), by);
    let joined = |pieces: &[Polygon]| {
        let wider = grow(pieces, 0.1 * half);
        area(&wider) - area(&subtract(&wider, other)) > 1e-6
    };
    let may = |p: &Polygon| {
        let strip = open(p, 0.9 * half);
        joined(&strip) && !joined(&open(p, 1.02 * half))
    };
    subtract(one, other).iter().filter(|p| !may(p)).map(|p| area(std::slice::from_ref(p))).sum()
}

/// Area of what hangs on the largest piece by less than the narrowest strip allowed.
fn behind_necks(track_mm: f64, all: &[Polygon]) -> f64 {
    let by = track_mm / 2.0 - 0.002;
    let mut pieces: Vec<f64> = grow(all, -by).iter().map(|p| area(&grow(std::slice::from_ref(p), by))).collect();
    pieces.sort_by(f64::total_cmp);
    pieces.pop();
    pieces.iter().sum()
}

#[test]
fn only_what_hangs_on_a_strip_is_disputed() {
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| Polygon { outer: vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)], holes: vec![] };
    let whole = vec![rect(0.0, 0.0, 10.0, 10.0)];
    let with = |more: &[Polygon]| union(&[&whole[..], more].concat(), &[]);
    let pocket = rect(11.0, 4.0, 12.0, 5.0);
    let found = |more: &[Polygon]| disputed(0.2, &with(more), &whole);
    assert_eq!(found(&[rect(10.0, 4.0, 11.0, 4.2)]), 0.0, "a strip from side to side");
    assert_eq!(found(&[rect(10.0, 4.0, 11.0, 4.2), pocket.clone()]), 0.0, "a pocket on a strip");
    assert!((found(std::slice::from_ref(&pocket)) - 1.0).abs() < 1e-3, "an island");
    assert!((found(&[rect(10.0, 4.0, 11.0, 4.3), pocket.clone()]) - 1.3).abs() < 1e-3, "a pocket on a wider strip");
    assert!((found(&[rect(10.0, 4.0, 11.0, 4.1), pocket]) - 1.1).abs() < 0.2, "a pocket on what is too narrow");
    assert!((found(&[rect(10.0, 4.0, 11.0, 5.0)]) - 1.0).abs() < 1e-3, "a piece of the edge");
    let hanging = |wide: f64| behind_necks(0.2, &with(&[rect(10.0, 4.0, 11.0, 4.0 + wide), rect(11.0, 4.0, 12.0, 5.0)]));
    assert_eq!(hanging(0.2), 0.0);
    assert!((hanging(0.15) - 1.0).abs() < 0.02, "a neck");
}

#[test]
fn filling_the_areas_again_changes_hardly_anything() {
    if !installed() {
        return;
    }
    let scratch = Scratch::new("filled");
    for (i, (d, l)) in boards().iter().enumerate() {
        let before = scratch.export(d, l, &format!("{i}/before"));
        let after = scratch.export(d, l, &format!("{i}/after"));
        let (old, new) = (script("read.py", &[&before]), script("read.py", &[&before, &after]));
        assert_eq!(new["unconnected"], 0);
        let holes: Vec<Polygon> = copper::holes(d, l).iter().map(|h| h.shape.polygon(1e-3).into()).collect();
        for p in &l.pours {
            let name = &d.nets[p.net].name;
            let (a, b) = (filled(&d.board, &old, name, p.layer, &holes), filled(&d.board, &new, name, p.layer, &holes));
            let (more, less) = (disputed(d.board.rules.track_mm, &b, &a), disputed(d.board.rules.track_mm, &a, &b));
            println!("{name} on {:?}: {:.2} mm2, {more:.3} more, {less:.3} less", p.layer, area(&a));
            assert!(more + less < 1e-3 * area(&a), "{more} mm2 more and {less} less");
            // KiCad leaves out spokes that lead nowhere, which are smaller.
            let pieces = |all: &[Polygon]| all.iter().filter(|p| area(std::slice::from_ref(p)) > 1.0).count();
            assert_eq!(pieces(&a), pieces(&b), "{name} on {:?} falls into other pieces", p.layer);
        }
        let list = scratch.dir.join(format!("{i}.txt"));
        std::fs::write(&list, format!("{}\n{}\n", before.display(), after.display())).unwrap();
        let found = script("check.py", &[&list]);
        assert_eq!(found[0], json!([]), "{i}: the areas as we made them");
        // Beside a spoke KiCad's own filling can be narrower than its own rule: 0.139 mm for 0.2 mm on
        // the round board, where ours keeps its shape until 0.1 mm are taken from its rim.
        let own_neck = |x: &&Value| {
            x[0] == "connection_width" && x[3].as_array().unwrap().iter().all(|at| at[2].as_str().unwrap().starts_with("Zone ["))
        };
        let bad: Vec<&Value> = found[1].as_array().unwrap().iter().filter(|x| !own_neck(x)).collect();
        assert!(bad.is_empty(), "{i}: {bad:?}");
    }
}

/// What the product itself routes on four and on six layers: nothing is missing, ground or a
/// supply is on every layer, and neither check finds anything.
#[test]
fn our_own_copper_on_more_layers() {
    let (one, two) = (&boards()[0], &boards()[1]);
    let scratch = Scratch::new("own-layers");
    let mut list = String::new();
    for (i, ((d, l), layers)) in [(one, 4), (two, 4), (one, 6)].into_iter().enumerate() {
        let (d, _) = board::pressed(d, l, layers);
        let l = Layout { texts: l.texts.clone(), ..nihilo_fab::route(&d, l.placements.clone(), 1) };
        assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
        // The third layer of four and the fourth of six is for the supplies.
        let kind = |c: Copper| if c == Copper(layers / 2) { NetKind::Power } else { NetKind::Ground };
        let filled = |c: Copper| l.pours.iter().any(|p| p.layer == c && d.nets[p.net].kind == kind(c) && !p.polygons.is_empty());
        assert!(d.board.coppers().all(filled));
        let wrong: Vec<_> = nihilo_fab::drc(&d, &l).0.into_iter().filter(|x| x.severity == Severity::Error).map(|x| x.message).collect();
        // Letters of the source are the business of the placer.
        assert_eq!(wrong, [""; 0]);
        if !installed() {
            continue;
        }
        let file = scratch.export(&d, &l, &i.to_string());
        let read = script("read.py", &[&file]);
        compare(&d, &l, &read);
        assert_eq!(read["unconnected"], 0);
        list += &format!("{}\n", file.display());
    }
    if installed() {
        let boards = scratch.dir.join("boards.txt");
        std::fs::write(&boards, list).unwrap();
        assert_eq!(script("check.py", &[&boards]), serde_json::json!([[], [], []]));
    }
}

/// Parts that touch each other and the head of a screw are right for both checks, and
/// wrong for both when they overlap by a hundredth of a millimetre.
#[test]
fn courtyards_may_touch() {
    if !installed() {
        return;
    }
    let scratch = Scratch::new("touching");
    let mut list = String::new();
    let mut ours = Vec::new();
    for (i, (rot_deg, layer)) in [(0.0, Face::Top), (37.0, Face::Top), (211.3, Face::Bottom)].into_iter().enumerate() {
        for (k, closer) in [0.0, 0.01].into_iter().enumerate() {
            let mut b = bench::bench();
            b.l.tracks.clear();
            // The courtyards are 2 mm wide and end 1 mm below the origin of the part.
            let one = Placement { part: 0, x_mm: 20.0, y_mm: 15.0, rot_deg, face: layer };
            let (x_mm, y_mm) = one.apply((2.0 - closer, 0.0));
            b.l.placements = vec![one, Placement { part: 1, x_mm, y_mm, ..one }];
            let head = one.apply((0.0, -1.0 - 2.5 + closer));
            b.screw(head.0, head.1);
            ours.push(place::clashes(&b.d, &b.l.placements).len());
            list += &format!("{}\n", scratch.export(&b.d, &b.l, &format!("{i}-{k}")).display());
        }
    }
    let boards = scratch.dir.join("boards.txt");
    std::fs::write(&boards, list).unwrap();
    let found = script("check.py", &[&boards]);
    let theirs = found.as_array().unwrap().iter().map(|b| b.as_array().unwrap().iter().filter(|x| x[0] == "courtyards_overlap").count());
    assert_eq!((ours, theirs.collect::<Vec<_>>()), (vec![0, 2, 0, 2, 0, 2], vec![0, 2, 0, 2, 0, 2]));
}

/// The room around the holes of a header with a pitch of 1.27 mm leaves small gaps between four of them, at any angle
/// and on both sides. KiCad wants an outline that does not touch itself, and still knows what is in the way.
#[test]
fn a_courtyard_may_have_gaps() {
    if !installed() {
        return;
    }
    let scratch = Scratch::new("gaps");
    let mut list = String::new();
    for (i, (rot_deg, face)) in [(0.0, Face::Top), (37.0, Face::Top), (90.0, Face::Bottom), (211.3, Face::Bottom)].into_iter().enumerate() {
        for near in [false, true] {
            let mut b = bench::bench();
            b.l.tracks.clear();
            let pin = |k: usize| (1.27 * (k % 2) as f64, 1.27 * (k / 2) as f64);
            b.comb(0).pads =
                (0..8).map(|k| bench::pad(&(k + 1).to_string(), PadKind::Tht, pin(k), (1.0, 1.0), Some((0.65, 0.65)))).collect();
            b.comb(0).courtyard = RectMm { x0: 0.0, y0: 0.0, x1: 0.1, y1: 0.1 };
            let one = Placement { part: 0, x_mm: 20.0, y_mm: 15.0, rot_deg, face };
            let (x_mm, y_mm) = one.apply((if near { 2.9 } else { 3.2 }, 0.0));
            b.l.placements = vec![one, Placement { part: 1, x_mm, y_mm, ..one }];
            assert_eq!(place::clashes(&b.d, &b.l.placements).len(), usize::from(near));
            list += &format!("{}\n", scratch.export(&b.d, &b.l, &format!("{i}-{near}")).display());
        }
    }
    let boards = scratch.dir.join("boards.txt");
    std::fs::write(&boards, list).unwrap();
    for (i, board) in script("check.py", &[&boards]).as_array().unwrap().iter().enumerate() {
        let of = |kind: &str| board.as_array().unwrap().iter().filter(|x| x[0] == kind).count();
        assert_eq!((of("malformed_courtyard"), of("courtyards_overlap")), (0, i % 2), "board {i}: {board}");
    }
}

#[test]
fn parts_lie_on_both_sides_and_at_any_angle() {
    if !installed() {
        return;
    }
    let (d, scratch) = (sentinel(), Scratch::new("scattered"));
    for seed in 0..4 {
        let l = scattered(&d, seed);
        compare(&d, &l, &script("read.py", &[&scratch.export(&d, &l, &seed.to_string())]));
    }
}

/// The distances by voltage are in the project as rules, and KiCad finds the same with them as
/// our own check: a hundredth of a millimetre more than asked for is right, one less is wrong.
#[test]
fn kicad_measures_distances_by_voltage() {
    use bench::{Bench, G, S, T, V, bench};
    if !installed() {
        return;
    }
    let volts = |b: &mut Bench, net: f64, volts: f64| {
        let id = b.net(net);
        b.d.nets[id].class.peak_volts = Some(volts);
    };
    /// Two tracks on layer 2, joined to nothing.
    fn inside(b: &mut Bench, mm: f64) {
        b.d.board.layers = 4;
        for (net, y) in [(S, 5.0), (G, 5.0 - 0.2 - mm)] {
            let net = b.net(net);
            b.l.tracks.push(Track { net, layer: Copper(1), width_mm: 0.2, from: (15.0, y), to: (25.0, y) });
        }
    }
    type Make<'a> = &'a dyn Fn(&mut Bench, f64);
    let cases: [(&str, f64, Make); 7] = [
        ("outside at 48 V", 0.3, &|b, mm| {
            volts(b, S, 48.0);
            b.detour(S, G + 0.2 + mm);
        }),
        ("outside at 24 V", 0.2, &|b, mm| {
            volts(b, S, 24.0);
            b.detour(S, G + 0.2 + mm);
        }),
        ("80 V above and below ground", 0.8, &|b, mm| {
            volts(b, S, 80.0);
            volts(b, T, -80.0);
            b.detour(S, T - 0.2 - mm);
        }),
        ("the higher of two", 1.6, &|b, mm| {
            volts(b, S, 48.0);
            volts(b, T, 400.0);
            b.detour(S, T - 0.2 - mm);
        }),
        ("inside at 48 V", 0.2, &|b, mm| {
            volts(b, S, 48.0);
            inside(b, mm);
        }),
        ("inside at 400 V", 0.25, &|b, mm| {
            volts(b, S, 400.0);
            inside(b, mm);
        }),
        // The second pad of one comb beside the third of the other.
        ("pads at 48 V", 0.64, &|b, mm| {
            volts(b, S, 48.0);
            b.l.tracks.clear();
            (b.l.placements[1].x_mm, b.l.placements[1].y_mm) = (10.0 + 1.0 + mm, V + 4.0);
        }),
    ];
    let scratch = Scratch::new("volts");
    let (mut files, mut told) = (Vec::new(), Vec::new());
    for (i, (what, must, make)) in cases.iter().enumerate() {
        for (more, wrong) in [(0.01, false), (-0.01, true)] {
            let mut b = bench();
            make(&mut b, must + more);
            assert_eq!(b.codes().contains(&"F010".to_string()), wrong, "{what}, ours: {:?}", b.found());
            files.push(scratch.export(&b.d, &b.l, &format!("{i}-{wrong}")));
            told.push((*what, wrong));
        }
    }
    // How far the pads of one part are apart is up to its maker.
    let mut b = bench();
    volts(&mut b, S, 48.0);
    b.comb(0).pads.iter_mut().for_each(|p| p.h = 3.7);
    assert!(!b.codes().contains(&"F010".to_string()));
    files.push(scratch.export(&b.d, &b.l, "one-part"));
    told.push(("pads of one part", false));
    // Neither are the tracks that leave its pins; one that comes from elsewhere has room.
    for (what, wrong) in [("tracks from its pins", false), ("a track between the pins of another part", true)] {
        let mut b = bench();
        volts(&mut b, S, 48.0);
        b.comb(0).pads[1..3].iter_mut().for_each(|p| p.h = 3.7);
        b.cut(G);
        match wrong {
            false => b.lay(G, Face::Top, &[(10.0, 14.8), (10.7, 14.8), (10.7, G), (30.0, G)]),
            true => {
                b.lay(G, Face::Top, &[(10.0, G), (28.0, G), (28.0, 14.8), (32.0, 14.8), (32.0, G)]);
                b.comb(1).pads[2].h = 3.7;
                b.comb(1).pads[1].h = 1.0;
                b.comb(1).courtyard = RectMm { x0: -1.0, y0: -1.0, x1: 1.0, y1: 1.0 };
            }
        }
        assert_eq!(b.codes().contains(&"F010".to_string()), wrong, "{what}, ours: {:?}", b.found());
        files.push(scratch.export(&b.d, &b.l, &format!("pins-{wrong}")));
        told.push((what, wrong));
    }
    let list = scratch.dir.join("boards.txt");
    std::fs::write(&list, files.iter().map(|f| format!("{}\n", f.display())).collect::<String>()).unwrap();
    for ((what, wrong), found) in told.iter().zip(script("check.py", &[&list]).as_array().unwrap()) {
        let close = found.as_array().unwrap().iter().any(|x| x[0] == "clearance");
        assert_eq!(close, *wrong, "{what}: {found}");
    }
}

/// `n` pairs of resistors around openings in the board: names have to stand close to them.
fn crowded(n: usize, board: &str) -> Design {
    let pairs: String = (0..n).map(|i| format!("V -- r{i}: Res(1kohm) -- n{i}: Res(1kohm) -- GND\n")).collect();
    compiled(format!(
        "use connector/screw-terminal, passive
        device Strip {{
            net V 5V
            net GND ground
            in: Screw2
            in.P1 -- V
            in.P2 -- GND
            {pairs}
            board {{ test-points none; {board} }}
        }}"
    ))
}

/// The sentence in the report, that all rules in the KiCad project of the package hold, with
/// boards as `nihilo fab` lays them out and with KiCad as the judge. Names that ran into a slot were
/// 21 errors for it.
#[test]
fn kicad_finds_no_error_around_openings() {
    if !installed() {
        return;
    }
    let boards = [
        crowded(14, "circle 40mm; cutout 14mm x 4mm at 20mm 26mm; cutout 2mm x 9mm at 11mm 18mm; cutout circle 6mm at 27mm 15mm"),
        crowded(16, "size 44mm x 34mm; cutout 26mm x 2mm at 24mm 17mm corner 1mm; cutout 2mm x 9mm at 36mm 9mm rot 20deg"),
        crowded(
            12,
            "outline {\nat 0mm 0mm corner 2mm\nat 48mm 0mm\nat 48mm 18mm\nat 22mm 18mm corner 1mm\nat 22mm 40mm\nat 0mm 40mm\n}\ncutout 3mm x 14mm at 12mm 26mm\n",
        ),
    ];
    let scratch = Scratch::new("openings");
    let mut list = String::new();
    for (i, d) in boards.iter().enumerate() {
        let l =
            nihilo_fab::layout(d, &nihilo_fab::LayoutOptions { seed: 1, effort: 1 }).unwrap_or_else(|e| panic!("{i}: {}", e.0[0].message));
        let own = nihilo_fab::drc(d, &l);
        assert!(l.unrouted.is_empty() && !own.has_errors(), "{i}: {}", own.render(&Default::default()));
        let names = l.texts.iter().filter(|t| t.text.starts_with('R')).count();
        assert!(names > 8, "{i}: {names} names are too few to try anything");
        list += &format!("{}\n", scratch.export(d, &l, &i.to_string()).display());
    }
    let paths = scratch.dir.join("boards.txt");
    std::fs::write(&paths, list).unwrap();
    for (i, found) in script("check.py", &[&paths]).as_array().unwrap().iter().enumerate() {
        let is_bad = |x: &&Value| x[1] == "error" || x[0].as_str().unwrap().starts_with("silk");
        let bad: Vec<&Value> = found.as_array().unwrap().iter().filter(is_bad).collect();
        assert!(bad.is_empty(), "{i}: {bad:?}");
    }
}

/// Room around the pins of a fine header closes in on small holes between them. A courtyard with a
/// hole was one line that touches itself, which KiCad calls malformed.
#[test]
fn courtyards_close_around_nothing() {
    if !installed() {
        return;
    }
    let pads: String = (0..8)
        .map(|i| {
            let (x, y) = (f64::from(i / 2) * 1.27 - 1.905, f64::from(i % 2) * 1.27 - 0.635);
            format!("pad {} tht circle 0.9mm x 0.9mm at {x}mm {y}mm drill 0.6mm\n", i + 1)
        })
        .collect();
    let pins: String = (1..9).map(|i| format!("pin {i} P{i} passive\n")).collect();
    let d = compiled(format!(
        "part Fine {{
            class connector
            brief \"Pins with a pitch of 1.27 mm\"
            {pins}
            footprint \"2x4\" {{
                {pads}
            }}
            body 5.1mm x 2.6mm x 2mm leads 3mm color \"#202020\"
        }}
        device Small {{
            net V 5V
            net GND ground
            in: Fine
            in.P1 -- V
            in.P2 -- GND
            board {{ size 20mm x 20mm; test-points none }}
        }}"
    ));
    let l = nihilo_fab::layout(&d, &nihilo_fab::LayoutOptions { seed: 1, effort: 1 }).unwrap_or_else(|e| panic!("{}", e.0[0].message));
    let scratch = Scratch::new("fine-header");
    let list = scratch.dir.join("boards.txt");
    std::fs::write(&list, format!("{}\n", scratch.export(&d, &l, "fine").display())).unwrap();
    assert_eq!(script("check.py", &[&list]), json!([[]]));
}
