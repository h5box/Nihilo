//! The bench of whole boards: places, routes and lets others judge. What it measures is in
//! docs/ARCHITECTURE.md, "The bench of whole boards".

#[allow(dead_code)]
#[path = "layout/devices.rs"]
mod devices;
#[path = "bench/foreign.rs"]
mod foreign;
#[path = "bench/judges.rs"]
mod judges;
#[path = "bench/plain.rs"]
mod plain;
#[path = "kicad/referee.rs"]
mod referee;

use devices::{Recipe, Supply};
use foreign::foreign;
use judges::{Verdict, export, freeroute, freerouting, kicad, script};
use nihilo_fab::{LayoutOptions, drc, layout, route};
use nihilo_geom::place;
use nihilo_ir::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A board to be laid out.
struct Task {
    name: String,
    design: Design,
    /// A placement to route beside our own, by a designer.
    given: Option<Vec<Placement>>,
    /// The designer's own tracks.
    drawn: Option<(f64, usize)>,
}

/// The ways to a finished board, in the order of the table.
const WAYS: [&str; 5] = ["designer", "given, Freerouting", "given, ours", "ours", "ours, Freerouting"];

/// Boards of our own registry, from 50 parts to 400.
fn own() -> Vec<Task> {
    let r = Recipe::default;
    let of = |k: usize| Recipe { chips: k, sensors: k, lights: 2 * k, buttons: k, dividers: 2 * k, outputs: k, links: k, ..r() };
    let all = [
        Recipe {
            name: "all-crowded",
            sensors: 1,
            buzzer: true,
            buttons: 2,
            links: 1,
            lights: 3,
            dividers: 2,
            outputs: 1,
            density: 0.6,
            ..r()
        },
        Recipe { name: "relays", outputs: 8, density: 0.45, supply: Supply::Header, ..r() },
        Recipe { name: "chain-40", chain: 40, density: 0.45, aspect: 1.4, supply: Supply::Header, ..r() },
        Recipe { name: "chips-3", density: 0.45, supply: Supply::Header, ..of(3) },
        Recipe { name: "chips-6", density: 0.42, supply: Supply::Header, ..of(6) },
        Recipe { name: "chips-10", density: 0.4, supply: Supply::Header, ..of(10) },
        Recipe { name: "chips-14", density: 0.4, supply: Supply::Header, ..of(14) },
        Recipe { name: "tight-6", density: 0.6, supply: Supply::Header, ..of(6) },
        Recipe { name: "four-6", density: 0.75, supply: Supply::Header, board: "layers 4", ..of(6) },
        Recipe { name: "four-10", density: 0.65, supply: Supply::Header, board: "layers 4", ..of(10) },
        Recipe { name: "four-14", density: 0.55, supply: Supply::Header, board: "layers 4", ..of(14) },
    ];
    all.iter().map(|r| Task { name: r.name.into(), design: r.design(), given: None, drawn: None }).collect()
}

/// Names of boards in PCBench, one per line.
const CHOSEN: &str = include_str!("bench/chosen.txt");

fn chosen() -> impl Iterator<Item = &'static str> {
    CHOSEN.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// The boards of others, if `PCBENCH` names the directory with a copy of that collection.
fn others() -> Vec<Task> {
    let Some(dir) = std::env::var_os("PCBENCH").map(PathBuf::from) else {
        println!("PCBENCH does not say where PCBench is: only boards of our own");
        return Vec::new();
    };
    let path = |name: &str| dir.join("PCBs").join(name).join("processed.kicad_pcb").to_str().unwrap().to_string();
    let paths: Vec<String> = chosen().map(path).collect();
    let text = script("read.py", &paths.iter().map(|p| &p[..]).collect::<Vec<_>>()).unwrap();
    let boards = text.lines().filter(|l| l.starts_with(['{', '"'])).map(|l| serde_json::from_str::<Value>(l).unwrap());
    let task = |(name, v): (&str, Value)| {
        let f = foreign(&v).unwrap_or_else(|why| panic!("{name}: {why}"));
        Task { name: name.into(), design: f.design, given: Some(f.placements), drawn: Some(f.drawn) }
    };
    chosen().zip(boards).map(task).collect()
}

fn number(name: &str, usual: u64) -> u64 {
    std::env::var(name).ok().and_then(|s| s.parse().ok()).unwrap_or(usual)
}

fn track_mm(l: &Layout) -> f64 {
    l.tracks.iter().map(|t| (t.from.0 - t.to.0).hypot(t.from.1 - t.to.1)).sum()
}

/// Our own result, as KiCad sees it.
fn judged(d: &Design, l: &Layout, seconds: f64, dir: &Path) -> Verdict {
    let bare = Layout { placements: l.placements.clone(), ..Layout::default() };
    let found = kicad(&[export(d, &bare, &dir.join("bare")), export(d, l, dir)], dir);
    let vias = l.vias.iter().filter(|v| v.net != d.ground).count();
    Verdict { open: found[1].0, faults: found[1].1.saturating_sub(found[0].1), track_mm: track_mm(l), vias, seconds }
}

/// What our own rule check says, by code, but for connections and wishes that are missed.
fn own_findings(d: &Design, l: &Layout) -> BTreeMap<String, usize> {
    let mut out: BTreeMap<String, usize> = BTreeMap::new();
    let found = drc(d, l).0.into_iter().filter(|f| !["F002", "F021"].contains(&&f.code[..]));
    found.for_each(|f| *out.entry(f.code).or_default() += 1);
    out
}

struct Row {
    name: String,
    parts: usize,
    pads: usize,
    size: (f64, f64),
    ways: [Option<Result<Verdict, String>>; WAYS.len()],
    notes: Vec<String>,
}

/// Runs jobs side by side.
fn side_by_side<T: Sync>(jobs: &[T], threads: usize, work: impl Fn(&T) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(job) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    work(job);
                }
            });
        }
    });
}

fn table(rows: &[Row]) -> String {
    let mut s = String::from(
        "| board | parts | pads | mm | way | open | faults | track mm | vias | s |\n|---|--:|--:|---|---|--:|--:|--:|--:|--:|\n",
    );
    for r in rows {
        let mut head = format!("{} | {} | {} | {:.0} x {:.0}", r.name, r.parts, r.pads, r.size.0, r.size.1);
        for (way, v) in WAYS.iter().zip(&r.ways) {
            let Some(v) = v else { continue };
            let _ = match v {
                Ok(v) if *way == WAYS[0] => writeln!(s, "| {head} | {way} | | | {:.0} | {} | |", v.track_mm, v.vias),
                Ok(v) => writeln!(s, "| {head} | {way} | {} | {} | {:.0} | {} | {:.0} |", v.open, v.faults, v.track_mm, v.vias, v.seconds),
                Err(why) => writeln!(s, "| {head} | {way} | {why} | | | | |"),
            };
            head = " | | |".into();
        }
        for n in &r.notes {
            let _ = writeln!(s, "| | | | | {n} | | | | | |");
        }
    }
    let _ = writeln!(s, "\n| way | boards | finished | open | faults | s |\n|---|--:|--:|--:|--:|--:|");
    for (k, way) in WAYS.iter().enumerate().skip(1) {
        let all: Vec<&Result<Verdict, String>> = rows.iter().filter_map(|r| r.ways[k].as_ref()).collect();
        let good: Vec<&Verdict> = all.iter().filter_map(|v| v.as_ref().ok()).collect();
        let sum = |of: fn(&Verdict) -> f64| good.iter().map(|v| of(v)).fold(0.0, |a, b| a + b);
        let finished = good.iter().filter(|v| v.is_finished()).count();
        let (open, faults) = (sum(|v| v.open as f64), sum(|v| v.faults as f64));
        let _ = writeln!(s, "| {way} | {} | {finished} | {open} | {faults} | {:.0} |", all.len(), sum(|v| v.seconds));
    }
    s
}

/// All boards, all ways. How to run it is in docs/ARCHITECTURE.md.
#[test]
#[ignore = "takes long"]
fn bench() {
    if !referee::installed() {
        return;
    }
    let only = std::env::var("ONLY").ok();
    let wanted = |t: &Task| only.as_deref().is_none_or(|o| o.split(',').any(|x| t.name.contains(x)));
    let tasks: Vec<Task> = own().into_iter().chain(others()).filter(wanted).collect();
    let out = std::env::var_os("BENCH").map_or(Path::new(env!("CARGO_TARGET_TMPDIR")).join("bench"), PathBuf::from);
    std::fs::create_dir_all(&out).unwrap();
    let o = LayoutOptions { seed: number("SEED", 1), effort: number("EFFORT", 8) as u32 };
    let skip = std::env::var("SKIP").unwrap_or_default();
    let mut placed: Vec<Option<Vec<Placement>>> = Vec::new();
    let mut rows: Vec<Row> = Vec::new();
    for t in &tasks {
        let (d, dir) = (&t.design, out.join(&t.name));
        let mut notes = Vec::new();
        let mut ways = [const { None }; WAYS.len()];
        ways[0] = t.drawn.map(|(track_mm, vias)| Ok(Verdict { track_mm, vias, ..Verdict::default() }));
        let mut judge = |l: &Layout, seconds: f64, way: &str| {
            let v = judged(d, l, seconds, &dir.join(way));
            let own = own_findings(d, l);
            // Two judges, and one of them is ours: they have to agree.
            if l.unrouted.len() != v.open || own.values().sum::<usize>() != v.faults {
                notes.push(format!("our own check of {way}: {} open, {own:?}", l.unrouted.len()));
            }
            v
        };
        if let Some(given) = t.given.as_ref().filter(|_| !skip.contains("given")) {
            let started = Instant::now();
            let l = route(d, given.clone(), o.seed);
            ways[2] = Some(Ok(judge(&l, started.elapsed().as_secs_f64(), "given")));
        }
        let mut own = None;
        if !skip.contains("ours") {
            let started = Instant::now();
            ways[3] = Some(match layout(d, &o) {
                Ok(l) => {
                    let v = judge(&l, started.elapsed().as_secs_f64(), "ours");
                    own = Some(l.placements);
                    Ok(v)
                }
                Err(why) => Err(why.0.iter().map(|e| e.message.clone()).collect::<Vec<_>>().join("; ")),
            });
        }
        placed.push(own);
        let pads =
            d.real_parts().flat_map(|(p, _)| d.footprint(p).pads.iter().map(move |x| (p, x))).filter(|(p, x)| d.pad_net(*p, x).is_some());
        let size = (d.board.width_mm, d.board.height_mm);
        rows.push(Row { name: t.name.clone(), parts: d.real_parts().count(), pads: pads.count(), size, ways, notes });
        println!("{}", table(&rows[rows.len() - 1..]).lines().skip(2).take_while(|l| !l.is_empty()).collect::<Vec<_>>().join("\n"));
    }
    if let Some(command) = freerouting().filter(|_| !skip.contains("freerouting")) {
        let limit = Duration::from_secs(number("LIMIT", 600));
        let jobs = (0..tasks.len()).flat_map(|k| [(k, 1, tasks[k].given.as_ref()), (k, 4, placed[k].as_ref())]);
        let jobs: Vec<(usize, usize, &Vec<Placement>)> = jobs.filter_map(|(k, way, p)| Some((k, way, p?))).collect();
        let rows = Mutex::new(&mut rows);
        side_by_side(&jobs, 4, |(k, way, placements)| {
            let dir = out.join(&tasks[*k].name).join(if *way == 1 { "given-freerouting" } else { "ours-freerouting" });
            let v = freeroute(&command, &tasks[*k].design, placements, &dir, limit);
            rows.lock().unwrap()[*k].ways[*way] = Some(v);
        });
    }
    let text = table(&rows);
    println!("\n{text}");
    std::fs::write(out.join("bench.md"), text).unwrap();
}

/// A scratch directory of a test's own.
fn fresh(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Parts in rows, on both sides and at many angles, without a track.
fn scattered(d: &Design) -> Layout {
    const ANGLES: [f64; 7] = [0.0, 90.0, 180.0, 270.0, 45.0, 30.0, 211.0];
    let at = |(i, (part, _)): (usize, (PartId, &Part))| Placement {
        part,
        x_mm: 12.0 + 17.0 * (i % 6) as f64,
        y_mm: 12.0 + 17.0 * (i / 6) as f64,
        rot_deg: ANGLES[i % ANGLES.len()],
        face: if i % 3 == 0 { Face::Bottom } else { Face::Top },
    };
    Layout { placements: d.real_parts().enumerate().map(at).collect(), ..Layout::default() }
}

/// What the bench takes from a board has to lie where it was: our own board, written for
/// KiCad and read back like one of others.
#[test]
fn a_board_is_read_as_it_was_written() {
    if !referee::installed() {
        return;
    }
    let r = Recipe { sensors: 1, links: 1, lights: 1, ..Recipe::default() };
    let d = devices::design_of(&r.source((110.0, 90.0)));
    let (l, dir) = (scattered(&d), fresh("bench-read"));
    let text = script("read.py", &[export(&d, &l, &dir).to_str().unwrap()]).unwrap();
    let board = text.lines().find(|l| l.starts_with('{')).unwrap();
    let f = foreign(&serde_json::from_str(board).unwrap()).unwrap();
    assert!((f.design.board.width_mm, f.design.board.height_mm) == (110.0, 90.0), "{:?}", f.design.board);
    let mut pads = 0;
    for p in &l.placements {
        let refdes = &d.parts[p.part].refdes;
        let (part, _) = f.design.real_parts().find(|(_, x)| x.refdes == *refdes).unwrap_or_else(|| panic!("{refdes} is missing"));
        let read = f.placements.iter().find(|q| q.part == part).unwrap();
        assert_eq!(read.face, p.face, "{refdes}");
        let theirs: Vec<_> = read.pads(f.design.footprint(part)).collect();
        for (pad, at, _) in p.pads(d.footprint(p.part)) {
            let same =
                |x: &(&Pad, (f64, f64), f64)| x.0.num == pad.num && x.0.kind == pad.kind && (x.1.0 - at.0).hypot(x.1.1 - at.1) < 1e-4;
            let (own, ..) = theirs.iter().find(|x| same(x)).unwrap_or_else(|| panic!("pad {} of {refdes} is not at {at:?}", pad.num));
            let size = if pad.kind == PadKind::Npth { pad.drill.unwrap() } else { (pad.w, pad.h) };
            assert!((own.w - size.0).abs() < 1e-5 && (own.h - size.1).abs() < 1e-5, "pad {} of {refdes}: {own:?}", pad.num);
            let net = |d: &Design, part: PartId, pad: &Pad| d.pad_net(part, pad).map(|n| d.nets[n].name.clone());
            let ours = net(&d, p.part, pad).filter(|_| pad.kind != PadKind::Npth);
            assert_eq!(net(&f.design, part, own), ours.filter(|n| wired(&d, n)), "pad {} of {refdes}", pad.num);
            pads += 1;
        }
    }
    assert!(pads > 60);
}

/// Whether a net joins two pins of real parts.
fn wired(d: &Design, net: &str) -> bool {
    d.pins_on(d.net_by_name(net).unwrap()).filter(|(r, _)| !d.def(r.part).is_virtual()).count() > 1
}

/// The answer of a router is drawn where it says, and KiCad counts what is still open.
#[test]
fn an_answer_is_drawn_and_judged() {
    if !referee::installed() {
        return;
    }
    let r = Recipe { supply: Supply::Bench, ..Recipe::default() };
    let d = devices::design_of(&r.source((110.0, 90.0)));
    let mut l = scattered(&d);
    l.placements.iter_mut().for_each(|p| p.face = Face::Top);
    // A resistor and its lamp stand side by side, with the pads of their net next to each other.
    let [lamp, resistor] = ["dl0", "rl0"].map(|p| d.part_by_path(p).unwrap());
    let net = (0..d.nets.len()).find(|n| [lamp, resistor].iter().all(|p| d.parts[*p].pins.contains(&Some(*n)))).unwrap();
    let k = |part: PartId, l: &Layout| l.placements.iter().position(|p| p.part == part).unwrap();
    let (i, j) = (k(resistor, &l), k(lamp, &l));
    let end = |p: &Placement| p.pads(d.footprint(p.part)).find(|(x, ..)| d.pad_net(p.part, x) == Some(net)).unwrap().1;
    let turned = |p: Placement, x_mm: f64, right: bool| {
        let both = [0.0, 180.0].map(|rot_deg| Placement { x_mm, y_mm: l.placements[i].y_mm, rot_deg, ..p });
        both.into_iter().find(|p| (end(p).0 > p.x_mm) == right).unwrap()
    };
    let x = l.placements[i].x_mm;
    let (one, other) = (turned(l.placements[i], x, true), turned(l.placements[j], x + 5.0, false));
    (l.placements[i], l.placements[j]) = (one, other);
    let (a, b) = (end(&one), end(&other));
    let dir = fresh("bench-answer");
    let board = export(&d, &l, &dir);
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    script("freeroute.py", &["ask", board.to_str().unwrap(), &d.nets[d.ground].name, &path("board.dsn")]).unwrap();
    let dsn = std::fs::read_to_string(path("board.dsn")).unwrap();
    // The edge of the board tells where its corner is on their sheet, in thousandths of a millimetre.
    let outline = dsn.split_once("(boundary").unwrap().1.split(')').next().unwrap();
    let boundary: Vec<f64> = outline.split_whitespace().filter_map(|w| w.parse().ok()).collect();
    let least = |k: usize| boundary[1..].iter().skip(k).step_by(2).fold(f64::INFINITY, |a, b| a.min(*b));
    let (left, bottom) = (least(0), least(1));
    let there = |p: (f64, f64)| format!("{} {}", ((left + 1000.0 * p.0) * 10.0).round(), ((bottom + 1000.0 * p.1) * 10.0).round());
    let answer = |name: &str, drawn: &str| -> Value {
        let (ses, routed) = (path(&format!("{name}.ses")), path(&format!("{name}.kicad_pcb")));
        let head = "(session b (base_design b) (routes (resolution um 10) (parser (string_quote \") (space_in_quoted_tokens on))";
        std::fs::write(&ses, format!("{head} (network_out {drawn})))")).unwrap();
        serde_json::from_str(&script("freeroute.py", &["answer", board.to_str().unwrap(), &ses, &routed]).unwrap()).unwrap()
    };
    let (from, to, name) = (there(a), there(b), &d.nets[net].name);
    let wire = format!("(net \"{name}\" (wire (path F.Cu 2500 {from} {to})) (via \"Via[0-1]_600:300_um\" {to}))");
    let (nothing, said) = (answer("nothing", ""), answer("wire", &wire));
    let length = (a.0 - b.0).hypot(a.1 - b.1);
    assert!((said["track_mm"].as_f64().unwrap() - length).abs() < 1e-3 && said["vias"] == 1, "{said}, not {length}");
    assert!(nothing["track_mm"] == 0.0 && nothing["vias"] == 0, "{nothing}");
    let found = kicad(&["nothing.kicad_pcb", "wire.kicad_pcb"].map(|n| dir.join(n)), &dir);
    assert_eq!(found[1].0 + 1, found[0].0, "one connection less is open: {found:?}");
}

/// Two parts of which one lies on the other: a choice for whoever solders the board, and no
/// problem that has a solution.
fn stacked(d: &Design, placements: &[Placement]) -> Option<(PartId, PartId)> {
    let yard = |p: PartId| place::rect(placements.iter().find(|x| x.part == p).unwrap(), &d.footprint(p).courtyard).bounds();
    place::clashes(d, placements).into_iter().filter(|c| matches!(c.2, place::Clash::Floor | place::Clash::Through)).find_map(
        |(a, b, _)| {
            let (x, y) = (yard(a), yard(b?));
            let over = |k: fn((f64, f64)) -> f64| (k(x.max).min(k(y.max)) - k(x.min).max(k(y.min))).max(0.0);
            let size = |r: &nihilo_geom::Rect| (r.max.0 - r.min.0) * (r.max.1 - r.min.1);
            (over(|p| p.0) * over(|p| p.1) > 0.3 * size(&x).min(size(&y))).then_some((a, b?))
        },
    )
}

/// What a board of others is like, if it is of use here: neither too small nor too large,
/// and with a placement that our rules allow, or nearly.
fn described(v: &Value) -> Option<String> {
    let f = foreign(v).ok()?;
    let d = &f.design;
    let parts = d.real_parts().count();
    let covered = 100.0 * devices::covered(d) / (d.board.width_mm * d.board.height_mm);
    let clashes = place::clashes(d, &f.placements).len();
    // What stays where the designer put it has to fit there.
    let given: Vec<Placement> = (0..d.parts.len()).filter_map(|p| place::fixed(d, p)).collect();
    if !(30..=450).contains(&parts)
        || covered > 85.0
        || clashes * 15 > parts
        || f.drawn.0 == 0.0
        || stacked(d, &f.placements).is_some()
        || !place::clashes(d, &given).is_empty()
    {
        return None;
    }
    let below = f.placements.iter().filter(|p| p.face == Face::Bottom).count();
    let pads = d.real_parts().map(|(p, _)| d.footprint(p).pads.len()).sum::<usize>();
    let fixed = (0..d.parts.len()).filter(|p| place::fixed(d, *p).is_some()).count();
    let (b, (track_mm, vias)) = (&d.board, f.drawn);
    Some(format!(
        "{} layers, {parts} parts, {pads} pads, {:.0} x {:.0} mm, covered {covered:.0} %, below {below}, fixed {fixed}, \
         clashes {clashes}, track {track_mm:.0} mm, vias {vias}",
        f.layers, b.width_mm, b.height_mm,
    ))
}

/// Looks through a whole collection for boards that are of use: one line for each file in
/// the directory `SURVEY`, which `bench/read.py` wrote.
#[test]
#[ignore = "a tool to choose boards with"]
fn survey() {
    let Some(dir) = std::env::var_os("SURVEY") else { return };
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    side_by_side(&files, 4, |f| {
        let text = std::fs::read_to_string(f).unwrap();
        let board = text.lines().find_map(|l| serde_json::from_str::<Value>(l).ok());
        if let Some(line) = board.and_then(|v| described(&v)) {
            println!("{}: {line}", f.file_stem().unwrap().to_str().unwrap());
        }
    });
}
