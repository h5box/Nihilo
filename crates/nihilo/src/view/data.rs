//! What the page knows: everything it shows comes from here, and every number
//! that is not in a report as such is worked out here, not in the page.

use super::Scene;
use super::pack::Numbers;
use super::runs::Promise;
use nihilo_ir::*;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct Data<'a> {
    pub device: Device<'a>,
    pub verdict: Decision,
    pub facts: Facts,
    pub found: Vec<Finding<'a>>,
    pub parts: Vec<PartText<'a>>,
    pub nets: Vec<NetText<'a>>,
    pub runs: Vec<RunText<'a>>,
    /// Situations of the design of which no run tells.
    pub unplayed: Vec<&'a str>,
    pub heat: Option<Heat>,
    pub rails: Vec<Rail<'a>>,
    /// Those with the least reserve first.
    pub edges: Vec<&'a EdgeReport>,
    /// Those nearest to their limit first.
    pub emissions: Vec<&'a EmissionReport>,
    pub attacks: Vec<Kind<'a>>,
    pub cost: Option<Cost<'a>>,
    pub test: Option<Test<'a>>,
    pub gaps: Vec<Gap<'a>>,
}

/// How a run came out.
#[derive(Serialize)]
pub struct RunText<'a> {
    pub name: &'a str,
    pub seconds: f64,
    pub passed: bool,
    pub promises: Vec<Promise<'a>>,
}

#[derive(Serialize)]
pub struct Device<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub brief: &'a str,
    pub nihilo: &'static str,
    pub quantity: u32,
    /// The page belongs to a package that can be ordered; otherwise it is a draft.
    pub package: bool,
}

#[derive(Serialize)]
pub struct Decision {
    /// Nothing is missing and nothing is wrong.
    pub ready: bool,
    /// Nothing is wrong, and nothing is missing but the test of finished boards.
    pub board_ready: bool,
    /// Stages without a result, in the order in which they run.
    pub missing: Vec<&'static str>,
    /// Limits and promises that are not kept.
    pub broken: Vec<&'static str>,
    pub errors: usize,
    pub warnings: usize,
}

#[derive(Serialize)]
pub struct Finding<'a> {
    pub code: &'a str,
    pub severity: Severity,
    pub message: &'a str,
    pub help: Option<&'a str>,
    /// `hw/main.nhl:34`
    pub place: Option<String>,
}

impl<'a> Finding<'a> {
    pub fn of(d: &'a Diag) -> Finding<'a> {
        let place = d.span.as_ref().map(|s| format!("{}:{}", s.file, s.line));
        Finding { code: &d.code, severity: d.severity, message: &d.message, help: d.help.as_deref(), place }
    }
}

// ---------------------------------------------------------------------------
// Key figures

#[derive(Default, Serialize)]
pub struct Facts {
    pub cost: Option<CostFact>,
    pub size: SizeFact,
    pub supply: Option<SupplyFact>,
    pub hottest: Option<HeatFact>,
    /// The part closest to its own limit, unless that is the hottest one.
    pub tightest: Option<HeatFact>,
    pub promises: Option<Share>,
    pub attacks: Option<Stood>,
    pub test: Option<Share>,
}

#[derive(Serialize)]
pub struct CostFact {
    pub each_usd: f64,
    pub lot_usd: f64,
    pub quantity: u32,
    pub limit_usd: Option<f64>,
    /// Lines of the parts list whose price nobody knows; the sums lack them.
    pub unpriced: usize,
}

#[derive(Default, Serialize)]
pub struct SizeFact {
    pub mm: [f64; 3],
    pub limit_mm: Option<[f64; 3]>,
    /// Of the enclosure; otherwise of the board with its parts.
    pub enclosed: bool,
    /// Sockets of which nobody knows how far the plug stands out.
    pub plugs: Option<String>,
    /// With those plugs in of which it is known, and in which sockets.
    pub plugged_mm: Option<[f64; 3]>,
    pub plugged: Option<String>,
}

#[derive(Serialize)]
pub struct SupplyFact {
    /// In the hungriest scenario.
    pub avg_amps: f64,
    #[serde(skip)]
    pub second_amps: f64,
    pub peak_amps: f64,
    pub limit_amps: Option<f64>,
}

#[derive(Serialize)]
pub struct HeatFact {
    pub part: PartId,
    pub chip_c: f64,
    pub limit_c: Option<f64>,
    pub ambient_c: f64,
}

/// So many of all.
#[derive(Clone, Copy, Serialize)]
pub struct Share {
    pub good: usize,
    pub all: usize,
    /// Per cent.
    pub percent: f64,
}

impl Share {
    fn of(good: usize, all: usize) -> Share {
        Share { good, all, percent: 100.0 * good as f64 / all.max(1) as f64 }
    }
}

/// How the attacks ended: survived, not judged, or worse than is tolerated.
#[derive(Clone, Copy, Serialize)]
pub struct Stood {
    #[serde(flatten)]
    pub survived: Share,
    pub unjudged: usize,
    pub harmful: usize,
}

impl Stood {
    fn of<'a>(attacks: impl Iterator<Item = &'a AttackResult> + Clone) -> Stood {
        let count = |which: fn(&AttackResult) -> bool| attacks.clone().filter(|a| which(a)).count();
        Stood {
            survived: Share::of(count(AttackResult::survived), attacks.clone().count()),
            unjudged: count(|a| a.verdict == Verdict::Unknown),
            harmful: count(|a| a.verdict > a.tolerated),
        }
    }
}

fn facts(s: &Scene) -> Facts {
    let d = s.design;
    let nodes = || s.runs.iter().flat_map(|r| &r.nodes);
    let worst = |of: fn(&SupplyUse) -> f64| nodes().map(|n| of(&n.supply)).fold(0.0, f64::max);
    let supply = nodes().next().is_some().then(|| SupplyFact {
        avg_amps: worst(|u| u.avg_amps),
        second_amps: worst(|u| u.second_amps),
        peak_amps: worst(|u| u.peak_amps),
        limit_amps: d.limits.supply_amps,
    });
    let thermal = s.physics.and_then(|p| p.warmest());
    let hottest = thermal.and_then(|t| heat_fact(t, |h| h.junction_c));
    let over = |h: &PartHeat| h.limit_c.map_or(f64::NEG_INFINITY, |l| h.judged_c() - l);
    let tightest =
        (thermal.and_then(|t| heat_fact(t, over))).filter(|h| h.limit_c.is_some() && Some(h.part) != hottest.as_ref().map(|x| x.part));
    let checks = || s.runs.iter().flat_map(|r| &r.checks);
    let promises = (!s.runs.is_empty()).then(|| Share::of(checks().filter(|c| c.passed).count(), checks().count()));
    let attacks = s.attacks.map(|r| Stood::of(r.attacks.iter()));
    let test = s.coverage.map(|c| Share::of(c.faults.iter().filter(|f| f.1.is_some()).count(), c.faults.len()));
    Facts { cost: s.cost.map(|c| cost_fact(d, c)), size: size(d, s.size_mm, s.plugged), supply, hottest, tightest, promises, attacks, test }
}

/// The part of which `much` says most; the first of several.
fn heat_fact(t: &ThermalReport, much: impl Fn(&PartHeat) -> f64) -> Option<HeatFact> {
    let h = t.parts.iter().rev().max_by(|a, b| much(a).total_cmp(&much(b)))?;
    Some(HeatFact { part: h.part, chip_c: h.junction_c, limit_c: h.limit_c, ambient_c: t.ambient_c })
}

fn cost_fact(d: &Design, c: &CostReport) -> CostFact {
    CostFact {
        each_usd: c.total_usd,
        lot_usd: c.total_usd * f64::from(c.quantity),
        quantity: c.quantity,
        // It says nothing about another number of pieces.
        limit_usd: d.limits.cost_usd.filter(|_| d.limits.judged_pieces() == c.quantity),
        unpriced: c.lines.iter().filter(|l| l.usd.is_none()).count(),
    }
}

fn size(d: &Design, measured: Option<[f64; 3]>, plugged: Option<&([f64; 3], Vec<String>)>) -> SizeFact {
    let limit_mm = d.limits.size_mm.map(|(x, y, z)| [x, y, z]);
    let mm = measured.unwrap_or_else(|| d.size_mm().into());
    SizeFact {
        mm,
        limit_mm,
        enclosed: d.enclosure.is_some(),
        plugs: crate::report::plugs(d),
        plugged_mm: plugged.map(|p| p.0),
        plugged: plugged.map(|p| p.1.join(", ")),
    }
}

// ---------------------------------------------------------------------------
// Parts

#[derive(Serialize)]
pub struct PartText<'a> {
    pub path: &'a str,
    pub refdes: &'a str,
    #[serde(rename = "type")]
    pub ty: &'a str,
    pub about: &'a str,
    pub class: PartClass,
    pub value: Option<String>,
    pub maker: &'a str,
    pub mpn: &'a str,
    pub lcsc: Option<&'a str>,
    /// Exists only in the simulated world around the device.
    pub outside: bool,
    /// Bought and soldered by whoever orders.
    pub own: bool,
    /// Whoever orders has it already.
    pub owned: bool,
    pub below: bool,
    /// Price of one piece in this order, accessories included.
    pub usd: Option<f64>,
    pub heat: Option<Warmth>,
    /// Corners of its outline on the board, and how high it stands.
    pub outline: Option<[(f64, f64); 4]>,
}

#[derive(Clone, Copy, Serialize)]
pub struct Warmth {
    pub watts: f64,
    pub board_c: f64,
    pub chip_c: f64,
    pub limit_c: Option<f64>,
}

fn parts<'a>(s: &Scene<'a>) -> Vec<PartText<'a>> {
    let d = s.design;
    let warm: BTreeMap<PartId, Warmth> = (s.physics.and_then(|p| p.warmest()).iter())
        .flat_map(|t| &t.parts)
        .map(|h| (h.part, Warmth { watts: h.watts, board_c: h.board_c, chip_c: h.junction_c, limit_c: h.limit_c }))
        .collect();
    let lines = match s.cost {
        Some(c) => c.lines.clone(),
        None => d.bom(d.limits.quantity),
    };
    let own = own(d);
    let of = |(id, p): (PartId, &'a Part)| {
        let def = d.def(id);
        let outside = !def.on_board();
        PartText {
            path: &p.path,
            refdes: &p.refdes,
            ty: &def.name,
            about: &def.brief,
            class: def.class,
            value: p.value.map(|v| v.to_string()),
            maker: &p.source.maker,
            mpn: &p.source.mpn,
            lcsc: p.source.lcsc.as_deref(),
            outside,
            own: own.contains_key(&p.refdes),
            owned: p.source.owned,
            below: s.layout.and_then(|l| l.placement(id)).map_or(d.is_below(id), |p| p.face == Face::Bottom),
            usd: if outside { None } else { price(&lines, &p.refdes) },
            heat: warm.get(&id).copied(),
            outline: s.layout.and_then(|l| l.placement(id)).map(|p| outline(d, p)),
        }
    };
    d.parts.iter().enumerate().map(of).collect()
}

/// What whoever orders buys and solders, by designator, with the number of pieces.
/// The factory fits only what it knows by a number and of which somebody told how
/// it lies, and never what is bought along with a part.
fn own(d: &Design) -> BTreeMap<String, u32> {
    let mut out = BTreeMap::new();
    for (id, p) in d.delivered_parts().filter(|(id, _)| !d.is_bare(*id)) {
        out.extend((!d.fitted_by_factory(id)).then(|| (p.refdes.clone(), 1)));
        let along = d.def(id).accessories.iter().enumerate();
        out.extend(along.map(|(i, a)| (format!("{}-{}", p.refdes, i + 1), a.count)));
    }
    out
}

/// Of a part and of what is bought with it, `U3` and `U3-1`.
fn price(lines: &[BomLine], refdes: &str) -> Option<f64> {
    let own = |r: &String| r == refdes || r.strip_prefix(refdes).is_some_and(|rest| rest.starts_with('-'));
    let mut sum = None;
    for l in lines {
        let each = l.count as f64 / l.refdes.len().max(1) as f64;
        for _ in l.refdes.iter().filter(|r| own(r)) {
            sum = Some(sum.unwrap_or(0.0) + l.unit_usd? * each);
        }
    }
    sum
}

/// The body in plan, or the pads of a part without one.
fn outline(d: &Design, p: &Placement) -> [(f64, f64); 4] {
    let (b, fp) = (d.body(p.part), d.footprint(p.part));
    let r = if !d.is_flat(p.part) {
        let ((x, y, _), (w, h, _)) = (b.offset_mm, b.size_mm);
        RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 }
    } else {
        let far = |of: fn(&Pad) -> f64, pick: fn(f64, f64) -> f64, none: f64| fp.pads.iter().map(of).fold(none, pick);
        RectMm {
            x0: far(|p| p.x - p.w / 2.0, f64::min, 0.0),
            y0: far(|p| p.y - p.h / 2.0, f64::min, 0.0),
            x1: far(|p| p.x + p.w / 2.0, f64::max, 0.0),
            y1: far(|p| p.y + p.h / 2.0, f64::max, 0.0),
        }
    };
    [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)].map(|c| p.apply(c))
}

#[derive(Serialize)]
pub struct NetText<'a> {
    pub name: &'a str,
    pub kind: NetKind,
    pub volts: Option<f64>,
}

// ---------------------------------------------------------------------------
// Heat and copper

#[derive(Serialize)]
pub struct Heat {
    pub ambient_c: f64,
    /// Speed of the air along the board, m/s, where a scenario says that it moves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub air: Option<f64>,
    pub inside_c: f64,
    pub board_c: f64,
    pub limit_c: Option<f64>,
    pub columns: usize,
    pub rows: usize,
    pub cell_mm: f64,
    /// Coldest cell; the others lie so many steps above it, row 0 at the bottom.
    pub low_c: f64,
    pub step_c: f64,
    pub cells: String,
    /// Parts that make heat, hottest first.
    pub parts: Vec<PartId>,
}

/// Finer than anyone can tell a temperature.
const STEP_C: f64 = 0.05;

fn heat(s: &Scene) -> Option<Heat> {
    let t = s.physics?.warmest()?;
    let cells = || t.board_c.iter().map(|c| f64::from(*c));
    let (low, high) = cells().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), c| (a.min(c), b.max(c)));
    let (low, high) = if low.is_finite() { (low, high) } else { (t.inside_c, t.inside_c) };
    let mut steps = Numbers::default();
    cells().for_each(|c| steps.put(((c - low) / STEP_C).round() as u64));
    let mut parts: Vec<&PartHeat> = t.parts.iter().filter(|p| p.watts > 1e-6).collect();
    parts.sort_by(|a, b| b.junction_c.total_cmp(&a.junction_c).then(a.part.cmp(&b.part)));
    Some(Heat {
        ambient_c: t.ambient_c,
        air: (t.air > 0.0).then_some(t.air),
        inside_c: t.inside_c,
        board_c: high,
        limit_c: s.design.limits.board_c,
        columns: t.columns,
        rows: t.rows,
        cell_mm: t.cell_mm,
        low_c: low,
        step_c: STEP_C,
        cells: steps.text(),
        parts: parts.into_iter().map(|p| p.part).collect(),
    })
}

#[derive(Serialize)]
pub struct Rail<'a> {
    #[serde(flatten)]
    pub drop: &'a RailDrop,
    /// `mcu.VDD`
    pub pin: String,
    /// What every part on the net can do without.
    pub spare_volts: Option<f64>,
}

/// From the lowest voltage that the source of the net may have down to what the
/// most demanding supply pin on it needs.
fn spare_volts(d: &Design, net: NetId) -> Option<f64> {
    let least = |kind: PinKind| {
        let real = d.pins_on(net).filter(move |(r, p)| p.kind == kind && !d.def(r.part).is_virtual());
        real.filter_map(|(_, p)| Some(p.operating?.min))
    };
    let source = least(PinKind::PowerOut).reduce(f64::min).or(d.nets[net].volts)?;
    Some(source - least(PinKind::PowerIn).reduce(f64::max)?)
}

// ---------------------------------------------------------------------------
// Attacks

/// All attacks of one kind.
#[derive(Serialize)]
pub struct Kind<'a> {
    pub name: &'a str,
    pub worst: Verdict,
    /// None if some of the kind may end worse than others.
    pub tolerated: Option<Verdict>,
    pub stood: Stood,
    pub attacks: Vec<Attack<'a>>,
}

#[derive(Serialize)]
pub struct Attack<'a> {
    pub name: &'a str,
    pub verdict: Verdict,
    pub tolerated: Verdict,
    pub findings: Vec<Finding<'a>>,
    pub reproduce: &'a str,
}

/// In the order in which the kinds first appear; within a kind the worst first.
fn attacks(r: &RedteamReport) -> Vec<Kind<'_>> {
    let mut names: Vec<&str> = Vec::new();
    for a in &r.attacks {
        if !names.contains(&a.category.as_str()) {
            names.push(&a.category);
        }
    }
    let kind = |name| {
        let mut of: Vec<&AttackResult> = r.attacks.iter().filter(|a| a.category == name).collect();
        of.sort_by_key(|a| (a.verdict <= a.tolerated, std::cmp::Reverse(a.verdict)));
        Kind {
            name,
            worst: of.iter().map(|a| a.verdict).max().unwrap_or(Verdict::Unharmed),
            tolerated: of.first().map(|a| a.tolerated).filter(|t| of.iter().all(|a| a.tolerated == *t)),
            stood: Stood::of(of.iter().copied()),
            attacks: (of.iter())
                .map(|a| Attack {
                    name: &a.name,
                    verdict: a.verdict,
                    tolerated: a.tolerated,
                    findings: a.findings.iter().map(Finding::of).collect(),
                    reproduce: &a.reproduce,
                })
                .collect(),
        }
    };
    names.into_iter().map(kind).collect()
}

// ---------------------------------------------------------------------------
// Cost

#[derive(Serialize)]
pub struct Cost<'a> {
    #[serde(flatten)]
    pub fact: CostFact,
    /// Largest first; the parts are one of them.
    pub items: Vec<Item<'a>>,
    /// Dearest first.
    pub lines: Vec<Line<'a>>,
    pub as_of: Option<&'a str>,
}

#[derive(Serialize)]
pub struct Item<'a> {
    /// None: the parts.
    pub what: Option<&'a str>,
    pub usd: f64,
    pub percent: f64,
    pub basis: Option<&'a str>,
    pub basis_zh: Option<&'a str>,
}

#[derive(Serialize)]
pub struct Line<'a> {
    #[serde(flatten)]
    pub line: &'a BomLine,
    pub text: Option<String>,
    /// What the line adds to the price of one device.
    pub each_usd: Option<f64>,
    /// Those that whoever orders buys and solders.
    pub own: Vec<&'a str>,
}

fn cost<'a>(d: &Design, c: &'a CostReport) -> Cost<'a> {
    let percent = |usd: f64| 100.0 * usd / c.total_usd.max(f64::MIN_POSITIVE);
    // The page gives the day of the prices once; only another day stays at its item.
    let day = c.as_of.as_deref().unwrap_or_default();
    let dated = [format!("; prices of {day}"), format!("；{day} 的价格")];
    let bare = |text: &'a str| dated.iter().find_map(|d| text.strip_suffix(d)).unwrap_or(text);
    let item = |x: &'a CostItem| Item {
        what: Some(&x.what),
        usd: x.usd,
        percent: percent(x.usd),
        basis: Some(bare(&x.basis)),
        basis_zh: Some(bare(&x.basis_zh)).filter(|text| !text.is_empty()),
    };
    let mut items: Vec<Item> = c.extras.iter().map(item).collect();
    items.push(Item { what: None, usd: c.parts_usd, percent: percent(c.parts_usd), basis: None, basis_zh: None });
    items.sort_by(|a, b| b.usd.total_cmp(&a.usd));
    let each = |l: &BomLine| l.usd.map(|u| u / f64::from(c.quantity.max(1)));
    let own = own(d);
    let mine = |l: &'a BomLine| l.refdes.iter().map(String::as_str).filter(|r| own.contains_key(*r)).collect();
    let line = |l: &'a BomLine| Line { line: l, text: l.value.map(|v| v.to_string()), each_usd: each(l), own: mine(l) };
    let mut lines: Vec<Line> = c.lines.iter().map(line).collect();
    lines.sort_by(|a, b| b.each_usd.unwrap_or(f64::INFINITY).total_cmp(&a.each_usd.unwrap_or(f64::INFINITY)));
    Cost { fact: cost_fact(d, c), items, lines, as_of: c.as_of.as_deref() }
}

// ---------------------------------------------------------------------------
// Factory test

#[derive(Serialize)]
pub struct Test<'a> {
    pub contacts: usize,
    pub baud: Option<u32>,
    pub steps: Vec<Step<'a>>,
    pub faults: Vec<FaultKind>,
    pub missed: Vec<FaultText>,
}

#[derive(Serialize)]
pub struct Step<'a> {
    pub name: &'a str,
    #[serde(flatten)]
    pub action: &'a TestAction,
    /// Mistakes that show here first; None without a coverage report.
    pub finds: Option<usize>,
}

#[derive(Serialize)]
pub struct FaultKind {
    pub kind: &'static str,
    #[serde(flatten)]
    pub found: Share,
}

#[derive(Serialize)]
pub struct FaultText {
    pub kind: &'static str,
    /// `R1 (rled)` or `mcu.VDD`; the second one for solder between two pins.
    pub at: String,
    pub and: Option<String>,
    /// No instrument shows it.
    #[serde(skip_serializing_if = "is_not")]
    pub unseen: bool,
}

fn is_not(b: &bool) -> bool {
    !*b
}

fn fault(d: &Design, f: &Fault) -> FaultText {
    let part = |p: PartId| format!("{} ({})", d.parts[p].refdes, d.parts[p].path);
    let (kind, at, and) = match *f {
        Fault::Missing { part: p } => ("missing", part(p), None),
        Fault::Reversed { part: p } => ("reversed", part(p), None),
        Fault::Open { pin } => ("open", d.pin_path(pin), None),
        Fault::Bridge { a, b } => ("bridge", d.pin_path(a), Some(d.pin_path(b))),
    };
    FaultText { kind, at, and, unseen: false }
}

fn test<'a>(d: &Design, plan: &'a TestPlan, coverage: Option<&Coverage>) -> Test<'a> {
    let faults: &[(Fault, Option<usize>)] = coverage.map_or(&[], |c| &c.faults);
    let step = |(i, s): (usize, &'a TestStep)| Step {
        name: &s.name,
        action: &s.action,
        finds: coverage.map(|_| faults.iter().filter(|f| f.1 == Some(i)).count()),
    };
    let kinds = ["missing", "reversed", "open", "bridge"].into_iter().filter_map(|kind| {
        let of = || faults.iter().filter(|(f, _)| fault(d, f).kind == kind);
        (of().count() > 0).then(|| FaultKind { kind, found: Share::of(of().filter(|f| f.1.is_some()).count(), of().count()) })
    });
    let unseen = |i: usize| coverage.is_some_and(|c| c.unseen.contains(&i));
    Test {
        contacts: plan.probes.len(),
        baud: plan.serial.map(|s| s.baud),
        steps: plan.steps.iter().enumerate().map(step).collect(),
        faults: kinds.collect(),
        missed: (0..faults.len())
            .filter(|i| faults[*i].1.is_none())
            .map(|i| FaultText { unseen: unseen(i), ..fault(d, &faults[i].0) })
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Not verified

/// Something no computation here can promise. The page has the words.
#[derive(Serialize)]
#[serde(tag = "gap", rename_all = "snake_case")]
pub enum Gap<'a> {
    /// A stage without a result.
    Stage {
        stage: &'static str,
    },
    /// One that the board does not wait for: a package is written before it is done.
    Later {
        stage: &'static str,
    },
    /// Nothing of the kind exists yet, see docs/STATUS.md.
    First,
    /// Situations that no scenario describes.
    Situations {
        count: usize,
        /// It was mistreated as well.
        attacked: bool,
    },
    /// Parts are models made from their data sheets.
    Models,
    /// Angles for the assembler that nobody has seen right in its preview.
    Angles {
        count: usize,
    },
    Emissions,
    Heat,
    Prices {
        as_of: Option<&'a str>,
    },
    /// Pieces that whoever orders buys and puts on.
    Hand {
        count: u32,
    },
    /// Assembly mistakes that the factory test lets through.
    Mistakes {
        count: usize,
    },
    /// Assembly mistakes that nobody tried.
    Untried,
    /// Plated slots about which the factory's own pages disagree.
    Slots {
        count: usize,
    },
    /// Printed parts nobody has fitted together.
    Fit,
    /// Solids that belong to the device and stand nowhere.
    Unseen {
        names: String,
    },
    /// Solids that the picture shows with fewer triangles than they have.
    Coarse {
        names: String,
    },
    /// Sparks into anything but the contacts of sockets.
    Sparks,
    /// Ageing, water, falls.
    Wear,
    Approval,
}

/// Narrowest slot that all pages of the factory agree on.
const SURE_SLOT_MM: f64 = 0.65;

fn gaps<'a>(s: &Scene<'a>, missing: &[&'static str], test: Option<&Test>) -> Vec<Gap<'a>> {
    let d = s.design;
    let mut out: Vec<Gap> =
        missing.iter().map(|stage| if s.package { Gap::Later { stage } } else { Gap::Stage { stage } }).chain([Gap::First]).collect();
    if !s.runs.is_empty() {
        out.push(Gap::Situations { count: s.runs.len(), attacked: s.attacks.is_some() });
    }
    out.push(Gap::Models);
    let own = own(d);
    let unseen = d.real_parts().filter(|(id, p)| {
        let guessed = p.source.cpl.is_none_or(|c| c.proof <= CplProof::Compared);
        guessed && d.has_direction(*id) && !own.contains_key(&p.refdes) && d.def(*id).class != PartClass::TestPoint
    });
    match unseen.count() {
        0 => {}
        count => out.push(Gap::Angles { count }),
    }
    let slots = d.real_parts().flat_map(|(id, _)| &d.footprint(id).pads).filter(|p| {
        let slot = p.drill.filter(|(w, h)| p.kind == PadKind::Tht && w != h);
        slot.is_some_and(|(w, h)| w.min(h) < SURE_SLOT_MM)
    });
    match slots.count() {
        0 => {}
        count => out.push(Gap::Slots { count }),
    }
    match own.values().sum() {
        0 => {}
        count => out.push(Gap::Hand { count }),
    }
    match test.map_or(0, |t| t.missed.len()) {
        0 => {}
        count => out.push(Gap::Mistakes { count }),
    }
    if test.is_some_and(|t| !t.faults.is_empty()) {
        out.push(Gap::Untried);
    }
    if let Some(p) = s.physics {
        out.extend(p.thermal.is_some().then_some(Gap::Heat));
        out.push(Gap::Emissions);
    }
    if !s.unseen.is_empty() {
        out.push(Gap::Unseen { names: s.unseen.join(", ") });
    }
    let coarse: Vec<&str> = s.around.solids.iter().filter_map(|a| a.coarse.as_deref()).collect();
    if !coarse.is_empty() {
        out.push(Gap::Coarse { names: coarse.join(", ") });
    }
    out.push(Gap::Sparks);
    if d.enclosure.is_some() {
        out.push(Gap::Fit);
    }
    out.extend([Gap::Wear, Gap::Approval]);
    out.push(Gap::Prices { as_of: s.cost.and_then(|c| c.as_of.as_deref()) });
    out
}

// ---------------------------------------------------------------------------

/// Stages for which no board has to wait.
pub const OF_THE_TEST: [&str; 2] = ["plan", "coverage"];

/// Stages that should have a result and have none.
pub fn missing(s: &Scene) -> Vec<&'static str> {
    let d = s.design;
    let no_heat = s.physics.is_none_or(|p| p.thermal.is_none());
    let all = [
        ("runs", s.runs.is_empty()),
        ("situations", !s.runs.is_empty() && !unplayed(s).is_empty()),
        ("layout", s.layout.is_none() || s.rows),
        ("enclosure", s.enclosure.is_none() && d.enclosure.is_some()),
        ("physics", no_heat),
        ("cost", s.cost.is_none()),
        ("attacks", s.attacks.is_none()),
        ("plan", s.plan.is_none()),
        ("coverage", s.coverage.is_none()),
    ];
    all.into_iter().filter(|x| x.1).map(|x| x.0).collect()
}

fn unplayed<'a>(s: &Scene<'a>) -> Vec<&'a str> {
    let all = s.design.stories().map(|x| x.name.as_str());
    all.filter(|name| s.runs.iter().all(|r| r.scenario != *name)).collect()
}

/// Volts between a line and what its receivers could misread; nothing is left of
/// one that is too slow.
fn reserve(e: &EdgeReport) -> f64 {
    let slow = e.limit_seconds.is_some_and(|l| e.rise_seconds.max(e.fall_seconds) > l);
    if slow { f64::NEG_INFINITY } else { e.high_margin_volts.min(e.low_margin_volts) }
}

/// What has least left up to its limit comes first.
fn least_first<T>(all: &[T], left: fn(&T) -> f64) -> Vec<&T> {
    let mut out: Vec<&T> = all.iter().collect();
    out.sort_by(|a, b| left(a).total_cmp(&left(b)));
    out
}

/// Limits and promises that are not kept, as far as anybody knows.
fn broken(f: &Facts, heat: Option<&Heat>) -> Vec<&'static str> {
    let over = |value: f64, limit: Option<f64>| limit.is_some_and(|l| value > l);
    let short = |s: Option<Share>| s.is_some_and(|s| s.good < s.all);
    let all = [
        ("promises", short(f.promises)),
        ("attacks", f.attacks.is_some_and(|a| a.harmful > 0)),
        ("cost", f.cost.as_ref().is_some_and(|c| over(c.each_usd, c.limit_usd))),
        ("size", f.size.limit_mm.is_some_and(|l| (0..3).any(|k| f.size.mm[k] > l[k] + 1e-9))),
        ("supply", f.supply.as_ref().is_some_and(|s| over(s.avg_amps.max(s.second_amps), s.limit_amps))),
        ("heat", [&f.hottest, &f.tightest].into_iter().flatten().any(|h| over(h.chip_c, h.limit_c))),
        ("board", heat.is_some_and(|h| over(h.board_c, h.limit_c))),
    ];
    all.into_iter().filter(|x| x.1).map(|x| x.0).collect()
}

pub fn told<'a>(s: &Scene<'a>) -> Data<'a> {
    let d = s.design;
    let missing = missing(s);
    let (facts, heat) = (facts(s), heat(s));
    let broken = broken(&facts, heat.as_ref());
    let errors = s.found.count(Severity::Error);
    let sound = s.package && errors == 0 && broken.is_empty();
    let mut found: Vec<Finding> = s.found.0.iter().filter(|x| x.severity > Severity::Note).map(Finding::of).collect();
    found.sort_by_key(|x| std::cmp::Reverse(x.severity));
    let test = s.plan.map(|p| test(d, p, s.coverage));
    let run = |r: &'a SimReport| RunText {
        name: &r.scenario,
        seconds: r.seconds,
        passed: r.passed,
        promises: r.checks.iter().map(Promise::of).collect(),
    };
    let rail = |r: &'a RailDrop| Rail { drop: r, pin: d.pin_path(r.at), spare_volts: spare_volts(d, r.net) };
    Data {
        device: Device {
            name: &d.name,
            version: &d.version,
            brief: &d.brief,
            nihilo: env!("CARGO_PKG_VERSION"),
            quantity: d.limits.quantity,
            package: s.package,
        },
        verdict: Decision {
            ready: sound && missing.is_empty(),
            board_ready: sound && missing.iter().all(|m| OF_THE_TEST.contains(m)),
            errors,
            warnings: s.found.count(Severity::Warning),
            broken,
            missing: missing.clone(),
        },
        facts,
        found,
        parts: parts(s),
        nets: d.nets.iter().map(|n| NetText { name: &n.name, kind: n.kind, volts: n.volts }).collect(),
        runs: s.runs.iter().map(run).collect(),
        unplayed: unplayed(s),
        heat,
        rails: s.physics.iter().flat_map(|p| &p.rails).map(rail).collect(),
        edges: s.physics.map(|p| least_first(&p.edges, reserve)).unwrap_or_default(),
        emissions: s.physics.map(|p| least_first(&p.emissions, |e| e.limit_dbuv_per_m - e.dbuv_per_m)).unwrap_or_default(),
        attacks: s.attacks.map(attacks).unwrap_or_default(),
        cost: s.cost.map(|c| cost(d, c)),
        gaps: gaps(s, &missing, test.as_ref()),
        test,
    }
}
