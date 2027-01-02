//! What runs say about a device: promises it did not keep, faults its parts
//! report, and loads no datasheet allows.

use crate::circuit::{DIODE_VOLTS, IN_SERIES, ends_itself, fed_at, is_clamped, way_to_coil};
use crate::quiet::{Chip, DEAD_VOLTS, IDLE_AMPS, NOTHING_AMPS, OFF_AMPS, chips, sources};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// What a pin's protection may carry for good where the datasheet is silent.
const CLAMP_AMPS: f64 = 5e-3;
/// A signal feeds a part from there on. Less is what a few kiloohms in series let through, which somebody has
/// put there for that.
const FEEDS_AMPS: f64 = 1e-3;
/// And that long. A supply that comes a little later than the signals of others is no news, nor is what a
/// capacitor at a button holds.
const FEEDS_SECONDS: f64 = 0.1;
/// From there on the protection carries more than nothing: a supply that hangs on a signal lies so far below it. The
/// diodes of the simulation have 0.65 V.
const PASSES_VOLTS: f64 = 0.5;
/// By so much a signal is above the supply when the upper protection conducts, and not the lower one.
const CONDUCTS_VOLTS: f64 = 0.2;
/// Whoever complains about a voltage where none should be is told of such ways from there on.
const LEAKS_AMPS: f64 = 1e-4;
/// Solvers and models are not exact to the last digit; ratings are not either.
const SLACK: f64 = 1.001;
/// By so much more than it is set to a chip lets flow that ends the current of a coil itself, for the coil goes on while it is
/// blind and switches off: 24 V at 10 mH for 3 us are 7 mA of 2 A. The makers let it be set to all that the pin bears. An estimate.
const ENDS_LATE: f64 = 1.01;
/// Less than this the wrong way round is what a pulse of current makes in the resistance of a capacitor that is empty.
const TURNED_VOLTS: f64 = 0.1;

/// Something was driven beyond what its datasheet allows.
#[derive(Clone, Debug, PartialEq)]
pub struct Overload {
    pub part: PartId,
    /// Path of the pin or part.
    pub subject: String,
    /// `voltage`, `current`, `heat`..; with the subject it names the rule.
    pub what: &'static str,
    pub value: f64,
    pub limit: f64,
    pub unit: Unit,
}

impl Overload {
    pub fn message(&self) -> String {
        let (value, limit) = (format_si(self.value, self.unit), format_si(self.limit, self.unit));
        format!("{}: {} of {value}, the limit is {limit}", self.subject, self.what)
    }

    fn excess(&self) -> f64 {
        // No voltage at all is a limit too.
        self.value.abs() / self.limit.abs().max(1e-3)
    }
}

/// What a diode turns into heat at its junction alone, if it carries `amps` on average, and at least that: `I ln(I / Is)` curves
/// upwards, so a current that changes makes more. A fifth is left out for a chip that is up to 90 K warmer than 25 C.
pub fn junction_watts(d: &Design, part: PartId, amps: f64) -> f64 {
    const LEFT: f64 = 0.8;
    const THERMAL_VOLTS: f64 = 0.02569;
    let volts = |e: &Element| Some(e.params.get("n")? * THERMAL_VOLTS * (amps / e.params.get("is")?).ln_1p_());
    let mut diodes = d.parts[part].elements.iter().filter(|e| e.kind == ElementKind::Diode);
    match (diodes.next(), diodes.next()) {
        (Some(e), None) if amps > 0.0 => LEFT * amps * volts(e).unwrap_or(0.0),
        _ => 0.0,
    }
}

/// What an [`Overload`] calls the current that a converter gives.
pub const INTO_COIL: &str = "average current into its coil";
/// What an [`Overload`] calls the current of a capacitor.
pub const RIPPLE: &str = "effective current";

/// Root of the mean square of the current through a capacitor, from the heat that it makes in its series resistance. That is what
/// its maker limits, for it is what warms it; the mean of the magnitude is a tenth less for a sine and much less for short pulses.
/// What fills or empties the capacitor once does not go on and does not count. None without a resistance.
fn ripple(d: &Design, part: PartId, n: &NodeReport) -> Option<f64> {
    let ohms = ripple_ohms(d, part)?;
    let s = &n.parts[part];
    Some((s.lasting_watts.unwrap_or(s.avg_watts) / ohms).sqrt())
}

/// The series resistance of a capacitor, if it is known.
pub(crate) fn ripple_ohms(d: &Design, part: PartId) -> Option<f64> {
    let e = d.parts[part].elements.first().filter(|e| e.kind == ElementKind::Capacitor && d.def(part).class == PartClass::Capacitor)?;
    e.params.get("esr").copied().filter(|ohms| *ohms > 0.0)
}

/// Nets that lead from one side of a bridge to the other: the output of a chip with a bridge inside, behind the resistor that
/// measures its current as well, and where two transistors meet, one above the other. What stands there changes with each
/// period, and the source writes down the most that it has.
fn alternating(d: &Design) -> BTreeSet<NetId> {
    let mut out = BTreeSet::new();
    // By net: whether a transistor above it and one below it end there.
    let mut ends: BTreeMap<NetId, [bool; 2]> = BTreeMap::new();
    for part in &d.parts {
        let net = |n: &Node| if let Node::Pin(pin) = n { part.pins[*pin] } else { None };
        for e in &part.elements {
            match e.kind {
                ElementKind::Bridge => {
                    let through = part.elements.iter().filter(|x| x.kind == ElementKind::Resistor && x.nodes.contains(&e.nodes[1]));
                    out.extend(through.flat_map(|x| &x.nodes).chain([&e.nodes[1]]).filter_map(net));
                }
                // Drain, gate, source: the lower one of a pair has its drain there, the upper one its source or, of the other
                // polarity, its drain.
                ElementKind::Nmos => {
                    net(&e.nodes[0]).into_iter().for_each(|n| ends.entry(n).or_default()[0] = true);
                    net(&e.nodes[2]).into_iter().for_each(|n| ends.entry(n).or_default()[1] = true);
                }
                ElementKind::Pmos => net(&e.nodes[0]).into_iter().for_each(|n| ends.entry(n).or_default()[1] = true),
                _ => {}
            }
        }
    }
    out.extend(ends.into_iter().filter(|(_, both)| *both == [true, true]).map(|(net, _)| net));
    out
}

/// The mean current of the coil behind the element `way` of a converter. Where its diode stands outside of it that flows on
/// through the diode, and in `exact` only a part of it comes this way. 0 where the coil is inside: then all of it does.
fn of_coil(d: &Design, n: &NodeReport, converter: PartId, way: usize) -> f64 {
    let p = &d.parts[converter];
    let nets = p.elements[way].nodes.iter().filter_map(|n| if let Node::Pin(pin) = n { p.pins[*pin] } else { None });
    let nets: BTreeSet<NetId> = nets.collect();
    let is_coil = |p: &Part| {
        p.pins.iter().flatten().any(|net| nets.contains(net)) && p.elements.first().is_some_and(|e| e.kind == ElementKind::Inductor)
    };
    let coils = d.parts.iter().zip(&n.parts).filter(|(p, _)| is_coil(p));
    coils.map(|(_, s)| s.avg_amps.max(s.second_amps)).fold(0.0, f64::max)
}

/// Whether a rectifier bears a peak above its rating because it is short enough. Its rating is that of half a
/// sine wave of 8.3 ms. From 10 ms down to 0.1 ms makers state `I2t = I2√t x √t` ("I2√t for fusing", e.g. Vishay 93545):
/// the shorter it is the less heat it takes, for less gets away from the junction, but the more current. Of what is
/// shorter still nobody states more, so the peak of 0.1 ms is the highest of all.
///
/// A diode drops at least `rs x I`, so its heat divided by `rs` is no less than the integral of the square of its
/// current. That with the peak says how long the pulse was at most.
fn bears_surge(d: &Design, part: PartId, s: &PartStress) -> bool {
    const SHORTEST: f64 = 1e-4;
    let r = &d.def(part).ratings;
    let (Some(rated), Some(seconds)) = (r.peak_amps, r.surge_seconds) else { return false };
    let diodes = d.parts[part].elements.iter().filter(|e| e.kind == ElementKind::Diode);
    let Some(ohms) = diodes.filter_map(|e| e.params.get("rs").copied()).reduce(f64::min).filter(|r| *r > 0.0) else { return false };
    let highest = rated * (seconds / SHORTEST).max(1.0).powf_(0.25);
    // Of half a sine wave the mean square is half the square of its peak.
    let rated_squares = rated * rated * seconds / 2.0;
    s.burst_joules > 0.0 && s.peak_amps <= highest && s.peak_amps.powi_(2) * s.burst_joules / ohms <= rated * rated * rated_squares
}

/// What a transistor gets rid of for good on the hottest day, W, as its package has it. `None` for everything else: a chip with a transistor in it
/// switches off by itself, or says so.
pub(crate) fn lasting_watts(d: &Design, part: PartId) -> Option<f64> {
    use ElementKind::{Nmos, Npn, Pmos, Pnp};
    let (def, r) = (d.def(part), &d.def(part).ratings);
    let conducts = d.parts[part].elements.iter().any(|e| matches!(e.kind, Nmos | Pmos | Npn | Pnp));
    if def.is_virtual() || def.class != PartClass::Transistor || !conducts {
        return None;
    }
    let by_chip = r.theta_ja.zip(r.junction_c).map(|(theta, junction)| (junction.max - d.limits.ambient_c.max).max(0.0) / theta);
    r.watts.into_iter().chain(by_chip).reduce(f64::min).filter(|w| *w > 0.0)
}

/// Transistors that turned so much into heat at once that only the diagram "safe operating area" of their datasheet says whether they bear
/// it. No package has it, and what nobody has judged must not look as if it had been.
fn hot_at_once(d: &Design, runs: &[SimReport], out: &mut Diags) {
    /// The worst heat is that of so long at most, s.
    const WINDOW: f64 = 20e-3;
    /// So many times what goes away in that time for good.
    const FAR_MORE: f64 = 10.0;
    let mut worst: BTreeMap<PartId, (f64, f64, &SimReport)> = BTreeMap::new();
    for (r, n) in runs.iter().flat_map(|r| r.nodes.iter().map(move |n| (r, n))) {
        for (part, s) in n.parts.iter().enumerate().filter(|(_, s)| s.burst_joules > 0.0) {
            if worst.get(&part).is_none_or(|(most, ..)| s.burst_joules > *most) {
                worst.insert(part, (s.burst_joules, s.peak_volts, r));
            }
        }
    }
    for (part, (joules, volts, r)) in worst {
        let Some(watts) = lasting_watts(d, part).filter(|w| joules > FAR_MORE * w * WINDOW) else { continue };
        let [heat, across, lasts] = [(joules, Unit::Joule), (volts, Unit::Volt), (watts, Unit::Watt)].map(|(v, u)| format_si(v, u));
        let path = &d.parts[part].path;
        out.push(
            Diag::note(
                "S051",
                format!(
                    "{path} turns {heat} into heat within 20 ms in `{}`, with up to {across} across it, and gets rid of {lasts} for good; \
                     nobody has judged whether it bears so much at once",
                    r.scenario
                ),
            )
            .at_opt(d.parts[part].origin.as_ref())
            .about(path.clone())
            .help(format!(
                "look for these volts and for the time that it takes in the diagram \"safe operating area\" of its datasheet; `nihilo sim {} \
                 --wave` with the nets at both its ends shows how long. A faster gate, a smaller capacitor behind it, a limit of the \
                 current or a larger transistor helps",
                r.scenario
            ))
            .data(serde_json::json!({ "joules": joules, "volts": volts, "watts": watts, "scenario": r.scenario })),
        );
    }
}

/// How many volts `minus` was above `plus` at some moment for certain. That is all there was where one of them stood still,
/// as ground does; where both moved it can have been more.
fn turned_volts(n: &NodeReport, plus: Option<NetId>, minus: Option<NetId>) -> f64 {
    let (Some(plus), Some(minus)) = (plus.and_then(|i| n.nets.get(i)), minus.and_then(|i| n.nets.get(i))) else { return 0.0 };
    (minus.min_volts - plus.min_volts).max(minus.max_volts - plus.max_volts)
}

/// How warm a chip gets at least on the hottest day: with the resistance to the air of its datasheet, and beside it the heat
/// sinks of the board, as if it lay in the middle of each. Where it lies only the board knows.
fn coolest(d: &Design, r: &Ratings, theta: f64, watts: f64) -> f64 {
    let below = r.theta_jb.unwrap_or(0.0);
    let away: f64 = d.board.heatsinks.iter().map(|s| 1.0 / (below + s.least_through(&d.board.holes) + s.to_air)).sum();
    d.limits.ambient_c.max + watts / (1.0 / theta + away)
}

/// The most heat of a part, `watts`, by whether it made it in still air or while the air went along the board. Still air that
/// comes to an end lasts for some seconds, and only the board knows what these do to it: of the last stretch counts what goes on.
fn in_airs(n: &NodeReport, id: PartId, watts: f64) -> (f64, f64) {
    let Some(last) = n.airs.last() else { return (watts, 0.0) };
    let still = if last.speed > 0.0 { 0.0 } else { last.end.watts[id] };
    let windy = n.airs.iter().filter(|a| a.speed > 0.0).map(|a| a.parts[id].avg_watts.max(a.parts[id].second_watts));
    (still, windy.fold(0.0, f64::max))
}

/// Everything beyond a rating in one device, protection of pins included. What
/// lasts only as long as a spark is judged elsewhere.
pub fn overloads(d: &Design, n: &NodeReport) -> Vec<Overload> {
    let mut out = Vec::new();
    for s in &n.pins {
        let pin = &d.def(s.pin.part).pins[s.pin.pin];
        let mut above = |what, value: f64, limit: Option<f64>, unit| {
            if let Some(limit) = limit.filter(|l| value > l * SLACK) {
                out.push(Overload { part: s.pin.part, subject: d.pin_path(s.pin), what, value, limit, unit });
            }
        };
        // What such a chip lets flow at its limit is a little more than that, for the coil goes on while it switches off.
        let bears = |max: &f64| ends_itself(d, s.pin) && s.max_volts <= max * ENDS_LATE;
        above("voltage", s.max_volts, pin.absolute.map(|r| r.max).filter(|max| !bears(max)), Unit::Volt);
        // A diode ends what lies closer to the supply, and there its current decides.
        let floating = pin.absolute_over_supply.filter(|v| *v > DIODE_VOLTS);
        above("voltage above its supply", s.over_supply_volts, floating, Unit::Volt);
        above("driven current", s.drive_amps, pin.max_amps, Unit::Ampere);
        above("current through the protection", s.clamp_sustained_amps, Some(pin.clamp_max_amps.unwrap_or(CLAMP_AMPS)), Unit::Ampere);
        // Below its minimum a protected pin conducts, and the current decides. So does the output of a gate driver, a `passive`
        // pin of which the circuit knows no diode: the impulse of a gate through its resistor lies below ground there.
        let ends_there = is_clamped(pin) || pin.kind == PinKind::Passive && pin.absolute.is_some_and(|r| r.min >= -DIODE_VOLTS);
        if let Some(low) = pin.absolute.map(|r| r.min).filter(|&low| !ends_there && s.min_volts < low - 1e-3) {
            let subject = d.pin_path(s.pin);
            out.push(Overload { part: s.pin.part, subject, what: "voltage", value: s.min_volts, limit: low, unit: Unit::Volt });
        }
    }
    for ((id, p), s) in d.parts.iter().enumerate().zip(&n.parts) {
        let r = &d.def(id).ratings;
        if d.def(id).is_virtual() {
            continue;
        }
        let mut above = |what, value: f64, limit: Option<f64>, unit| {
            if let Some(limit) = limit.filter(|l| value > l * SLACK) {
                out.push(Overload { part: id, subject: p.path.clone(), what, value, limit, unit });
            }
        };
        // At its own voltage a Zener diode begins to work: heat and current end that, not a few tenths of a volt more.
        let begins = |volts: &f64| p.elements.iter().any(|e| e.params.get("bv").is_some_and(|bv| *bv > 0.0 && *bv <= 1.1 * volts));
        let rated = r.volts.or_else(|| p.params.get("volts").map(|q| q.value).filter(|v| !begins(v)));
        // Of several transistors, diodes or contacts each has the same limits.
        let beside = s.beside.unwrap_or_default();
        above("voltage", s.peak_volts.max(beside.peak_volts), rated, Unit::Volt);
        let bipolar = p.elements.iter().any(|e| matches!(e.kind, ElementKind::Npn | ElementKind::Pnp));
        let steered = if bipolar { "voltage backwards between base and emitter" } else { "voltage between gate and source" };
        above(steered, s.gate_volts.unwrap_or(0.0), r.gate_volts, Unit::Volt);
        // A part has got hot within a second.
        let watts = s.avg_watts.max(s.second_watts);
        let way = way_to_coil(d, id);
        match ripple(d, id, n) {
            Some(amps) => above(RIPPLE, amps, r.amps, Unit::Ampere),
            None => {
                let out = way.map_or(0.0, |way| of_coil(d, n, id, way)).max(beside.avg_amps).max(beside.second_amps);
                let what = if way.is_some() && out > s.avg_amps.max(s.second_amps) { INTO_COIL } else { "average current" };
                above(what, out.max(s.avg_amps).max(s.second_amps), r.amps, Unit::Ampere);
            }
        }
        // The peak in the coil of a converter is ended by the converter: into a short it begins again and again, at the current
        // where its maker lets it stop. The `peak-amps` of its sheet are those of the load.
        let beside_peak = if way.is_some() { 0.0 } else { beside.peak_amps };
        above("peak current", s.peak_amps.max(beside_peak), r.peak_amps.filter(|_| !bears_surge(d, id, s)), Unit::Ampere);
        // What a chip may turn into heat without a heat sink is another way to say how warm it gets.
        let on_a_board = d.def(id).on_board() && r.theta_ja.is_some() && r.junction_c.is_some();
        let cooled = !d.board.heatsinks.is_empty() && on_a_board;
        // Nor is that what its sheet allows it in still air, while the air goes along the board.
        let (still, windy) = if on_a_board { in_airs(n, id, watts) } else { (watts, 0.0) };
        above("heat", still, r.watts.filter(|_| !cooled), Unit::Watt);
        if let (Some(theta), Some(junction)) = (r.theta_ja, r.junction_c) {
            let hot = if cooled { coolest(d, r, theta, still) } else { d.limits.ambient_c.max + still * theta };
            let hot = hot.max(d.limits.ambient_c.max + windy * r.theta_jb.unwrap_or(0.0));
            above("chip temperature on the hottest day", hot, Some(junction.max), Unit::Celsius);
        }
        for need in &d.def(id).needs {
            let Need::Polarity { pins: (plus, minus), reverse } = *need else { continue };
            let volts = turned_volts(n, p.pins[plus], p.pins[minus]);
            if volts > reverse + TURNED_VOLTS {
                let subject = p.path.clone();
                out.push(Overload {
                    part: id,
                    subject,
                    what: "voltage the wrong way round",
                    value: volts,
                    limit: reverse,
                    unit: Unit::Volt,
                });
            }
        }
    }
    out
}

/// Only the promises that were not kept: of a small form nothing else may be asked, see [`crate::small`].
pub fn broken_promises(d: &Design, runs: &[SimReport]) -> Diags {
    Diags(runs.iter().flat_map(|r| r.checks.iter().filter(|c| !c.passed).map(move |c| missed(d, r, c))).collect())
}

/// Everything that is wrong in runs of one design. A load beyond a rating is
/// reported once, where it was worst.
pub fn findings(d: &Design, runs: &[SimReport]) -> Diags {
    let mut out = Diags::default();
    let mut worst: BTreeMap<(String, &str), (&SimReport, Overload)> = BTreeMap::new();
    for r in runs {
        let (mut told, mut nowhere) = (BTreeSet::new(), BTreeSet::new());
        for c in r.checks.iter().filter(|c| !c.passed) {
            let mut broken = missed(d, r, c);
            let node = r.nodes.get(c.node);
            // Often it is the reason, and once is enough.
            if let Some(lost) = node.filter(|n| !nowhere.contains(&c.node) && undriven(d, r, n, c)).and_then(|n| into_nowhere(d, n)) {
                broken.message += &lost;
                nowhere.insert(c.node);
            }
            if told.insert(c.node)
                && let Some(remarks) = node.and_then(|n| remarks(d, r, n, c))
            {
                broken.help = broken.help.map(|help| format!("{help}; {remarks}"));
            }
            out.push(broken);
        }
        let expects = d.stories().filter(|s| s.name == r.scenario).flat_map(|s| &s.expects);
        let by = |e: &&Expect| {
            use Expectation::{Color, Lit, Shows};
            matches!(e.check, Lit { by: Some(_), .. } | Color { by: Some(_), .. } | Shows { by: Some(_), .. })
        };
        let since = |e: &Expect| match e.check {
            Expectation::Lit { from, .. } | Expectation::Color { from, .. } | Expectation::Shows { from, .. } => from,
            _ => 0.0,
        };
        let begins: BTreeMap<&str, f64> = expects.filter(by).map(|e| (e.text.as_str(), since(e))).collect();
        out.0.extend(r.checks.iter().filter_map(|c| from_the_start(r, c, *begins.get(c.text.as_str())?)));
        for (i, n) in r.nodes.iter().enumerate() {
            faults(d, r, i, n, &mut out);
            for o in overloads(d, n) {
                let seen = worst.entry((o.subject.clone(), o.what)).or_insert_with(|| (r, o.clone()));
                if o.excess() > seen.1.excess() {
                    *seen = (r, o);
                }
            }
        }
    }
    out.0.extend(worst.into_values().map(|(r, o)| {
        let help = if o.what == "peak current" { plugged_in(r, o.value) } else { None };
        let mut said = Diag::error("S003", format!("{} (in `{}`)", o.message(), r.scenario))
            .at_opt(d.parts[o.part].origin.as_ref())
            .about(o.subject)
            .data(serde_json::json!({ "what": o.what, "value": o.value, "limit": o.limit, "scenario": r.scenario }));
        said.help = help;
        said
    }));
    needs_sink(d, runs, &mut out);
    budget(d, runs, &mut out);
    empties(d, runs, &mut out);
    take_nothing(d, runs, &mut out);
    misnamed(d, runs, &mut out);
    memory(runs, &mut out);
    doubts(d, runs, &mut out);
    fed_through_signals(d, runs, &mut out);
    living_on_signals(d, runs, &mut out);
    floating(d, runs, &mut out);
    hanging(d, runs, &mut out);
    unwatched(d, runs, &mut out);
    too_fine(d, runs, &mut out);
    untold(d, runs, &mut out);
    crossed(d, runs, &mut out);
    fights(d, runs, &mut out);
    hot_at_once(d, runs, &mut out);
    loose(d, runs, &mut out);
    other_rates(d, runs, &mut out);
    held_pairs(d, runs, &mut out);
    runs.iter().for_each(|r| bitten(d, r, &mut out));
    restless(d, runs, &mut out);
    undebugged(d, runs, &mut out);
    unseen(d, runs, &mut out);
    worn(d, runs, &mut out);
    out
}

/// Chips that the heat sink of the board has to save. Whether it does depends on where they lie.
fn needs_sink(d: &Design, runs: &[SimReport], out: &mut Diags) {
    if d.board.heatsinks.is_empty() {
        return;
    }
    let mut bare = d.clone();
    bare.board.heatsinks.clear();
    let mut told = BTreeSet::new();
    for r in runs {
        for n in &r.nodes {
            let saved = overloads(d, n);
            for o in overloads(&bare, n) {
                // What not even the heat sink saves is an error already.
                let same = |x: &Overload| x.part == o.part;
                if saved.iter().any(same) || !told.insert(o.part) {
                    continue;
                }
                let text = format!("{} (in `{}`), unless the heat sink takes it away", o.message(), r.scenario);
                out.push(
                    Diag::warning("S003", text)
                        .at_opt(d.parts[o.part].origin.as_ref())
                        .about(o.subject)
                        .help("`nihilo fab` works out how warm it gets where it lies (P001); place it above or below the heat sink")
                        .data(serde_json::json!({ "what": o.what, "value": o.value, "limit": o.limit, "scenario": r.scenario })),
                );
            }
        }
    }
}

/// Where so many amperes come from, if they flow while the supply comes.
fn plugged_in(r: &SimReport, amps: f64) -> Option<String> {
    /// After that a supply with a ramp is still on its way.
    const AT_ONCE: f64 = 1e-3;
    let s = r.nodes.iter().map(|n| &n.supply).find(|s| s.peak_at < AT_ONCE && s.peak_amps > amps / 2.0)?;
    Some(format!(
        "these are the capacitors behind it, which take {} from a supply that is there at once, {} after the start. `BenchSupply` has neither \
         cable nor ramp; if the real one has, say so with `Adapter` of `world/adapter`. A plug that goes in under voltage does the same: against \
         that help smaller capacitors, a larger part, or a switch that turns on slowly",
        format_si(s.peak_amps, Unit::Ampere),
        format_si(s.peak_at, Unit::Second)
    ))
}

/// A serial input set to another rate than what comes to it: nothing it hears is what was said, whether a scenario
/// looks at that or not. The runtime, the chips that read levels, and the terminal say it, in these words.
fn other_rates(d: &Design, runs: &[SimReport], out: &mut Diags) {
    const WORDS: [&str; 2] = [" baud, but what comes has ", ", this terminal listens at "];
    let mut told = BTreeSet::new();
    for r in runs {
        for (i, n) in r.nodes.iter().enumerate() {
            for l in n.log.iter().filter(|l| WORDS.iter().any(|w| l.text.contains(w))) {
                if !told.insert(&l.part) {
                    continue;
                }
                let text = format!("{}: {} at {}: {}", place(r, i), l.part, format_si(l.at, Unit::Second), l.text);
                out.push(
                    Diag::warning("S034", text)
                        .at_opt(d.part_by_path(&l.part).and_then(|p| d.parts[p].origin.as_ref()))
                        .about(&l.part)
                        .help("set both ends to the same rate; the datasheet of the part tells its own")
                        .data(serde_json::json!({ "scenario": r.scenario, "node": i, "at": l.at })),
                );
            }
        }
    }
}

/// Drivers of a pair of wires that firmware has switched on and that stay on while nothing is said any more.
fn held_pairs(d: &Design, runs: &[SimReport], out: &mut Diags) {
    /// As much of its supply is high all the time.
    const ALWAYS_HIGH: f64 = 0.95;
    let driven = |n: &NodeReport, net: NetId| {
        let by_chip = |s: &PinStress| s.held && d.def(s.pin.part).class == PartClass::Mcu;
        n.pins.iter().any(|s| by_chip(s) && d.parts[s.pin.part].pins[s.pin.pin] == Some(net))
    };
    for (part, p) in d.parts.iter().enumerate().filter(|(part, _)| d.def(*part).on_board()) {
        let def = d.def(part);
        if !def.ports.iter().any(|x| x.interface == Interface::Rs485) {
            continue;
        }
        let line = def.ports.iter().find(|x| x.interface == Interface::Uart).and_then(|x| x.roles.iter().find(|(role, _)| role == "tx"));
        let (Some((_, says)), Some(on)) = (line, def.pins.iter().position(|x| x.name == "DE")) else { continue };
        let supply = d.supply_net(PinRef { part, pin: on });
        let (Some(says), Some(on), Some(supply)) = (p.pins[*says], p.pins[on], supply) else { continue };
        let holds = |n: &&NodeReport| {
            let Some(end) = &n.end else { return false };
            let high = |net: NetId| end.volts[net] > ALWAYS_HIGH * end.volts[supply].max(DEAD_VOLTS);
            high(on) && high(says) && n.nets[says].edges > 0 && driven(n, on)
        };
        let Some((r, n)) = runs.iter().find_map(|r| Some((r, r.nodes.iter().find(holds)?))) else { continue };
        let seconds = n.end.as_ref().map_or(0.0, |e| e.seconds);
        let text = format!(
            "`{}` drives its pair to the end of `{}`, though its input rests over the last {}: nobody else can talk",
            p.path,
            r.scenario,
            format_si(seconds, Unit::Second)
        );
        out.push(
            Diag::warning("S038", text)
                .at_opt(p.origin.as_ref())
                .about(d.nets[on].name.clone())
                .help(format!("let the firmware take {} low when the stop bit of the last character is out", d.nets[on].name))
                .data(serde_json::json!({ "scenario": r.scenario, "seconds": seconds })),
        );
    }
}

/// `boot`, or `relay`, node 2.
fn place(r: &SimReport, node: usize) -> String {
    if r.nodes.len() > 1 { format!("`{}`, node {node}", r.scenario) } else { format!("`{}`", r.scenario) }
}

/// A line may be as long as the run.
fn ending(line: &str) -> String {
    match line.char_indices().rev().nth(99) {
        Some((start, _)) if start > 0 => format!("..{}", line[start..].escape_debug()),
        _ => line.escape_debug().to_string(),
    }
}

fn missed(d: &Design, r: &SimReport, c: &CheckResult) -> Diag {
    let wanted = c.text.strip_prefix("expect ").unwrap_or(&c.text);
    let text = format!("{}: expected {wanted}; seen: {}", place(r, c.node), c.measured);
    let finer = match r.fidelity {
        Fidelity::Fast => "",
        Fidelity::Exact => " --exact",
        Fidelity::Fine => " --fine",
    };
    let sim = format!("nihilo sim {}{finer}", r.scenario);
    let checks = d.stories().filter(|s| s.name == r.scenario).flat_map(|s| &s.expects);
    let help = match checks.filter(|e| e.text == c.text).map(|e| &e.check).next() {
        Some(Expectation::Received { part, .. } | Expectation::NotReceived { part, .. } | Expectation::Stays { part, .. }) => {
            let path = &d.parts[*part].path;
            let display = d.def(*part).class == PartClass::Display;
            let said = r.nodes.get(c.node).and_then(|n| n.consoles.get(path)).map_or("", String::as_str);
            match said.lines().rfind(|l| !l.trim().is_empty()) {
                Some(line) if display => {
                    format!("the last that stood on `{path}` is `{}`; `{sim}` shows what came before", ending(line.trim()))
                }
                None if display => format!("nothing that can be read stood on `{path}`; `{sim} --frames` shows its pictures"),
                Some(line) => format!("the last that `{path}` received is `{}`; `{sim}` shows what came before", ending(line.trim())),
                None => format!("`{path}` received nothing at all"),
            }
        }
        Some(
            Expectation::Blinks { part, .. }
            | Expectation::Lit { part, .. }
            | Expectation::LitThroughout { part, .. }
            | Expectation::Color { part, .. }
            | Expectation::ColorThroughout { part, .. },
        ) => format!("`{sim} --frames` shows what `{}` looks like whenever it changes", d.parts[*part].path),
        Some(Expectation::Shows { .. } | Expectation::ShowsThroughout { .. }) => {
            format!("`{sim}` writes below build/sim what it showed and where that differs")
        }
        Some(Expectation::Fault { part, .. }) => {
            let path = &d.parts[*part].path;
            let log = r.nodes.get(c.node).map_or(&[][..], |n| &n.log);
            match log.iter().find(|l| l.fault && l.part == *path) {
                Some(l) => format!("`{path}` reported `{}` at {}", l.text, format_si(l.at, Unit::Second)),
                None => format!("`{path}` reported no fault"),
            }
        }
        Some(Expectation::Volts { net, .. } | Expectation::Frequency { net, .. } | Expectation::Pulses { net, .. }) => {
            format!("`{sim} --wave {}` shows what it does, and when", d.nets[*net].name)
        }
        Some(Expectation::Busy { part, .. }) => format!(
            "from one `hal_idle()`, sleep or `wfi` to the next: cut the work of `{}` into pieces, or let an interrupt do what cannot wait",
            d.parts[*part].path
        ),
        Some(Expectation::Temperature { part, .. }) if !d.def(*part).tells_temperature => {
            let theta = d.def(*part).ratings.theta_ja.unwrap_or(0.0);
            format!("that is the air and {theta} K for each watt that `{}` turned into heat in this window", d.parts[*part].path)
        }
        Some(Expectation::Amps { part, .. }) => {
            let net = d.parts[*part].pins.iter().flatten().find(|n| **n != d.ground).map_or("NET", |n| d.nets[*n].name.as_str());
            format!("`{sim} --wave {net}` shows the voltage at `{}`, and when", d.parts[*part].path)
        }
        _ => format!("`{sim} --wave NET` shows what a net does"),
    };
    Diag::error("S001", text)
        .at_opt(c.span.as_ref())
        .help(help)
        .data(serde_json::json!({ "scenario": r.scenario, "node": c.node, "at": c.at }))
}

/// What shall come by some moment after `since` and was there already would hold of a device that does nothing.
pub fn from_the_start(r: &SimReport, c: &CheckResult, since: f64) -> Option<Diag> {
    let idle = c.passed && c.at.is_some_and(|at| (at - since).abs() < 1e-9);
    let wanted = c.text.strip_prefix("expect ").unwrap_or(&c.text);
    idle.then(|| {
        let when = if since > 0.0 { "already at that moment" } else { "from the beginning" };
        Diag::warning("S033", format!("{}: `{wanted}` was true {when}, so nothing has been shown", place(r, c.node)))
            .at_opt(c.span.as_ref())
            .help("take a range that the start lies outside of, or say `from .. to ..` if it shall stay as it is")
            .data(serde_json::json!({ "scenario": r.scenario, "node": c.node }))
    })
}

/// The nets from which what a promise is about could be reached up to the next controller, supplies left aside.
fn reached(d: &Design, r: &SimReport, c: &CheckResult) -> BTreeSet<NetId> {
    let checks = d.stories().filter(|s| s.name == r.scenario).flat_map(|s| &s.expects);
    let Some(check) = checks.filter(|e| e.text == c.text).map(|e| &e.check).next() else { return BTreeSet::new() };
    let mut open: Vec<NetId> = match check {
        Expectation::Volts { net, .. } | Expectation::Frequency { net, .. } | Expectation::Pulses { net, .. } => vec![*net],
        Expectation::Received { part, .. }
        | Expectation::NotReceived { part, .. }
        | Expectation::Stays { part, .. }
        | Expectation::Blinks { part, .. }
        | Expectation::Fault { part, .. }
        | Expectation::Amps { part, .. }
        | Expectation::Temperature { part, .. }
        | Expectation::Busy { part, .. }
        | Expectation::Lit { part, .. }
        | Expectation::LitThroughout { part, .. }
        | Expectation::Color { part, .. }
        | Expectation::ColorThroughout { part, .. }
        | Expectation::Shows { part, .. }
        | Expectation::ShowsThroughout { part, .. } => d.parts[*part].pins.iter().flatten().copied().collect(),
    };
    open.retain(|net| d.nets[*net].kind == NetKind::Signal);
    let mut reached: BTreeSet<NetId> = open.iter().copied().collect();
    while let Some(net) = open.pop() {
        for (pin, _) in d.pins_on(net).filter(|(pin, _)| d.def(pin.part).class != PartClass::Mcu) {
            let behind = d.parts[pin.part].pins.iter().flatten().filter(|n| d.nets[**n].kind == NetKind::Signal);
            open.extend(behind.filter(|n| reached.insert(**n)));
        }
    }
    reached
}

/// Whether no controller has ever driven or pulled a net from which what a promise is about could be reached.
/// Otherwise an output that leads nowhere is not the reason why the promise is broken.
fn undriven(d: &Design, r: &SimReport, n: &NodeReport, c: &CheckResult) -> bool {
    let reached = reached(d, r, c);
    let drives = |s: &PinStress| s.held && d.def(s.pin.part).class == PartClass::Mcu;
    let nets = n.pins.iter().filter(|s| drives(s)).filter_map(|s| d.parts[s.pin.part].pins[s.pin.pin]);
    !reached.is_empty() && !nets.into_iter().any(|net| reached.contains(&net))
}

/// Outputs of the firmware that nothing receives.
fn into_nowhere(d: &Design, n: &NodeReport) -> Option<String> {
    const MOST: usize = 3;
    let names: Vec<String> = n.nowhere.iter().take(MOST).map(|p| d.pin_path(*p)).collect();
    let more = if n.nowhere.len() > MOST { ", .." } else { "" };
    let leads = if names.len() == 1 { "which leads" } else { "which lead" };
    (!names.is_empty()).then(|| format!("; the firmware drives {}{more}, {leads} nowhere", names.join(", ")))
}

/// What parts, and the world around the device, said that is no fault: a few. First come the parts
/// that are wired to what the promise is about. They take turns, those of the device before those around it, so that
/// one that says a lot does not hide what another has seen.
fn remarks(d: &Design, r: &SimReport, n: &NodeReport, c: &CheckResult) -> Option<String> {
    const MOST: usize = 3;
    let mut said: Vec<(usize, &LogLine)> = Vec::new();
    for l in n.log.iter().filter(|l| !l.fault) {
        if !said.iter().any(|(_, s)| s.part == l.part && s.text == l.text) {
            let turn = said.iter().filter(|(_, s)| s.part == l.part).count();
            said.push((turn, l));
        }
    }
    let mut chosen: Vec<usize> = (0..said.len()).collect();
    let around = |l: &LogLine| d.part_by_path(&l.part).is_none_or(|p| !d.def(p).on_board());
    let reached = reached(d, r, c);
    let far = |l: &LogLine| {
        let on = |p: PartId| d.parts[p].pins.iter().flatten().any(|n| reached.contains(n));
        !d.part_by_path(&l.part).is_some_and(on)
    };
    chosen.sort_by_key(|&i| (far(said[i].1), said[i].0, around(said[i].1), i));
    chosen.truncate(MOST);
    chosen.sort_unstable();
    let line = |l: &LogLine| format!("{} said at {}: {}", l.part, format_si(l.at, Unit::Second), l.text);
    let first: Vec<String> = chosen.into_iter().map(|i| line(said[i].1)).collect();
    let more = said.len().saturating_sub(MOST);
    (!first.is_empty()).then(|| first.join("; ") + &if more > 0 { format!("; and {more} more") } else { String::new() })
}

/// Parts that complain, each complaint once.
fn faults(d: &Design, r: &SimReport, node: usize, n: &NodeReport, out: &mut Diags) {
    let mut seen: Vec<(&LogLine, usize)> = Vec::new();
    for l in n.log.iter().filter(|l| l.fault) {
        match seen.iter_mut().find(|(first, _)| first.part == l.part && first.text == l.text) {
            Some((_, count)) => *count += 1,
            None => seen.push((l, 1)),
        }
    }
    for (l, count) in seen {
        let again = if count > 1 { format!(" ({count} times)") } else { String::new() };
        let origin = d.part_by_path(&l.part).and_then(|p| d.parts[p].origin.as_ref());
        let text = format!("{}: {} at {}: {}{again}", place(r, node), l.part, format_si(l.at, Unit::Second), l.text);
        let opened = d.part_by_path(&l.part).and_then(|p| opened_before(d, r, node, p, l.at));
        let mut diag = match &opened {
            Some(wire) => Diag::warning("S002", format!("{text}; the scenario has opened `{wire}` in front of it before")),
            None => Diag::error("S002", text),
        };
        if let Some(help) = fed_by_signals(d, n) {
            diag = diag.help(help);
        }
        out.push(diag.at_opt(origin).about(&l.part).data(serde_json::json!({ "scenario": r.scenario, "at": l.at })));
    }
}

/// The contact of a part around the device that the scenario has opened by this moment, if one of its ends leads to this part
/// through nothing but signals: what the part then complains about is what the scenario wants to see.
fn opened_before(d: &Design, r: &SimReport, node: usize, part: PartId, at: f64) -> Option<String> {
    let scenario = d.stories().find(|s| s.name == r.scenario)?;
    let signal = |net: &NetId| d.nets[*net].kind == NetKind::Signal;
    let own: BTreeSet<NetId> = d.parts[part].pins.iter().flatten().copied().collect();
    let ways = steady_ways(d);
    for (id, p) in d.parts.iter().enumerate().filter(|(id, _)| !d.def(*id).on_board()) {
        for e in p.elements.iter().filter(|e| e.kind == ElementKind::Switch && e.params["closed"] >= 0.5) {
            let Some(stimulus) = e.bind.get("closed") else { continue };
            let mut closed = true;
            for s in scenario.steps.iter().filter(|s| s.at <= at && s.node.is_none_or(|n| n == node)) {
                match &s.action {
                    Action::Set { part, stimulus: which, value, .. } if *part == id && which == stimulus => closed = *value >= 0.5,
                    Action::Pulse { part, stimulus: which, value, hold } if *part == id && which == stimulus && at < s.at + hold => {
                        closed = *value >= 0.5;
                    }
                    _ => {}
                }
            }
            if closed {
                continue;
            }
            let ends = e.nodes.iter().filter_map(|n| if let Node::Pin(i) = n { p.pins[*i] } else { None });
            let mut todo: Vec<NetId> = ends.filter(signal).collect();
            let mut reached: BTreeSet<NetId> = todo.iter().copied().collect();
            while let Some(net) = todo.pop() {
                let next = ways.get(&net).into_iter().flatten().filter(|n| signal(n));
                todo.extend(next.filter(|n| reached.insert(**n)));
            }
            if !reached.is_disjoint(&own) {
                return Some(format!("{}.{stimulus}", p.path));
            }
        }
    }
    None
}

/// Where current came from that nobody has planned: the way through the protection of a pin leads into its supply, and from
/// there to whoever complains.
fn fed_by_signals(d: &Design, n: &NodeReport) -> Option<String> {
    const MOST: usize = 3;
    let through = |s: &&PinStress| s.over_supply_volts > CONDUCTS_VOLTS && s.clamp_sustained_amps > LEAKS_AMPS;
    let mut pins: Vec<&PinStress> = n.pins.iter().filter(through).collect();
    pins.sort_by(|a, b| b.clamp_sustained_amps.total_cmp(&a.clamp_sustained_amps));
    let said: Vec<String> = pins
        .iter()
        .take(MOST)
        .map(|s| {
            let net = d.parts[s.pin.part].pins[s.pin.pin].map_or("", |n| d.nets[n].name.as_str());
            format!("{} from {net} through the protection of {}", format_si(s.clamp_sustained_amps, Unit::Ampere), d.pin_path(s.pin))
        })
        .collect();
    (!said.is_empty()).then(|| {
        format!(
            "in this scenario signals fed supplies of the device: {}. A resistor in that line and a load on the supply prevent it, as `nihilo explain example` shows for a serial port",
            said.join(", ")
        )
    })
}

/// The supply current the source allows.
fn budget(d: &Design, runs: &[SimReport], out: &mut Diags) {
    let Some(limit) = d.limits.supply_amps else { return };
    let used = runs.iter().flat_map(|r| r.nodes.iter().map(move |n| (n.supply.avg_amps.max(n.supply.second_amps), n.supply.avg_amps, r)));
    let Some((amps, average, r)) = used.max_by(|a, b| a.0.total_cmp(&b.0)).filter(|x| x.0 > limit * SLACK) else { return };
    let text = format!(
        "the device draws {} on average {}in `{}`; `limits` allows {}",
        format_si(amps, Unit::Ampere),
        if average > limit * SLACK { "" } else { "over the worst second " },
        r.scenario,
        format_si(limit, Unit::Ampere)
    );
    let fed = |x: &&Net| x.kind == NetKind::Power && x.pins.iter().any(|p| !d.def(p.part).on_board());
    let net = d.nets.iter().find(fed).map_or("NET", |x| x.name.as_str());
    let diag = Diag::error("S004", text).help(format!("`nihilo sim {} --who {net}` tells which part takes how much of it", r.scenario));
    out.push(diag.data(serde_json::json!({ "amps": amps, "limit": limit, "scenario": r.scenario })));
}

/// How long a battery lasts, for people: `48 min`, `3.2 h`, `12 days`.
pub fn lasting(seconds: f64) -> String {
    let (value, unit) = match seconds {
        s if s < 120.0 => (s, "s"),
        s if s < 120.0 * 60.0 => (s / 60.0, "min"),
        s if s < 72.0 * 3600.0 => (s / 3600.0, "h"),
        s => (s / 86400.0, "days"),
    };
    if value < 10.0 { format!("{value:.1} {unit}") } else { format!("{value:.0} {unit}") }
}

/// Batteries that are empty before `limits { lasts .. }` allows it.
fn empties(d: &Design, runs: &[SimReport], out: &mut Diags) {
    for (wanted, name) in &d.limits.lasts {
        let Some(r) = runs.iter().find(|r| r.scenario == *name) else { continue };
        let all = || r.nodes.iter().flat_map(|n| &n.batteries);
        let at = d.stated.get("lasts");
        let worst = all().filter_map(|b| Some((b.lasts()?, b))).min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((lasts, b)) = worst else {
            let why = if all().next().is_some() { "none gives a current at its end" } else { "there is none whose capacity is known" };
            out.push(Diag::error("S029", format!("nobody can tell how long a battery lasts in `{name}`: {why}")).at_opt(at).help(
                "feed the device in the harness by a battery, such as `world/battery-pack` or `world/aaa-cells`, that is not being charged",
            ));
            continue;
        };
        if lasts >= *wanted {
            continue;
        }
        let part = &d.parts[b.part].path;
        let text = format!(
            "`{part}` lasts {} at what `{name}` draws, {} on average; `limits` asks for {}",
            lasting(lasts),
            format_si(b.amps, Unit::Ampere),
            lasting(*wanted)
        );
        let net = d.parts[b.part].pins.iter().flatten().find(|n| !d.is_zero(**n)).map_or("NET", |n| d.nets[*n].name.as_str());
        out.push(
            Diag::error("S029", text)
                .at_opt(at)
                .about(part.clone())
                .help(format!("a larger battery, or less current: `nihilo sim {name} --who {net}` tells who takes it"))
                .data(serde_json::json!({ "scenario": name, "seconds": lasts, "wanted": wanted, "amps": b.amps, "coulombs": b.coulombs })),
        );
    }
}

/// `a`, `a and b`, `a, b and c`.
fn listed(names: &[&str]) -> String {
    match names {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => names.concat(),
    }
}

/// Whether what this net takes flows through a part, or comes out of it: without the part no source but `idle` ones reaches it.
fn feeds_alone(d: &Design, part: PartId, net: NetId, sources: &BTreeSet<PartId>, idle: &[PartId]) -> bool {
    use ElementKind::*;
    let passes = |e: &Element| match e.kind {
        Inductor | Diode | Switch | Nmos | Pmos | Ldo | Bridge => true,
        Resistor => e.params["ohms"] <= IN_SERIES,
        _ => false,
    };
    let reached = |without: Option<PartId>| {
        let node = |id: PartId, n: &Node| match n {
            Node::Pin(i) => d.parts[id].pins[*i].filter(|n| !d.is_zero(*n)).map(Ok),
            Node::Internal(name) => Some(Err((id, name.clone()))),
        };
        let mut open = vec![Ok(net)];
        let mut seen: BTreeSet<Result<NetId, (PartId, String)>> = open.iter().cloned().collect();
        while let Some(at) = open.pop() {
            let around: BTreeSet<PartId> = match &at {
                Ok(net) => d.nets[*net].pins.iter().map(|p| p.part).filter(|p| Some(*p) != without).collect(),
                Err((part, _)) => BTreeSet::from([*part]),
            };
            for id in around {
                if sources.contains(&id) && !(without.is_some() && idle.contains(&id)) {
                    return true;
                }
                for e in d.parts[id].elements.iter().filter(|e| passes(e)) {
                    // The gate of a transistor carries nothing, nor does the enable of a regulator.
                    let ends = if matches!(e.kind, Nmos | Pmos) { [0, 2] } else { [0, 1] }.map(|i| node(id, &e.nodes[i]));
                    if ends.contains(&Some(at.clone())) {
                        open.extend(ends.into_iter().flatten().filter(|n| seen.insert(n.clone())));
                    }
                }
            }
        }
        false
    };
    !reached(Some(part)) && (sources.contains(&part) || reached(None))
}

/// Chips on a live supply that take nothing at all, in a scenario whose promise about a current or a battery holds only as
/// long as that is so. No chip takes nothing: its model is silent about what is left when it is switched off.
fn take_nothing(d: &Design, runs: &[SimReport], out: &mut Diags) {
    let sources = sources(d);
    let chips = chips(d);
    let mut told = BTreeSet::new();
    for r in runs {
        for (i, n) in r.nodes.iter().enumerate() {
            let volts = |net: NetId| n.end.as_ref().map_or(n.nets[net].avg_volts, |e| e.volts[net]);
            let amps = |id: PartId| n.end.as_ref().map_or(n.parts[id].avg_amps, |e| e.amps[id]);
            let through = |part: PartId, silent: &[PartId]| -> Vec<PartId> {
                let fed = |c: &&Chip| silent.contains(&c.part) && feeds_alone(d, part, c.supply, &sources, silent);
                chips.iter().filter(fed).map(|c| c.part).collect()
            };
            let kept = |e: &&Expect| e.node.is_none_or(|n| n == i) && r.checks.iter().any(|c| c.node == i && c.text == e.text && c.passed);
            let current = |e: &Expect| {
                let Expectation::Amps { part, range, .. } = &e.check else { return None };
                let seen = n.silent.iter().find(|s| s.text == e.text)?;
                let silent = through(*part, &seen.parts);
                (seen.amps.abs() + silent.len() as f64 * OFF_AMPS > range.max && !silent.is_empty()).then(|| (e.text.clone(), silent))
            };
            let promises = d.stories().filter(|s| s.name == r.scenario).flat_map(|s| &s.expects).filter(kept);
            let battery = || {
                let (wanted, _) = d.limits.lasts.iter().find(|(_, name)| *name == r.scenario)?;
                let dead = |net: NetId| volts(net) < DEAD_VOLTS;
                let quiet = |c: &&Chip| !dead(c.supply) && c.off.is_none_or(dead) && amps(c.part).abs() < NOTHING_AMPS;
                let idle = sources.iter().copied().filter(|id| amps(*id).abs() < IDLE_AMPS);
                let silent: Vec<PartId> = chips.iter().filter(quiet).map(|c| c.part).chain(idle).collect();
                n.batteries.iter().filter(|b| b.lasts().is_some_and(|l| l >= *wanted)).find_map(|b| {
                    let silent = through(b.part, &silent);
                    let short = b.coulombs / (b.amps + silent.len() as f64 * OFF_AMPS) < *wanted;
                    short.then(|| (format!("limits {{ lasts {} }}", lasting(*wanted)), silent))
                })
            };
            let Some((promise, silent)) = promises.filter_map(current).next().or_else(battery) else { continue };
            let new: Vec<PartId> = silent.into_iter().filter(|id| told.insert(*id)).collect();
            let Some(first) = new.first() else { continue };
            let names: Vec<&str> = new.iter().map(|id| d.parts[*id].path.as_str()).collect();
            let types: BTreeSet<&str> = new.iter().map(|id| d.def(*id).name.as_str()).collect();
            let text = format!(
                "{} {} supplied in `{}` and {} no current at all, and `{promise}` counts on it: no chip takes nothing",
                listed(&names),
                if new.len() == 1 { "is" } else { "are" },
                r.scenario,
                if new.len() == 1 { "takes" } else { "take" },
            );
            out.push(
                Diag::warning("S041", text)
                    .at_opt(d.parts[*first].origin.as_ref())
                    .about(d.parts[*first].path.clone())
                    .help(format!(
                        "the package of {} does not say what is left when it is switched off: add what its datasheet calls shutdown or standby current to what the scenario shows, and write it into the `model` of the package",
                        listed(&types.into_iter().collect::<Vec<_>>())
                    ))
                    .data(serde_json::json!({ "scenario": r.scenario, "parts": names })),
            );
        }
    }
}

/// Supplies that never come to the voltage that the source writes on their net, though the harness gives the device what it
/// is made for. Every rule believes what is written there. One that is off tells nothing, nor one with a ground of its own,
/// whose voltage against that of the device can be anything, nor the output of a bridge.
fn misnamed(d: &Design, runs: &[SimReport], out: &mut Diags) {
    /// What a battery does between full and empty is no other voltage.
    const APART: f64 = 0.2;
    let feeders = crate::circuit::feeders(d);
    let own_ground = |r: &PinRef| d.ground_pin(*r).and_then(|pin| d.parts[r.part].pins[pin]).is_some_and(|net| !d.is_zero(net));
    // How far a voltage lies outside of what a net is said to have, as a share of that.
    let off = |id: NetId, volts: f64| {
        let net = &d.nets[id];
        let one = net.volts.filter(|v| *v != 0.0)?;
        let other = net.class.varies_to_volts.unwrap_or(one);
        let (low, high) = (one.min(other), one.max(other));
        Some(((volts - high).max(0.0) - (low - volts).max(0.0)) / one.abs())
    };
    let is_off = |id: NetId, volts: f64| off(id, volts).is_some_and(|x| x.abs() > APART);
    let bridged = alternating(d);
    let inlets: Vec<NetId> = (0..d.nets.len()).filter(|id| d.nets[*id].pins.iter().any(|p| feeders.contains(&p.part))).collect();
    for (id, net) in d.nets.iter().enumerate().filter(|(id, n)| n.kind == NetKind::Power && !inlets.contains(id) && !bridged.contains(id)) {
        let Some(nominal) = net.volts.filter(|_| !net.pins.iter().any(own_ground)) else { continue };
        let fed = |n: &&NodeReport| inlets.iter().all(|i| !is_off(*i, n.nets[*i].final_volts));
        let on = runs.iter().flat_map(|r| r.nodes.iter().map(move |n| (r, n))).filter(|(_, n)| n.nets.len() == d.nets.len() && fed(n));
        let on: Vec<_> = on.filter(|(_, n)| n.nets[id].final_volts / nominal > 0.5 || n.nets[id].settled_at.is_some()).collect();
        if on.iter().any(|(_, n)| n.nets[id].settled_at.is_some() || !is_off(id, n.nets[id].final_volts)) {
            continue;
        }
        let Some((r, n)) = on.first() else { continue };
        let (volts, said) = (n.nets[id].final_volts, format_si(nominal, Unit::Volt));
        out.push(
            Diag::error(
                "S040",
                format!("{} is written down as {said} and has {} in `{}`", net.name, format_si(volts, Unit::Volt), r.scenario),
            )
            .at_opt(net.origin.as_ref())
            .about(net.name.clone())
            .help(format!(
                "`check` holds all parts on it against {said}: repair what makes this voltage, such as the resistors at the feedback of a \
                     regulator, or write the real one"
            ))
            .data(serde_json::json!({ "scenario": r.scenario, "volts": volts, "nominal": nominal })),
        );
    }
}

/// Stack and data in the same bytes.
fn memory(runs: &[SimReport], out: &mut Diags) {
    let used = runs.iter().flat_map(|r| r.nodes.iter().flat_map(move |n| n.firmware.iter().map(move |f| (*f, r))));
    let Some((f, r)) = used.max_by_key(|(f, _)| f.ram_bytes).filter(|(f, _)| f.ram_bytes > f.ram_total) else { return };
    let text = format!(
        "the stack runs into the data in `{}`: {} bytes of stack and {} of data in {} bytes of RAM",
        r.scenario,
        f.stack_bytes,
        f.ram_bytes - f.stack_bytes,
        f.ram_total
    );
    out.push(
        Diag::error("S005", text)
            .help("make buffers smaller or constant, and keep large arrays off the stack")
            .data(serde_json::json!({ "scenario": r.scenario, "stack": f.stack_bytes, "ram": f.ram_bytes, "total": f.ram_total })),
    );
}

/// Pins through which more than a little flows into the supply of their part, and how much.
fn fed_pins(n: &NodeReport) -> impl Iterator<Item = (PinRef, f64)> {
    n.pins.iter().filter_map(|s| {
        let amps = s.clamp_sustained_amps;
        let feeds = s.over_supply_volts > CONDUCTS_VOLTS && amps > FEEDS_AMPS && s.clamp_coulombs > amps * FEEDS_SECONDS;
        feeds.then_some((s.pin, amps))
    })
}

/// Parts that get current from a signal that is above their supply. A part that seems to be off may live on that.
fn fed_through_signals(d: &Design, runs: &[SimReport], out: &mut Diags) {
    let mut worst: BTreeMap<PinRef, (f64, &SimReport)> = BTreeMap::new();
    for (r, (pin, amps)) in runs.iter().flat_map(|r| r.nodes.iter().flat_map(fed_pins).map(move |x| (r, x))) {
        if worst.get(&pin).is_none_or(|w| amps > w.0) {
            worst.insert(pin, (amps, r));
        }
    }
    for (pin, (amps, r)) in worst {
        let (path, part) = (d.pin_path(pin), &d.parts[pin.part]);
        let text = format!(
            "{} flow into `{}` through the protection of {path} in `{}`: the signal is above the supply of the part",
            format_si(amps, Unit::Ampere),
            part.path,
            r.scenario
        );
        out.push(
            Diag::warning("S016", text)
                .at_opt(part.origin.as_ref())
                .about(path)
                .help("without its supply the part may live on that, half awake: switch the signal off with the supply, or put a resistor in series")
                .data(serde_json::json!({ "scenario": r.scenario, "amps": amps })),
        );
    }
}

/// Parts whose supply is off at the end of a scenario and that go on all the same, because pull-ups or others hold their
/// signals up. One that rests takes so little that this is no matter of current.
fn living_on_signals(d: &Design, runs: &[SimReport], out: &mut Diags) {
    let mut told: BTreeSet<PartId> = runs.iter().flat_map(|r| &r.nodes).flat_map(fed_pins).map(|(pin, _)| pin.part).collect();
    for r in runs {
        for (i, n) in r.nodes.iter().enumerate() {
            let Some(end) = &n.end else { continue };
            let mut above: BTreeMap<(PartId, NetId), Vec<PinRef>> = BTreeMap::new();
            for s in n.pins.iter().filter(|s| s.over_supply_volts > CONDUCTS_VOLTS && s.clamp_coulombs > 0.0) {
                let (Some(supply), Some(net)) = (d.supply_net(s.pin), d.parts[s.pin.part].pins[s.pin.pin]) else { continue };
                if d.def(s.pin.part).on_board() && end.volts[net] > end.volts[supply] + PASSES_VOLTS {
                    above.entry((s.pin.part, supply)).or_default().push(s.pin);
                }
            }
            // Somebody else feeds what takes more than comes through its signals.
            let given =
                |net: NetId| n.pins.iter().filter(|s| d.supply_net(s.pin) == Some(net)).map(|s| s.clamp_sustained_amps).sum::<f64>();
            let takes = |part: PartId, net: NetId| fed_at(d, part).is_some_and(|pin| d.parts[part].pins[pin] == Some(net));
            let taken = |net: NetId| (0..d.parts.len()).filter(|p| takes(*p, net)).map(|p| end.amps[p]).sum::<f64>();
            for ((part, supply), pins) in above {
                if taken(supply) > 2.0 * given(supply) {
                    continue;
                }
                let (has, net) = (end.volts[supply], &d.nets[supply]);
                let Some(nominal) = net.volts.filter(|v| has > DEAD_VOLTS && has < 0.95 * v) else { continue };
                if !told.insert(part) {
                    continue;
                }
                let names: Vec<String> = pins.iter().map(|p| d.pin_path(*p)).collect();
                let part = &d.parts[part];
                let text = format!(
                    "`{}` still has {} at the end of {}, though {} is made for {}: it lives on {}, which {} above that",
                    part.path,
                    format_si(has, Unit::Volt),
                    place(r, i),
                    net.name,
                    format_si(nominal, Unit::Volt),
                    names.join(" and "),
                    if names.len() == 1 { "is" } else { "are" }
                );
                out.push(
                    Diag::warning("S016", text)
                        .at_opt(part.origin.as_ref())
                        .about(&part.path)
                        .help("its supply is off and it is not: it does not start anew when that comes back, and it may hold its bus. Put the pull-ups behind the switch of the supply, or drive the signals low before it goes")
                        .data(serde_json::json!({ "scenario": r.scenario, "volts": has, "net": net.name })),
                );
            }
        }
    }
}

/// Pins of controllers whose net nothing has held in any run: no resistor, no output, and no pull-up or
/// pull-down that the firmware switched on. What does so without it is the business of `check`.
fn floating(d: &Design, runs: &[SimReport], out: &mut Diags) {
    let pins = || runs.iter().flat_map(|r| &r.nodes).flat_map(|n| &n.pins);
    let held: BTreeSet<PinRef> = pins().filter(|s| s.held).map(|s| s.pin).collect();
    let seen: BTreeSet<PinRef> = pins().map(|s| s.pin).collect();
    let ways = steady_ways(d);
    let holds = |net: NetId| {
        d.nets[net].kind != NetKind::Signal
            || d.pins_on(net).any(|(r, p)| {
                let def = d.def(r.part);
                // What the ends of a circuit do is known; other pins without a direction may hold the net.
                let unknown = matches!(p.kind, PinKind::Passive | PinKind::Analog) && d.parts[r.part].elements.is_empty();
                held.contains(&r)
                    || matches!(p.kind, PinKind::Output | PinKind::PowerOut)
                    || (unknown && def.class != PartClass::Mcu)
                    // An oscillator swings there; it has no level that could be read.
                    || def.class == PartClass::Crystal
                    || def.class == PartClass::Connector
                    // The oscillator of the chip holds both of its ends.
                    || def.class == PartClass::Crystal
                    || !def.on_board()
            })
    };
    for &pin in &seen {
        let def = d.def(pin.part);
        let Some(net) = d.parts[pin.part].pins[pin.pin] else { continue };
        if def.class != PartClass::Mcu || !def.pins[pin.pin].kind.has_input() {
            continue;
        }
        let (mut reached, mut todo) = (BTreeSet::from([net]), vec![net]);
        while let Some(n) = todo.pop() {
            if holds(n) {
                reached.clear();
                break;
            }
            todo.extend(ways.get(&n).into_iter().flatten().filter(|n| reached.insert(**n)));
        }
        if reached.is_empty() {
            continue;
        }
        let path = d.pin_path(pin);
        let text = format!("nothing has held the level of {} at {path} in any scenario", d.nets[net].name);
        out.push(
            Diag::warning("S017", text)
                .at_opt(d.parts[pin.part].origin.as_ref())
                .about(path)
                .help("add a pull-up or pull-down resistor, or let the firmware switch on its own: hal_pin_mode(.., HAL_IN_PULLUP)"),
        );
    }
}

/// Inputs that hung between the levels in deep sleep, where that is most of what a chip takes: once for each chip.
fn hanging(d: &Design, runs: &[SimReport], out: &mut Diags) {
    let mut chips: BTreeMap<PartId, (&SimReport, BTreeSet<PinRef>)> = BTreeMap::new();
    for r in runs {
        for pin in r.nodes.iter().flat_map(|n| &n.hanging) {
            chips.entry(pin.part).or_insert_with(|| (r, BTreeSet::new())).1.insert(*pin);
        }
    }
    for (part, (r, pins)) in chips {
        let names: Vec<String> = pins.iter().map(|p| d.pin_path(*p)).collect();
        let (hang, them) = if names.len() == 1 { ("hangs", "it") } else { ("hang", "them") };
        let text = format!(
            "{} {hang} between the levels while the chip is in deep sleep in `{}`, and the input takes current all the time",
            names.join(", "),
            r.scenario
        );
        out.push(
            Diag::warning("S031", text)
                .at_opt(d.parts[part].origin.as_ref())
                .about(d.parts[part].path.clone())
                .help(format!("give {them} a pull before the chip sleeps: hal_pin_mode(.., HAL_IN_PULLDOWN); or HAL_ANALOG, which switches the input off"))
                .data(serde_json::json!({ "scenario": r.scenario, "pins": names })),
        );
    }
}

/// The mean over a second from which on a switched current counts as one that heats something.
const HEATS_AMPS: f64 = 0.5;

/// And one through a coil: a small relay takes 20 mA, and what a valve or a lock lets pass has nothing to do with that.
const PULLS_AMPS: f64 = 0.01;

/// A device that moves or heats something, and no watchdog that ends it when the firmware hangs.
fn unwatched(d: &Design, runs: &[SimReport], out: &mut Diags) {
    let nodes = || runs.iter().flat_map(|r| &r.nodes);
    let mut firmware = nodes().flat_map(|n| &n.firmware).peekable();
    if firmware.peek().is_none() || firmware.any(|f| f.watched) {
        return;
    }
    // A chip that wants to hear from the program again and again has a pin of this name.
    let supervised = |p: &Part| d.defs[p.def].pins.iter().zip(&p.pins).any(|(x, net)| x.name == "WDI" && net.is_some());
    if d.parts.iter().any(supervised) {
        return;
    }
    let held: BTreeSet<NetId> = nodes()
        .flat_map(|n| &n.pins)
        .filter(|s| s.held && d.def(s.pin.part).class == PartClass::Mcu)
        .filter_map(|s| d.parts[s.pin.part].pins[s.pin.pin])
        .collect();
    let ways = steady_ways(d);
    let ordered = |net: NetId| {
        let (mut reached, mut todo) = (BTreeSet::from([net]), vec![net]);
        while let Some(n) = todo.pop() {
            if held.contains(&n) {
                return true;
            }
            // What is beyond a supply is not steered through it.
            if d.nets[n].kind == NetKind::Signal {
                todo.extend(ways.get(&n).into_iter().flatten().filter(|n| reached.insert(**n)));
            }
        }
        false
    };
    let amps = |id: PartId| {
        let of = |n: &NodeReport| n.busy.iter().map(|b| b[id]).fold(n.parts[id].avg_amps, f64::max);
        nodes().map(of).fold(0.0, f64::max)
    };
    // Nets from which a diode leads to a supply: it is there for the current of a coil that is switched off.
    let elements = || d.parts.iter().flat_map(|p| p.elements.iter().map(move |e| (p, e)));
    let net = |p: &Part, n: &Node| if let Node::Pin(i) = n { p.pins[*i] } else { None };
    let coils: BTreeSet<NetId> = elements()
        .filter(|(_, e)| e.kind == ElementKind::Diode)
        .filter_map(|(p, e)| Some((net(p, &e.nodes[0])?, net(p, &e.nodes[1])?)))
        .filter(|&(from, to)| d.nets[from].kind == NetKind::Signal && d.nets[to].kind == NetKind::Power)
        .map(|(from, _)| from)
        .collect();
    let does = |id: PartId, p: &Part| -> Option<String> {
        use ElementKind::*;
        let has = |kinds: &[ElementKind]| p.elements.iter().any(|e| kinds.contains(&e.kind));
        let def = d.def(id);
        if matches!(def.class, PartClass::Motor | PartClass::Servo) || has(&[Dcmotor, Pmsm]) {
            return Some("moves".into());
        }
        if def.class == PartClass::Relay || has(&[Switch]) && has(&[Inductor]) && def.class == PartClass::Switch {
            return Some("switches a load".into());
        }
        let mut steered = p.elements.iter().filter(|e| matches!(e.kind, Nmos | Pmos | Npn | Pnp));
        let coil = steered.clone().any(|e| net(p, &e.nodes[0]).is_some_and(|n| coils.contains(&n)));
        let most = amps(id);
        let counts = def.class == PartClass::Transistor && most >= if coil { PULLS_AMPS } else { HEATS_AMPS };
        (counts && steered.any(|e| net(p, &e.nodes[1]).is_some_and(ordered)))
            .then(|| format!("switches {}{}", format_si(most, Unit::Ampere), if coil { " through a coil" } else { "" }))
    };
    let Some((part, what)) = d.parts.iter().enumerate().find_map(|(id, p)| Some((p, does(id, p)?))) else { return };
    out.push(
        Diag::note("S018", format!("no watchdog runs, and `{}` {what}: it goes on when the firmware hangs", part.path))
            .at_opt(part.origin.as_ref())
            .about(part.path.clone())
            .help("call `hal_watchdog_start(ms)` once and `hal_watchdog_feed()` where the main loop comes by"),
    );
}

/// Nets that a steady current can join, whatever switches and transistors do. Nodes inside parts are left
/// out, and what leads there counts as leading from pin to pin.
fn steady_ways(d: &Design) -> BTreeMap<NetId, BTreeSet<NetId>> {
    let mut ways: BTreeMap<NetId, BTreeSet<NetId>> = BTreeMap::new();
    for p in &d.parts {
        let mut groups: Vec<Vec<&Node>> = Vec::new();
        for e in &p.elements {
            use ElementKind::*;
            if matches!(e.kind, Capacitor | Switch | Nmos | Pmos | Npn | Pnp) {
                continue;
            }
            let mut joined: Vec<&Node> = e.nodes.iter().collect();
            groups.retain(|g| {
                let apart = !g.iter().any(|n| joined.contains(n));
                if !apart {
                    joined.extend(g);
                }
                apart
            });
            groups.push(joined);
        }
        for g in groups {
            let nets: BTreeSet<NetId> = g.iter().filter_map(|n| if let Node::Pin(i) = n { p.pins[*i] } else { None }).collect();
            for &a in &nets {
                ways.entry(a).or_default().extend(nets.iter().filter(|b| **b != a));
            }
        }
    }
    ways
}

/// A chip that its watchdog resets, and nothing in the scenario that waits for what comes after it.
fn bitten(d: &Design, r: &SimReport, out: &mut Diags) {
    // Only an expected text says `at`: other promises hold through a reset as well as without one.
    let told = r.checks.iter().filter(|c| c.passed && c.measured.starts_with("at ")).filter_map(|c| c.at).fold(0.0, f64::max);
    for f in r.nodes.iter().flat_map(|n| &n.firmware) {
        let known = &f.bitten[..BITES_TOLD.min(f.bites as usize)];
        let Some(&last) = known.last().filter(|last| **last > told) else { continue };
        let mut when = known.iter().map(|t| format_si(*t, Unit::Second)).collect::<Vec<_>>().join(", ");
        if f.bites as usize > known.len() {
            let first = known[..BITES_TOLD - 1].iter().map(|t| format_si(*t, Unit::Second)).collect::<Vec<_>>().join(", ");
            when = format!("{first} .. {}, {} times in all", format_si(last, Unit::Second), f.bites);
        }
        let part = &d.parts[f.chip];
        out.push(
            Diag::warning("S024", format!("{} was reset by its watchdog in `{}` at {when}", part.path, r.scenario))
                .at_opt(part.origin.as_ref())
                .about(part.path.clone())
                .help(
                    "the program hung or slept longer than the watchdog waits; if that is meant, expect a text that comes after the reset",
                )
                .data(serde_json::json!({ "scenario": r.scenario, "count": f.bites, "at": known })),
        );
    }
}

/// A program that comes to its rest much later than it is used to: whatever its loop looks after waits as long.
fn restless(d: &Design, runs: &[SimReport], out: &mut Diags) {
    /// Shorter ones hurt only who promises something faster.
    const LONG: f64 = 10e-3;
    const MANY: f64 = 10.0;
    for (chip, part) in d.parts.iter().enumerate() {
        let hangs = |s: &str| {
            let all = d.stories().filter(|x| x.name == s).flat_map(|x| &x.steps);
            all.into_iter().any(|x| matches!(x.action, Action::Hang { part } if part == chip))
        };
        let late = runs.iter().filter(|r| !hangs(&r.scenario)).flat_map(|r| {
            let of = r.nodes.iter().flat_map(|n| &n.firmware).filter(|f| f.chip == chip);
            of.map(move |f| (r, f.restless)).filter(|(_, l)| l.longest >= LONG && l.other > 0.0 && l.longest >= MANY * l.other)
        });
        let Some((r, l)) = late.max_by(|a, b| a.1.longest.total_cmp(&b.1.longest)) else { continue };
        let time = |t: f64| format_si(t, Unit::Second);
        let often = if l.times > 1 { format!(", {} times about so long", l.times) } else { String::new() };
        out.push(
            Diag::note(
                "S046",
                format!(
                    "{} goes {} without a rest in `{}`, from {} on{often}, and else at most {}",
                    part.path,
                    time(l.longest),
                    r.scenario,
                    time(l.at),
                    time(l.other)
                ),
            )
            .at_opt(part.origin.as_ref())
            .about(part.path.clone())
            .help("whatever its loop looks after has waited as long; cut the work into pieces with `hal_idle()` between them, or let an interrupt do what cannot wait")
            .data(serde_json::json!({ "scenario": r.scenario, "seconds": l.longest, "at": l.at, "times": l.times, "else": l.other })),
        );
    }
}

/// Gates that nothing holds while their transistor conducts, or for long while it has something to switch.
fn loose(d: &Design, runs: &[SimReport], out: &mut Diags) {
    /// A driver that wakes up needs a few milliseconds. Whoever conducts meanwhile does harm at once.
    const CONDUCTS: f64 = 1e-3;
    const WAITS: f64 = 0.1;
    /// Less from drain to source is a transistor without a supply, V.
    const LIVE: f64 = 1.0;
    let mut worst: BTreeMap<PartId, (Loose, &SimReport)> = BTreeMap::new();
    for (r, n) in runs.iter().flat_map(|r| r.nodes.iter().map(move |n| (r, n))) {
        for (part, l) in n.parts.iter().enumerate().filter_map(|(i, p)| Some((i, p.loose?))) {
            let counts = if l.on { l.seconds >= CONDUCTS } else { l.seconds >= WAITS && l.across.abs() >= LIVE };
            let more = |w: &Loose| (l.on, l.seconds) > (w.on, w.seconds);
            if counts && worst.get(&part).is_none_or(|(w, _)| more(w)) {
                worst.insert(part, (l, r));
            }
        }
    }
    for (part, (l, r)) in worst {
        let p = &d.parts[part];
        let gate = p.elements.iter().filter(|e| matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos));
        let net = gate.filter_map(|e| if let Node::Pin(i) = e.nodes[1] { p.pins[i] } else { None }).next();
        let net = net.map_or_else(|| "its gate".into(), |n| d.nets[n].name.clone());
        let [from, lasted] = [l.from, l.seconds].map(|t| format_si(t, Unit::Second));
        let stays = if l.on {
            format!("and it goes on conducting with {} there", format_si(l.volts, Unit::Volt))
        } else {
            "whatever comes near switches it".into()
        };
        out.push(
            Diag::warning(
                "S027",
                format!("nothing holds {net} at the gate of {} from {from} of `{}` on for {lasted}, {stays}", p.path, r.scenario),
            )
            .at_opt(p.origin.as_ref())
            .about(p.path.clone())
            .help("a gate keeps its charge when its driver lets go: put a resistor of 10k to 100k from it to the source of the transistor")
            .data(serde_json::json!({
                "net": net, "from": l.from, "seconds": l.seconds, "volts": l.volts, "conducts": l.on, "scenario": r.scenario
            })),
        );
    }
}

/// Pins that read a few millivolts and do not say how finely, so that nobody has computed their nets better than others.
fn untold(d: &Design, runs: &[SimReport], out: &mut Diags) {
    /// What a net is off by when it counts as settled, and what a difference of so many of them is off by, V.
    const OFF: f64 = 10e-6;
    const FEW: f64 = 500.0 * OFF;
    /// What two nets may differ by that are the same to the part, V.
    const NOTHING: f64 = 1e-6;
    let resolves = |net: NetId| {
        let on = |(p, i): (PartId, usize)| d.parts[p].pins[i] == Some(net) && d.def(p).pins[i].resolution.is_some();
        (0..d.parts.len()).flat_map(|p| (0..d.parts[p].pins.len()).map(move |i| (p, i))).any(on)
    };
    // A converter hears and answers on digital pins; an amplifier does not.
    let tells = |def: &PartDef| {
        let any = |kinds: &[PinKind]| def.pins.iter().any(|p| kinds.contains(&p.kind));
        any(&[PinKind::Input, PinKind::Bidir]) && any(&[PinKind::Output, PinKind::OpenDrain, PinKind::Bidir])
    };
    // What the part puts out itself it only reads back.
    let feeds = |p: PinRef| {
        let out = |kind| match kind {
            ElementKind::Supply => Some(0),
            ElementKind::Ldo => Some(1),
            ElementKind::Opamp | ElementKind::Sense => Some(2),
            _ => None,
        };
        d.parts[p.part].elements.iter().any(|e| out(e.kind).is_some_and(|i: usize| e.nodes[i] == Node::Pin(p.pin)))
    };
    // Two pins that happen to have the same voltage, such as the phases of a motor that rests, are no difference that a part
    // measures. Those are named for it: INP and INN, T+ and T-, AIN0 and AIN1.
    let halves = |a: &PinDef, b: &PinDef| {
        let (a, b) = (a.name.as_bytes(), b.name.as_bytes());
        let mut apart = a.iter().zip(b).filter(|(x, y)| x != y);
        let named = |x: u8, y: u8| {
            x.is_ascii_digit() && y.is_ascii_digit() || matches!((x, y), (b'P', b'N') | (b'N', b'P') | (b'+', b'-') | (b'-', b'+'))
        };
        a.len() == b.len() && apart.next().is_some_and(|(x, y)| named(*x, *y)) && apart.next().is_none()
    };
    let pair = |a: PinRef, b: PinRef| halves(&d.def(a.part).pins[a.pin], &d.def(b.part).pins[b.pin]);
    // The net of an input that measures, if nobody has it computed finely.
    let coarse = |p: PinRef| {
        let net = d.parts[p.part].pins[p.pin]?;
        let measures = d.def(p.part).pins[p.pin].kind == PinKind::Analog && d.nets[net].kind == NetKind::Signal;
        let half = || d.def(p.part).pins.iter().any(|q| q.kind == PinKind::Analog && halves(&d.def(p.part).pins[p.pin], q));
        let measures = measures && tells(d.def(p.part)) && half() && !feeds(p);
        (measures && !resolves(net)).then_some(net)
    };
    let mut most: BTreeMap<PinRef, (Read, &SimReport)> = BTreeMap::new();
    for r in runs {
        for (pin, read) in r.nodes.iter().flat_map(|n| &n.pins).filter_map(|s| Some((s.pin, s.read?))) {
            if most.get(&pin).is_none_or(|(m, _)| read.apart > m.apart) {
                most.insert(pin, (read, r));
            }
        }
    }
    let mut told = BTreeSet::new();
    for (&pin, (read, r)) in &most {
        if !(NOTHING..FEW).contains(&read.apart)
            || told.contains(&pin)
            || coarse(pin).is_none()
            || read.from.is_some_and(|p| coarse(p).is_none() || !pair(pin, p))
        {
            continue;
        }
        told.extend(read.from);
        let path = d.pin_path(pin);
        let from = read.from.map_or("ground".to_string(), |p| d.pin_path(p));
        let [volts, off] = [read.apart, OFF].map(|v| format_si(v, Unit::Volt));
        out.push(
            Diag::warning(
                "S039",
                format!("{path} never measures more than {volts} against {from}, as in `{}`, and does not say how finely: the simulation only computes these nets to some {off}", r.scenario),
            )
            .at_opt(d.parts[pin.part].origin.as_ref())
            .about(path)
            .help(format!(
                "write `resolution` behind such pins of {}: one step at the largest gain, or the noise if that is more, for example `resolution 100nV`; until then do not believe what this part measures",
                d.def(pin.part).name
            ))
            .data(serde_json::json!({ "volts": read.apart, "from": from, "scenario": r.scenario })),
        );
    }
}

/// Transistors one above the other that conduct together again and again, in the run in which that
/// makes the most heat.
fn crossed(d: &Design, runs: &[SimReport], out: &mut Diags) {
    /// A pair that is switched for the first time may do so a few times, and what makes less heat than this
    /// does no harm, W.
    const FIRST: u64 = 10;
    const HARMLESS: f64 = 10e-3;
    let mut worst: BTreeMap<PartId, (Together, &SimReport)> = BTreeMap::new();
    for (r, n) in runs.iter().flat_map(|r| r.nodes.iter().map(move |n| (r, n))) {
        for (part, t) in n.parts.iter().enumerate().filter_map(|(i, p)| Some((i, p.together?))) {
            if t.times > FIRST && t.watts > HARMLESS && worst.get(&part).is_none_or(|(w, _)| t.watts > w.watts) {
                worst.insert(part, (t, r));
            }
        }
    }
    for (part, (t, r)) in worst {
        let (high, low) = (&d.parts[part], &d.parts[t.with].path);
        let who =
            if part == t.with { format!("both transistors of {low} conducted") } else { format!("{} and {low} conducted", high.path) };
        let [amps, watts] = [(t.amps, Unit::Ampere), (t.watts, Unit::Watt)].map(|(v, u)| format_si(v, u));
        let lasted = format_si(t.seconds, Unit::Second);
        out.push(
            Diag::warning(
                "S028",
                format!("{who} together {} times in `{}`, for up to {lasted} with {amps} from the supply to ground", t.times, r.scenario),
            )
            .at_opt(high.origin.as_ref())
            .about(high.path.clone())
            .help(format!(
                "{watts} on the average become heat in them and are missing at the load: switch one off longer before the other one comes on, or \
                 discharge its gate faster"
            ))
            .data(serde_json::json!({
                "lower": low, "times": t.times, "seconds": t.seconds, "amps": t.amps, "watts": t.watts, "scenario": r.scenario
            })),
        );
    }
}

/// Outputs that drive a net against each other, in the run in which that takes longest.
fn fights(d: &Design, runs: &[SimReport], out: &mut Diags) {
    /// Whoever does it for less in a whole run has only been slow to let go, s.
    const SLOW: f64 = 5e-6;
    let mut worst: BTreeMap<NetId, (Fight, &SimReport)> = BTreeMap::new();
    for (r, n) in runs.iter().flat_map(|r| r.nodes.iter().map(move |n| (r, n))) {
        for (net, f) in n.nets.iter().enumerate().filter_map(|(i, n)| Some((i, n.fight?))) {
            if f.seconds > SLOW && worst.get(&net).is_none_or(|(w, _)| f.seconds > w.seconds) {
                worst.insert(net, (f, r));
            }
        }
    }
    for (net, (f, r)) in worst {
        let name = |p: PinRef| format!("{}.{}", d.parts[p.part].path, d.def(p.part).pins[p.pin].name);
        let (high, low, net) = (name(f.high), name(f.low), &d.nets[net].name);
        let [seconds, longest, from] = [f.seconds, f.longest, f.from.max(0.0)].map(|s| format_si(s, Unit::Second));
        let often = if f.times == 1 {
            format!("for {seconds} from {from} on")
        } else {
            format!("{} times, {seconds} in all, the longest time for {longest} from {from} on", f.times)
        };
        out.push(
            Diag::warning(
                "S037",
                format!(
                    "{high} drives {net} high and {low} drives it low at the same time in `{}`: {often}; {} flow from one to the other and leave {} there",
                    r.scenario,
                    format_si(f.amps, Unit::Ampere),
                    format_si(f.volts, Unit::Volt)
                ),
            )
            .at_opt(d.parts[f.high.part].origin.as_ref())
            .about(net.clone())
            .help(
                "only one output may drive a net at a time: let the others go first (chip select, output enable, direction of the pin), take \
                 open-drain outputs with a resistor to the supply, or give each its own net",
            )
            .data(serde_json::json!({
                "net": net, "high": high, "low": low, "times": f.times, "seconds": f.seconds, "longest": f.longest, "from": f.from,
                "volts": f.volts, "amps": f.amps, "scenario": r.scenario
            })),
        );
    }
}

/// Pins that tell less apart than the simulation knows of their nets. As long as the supply rests, it
/// knows all of it.
fn too_fine(d: &Design, runs: &[SimReport], out: &mut Diags) {
    /// V by which a supply that rests is seen to move.
    const RESTS: f64 = 100e-6;
    let moves = |rail: NetId| {
        let nets = runs.iter().flat_map(|r| r.nodes.iter().filter_map(move |n| n.nets.get(rail).map(|s| (s, r))));
        let mut far = nets.map(|(s, r)| (s.settled_max_volts - s.settled_min_volts, r)).filter(|(far, _)| *far > RESTS);
        far.next().map(|(_, r)| r)
    };
    let mut told = BTreeSet::new();
    for f in crate::circuit::followers(d) {
        let Some(r) = moves(f.rail) else { continue };
        if !told.insert(f.pin) {
            continue;
        }
        let path = d.pin_path(f.pin);
        let [off, fine] = [f.volts, f.resolution].map(|v| format_si(v, Unit::Volt));
        let rail = &d.nets[f.rail].name;
        out.push(
            Diag::warning("S025", format!("{path} tells {fine} apart, and its net is only computed to {off} while {rail} moves, as in `{}`", r.scenario))
                .at_opt(d.parts[f.pin.part].origin.as_ref())
                .about(path)
                .help(format!(
                    "do not believe the last digits that `nihilo sim` shows; measure against a reference that does not move, or in proportion to {rail}"
                ))
                .data(serde_json::json!({ "resolution": f.resolution, "volts": f.volts, "supply": rail, "scenario": r.scenario })),
        );
    }
}

/// So long after its start a chip still lets a debugger in: programs and people get the probe through in this time, seconds.
const TIME_TO_CONNECT: f64 = 1.0;

/// Pins of the debugger that firmware needs for something else right after its start. The first program gets into the
/// chip, the second does not.
fn undebugged(d: &Design, runs: &[SimReport], out: &mut Diags) {
    let mut soonest: BTreeMap<PinRef, (f64, &SimReport)> = BTreeMap::new();
    for (u, r) in runs.iter().flat_map(|r| r.nodes.iter().flat_map(move |n| n.undebugged.iter().map(move |u| (u, r)))) {
        let seen = soonest.entry(u.pin).or_insert((u.after, r));
        if u.after < seen.0 {
            *seen = (u.after, r);
        }
    }
    for (pin, (after, r)) in soonest.into_iter().filter(|(_, (after, _))| *after < TIME_TO_CONNECT) {
        let path = d.pin_path(pin);
        let used = d.functions.iter().find(|f| f.part == pin.part && f.pins.iter().any(|(_, p)| *p == pin.pin));
        let what = used.map_or(String::new(), |f| format!(" for `{}`", f.label));
        let text = format!(
            "the firmware takes {path} away from the debugger{what}, {} after its start: a second program will not get into the chip in the usual way",
            format_si(after, Unit::Second)
        );
        let help = "use another pin, or let the firmware wait for a second before it takes this one; otherwise the probe has to hold the chip in reset while it connects, so its reset pin must be within reach";
        out.push(
            Diag::warning("S035", text)
                .at_opt(used.and_then(|f| f.origin.as_ref()).or(d.parts[pin.part].origin.as_ref()))
                .about(path)
                .help(help)
                .data(serde_json::json!({ "scenario": r.scenario, "after": after, "function": used.map(|f| &f.label) })),
        );
    }
}

/// What makes this pin of a function work: a bus has a call that begins it, and `hal_pin_mode()` would take the pin away from it.
fn begins(f: Option<&PinFunction>, pin: usize) -> String {
    let output = || "make it one before: hal_pin_mode(.., HAL_OUT)".to_string();
    let Some(f) = f else { return output() };
    let name = format!("BOARD_{}", macro_name(&f.label));
    let (call, more) = match f.interface {
        // Whoever talks to the part switches its select line.
        Interface::Spi if f.pins.iter().any(|(role, p)| *p == pin && role == "cs") => return output(),
        Interface::I2c => (format!("hal_i2c_init({name}, 400000)"), ""),
        Interface::Spi => (format!("hal_spi_init({name}, 1000000, 0)"), ", with the clock and the mode of the part"),
        Interface::Uart => (format!("hal_uart_init({name}, 115200)"), ", with the rate of the other side"),
        Interface::Half => (format!("hal_half_init({name}, 1000000, HAL_NO_PIN)"), ", with the rate of the other side"),
        Interface::Can => (format!("hal_can_init({name}, 500000, 0)"), ", with the rate of the bus"),
        Interface::I2s => (format!("hal_i2s_init({name}, 48000)"), ", with the rate of the sound"),
        _ => return output(),
    };
    format!("nobody has begun `{}`: call {call} before anything goes over it{more}", f.label)
}

/// Pins to which firmware gives levels and that it has never made outputs.
fn unseen(d: &Design, runs: &[SimReport], out: &mut Diags) {
    let mut first: BTreeMap<PinRef, (f64, &SimReport)> = BTreeMap::new();
    for (u, r) in runs.iter().flat_map(|r| r.nodes.iter().flat_map(move |n| n.unseen.iter().map(move |u| (u, r)))) {
        first.entry(u.pin).or_insert((u.after, r));
    }
    for (pin, (after, r)) in first {
        let path = d.pin_path(pin);
        let used = d.functions.iter().find(|f| f.part == pin.part && f.pins.iter().any(|(_, p)| *p == pin.pin));
        let text = format!(
            "the firmware switches {path}{} first {} after its start, but the pin is no output: nothing happens there",
            used.map_or(String::new(), |f| format!(", `{}`,", f.label)),
            format_si(after, Unit::Second)
        );
        out.push(
            Diag::warning("S047", text)
                .at_opt(used.and_then(|f| f.origin.as_ref()).or(d.parts[pin.part].origin.as_ref()))
                .about(path)
                .help(begins(used, pin.pin))
                .data(serde_json::json!({ "scenario": r.scenario, "after": after, "function": used.map(|f| &f.label) })),
        );
    }
}

const YEAR: f64 = 365.0 * 86400.0;

/// How often the same memory is written, in seconds, if that goes on by itself: four times as evenly as a clock, the last of them
/// a moment ago, and nothing has happened to the device since the first.
fn rhythm(d: &Design, r: &SimReport, node: usize, w: &Wear) -> Option<f64> {
    let gaps = [w.last[1] - w.last[0], w.last[2] - w.last[1], w.last[3] - w.last[2]];
    let (least, most) = (gaps.iter().copied().fold(f64::INFINITY, f64::min), gaps.iter().copied().fold(0.0, f64::max));
    let even = w.times >= 4 && least > 0.0 && most <= 1.5 * least && r.seconds - w.last[3] <= 1.5 * most;
    let ends = |s: &Step| match s.action {
        Action::Set { over, .. } | Action::Ambient { over, .. } => s.at + over,
        Action::Pulse { hold, .. } => s.at + hold,
        _ => s.at,
    };
    let steps = d.stories().filter(|s| s.name == r.scenario).flat_map(|s| &s.steps);
    let touched = steps.filter(|s| s.node.is_none_or(|n| n == node)).any(|s| ends(s) > w.last[0]);
    (even && !touched).then_some((w.last[3] - w.last[0]) / 3.0)
}

/// Memory that would not last for a year.
fn worn(d: &Design, runs: &[SimReport], out: &mut Diags) {
    let mut worst: BTreeMap<PartId, (f64, &Wear, &SimReport)> = BTreeMap::new();
    for r in runs {
        for (node, n) in r.nodes.iter().enumerate() {
            for w in &n.worn {
                let Some(every) = rhythm(d, r, node, w).filter(|every| every * w.cycles < YEAR) else { continue };
                let seen = worst.entry(w.part).or_insert((every, w, r));
                if every * w.cycles < seen.0 * seen.1.cycles {
                    *seen = (every, w, r);
                }
            }
        }
    }
    for (part, (every, w, r)) in worst {
        let path = &d.parts[part].path;
        let life = every * w.cycles;
        let long = if life < 2.0 * 86400.0 { format!("{:.1} hours", life / 3600.0) } else { format!("{:.0} days", life / 86400.0) };
        let place = if w.bytes == 1 { format!("0x{:x}", w.at) } else { format!("0x{:x} to 0x{:x}", w.at, w.at + (w.bytes - 1)) };
        let text = format!(
            "the memory of `{path}` at {place} is written every {} in `{}`, and that goes on: worn out after {long}, for its datasheet promises {} times",
            format_si(every, Unit::Second),
            r.scenario,
            w.cycles
        );
        let help = format!(
            "write only what has changed, and gather it; for a year it may be every {} at most, or each time at another place",
            format_si(YEAR / w.cycles, Unit::Second)
        );
        out.push(
            Diag::warning("S036", text)
                .at_opt(d.parts[part].origin.as_ref())
                .about(path)
                .help(help)
                .data(serde_json::json!({ "scenario": r.scenario, "at": w.at, "bytes": w.bytes, "every": every, "cycles": w.cycles, "seconds": life })),
        );
    }
}

/// Inputs whose level nothing guarantees. One that is tied to a supply of its own chip comes and goes with that.
fn doubts(d: &Design, runs: &[SimReport], out: &mut Diags) {
    let mut worst: BTreeMap<PinRef, (u64, &SimReport)> = BTreeMap::new();
    for (s, r) in runs.iter().flat_map(|r| r.nodes.iter().flat_map(move |n| n.pins.iter().map(move |s| (s, r)))) {
        let seen = worst.entry(s.pin).or_insert((0, r));
        if s.doubtful > seen.0 {
            *seen = (s.doubtful, r);
        }
    }
    let powers = |net: NetId, part: PartId| d.pins_on(net).any(|(r, def)| r.part == part && def.kind == PinKind::PowerIn);
    let looks = |pin: &PinRef| d.def(pin.part).listens(pin.pin);
    worst.retain(|pin, _| looks(pin) && !d.parts[pin.part].pins[pin.pin].is_some_and(|net| powers(net, pin.part)));
    for (pin, (count, r)) in worst.into_iter().filter(|(_, (count, _))| *count > 0) {
        let path = d.pin_path(pin);
        let text = format!("{path} left the guaranteed level {count} times in `{}` without switching", r.scenario);
        out.push(
            Diag::warning("S006", text)
                .at_opt(d.parts[pin.part].origin.as_ref())
                .about(path)
                .help("another chip of the same type may switch there: filter the signal or drive it harder")
                .data(serde_json::json!({ "scenario": r.scenario, "count": count })),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    fn sample() -> Design {
        let c = compile(&Project::load(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/sentinel").as_ref()).unwrap());
        c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
    }

    /// A run in which nothing happened.
    fn quiet(d: &Design, scenario: &str, nodes: usize) -> SimReport {
        let pins = (d.real_parts())
            .flat_map(|(part, p)| (0..p.pins.len()).filter(move |&i| p.pins[i].is_some()).map(move |pin| PinRef { part, pin }))
            .map(|pin| PinStress {
                pin,
                min_volts: 0.0,
                max_volts: 0.0,
                over_supply_volts: 0.0,
                drive_amps: 0.0,
                clamp_amps: 0.0,
                clamp_coulombs: 0.0,
                clamp_sustained_amps: 0.0,
                doubtful: 0,
                held: true,
                read: None,
            })
            .collect();
        let node = NodeReport { pins, parts: vec![PartStress::default(); d.parts.len()], ..NodeReport::default() };
        SimReport {
            scenario: scenario.into(),
            fidelity: Fidelity::Fast,
            passed: true,
            seconds: 1.0,
            host_seconds: 0.0,
            checks: Vec::new(),
            nodes: vec![node; nodes],
        }
    }

    fn pin<'a>(d: &Design, r: &'a mut SimReport, path: &str) -> &'a mut PinStress {
        r.nodes[0].pins.iter_mut().find(|s| d.pin_path(s.pin) == path).unwrap_or_else(|| panic!("no pin {path}"))
    }

    fn codes(d: &Design, runs: &[SimReport]) -> Vec<String> {
        findings(d, runs).0.into_iter().map(|x| format!("{} {}", x.code, x.subject.join(" "))).collect()
    }

    #[test]
    fn quiet_runs_have_no_findings() {
        let d = sample();
        assert_eq!(codes(&d, &[quiet(&d, "boot", 1), quiet(&d, "relay", 3)]), [""; 0]);
    }

    /// What was there instead, or how to see it.
    #[test]
    fn what_to_look_at() {
        let mut p = nihilo_lang::Project::detached();
        let wanted = ["term \"T=\" by 1s", "term never \"T\"", "color rgb \"#ff0000\"", "volts V 1V..2V"];
        let expects: String = wanted.iter().map(|e| format!("expect {e}\n")).collect();
        let source = format!(
            "use led/ws2812b\nuse world/terminal\ndevice X {{\nnet V 5V\nnet GND ground\nrgb: Ws2812b\nrgb.VDD -- V\nrgb.VSS -- GND
             net LINE\nharness {{\nterm: Terminal\nterm.RX -- LINE\n}}\n}}\nscenario s for 2s {{\n{expects}}}\n"
        );
        p.overlay.insert(p.manifest.device.hardware.clone(), source);
        let c = nihilo_lang::compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let mut r = quiet(&d, "s", 1);
        let missed = |e: &Expect| {
            let text = e.text.clone();
            CheckResult { text, node: 0, passed: false, measured: "nothing".into(), at: None, span: None }
        };
        r.checks = d.scenarios[0].expects.iter().map(missed).collect();
        let told = |r: &SimReport| {
            let missed = findings(&d, std::slice::from_ref(r)).0.into_iter().filter(|x| x.code == "S001");
            missed.map(|x| (x.message, x.help.unwrap())).collect()
        };
        let all: Vec<(String, String)> = told(&r);
        assert_eq!(all[0], ("`s`: expected term \"T=\" by 1s; seen: nothing".to_string(), "`term` received nothing at all".to_string()));
        r.nodes[0].consoles.insert("term".into(), "boot\r\n\tH=4\u{1}\r\n\r\n".into());
        r.fidelity = Fidelity::Exact;
        let helps: Vec<String> = told(&r).into_iter().map(|(_, help): (String, String)| help).collect();
        let line = "the last that `term` received is `H=4\\u{1}`; `nihilo sim s --exact` shows what came before";
        let light = "`nihilo sim s --exact --frames` shows what `rgb` looks like whenever it changes";
        assert_eq!(helps, [line, line, light, "`nihilo sim s --exact --wave V` shows what it does, and when"]);

        // What parts remarked goes with the first promise only, and each remark once.
        let said = |at, text: &str| LogLine { at, part: "rgb".into(), text: text.into(), fault: false };
        let remarks = [said(0.155, "weak"), said(0.2, "weak"), said(0.3, "b"), said(0.4, "c"), said(0.5, "d")];
        r.nodes[0].log = [vec![LogLine { fault: true, ..said(0.1, "broken") }], remarks.to_vec()].concat();
        let helps: Vec<String> = told(&r).into_iter().map(|(_, help): (String, String)| help).collect();
        let first = "rgb said at 155ms: weak; rgb said at 300ms: b; rgb said at 400ms: c; and 1 more";
        assert_eq!(helps[0], format!("{line}; {first}"));
        assert_eq!(helps[1], line);

        // One that says a lot, and has nothing to do with the promise, does not hide the one that is asked about.
        r.nodes[0].log.push(LogLine { part: "term".into(), ..said(0.6, "too fast") });
        let helps: Vec<String> = told(&r).into_iter().map(|(_, help): (String, String)| help).collect();
        let first = "rgb said at 155ms: weak; rgb said at 300ms: b; term said at 600ms: too fast; and 2 more";
        assert_eq!(helps[0], format!("{line}; {first}"));
    }

    #[test]
    fn ends_of_lines() {
        assert_eq!(ending(&"é".repeat(100)), "é".repeat(100));
        assert_eq!(ending(&format!("x{}", "é".repeat(100))), format!("..{}", "é".repeat(100)));
    }

    #[test]
    fn promises_and_faults() {
        let d = sample();
        let mut r = quiet(&d, "relay", 3);
        let check = |passed| CheckResult {
            text: "term \"T=\" by 1s".into(),
            node: 2,
            passed,
            measured: "nothing".into(),
            at: Some(1.0),
            span: d.scenarios[0].origin.clone(),
        };
        r.checks = vec![check(true), check(false)];
        let line = |at, fault| LogLine { at, part: "oled".into(), text: "write before power-up".into(), fault };
        r.nodes[1].log = vec![line(0.1, false), line(0.2, true), line(0.3, true)];
        let found = findings(&d, &[r]);
        let text: Vec<&str> = found.0.iter().map(|x| x.message.as_str()).collect();
        assert_eq!(
            text,
            [
                "`relay`, node 2: expected term \"T=\" by 1s; seen: nothing",
                "`relay`, node 1: oled at 200ms: write before power-up (2 times)",
            ]
        );
        assert!(found.0.iter().all(|x| x.span.is_some()));
    }

    /// Each rating just kept, then just broken.
    #[test]
    fn ratings() {
        let d = sample();
        let part = |path: &str| d.part_by_path(path).unwrap();
        let limit = |path: &str, name: &str| d.def(part(path)).pins[d.def(part(path)).pin(name).unwrap()].absolute.unwrap();
        let try_pin = |path: &str, change: &dyn Fn(&mut PinStress)| {
            let mut r = quiet(&d, "boot", 1);
            change(pin(&d, &mut r, path));
            codes(&d, &[r])
        };
        let vdd = limit("mcu", "VDD");
        assert_eq!(try_pin("mcu.VDD", &|s| s.max_volts = vdd.max), [""; 0]);
        assert_eq!(try_pin("mcu.VDD", &|s| s.max_volts = vdd.max + 0.05), ["S003 mcu.VDD"]);
        assert_eq!(try_pin("mcu.VDD", &|s| s.min_volts = vdd.min - 0.05), ["S003 mcu.VDD"]);
        // The protection of a signal pin takes over below ground.
        assert_eq!(try_pin("env.SDA", &|s| s.min_volts = -1.0), [""; 0]);
        assert_eq!(try_pin("env.SDA", &|s| s.clamp_sustained_amps = 0.0049), [""; 0]);
        assert_eq!(try_pin("env.SDA", &|s| s.clamp_sustained_amps = 0.2), ["S003 env.SDA"]);

        // From above the supply it feeds the part.
        let above = |amps: f64, seconds: f64| {
            move |s: &mut PinStress| {
                (s.clamp_sustained_amps, s.clamp_coulombs, s.over_supply_volts) = (amps, amps * seconds, 0.5);
            }
        };
        assert_eq!(try_pin("env.SDA", &above(9e-4, 1.0)), [""; 0]);
        assert_eq!(try_pin("env.SDA", &above(2e-3, 0.01)), [""; 0]);
        assert_eq!(try_pin("env.SDA", &above(4e-3, 0.09)), [""; 0]);
        assert_eq!(try_pin("env.SDA", &above(2e-3, 0.11)), ["S016 env.SDA"]);

        let try_part = |path: &str, change: &dyn Fn(&mut PartStress)| {
            let mut r = quiet(&d, "boot", 1);
            change(&mut r.nodes[0].parts[part(path)]);
            codes(&d, &[r])
        };
        let watts = d.def(part("rled")).ratings.watts.unwrap();
        assert_eq!(try_part("rled", &|s| s.avg_watts = watts), [""; 0]);
        assert_eq!(try_part("rled", &|s| s.avg_watts = watts * 1.01), ["S003 rled"]);
        // A capacitor's rating is that of the piece that was chosen.
        let volts = d.parts[part("cs")].params["volts"].value;
        assert_eq!(try_part("cs", &|s| s.peak_volts = volts), [""; 0]);
        assert_eq!(try_part("cs", &|s| s.peak_volts = volts * 1.01), ["S003 cs"]);
        // 50 C outside and 100 C/W or so inside.
        let r = &d.def(part("usb.ldo")).ratings;
        let hot = (r.junction_c.unwrap().max - 50.0) / r.theta_ja.unwrap();
        assert_eq!(try_part("usb.ldo", &|s| s.avg_watts = hot), [""; 0]);
        assert_eq!(try_part("usb.ldo", &|s| s.avg_watts = hot * 1.01), ["S003 usb.ldo"]);
    }

    /// A regulator that its package alone cannot cool, over 30 mm of a housing.
    #[test]
    fn a_heat_sink_counts() {
        let mut d = sample();
        let part = d.part_by_path("usb.ldo").unwrap();
        let r = d.def(part).ratings.clone();
        let mut run = quiet(&d, "boot", 1);
        let watts = 1.3 * (r.junction_c.unwrap().max - d.limits.ambient_c.max) / r.theta_ja.unwrap();
        run.nodes[0].parts[part].avg_watts = watts;
        let found = |d: &Design| -> Vec<(String, Severity)> {
            findings(d, std::slice::from_ref(&run)).0.into_iter().map(|x| (x.code, x.severity)).collect()
        };
        // More heat than it is made for, and a chip that is too warm.
        assert_eq!(found(&d), [("S003".to_string(), Severity::Error), ("S003".to_string(), Severity::Error)]);
        let sink = |to_air| HeatSink {
            side: Face::Bottom,
            x_mm: 20.0,
            y_mm: 20.0,
            width_mm: 30.0,
            height_mm: 30.0,
            to_air,
            through: 1.0,
            gap: None,
            watts: 0.0,
            stores: 0.0,
        };
        d.board.heatsinks = vec![sink(8.0)];
        assert_eq!(found(&d), [("S003".to_string(), Severity::Warning)]);
        // One that takes nothing away saves nothing.
        d.board.heatsinks = vec![sink(1e5)];
        assert_eq!(found(&d), [("S003".to_string(), Severity::Error)]);
    }

    /// A capacitor whose maker allows no voltage the other way, between a supply and ground.
    #[test]
    fn a_capacitor_with_a_plus() {
        let mut d = sample();
        let part = d.part_by_path("cs").unwrap();
        let id = d.parts[part].def;
        let mut r = quiet(&d, "boot", 1);
        r.nodes[0].nets = vec![NetStress::default(); d.nets.len()];
        let supply = d.parts[part].pins.iter().flatten().copied().find(|n| d.nets[*n].kind != NetKind::Ground).unwrap();
        let plus = d.parts[part].pins.iter().position(|n| *n == Some(supply)).unwrap();
        r.nodes[0].nets[supply] = NetStress { min_volts: -1.5, max_volts: 3.3, ..NetStress::default() };
        let of = |d: &Design, r: &SimReport| overloads(d, &r.nodes[0]).iter().map(Overload::message).collect::<Vec<_>>();
        assert_eq!(of(&d, &r), [""; 0]);
        d.defs[id].needs = vec![Need::Polarity { pins: (plus, 1 - plus), reverse: 0.0 }];
        assert!(of(&d, &r).contains(&"cs: voltage the wrong way round of 1.5V, the limit is 0V".to_string()), "{:?}", of(&d, &r));
        d.defs[id].needs = vec![Need::Polarity { pins: (plus, 1 - plus), reverse: 2.0 }];
        assert_eq!(of(&d, &r), [""; 0]);
    }

    /// A Zener diode of 12 V has more than that across it whenever it does its work, and a capacitor for 12 V never.
    #[test]
    fn a_clamp_is_no_capacitor() {
        let mut d = sample();
        let part = d.part_by_path("dled").unwrap();
        d.parts[part].params.insert("volts".into(), Quantity { value: 12.0, unit: Unit::Volt });
        let id = d.parts[part].def;
        d.defs[id].ratings = Ratings::default();
        let mut r = quiet(&d, "boot", 1);
        r.nodes[0].parts[part].peak_volts = 12.2;
        for (bv, found) in [(0.0, 1), (12.0, 0)] {
            for e in &mut d.parts[part].elements {
                e.params.insert("bv".into(), bv);
            }
            assert_eq!(codes(&d, std::slice::from_ref(&r)).len(), found);
        }
    }

    /// The help tells where it comes from only when it comes with the supply.
    #[test]
    fn inrush_is_called_so() {
        let mut d = sample();
        let part = d.part_by_path("dled").unwrap();
        let id = d.parts[part].def;
        d.defs[id].ratings = Ratings { peak_amps: Some(20.0), ..Ratings::default() };
        let help = |at: f64| {
            let mut r = quiet(&d, "boot", 1);
            r.nodes[0].parts[part].peak_amps = 42.0;
            (r.nodes[0].supply.peak_amps, r.nodes[0].supply.peak_at) = (42.0, at);
            findings(&d, &[r]).0.into_iter().find(|x| x.code == "S003").unwrap().help
        };
        assert!(help(1e-6).is_some_and(|h| h.contains("42A") && h.contains("Adapter")));
        assert_eq!(help(0.1), None);
    }

    /// Half a sine wave as long as in the test, a shorter and a longer one, against `I2√t` by hand: 30 A for 8.3 ms are
    /// 30 A x (8.3 / 0.5)^(1/4) = 60.6 A for 0.5 ms.
    #[test]
    fn short_surges_may_be_higher() {
        let mut d = sample();
        let part = d.part_by_path("dled").unwrap();
        let id = d.parts[part].def;
        d.defs[id].ratings = Ratings { peak_amps: Some(30.0), surge_seconds: Some(8.3e-3), ..Ratings::default() };
        let rs = 0.073;
        for e in &mut d.parts[part].elements {
            e.params.insert("rs".into(), rs);
        }
        let broken = |amps: f64, seconds: f64| {
            let mut r = quiet(&d, "boot", 1);
            r.nodes[0].parts[part] =
                PartStress { peak_amps: amps, burst_joules: rs * amps * amps * seconds / 2.0, ..PartStress::default() };
            !codes(&d, &[r]).is_empty()
        };
        assert_eq!((broken(30.0, 8.3e-3), broken(30.1, 8.3e-3)), (false, true));
        assert_eq!((broken(60.5, 0.5e-3), broken(60.7, 0.5e-3)), (false, true));
        // 30 A x 83^(1/4) = 90.5 A at 0.1 ms, and no more however short it is.
        assert_eq!((broken(90.4, 1e-6), broken(90.7, 1e-6)), (false, true));
        // Nobody looked how long it was.
        assert!(broken(31.0, 0.0));
    }

    /// The same mistake in two runs is one finding, about the worse of them.
    #[test]
    fn worst_of_all_runs() {
        let d = sample();
        let (mut a, mut b) = (quiet(&d, "boot", 1), quiet(&d, "too-hot", 1));
        pin(&d, &mut a, "mcu.VDD").max_volts = 6.0;
        pin(&d, &mut b, "mcu.VDD").max_volts = 9.0;
        let found = findings(&d, &[a, b]);
        assert_eq!(found.0.len(), 1);
        assert!(found.0[0].message.contains("9V") && found.0[0].message.contains("`too-hot`"), "{}", found.0[0].message);
    }

    #[test]
    fn budgets() {
        let d = sample();
        let mut r = quiet(&d, "boot", 1);
        r.nodes[0].supply.avg_amps = 0.25;
        r.nodes[0].firmware = vec![FirmwareUse { ram_bytes: 2048, ram_total: 2048, stack_bytes: 300, ..FirmwareUse::default() }];
        assert_eq!(codes(&d, std::slice::from_ref(&r)), [""; 0]);
        r.nodes[0].supply.second_amps = 0.26;
        let found = findings(&d, std::slice::from_ref(&r));
        assert!(found.0[0].code == "S004" && found.0[0].message.contains("over the worst second"), "{found:?}");
        r.nodes[0].supply.avg_amps = 0.26;
        r.nodes[0].firmware[0].ram_bytes = 2052;
        pin(&d, &mut r, "env.SDA").doubtful = 3;
        assert_eq!(codes(&d, &[r]), ["S004 ", "S005 ", "S006 env.SDA"]);
    }

    #[test]
    fn late_for_its_rest() {
        let mut d = sample();
        let mcu = d.part_by_path("mcu").unwrap();
        let run = |name: &str, longest: f64, times: u64, other: f64| {
            let mut r = quiet(&sample(), name, 1);
            r.nodes[0].firmware =
                vec![FirmwareUse { chip: mcu, restless: Restless { longest, at: 1.55, times, other }, ..FirmwareUse::default() }];
            r
        };
        let found = findings(&d, &[run("boot", 20e-3, 1, 1e-3), run("turn", 0.445, 3, 4e-3)]);
        assert_eq!(found.0.iter().map(|x| &*x.code).collect::<Vec<_>>(), ["S046"]);
        assert_eq!(
            found.0[0].message,
            "mcu goes 445ms without a rest in `turn`, from 1.55s on, 3 times about so long, and else at most 4ms"
        );
        // What it always does, what is soon over, and what has nothing beside it
        for (longest, other) in [(0.4, 0.05), (9e-3, 1e-4), (0.4, 0.0)] {
            assert_eq!(codes(&d, &[run("boot", longest, 1, other)]), [""; 0]);
        }
        d.scenarios[0].steps.push(Step { at: 0.0, node: None, action: Action::Hang { part: mcu } });
        let name = d.scenarios[0].name.clone();
        assert_eq!(codes(&d, &[run(&name, 0.4, 1, 1e-3)]), [""; 0]);
    }

    /// A flag that only pulls down looks at nothing, so a slow supply behind its resistor is no doubt of its own.
    #[test]
    fn a_flag_that_only_pulls_down() {
        let mut d = sample();
        let id = d.part_by_path("env").unwrap();
        let mut r = quiet(&d, "boot", 1);
        pin(&d, &mut r, "env.SDA").doubtful = 3;
        let def = d.parts[id].def;
        d.defs[def].ports.clear();
        for reads in [true, false] {
            let sda = d.defs[def].pins.iter_mut().find(|p| p.name == "SDA").unwrap();
            let level = |ratio| reads.then_some(Threshold { ratio, offset: 0.0 });
            (sda.kind, sda.vih, sda.vil) = (PinKind::OpenDrain, level(0.7), level(0.3));
            let told: &[&str] = if reads { &["S006 env.SDA"] } else { &[] };
            assert_eq!(codes(&d, std::slice::from_ref(&r)), told);
        }
    }

    /// Of its address pin, tied to its own supply, the sensor says nothing when both fall.
    #[test]
    fn an_input_on_its_own_supply() {
        let mut d = sample();
        let at = |d: &Design, name: &str| {
            let id = d.part_by_path("env").unwrap();
            PinRef { part: id, pin: d.def(id).pins.iter().position(|p| p.name == name).unwrap() }
        };
        let (sda, own) = (at(&d, "SDA"), d.supply_net(at(&d, "SDA")).unwrap());
        d.parts[sda.part].pins[sda.pin] = Some(own);
        let mut r = quiet(&d, "boot", 1);
        pin(&d, &mut r, "env.SDA").doubtful = 3;
        assert_eq!(codes(&d, &[r]), [""; 0]);
    }
}
