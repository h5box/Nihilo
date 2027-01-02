//! `safety` in a device, `fails` and `tells` in a part: what holds when something breaks, and
//! how things do.

use crate::parser::{Arg, Node as Syntax, Value};
use crate::partdef::ElementTemplate;
use crate::read::{Args, closest, each_node, once, quantity, wrong};
use crate::scenario::{device_step, find_net, find_part, measured_net};
use nihilo_ir::*;

const PROMISES: &[&str] = &["volts", "current", "frequency", "temperature"];

/// Words behind the path of a part that name a fault of the whole part.
const OF_A_PART: &[&str] = &["unplugged", "silent", "keeps", "hangs", "stands-still", "restarts", "slow", "fast", "jammed", "free", "dead"];

pub fn safety(n: &Syntax, d: &Design, sources: impl Fn(&Span) -> String, diags: &mut Diags) -> Safety {
    let block = n.block.as_deref().unwrap_or(&[]);
    let mut s = Safety { origin: Some(n.head.span.clone()), ..Safety::default() };
    once(block, &["told", "accidents", "second-fault"], diags);
    const WORDS: &[&str] = &["volts", "current", "frequency", "temperature", "when", "told", "accidents", "exclude", "second-fault"];
    each_node(block, "`safety`", WORDS, diags, |x, span, diags| {
        match x.head.text.as_str() {
            word if PROMISES.contains(&word) => {
                let p = promise(x, span, d, &sources)?;
                let volts_at_the_start = !matches!(p.what, Promised::Temperature { .. } | Promised::AnyTemperature);
                if volts_at_the_start && p.within == 0.0 && !p.range.contains(0.0) {
                    let e = Diag::error("E021", "every net and every current begins at 0, so this is broken at the first moment").at(span);
                    return Err(e.help("say for how long it may be missing: `within 50ms`, longer than the device takes to start"));
                }
                s.always.push(p);
            }
            // when set estop.closed 0 { volts VSERVO ..4V within 100ms }
            "when" => s.demands.push(demand(x, span, d, &sources, diags)?),
            // told by pc, red
            "told" => {
                let mut a = Args::new(x);
                a.expect("by")?;
                loop {
                    let arg = a.next("a part")?;
                    s.told_by.push(speaks(d, arg)?);
                    if a.peek().is_none() {
                        break;
                    }
                }
            }
            "accidents" => {
                let mut a = Args::new(x);
                loop {
                    let arg = a.next("a scenario")?;
                    let name = arg.word().ok_or_else(|| wrong(arg, "a scenario"))?;
                    let found = d.scenarios.iter().position(|x| x.name == name).ok_or_else(|| {
                        let e = Diag::error("E040", format!("there is no scenario `{name}`")).at(&arg.span);
                        match closest(name, d.scenarios.iter().map(|x| x.name.as_str())) {
                            Some(c) => e.help(format!("did you mean `{c}`?")),
                            None => e.help("name scenarios of this file in which the world outside is at fault"),
                        }
                    })?;
                    if !s.accidents.contains(&found) {
                        s.accidents.push(found);
                    }
                    if a.peek().is_none() {
                        break;
                    }
                }
            }
            "exclude" => exclusions(x, span, &mut s.exclude)?,
            "second-fault" => {
                let mut a = Args::new(x);
                a.expect("after")?;
                a.expect("start")?;
                a.done()?;
                s.second_fault_after_start = true;
            }
            _ => return Ok(false),
        }
        Ok(true)
    });
    if s.always.is_empty() && s.demands.is_empty() && !diags.has_errors() {
        diags.push(Diag::error("H001", "nothing in `safety` says what has to hold when a part breaks").at(&n.head.span).help(
            "write one line that fits this device, such as `temperature any ..150C`, or `when press stop { current motor ..50mA within 100ms }`",
        ));
    }
    s
}

/// Whether anybody knows how warm this part gets.
pub(crate) fn tells_warmth(def: &PartDef) -> bool {
    def.tells_temperature || def.ratings.theta_ja.is_some()
}

/// A part whose temperature somebody knows.
pub(crate) fn warm_part(d: &Design, arg: &Arg) -> Result<PartId, Diag> {
    let part = find_part(d, arg)?;
    let def = d.def(part);
    if tells_warmth(def) {
        return Ok(part);
    }
    let help = if def.is_virtual() {
        "a model says it with `nh_tell(p, NH_TEMPERATURE, celsius)`, and its package that it does: `tells temperature`"
    } else {
        "give its package the thermal resistance of the datasheet: `rating { theta-ja 60C/W }`"
    };
    Err(Diag::error("H007", format!("nobody knows the temperature of `{}`", d.parts[part].path)).at(&arg.span).help(help))
}

/// Seconds of which a promise may ask the mean: the steps of the simulation are an eighth of it.
const MEANS: std::ops::RangeInclusive<f64> = 1e-3..=1.0;

fn promise(n: &Syntax, span: &Span, d: &Design, sources: &impl Fn(&Span) -> String) -> Result<Promise, Diag> {
    let mut a = Args::new(n);
    let first = a.next(if n.head.text == "volts" || n.head.text == "frequency" { "a net" } else { "a part" })?;
    let (what, unit) = match n.head.text.as_str() {
        "volts" => (Promised::Volts { net: measured_net(d, first)? }, Unit::Volt),
        "frequency" => {
            let net = find_net(d, first)?;
            if !d.pins_on(net).any(|(r, _)| d.def(r.part).listens(r.pin)) {
                let text = format!("no input is on {}, so nobody counts its edges", d.nets[net].name);
                return Err(Diag::error("E070", text).at(&first.span));
            }
            (Promised::Frequency { net }, Unit::Hertz)
        }
        "current" => {
            let part = find_part(d, first)?;
            let fed = d.def(part).pins.iter().any(|p| p.kind == PinKind::PowerIn);
            if !fed && d.parts[part].elements.is_empty() {
                return Err(Diag::error("E070", format!("no current is known for {}", d.parts[part].path)).at(&first.span));
            }
            (Promised::Amps { part }, Unit::Ampere)
        }
        _ if first.word() == Some("any") => (Promised::AnyTemperature, Unit::Celsius),
        _ => {
            let part = warm_part(d, first)?;
            (Promised::Temperature { part }, Unit::Celsius)
        }
    };
    let range = a.range(unit)?;
    // volts TORQUE ..-1.2V mean of 27ms within 40ms
    let of_volts = matches!(what, Promised::Volts { .. });
    let mean_of = if of_volts && a.eat("mean") {
        if !a.eat("of") {
            return Err(Diag::error("E022", "the mean of what time?").at(span).help("`mean of 20ms`, such as one turn or one beat"));
        }
        let arg = a.peek().cloned();
        let seconds = a.positive(Unit::Second)?;
        if let Some(arg) = arg.filter(|_| !MEANS.contains(&seconds)) {
            return Err(wrong(&arg, "a time from 1 ms to 1 s"));
        }
        Some(seconds)
    } else {
        None
    };
    let within = if a.eat("within") { a.positive(Unit::Second)? } else { 0.0 };
    a.done()?;
    Ok(Promise { what, range, mean_of, within, text: sources(span), origin: Some(span.clone()) })
}

fn demand(n: &Syntax, span: &Span, d: &Design, sources: &impl Fn(&Span) -> String, diags: &mut Diags) -> Result<WhenActed, Diag> {
    let mut a = Args::new(n);
    let word = a.next("an action")?;
    let text = word.word().ok_or_else(|| wrong(word, "an action"))?;
    if !["set", "pulse", "press", "send"].contains(&text) {
        return Err(
            wrong(word, "something that somebody does").help("`set`, `pulse`, `press` or `send`, as in a scenario but without `at`")
        );
    }
    let head = crate::parser::Word { text: text.into(), span: word.span.clone() };
    let act = device_step(0.0, &Syntax { head, args: n.args[1..].to_vec(), block: None }, d)?;
    let mut promises = Vec::new();
    each_node(n.block.as_deref().unwrap_or(&[]), "`when`", PROMISES, diags, |x, at, _| {
        if !PROMISES.contains(&x.head.text.as_str()) {
            return Ok(false);
        }
        promises.push(promise(x, at, d, sources)?);
        Ok(true)
    });
    if promises.is_empty() && !diags.has_errors() {
        let e = Diag::error("H001", "nothing says what has to hold after this act").at(span);
        return Err(e.help("for example `{ current motor ..50mA within 100ms }`"));
    }
    let last = n.args.last().map_or(&n.head.span, |x| &x.span);
    let said = Span { end_line: last.end_line, end_col: last.end_col, ..word.span.clone() };
    Ok(WhenActed { act, promises, text: sources(&said), origin: Some(span.clone()) })
}

/// A part that a person hears, sees or reads.
fn speaks(d: &Design, arg: &Arg) -> Result<PartId, Diag> {
    let part = find_part(d, arg)?;
    let def = d.def(part);
    let shows = def.is_virtual() && def.behavior.as_ref().is_some_and(|b| b.shows_text);
    if shows || matches!(def.class, PartClass::Led | PartClass::Display | PartClass::Sounder) {
        return Ok(part);
    }
    Err(Diag::error("E021", format!("`{}` tells nobody anything", d.parts[part].path))
        .at(&arg.span)
        .help("a terminal, a lamp, a display or a sounder does"))
}

/// `exclude rtop half, q.G open "why"`. The names are compared with the list of faults where
/// that is made.
fn exclusions(n: &Syntax, span: &Span, out: &mut Vec<Exclusion>) -> Result<(), Diag> {
    let Some((Some(reason), faults)) = n.args.split_last().map(|(last, rest)| (last.str(), rest)) else {
        let e = Diag::error("E022", "an exclusion needs its reason").at(span);
        return Err(e.help("for example `exclude rtop half \"thin film, 1 %, at 1/100 of its power\"`"));
    };
    if reason.trim().is_empty() {
        return Err(Diag::error("E022", "this reason says nothing").at(&n.args[n.args.len() - 1].span));
    }
    if faults.is_empty() {
        return Err(Diag::error("E021", "`exclude` needs a fault").at(&n.head.span).help("`nihilo faults --list` names all of them"));
    }
    let path = |i: usize| match faults.get(i).map(|x| &x.value) {
        Some(Value::Path(p)) => p.dotted(),
        _ => None,
    };
    let mode = |w: &str| OF_A_PART.contains(&w) || FailureMode::NAMED.iter().any(|m| m.name() == w);
    let mut i = 0;
    while i < faults.len() {
        let of = path(i).ok_or_else(|| wrong(&faults[i], "a fault, such as `rtop half` or `u.P1 to u.P2`"))?;
        let (fault, words) = match (path(i + 1).as_deref(), path(i + 2).as_deref(), faults.get(i + 3)) {
            (Some("to"), Some(other), _) => (format!("{of} to {other}"), 3),
            (Some(stimulus), Some("at"), Some(value)) => {
                let q = value.num().ok_or_else(|| wrong(value, "a value"))?;
                (format!("{of} {stimulus} at {q}"), 4)
            }
            (Some(m), _, _) if mode(m) => (format!("{of} {m}"), 2),
            _ => (of, 1),
        };
        i += words;
        out.push(Exclusion { fault, reason: reason.into(), origin: Some(span.clone()) });
    }
    Ok(())
}

/// `fails r open 59%, half 18% "document"` or `fails stuck at 1 "what happens"`.
pub fn failures(n: &Syntax, def: &PartDef, elements: &[ElementTemplate]) -> Result<Vec<WayToFail>, Diag> {
    let mut a = Args::new(n);
    let arg = a.next("an element of `model` or a stimulus")?;
    let of = arg.word().ok_or_else(|| wrong(arg, "an element of `model` or a stimulus"))?.to_string();
    let mut out: Vec<WayToFail> = Vec::new();
    if let Some(s) = def.stimuli.iter().find(|s| s.name == of) {
        a.expect("at")?;
        let arg = a.next("a value")?;
        let value = quantity(arg, s.default.unit)?;
        if s.range.is_some_and(|r| !r.contains(value)) {
            return Err(wrong(arg, "a value that the stimulus may have"));
        }
        let source = a.string("what happens, in quotes")?.to_string();
        out.push(WayToFail { of, mode: FailureMode::StuckAt(value), share: None, source });
    } else if let Some(e) = elements.iter().find(|e| e.name == of) {
        let known = FailureMode::of(e.kind);
        while a.peek().is_some_and(|x| x.str().is_none()) {
            let arg = a.next("a way to fail")?;
            let mode = arg.word().and_then(|w| known.iter().find(|m| m.name() == w)).copied().ok_or_else(|| {
                let names: Vec<&str> = known.iter().map(|m| m.name()).collect();
                let e = wrong(arg, &format!("a way in which a {} fails", e.kind.name()));
                e.help(if names.is_empty() { "nobody plays any for it".into() } else { format!("one of {}", names.join(", ")) })
            })?;
            if out.iter().any(|f| f.mode == mode) {
                return Err(Diag::error("E041", format!("`{}` is given twice", mode.name())).at(&arg.span));
            }
            let share = match a.peek().and_then(Arg::num) {
                Some(q) if q.unit == Unit::Percent => Some(a.quantity(Unit::Percent)?),
                _ => None,
            };
            out.push(WayToFail { of: of.clone(), mode, share, source: String::new() });
        }
        if out.is_empty() {
            return Err(Diag::error("E021", format!("`fails {of}` needs a way to fail")).at(&arg.span));
        }
        if out.iter().filter_map(|f| f.share).sum::<f64>() > 1.0 + 1e-9 {
            return Err(Diag::error("E021", "these shares are more than 100% in all").at(&n.head.span));
        }
        let source = a.string("the document that says so, in quotes")?;
        out.iter_mut().for_each(|f| f.source = source.into());
    } else {
        let all = elements.iter().map(|e| e.name.as_str()).chain(def.stimuli.iter().map(|s| s.name.as_str()));
        let e = Diag::error("E040", format!("{} has no element and no stimulus `{of}`", def.name)).at(&arg.span);
        return Err(match closest(&of, all) {
            Some(c) => e.help(format!("did you mean `{c}`?")),
            None => e.help("elements stand in `model { .. }`"),
        });
    }
    a.done()?;
    Ok(out)
}

/// `tells temperature`
pub fn tells(n: &Syntax, says_so: bool) -> Result<(), Diag> {
    let mut a = Args::new(n);
    let arg = a.next("what its model tells")?;
    if arg.word() != Some("temperature") {
        return Err(wrong(arg, "`temperature`"));
    }
    a.done()?;
    if !says_so {
        let e = Diag::error("E022", "its model never says how warm it is").at(&n.head.span);
        return Err(e.help("call `nh_tell(p, NH_TEMPERATURE, celsius)` whenever it changes"));
    }
    Ok(())
}
