//! What the numbers mean for the device.

use crate::load::{Over, currents};
use crate::own::feels_the_room;
use crate::pulse::{CHARS_C, Strip};
use crate::rest::Barrel;
use crate::signal::{strictest, weakest};
use crate::spacing::{Cover, FROM_VOLTS, better_mm, least_mm};
use crate::stack::{Foil, foils};
use nihilo_ir::*;
use serde_json::json;
use std::collections::BTreeMap;

/// How far a rise in temperature may be off. Where that much more would break a
/// limit, the limit is close.
const HEAT_ERROR: f64 = 0.25;
/// Kelvin per watt by which a part heats itself whose package does not say so. Datasheets of
/// the smallest ones, on a board with little copper, go up to this.
const ALONE_K_PER_W: f64 = 600.0;
/// Share of its rise in temperature from which on a part counts as the reason for it.
const OWN_SHARE: f64 = 0.1;
/// What laminate of the usual grade stands for good, when the source sets no limit.
const LAMINATE_C: f64 = 130.0;

/// How far below the temperature at which a loaded bar gives way a case should stay,
/// kelvin. Screws pull on it for years, and its posts touch the board.
const SOFT_NEAR_K: f64 = 10.0;

/// Who reads a thermometer notices when it is off by this much, kelvin.
const SENSED_K: f64 = 1.0;

/// Shares of a supply voltage that copper may lose.
const LOST_NEAR: f64 = 0.03;
const LOST_FAR: f64 = 0.1;
/// What loses more than this is not connected.
const LOST_ALL: f64 = 0.99;

/// How much warmer than the board copper may get, kelvin.
pub(crate) const WARM_K: f64 = 10.0;
/// Wider copper than this is drawn as an area.
const AREA_MM: f64 = 3.0;
const HOT_K: f64 = 30.0;
/// Copper that has not melted by then has come to rest, or the board has long burnt.
const LONG_S: f64 = 100.0;

/// Share of a measured current by which copper may falsify it. Shunts are sold with 1 %.
const SENSE_NEAR: f64 = 0.01;
const SENSE_FAR: f64 = 0.1;

/// Edges that take more than this share of the time allowed are close to it.
const EDGE_NEAR: f64 = 0.8;
/// No I2C line may fall slower than this, seconds.
const I2C_FALL: f64 = 300e-9;
/// Share of the supply that a level should keep from the receiver's threshold.
const MARGIN_NEAR: f64 = 0.1;

/// Decibels by which the estimate of radiation may be too high.
pub(crate) const EMISSION_ERROR_DB: f64 = 20.0;

/// Errors where a limit is broken, warnings where it is close.
pub fn findings(d: &Design, r: &PhysicsReport) -> Diags {
    let mut out = Diags::default();
    out.0.extend(warm(d, r.thermal.as_ref(), r.lasting.as_ref(), r.endurance.as_ref()));
    let already = out.0.clone();
    out.0.extend(r.seldom.iter().flat_map(|s| within(d, s, &already)));
    out.0.extend(in_moving_air(d, r));
    out.0.extend(r.thermal.iter().flat_map(|t| t.parts.iter().filter_map(|p| own_heat(d, t, p))));
    out.0.extend(r.thermal.iter().flat_map(|t| held_off(d, t)));
    out.0.extend(r.rails.iter().filter_map(|x| lost_voltage(d, &r.rails, x)));
    out.0.extend(r.rails.iter().filter_map(|x| dense_current(d, x)));
    out.0.extend(r.rails.iter().filter_map(|x| busy_via(d, x)));
    out.0.extend(r.stated.iter().filter_map(|x| never_flowed(d, x)));
    out.0.extend(r.from_nowhere.iter().map(|x| enters_nowhere(d, x)));
    out.0.extend(r.shunts.iter().filter_map(|x| wrong_current(d, x)));
    out.0.extend(r.hot_loops.iter().filter_map(|x| overshoot(d, x)));
    out.0.extend(all_too_close(d, &r.spacings));
    out.0.extend(r.contacts.iter().filter_map(|x| loaded_contact(d, x)));
    for e in &r.edges {
        out.0.extend(slow_edge(d, e));
        out.0.extend(weak_levels(d, e));
        out.0.extend(swinging(d, e));
    }
    out.0.extend(r.emissions.iter().filter_map(|e| radiation(d, e)));
    out
}

/// What the contacts of connectors carry too much of. It takes no board to know that.
pub fn overloaded_contacts(d: &Design, runs: &[SimReport]) -> Diags {
    Diags(crate::contacts(d, runs).iter().filter_map(|x| loaded_contact(d, x)).collect())
}

fn enters_nowhere(d: &Design, x: &FromNowhere) -> Diag {
    let (net, pin) = (&d.nets[x.net].name, d.pin_path(x.pin));
    let amps = format_si(format!("{:.2e}", x.amps).parse().unwrap_or(x.amps), Unit::Ampere);
    let text = format!(
        "{pin} feeds {net} with up to {amps} and touches no contact of the board: where it comes in nobody can tell, so P002 and P003 have not judged {net}"
    );
    let help = format!("in `harness`, put {pin} on the pin of the connector through which the board gets it");
    Diag::warning("P014", text).about(net).about(pin).help(help).data(json!({ "amps": x.amps }))
}

/// What gets too hot. If it only would when the worst second went on for good, that is a
/// warning, and it takes the place of the one that the limit is close.
fn warm(d: &Design, usual: Option<&ThermalReport>, lasting: Option<&ThermalReport>, endurance: Option<&Endurance>) -> Vec<Diag> {
    let seconds = |x: &Diag| {
        let subject = x.subject.first().filter(|_| x.code == "P001")?;
        let part = |p: &&(PartId, f64)| d.parts[p.0].path == *subject;
        if subject == "board" { endurance?.board } else { Some(endurance?.parts.iter().find(part)?.1) }
    };
    let all = |t: &ThermalReport| too_warm(d, t);
    let mut out = usual.map(all).unwrap_or_default();
    // What a sensor reads for a second too much is of no interest.
    out.extend(usual.iter().flat_map(|t| t.parts.iter().filter_map(|p| warmed_sensor(d, t, p))));
    for mut late in lasting.map(all).unwrap_or_default().into_iter().filter(|x| x.severity == Severity::Error) {
        let same = |x: &Diag| x.code == late.code && x.subject == late.subject;
        if out.iter().any(|x| same(x) && x.severity == Severity::Error) {
            continue;
        }
        out.retain(|x| !same(x));
        late.severity = Severity::Warning;
        let seconds = seconds(&late);
        // Bodies of parts count as if they stored no heat: less than a second says nothing exact.
        let soon = match seconds {
            Some(s) if s >= 1.0 => format!(", too hot after {s:.0} s"),
            Some(_) => ", too hot within a second".into(),
            None => String::new(),
        };
        late.message = format!("{IF_IT_LASTED}{}{soon}", late.message);
        if let (Some(s), Some(numbers)) = (seconds, late.data.as_object_mut()) {
            numbers.insert("seconds".into(), json!(s));
        }
        late.help = late.help.map(|h| format!("{h}; {IF_IT_CAN_LAST}"));
        out.push(late);
    }
    told_once(d, usual, lasting, out)
}

/// Whether a limit is broken.
pub(crate) fn too_hot(d: &Design, t: &ThermalReport) -> bool {
    too_warm(d, t).iter().any(|x| x.severity == Severity::Error)
}

fn too_warm(d: &Design, t: &ThermalReport) -> Vec<Diag> {
    t.parts.iter().filter_map(|p| hot_part(d, t, p)).chain(hot_board(d, t)).chain(soft_case(d, t)).collect()
}

/// What gets too hot in a time that passes, and is not told of anyway.
fn passes(d: &Design, t: &ThermalReport, already: &[Diag]) -> Vec<Diag> {
    // Several parts may have been told of in one.
    let same = |x: &Diag, y: &Diag| y.severity == Severity::Error && y.code == x.code && x.subject.iter().all(|p| y.subject.contains(p));
    let new = |x: &Diag| x.severity == Severity::Error && !already.iter().any(|y| same(x, y));
    told_once(d, Some(t), None, too_warm(d, t).into_iter().filter(new).collect())
}

/// What gets too hot while a scenario lasts that happens once in a while.
fn within(d: &Design, s: &Seldom, already: &[Diag]) -> Vec<Diag> {
    let mut out = passes(d, &s.thermal, already);
    for x in &mut out {
        x.message =
            format!("within the {} of `{}`, however seldom it happens: {}", format_si(s.seconds, Unit::Second), s.scenario, x.message);
        if let Some(numbers) = x.data.as_object_mut() {
            numbers.insert("scenario".into(), json!(s.scenario));
        }
    }
    out
}

/// The same for what the scenarios do while the air goes along the board, and before and after that.
fn in_moving_air(d: &Design, r: &PhysicsReport) -> Vec<Diag> {
    let mut out: Vec<Diag> = Vec::new();
    for w in &r.winds {
        let mut own = warm(d, Some(&w.thermal), w.lasting.as_ref(), w.endurance.as_ref());
        own.extend(w.thermal.parts.iter().filter_map(|p| own_heat(d, &w.thermal, p)));
        let already = own.clone();
        own.extend(w.seldom.iter().flat_map(|s| within(d, s, &already)));
        for x in &mut own {
            x.message = format!("in air of {} ({}): {}", speed(w.air), some(&w.scenarios), x.message);
            if let Some(numbers) = x.data.as_object_mut() {
                numbers.insert("air".into(), json!(w.air));
            }
        }
        out.extend(own);
    }
    let at_rest = r.thermal.as_ref().map_or_else(Vec::new, |t| too_warm(d, t));
    for c in &r.calms {
        // The board is as warm before the air comes as still air makes it anyway.
        let already = if c.after > 0.0 { &[][..] } else { &at_rest };
        let when = if c.after > 0.0 { "after the air has stopped" } else { "before the air comes" };
        let lasts = format_si(format!("{:.2e}", c.seconds).parse().unwrap_or(c.seconds), Unit::Second);
        for mut x in passes(d, &c.thermal, already) {
            x.message = format!("within the {lasts} of `{}` {when}: {}", c.scenario, x.message);
            if let Some(numbers) = x.data.as_object_mut() {
                numbers.insert("scenario".into(), json!(c.scenario));
            }
            out.push(x);
        }
    }
    out.extend(leans_on_air(d, r));
    out
}

/// The first names of a list, and how many more there are.
fn some(names: &[String]) -> String {
    let first: Vec<String> = names.iter().take(ONE_BY_ONE).map(|n| format!("`{n}`")).collect();
    let more = names.len() - first.len();
    first.join(", ") + &if more > 0 { format!(" and {more} more") } else { String::new() }
}

pub(crate) fn speed(air: f64) -> String {
    format_si(air, Unit::MetrePerSecond)
}

/// A board that only its wind saves, and nobody has tried what it does without.
fn leans_on_air(d: &Design, r: &PhysicsReport) -> Option<Diag> {
    // Another finding tells if that what is shown there does not help.
    if r.calms.iter().any(|c| c.shown) {
        return None;
    }
    // What is too hot first, and when.
    let first = |w: &Wind| {
        let part = w.until.parts.iter().map(|(part, s)| (d.parts[*part].path.clone(), *s));
        part.chain(w.until.board.map(|s| ("board".to_string(), s))).min_by(|a, b| a.1.total_cmp(&b.1))
    };
    let when = |w: &Wind| first(w).map_or(f64::INFINITY, |f| f.1);
    let saved = r.winds.iter().filter(|w| !too_hot(d, &w.thermal) && too_hot(d, &w.without));
    let w = saved.min_by(|a, b| when(a).total_cmp(&when(b)))?;
    let (who, soonest) = first(w).unzip();
    let mut hot: Vec<Diag> = too_warm(d, &w.without).into_iter().filter(|x| x.severity == Severity::Error).collect();
    let at = hot.iter().position(|x| x.subject.first() == who.as_ref()).unwrap_or(0);
    let first = hot.swap_remove(at);
    let after = match soonest {
        Some(s) if s < 1.0 => ", within a second after it stops".to_string(),
        Some(s) => format!(", {} after it stops", time(s)),
        None => String::new(),
    };
    let text = format!(
        "only air of {} saves the board ({}): without it {}{after}, and no scenario shows what the device does then",
        speed(w.air),
        some(&w.scenarios),
        first.message
    );
    let help = "write a scenario in which the air stops under this load, `at 1s air 0m/s`, and the program notices and switches off before \
                it is too late. A fan that is stuck or a covered inlet does that to it";
    let numbers = json!({ "air": w.air, "seconds": soonest, "without_it": first.data, "scenarios": w.scenarios });
    let mut out = Diag::warning("P016", text).help(help).data(numbers);
    out.subject = first.subject;
    Some(out)
}

/// `40 s`, `3.5 min`
pub fn time(seconds: f64) -> String {
    if seconds < 100.0 { format!("{seconds:.0} s") } else { format!("{:.1} min", seconds / 60.0) }
}

/// A part of which only the air around it has a limit, and whose own heat makes it far warmer inside than that: whether it
/// bears that no document has said here.
fn own_heat(d: &Design, t: &ThermalReport, p: &PartHeat) -> Option<Diag> {
    let (limit, around) = (p.limit_c?, p.without_own_c?);
    if p.junction_c <= limit || around > limit {
        return None;
    }
    let path = &d.parts[p.part].path;
    let text = format!(
        "{path} makes {} and gets {:.0} C inside. Its package names the air that it bears, {limit:.0} C, and what is around it gets {around:.0} C: whether its inside bears its own heat was not judged",
        format_si(format!("{:.2e}", p.watts).parse().unwrap_or(p.watts), Unit::Watt),
        p.junction_c
    );
    let help = "look into its datasheet for the largest temperature of its chip or its winding, write `rating { junction ..150C }` into its package, and P001 judges by that";
    let numbers = json!({ "inside_c": p.junction_c, "around_c": around, "limit_c": limit, "watts": p.watts, "ambient_c": t.ambient_c });
    Some(Diag::warning("P015", text).about(path).help(help).data(numbers))
}

/// Less than this share of what a net is made for says little about the device at full load: at half
/// the current copper and transistors get a quarter of the heat.
const FULL_LOAD: f64 = 0.5;

/// What was never tried was not judged either.
fn never_flowed(d: &Design, x: &StatedCurrent) -> Option<Diag> {
    let net = &d.nets[x.net].name;
    let made = format_si(x.amps, Unit::Ampere);
    let text = match &x.seen {
        Some((amps, _)) if *amps >= FULL_LOAD * x.amps => return None,
        Some((amps, scenario)) => {
            let seen = format_si(format!("{amps:.2e}").parse().unwrap_or(*amps), Unit::Ampere);
            format!(
                "{net} is made for {made}, and {seen} is the most that any scenario brings (`{scenario}`): P001, P002 and P003 have judged no more than that"
            )
        }
        None => format!("{net} is made for {made}, and no scenario tells what flows in it: P001, P002 and P003 have not judged it"),
    };
    let help = "write a scenario with the full load, of two seconds or more, so that heat, drop and copper are judged by it";
    let numbers = json!({ "net": net, "made_for_amps": x.amps, "seen_amps": x.seen.as_ref().map(|s| s.0) });
    Some(Diag::warning("P013", text).about(net).help(help).data(numbers))
}

/// A heat sink has to lie flat for its heat to go the way that was computed.
fn held_off(d: &Design, t: &ThermalReport) -> Vec<Diag> {
    let one = |(i, s): (usize, &SinkHeat)| {
        let sink = d.board.heatsinks.get(i)?;
        let names: Vec<&str> = s.in_the_way.iter().take(5).map(|p| d.parts[*p].path.as_str()).collect();
        let first = names.first()?;
        let more = s.in_the_way.len() - names.len();
        let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
        let text = format!(
            "the heat sink at {:.1} mm {:.1} mm does not lie flat: {}{rest} stand in its way",
            sink.x_mm,
            sink.y_mm,
            names.join(", ")
        );
        let (text, help) = match sink.gap {
            None => (text, "place them on the other side or beside it; leads of parts with wires come out on both sides"),
            Some(gap) => (
                format!("{}{rest} are higher than the {} mm to what the board is screwed to", names.join(", "), gap.mm),
                "place them on the other side or beside it, or make the spacers longer",
            ),
        };
        Some(Diag::error("P010", text).about(*first).help(help).data(json!({ "sink": i, "parts": names })))
    };
    t.sinks.iter().enumerate().filter_map(one).collect()
}

/// An error when `broken`, a warning when only `near`.
fn graded(code: &str, broken: bool, near: bool, message: impl FnOnce(bool) -> String) -> Option<Diag> {
    let severity = if broken { Severity::Error } else { Severity::Warning };
    (broken || near).then(|| Diag::new(code, severity, message(broken)))
}

/// Whether a temperature breaks a limit, or would with a rise that is larger by the
/// error of the method.
pub(crate) fn against(celsius: f64, ambient: f64, limit: f64) -> (bool, bool) {
    (celsius > limit, celsius + HEAT_ERROR * (celsius - ambient).max(0.0) > limit)
}

/// Two temperatures with as many digits as it takes to tell them apart: `85.3 C` of `85.0 C`,
/// where `85 C` of `85 C` would say nothing.
fn apart(a: f64, b: f64) -> (String, String) {
    let round = |digits: usize| (format!("{a:.digits$} C"), format!("{b:.digits$} C"));
    (0..3).map(round).find(|(a, b)| a != b).unwrap_or_else(|| round(0))
}

/// What to do where [`by_copper`] holds.
const BY_COPPER: &str = "most of the heat comes from currents in thin copper, not from the parts: first widen what `P003` names";

/// Whether the copper makes more heat than all parts together.
fn by_copper(t: &ThermalReport) -> bool {
    t.copper_watts > t.parts.iter().map(|p| p.watts).sum()
}

/// What `heated_by` says of a part whose own heat is the reason.
const ITSELF: &str = "itself";
/// So many parts that something else heats are told one by one.
const ONE_BY_ONE: usize = 3;
const IF_IT_LASTED: &str = "if the worst second of a scenario lasted: ";

/// A board on which something gets very hot heats all that is on it. That is one thing to repair, and
/// told as one: where the heat comes from, and whom it hurts.
fn told_once(d: &Design, usual: Option<&ThermalReport>, lasting: Option<&ThermalReport>, all: Vec<Diag>) -> Vec<Diag> {
    let victim = |x: &Diag| x.data["heated_by"].as_str().is_some_and(|by| by != ITSELF);
    let kind = |x: &Diag| (x.severity, x.message.starts_with(IF_IT_LASTED));
    let (mut out, mut together): (Vec<Diag>, Vec<Diag>) = Default::default();
    let mut done: Vec<(Severity, bool)> = Vec::new();
    for x in &all {
        let same: Vec<&Diag> = all.iter().filter(|y| victim(y) && kind(y) == kind(x)).collect();
        if !victim(x) || same.len() <= ONE_BY_ONE {
            out.push(x.clone());
        } else if !done.contains(&kind(x)) {
            done.push(kind(x));
            let late = kind(x).1;
            together.extend((if late { lasting } else { usual }).map(|t| victims(d, t, same, late)));
        }
    }
    // What makes the heat is told before those that suffer from it.
    out.extend(together);
    out
}

fn victims(d: &Design, t: &ThermalReport, mut all: Vec<&Diag>, late: bool) -> Diag {
    let number = |x: &Diag, name: &str| x.data[name].as_f64().unwrap_or(0.0);
    let beyond = |x: &Diag| number(x, "junction_c") - number(x, "limit_c");
    all.sort_by(|a, b| beyond(b).total_cmp(&beyond(a)));
    let show = |x: &&Diag| format!("{} {:.0} C of {:.0}", x.subject[0], number(x, "junction_c"), number(x, "limit_c"));
    let worst: Vec<String> = all.iter().take(ONE_BY_ONE).map(show).collect();
    let mut from: Vec<(&str, f64)> = t.parts.iter().map(|p| (d.parts[p.part].path.as_str(), p.watts)).collect();
    from.push(("the copper itself", t.copper_watts));
    from.sort_by(|a, b| b.1.total_cmp(&a.1));
    let from: Vec<String> =
        from.iter().take(ONE_BY_ONE).filter(|f| f.1 > 0.0).map(|(name, watts)| format!("{name} ({watts:.2} W)")).collect();
    let get = if all[0].severity == Severity::Error || late { "get too hot" } else { "come close to their limits" };
    let mut text = format!(
        "{}{} parts {get} by heat that is not their own: {} and {} more; most of it comes from {}",
        if late { IF_IT_LASTED } else { "" },
        all.len(),
        worst.join(", "),
        all.len() - worst.len(),
        from.join(", ")
    );
    let soonest = all.iter().filter_map(|x| x.data["seconds"].as_f64()).reduce(f64::min);
    if let Some(s) = soonest {
        text += &format!("; the first is too hot {}", if s >= 1.0 { format!("after {s:.0} s") } else { "within a second".into() });
    }
    let one = |x: &&Diag| {
        let mut numbers = x.data.clone();
        numbers["part"] = json!(x.subject[0]);
        numbers
    };
    let numbers = json!({ "parts": all.iter().map(one).collect::<Vec<_>>(), "seconds": soonest });
    let cure = if by_copper(t) {
        BY_COPPER
    } else {
        "they are heated by their surroundings: make less heat where it comes from, give that more copper, and only then move the others"
    };
    let help = if late { format!("{cure}; {IF_IT_CAN_LAST}") } else { cure.to_string() };
    let mut out = Diag::new("P001", all[0].severity, text).help(help).data(numbers);
    out.subject = all.iter().map(|x| x.subject[0].clone()).collect();
    out
}

const IF_IT_CAN_LAST: &str = "if it can last, write a scenario in which it does, else this is harmless";

fn hot_part(d: &Design, t: &ThermalReport, p: &PartHeat) -> Option<Diag> {
    let limit = p.limit_c?;
    let path = &d.parts[p.part].path;
    let (hot, room) = (p.judged_c(), t.ambient_c);
    let (broken, near) = against(hot, room, limit);
    let (says, of) = apart(hot, limit);
    let diag = graded("P001", broken, near, |broken| match broken {
        true if p.without_own_c.is_some() => {
            format!("it gets {says} hot around {path} in a room of {room:.0} C, its own heat not counted, and it bears {of}")
        }
        true => format!("{path} gets {says} hot in a room of {room:.0} C, its limit is {of}"),
        false => format!("{path} comes close to its limit: {says} of {of} in a room of {room:.0} C"),
    })?;
    let own = match p.without_own_c {
        Some(_) => 0.0,
        None => p.watts * d.def(p.part).ratings.theta_ja.unwrap_or(ALONE_K_PER_W),
    };
    let (by, help) = if by_copper(t) {
        ("copper", BY_COPPER)
    } else if own > OWN_SHARE * (hot - room) {
        (ITSELF, "let it turn less power into heat, give its pads more copper, or take a larger package")
    } else {
        ("surroundings", "it is heated by its surroundings: move it away from what gets hot, or let the heat out")
    };
    let numbers =
        json!({ "junction_c": hot, "board_c": p.board_c, "watts": p.watts, "limit_c": limit, "ambient_c": room, "heated_by": by });
    Some(diag.about(path).help(help).data(numbers))
}

/// A sensor for the temperature around the device measures the device as well. The runs do
/// not show it: in them every part is as warm as the room.
fn warmed_sensor(d: &Design, t: &ThermalReport, p: &PartHeat) -> Option<Diag> {
    let rise = p.junction_c - t.ambient_c;
    let heats = |part: PartId| t.parts.iter().any(|q| q.part == part && q.watts > 0.0);
    if rise <= SENSED_K || !feels_the_room(d, p.part, heats) {
        return None;
    }
    let path = &d.parts[p.part].path;
    let text = format!("{path} gets {rise:.1} K warmer than the room while the device works hardest, and reads as much too high");
    let help = "make less heat: sounds in bursts, a dimmer display, a processor that sleeps. Keep the sensor far from what gets warm, \
                leave no copper below it on either side, cut the board around it. What is left the firmware can take off. \
                A thermometer that is there for the heat of a part says so: `place SENSOR feels PART`";
    let numbers = json!({ "rise_kelvin": rise, "inside_c": t.inside_c, "board_c": p.board_c, "ambient_c": t.ambient_c });
    Some(Diag::warning("P007", text).about(path).help(help).data(numbers))
}

pub(crate) fn board_limit_c(d: &Design) -> f64 {
    d.limits.board_c.unwrap_or(LAMINATE_C)
}

fn hot_board(d: &Design, t: &ThermalReport) -> Option<Diag> {
    let (at, hot) = t.board_c.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    let (hot, limit) = (f64::from(*hot), board_limit_c(d));
    let (broken, near) = against(hot, t.ambient_c, limit);
    let place = |i: usize| (i as f64 + 0.5) * t.cell_mm;
    let (x, y) = (place(at % t.columns), place(at / t.columns));
    let (says, of) = apart(hot, limit);
    let diag = graded("P001", broken, near, |broken| match broken {
        true => format!("the board gets {says} hot at {x:.0} mm {y:.0} mm, its limit is {of}"),
        false => format!("the board comes close to its limit at {x:.0} mm {y:.0} mm: {says} of {of}"),
    })?;
    let help = if by_copper(t) { BY_COPPER } else { "spread the heat: more copper around the hottest parts, or more room between them" };
    let numbers = json!({ "board_c": hot, "limit_c": limit, "ambient_c": t.ambient_c, "x_mm": x, "y_mm": y });
    Some(diag.about("board").help(help).data(numbers))
}

fn soft_case(d: &Design, t: &ThermalReport) -> Option<Diag> {
    let Plastic { name, soft_c: soft, .. } = Plastic::named(&d.enclosure.as_ref()?.material)?;
    let (inside, room) = (t.inside_c, t.ambient_c);
    let (says, of) = apart(inside, soft);
    let diag = graded("P006", inside >= soft, inside > soft - SOFT_NEAR_K, |broken| match broken {
        true => format!("the enclosure goes soft: {says} inside in a room of {room:.0} C, and {name} gives way at {of}"),
        false => format!("the enclosure comes close to going soft: {says} inside in a room of {room:.0} C, {name} gives way at {of}"),
    })?;
    let harder = PLASTICS.iter().find(|p| p.soft_c - SOFT_NEAR_K >= inside);
    let help = match harder {
        Some(p) => format!("print it from {}: `material \"{}\"` in `enclosure`", p.name, p.name),
        None => "less heat inside, or no enclosure of plastic".into(),
    };
    Some(diag.about("enclosure").help(help).data(json!({ "inside_c": inside, "soft_c": soft, "ambient_c": room })))
}

/// What ground loses counts against the lowest supply.
fn nominal(d: &Design, net: NetId) -> Option<f64> {
    let volts = |n: NetId| d.nets[n].volts.map(f64::abs).filter(|v| *v > 0.0);
    if d.nets[net].kind == NetKind::Ground { (0..d.nets.len()).filter_map(volts).reduce(f64::min) } else { volts(net) }
}

/// The least voltage, without its sign, with which a supply pin works. Ground has none.
pub(crate) fn least(d: &Design, pin: PinRef) -> Option<f64> {
    let net = &d.nets[d.parts[pin.part].pins[pin.pin]?];
    let range = d.def(pin.part).pins[pin.pin].operating.as_ref().filter(|_| net.kind != NetKind::Ground)?;
    Some(if net.volts? < 0.0 { -range.max } else { range.min })
}

/// The least that the source of a net promises to make, without its sign.
fn lowest(d: &Design, net: NetId) -> Option<f64> {
    let negative = d.nets[net].volts? < 0.0;
    let made = d.pins_on(net).filter(|(r, p)| p.kind == PinKind::PowerOut && !d.def(r.part).is_virtual()).filter_map(|(_, p)| p.operating);
    made.map(|o| if negative { -o.max } else { o.min }).reduce(f64::min)
}

fn lost_voltage(d: &Design, rails: &[RailDrop], r: &RailDrop) -> Option<Diag> {
    // Volts are lost between a source and what it feeds.
    if r.paths != Paths::Fed {
        return None;
    }
    let ground = |x: &&RailDrop| d.nets[x.net].kind == NetKind::Ground;
    let share = |x: &RailDrop| nominal(d, x.net).map_or(0.0, |v| x.worst_volts / v);
    let (net, supply, share_lost) = (&d.nets[r.net].name, nominal(d, r.net)?, share(r));
    // A ground that is not connected is said once, about ground.
    let back = rails.iter().filter(ground).filter(|x| share(x) <= LOST_ALL).map(|x| x.worst_volts).fold(0.0, f64::max);
    let si = |volts: f64| format_si(volts, Unit::Volt);
    // The pin that loses most need not be the one that asks for most.
    let tight =
        r.tightest.filter(|_| share_lost <= LOST_ALL).and_then(|(pin, lost)| Some((pin, lost, supply - lost - back, least(d, pin)?)));
    let too_low = tight.filter(|(_, _, left, min)| left < min);
    // A source that is too low by itself is the business of `check`.
    let source = lowest(d, r.net).filter(|low| *low < supply);
    let may_be = tight.zip(source).filter(|((_, _, left, min), low)| low >= min && left - (supply - low) < *min);
    let shares_worse = share_lost > LOST_FAR;
    let of_pin = too_low.or(may_be.map(|x| x.0).filter(|_| !shares_worse));
    let (at, lost) = of_pin.map_or((r.at, r.worst_volts), |x| (x.0, x.1));
    let pin = d.pin_path(at);
    let diag = graded("P002", too_low.is_some() || shares_worse, share_lost > LOST_NEAR || may_be.is_some(), |_| match of_pin {
        _ if share_lost > LOST_ALL => format!("no copper connects {pin} with the source of {net}"),
        Some((_, _, left, min)) => {
            let (gets, source) = match (too_low, source) {
                (None, Some(low)) => (format!("may get {}", si(left - (supply - low))), format!("its source may make only {}, ", si(low))),
                _ => (format!("gets {}", si(left)), String::new()),
            };
            format!(
                "{pin} {gets} of {net} and needs {}: {source}copper loses {} on the way there and {} in ground",
                si(min),
                si(lost),
                si(back)
            )
        }
        None => format!("{net} loses {} in its copper on the way to {pin}, {:.0} % of the supply", si(lost), share_lost * 100.0),
    })?;
    let numbers = json!({ "lost_volts": lost, "lost_in_ground_volts": back, "nominal_volts": supply, "amps": r.amps });
    Some(diag.about(net).about(pin).help("make its tracks wider or shorter, or give the net an area").data(numbers))
}

/// What no finding P003 can come of if a layout keeps to it: every net that needs more than the
/// tracks of `rules`, by what flows in the scenarios for good and in their worst seconds.
pub fn demands(d: &Design, runs: &[SimReport]) -> Vec<Demand> {
    let r = &d.board.rules;
    let room = d.limits.ambient_c.max;
    let width_for = |amps: f64, kelvin: f64| track(d, 0.0, d.board.copper_um).width_for(amps, kelvin, room);
    let mut out = Vec::new();
    for (net, flows) in currents(d, runs) {
        let usual = if d.nets[net].kind == NetKind::Signal { r.track_mm } else { r.power_track_mm.max(r.track_mm) };
        let mut need = Demand { net, amps: 0.0, width_mm: 0.0, vias: 1, pins: Vec::new() };
        let mut pins: BTreeMap<PinRef, f64> = BTreeMap::new();
        for f in &flows {
            let kelvin = if f.over == Over::Scenario { WARM_K } else { HOT_K };
            let amps = f.pins.values().filter(|a| **a > 0.0).sum::<f64>();
            need.amps = need.amps.max(amps);
            need.width_mm = need.width_mm.max(width_for(amps, kelvin));
            need.vias = need.vias.max((amps / barrel(d, r.via_drill_mm).amps(kelvin, room)).ceil() as u32);
            for (pin, amps) in &f.pins {
                let most = pins.entry(*pin).or_default();
                *most = most.max(width_for(amps.abs(), kelvin));
            }
        }
        need.pins = pins.into_iter().filter(|(_, w)| *w > usual).collect();
        if need.width_mm > usual {
            out.push(need);
        }
    }
    out
}

/// What each pin of a net puts in or takes in the flow that asks for most copper, as if it lasted: a current of a second counts as the
/// smaller one that asks for as much. Nothing where no more flows than any track carries.
pub fn lasting_loads(d: &Design, runs: &[SimReport], net: NetId) -> Vec<(PinRef, f64)> {
    let r = &d.board.rules;
    let width = |f: &crate::load::Flow| {
        let amps = f.pins.values().filter(|a| **a > 0.0).sum::<f64>();
        let kelvin = if f.over == Over::Scenario { WARM_K } else { HOT_K };
        (amps, track(d, 0.0, d.board.copper_um).width_for(amps, kelvin, d.limits.ambient_c.max))
    };
    let flows = currents(d, runs).remove(&net).unwrap_or_default();
    let most = flows.iter().map(|f| (width(f), f)).max_by(|a, b| a.0.1.total_cmp(&b.0.1));
    let Some(((amps, width), flow)) = most.filter(|x| x.0.1 > r.power_track_mm.max(r.track_mm)) else { return Vec::new() };
    let share = lasting_amps(d, width) / amps;
    flow.pins.iter().map(|(pin, a)| (*pin, a * share)).collect()
}

/// Amperes that a track so wide on the component side carries for good without a finding: what a
/// width of [`demands`] stands for, also where it comes from a current that lasts a second.
pub fn lasting_amps(d: &Design, width_mm: f64) -> f64 {
    track(d, width_mm, d.board.copper_um).amps(WARM_K, d.limits.ambient_c.max)
}

/// Kelvin by which the densest copper of a net gets warmer than the board, as if all
/// current of the net went through that place.
pub(crate) fn warmth(d: &Design, r: &RailDrop) -> f64 {
    rise(d, r.dense_amps, r.amps_per_mm, r.dense_at)
}

/// The same for the worst second, if it went on for good.
pub(crate) fn brief_warmth(d: &Design, r: &RailDrop) -> f64 {
    rise(d, r.second_amps, r.second_per_mm, r.second_at)
}

/// Whether a track so wide stays cool with this current, whatever layer it lies in.
pub(crate) fn stays_cool(d: &Design, amps: f64, width_mm: f64) -> bool {
    let thinnest = foils(&d.board).iter().map(|f| f.um).fold(d.board.copper_um, f64::min);
    amps <= track(d, width_mm, thinnest).amps(WARM_K, d.limits.ambient_c.max)
}

fn track(d: &Design, width_mm: f64, copper_um: f64) -> Strip {
    Strip { width_mm, copper_um, board_mm: d.board.thickness_mm }
}

/// A via as if all of the current went through the whole of it.
fn barrel(d: &Design, drill_mm: f64) -> Barrel {
    let copper_um = foils(&d.board).iter().map(|f| f.um).fold(d.board.copper_um, f64::min);
    Barrel { drill_mm, long_mm: d.board.thickness_mm, copper_um, board_mm: d.board.thickness_mm }
}

fn rise(d: &Design, amps: f64, amps_per_mm: f64, at: Option<(CopperName, f64, f64)>) -> f64 {
    if amps_per_mm <= 0.0 { 0.0 } else { strip(d, amps, amps_per_mm, at).rise(amps, d.limits.ambient_c.max) }
}

/// The copper at a place that a report names.
fn foil(d: &Design, at: Option<(CopperName, f64, f64)>) -> Foil {
    let all = foils(&d.board);
    let layer = match at {
        Some((CopperName::Inner(n), ..)) => usize::from(n).min(all.len() - 1),
        Some((CopperName::Bottom, ..)) => all.len() - 1,
        _ => 0,
    };
    all[layer]
}

/// How much a via carries of what warms it by [`WARM_K`].
pub(crate) fn via_load(d: &Design, v: &ViaLoad) -> f64 {
    v.amps / barrel(d, v.drill_mm).amps(WARM_K, d.limits.ambient_c.max)
}

/// Kelvin by which a via gets warmer than the copper around it.
fn via_warmth(d: &Design, v: &ViaLoad) -> f64 {
    barrel(d, v.drill_mm).rise(v.amps, d.limits.ambient_c.max)
}

fn busy_via(d: &Design, r: &RailDrop) -> Option<Diag> {
    let heat = |v: &Option<ViaLoad>| v.as_ref().map_or(0.0, |v| via_warmth(d, v));
    let lasting = heat(&r.via) <= HOT_K && heat(&r.second_via) > HOT_K;
    let v = if lasting { r.second_via } else { r.via }?;
    let (rise, net) = (via_warmth(d, &v), &d.nets[r.net].name);
    let (amps, x, y) = (format_si(v.amps, Unit::Ampere), v.at.0, v.at.1);
    let diag = graded("P003", rise > HOT_K && !lasting && r.paths != Paths::Assumed, rise > WARM_K, |_| match lasting {
        true => format!(
            "in its worst second one via of {net} at ({x:.1}, {y:.1}) carries {amps}; if that lasted, it would get {rise:.0} K warmer than the board"
        ),
        false => format!("one via of {net} at ({x:.1}, {y:.1}) carries {amps} and gets {rise:.0} K warmer than the board"),
    })?;
    let more = via_load(d, &v).ceil();
    let help =
        format!("put {more:.0} vias of this size beside each other there, where the current passes them alike, or one with a larger drill");
    let numbers = json!({ "amps": v.amps, "at": v.at, "drill_mm": v.drill_mm, "rise_kelvin": rise });
    Some(diag.about(net).help(help).data(numbers))
}

fn loaded_contact(d: &Design, c: &ContactLoad) -> Option<Diag> {
    let path = d.pin_path(c.pin);
    let feeds = d.def(c.pin.part).pins[c.pin.pin].kind == PinKind::PowerOut;
    let made = if feeds { "it may give" } else { "its contact is made for" };
    let [amps, second, max] = [c.amps, c.second_amps, c.max_amps].map(|a| format_si(a, Unit::Ampere));
    // For a time that is not stated a contact may bear more, but that is a limit, too.
    let peak = d.def(c.pin.part).ratings.peak_amps.filter(|p| c.second_amps > *p);
    let diag = graded("P012", (c.amps > c.max_amps || peak.is_some()) && !c.assumed, c.second_amps > c.max_amps, |_| match peak {
        Some(peak) => {
            format!("{path} carries {second} in its worst second, {} at most even for a short time", format_si(peak, Unit::Ampere))
        }
        None if c.amps > c.max_amps => format!("{path} carries {amps}, {made} {max}"),
        None => format!("{path} carries {second} in its worst second, {made} {max} for good"),
    })?;
    let help = match c.assumed {
        true => "it is not said which contact the cable goes to, so this is an assumption: name it in `harness`, `lamp.PLUS -- out.P1`",
        false if feeds => "feed what hangs on it from a regulator of its own",
        false => "take a connector with larger contacts, or share the current among several",
    };
    let numbers = json!({ "amps": c.amps, "second_amps": c.second_amps, "max_amps": c.max_amps });
    Some(diag.about(&path).help(help).data(numbers))
}

/// Kelvin by which the densest copper gets warmer in the worst second alone. Its current is at
/// least the average of that second, and pulses of the same average warm it more.
fn second_rise(d: &Design, r: &RailDrop) -> f64 {
    let start = d.limits.ambient_c.max;
    strip(d, r.second_amps, r.second_per_mm, r.second_at).after(r.second_amps, 1.0, start) - start
}

fn strip(d: &Design, amps: f64, per_mm: f64, at: Option<(CopperName, f64, f64)>) -> Strip {
    track(d, amps / per_mm, foil(d, at).um)
}

fn dense_current(d: &Design, r: &RailDrop) -> Option<Diag> {
    // The formula takes bare laminate and an endless track, so the solved board may only excuse.
    let on_board = |alone: f64, solved: Option<f64>| solved.map_or(alone, |k| alone.min(k));
    let usual = on_board(warmth(d, r), r.solved_kelvin);
    let brief = on_board(brief_warmth(d, r), r.second_solved_kelvin);
    // A track in laminate needs far more than a second to get as warm as it ever does.
    let lasting = usual <= HOT_K && brief > HOT_K;
    // Unless the current is so large that the second itself is enough.
    let at_once = if lasting { second_rise(d, r) } else { 0.0 };
    let (rise, amps, per_mm, at) = match lasting {
        true => (brief, r.second_amps, r.second_per_mm, r.second_at),
        false => (usual, r.dense_amps, r.amps_per_mm, r.dense_at),
    };
    let (net, dense) = (&d.nets[r.net].name, format_si(per_mm, Unit::Ampere));
    let place = at.map_or(String::new(), |(layer, x, y)| format!(" at ({x:.1}, {y:.1}) {}", side(layer)));
    // Where the laminate would not hold it, how hot it gets has no meaning.
    let room = d.limits.ambient_c.max;
    let burns = (room + rise > CHARS_C).then(|| strip(d, amps, per_mm, at).lasts(amps, room, CHARS_C, LONG_S)).flatten();
    let carries = format!("copper of {net} carries {dense} per mm of width{place}");
    let diag = graded("P003", (at_once > HOT_K || rise > HOT_K && !lasting) && r.paths != Paths::Assumed, rise > WARM_K, |_| {
        let after = burns.map(|s| format_si(s, Unit::Second));
        match (after, lasting) {
            (Some(after), true) if burns <= Some(1.0) => format!("in its worst second {carries} and burns off the board after {after}"),
            (after, true) if at_once > HOT_K => {
                let then = after.map_or(String::new(), |s| format!("; if that lasted, it would burn off the board after {s}"));
                format!("{carries} in its worst second and gets {at_once:.0} K warmer within it{then}")
            }
            (Some(after), true) => format!("in its worst second {carries}; if that lasted, it would burn off the board after {after}"),
            (Some(after), false) => format!("{carries} and burns off the board after {after}"),
            (None, true) => format!("in its worst second {carries}; if that lasted, it would get {rise:.0} K warmer than the board"),
            (None, false) => format!("{carries} and gets {rise:.0} K warmer than the board"),
        }
    })?;
    // In tenths of a millimetre, rounded up.
    let wide =
        (track(d, 0.0, foil(d, at).um).width_for(amps, if lasting { HOT_K } else { WARM_K }, d.limits.ambient_c.max) * 10.0).ceil() / 10.0;
    let numbers = json!({
        "amps_per_mm": per_mm, "amps": amps, "at": at, "rise_kelvin": rise, "copper_um": foil(d, at).um, "burns_seconds": burns,
        "wide_mm": wide,
    });
    let mut help = format!(
        "{} takes copper {wide:.1} mm wide in this layer: make the narrowest part of the way as wide{}; `nihilo explain physics` has the formula",
        format_si(amps, Unit::Ampere),
        if wide > AREA_MM { ", with areas instead of tracks" } else { "" }
    );
    if d.nets[r.net].class.amps.is_none() {
        help += &format!(
            ". The router gives a net the copper that it asks for: `net {} amps {}`, with its voltage before `amps` if it has one",
            net.replace('.', "_"),
            format_si(amps, Unit::Ampere)
        );
    }
    if r.paths == Paths::Assumed {
        help += ". No run tells how the current divides among the pins; this is an assumption";
    }
    Some(diag.about(net).help(help).data(numbers))
}

fn slow_edge(d: &Design, e: &EdgeReport) -> Option<Diag> {
    let allowed = e.limit_seconds?;
    let net = &d.nets[e.net].name;
    // The fall is the driver's business, the rise that of the pull-ups.
    let (rise, fall) = (e.rise_seconds / allowed, e.fall_seconds / allowed.min(I2C_FALL));
    let (share, verb, taken, allowed, help) = if rise >= fall {
        (rise, "rises", e.rise_seconds, allowed, "take smaller pull-ups, or less capacitance on the net")
    } else {
        (fall, "falls", e.fall_seconds, allowed.min(I2C_FALL), "take less capacitance on the net, or larger pull-ups")
    };
    let (seconds, limit) = (format_si(taken, Unit::Second), format_si(allowed, Unit::Second));
    let diag = graded("P004", share > 1.0, share > EDGE_NEAR, |_| format!("{net} {verb} in {seconds}, its standard allows {limit}"))?;
    Some(diag.about(net).help(help).data(json!({ "seconds": taken, "limit_seconds": allowed })))
}

fn weak_levels(d: &Design, e: &EdgeReport) -> Option<Diag> {
    let net = &d.nets[e.net].name;
    let supplies = d.pins_on(e.net).filter(|(_, p)| p.kind.has_input()).filter_map(|(r, _)| d.nets[d.supply_net(r)?].volts);
    let near = MARGIN_NEAR * supplies.reduce(f64::min).unwrap_or(0.0);
    let margin = e.least_margin()?;
    let high = e.high_margin_volts == Some(margin);
    let name = if high { "high" } else { "low" };
    let (receiver, asked) = strictest(d, e.net, high)?;
    let level = if high { asked + margin } else { asked - margin };
    let pin = d.pin_path(receiver);
    let diag = graded("P004", margin < 0.0, margin < near, |broken| {
        let [seen, off, asked] = [level, margin, asked].map(|v| format_si(v, Unit::Volt));
        let (limit, side) = if high { ("least", "above") } else { ("most", "below") };
        match broken {
            true => format!("the {name} level of {net} is {seen}, {pin} asks for {asked} at {limit}"),
            false => format!("the {name} level of {net} is {seen}, only {off} {side} the {asked} that {pin} asks for at {limit}"),
        }
    })?;
    let mut help = String::from(match high {
        true => "look for a load that is too strong for its driver, or for a driver at a lower supply",
        false => "a weaker pull-up lets the line get lower, and so does a stronger driver",
    });
    if let Some((driver, ohms)) = weakest(d, e.net) {
        help += &format!("; its weakest driver is {} with {}", d.pin_path(driver), format_si(ohms, Unit::Ohm));
    }
    let numbers = json!({
        "level_volts": level, "asked_volts": asked,
        "high_margin_volts": e.high_margin_volts, "low_margin_volts": e.low_margin_volts,
    });
    Some(diag.about(net).about(&pin).help(help).data(numbers))
}

fn swinging(d: &Design, e: &EdgeReport) -> Option<Diag> {
    let net = &d.nets[e.net].name;
    let pin = d.pin_path(strictest(d, e.net, true)?.0);
    let diag = graded("P018", false, e.swings > 0, |_| {
        format!("{net} swings through both levels of {pin} before it comes to rest: {} edges in one run that nobody made", e.swings)
    })?;
    let help = "an input that counts edges or wakes up at one takes each of them: put a resistor in the way of the current, close to what switches, \
                or with one that is there a capacitor at the input, larger than what the line has by itself";
    Some(diag.about(net).about(&pin).help(help).data(json!({ "swings": e.swings })))
}

fn wrong_current(d: &Design, s: &ShuntReport) -> Option<Diag> {
    let error = s.error();
    let path = &d.parts[s.shunt].path;
    let taps = s.taps.map(|t| d.pin_path(t));
    let (volts, own) = (format_si(s.extra_volts.abs(), Unit::Volt), format_si(s.amps * s.ohms, Unit::Volt));
    let wrong = if error < 0.0 { "small" } else { "large" };
    let diag = graded("P008", error.abs() > SENSE_FAR, error.abs() > SENSE_NEAR, |_| {
        format!(
            "the current through {path} is measured {:.1} % too {wrong}: copper between it and {} and {} makes {volts} beside its own {own}",
            error.abs() * 100.0,
            taps[0],
            taps[1]
        )
    })?;
    let help = "take the voltage at the inner edges of its two pads, with a thin track of its own for each side that carries nothing else";
    let numbers = json!({ "error": error, "amps": s.amps, "ohms": s.ohms, "extra_volts": s.extra_volts });
    Some(diag.about(path).about(&taps[0]).about(&taps[1]).help(help).data(numbers))
}

fn side(layer: CopperName) -> String {
    match layer {
        CopperName::Top => "on the component side".into(),
        CopperName::Bottom => "on the solder side".into(),
        CopperName::Inner(n) => format!("in layer {} from above", n + 1),
    }
}

/// Pairs that a warning about many of them names beside the worst.
const NAMED: usize = 3;

/// Every error for itself, and one warning for all that are closer than others would have it: one `clearance`
/// for the board makes all of them, and one line repairs them.
fn all_too_close(d: &Design, all: &[Spacing]) -> Vec<Diag> {
    let (mut out, mut near): (Vec<Diag>, Vec<Diag>) =
        all.iter().filter_map(|x| too_close(d, x)).partition(|x| x.severity == Severity::Error);
    let share = |x: &Diag| x.data["gap_mm"].as_f64().unwrap_or(0.0) / x.data["better_mm"].as_f64().unwrap_or(1.0);
    near.sort_by(|a, b| share(a).total_cmp(&share(b)));
    let mut near = near.into_iter();
    let Some(mut worst) = near.next() else { return out };
    let rest: Vec<Diag> = near.collect();
    if !rest.is_empty() {
        let name = |x: &Diag| format!("{} and {}", x.subject[0], x.subject[1]);
        let mut named: Vec<String> = rest.iter().take(NAMED).map(name).collect();
        if rest.len() > NAMED {
            named.push(format!("{} pairs more", rest.len() - NAMED));
        }
        worst.message += &format!("; the same goes for {}", named.join(", "));
        worst.data["others"] = rest.iter().map(|x| json!({ "nets": x.subject, "numbers": x.data })).collect();
    }
    out.push(worst);
    out
}

/// By the standard and the voltage that is certain it is an error, by what others ask for and the
/// voltage that is possible a warning.
fn too_close(d: &Design, x: &Spacing) -> Option<Diag> {
    let cover = match x.layer {
        CopperName::Inner(_) => Cover::Laminate,
        _ if x.bare => Cover::Bare,
        _ => Cover::Mask,
    };
    let [a, b] = [x.nets.0, x.nets.1].map(|n| d.nets[n].name.as_str());
    let (least, better) = (least_mm(cover, x.least_volts), better_mm(cover, x.most_volts));
    let broken = x.least_volts > FROM_VOLTS && x.gap_mm < least - 1e-6;
    let diag = graded("P011", broken, x.gap_mm < better - 1e-6, |broken| {
        let (volts, must) = if broken { (x.least_volts, least) } else { (x.most_volts, better) };
        let (gap, (x_mm, y_mm)) = (x.gap_mm, x.at);
        let up_to = if broken { "" } else { "up to " };
        format!(
            "{a} and {b} have {up_to}{volts:.0} V between them and come within {gap:.2} mm at {x_mm:.1} mm {y_mm:.1} mm {}: it takes {must} mm",
            side(x.layer)
        )
    })?;
    let help = match cover {
        Cover::Laminate => "move the tracks or areas in this layer apart; a larger `clearance` in `rules` does it for all nets",
        Cover::Mask => {
            "move them apart: the mask between them is thin and may have holes; a larger `clearance` in `rules` does it for all nets"
        }
        Cover::Bare => "nothing covers pads: move the two parts apart, or turn one of them",
    };
    let numbers = json!({
        "gap_mm": x.gap_mm, "least_mm": least, "better_mm": better, "x_mm": x.at.0, "y_mm": x.at.1,
        "least_volts": x.least_volts, "most_volts": x.most_volts,
    });
    Some(diag.about(a).about(b).help(help).data(numbers))
}

fn overshoot(d: &Design, x: &HotLoop) -> Option<Diag> {
    let name = |p: PartId| d.parts[p].path.as_str();
    let (high, low) = (name(x.high), name(x.low));
    let (Some(henries), false) = (x.henries, x.capacitors.is_empty()) else {
        let text = match x.capacitors.is_empty() {
            true => format!("nothing beside {high} and {low} holds their supply: no capacitor lies between it and ground"),
            false => format!("no copper closes the way from the capacitors through {high} and {low} and back"),
        };
        let help = "put a ceramic capacitor right beside the two, from the supply of the upper one to the ground of the lower one";
        return Some(Diag::warning("P009", text).about(high).about(low).help(help));
    };
    let p = x.peak?;
    let path = name(p.part);
    let (peak, limit, supply) = (p.volts, p.limit_volts, x.supply_volts);
    // Where the current runs inside the parts is an estimate; what is too much without them is not.
    let diag = graded("P009", x.least_volts.is_some_and(|v| v > p.limit_volts), p.volts > p.limit_volts, |broken| {
        let (nano, amps) = (henries * 1e9, format_si(x.amps, Unit::Ampere));
        let verb = if broken { "gets" } else { "may get" };
        format!(
            "{path} {verb} {peak:.1} V when it turns off {amps}, its limit is {limit:.0} V: {nano:.1} nH between it and its capacitors come on top of {supply:.0} V"
        )
    })?;
    let help = "bring the capacitors closer, with ground in the layer right below all of it; or turn off more slowly with a larger \
                resistor at the gate, or take a transistor for more volts";
    let numbers = json!({
        "volts": p.volts, "limit_volts": p.limit_volts, "supply_volts": x.supply_volts,
        "henries": henries, "amps": x.amps, "seconds": p.seconds, "least_volts": x.least_volts,
    });
    Some(diag.about(path).help(help).data(numbers))
}

fn radiation(d: &Design, e: &EmissionReport) -> Option<Diag> {
    let over = e.dbuv_per_m - e.limit_dbuv_per_m;
    let (net, f) = (&d.nets[e.net].name, format_si(e.hertz, Unit::Hertz));
    let (field, limit) = (e.dbuv_per_m, e.limit_dbuv_per_m);
    let diag = graded("P005", over > EMISSION_ERROR_DB, over > 0.0, |broken| match broken {
        true => format!("{net} radiates about {field:.0} dBuV/m at {f}, homes allow {limit:.0} dBuV/m"),
        false => format!("{net} may radiate up to {field:.0} dBuV/m at {f}, homes allow {limit:.0} dBuV/m"),
    })?;
    let help =
        "keep its track short and over unbroken ground, slow its edges with a resistor at the driver, or filter what leaves the board";
    Some(diag.about(net).help(help).data(json!({ "hertz": e.hertz, "dbuv_per_m": field, "limit_dbuv_per_m": limit })))
}
