//! What a finding says: what broke, by how much, where the limit comes from, and
//! what to do about it.

use super::acts::What;
use super::attack::{Attack, Cause, During, Move, time, volts};
use super::device::{Spared, Surface, Wired};
use super::harm::{self, HEAT_SECONDS, Harm};
use super::lists::{Clamp, Facts, shown};
use super::proof::Proof;
use super::stand::Seen;
use super::unseen::{Beyond, Unseen};
use nihilo_ir::math::Exact as _;
use nihilo_ir::*;
use nihilo_native::judge::Overload;
use serde_json::json;
use std::collections::BTreeSet;

/// No scenario says anything about a device that is already at work.
pub fn mute(d: &Design) -> Diag {
    let why = match d.scenarios.len() {
        0 => "the device has no scenario",
        _ => {
            "no scenario expects anything of a device at work that a dead one, or one whose firmware stands still, \
             would not do as well"
        }
    };
    Diag::error("R008", format!("{why}: whether it survives an attack cannot be judged, only what the attack destroys"))
        .help("write a scenario about what the device does all the time, not only once after power-up")
}

/// Promises that say nothing about an attack, because the device breaks them anyway.
pub fn broken(a: &Attack, proof: &Proof) -> Option<Diag> {
    let (name, broken) = (&proof.scenario.name, &proof.broken);
    let list = broken.iter().map(|(e, s)| format!("{e} (seen: {s})")).collect::<Vec<_>>().join(", ");
    let d = if a.cause == Cause::Clock {
        Diag::note(
            "R012",
            format!("if `hal_millis()` does not begin at 0, `{name}` breaks promises long before that clock begins anew: {list}"),
        )
        .help("the firmware takes the clock for the time since the start; nobody knows what these promises are worth after 49.7 days")
    } else if proof.cut_short {
        Diag::note("R012", format!("without what `{name}` does to the supply it does not hold what it promises: {list}"))
            .help("no attack was judged by these promises, as nobody pulls the plug of a device that is stuck; if they matter, write a scenario that leaves the supply alone")
    } else {
        Diag::warning("R012", format!("`{name}` breaks promises before anybody attacks the device: {list}"))
            .help("let the device pass `nihilo sim` first: no attack was judged by these promises")
    };
    let texts: Vec<&String> = broken.iter().map(|b| &b.0).collect();
    (!broken.is_empty()).then(|| d.data(json!({ "scenario": name, "broken": texts })))
}

/// What the device does to itself before anybody attacks it.
pub fn own_load(facts: &Facts, o: &Overload) -> Diag {
    let d = facts.d;
    let text = format!(
        "{}: {} of {} without any attack, the limit is {} ({})",
        o.subject,
        o.what,
        harm::amount(o, o.value),
        harm::amount(o, o.limit),
        source(d, o, d.limits.ambient_c.max)
    );
    let cure = (o.what == PROTECTION).then(|| more_resistance(facts, None, o)).flatten();
    Diag::warning("R013", text)
        .at_opt(d.parts[o.part].origin.as_ref())
        .about(&o.subject)
        .help(cure.unwrap_or_else(|| usual_cure(o)))
        .data(json!({ "what": o.what, "value": o.value, "limit": o.limit }))
}

pub fn not_simulated(d: &Design, a: &Attack, why: &Diag) -> Diag {
    let mut out = Diag::error("R007", format!("could not be simulated: {}", why.message));
    out.subject = why.subject.clone();
    let help = beyond_its_range(d, a).unwrap_or_else(|| {
        "take it as not survived until it can be: simplify the circuit at this place, or report the message above".to_string()
    });
    out.help(help).data(json!({ "reason": why.code, "category": a.category }))
}

/// A supply of the harness that cannot be what the attack makes of it, because its stimulus ends before.
fn beyond_its_range(d: &Design, a: &Attack) -> Option<String> {
    let set = |(_, m): &(f64, Move)| match m {
        Move::Set { part, stimulus, value, .. } => {
            let s = d.def(*part).stimuli.iter().find(|s| s.name == *stimulus)?;
            Some((*part, s, s.range?, *value))
        }
        _ => None,
    };
    let (part, s, range, _) = a.moves.iter().filter_map(set).find(|(.., range, value)| !range.contains(*value))?;
    let same = a.moves.iter().filter_map(set).filter(|x| x.0 == part && x.1.name == s.name).map(|x| x.3);
    let range = same.fold(range, |r, v| Range::new(r.min.min(v), r.max.max(v)));
    Some(format!(
        "let the stimulus `{}` of `{}` go from {} at least: its range is what the attacks can make of it, and a supply sags, \
         fails and rises again",
        s.name,
        d.def(part).name,
        range.show(s.default.unit)
    ))
}

/// More volts than the part is made for, for a few nanoseconds: neither harm nor safety is known.
pub fn nobody_knows(facts: &Facts, o: &Overload) -> Diag {
    let volts = |v: f64| format_si(format!("{v:.2e}").parse().unwrap_or(v), Unit::Volt);
    let (value, limit) = (volts(o.value), volts(o.limit));
    if o.what == harm::BACKWARDS {
        let text = format!(
            "{} gets to {value}, and its package does not say how far below ground it may: whether it survives that nobody has told",
            o.subject
        );
        return Diag::warning("R028", text)
            .at_opt(facts.d.parts[o.part].origin.as_ref())
            .about(&o.subject)
            .help("a diode or a transistor against wrong polarity in front of it; or, if the datasheet has a lower limit, say it: `absolute -0.3V..`")
            .data(json!({ "volts": o.value }));
    }
    let text = format!(
        "{} has {value} across it while a spark strikes, and is made for {limit}: whether it survives that nobody has told",
        o.subject
    );
    let (text, help) = if o.what == harm::SPARK_UNTOLD {
        let text = format!(
            "{} gets to {value} while a spark strikes, and its package names no limit: whether it survives that nobody has told",
            o.subject
        );
        (text, "a clamp right at the contact; or say in the package what the datasheet has, `absolute` or the `supply` of its protection")
    } else {
        (
            text,
            "a clamp right at the contact takes the spark before it, or several resistors in series, or a part that its maker has tested for sparks",
        )
    };
    Diag::note("R020", text)
        .at_opt(facts.d.parts[o.part].origin.as_ref())
        .about(&o.subject)
        .help(help)
        .data(json!({ "volts": o.value, "limit_volts": o.limit }))
}

/// Contacts that no spark was sent into.
pub fn untouched(spared: &Spared) -> Option<Diag> {
    let Spared { grounded, loose, inside, wired } = spared;
    let mut parts = Vec::new();
    if !grounded.is_empty() {
        parts.push(format!("{} (on ground)", grounded.join(", ")));
    }
    if !loose.is_empty() {
        parts.push(format!("{} (not connected)", loose.join(", ")));
    }
    if !inside.is_empty() {
        parts.push(format!("{} (in the housing of the connector)", inside.join(", ")));
    }
    // As the source writes it.
    let class = |s: &Wired| json!(s.class).as_str().unwrap_or_default().replace('_', "-");
    for s in wired {
        parts.push(format!("{} (wired to the harness, but {} is of class `{}`)", s.pins.join(", "), s.part, class(s)));
    }
    let text = format!("contacts that were not struck: {}", parts.join("; "));
    let mut help = Vec::new();
    if !wired.is_empty() {
        help.push("no spark and no wrong wire was tried there: if hands or cables reach them, say `class connector` in the package");
    }
    if !grounded.is_empty() {
        help.push("a spark into ground lifts the whole device, which only a measurement on the finished one can judge");
    }
    let named = |s: &Wired| json!({ "part": s.part, "class": class(s), "pins": s.pins });
    let data = json!({ "ground": grounded, "open": loose, "inside": inside, "spared": wired.iter().map(named).collect::<Vec<_>>() });
    (!parts.is_empty()).then(|| {
        let note = Diag::note("R009", text).data(data);
        if help.is_empty() { note } else { note.help(help.join("; ")) }
    })
}

/// What instruments could do to the device and no scenario asks for.
pub fn unasked(surface: &Surface) -> Option<Diag> {
    let names = &surface.unasked;
    let text = format!("not turned, because no scenario does: {}", names.join(", "));
    let help = "set it in a scenario if the device has to live with it: it is then turned as far as scenarios turn it";
    (!names.is_empty()).then(|| Diag::note("R018", text).help(help).data(json!({ "stimuli": names })))
}

/// What the world may do without any promise of any scenario finding anything else.
pub fn unseen(all: &[Unseen]) -> Option<Diag> {
    let names: Vec<&str> = all.iter().filter(|u| u.shown_by.is_none()).map(|u| u.name.as_str()).collect();
    let mut long: Vec<&(String, f64)> = all.iter().filter(|u| u.shown_by.is_none()).flat_map(|u| &u.too_long).collect();
    long.sort_by(|a, b| a.0.cmp(&b.0));
    long.dedup();
    let mut text =
        format!("turned from end to end, and no promise of any scenario that was tried finds anything else: {}", names.join(", "));
    if !long.is_empty() {
        let all: Vec<String> = long.iter().map(|(name, s)| format!("`{name}` ({})", format_si(*s, Unit::Second))).collect();
        text += &format!("; not every one was tried with {}, which would take long", all.join(", "));
    }
    let help = "that the device stood it says nothing about it: if it is there to notice this, write a scenario that promises what it \
                does then; if not, all is well";
    (!names.is_empty()).then(|| {
        Diag::note("R022", text).help(help).data(json!({ "stimuli": names, "too_long": long.iter().map(|x| &x.0).collect::<Vec<_>>() }))
    })
}

/// Where only survival was judged.
/// Scenarios that say nothing about what the world does, for a device at work cannot play them.
pub fn not_played(all: &[Unseen]) -> Option<Diag> {
    let names: BTreeSet<&String> = all.iter().filter(|u| u.shown_by.is_none()).flat_map(|u| &u.not_played).collect();
    let list = names.iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
    let text =
        format!("a device that is at work already does not do as it is written in {list}, so nobody looked there at what the world does");
    let help = "an attack finds the device at work, and nobody switches it off or pulls its supply meanwhile: write a scenario that begins \
                like that and promises the same. If it is no event but how one piece differs from the next, say `differs` at the \
                stimulus: then every scenario is played as it is written";
    (!names.is_empty()).then(|| Diag::note("R027", text).help(help).data(json!({ "scenarios": names })))
}

/// Scenarios that were too long for pieces that differ.
pub fn untried(all: &[(String, f64)]) -> Option<Diag> {
    let names: Vec<String> = all.iter().map(|(name, s)| format!("`{name}` ({})", format_si(*s, Unit::Second))).collect();
    let text = format!(
        "nobody tried a device of other pieces in {}: that would take long, or it speaks of another number of devices",
        names.join(", ")
    );
    let help = "what those scenarios promise is only known for the usual piece; a shorter one that promises the same is tried";
    let data = json!({ "scenarios": all.iter().map(|x| &x.0).collect::<Vec<_>>() });
    (!all.is_empty()).then(|| Diag::note("R026", text).help(help).data(data))
}

pub fn beyond(all: &[Beyond]) -> Option<Diag> {
    let one = |b: &Beyond| {
        let end = |word: &str, v: Option<f64>| v.map(|v| format!("{word} {}", format_si(v, b.unit)));
        let ends: Vec<String> = [end("below", b.below), end("above", b.above)].into_iter().flatten().collect();
        format!("{} {}", b.name, ends.join(" and "))
    };
    let names: Vec<String> = all.iter().map(one).collect();
    let text = format!("no scenario goes there, so nobody looked at what the device measures and tells: {}", names.join(", "));
    let help = "the attacks went to the ends and judged only that nothing breaks and that all is well afterwards; for a value that it will \
                meet, write a scenario that promises what it says and does there. If it is no event but how one piece differs from the \
                next, say `differs` at the stimulus: then every promise has to hold at both ends";
    let data: Vec<_> = all.iter().map(|b| json!({ "stimulus": b.name, "below": b.below, "above": b.above })).collect();
    (!all.is_empty()).then(|| Diag::note("R023", text).help(help).data(json!({ "beyond": data })))
}

/// Findings about the work of the device.
pub fn function(facts: &Facts, a: &Attack, proof: &Proof, seen: &Seen) -> Vec<Diag> {
    let d = facts.d;
    let mut out = Vec::new();
    let verdict = seen.verdict.unwrap_or(Verdict::Stuck);
    let list = |all: &[(String, String)]| all.iter().map(|(e, s)| format!("{e} (seen: {s})")).collect::<Vec<_>>().join(", ");
    let scenario = seen.scenario.as_ref().unwrap_or(&proof.scenario.name);
    let data = json!({
        "cause": a.cause.to_string(), "scenario": scenario, "missed": missed(seen), "symptoms": seen.symptoms,
        "power_cut_helps": seen.needs_power_cut, "played_from": seen.played_from,
    });
    // The times of a scenario count from there, and the device was in the middle of something.
    let played = seen.played_from.filter(|t| *t > 0.0).map_or(String::new(), |t| format!(" (played from {} on)", time(t)));
    let state = if seen.symptoms.is_empty() { String::new() } else { format!("; {}", seen.symptoms.join(", ")) };
    if verdict == Verdict::Stuck && !a.lasts {
        let helped = match seen.needs_power_cut {
            Some(true) => "; it works again once the supply was gone for 2 s",
            Some(false) => "; not even without the supply for 2 s",
            None => "",
        };
        let text =
            format!("the device does not find back to work within 10 s: `{scenario}` misses {}{played}{state}{helped}", list(&seen.missed));
        let help = match &seen.counts_from {
            Some(knob) => format!(
                "the scenario may not have begun where it did the first time: a device counts `{knob}` from where the knob stood when it \
                 started or noticed a detent last, and it turns too far to try every place. Let `{scenario}` first turn it as far as the \
                 setting goes, and count from there"
            ),
            None => way_back(a),
        };
        out.push(Diag::error("R004", text).help(help).data(data));
    } else if verdict == Verdict::Shifted && !a.lasts {
        let each = |(promise, now, before): &(String, String, String)| format!("{promise} (seen: {now}, before {before})");
        let all = seen.beside.iter().map(each).collect::<Vec<_>>().join(", ");
        let text = format!("the device works, but 10 s later `{scenario}` still misses by a little: {all}");
        let help = "if the device may have that value the promise is written too tight: give it the room that such an attack takes; \
                    if not, find out what keeps it there, a capacitor that nothing discharges for instance";
        out.push(Diag::error("R019", text).help(help).data(data));
    } else if verdict > a.tolerated() && a.during != During::Nothing {
        let trouble =
            if seen.missed.is_empty() { "it needs a while to work again".to_string() } else { format!("missed {}", list(&seen.missed)) };
        let text = format!("the device has to work all the time here: `{scenario}` {trouble}{played}{state}");
        out.push(Diag::error("R005", text).help(steadier(a)).data(data));
    }
    if !seen.otherwise_seen.is_empty() {
        let knob = if let Cause::Knob { name, .. } = &a.cause { name } else { &a.name };
        let text = format!("`{scenario}` misses {}: nobody has told whether that is right", list(&seen.otherwise_seen));
        out.push(
            Diag::note("R014", text)
                .about(knob)
                .help(format!("write a scenario that sets `{knob}` so far and promises what the device does then"))
                .data(json!({ "scenario": scenario, "missed": seen.otherwise_seen.iter().map(|o| &o.0).collect::<Vec<_>>() })),
        );
    }
    if let Some((_, said)) = seen.otherwise.first() {
        let expected = seen.otherwise.iter().map(|(expected, _)| expected.as_str()).collect::<Vec<_>>().join(", ");
        let knob = if let Cause::Knob { name, .. } = &a.cause { Some(name) } else { None };
        let help = match knob {
            Some(name) => format!("write a scenario that sets `{name}` so far and promises what the device does then"),
            None => "if the text is about the supply all is well: write a scenario with another supply, and what it promises then".into(),
        };
        out.push(
            Diag::note(
                "R014",
                format!("`{scenario}` misses {expected}, and the device says `{said}`: nobody has told whether that is right"),
            )
            .about(knob.unwrap_or(&a.name))
            .help(help)
            .data(json!({ "scenario": scenario, "missed": seen.otherwise.iter().map(|o| &o.0).collect::<Vec<_>>(), "said": said })),
        );
    }
    for l in &seen.faults {
        let text = format!("{}: {}", l.part, l.text);
        let origin = d.part_by_path(&l.part).and_then(|p| d.parts[p].origin.as_ref());
        // On a disturbed bus the nonsense comes from the attack, not from the device.
        let severity = if matches!(a.cause, Cause::Bus { .. }) { Severity::Note } else { Severity::Warning };
        out.push(
            Diag::new("R010", severity, text)
                .at_opt(origin)
                .about(&l.part)
                .help("the part is used in a way its datasheet does not cover, so nobody can promise what the real one does")
                .data(json!({ "at": l.at })),
        );
    }
    if let Some(f) = seen.memory {
        let text = format!(
            "the stack runs into the data: {} bytes of stack and {} of data in {} bytes of RAM",
            f.stack_bytes,
            f.ram_bytes - f.stack_bytes,
            f.ram_total
        );
        out.push(
            Diag::error("R011", text)
                .help("limit how much the firmware keeps of what it receives, and keep large arrays off the stack")
                .data(json!({ "stack": f.stack_bytes, "ram": f.ram_bytes, "total": f.ram_total })),
        );
    }
    for (pin, count) in &seen.doubts {
        let path = d.pin_path(*pin);
        let often = if *count == 1 { "once".to_string() } else { format!("{count} times") };
        let text = format!("{path} left the guaranteed level {often} without switching: another chip of the same type may switch there");
        out.push(
            Diag::warning("R006", text)
                .at_opt(d.parts[pin.part].origin.as_ref())
                .about(path)
                .help("filter the signal, or drive it harder")
                .data(json!({ "count": count })),
        );
    }
    out
}

/// The promises without what was seen instead, which differs from attack to attack.
fn missed(seen: &Seen) -> Vec<&str> {
    seen.missed.iter().map(|(expected, _)| expected.as_str()).collect()
}

fn way_back(a: &Attack) -> String {
    let cure = match &a.cause {
        Cause::Bus { .. } => {
            "let the firmware watch the time of every transfer; after a timeout it has to clock SCL nine times, send a stop and set up \
             the parts on the bus again"
        }
        Cause::Serial { .. } => {
            "bound the length of a line, drop what does not fit, clear overrun and framing errors in the receiver, and let a watchdog \
             restart what hangs"
        }
        Cause::Supply { .. } => {
            "after every start assume nothing about parts that kept their supply: reset or set them up again; let a watchdog restart \
             what hangs"
        }
        Cause::Twice { .. } => {
            "look at what the firmware does when one comes while it still deals with the other, and let \
             every state have a way out"
        }
        Cause::Finger { .. } => "let the firmware wait for the contact to settle, and never wait without end for its release",
        _ => "let a watchdog restart the firmware when it does not get through its main loop, and set up all parts again",
    };
    let does = match (&a.uses, &a.cause) {
        (Some(What::Sends(_, text)), _) => format!("sends `{}`", shown(text)),
        (Some(_), Cause::Twice { what, .. }) => format!("does this ({what})"),
        (Some(_), Cause::Finger { button }) => format!("presses {button}"),
        (Some(_), Cause::Knob { name, .. }) => format!("turns {name} so far"),
        _ => return cure.into(),
    };
    format!("{cure}; or if the device is meant to do this, write a scenario that {does}, and tells what comes of it and what ends it")
}

/// Names the pieces that are enough for a broken promise.
pub fn blamed(d: &Design, moves: &[Move], f: &mut Diag) {
    let named: Vec<(String, Option<&str>)> = moves.iter().filter_map(|m| piece(d, m)).collect();
    let names: Vec<&str> = named.iter().map(|(name, _)| name.as_str()).collect();
    let cure = match named.as_slice() {
        [(name, Some(brief))] => {
            format!("{name} is enough for this ({brief}): let the device cope with it, or allow for it in the scenario")
        }
        [(name, None)] => format!("{name} is enough for this: choose a value with more distance to the limits, or a closer tolerance"),
        [] => return,
        _ => format!("together these are enough for this: {}; every piece within its tolerance has to do", names.join(", ")),
    };
    f.data["enough"] = json!(names);
    f.help = Some(cure);
}

/// `r1 at 990ohm`, or a knob of a part with what the package says about it.
fn piece<'d>(d: &'d Design, m: &Move) -> Option<(String, Option<&'d str>)> {
    let short = |value: f64, unit| format_si(format!("{value:.2e}").parse().unwrap_or(value), unit);
    match m {
        Move::Param { part, param, value, .. } => {
            let unit = match param.as_str() {
                "ohms" => Unit::Ohm,
                "farads" => Unit::Farad,
                _ => Unit::Volt,
            };
            let source = d.def(*part).is_virtual().then_some("a source may be so far off");
            Some((format!("{} at {}", d.parts[*part].path, short(*value, unit)), source))
        }
        Move::Set { part, stimulus, value, .. } => {
            let s = d.def(*part).stimuli.iter().find(|s| s.name == *stimulus)?;
            Some((format!("`{}.{stimulus}` at {}", d.parts[*part].path, short(*value, s.default.unit)), Some(&s.brief)))
        }
        _ => None,
    }
}

fn steadier(a: &Attack) -> String {
    match &a.cause {
        Cause::Pieces => {
            "every piece within its tolerance has to do: choose values with more distance to the limits, or closer tolerances".into()
        }
        Cause::Clock => "hal_millis() begins anew at 0 after 49.7 days and hal_micros() after 72 minutes, here in the middle of the \
             scenario: compare how much time has gone by, `hal_millis() - since >= 500`, and never two moments with each other"
            .into(),
        Cause::Supply { .. } => {
            "the source is within what is allowed: leave the regulator more headroom, or add capacitance behind it".into()
        }
        Cause::Heat { .. } => {
            "the device is within its own limits: find the part that changes with temperature, or narrow `ambient`".into()
        }
        Cause::Knob { name, .. } => {
            let cope = format!("this is within the declared range of `{name}`: the firmware has to cope with every value");
            match a.during {
                During::Calm => format!(
                    "{cope}; or if the device is meant to do this, write a scenario that sets `{name}` so far, and tells what comes of it"
                ),
                _ => cope,
            }
        }
        Cause::Finger { button } => format!(
            "contacts of the type of {button} may bounce this long: let the firmware take a new level only when it has lasted longer"
        ),
        _ => "nothing of this is beyond what the device promises to stand".into(),
    }
}

/// A cable that swings at a supply of 5 V stays below 10 V, for some microseconds. No datasheet says
/// what that does, and boards for 5 V are built without anything against it: worth a warning, no
/// proof of damage.
pub fn is_low_swing(facts: &Facts, a: &Attack) -> bool {
    const LOW_VOLTS: f64 = 5.5;
    let Cause::Supply { feed } = &a.cause else { return false };
    a.swings && facts.surface.feeds.iter().any(|f| f.name == *feed && f.volts <= LOW_VOLTS)
}

/// Something was driven beyond what its datasheet allows.
pub fn damage(facts: &Facts, a: &Attack, Harm { load: o, hung }: &Harm) -> Diag {
    let d = facts.d;
    let code = if harm::is_strike(o) { "R002" } else { "R003" };
    let from = source(d, o, a.hottest.unwrap_or(d.limits.ambient_c.max));
    let text = format!("{}: {} of {}, the limit is {} ({from})", o.subject, o.what, harm::amount(o, o.value), harm::amount(o, o.limit));
    // A wire that holds it down is the attack itself.
    let by_hand = matches!(a.cause, Cause::Wire { .. } | Cause::Exchange { .. });
    let hung = hung.as_ref().filter(|_| !by_hand).map(|h| (d.nets[h.net].name.as_str(), h));
    let text = match hung {
        Some((net, h)) => format!("{text}; {net} has hung at {} instead of {} since then", volts(h.volts), volts(h.nominal)),
        None => text,
    };
    let help = match hung {
        Some((net, h)) => format!(
            "look for what holds {net} down: it takes at {} what {} can give there, so the supply never gets up again. Switch that \
             on only once {net} stands, or let it take less below its voltage",
            volts(h.volts),
            d.parts[o.part].path
        ),
        None => cure(facts, a, o),
    };
    let data = json!({ "cause": a.cause.to_string(), "what": o.what, "value": o.value, "limit": o.limit });
    let said = if is_low_swing(facts, a) { Diag::warning(code, text) } else { Diag::error(code, text) };
    said.at_opt(d.parts[o.part].origin.as_ref()).about(&o.subject).help(help).data(match hung {
        Some((net, h)) => {
            let mut data = data;
            data["hung"] = json!({ "net": net, "volts": h.volts, "nominal": h.nominal });
            data
        }
        None => data,
    })
}

/// Where a limit comes from.
fn source(d: &Design, o: &Overload, hottest: f64) -> String {
    let def = d.def(o.part);
    match o.what {
        harm::SPARK_AMPS | harm::SPARK_COULOMBS => match def.ratings.esd_hbm_volts {
            Some(v) => format!("{}, {} human body model", def.name, volts(v)),
            None => format!("2kV human body model: {} says nothing", def.name),
        },
        "chip temperature on the hottest day" => {
            format!("{}, heat of the worst {} at {}", def.name, format_si(HEAT_SECONDS, Unit::Second), format_si(hottest, Unit::Celsius))
        }
        PROTECTION if clamp_limit(d, o).is_none() => format!("the usual one: {} says nothing", def.name),
        _ => format!("datasheet of {}", def.name),
    }
}

fn clamp_limit(d: &Design, o: &Overload) -> Option<f64> {
    let pin = o.subject.rsplit('.').next()?;
    d.def(o.part).pins[d.def(o.part).pin(pin)?].clamp_max_amps
}

fn cure(facts: &Facts, a: &Attack, o: &Overload) -> String {
    let d = facts.d;
    if o.what == PROTECTION
        && let Some(cure) = more_resistance(facts, Some(a), o)
    {
        return cure;
    }
    match (&a.cause, o.what) {
        (Cause::Spark { .. }, harm::SPARK) => "take a clamp that is rated for a contact discharge of so many volts".into(),
        (Cause::Spark { contact, net, .. }, _) => against_sparks(facts, contact, *net, o),
        (Cause::Wire { contact, net, .. }, "voltage") => {
            let name = &d.nets[*net].name;
            format!(
                "{contact} leads straight to {name}: leave the contact open, or let current only leave the device, through a diode \
                 (`diode/1n4148w`) or a switch (`transistor/ao3401a`)"
            )
        }
        (Cause::Exchange { contacts }, _) => format!(
            "give the connector a shape or an order in which {contacts} cannot be mixed up, or limit the current with series resistors"
        ),
        (Cause::Wire { contact, .. }, _) => format!("limit the current at {contact} with a series resistor or a switch that opens"),
        (Cause::Supply { feed }, "voltage") => {
            let net = facts.surface.feeds.iter().find(|f| f.name == *feed).map(|f| f.net);
            let clamp = net.map_or("a TVS diode".to_string(), |net| clamp(facts, net));
            if a.swings {
                return format!(
                    "the cable and the ceramic capacitors swing: put an electrolytic capacitor of several times their capacitance and \
                     about 0.5 ohm beside them, or clamp the supply behind {feed} with {clamp}"
                );
            }
            format!(
                "clamp the supply behind {feed} with {clamp}, or keep the wrong one away with a P-channel transistor \
                 (`transistor/ao3401a`)"
            )
        }
        _ => usual_cure(o),
    }
}

/// What to put between a net and ground against too much voltage.
fn clamp(facts: &Facts, net: NetId) -> String {
    clamp_above(facts, net, 0.0)
}

/// The highest supply in the plugs in which this net has a contact.
fn beside(d: &Design, net: NetId) -> f64 {
    let plugs = d.pins_on(net).map(|(r, _)| r.part).filter(|p| d.def(*p).class == PartClass::Connector);
    plugs.flat_map(|p| d.parts[p].pins.iter().flatten()).filter_map(|n| d.nets[*n].volts).fold(0.0, f64::max)
}

/// The same for a net that may get so many volts.
fn clamp_above(facts: &Facts, net: NetId, least: f64) -> String {
    // Signals are of 5 V at most.
    const SIGNAL_VOLTS: f64 = 5.0;
    // A supply is not always at its nominal voltage: a clamp begins to conduct above this much of it.
    const ROOM: f64 = 1.1;
    // Among those that begin at nearly the same voltage the current decides.
    const ALIKE: f64 = 1.25;
    let fed = || facts.surface.feeds.iter().find(|f| f.net == net).map(|f| f.volts);
    let supply = facts.d.nets[net].volts.filter(|v| *v > 0.0).or_else(fed);
    let v = supply.unwrap_or(SIGNAL_VOLTS).max(least);
    let quiet = || facts.clamps.iter().filter(|c| c.volts >= v * ROOM);
    let lowest = quiet().map(|c| c.volts).fold(f64::INFINITY, f64::min);
    let mut fitting = quiet().filter(|c| c.volts <= lowest * ALIKE);
    // On a signal a large one would be a large capacitor.
    let one = if supply.is_some() { fitting.next_back() } else { fitting.next() };
    // One that conducts far above the supply protects nothing.
    match one.filter(|c| c.volts <= 2.0 * v) {
        Some(Clamp { package, mpn: Some(mpn), .. }) => format!("a TVS diode (`{package}`, {mpn})"),
        Some(Clamp { package, .. }) => format!("a TVS diode (`{package}`)"),
        None if supply.is_some() => format!("a TVS diode for {}", volts(v)),
        None => "a TVS diode".into(),
    }
}

/// A clamp at the contact takes the spark, a resistor behind it what is left, or a coil where a load has to be fed. Says
/// which of them is missing.
fn against_sparks(facts: &Facts, contact: &str, net: NetId, o: &Overload) -> String {
    const ENOUGH_OHMS: f64 = 100.0;
    let d = facts.d;
    let clamped = d.pins_on(net).any(|(r, _)| d.def(r.part).ratings.esd_contact_volts.is_some());
    let own = harm::own_diodes(d);
    let carries = pin_net(d, o).is_some_and(|pin| own.iter().any(|x| x.is_of(o.part) && x.nets().contains(&pin)));
    let resistor = pin_net(d, o).and_then(|pin| {
        let between = |part: PartId, class| d.parts[part].pins.contains(&Some(pin)) && d.def(part).class == class;
        let ohms = |part: PartId| d.parts[part].params.get("value").map_or(0.0, |q| q.value);
        let enough = |p: &PartId| match carries {
            true => between(*p, PartClass::Inductor),
            false => between(*p, PartClass::Resistor) && ohms(*p) >= ENOUGH_OHMS,
        };
        d.pins_on(net).map(|(r, _)| r.part).find(enough)
    });
    let resistor = resistor.map(|p| &d.parts[p].path);
    // A wire that slips to the supply beside it burns a clamp for less. Where the pin itself does not stand that supply,
    // no clamp helps against it.
    let stands = d.def(o.part).pin(o.subject.rsplit('.').next().unwrap_or("")).and_then(|pin| d.def(o.part).pins[pin].absolute);
    let least = Some(beside(d, net)).filter(|v| stands.is_some_and(|a| a.max > *v)).unwrap_or(0.0);
    let clamp = format!("put {} from {contact} to ground, right at the connector", clamp_above(facts, net, least));
    let resist = match carries {
        // What a motor takes goes through it as well.
        true => format!("a ferrite bead or a coil for the current of the load between it and {} (`inductor/ilhb1206`)", o.subject),
        false => format!("a series resistor of 100 ohm or more between it and {}", o.subject),
    };
    match (clamped, resistor) {
        (false, Some(r)) => format!("{clamp}; {r} keeps what it leaves away from {}", o.subject),
        (false, None) => format!("{clamp}, and {resist}"),
        (true, None) => format!("the clamp at {contact} leaves a few volts: put {resist}"),
        (true, Some(_)) => usual_cure(o),
    }
}

/// The net of an overloaded pin.
fn pin_net(d: &Design, o: &Overload) -> Option<NetId> {
    let pin = d.def(o.part).pin(o.subject.rsplit('.').next()?)?;
    d.parts[o.part].pins[pin]
}

fn usual_cure(o: &Overload) -> String {
    match o.what {
        "heat" | "chip temperature on the hottest day" => "let less voltage fall across it, draw less through it, or take a larger part",
        "average current" | "average current into its coil" | "driven current" | "effective current" => {
            "draw less through it, or take a part for more"
        }
        "peak current" => "limit what rushes through with a series resistor or a slower switch, or take a part that stands it",
        _ => "choose a part that stands this, or limit what reaches it",
    }
    .to_string()
}

/// The current through a pin comes from a contact. How much resistance has to be
/// between them, if there is such a contact and one knows what is driven there.
fn more_resistance(facts: &Facts, a: Option<&Attack>, o: &Overload) -> Option<String> {
    let d = facts.d;
    let net = pin_net(d, o)?;
    let driven = |net: NetId| match a.map(|a| &a.cause) {
        Some(Cause::Wire { net: at, volts, .. }) if *at == net => Some(*volts),
        _ => facts.surface.serials.iter().find(|s| s.net == net).map(|s| s.volts),
    };
    let contact = |net: NetId| Some((&facts.surface.contacts.iter().find(|c| c.net == net)?.name, driven(net)?.abs()));
    // The resistance there is follows from the current: a part of it is in the
    // driver, and the current lifts the supply of the chip.
    let needed = |volts: f64| {
        let driving = (volts - PROTECTION_VOLTS).max(0.5);
        (driving / (0.8 * o.limit) - driving / o.value.abs()).max(0.0)
    };
    if let Some((name, volts)) = contact(net) {
        let ohms = format_si(at_least(needed(volts), &facts.resistors), Unit::Ohm);
        return Some(format!("put {ohms} in series between {name} and {}", o.subject));
    }
    let resistors = d.pins_on(net).filter(|(r, _)| d.def(r.part).class == PartClass::Resistor);
    let (part, name, volts) = resistors
        .filter_map(|(r, _)| {
            let other = d.parts[r.part].pins.iter().flatten().copied().find(|n| *n != net)?;
            let (name, volts) = contact(other)?;
            Some((r.part, name, volts))
        })
        .next()?;
    let ohms = d.parts[part].params.get("value")?.value;
    Some(format!(
        "raise {} from {} to {} or more: it limits what {name} drives into {}",
        d.parts[part].path,
        format_si(ohms, Unit::Ohm),
        format_si(at_least(ohms + needed(volts), &facts.resistors), Unit::Ohm),
        o.subject
    ))
}

const PROTECTION: &str = "current through the protection";
/// What protection and supply take of a voltage at a contact, roughly.
const PROTECTION_VOLTS: f64 = 0.65;

/// The next value on `stock`, or the next usual one.
fn at_least(ohms: f64, stock: &[f64]) -> f64 {
    let enough = |r: &f64| *r >= 0.999 * ohms;
    let usual = || (0..7).flat_map(|p| series::E12.into_iter().map(move |v| v * 10f64.powi_(p))).find(enough);
    stock.iter().copied().find(enough).or_else(usual).unwrap_or(ohms)
}

#[cfg(test)]
mod tests {
    use super::super::device::Surface;
    use super::super::sample::healthy;
    use super::super::stop::Cut;
    use super::*;
    use nihilo_lang::{Project, describe};

    #[test]
    fn resistors_that_one_can_order() {
        let stock = [470.0, 1e3, 2.2e3];
        assert_eq!([400.0, 470.0, 480.0, 2.2e3].map(|r| at_least(r, &stock)), [470.0, 470.0, 1e3, 2.2e3]);
        assert_eq!([at_least(2.3e3, &stock), at_least(641.0, &[])], [2.7e3, 680.0]);
    }

    fn facts(d: &Design) -> Facts<'_> {
        Facts {
            d,
            surface: Surface::of(d),
            seconds: 1.0,
            idle: 0.0,
            busy: None,
            moments: Vec::new(),
            cuts: Vec::new(),
            blackout: Cut::default(),
            events: Vec::new(),
            commands: Vec::new(),
            resistors: Vec::new(),
            clamps: [("small", None, 6.7, 5.0), ("bus", None, 28.0, 7.0), ("large", None, 7.0, 22.0), ("larger", Some("L14"), 14.0, 30.0)]
                .map(|(name, mpn, volts, amps)| Clamp { package: format!("diode/{name}"), mpn: mpn.map(String::from), volts, amps })
                .to_vec(),
            pressed: Vec::new(),
            elsewhere: Vec::new(),
            lookers: Vec::new(),
            played: Vec::new(),
            untried: Vec::new(),
            plugged: Vec::new(),
            unseen: Vec::new(),
            seed: 1,
        }
    }

    fn net_at(d: &Design, contact: &str) -> NetId {
        let (part, pin) = contact.rsplit_once('.').unwrap();
        let part = d.part_by_path(part).unwrap();
        d.parts[part].pins[d.def(part).pin(pin).unwrap()].unwrap()
    }

    #[test]
    fn only_what_is_missing_is_advised() {
        const CLAMP: &str = "    link.P3 -- trx: Smf5v0a -- GND\n";
        const INPUT: &str = "mcu.uart(serial).rx -- rrx: Res(4.7k) -- link.P3";
        let advice = |clamp: &str, input: &str| {
            let d = healthy(&[(CLAMP, clamp), (INPUT, input)]);
            let (part, what, unit) = (d.part_by_path("mcu").unwrap(), harm::SPARK_AMPS, Unit::Ampere);
            let o = Overload { part, subject: "mcu.PD6".into(), what, value: 9.0, limit: 2.7, unit };
            against_sparks(&facts(&d), "link.P3", net_at(&d, "link.P3"), &o)
        };
        let (bare, resistor) = ("mcu.uart(serial).rx -- link.P3", "mcu.uart(serial).rx -- rrx: Res(470) -- link.P3");
        assert!(advice("", bare).contains("right at the connector, and a series resistor of 100 ohm"), "{}", advice("", bare));
        assert!(advice("", resistor).ends_with("right at the connector; rrx keeps what it leaves away from mcu.PD6"));
        assert!(advice(CLAMP, bare).starts_with("the clamp at link.P3 leaves a few volts: put a series resistor"));
        assert_eq!(advice(CLAMP, resistor), "choose a part that stands this, or limit what reaches it");
    }

    /// A large clamp is a large capacitor, one for 5 V burns at 12 V, and one for 24 V does nothing at 5 V.
    #[test]
    fn a_clamp_suits_its_net() {
        let mut d = healthy(&[]);
        let (signal, supply) = (net_at(&d, "link.P2"), net_at(&d, "usb.j.VBUS"));
        assert_eq!(clamp(&facts(&d), signal), "a TVS diode (`diode/small`)");
        assert_eq!(clamp(&facts(&d), supply), "a TVS diode (`diode/large`)");
        d.nets[supply].volts = Some(12.0);
        assert_eq!(clamp(&facts(&d), supply), "a TVS diode (`diode/larger`, L14)");
        d.nets[supply].volts = Some(20.0);
        assert_eq!(clamp(&facts(&d), supply), "a TVS diode (`diode/bus`)");
        // A wire that slips to the supply in the same plug burns a clamp for less. Only a pin that stands so much is
        // protected by the larger one.
        let (part, beside) = (d.part_by_path("mcu").unwrap(), net_at(&d, "usb.j.CC1"));
        let o = Overload { part, subject: "mcu.PD6".into(), what: harm::SPARK_AMPS, value: 9.0, limit: 2.7, unit: Unit::Ampere };
        let mut advice = |volts: f64, stands: f64| {
            d.nets[supply].volts = Some(volts);
            let (def, pin) = (d.parts[part].def, d.def(part).pin("PD6").unwrap());
            d.defs[def].pins[pin].absolute = Some(Range { min: -0.5, max: stands });
            against_sparks(&facts(&d), "usb.j.CC1", beside, &o)
        };
        assert!(advice(12.0, 32.0).contains("`diode/larger`"));
        assert!(advice(12.0, 6.5).contains("`diode/small`"));
        assert!(advice(5.0, 32.0).contains("`diode/small`"));
        // Above that there is none, and one for far more would do nothing.
        d.nets[supply].volts = Some(48.0);
        assert_eq!(clamp(&facts(&d), supply), "a TVS diode for 48V");
    }

    #[test]
    fn packages_that_are_advised_exist() {
        let p = Project::detached();
        let named = include_str!("explain.rs").split('`').filter(|w| w.starts_with("diode/") || w.starts_with("transistor/"));
        let named: Vec<&str> =
            named.filter(|w| !["small", "large", "larger", "bus"].contains(&&w[6..]) || !w.starts_with("diode/")).collect();
        assert!(named.len() >= 2, "{named:?}");
        for package in named {
            assert!(describe(&p, package).is_ok(), "{package}");
        }
        let clamps = super::super::clamps(&p);
        let fits = |least: f64| clamps.iter().rev().find(move |c| c.volts > least && c.volts < 1.25 * least);
        let strongest = |least: f64| fits(least).map(|c| (c.package.as_str(), c.mpn.as_deref()));
        assert_eq!(strongest(5.5), Some(("diode/tvs", Some("SMAJ5.0A"))), "{clamps:?}");
        // The 5.0SMDJ24A bears 129 A, the SMDJ24A 77.1 A, the SMBJ24CA of `smbj` 15.5 A. It is the only one of its package.
        assert_eq!(strongest(26.4), Some(("diode/5-0smdj", None)), "{clamps:?}");
        // That of the SMDJ24A has one for 48 V as well, so its name alone would not do.
        let second = clamps.iter().find(|c| c.package == "diode/smdj" && c.volts < 1.25 * 26.4);
        assert_eq!(second.and_then(|c| c.mpn.as_deref()), Some("SMDJ24A"), "{clamps:?}");
    }
}
