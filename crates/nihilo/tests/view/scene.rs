//! Devices with everything the stages would report about them, made up by small
//! generators: plain data that hangs together, so that the page can be held
//! against it before and after the real stages exist.

use nihilo::view::Scene;
use nihilo_geom::exact::{Area, circle, polygon, rounded_rect, subtract};
use nihilo_geom::font;
use nihilo_geom::place::{self, Footing};
use nihilo_ir::*;
use nihilo_lang::{Project, compile};
use nihilo_mech::{Enclosure, Screws, Solid};
use std::path::Path;

pub struct Show {
    pub design: Design,
    pub layout: Option<Layout>,
    pub enclosure: Option<Enclosure>,
    pub runs: Vec<SimReport>,
    pub physics: Option<PhysicsReport>,
    pub cost: Option<CostReport>,
    pub attacks: Option<RedteamReport>,
    pub plan: Option<TestPlan>,
    pub coverage: Option<Coverage>,
    pub found: Diags,
    pub package: bool,
}

impl Show {
    pub fn scene(&self) -> Scene<'_> {
        Scene {
            design: &self.design,
            layout: self.layout.as_ref(),
            rows: false,
            enclosure: self.enclosure.as_ref(),
            around: Box::leak(Box::default()),
            unseen: &[],
            size_mm: None,
            plugged: None,
            runs: &self.runs,
            physics: self.physics.as_ref(),
            cost: self.cost.as_ref(),
            attacks: self.attacks.as_ref(),
            plan: self.plan.as_ref(),
            coverage: self.coverage.as_ref(),
            found: &self.found,
            package: self.package,
        }
    }

    /// Everything there is to show about a design.
    pub fn whole(design: Design) -> Show {
        let layout = layout(&design);
        let enclosure = design.enclosure.is_some().then(|| case(&design, &layout));
        let runs = design.scenarios.iter().map(|s| run(&design, s)).collect();
        let (physics, cost) = (physics(&design, &layout), cost(&design));
        let (plan, coverage) = plan(&design, &layout);
        let found = Diags(vec![
            Diag::warning("C024", "`dled` shines at 1.2 mA; its data sheet starts at 2 mA").help("make rled smaller").about("dled"),
        ]);
        Show {
            layout: Some(layout),
            enclosure,
            runs,
            physics: Some(physics),
            cost: Some(cost),
            attacks: Some(attacks(&design)),
            plan: Some(plan),
            coverage: Some(coverage),
            found,
            package: true,
            design,
        }
    }

    /// Only what the source says.
    pub fn bare(design: Design) -> Show {
        Show {
            design,
            layout: None,
            enclosure: None,
            runs: Vec::new(),
            physics: None,
            cost: None,
            attacks: None,
            plan: None,
            coverage: None,
            found: Diags::default(),
            package: false,
        }
    }
}

pub fn sentinel() -> Design {
    let c = compile(&Project::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/sentinel")).unwrap());
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

pub fn device(name: &str, source: &str) -> Design {
    let mut p = Project::detached();
    p.manifest.device.name = name.into();
    p.overlay.insert("hw/main.nhl".into(), source.into());
    let c = compile(&p);
    c.design.unwrap_or_else(|| panic!("{}\n{source}", c.diags.render(&c.sources)))
}

// ---------------------------------------------------------------------------

/// Whatever the source fixes in its place, everything else where there is room,
/// large parts first; straight lines instead of a router.
pub fn layout(d: &Design) -> Layout {
    let mut placed: Vec<Footing> = Vec::new();
    let mut rest: Vec<PartId> = Vec::new();
    for (id, p) in d.real_parts() {
        let edge = p.hints.iter().find_map(|h| if let PlacementHint::Edge { side, at_mm: None } = h { Some(*side) } else { None });
        match place::fixed(d, id).or_else(|| edge.map(|side| place::at_edge(d, id, side, d.board.width_mm / 2.0))) {
            Some(at) => placed.push(Footing::new(d, &at)),
            None => rest.push(id),
        }
    }
    let area = |id: PartId| d.footprint(id).courtyard.width() * d.footprint(id).courtyard.height();
    rest.sort_by(|a, b| area(*b).total_cmp(&area(*a)).then(a.cmp(b)));
    for part in rest {
        let layer = place::face(d, part);
        let steps = |mm: f64| (0..=(mm / 0.5) as usize).map(|i| i as f64 * 0.5);
        let free = steps(d.board.height_mm)
            .flat_map(|y_mm| steps(d.board.width_mm).map(move |x_mm| (x_mm, y_mm)))
            .flat_map(|(x_mm, y_mm)| [0.0, 90.0].map(|rot_deg| Placement { part, x_mm, y_mm, rot_deg, face: layer }))
            .map(|p| Footing::new(d, &p))
            .find(|f| f.clash_with_board(d).is_none() && placed.iter().all(|o| f.clash(o).is_none()));
        placed.push(free.unwrap_or_else(|| panic!("no room for {}", d.parts[part].path)));
    }
    let mut placements: Vec<Placement> = placed.iter().map(|f| f.at).collect();
    placements.sort_by_key(|p| p.part);
    let mut l = Layout { placements, ..Layout::default() };
    l.tracks = tracks(d, &l);
    l.texts = (l.placements.iter())
        .filter(|p| d.def(p.part).class != PartClass::TestPoint)
        .map(|p| {
            let c = d.footprint(p.part).courtyard;
            let at = p.apply(((c.x0 + c.x1) / 2.0, c.y1 + 0.8));
            SilkText { text: d.parts[p.part].refdes.clone(), face: p.face, x_mm: at.0, y_mm: at.1, rot_deg: 0.0 }
        })
        .filter(|t| t.x_mm > 2.0 && t.y_mm > 2.0 && t.x_mm < d.board.width_mm - 2.0 && t.y_mm < d.board.height_mm - 2.0)
        .collect();
    l
}

fn tracks(d: &Design, l: &Layout) -> Vec<Track> {
    let mut ends: Vec<Vec<(f64, f64)>> = vec![Vec::new(); d.nets.len()];
    for p in &l.placements {
        for pad in &d.footprint(p.part).pads {
            if let Some(net) = d.pad_net(p.part, pad) {
                ends[net].push(p.apply((pad.x, pad.y)));
            }
        }
    }
    let mut out = Vec::new();
    for (net, mut left) in ends.into_iter().enumerate() {
        let Some(mut at) = left.pop() else { continue };
        let layer = if net == d.ground { Face::Bottom } else { Face::Top };
        while !left.is_empty() {
            let far = |p: &(f64, f64)| (p.0 - at.0).hypot(p.1 - at.1);
            let next = (0..left.len()).min_by(|a, b| far(&left[*a]).total_cmp(&far(&left[*b]))).unwrap();
            let to = left.swap_remove(next);
            let bend = (to.0, at.1);
            for (from, to) in [(at, bend), (bend, to)] {
                out.push(Track { net, layer: Copper(layer as u8), width_mm: 0.25, from, to });
            }
            at = to;
        }
    }
    out
}

/// A box in two halves with holes for what must be reached.
pub fn case(d: &Design, l: &Layout) -> Enclosure {
    let (b, e) = (&d.board, d.enclosure.clone().unwrap_or_default());
    let (bottom, inside) = (-b.thickness_mm - e.below_mm, d.stack().above_mm + e.above_mm);
    let top = inside + e.wall_mm;
    let rect = |by: f64, corner: f64| rounded_rect((-by, -by), (b.width_mm + by, b.height_mm + by), corner);
    let (outer, inner) = (rect(e.gap_mm + e.wall_mm, e.corner_mm), rect(e.gap_mm, (e.corner_mm - e.wall_mm).max(0.5)));
    let wall = subtract(std::slice::from_ref(&outer), &[inner]);
    let at_holes = |r: f64| -> Vec<Area> { b.holes.iter().map(|h| circle((h.x_mm, h.y_mm), r)).collect() };
    let thread = b.holes.first().map_or(2.5, |h| h.thread_mm);

    let mut base = Solid::new("base", &e.color);
    base.add(bottom - e.wall_mm, bottom, std::slice::from_ref(&outer));
    base.add(bottom, 0.0, &wall);
    base.add(bottom, -b.thickness_mm, &at_holes(1.1 * thread));
    base.cut(bottom - e.wall_mm, -b.thickness_mm, &at_holes(0.55 * thread));
    base.cut(bottom - e.wall_mm, bottom - e.wall_mm + 1.4, &at_holes(1.05 * thread));

    let mut lid = Solid::new("lid", &e.color);
    lid.add(0.0, inside, &wall);
    lid.add(inside, top, &[outer]);
    lid.add(0.0, inside, &at_holes(1.1 * thread));
    lid.cut(0.0, inside - 0.5, &at_holes(0.42 * thread));

    let mut plungers = Vec::new();
    for p in l.placements.iter().filter(|p| p.face == Face::Top) {
        for o in &d.body(p.part).openings {
            let c = p.apply((o.at_mm.0, o.at_mm.1));
            let turned = p.rot_deg.rem_euclid(180.0) == 90.0;
            let (w, h) = if turned { (o.size_mm.1, o.size_mm.0) } else { o.size_mm };
            let hole = |w: f64, h: f64| rounded_rect((c.0 - w / 2.0, c.1 - h / 2.0), (c.0 + w / 2.0, c.1 + h / 2.0), 0.3);
            match o.kind {
                OpeningKind::Plug => {
                    let half = o.size_mm.0 / 2.0;
                    let reach = e.gap_mm + e.wall_mm + 6.0;
                    let area = if turned {
                        (c.0 - reach, c.1 - half, c.0 + reach, c.1 + half)
                    } else {
                        (c.0 - half, c.1 - reach, c.0 + half, c.1 + reach)
                    };
                    let area = [polygon(&[(area.0, area.1), (area.2, area.1), (area.2, area.3), (area.0, area.3)])];
                    let (low, high) = (o.at_mm.2 - o.size_mm.1 / 2.0, o.at_mm.2 + o.size_mm.1 / 2.0);
                    base.cut(low.max(bottom), 0.0, &area);
                    lid.cut(0.0, high.min(inside - 0.4), &area);
                }
                OpeningKind::Window => lid.cut(0.0, top, &[hole(w, h)]),
                OpeningKind::Button => {
                    lid.cut(0.0, top, &[circle(c, w / 2.0)]);
                    let mut s = Solid::new(&format!("button-{}", d.parts[p.part].refdes), "#d8dade");
                    s.add(o.at_mm.2 + 0.2, top + 1.0, &[circle(c, w / 2.0 - 0.2)]);
                    s.add(inside - 1.2, inside - 0.2, &[circle(c, w / 2.0 + 0.8)]);
                    plungers.push(s);
                }
                OpeningKind::Light | OpeningKind::Shaft => lid.cut(0.0, top, &[circle(c, w / 2.0)]),
                OpeningKind::Vent => (-1..=1).for_each(|i| {
                    let y = c.1 + 2.0 * f64::from(i);
                    lid.cut(0.0, top, &[rounded_rect((c.0 - w / 2.0, y - 0.4), (c.0 + w / 2.0, y + 0.4), 0.4)]);
                }),
                OpeningKind::Sound => {
                    let ring = (0..6)
                        .map(|i| f64::from(i) * std::f64::consts::FRAC_PI_3)
                        .map(|a| (c.0 + 0.35 * w * a.cos(), c.1 + 0.35 * w * a.sin()));
                    for at in ring.chain([c]) {
                        lid.cut(0.0, top, &[circle(at, 0.6)]);
                    }
                }
            }
        }
    }
    let screws = Screws { count: b.holes.len() as u32, thread_mm: thread, length_mm: 10.0 };
    Enclosure { base, lid, plungers, screws, doors: Vec::new(), door_screws: None, stand: None, notes: Default::default() }
}

// ---------------------------------------------------------------------------

type Points = Vec<(f64, f64)>;

/// A line between two levels, with edges that take their time.
struct Line {
    points: Points,
    level: f64,
    rise: f64,
    fall: f64,
}

impl Line {
    fn new(level: f64, rise: f64, fall: f64) -> Line {
        Line { points: vec![(0.0, level)], level, rise, fall }
    }

    fn go(&mut self, t: f64, to: f64) {
        if to == self.level {
            return;
        }
        let (from, up) = (self.level, to > self.level);
        self.points.push((t, from));
        // A charge that runs through a resistor when it rises, a driver when it
        // falls.
        let shape: &[(f64, f64)] =
            if up { &[(0.3, 0.45), (0.7, 0.75), (1.2, 0.91), (2.0, 0.98), (3.0, 1.0)] } else { &[(0.5, 0.5), (1.0, 1.0)] };
        let time = if up { self.rise } else { self.fall };
        self.points.extend(shape.iter().map(|(x, y)| (t + x * time, from + (to - from) * y)));
        self.level = to;
    }

    fn done(mut self, end: f64) -> Points {
        self.points.push((end, self.level));
        self.points
    }
}

/// Characters on a serial line, 8N1.
fn send(line: &mut Line, text: &[u8], baud: f64, start: f64, high: f64) {
    for (k, c) in text.iter().enumerate() {
        let t = start + 10.0 * k as f64 / baud;
        line.go(t, 0.0);
        (0..8).for_each(|i| line.go(t + f64::from(i + 1) / baud, if c >> i & 1 == 1 { high } else { 0.0 }));
        line.go(t + 9.0 / baud, high);
    }
}

/// Bytes on an I2C bus at 400 kHz.
fn transfer(scl: &mut Line, sda: &mut Line, bytes: &[u8], start: f64, high: f64) {
    let bit = 2.5e-6;
    let mut t = start;
    sda.go(t, 0.0);
    t += bit / 2.0;
    scl.go(t, 0.0);
    for b in bytes {
        for i in (0..9).rev() {
            // The ninth bit is the answer of the other side.
            let one = i > 0 && b >> (i - 1) & 1 == 1;
            sda.go(t + 0.2 * bit, if one { high } else { 0.0 });
            scl.go(t + 0.5 * bit, high);
            scl.go(t + bit, 0.0);
            t += bit;
        }
    }
    sda.go(t + 0.2 * bit, 0.0);
    scl.go(t + 0.5 * bit, high);
    sda.go(t + bit, high);
}

/// What the firmware draws: letters of the board's own font.
pub fn screen(lines: &[(&str, f64, f64)], width: u32, height: u32) -> Vec<u8> {
    let mut out = vec![0u8; (width * height) as usize];
    for (text, y, size) in lines {
        for stroke in font::strokes(text) {
            for w in stroke.windows(2) {
                for k in 0..=40 {
                    let at = |a: f64, b: f64| a + (b - a) * f64::from(k) / 40.0;
                    let (px, py) = (f64::from(width) / 2.0 + at(w[0].0, w[1].0) * size, y - at(w[0].1, w[1].1) * size);
                    for (dx, dy) in [(0, 0), (1, 0)] {
                        let (px, py) = (px as i64 + dx, py as i64 + dy);
                        if (0..i64::from(width)).contains(&px) && (0..i64::from(height)).contains(&py) {
                            out[(py * i64::from(width) + px) as usize] = 255;
                        }
                    }
                }
            }
        }
    }
    out
}

fn celsius(sc: &Scenario, t: f64) -> f64 {
    let mut set = sc.steps.iter().filter(|s| s.at <= t).filter_map(|s| match &s.action {
        Action::Set { stimulus, value, .. } if stimulus == "temperature" => Some(*value),
        _ => None,
    });
    set.next_back().unwrap_or(sc.ambient_c)
}

/// What one scenario might look like. Promises are kept, except those whose text
/// contains `FAIL`.
pub fn run(d: &Design, sc: &Scenario) -> SimReport {
    let nodes: Vec<NodeReport> = (0..sc.nodes).map(|i| node(d, sc, i)).collect();
    let checks = |e: &Expect| {
        let passed = !e.text.contains("FAIL");
        let (measured, at) = match &e.check {
            Expectation::Received { by, .. } if !passed => (format!("only at {:.2}s", by * 0.1), Some(*by)),
            Expectation::Received { by, .. } => (format!("at {:.2}s", by * 0.6), Some(by * 0.6)),
            Expectation::NotReceived { .. } => ("not received".to_string(), None),
            Expectation::Stays { .. } => ("always there".to_string(), None),
            Expectation::Blinks { to, .. } => ("3".to_string(), Some(*to)),
            Expectation::Fault { by, .. } => (format!("reported at {:.2}s", by * 0.6), Some(by * 0.6)),
            Expectation::Volts { range, to, .. } => {
                (format!("{:.2}V..{:.2}V", range.min.max(-9.0) + 0.08, range.min.max(-9.0) + 0.11), Some(*to))
            }
            Expectation::Amps { to, .. } => ("12.1mA".to_string(), Some(*to)),
            Expectation::Busy { to, .. } => ("1.4ms".to_string(), Some(*to)),
            Expectation::Temperature { to, .. } => ("41.2C".to_string(), Some(*to)),
            Expectation::Frequency { range, to, .. } => (if range.min > 0.0 { "2.7kHz".into() } else { "0Hz".to_string() }, Some(*to)),
            Expectation::Pulses { to, .. } => ("3".to_string(), Some(*to)),
            Expectation::Lit { by: Some(by), .. } => (format!("611 pixels at {:.2}s", by * 0.4), Some(by * 0.4)),
            Expectation::Lit { .. } | Expectation::LitThroughout { .. } => ("611 pixels".to_string(), None),
            Expectation::Shows { by: Some(by), .. } => (format!("no point differs at {:.2}s", by * 0.4), Some(by * 0.4)),
            Expectation::Shows { .. } | Expectation::ShowsThroughout { .. } => ("no point differs".to_string(), None),
            Expectation::Color { range, by: Some(by), .. } => (format!("{} at {:.2}s", range.max, by * 0.4), Some(by * 0.4)),
            Expectation::Color { range, .. } | Expectation::ColorThroughout { range, .. } => (range.to_string(), None),
        };
        CheckResult { text: e.text.clone(), node: e.node.unwrap_or(0), passed, measured, at, span: None }
    };
    let checks: Vec<CheckResult> = sc.expects.iter().map(checks).collect();
    let passed = checks.iter().all(|c| c.passed);
    SimReport { scenario: sc.name.clone(), fidelity: Fidelity::Exact, passed, seconds: sc.duration, host_seconds: 0.1234, checks, nodes }
}

fn thinks(d: &Design) -> bool {
    d.mcus().next().is_some()
}

fn node(d: &Design, sc: &Scenario, index: usize) -> NodeReport {
    let end = sc.duration;
    let high = 3.3;
    let mut out = NodeReport {
        parts: vec![PartStress::default(); d.parts.len()],
        nets: vec![NetStress::default(); d.nets.len()],
        supply: SupplyUse { avg_amps: 0.018_43 + 0.002 * sc.duration, peak_amps: 0.0871, joules: 0.0921 * end, ..SupplyUse::default() },
        firmware: d
            .mcus()
            .map(|chip| FirmwareUse {
                watched: true,
                bites: 0,
                bitten: Default::default(),
                restless: Default::default(),
                chip,
                busy: 0.183,
                instructions: 21_000_000,
                flash_bytes: 9_416,
                flash_total: 16_384,
                ram_bytes: 1_376,
                ram_total: 2_048,
                stack_bytes: 212,
            })
            .collect(),
        ..NodeReport::default()
    };
    let mut wave = |net: Option<NetId>, points: Points| {
        if let Some(net) = net {
            out.waves.push(Wave::new(net, points));
        }
    };
    // The supply comes, and goes where the scenario pulls the plug.
    let mut vbus = vec![(0.0, 0.0), (0.0004, 4.9), (0.001, 5.02), (0.0015, 5.0)];
    let mut v33 = vec![(0.0, 0.0), (0.0006, 0.3), (0.0022, 3.1), (0.0028, 3.31), (0.0035, 3.3)];
    let mut dead: Vec<(f64, f64)> = Vec::new();
    for s in &sc.steps {
        if let Action::Pulse { stimulus, value, hold, .. } = &s.action
            && stimulus == "volts"
        {
            let (a, b) = (s.at, s.at + hold);
            vbus.extend([(a, 5.0), (a + 0.012, 1.6), (a + 0.09, *value), (b, *value), (b + 0.0006, 5.0)]);
            v33.extend([(a + 0.002, 3.3), (a + 0.014, 1.5), (a + 0.12, 0.05), (b, 0.02), (b + 0.002, 3.1), (b + 0.003, 3.3)]);
            dead.push((a, b));
        }
    }
    let alive = |t: f64| !dead.iter().any(|(a, b)| t > *a && t < *b);
    // The display draws a little more once a second.
    let started = |t: f64| t > 0.02 && alive(t);
    let beats: Vec<f64> = (0..(end * 2.0) as usize).map(|i| 0.12 + 0.5 * i as f64).filter(|t| started(*t)).collect();
    for t in &beats {
        v33.extend([(*t, 3.3), (t + 0.0001, 3.284), (t + 0.02, 3.286), (t + 0.021, 3.3)]);
    }
    v33.sort_by(|a, b| a.0.total_cmp(&b.0));
    vbus.push((end, 5.0));
    v33.push((end, 3.3));
    wave(d.net_by_name("VBUS"), vbus);
    wave(d.net_by_name("V3V3"), v33);

    let hot = |t: f64| celsius(sc, t) > 40.0;
    let muted =
        sc.steps.iter().filter(|s| matches!(&s.action, Action::Pulse { stimulus, .. } if stimulus == "pressed")).map(|s| s.at).next();
    let mut said: Vec<(f64, String)> = Vec::new();
    let hello = |t: f64| (t, format!("{} {}\r\n", d.name, d.version));
    said.push(hello(0.052));
    said.extend(dead.iter().map(|(_, b)| hello(b + 0.052)));
    for t in &beats {
        said.push((t + 0.05, format!("T={:.1} H=45.0 V=5.00\r\n", celsius(sc, *t))));
        if hot(*t) && muted.is_none_or(|m| *t < m) {
            said.push((t + 0.06, "ALARM\r\n".into()));
        }
    }
    said.extend(muted.map(|m| (m + 0.021, "MUTED\r\n".to_string())));
    said.sort_by(|a, b| a.0.total_cmp(&b.0));

    let terminal = (0..d.parts.len()).find(|p| d.def(*p).name == "Terminal");
    if let Some(term) = terminal {
        let baud = d.parts[term].params["baud"].value;
        let mut line = Line::new(high, 0.15e-6, 0.05e-6);
        for (t, text) in &said {
            send(&mut line, text.as_bytes(), baud, *t, high);
        }
        let points = line.done(end);
        wave(d.parts[term].pins[d.def(term).pin("RX").unwrap()], points.clone());
        wave(d.net_by_name("SERIAL_TX"), points);
        let text: String = said.iter().map(|s| s.1.as_str()).collect();
        out.consoles.insert(d.parts[term].path.clone(), text);
        let complete = |(t, text): &(f64, String)| t + 10.0 * text.len() as f64 / baud;
        out.lines.insert(d.parts[term].path.clone(), said.iter().map(complete).collect());
    }
    if let (Some(scl), Some(sda)) = (d.net_by_name("BUS_SCL"), d.net_by_name("BUS_SDA")) {
        let (mut c, mut a) = (Line::new(high, 0.22e-6, 0.03e-6), Line::new(high, 0.24e-6, 0.03e-6));
        for (k, t) in beats.iter().enumerate() {
            transfer(&mut c, &mut a, &[0x88, 0xfd], *t, high);
            transfer(&mut c, &mut a, &[0x89, 0x66, 0x66, 0x93, 0x5f, 0x1c, 0x2a], t + 0.009, high);
            let picture: Vec<u8> = (0..260usize).map(|i| (i * 37 + k * 11) as u8 & (i as u8 ^ 0x5a)).collect();
            transfer(&mut c, &mut a, &picture, t + 0.011, high);
        }
        out.waves.push(Wave::new(scl, c.done(end)));
        out.waves.push(Wave::new(sda, a.done(end)));
    }
    let mut wave = |net: Option<NetId>, points: Points| out.waves.extend(net.map(|net| Wave::new(net, points)));
    let mut tone = Line::new(0.0, 0.05e-6, 0.05e-6);
    if let Some(from) = beats.iter().find(|t| hot(**t)) {
        let to = muted.unwrap_or(end);
        let period = 1.0 / 2700.0;
        let mut t = from + 0.06;
        while t < to {
            // Half a second on, half a second off.
            if (((t - from) * 2.0) as usize).is_multiple_of(2) {
                tone.go(t, high);
                tone.go(t + period / 2.0, 0.0);
            }
            t += period;
        }
    }
    wave(d.net_by_name("TONE"), tone.done(end));
    let mut light = Line::new(0.0, 0.05e-6, 0.05e-6);
    for t in &beats {
        light.go(t + 0.05, high);
        light.go(t + 0.15, 0.0);
    }
    let points = light.done(end);
    let lamp = (0..d.parts.len()).find(|p| d.def(*p).class == PartClass::Led && d.def(*p).pin("A").is_some());
    let lit: Points = points.iter().map(|(t, v)| (*t, v * 2.72 / high)).collect();
    wave(lamp.and_then(|p| d.net_of(p, "A")), lit);
    wave(d.net_by_name("STATUS"), points);

    if let Some(part) = (0..d.parts.len()).find(|p| d.def(*p).class == PartClass::Display) {
        let mut frame = |at: f64, pixels: Vec<u8>| {
            out.frames.push(Frame { part, at, width: 128, height: 64, channels: 1, pixels: base64::encode(&pixels) });
        };
        frame(0.0, vec![0; 128 * 64]);
        for t in &beats {
            let c = format!("{:.1} °C", celsius(sc, *t));
            let state = if !hot(*t) {
                "45 % RH"
            } else if muted.is_some_and(|m| *t > m) {
                "MUTED"
            } else {
                "TOO HOT"
            };
            frame(t + 0.06, screen(&[(&c, 22.0, 22.0), (state, 50.0, 12.0)], 128, 64));
        }
        for (a, _) in &dead {
            frame(a + 0.02, vec![0; 128 * 64]);
        }
        out.frames.sort_by(|a, b| a.at.total_cmp(&b.at));
    }
    if index == 0 {
        out.log.push(LogLine { at: 0.003, part: "mcu".into(), text: "started".into(), fault: false });
    }
    let supply = d.net_by_name("V3V3").unwrap_or(d.ground);
    out.nets[supply].settled_at = Some(0.0028);
    out
}

// ---------------------------------------------------------------------------

/// Warm spots around the parts that make heat.
pub fn physics(d: &Design, l: &Layout) -> PhysicsReport {
    let cell_mm = 1.0;
    let (columns, rows) = ((d.board.width_mm / cell_mm).ceil() as usize, (d.board.height_mm / cell_mm).ceil() as usize);
    let watts = |part: PartId| match d.def(part).class {
        PartClass::Regulator => 0.0372,
        PartClass::Mcu => 0.0171,
        PartClass::Display => 0.0264,
        PartClass::Diode | PartClass::Led => 0.0031,
        PartClass::Resistor => 0.000_4,
        _ => 0.0,
    };
    let inside = d.limits.ambient_c.max + 4.6;
    let spots: Vec<(f64, f64, f64)> = l.placements.iter().map(|p| (p.x_mm, p.y_mm, watts(p.part))).collect();
    let at = |x: f64, y: f64| -> f64 {
        inside + spots.iter().map(|(sx, sy, w)| w * 240.0 / (1.0 + ((x - sx).powi(2) + (y - sy).powi(2)) / 60.0)).sum::<f64>()
    };
    let board_c = (0..rows * columns).map(|i| at((i % columns) as f64 + 0.5, (i / columns) as f64 + 0.5) as f32).collect();
    let warmth = |p: &Placement| {
        let ratings = &d.def(p.part).ratings;
        let board_c = at(p.x_mm, p.y_mm);
        let limit_c = ratings.junction_c.or(ratings.ambient_c).map(|r| r.max);
        PartHeat { part: p.part, watts: watts(p.part), board_c, junction_c: board_c + watts(p.part) * 90.0, limit_c, without_own_c: None }
    };
    let thermal = ThermalReport {
        air: 0.0,
        ambient_c: d.limits.ambient_c.max,
        inside_c: inside,
        copper_watts: 0.0,
        sinks: Vec::new(),
        cell_mm,
        columns,
        rows,
        board_c,
        parts: l.placements.iter().map(warmth).collect(),
        imbalance: 0.000_2,
    };
    let pin = |net: NetId| d.nets[net].pins.iter().copied().find(|r| !d.def(r.part).is_virtual());
    let rails = (0..d.nets.len()).filter(|n| d.nets[*n].is_supply()).filter_map(|net| {
        let (at, worst_volts) = (pin(net)?, 0.0021 + 0.0004 * net as f64);
        Some(RailDrop {
            net,
            amps: 0.0184,
            worst_volts,
            at,
            tightest: Some((at, worst_volts)),
            amps_per_mm: 0.046,
            dense_amps: 0.0184,
            dense_at: None,
            second_per_mm: 0.0,
            second_amps: 0.0,
            second_at: None,
            via: None,
            second_via: None,
            solved_kelvin: None,
            second_solved_kelvin: None,
            paths: Paths::Fed,
        })
    });
    let signal = |name: &str| d.net_by_name(name);
    let edge = |net, rise, fall, limit, high, low| EdgeReport {
        net,
        rise_seconds: rise,
        fall_seconds: fall,
        limit_seconds: limit,
        high_margin_volts: Some(high),
        low_margin_volts: Some(low),
        swings: 0,
    };
    let edges = [
        signal("SERIAL_TX").map(|n| edge(n, 12e-9, 11e-9, None, 1.29, 0.79)),
        signal("BUS_SDA").map(|n| edge(n, 187e-9, 9.4e-9, Some(300e-9), 0.66, 0.51)),
        signal("BUS_SCL").map(|n| edge(n, 171e-9, 9.1e-9, Some(300e-9), 0.655, 0.52)),
        // No run was long enough to see it fall.
        signal("BUTTON").map(|n| edge(n, 350e-9, 0.0, None, 1.57, 0.764)),
    ];
    let emission = |n: NetId, hertz, level| EmissionReport {
        net: n,
        hertz,
        dbuv_per_m: level,
        limit_dbuv_per_m: if hertz < 230e6 { 40.0 } else { 47.0 },
    };
    let emissions = [
        signal("BUS_SCL").map(|n| emission(n, 48.4e6, 17.3)),
        signal("SERIAL_TX").map(|n| emission(n, 31.2e6, 21.9)),
        signal("STATUS").map(|n| emission(n, 126e6, -27.4)),
        signal("TONE").map(|n| emission(n, 264e6, 28.4)),
        signal("SERIAL_RX").map(|n| emission(n, 37.7e6, -13.9)),
        signal("VSENSE").map(|n| emission(n, 229e6, 19.7)),
        signal("BUS_SDA").map(|n| emission(n, 54.5e6, 26.9)),
        signal("BUTTON").map(|n| emission(n, 126e6, -34.1)),
        signal("VBUS").map(|n| emission(n, 30e6, -120.0)),
    ];
    PhysicsReport {
        winds: Vec::new(),
        calms: Vec::new(),
        thermal: Some(thermal),
        lasting: None,
        endurance: None,
        ten_minutes: None,
        seldom: Vec::new(),
        rails: rails.collect(),
        said_of_ground: None,
        shunts: Vec::new(),
        stated: Vec::new(),
        from_nowhere: Vec::new(),
        hot_loops: Vec::new(),
        spacings: Vec::new(),
        contacts: Vec::new(),
        edges: edges.into_iter().flatten().collect(),
        emissions: emissions.into_iter().flatten().collect(),
    }
}

pub fn cost(d: &Design) -> CostReport {
    let quantity = d.limits.quantity;
    let lines = d.bom(quantity);
    let parts_usd = lines.iter().filter_map(|l| l.usd).sum::<f64>() / f64::from(quantity.max(1));
    let item = |what: &str, usd: f64, basis: &str| CostItem { what: what.into(), usd, basis: basis.into(), basis_zh: String::new() };
    let boards = item("bare boards", 0.4168, "100 boards of 50 x 38 mm: 8.00 engineering, 14.17 area; prices of 2026-12-23");
    let extras = vec![
        CostItem { basis_zh: "100 块 50 x 38 mm 的板：工程费 8.00，板费 14.17；2026-12-23 的价格".into(), ..boards },
        item("set-up and stencil", 0.3377, "Standard service, 25.56 + 8.21; prices of 2026-12-23"),
        item("feeders", 0.2142, "14 part numbers at 1.53; prices of 2026-12-23"),
        item("surface joints", 0.4800, "131 joints on 100 boards at 0.0016; prices of 2026-12-23"),
        item("joints by hand", 0.2325, "12 joints on 100 boards at 0.0164, and 3.58 once: J2, U3; prices of 2026-12-23"),
        item("printed plastic", 0.3520, "14.2 cm3 of PLA, printed solid: 18 g a device at 19.99 per kg; prices of 2026-12-23"),
        item("screws", 0.0480, "4 x M2.5 x 10 a device, 400 pieces at 0.012; prices of 2026-11-02"),
        item("x-ray pictures", 0.0033, "one kind of part whose joints nobody can see; prices of 2026-12-23"),
    ];
    let total_usd = parts_usd + extras.iter().map(|x| x.usd).sum::<f64>();
    CostReport { quantity, lines, parts_usd, extras, total_usd, judged: None, as_of: Some("2026-12-23".into()) }
}

pub fn attacks(d: &Design) -> RedteamReport {
    let mut attacks = Vec::new();
    let mut add = |category: &str, name: String, verdict, tolerated, findings: Vec<Diag>| {
        let reproduce = format!("nihilo redteam '{name}'");
        attacks.push(AttackResult {
            name,
            category: category.into(),
            verdict,
            tolerated,
            judged_by: None,
            also_in: Vec::new(),
            words: Vec::new(),
            findings,
            at: 0.0,
            reproduce,
            waves: Vec::new(),
        });
    };
    use Verdict::*;
    add("supply", "supply reversed on VBUS".into(), Recovered, Recovered, vec![]);
    for hz in [100, 1_000, 10_000, 100_000] {
        add("supply", format!("supply ripple 200mV at {hz}Hz on VBUS"), Unharmed, Unharmed, vec![]);
    }
    for (i, net) in d.nets.iter().enumerate().filter(|(_, n)| n.name.starts_with("link") || n.name == "VBUS") {
        for volts in ["+8kV", "-8kV"] {
            let hit = Diag::warning("R002", format!("{}: 1.4 A through the protection of mcu.PD5 for 80 ns", net.name))
                .help("nothing to do: below its rating");
            let bad = i % 2 == 0;
            add(
                "esd",
                format!("esd {volts} on {}", net.name),
                if bad { Recovered } else { Unharmed },
                Recovered,
                if bad { vec![hit] } else { vec![] },
            );
        }
    }
    for c in [-10, 50] {
        add("temperature", format!("temperature {c}C"), Unharmed, Unharmed, vec![]);
    }
    for i in 0..24 {
        add("power-loss", format!("power-loss at {}ms", 12 + 37 * i), if i % 5 == 0 { Recovered } else { Unharmed }, Recovered, vec![]);
    }
    for net in ["BUS_SDA", "BUS_SCL"] {
        let note = Diag::note("R003", format!("{net} was held low for 100 ms; the firmware reset the bus after 25 ms"));
        add("bus", format!("bus stuck low on {net}"), Recovered, Recovered, vec![note]);
    }
    // Whether it stood the second one nobody can tell.
    add("stimulus", "stimulus env.temperature at -40C".into(), Unharmed, Recovered, vec![]);
    add("stimulus", "stimulus env.slowness at 1ms".into(), Unknown, Unknown, vec![]);
    RedteamReport {
        attacks,
        seconds: 91.0,
        host_seconds: 3.21,
        judged_by: None,
        judged_seconds: 0.0,
        passed_over: Vec::new(),
        after_power_up: Vec::new(),
        at_work: Vec::new(),
        nothing_of: Vec::new(),
    }
}

pub fn plan(d: &Design, l: &Layout) -> (TestPlan, Coverage) {
    let net = |name: &str| d.net_by_name(name).unwrap_or(d.ground);
    let point = |p: &Placement| {
        Some(Probe {
            name: String::new(),
            net: d.pad_net(p.part, d.footprint(p.part).pads.first()?)?,
            at_mm: (p.x_mm, p.y_mm),
            from_below: true,
        })
    };
    let mut probes: Vec<Probe> = l.placements.iter().filter(|p| d.def(p.part).class == PartClass::TestPoint).filter_map(point).collect();
    for (i, p) in probes.iter_mut().enumerate() {
        p.name = format!("P{}", i + 1);
    }
    let step = |name: &str, action| TestStep { name: name.into(), action };
    let expect = |text: String, within_seconds| TestAction::Expect { text, within_seconds, numbers: vec![], never: vec![] };
    let volts = |n: &NetId| d.nets[*n].volts.unwrap_or(0.0);
    let plug = (0..d.nets.len()).max_by(|a, b| volts(a).total_cmp(&volts(b))).unwrap_or(d.ground);
    let button = (0..d.parts.len()).find(|p| d.def(*p).class == PartClass::Switch);
    let mut steps = vec![
        step(
            "no short",
            TestAction::MeasureOhms { from: plug, to: d.ground, min: 400.0, max: f64::INFINITY, after_seconds: 2.0, held: None },
        ),
        step("supply", TestAction::Power { net: plug, volts: 5.0, limit_amps: 0.15 }),
        step("regulator", TestAction::MeasureVolts { net: net("V3V3"), min: 3.2, max: 3.4 }),
        step("current", TestAction::MeasureSupplyAmps { min: 0.004, max: 0.04 }),
    ];
    if thinks(d) {
        steps.extend([
            step(
                "firmware",
                TestAction::Flash { net: net("mcu.PD1"), clock: None, image: format!("{}.bin", d.name), sha256: "00".repeat(32) },
            ),
            step("greeting", expect(format!("{} {}", d.name, d.version), 2.0)),
            step("sensor", expect("T=".into(), 1.5)),
        ]);
    }
    if let Some(part) = button {
        let press = Action::Pulse { part, stimulus: "pressed".into(), value: 1.0, hold: 0.1 };
        steps.push(step(
            "button",
            TestAction::Operator {
                prompt: "Press the button. Does the display change?".into(),
                prompt_zh: "按一下按键。屏幕有变化吗？".into(),
                acts: vec![(0.5, press)],
                sees: vec![],
                fitted: vec![],
                seconds: 5.0,
            },
        ));
    }
    let mut faults = Vec::new();
    for (i, (part, _)) in d.real_parts().filter(|(id, _)| d.def(*id).class != PartClass::TestPoint).enumerate() {
        let class = d.def(part).class;
        let found = (class != PartClass::Capacitor).then_some(i % steps.len());
        faults.push((Fault::Missing { part }, found));
        if class == PartClass::Diode || class == PartClass::Led {
            faults.push((Fault::Reversed { part }, Some(2)));
        }
        for pin in 0..d.def(part).pins.len() {
            faults.push((
                Fault::Open { pin: PinRef { part, pin } },
                if class == PartClass::Capacitor { None } else { Some(pin % steps.len()) },
            ));
        }
        if d.def(part).pins.len() > 4 {
            faults.push((Fault::Bridge { a: PinRef { part, pin: 0 }, b: PinRef { part, pin: 1 } }, Some(0)));
        }
    }
    let serial = d.net_by_name("SERIAL_TX").zip(d.net_by_name("SERIAL_RX")).map(|(tx, rx)| SerialPort {
        tx,
        rx: Some(rx),
        baud: 115_200,
        pair: false,
        hex: false,
        can: None,
    });
    (TestPlan { probes, serial, steps, ..TestPlan::default() }, Coverage { faults, ..Coverage::default() })
}
