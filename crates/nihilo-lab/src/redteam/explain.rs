//! What a finding says: what broke, by how much, where the limit comes from, and
//! what to do about it.

use super::attack::{Attack, Cause, During, volts};
use super::device::rails;
use super::harm::{self, HEAT_SECONDS};
use super::lists::Facts;
use super::proof::Proof;
use super::stand::Seen;
use nihilo_ir::*;
use nihilo_native::judge::Overload;
use serde_json::json;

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
pub fn broken(proof: &Proof) -> Option<Diag> {
    let list = proof.broken.iter().map(|(e, s)| format!("{e} (seen: {s})")).collect::<Vec<_>>().join(", ");
    let text = format!("`{}` breaks promises before anybody attacks the device: {list}", proof.scenario.name);
    (!proof.broken.is_empty()).then(|| {
        Diag::warning("R012", text)
            .help("let the device pass `nihilo sim` first: no attack was judged by these promises")
            .data(json!({ "scenario": proof.scenario.name, "broken": proof.broken.iter().map(|b| &b.0).collect::<Vec<_>>() }))
    })
}

pub fn not_simulated(a: &Attack, why: &Diag) -> Diag {
    let mut d = Diag::error("R007", format!("could not be simulated: {}", why.message));
    d.subject = why.subject.clone();
    d.help("take it as not survived until it can be: simplify the circuit at this place, or report the message above")
        .data(json!({ "reason": why.code, "category": a.category }))
}

/// Contacts that no spark was sent into.
pub fn untouched(grounded: &[String], loose: &[String]) -> Option<Diag> {
    let mut parts = Vec::new();
    if !grounded.is_empty() {
        parts.push(format!("{} (on ground)", grounded.join(", ")));
    }
    if !loose.is_empty() {
        parts.push(format!("{} (not connected)", loose.join(", ")));
    }
    let text = format!("contacts that were not struck: {}", parts.join("; "));
    (!parts.is_empty()).then(|| {
        Diag::note("R009", text)
            .help("a spark into ground lifts the whole device, which only a measurement on the finished one can judge")
            .data(json!({ "ground": grounded, "open": loose }))
    })
}

/// Findings about the work of the device.
pub fn function(facts: &Facts, a: &Attack, proof: &Proof, seen: &Seen) -> Vec<Diag> {
    let d = facts.d;
    let mut out = Vec::new();
    let verdict = seen.verdict.unwrap_or(Verdict::Stuck);
    let list = |all: &[(String, String)]| all.iter().map(|(e, s)| format!("{e} (seen: {s})")).collect::<Vec<_>>().join(", ");
    let data = json!({
        "cause": a.cause.to_string(), "scenario": proof.scenario.name, "missed": missed(seen), "symptoms": seen.symptoms,
        "power_cut_helps": seen.needs_power_cut,
    });
    let state = if seen.symptoms.is_empty() { String::new() } else { format!("; {}", seen.symptoms.join(", ")) };
    if verdict == Verdict::Stuck && !a.lasts {
        let helped = match seen.needs_power_cut {
            Some(true) => "; it works again once the supply was gone for 2 s",
            Some(false) => "; not even without the supply for 2 s",
            None => "",
        };
        let text = format!(
            "the device does not find back to work within 10 s: `{}` misses {}{state}{helped}",
            proof.scenario.name,
            list(&seen.missed)
        );
        out.push(Diag::error("R004", text).help(way_back(a)).data(data));
    } else if verdict > a.tolerated() && a.during != During::Nothing {
        let trouble =
            if seen.missed.is_empty() { "it needs a while to work again".to_string() } else { format!("missed {}", list(&seen.missed)) };
        let text = format!("the device has to work all the time here: `{}` {trouble}{state}", proof.scenario.name);
        out.push(Diag::error("R005", text).help(steadier(a)).data(data));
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
        let text =
            format!("{path} left the guaranteed level {count} times without switching: another chip of the same type may switch there");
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
    match &a.cause {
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
        Cause::Finger { .. } => "let the firmware wait for the contact to settle, and never wait without end for its release",
        _ => "let a watchdog restart the firmware when it does not get through its main loop, and set up all parts again",
    }
    .to_string()
}

fn steadier(a: &Attack) -> String {
    match &a.cause {
        Cause::Pieces => {
            "every piece within its tolerance has to do: choose values with more distance to the limits, or closer tolerances".into()
        }
        Cause::Supply { .. } => {
            "the source is within what is allowed: leave the regulator more headroom, or add capacitance behind it".into()
        }
        Cause::Heat { .. } => {
            "the device is within its own limits: find the part that changes with temperature, or narrow `ambient`".into()
        }
        Cause::Knob { name } => format!("this is within the declared range of `{name}`: the firmware has to cope with every value"),
        Cause::Finger { button } => format!(
            "contacts of the type of {button} may bounce this long: let the firmware take a new level only when it has lasted longer"
        ),
        _ => "nothing of this is beyond what the device promises to stand".into(),
    }
}

/// Something was driven beyond what its datasheet allows.
pub fn damage(facts: &Facts, a: &Attack, o: &Overload) -> Diag {
    let d = facts.d;
    let code = if harm::is_strike(o) { "R002" } else { "R003" };
    let text =
        format!("{}: {} of {}, the limit is {} ({})", o.subject, o.what, harm::amount(o, o.value), harm::amount(o, o.limit), source(d, o));
    Diag::error(code, text)
        .at_opt(d.parts[o.part].origin.as_ref())
        .about(&o.subject)
        .help(cure(facts, a, o))
        .data(json!({ "cause": a.cause.to_string(), "what": o.what, "value": o.value, "limit": o.limit }))
}

/// Where a limit comes from.
fn source(d: &Design, o: &Overload) -> String {
    let def = d.def(o.part);
    match o.what {
        harm::SPARK_AMPS | harm::SPARK_COULOMBS => match def.ratings.esd_hbm_volts {
            Some(v) => format!("{}, {} human body model", def.name, volts(v)),
            None => format!("2kV human body model: {} says nothing", def.name),
        },
        "chip temperature on the hottest day" => format!(
            "{}, heat of the worst {} at {}",
            def.name,
            format_si(HEAT_SECONDS, Unit::Second),
            format_si(d.limits.ambient_c.max, Unit::Celsius)
        ),
        "current through the protection" if clamp_limit(d, o).is_none() => format!("the usual one: {} says nothing", def.name),
        _ => format!("datasheet of {}", def.name),
    }
}

fn clamp_limit(d: &Design, o: &Overload) -> Option<f64> {
    let pin = o.subject.rsplit('.').next()?;
    d.def(o.part).pins[d.def(o.part).pin(pin)?].clamp_max_amps
}

fn cure(facts: &Facts, a: &Attack, o: &Overload) -> String {
    let d = facts.d;
    match (&a.cause, o.what) {
        (Cause::Spark { contact, net, .. }, _) => {
            // A clamp for supplies would be 1200 pF on a signal.
            let clamp = if rails(d).any(|(rail, ..)| rail == *net) { "diode/smf5v0a" } else { "diode/esd5z5v0" };
            format!(
                "put a TVS diode (`{clamp}`) from {contact} to ground, right at the connector, and a series resistor of 100 ohm or more \
                 between it and {}",
                o.subject
            )
        }
        (Cause::Wire { contact, volts: v, .. }, "current through the protection") => {
            // The resistance there is, from the current that flows.
            let driving = (v.abs() - PROTECTION_VOLTS).max(0.5);
            let more = driving / (0.8 * o.limit) - driving / o.value;
            let more = series::nearest(more.max(10.0) * 1.05, decades()).unwrap_or(more);
            format!("add {} in series between {contact} and {}", format_si(more, Unit::Ohm), o.subject)
        }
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
        (Cause::Supply { feed }, "voltage") => format!(
            "clamp the supply behind {feed} with a TVS diode (`diode/smf5v0a`), or keep the wrong one away with a P-channel transistor \
             (`transistor/ao3401a`)"
        ),
        _ => "choose a part that stands this, or limit what reaches it".into(),
    }
}

/// What protection and supply take of a voltage at a contact, roughly.
const PROTECTION_VOLTS: f64 = 0.65;

fn decades() -> impl Iterator<Item = f64> {
    (1..5).flat_map(|p| series::E12.into_iter().map(move |v| v * 10f64.powi(p)))
}
