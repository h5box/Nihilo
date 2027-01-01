//! `scenario` blocks: stimuli over time and what must hold.

use crate::parser::{Arg, Node as Syntax, StmtKind, Value};
use crate::read::{Args, bytes_read, closest, each_node, once, quantity, range, unknown, wrong};
use crate::safety::{tells_warmth, warm_part};
use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

/// Looks a part up by its path, e.g. `usb.host`.
pub fn find_part(d: &Design, arg: &Arg) -> Result<PartId, Diag> {
    let name = match &arg.value {
        Value::Path(p) => p.dotted(),
        _ => None,
    }
    .ok_or_else(|| wrong(arg, "a part"))?;
    d.part_by_path(&name).ok_or_else(|| no_part(d, &name).at(&arg.span))
}

/// With the nearest name, or with those that the source has given.
fn no_part(d: &Design, name: &str) -> Diag {
    const MOST: usize = 12;
    let e = Diag::error("E040", format!("there is no part `{name}`"));
    if let Some(c) = closest(name, d.parts.iter().map(|p| p.path.as_str())) {
        return e.help(format!("did you mean `{c}`?"));
    }
    let mut all: Vec<&str> = Vec::new();
    for part in d.parts.iter().filter(|p| p.inferred.is_none()) {
        let given = part.path.split('.').next().unwrap_or(&part.path);
        if !all.contains(&given) {
            all.push(given);
        }
    }
    let more = if all.len() > MOST { format!(" and {} more", all.len() - MOST) } else { String::new() };
    all.truncate(MOST);
    if all.is_empty() { e } else { e.help(format!("a part is called by the name before its `:`; here are {}{more}", all.join(", "))) }
}

/// The nets that a name may mean that begins with a part or a module: those that end there, without the supplies.
fn nets_at(d: &Design, name: &str) -> Vec<String> {
    let Some((at, _)) = name.rsplit_once('.') else { return Vec::new() };
    let within = |path: &str| path.strip_prefix(at).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
    let pins = d.parts.iter().filter(|p| within(&p.path)).flat_map(|p| p.pins.iter().flatten());
    let nets: BTreeSet<NetId> = pins.copied().filter(|n| d.nets[*n].kind == NetKind::Signal).collect();
    nets.into_iter().map(|n| format!("`{}`", d.nets[n].name)).collect()
}

/// A net whose voltage somebody asks for. The simulation measures against the first ground, and lets the others lie there unless something
/// holds them elsewhere.
pub fn measured_net(d: &Design, arg: &Arg) -> Result<NetId, Diag> {
    let net = find_net(d, arg)?;
    let ground = d.ground_of(net);
    if d.is_zero(ground) {
        return Ok(net);
    }
    let [asked, own, first] = [net, ground, d.ground].map(|n| &d.nets[n].name);
    let holds = crate::sides::bridge(d).map_or("something", |part| &d.parts[part].path);
    let e = Diag::error("E085", format!("the voltage of {asked} counts from {own}, which {holds} holds against {first}")).at(&arg.span);
    Err(e.help(format!(
        "`sim` measures against {first} only: take away what joins {own} and {first}, or look at what comes over to the other side"
    )))
}

pub fn find_net(d: &Design, arg: &Arg) -> Result<NetId, Diag> {
    let name = match &arg.value {
        Value::Path(p) => p.dotted(),
        Value::Str(s) => Some(s.clone()),
        _ => None,
    }
    .ok_or_else(|| wrong(arg, "a net"))?;
    let open_pin = || {
        let (part, pin) = name.rsplit_once('.')?;
        d.def(d.part_by_path(part)?).pin(pin)
    };
    d.net_called(&name).ok_or_else(|| {
        if open_pin().is_some() {
            let e = Diag::error("E040", format!("`{name}` is wired to nothing, so there is no net to look at")).at(&arg.span);
            return e.help(format!("give it one: `net X` and `X -- {name}`"));
        }
        let e = Diag::error("E040", format!("there is no net `{name}`")).at(&arg.span);
        let there = nets_at(d, &name);
        if !there.is_empty() {
            return e.help(format!("at that part there end {}", there.join(", ")));
        }
        match closest(&name, d.nets.iter().map(|n| n.name.as_str())) {
            Some(c) => e.help(format!("did you mean `{c}`?")),
            None => e.help("use a net name, a function label or `part.PIN`"),
        }
    })
}

pub fn scenario(n: &Syntax, d: &Design, sources: impl Fn(&Span) -> String, diags: &mut Diags) -> Option<Scenario> {
    let mut a = Args::new(n);
    let head = (|| {
        let name = a.word("a name")?.to_string();
        a.eat("for");
        let duration = a.positive(Unit::Second)?;
        a.done()?;
        Ok((name, duration))
    })();
    let (name, duration) = match head {
        Ok(x) => x,
        Err(e) => {
            diags.push(e);
            return None;
        }
    };
    let mut s = Scenario {
        name,
        duration,
        ambient_c: 25.0,
        nodes: 1,
        chain: None,
        judge: false,
        seldom: None,
        air: Vec::new(),
        steps: Vec::new(),
        cuts: Vec::new(),
        expects: Vec::new(),
        origin: Some(n.head.span.clone()),
    };
    once(n.block.as_deref().unwrap_or(&[]), &["ambient", "nodes", "judge", "once"], diags);
    let whole = Frame::whole(duration);
    const WORDS: &[&str] =
        &["before", "ambient", "air", "nodes", "judge", "once", "at", "set", "pulse", "press", "send", "fill", "hang", "cut", "expect"];
    each_node(n.block.as_deref().unwrap_or(&[]), "a scenario", WORDS, diags, |x, span, _| {
        match x.head.text.as_str() {
            // Sets the starting temperature; later changes use `at`.
            "ambient" => {
                let mut a = Args::new(x);
                s.ambient_c = celsius(&mut a)?;
                a.done()?;
            }
            "air" => s.air.push(air(0.0, x, d)?),
            // nodes 3 chain term
            "nodes" => {
                let mut a = Args::new(x);
                s.nodes = a.some("a number of devices")? as usize;
                if a.eat("chain") {
                    let arg = a.next("a terminal")?;
                    let part = find_part(d, arg)?;
                    shows_text(d, part, arg)?;
                    takes_text(d, part, arg)?;
                    s.chain = Some(part);
                }
                a.done()?;
                if s.nodes > 64 {
                    return Err(Diag::error("E070", "at most 64 nodes").at(span));
                }
            }
            "judge" => {
                Args::new(x).done()?;
                s.judge = true;
            }
            "once" => s.seldom = Some(seldom(x, duration)?),
            // at 500ms press sw for 80ms
            // at 1s { set env.temperature 45C; send term "x" }
            "at" => {
                let mut a = Args::new(x);
                let at = moment(&mut a, whole)?;
                match &x.block {
                    Some(b) => {
                        a.done()?;
                        for stmt in b {
                            let StmtKind::Node(m) = &stmt.kind else {
                                return Err(Diag::error("E020", "expected an action").at(&stmt.span));
                            };
                            if m.head.text == "expect" {
                                let frame = Frame { start: at, end: duration };
                                s.expects.extend(expects(m, d, frame, sources(&stmt.span), &stmt.span)?);
                                continue;
                            }
                            happens(at, m, d, &mut s)?;
                        }
                    }
                    None => {
                        let word = a.next("an action")?;
                        let head = crate::parser::Word {
                            text: word.word().ok_or_else(|| wrong(word, "an action"))?.into(),
                            span: word.span.clone(),
                        };
                        let m = Syntax { head, args: x.args[2..].to_vec(), block: None };
                        if m.head.text == "expect" {
                            return Err(alone_at(&m.head.span));
                        }
                        happens(at, &m, d, &mut s)?;
                    }
                }
            }
            "set" | "pulse" | "press" | "send" | "fill" | "hang" | "cut" => happens(0.0, x, d, &mut s)?,
            "expect" => s.expects.extend(expects(x, d, whole, sources(span), span)?),
            _ => return Ok(false),
        }
        Ok(true)
    });
    unfinished(d, &s, diags);
    for (node, origin) in s
        .steps
        .iter()
        .map(|x| (x.node, None))
        .chain(s.cuts.iter().map(|x| (x.node, None)))
        .chain(s.expects.iter().map(|x| (x.node, x.origin.as_ref())))
    {
        if node.is_some_and(|k| k >= s.nodes) {
            diags.push(
                Diag::error("E070", format!("node {} does not exist; this scenario has {}", node.unwrap(), s.nodes))
                    .at_opt(origin.or(s.origin.as_ref()))
                    .help("nodes count from 0"),
            );
        }
    }
    let mut told = BTreeSet::new();
    for e in &s.expects {
        if let Expectation::Amps { part, .. } = e.check
            && told.insert(part)
        {
            diags.0.extend(beside(d, part).map(|x| x.at_opt(e.origin.as_ref())));
        }
    }
    s.steps.sort_by(|a, b| a.at.total_cmp(&b.at));
    s.air.sort_by(|a, b| a.at.total_cmp(&b.at));
    s.cuts.sort_by(|a, b| a.at.total_cmp(&b.at));
    Some(s)
}

/// `at 3s expect ..` could mean that it holds at that moment.
pub fn alone_at(span: &Span) -> Diag {
    let e = Diag::error("E070", "`expect` has times of its own").at(span);
    e.help("`expect term \"ok\" by 5s` counts from the beginning, `at 3s { press sw; expect term \"ok\" by 2s }` from the press")
}

fn expects(n: &Syntax, d: &Design, frame: Frame, text: String, span: &Span) -> Result<Vec<Expect>, Diag> {
    let text = frame.told(text);
    let origin = Some(span.clone());
    if let Some(all) = any_warmth(n, d, frame, &text)? {
        return Ok(all.into_iter().map(|e| Expect { origin: origin.clone(), ..e }).collect());
    }
    let (node, check) = expect(n, d, frame)?;
    Ok(vec![Expect { node, check, text, origin }])
}

fn happens(at: f64, n: &Syntax, d: &Design, s: &mut Scenario) -> Result<(), Diag> {
    match n.head.text.as_str() {
        "air" => s.air.push(air(at, n, d)?),
        "cut" => s.cuts.push(cut(at, None, &mut Args::new(n), d)?),
        // `node 1 cut ..` arrives with `node` as the head.
        "node" if n.args.get(1).and_then(|x| x.word()) == Some("cut") => {
            let mut a = Args::new(n);
            let node = a.count("a node number")? as usize;
            a.next("an action")?;
            s.cuts.push(cut(at, Some(node), &mut a, d)?);
        }
        _ => s.steps.push(step(at, n, d)?),
    }
    Ok(())
}

/// `cut co2.SDA for 5ms`
fn cut(at: f64, node: Option<usize>, a: &mut Args, d: &Design) -> Result<Cut, Diag> {
    const WANTED: &str = "a pin of a part, such as `sensor.SDA`";
    let arg = a.next(WANTED)?;
    let pin = find_pin(d, arg, WANTED)?;
    let hold = if a.eat("for") { Some(a.positive(Unit::Second)?) } else { None };
    a.done()?;
    Ok(Cut { at, node, pin, hold })
}

fn find_pin(d: &Design, arg: &Arg, wanted: &str) -> Result<PinRef, Diag> {
    let name = if let Value::Path(p) = &arg.value { p.dotted() } else { None }.ok_or_else(|| wrong(arg, wanted))?;
    let Some((part, pin)) = name.rsplit_once('.').and_then(|(part, pin)| Some((d.part_by_path(part)?, pin))) else {
        let e = Diag::error("E040", format!("there is no pin `{name}`")).at(&arg.span);
        return Err(match d.part_by_path(&name) {
            Some(part) => e.help(format!("name one of the pins of `{name}`: {}", pins_of(d, part))),
            None => e.help(format!("expected {wanted}")),
        });
    };
    let Some(pin) = d.def(part).pin(pin) else {
        let e = Diag::error("E040", format!("there is no pin `{name}`")).at(&arg.span);
        return Err(e.help(format!("`{}` has {}", d.parts[part].path, pins_of(d, part))));
    };
    match d.parts[part].pins[pin] {
        None => Err(Diag::error("E040", format!("`{name}` is wired to nothing, so nothing can come off there")).at(&arg.span)),
        Some(net) if d.is_shaft(net) => Err(wrong(arg, wanted).help("a shaft is turned and not wired")),
        Some(_) => Ok(PinRef { part, pin }),
    }
}

/// The pins that are on a net.
fn pins_of(d: &Design, part: PartId) -> String {
    let on = |i: &usize| d.parts[part].pins[*i].is_some_and(|n| !d.is_shaft(n));
    (0..d.def(part).pins.len()).filter(on).map(|i| format!("`{}`", d.def(part).pins[i].name)).collect::<Vec<_>>().join(", ")
}

/// Up to about here air flows as if nothing could press it together, and the formulas for a plate hold.
const FASTEST_AIR: f64 = 100.0;

/// `air 5m/s`
fn air(at: f64, n: &Syntax, d: &Design) -> Result<Air, Diag> {
    let mut a = Args::new(n);
    let speed = quantity(a.next("a speed")?, Unit::MetrePerSecond)?;
    a.done()?;
    if !(0.0..=FASTEST_AIR).contains(&speed) {
        let e = Diag::error("E070", format!("air of {} is not what goes along a board", format_si(speed, Unit::MetrePerSecond)));
        return Err(e.at(&n.head.span).help(format!("name a speed from 0m/s to {FASTEST_AIR}m/s; 0m/s is still air")));
    }
    if speed > 0.0 && d.enclosure.is_some() {
        let e = Diag::error("E070", "this board lies in an enclosure, and nobody computes how air goes through one").at(&n.head.span);
        return Err(e.help(
            "take `air` out: heat is judged in the still air of the enclosure then. Or take `enclosure` out, if the board lies in the open",
        ));
    }
    Ok(Air { at, speed })
}

/// `once in 10min "why"`
fn seldom(x: &Syntax, duration: f64) -> Result<Often, Diag> {
    const FOR_EXAMPLE: &str = "for example `once in 10min \"the arm is locked until somebody frees it by hand\"`";
    let mut a = Args::new(x);
    if !a.eat("in") {
        return Err(Diag::error("E021", "expected `once in` and a time").at(&x.head.span).help(FOR_EXAMPLE));
    }
    let every = a.positive(Unit::Second)?;
    let Some(why) = x.args.get(2) else {
        let e = Diag::error("E022", "how seldom something happens needs its reason").at(&x.head.span);
        return Err(e.help(FOR_EXAMPLE));
    };
    let reason = why.str().ok_or_else(|| wrong(why, "the reason in quotes"))?.trim();
    if reason.is_empty() {
        return Err(Diag::error("E022", "this reason says nothing").at(&why.span));
    }
    a.next("the reason")?;
    a.done()?;
    // Heat of less than a second is spread over a whole one anyway.
    let least = duration.max(1.0);
    if every < least {
        let text =
            format!("a scenario of {} cannot begin again after {}", format_si(duration, Unit::Second), format_si(every, Unit::Second));
        let help =
            format!("say {} or more, or leave the line out: then it counts as if it went on for good", format_si(least, Unit::Second));
        return Err(Diag::error("E070", text).at(&x.args[1].span).help(help));
    }
    Ok(Often { every, reason: reason.into() })
}

/// The current of a part without a supply pin is that through its first element. A second way through the part, such as
/// the contact beside a resistor, is not in it, and a promise about it may hold while that one carries everything.
fn beside(d: &Design, part: PartId) -> Option<Diag> {
    let (p, def) = (&d.parts[part], d.def(part));
    if def.pins.iter().any(|p| p.kind == PinKind::PowerIn) {
        return None;
    }
    let ends = |e: &Element| e.nodes.iter().filter_map(|n| if let Node::Pin(i) = n { p.pins[*i] } else { None }).collect::<BTreeSet<_>>();
    // Of a part with two ends all is counted.
    let pins = |e: &Element| e.nodes.iter().filter_map(|n| if let Node::Pin(i) = n { Some(*i) } else { None }).collect::<Vec<_>>();
    if p.elements.iter().flat_map(pins).collect::<BTreeSet<_>>().len() == 2 {
        return None;
    }
    let (first, others) = p.elements.split_first()?;
    let through = ends(first);
    // What belongs to the nature of a part is no second way: the diode of a transistor, the capacitance of a winding.
    let way = |e: &&Element| !matches!(e.kind, ElementKind::Diode | ElementKind::Capacitor);
    let other = others.iter().filter(way).find(|e| through.len() == 2 && ends(e) == through)?;
    let nets = |s: &BTreeSet<NetId>| s.iter().map(|n| d.nets[*n].name.as_str()).collect::<Vec<_>>().join(" and ");
    let text = format!(
        "the current of {} is that of its `{}` between {}; what flows through its `{}` beside that is not counted",
        p.path,
        first.name,
        nets(&through),
        other.name
    );
    Some(
        Diag::warning("E071", text)
            .about(&p.path)
            .help("put a part with two ends in series, such as a resistor of 1 mohm, and ask for its current"),
    )
}

/// One action as a scenario writes it, such as `set env.temperature 45C over 2s`, for a device that runs already.
pub fn action(text: &str, d: &Design) -> Result<Action, Diag> {
    device_step(0.0, &alone(text)?, d)
}

/// The one statement of a line that nobody finds in a file.
pub(crate) fn alone(text: &str) -> Result<Syntax, Diag> {
    let mut diags = Diags::default();
    let mut all = crate::parser::parse("", text, &mut diags);
    if let Some(e) = diags.0.into_iter().next() {
        return Err(e);
    }
    match (all.pop().map(|s| s.kind), all.is_empty()) {
        (Some(StmtKind::Node(n)), true) => Ok(n),
        _ => Err(Diag::error("E020", "expected one action, such as `set env.temperature 45C`")),
    }
}

/// What can happen to a device, for one of a machine.
pub fn device_step(at: f64, n: &Syntax, d: &Design) -> Result<Action, Diag> {
    let s = step(at, n, d)?;
    if s.node.is_some() { Err(no_node(n)) } else { Ok(s.action) }
}

pub fn device_expects(n: &Syntax, d: &Design, frame: Frame) -> Result<Expectation, Diag> {
    let (node, check) = expect(n, d, frame)?;
    if node.is_some() { Err(no_node(n)) } else { Ok(check) }
}

fn no_node(n: &Syntax) -> Diag {
    Diag::error("E020", "the units of a machine have names instead of numbers")
        .at(&n.head.span)
        .help("write `send hub/term ..` without `node`")
}

/// `node 2` prefix shared by actions and expectations.
fn node_prefix(a: &mut Args) -> Result<Option<usize>, Diag> {
    if a.eat("node") { Ok(Some(a.count("a node number")? as usize)) } else { Ok(None) }
}

fn step(at: f64, n: &Syntax, d: &Design) -> Result<Step, Diag> {
    // `node 1 set ..` arrives with `node` as the head.
    if n.head.text == "node" {
        let mut a = Args::new(n);
        let node = a.count("a node number")? as usize;
        let word = a.next("an action")?;
        let head = crate::parser::Word { text: word.word().ok_or_else(|| wrong(word, "an action"))?.into(), span: word.span.clone() };
        let inner = step(at, &Syntax { head, args: n.args[2..].to_vec(), block: None }, d)?;
        return Ok(Step { node: Some(node), ..inner });
    }
    let mut a = Args::new(n);
    let action = match n.head.text.as_str() {
        // set env.temperature 45C over 2s
        "set" => {
            let (part, def) = stimulus(a.next("a stimulus")?, d)?;
            let value = setting(&mut a, def)?;
            let over = if a.eat("over") { a.positive(Unit::Second)? } else { 0.0 };
            Action::Set { part, stimulus: def.name.clone(), value, over }
        }
        // pulse usb.host.volts 0V for 5ms
        "pulse" => {
            let (part, def) = stimulus(a.next("a stimulus")?, d)?;
            let value = setting(&mut a, def)?;
            a.eat("for");
            Action::Pulse { part, stimulus: def.name.clone(), value, hold: a.positive(Unit::Second)? }
        }
        // press sw for 80ms
        "press" => {
            let arg = a.next("a switch")?;
            let part = find_part(d, arg)?;
            if !d.def(part).stimuli.iter().any(|s| s.name == "pressed") {
                return Err(wrong(arg, "something that can be pressed"));
            }
            let hold = if a.eat("for") { a.positive(Unit::Second)? } else { 0.1 };
            Action::Pulse { part, stimulus: "pressed".into(), value: 1.0, hold }
        }
        "send" => {
            let arg = a.next("a terminal")?;
            let part = find_part(d, arg)?;
            takes_text(d, part, arg)?;
            Action::Send { part, bytes: a.string("the text to send")?.as_bytes().to_vec() }
        }
        // fill mem "fw/calibration.bin"
        "fill" => {
            const MEMORY: &str = "a memory on the board";
            let arg = a.next(MEMORY)?;
            let part = find_part(d, arg)?;
            if d.def(part).is_virtual() || !d.def(part).behavior.as_ref().is_some_and(|b| b.takes_text) {
                return Err(
                    wrong(arg, MEMORY).help("its model has to have a `.console` that takes the bytes, as those of `memory/i2c-memory`")
                );
            }
            let file = a.next("the name of a file")?;
            let bytes = bytes_read(file).ok_or_else(|| wrong(file, "the name of a file"))?;
            Action::Send { part, bytes }
        }
        // hang mcu
        "hang" => {
            let arg = a.next("a microcontroller")?;
            let part = find_part(d, arg)?;
            if d.def(part).class != PartClass::Mcu || d.def(part).behavior.is_none() {
                return Err(wrong(arg, "a microcontroller"));
            }
            Action::Hang { part }
        }
        "cut" => {
            let e = Diag::error("E070", "a pin comes off in a `scenario` of the device only").at(&n.head.span);
            return Err(e.help("what runs already has no switch there; write a scenario with it and play that"));
        }
        "ambient" => {
            let celsius = celsius(&mut a)?;
            let over = if a.eat("over") { a.positive(Unit::Second)? } else { 0.0 };
            Action::Ambient { celsius, over }
        }
        _ => {
            return Err(unknown(&n.head, "an action", &["set", "pulse", "press", "send", "fill", "hang", "cut", "ambient", "air", "node"]));
        }
    };
    a.done()?;
    Ok(Step { at, node: None, action })
}

fn celsius(a: &mut Args) -> Result<f64, Diag> {
    let arg = a.next(Unit::Celsius.noun())?;
    let v = quantity(arg, Unit::Celsius)?;
    if v < -273.15 { Err(Diag::error("E021", "nothing is colder than -273.15C").at(&arg.span)) } else { Ok(v) }
}

/// A point in time within the scenario.
pub fn moment(a: &mut Args, frame: Frame) -> Result<f64, Diag> {
    let arg = a.next("a time")?;
    let t = quantity(arg, Unit::Second)?;
    let left = frame.end - frame.start;
    if t < 0.0 || t > left {
        let left = format_si(left, Unit::Second);
        let e = if frame.start > 0.0 {
            Diag::error("E070", format!("the scenario ends {left} after this")).help("a time in `at .. { }` counts from there")
        } else {
            Diag::error("E070", format!("the scenario lasts {left}"))
        };
        return Err(e.at(&arg.span));
    }
    Ok(frame.start + t)
}

/// What times of a line count from, and the end of the scenario.
#[derive(Clone, Copy)]
pub struct Frame {
    pub start: f64,
    pub end: f64,
}

impl Frame {
    pub fn whole(duration: f64) -> Frame {
        Frame { start: 0.0, end: duration }
    }

    /// How a promise is told apart from the same words at another moment.
    pub fn told(self, text: String) -> String {
        if self.start > 0.0 { format!("{text} after {}", format_si(self.start, Unit::Second)) } else { text }
    }
}

/// Points of the largest picture that the simulation takes from a model, `NH_FRAME_BYTES` in `nh_model.h`, and its longest side.
const MOST_POINTS: u64 = 320 * 240 * 3;
const LONGEST_SIDE: u32 = 8191;
/// So many times as large as the display a picture of it may be.
const MOST_LARGER: u32 = 32;

/// How many of something: `3..5`, `200..` or exactly `4`.
fn number(a: &mut Args) -> Result<Range, Diag> {
    let arg = a.next("a range")?;
    match arg.value {
        Value::Num(q) if q.unit == Unit::One => Ok(Range::new(q.value, q.value)),
        _ => range(arg, Unit::One),
    }
}

/// The name of a file of the project, and behind it what is in there. `screen`: how many points the display has, if its package says so.
fn picture(a: &mut Args, screen: Option<(u32, u32)>) -> Result<Picture, Diag> {
    let arg = a.next("the name of a picture")?;
    let file = arg.str().ok_or_else(|| wrong(arg, "the name of a picture"))?.to_string();
    let bytes = a.next("what is in the picture").ok().and_then(bytes_read).ok_or_else(|| wrong(arg, "the name of a picture"))?;
    // That the file cannot be read has been said.
    if bytes.is_empty() {
        return Ok(Picture { file, width: 1, height: 1, pixels: base64::encode(&[0; 3]) });
    }
    let not = |why: &str| {
        let e = Diag::error("E072", format!("{file} is no picture to compare a display with: {why}")).at(&arg.span);
        e.help(
            "a PNG without transparent points, one for each point of the display, or plainly enlarged as `nihilo sim --frames` writes them",
        )
    };
    if !bytes.starts_with(b"\x89PNG") {
        return Err(not("it is no PNG"));
    }
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes));
    reader.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = reader.read_info().map_err(|_| not("it is damaged"))?;
    let (width, height) = (reader.info().width, reader.info().height);
    // `nihilo sim` writes small displays enlarged, to be looked at.
    let larger = match screen {
        Some((w, h)) if width % w == 0 && height == width / w * h && (1..=MOST_LARGER).contains(&(width / w)) => width / w,
        Some((w, h)) => return Err(not(&format!("it has {width} x {height} points, and the display {w} x {h}"))),
        None if width.max(height) > LONGEST_SIDE || u64::from(width) * u64::from(height) > MOST_POINTS => {
            return Err(not(&format!("no display has {width} x {height} points")));
        }
        None => 1,
    };
    let mut points = vec![0; reader.output_buffer_size().ok_or_else(|| not("it is too large"))?];
    reader.next_frame(&mut points).map_err(|_| not("it is damaged"))?;
    let see_through = || not("it has points that are transparent");
    let pixels: Vec<u8> = match reader.output_color_type().0 {
        png::ColorType::Grayscale => points.iter().flat_map(|v| [*v; 3]).collect(),
        png::ColorType::Rgb => points,
        png::ColorType::GrayscaleAlpha => {
            let points = points.as_chunks::<2>().0;
            points.iter().all(|p| p[1] == 255).then(|| points.iter().flat_map(|p| [p[0]; 3]).collect()).ok_or_else(see_through)?
        }
        _ => {
            let points = points.as_chunks::<4>().0;
            points.iter().all(|p| p[3] == 255).then(|| points.iter().flat_map(|p| [p[0], p[1], p[2]]).collect()).ok_or_else(see_through)?
        }
    };
    let (points, larger) = (pixels.as_chunks::<3>().0, larger as usize);
    let (across, rows) = (width as usize, points.chunks(width as usize));
    if larger > 1
        && !rows.enumerate().all(|(y, row)| (0..across).all(|x| row[x] == points[y / larger * larger * across + x / larger * larger]))
    {
        return Err(not(&format!("it is {larger} times as large as the display, and no plain enlargement")));
    }
    let first = points.chunks(across).step_by(larger).flat_map(|row| row.iter().step_by(larger)).flatten().copied();
    let (width, height) = (width / larger as u32, height / larger as u32);
    Ok(Picture { file, width, height, pixels: base64::encode(&first.collect::<Vec<u8>>()) })
}

/// `"#ff8000"`, or all between two: `"#200000".."#ff1010"`.
fn colors(a: &mut Args) -> Result<Colors, Diag> {
    const EXAMPLE: &str = "a colour such as \"#ff8000\"";
    let arg = a.next(EXAMPLE)?;
    let (min, max) = match &arg.value {
        Value::Str(one) => (one, one),
        Value::Between(min, max) => (min, max),
        _ => return Err(wrong(arg, EXAMPLE)),
    };
    let read = |text: &String| Rgb::parse(text).ok_or_else(|| Diag::error("E021", format!("`{text}` is not {EXAMPLE}")).at(&arg.span));
    let range = Colors { min: read(min)?, max: read(max)? };
    if (0..3).any(|i| range.min.0[i] > range.max.0[i]) {
        let e = Diag::error("E021", "this range is upside down").at(&arg.span);
        return Err(e.help("red, green and blue go each from that of the first colour to that of the second"));
    }
    Ok(range)
}

fn shines(d: &Design, part: PartId) -> bool {
    let def = d.def(part);
    def.class == PartClass::Display || def.class == PartClass::Led && def.behavior.is_some()
}

/// A part that shows pixels.
fn shining(a: &mut Args, d: &Design) -> Result<PartId, Diag> {
    const WANTED: &str = "a display or a coloured light";
    let arg = a.next(WANTED)?;
    let part = find_part(d, arg)?;
    let def = d.def(part);
    match def.class {
        PartClass::Display => Ok(part),
        PartClass::Led if def.behavior.is_some() => Ok(part),
        PartClass::Led => {
            Err(wrong(arg, WANTED).help(format!("`{}` just shines while current flows: `expect current`", d.parts[part].path)))
        }
        _ => Err(wrong(arg, WANTED)),
    }
}

const TERMINAL: &str = "a terminal from a `harness` block";

/// The behaviour of a part that is there in the simulation only, for whoever looks at
/// the device or talks to it.
fn outside(d: &Design, part: PartId) -> Option<&Behavior> {
    d.def(part).behavior.as_ref().filter(|_| d.def(part).is_virtual())
}

fn shows_text(d: &Design, part: PartId, arg: &Arg) -> Result<(), Diag> {
    if d.def(part).class == PartClass::Display {
        let readable = d.def(part).behavior.as_ref().is_some_and(|b| b.shows_text);
        let help = "nobody has told how its letters look: `.font` in its model, see nh_model.h; `lit` counts its pixels";
        return if readable { Ok(()) } else { Err(wrong(arg, "a display with letters").help(help)) };
    }
    match outside(d, part) {
        Some(b) if b.shows_text => Ok(()),
        Some(b) => {
            let (path, file) = (&d.parts[part].path, &b.file);
            Err(wrong(arg, TERMINAL).help(format!("`{path}` shows no text: its model in {file} never calls `nh_console`")))
        }
        None => {
            Err(wrong(arg, TERMINAL).help("besides text, `volts`, `current`, `frequency`, `pulses`, `lit` and `color` can be expected"))
        }
    }
}

/// Who waits for the end of a line does nothing with one that was only begun, and nobody would notice.
fn unfinished(d: &Design, s: &Scenario, diags: &mut Diags) {
    let mut last: BTreeMap<PartId, (f64, &[u8])> = BTreeMap::new();
    for x in &s.steps {
        if let Action::Send { part, bytes } = &x.action
            && d.def(*part).behavior.as_ref().is_some_and(|b| b.lines)
            && !bytes.is_empty()
            && last.get(part).is_none_or(|(at, _)| *at <= x.at)
        {
            last.insert(*part, (x.at, bytes));
        }
    }
    for (part, (_, bytes)) in last {
        if !bytes.ends_with(b"\n") {
            let (path, text) = (&d.parts[part].path, String::from_utf8_lossy(bytes));
            let mut w = Diag::warning("S030", format!("`{path}` waits for the end of the line `{text}`, and `{}` never sends it", s.name));
            w.span = s.origin.clone();
            diags.push(w.help("end the text with `\\n`"));
        }
    }
}

pub(crate) fn takes_text(d: &Design, part: PartId, arg: &Arg) -> Result<(), Diag> {
    match outside(d, part) {
        Some(b) if b.takes_text => Ok(()),
        Some(b) => {
            let (path, file) = (&d.parts[part].path, &b.file);
            Err(wrong(arg, TERMINAL).help(format!("`{path}` takes no text: its model in {file} has no `.console`")))
        }
        None => Err(wrong(arg, TERMINAL)),
    }
}

pub(crate) fn setting(a: &mut Args, def: &StimulusDef) -> Result<f64, Diag> {
    let arg = a.next("a value")?;
    let v = quantity(arg, def.default.unit)?;
    match def.range {
        Some(r) if !r.contains(v) => Err(Diag::error("E021", format!("{} goes from {}", def.name, r.show(def.default.unit))).at(&arg.span)),
        _ => Ok(v),
    }
}

pub(crate) fn stimulus<'d>(arg: &Arg, d: &'d Design) -> Result<(PartId, &'d StimulusDef), Diag> {
    let path = match &arg.value {
        Value::Path(p) => p.dotted(),
        _ => None,
    }
    .ok_or_else(|| wrong(arg, "a stimulus such as `env.temperature`"))?;
    let Some((part, name)) = path.rsplit_once('.') else {
        return Err(wrong(arg, "`part.stimulus`"));
    };
    let Some(p) = d.part_by_path(part) else {
        return Err(no_part(d, part).at(&arg.span));
    };
    let def = d.def(p);
    match def.stimuli.iter().find(|s| s.name == name) {
        Some(s) => Ok((p, s)),
        None => {
            let have: Vec<&str> = def.stimuli.iter().map(|s| s.name.as_str()).collect();
            Err(Diag::error("E040", format!("{part} has no stimulus `{name}`")).at(&arg.span).help(if have.is_empty() {
                "it has none".to_string()
            } else {
                format!("it has {}", have.join(", "))
            }))
        }
    }
}

/// When pixels have to be right.
enum Seen {
    /// At some moment until then, or at the end.
    Once(Option<f64>),
    Always(f64, f64),
}

/// Begin and end of a window; what is not said is that of the scenario.
pub fn window(n: &Syntax, a: &mut Args, frame: Frame) -> Result<(f64, f64), Diag> {
    let from = if a.eat("from") { moment(a, frame)? } else { frame.start };
    let to = if a.eat("to") { moment(a, frame)? } else { frame.end };
    if from >= to {
        return Err(Diag::error("E070", "this window is empty").at(&n.head.span));
    }
    Ok((from, to))
}

/// `expect temperature any ..80C` is one expectation for each part whose temperature somebody knows.
fn any_warmth(n: &Syntax, d: &Design, frame: Frame, text: &str) -> Result<Option<Vec<Expect>>, Diag> {
    let mut a = Args::new(n);
    let node = node_prefix(&mut a)?;
    if !a.eat("temperature") {
        return Ok(None);
    }
    let first = a.peek();
    let Some(first) = first.filter(|_| a.eat("any")) else { return Ok(None) };
    let range = a.range(Unit::Celsius)?;
    let (from, to) = window(n, &mut a, frame)?;
    a.done()?;
    let known = (0..d.parts.len()).filter(|part| tells_warmth(d.def(*part)));
    let one = |part: PartId| Expect {
        node,
        check: Expectation::Temperature { part, range, from, to },
        text: format!("{text} ({})", d.parts[part].path),
        origin: None,
    };
    let all: Vec<Expect> = known.map(one).collect();
    if all.is_empty() {
        let e = Diag::error("H007", "nobody knows the temperature of any part of this device").at(&first.span);
        return Err(e.help("give a package the thermal resistance of the datasheet: `rating { theta-ja 60C/W }`"));
    }
    Ok(Some(all))
}

fn expect(n: &Syntax, d: &Design, frame: Frame) -> Result<(Option<usize>, Expectation), Diag> {
    let mut a = Args::new(n);
    let node = node_prefix(&mut a)?;
    let first = a.next("what to expect")?;
    let window = |a: &mut Args| window(n, a, frame);
    let looks = |a: &mut Args, dark: bool| -> Result<Seen, Diag> {
        let Some(first) = a.peek() else {
            if frame.start == 0.0 {
                return Ok(Seen::Once(None));
            }
            let e = Diag::error("E070", "without a time this means the end of the scenario, not what is said around it").at(&n.head.span);
            return Err(e.help("say when it has to hold, counted from there: `by 2s`, or `from 1s`"));
        };
        if !a.eat("by") {
            let (from, to) = window(a)?;
            return Ok(Seen::Always(from, to));
        }
        if dark && frame.start == 0.0 {
            let e = Diag::error("E070", "everything is dark at the start, so this holds at once").at(&first.span);
            return Err(e.help("say when it has to hold: `from 2s to 3s`"));
        }
        Ok(Seen::Once(Some(moment(a, frame)?)))
    };
    // Edges are counted by whoever tells high from low.
    let logic = |a: &mut Args| -> Result<NetId, Diag> {
        let arg = a.next("a net")?;
        let net = find_net(d, arg)?;
        if d.pins_on(net).any(|(r, _)| d.def(r.part).listens(r.pin)) {
            return Ok(net);
        }
        Err(Diag::error("E070", format!("no input is on {}, so nobody counts its edges", d.nets[net].name)).at(&arg.span))
    };
    let check = match first.word().unwrap_or("") {
        // expect volts V3V3 3.2V..3.4V from 10ms to 2s
        "volts" => {
            let net = measured_net(d, a.next("a net")?)?;
            let range = a.range(Unit::Volt)?;
            let (from, to) = window(&mut a)?;
            Expectation::Volts { net, range, from, to }
        }
        "current" => {
            let arg = a.next("a part")?;
            let part = find_part(d, arg)?;
            let fed = d.def(part).pins.iter().any(|p| p.kind == PinKind::PowerIn);
            if !fed && d.parts[part].elements.is_empty() {
                return Err(Diag::error("E070", format!("no current is known for {}", d.parts[part].path)).at(&arg.span));
            }
            let range = a.range(Unit::Ampere)?;
            let (from, to) = window(&mut a)?;
            Expectation::Amps { part, range, from, to }
        }
        "temperature" => {
            let part = warm_part(d, a.next("a part")?)?;
            let range = a.range(Unit::Celsius)?;
            let (from, to) = window(&mut a)?;
            Expectation::Temperature { part, range, from, to }
        }
        // expect busy ..2ms, or expect busy hub.mcu ..2ms
        "busy" => {
            let mut all = d.mcus();
            let named = a.peek().filter(|arg| matches!(arg.value, Value::Path(_)));
            let part = match (named, all.next(), all.next()) {
                (Some(arg), ..) => {
                    let part = find_part(d, a.next("a controller")?)?;
                    if !d.is_mcu(part) {
                        return Err(Diag::error("E070", format!("no program runs in {}", d.parts[part].path)).at(&arg.span));
                    }
                    part
                }
                (None, Some(only), None) => only,
                (None, one, _) => {
                    let what = if one.is_some() { "several controllers" } else { "no controller" };
                    let e = Diag::error("E070", format!("the device has {what}, so whose program shall rest?")).at(&first.span);
                    return Err(if one.is_some() { e.help("name one: `expect busy mcu ..2ms`") } else { e });
                }
            };
            let range = a.range(Unit::Second)?;
            let (from, to) = window(&mut a)?;
            Expectation::Busy { part, range, from, to }
        }
        "frequency" => {
            let net = logic(&mut a)?;
            let range = a.range(Unit::Hertz)?;
            let (from, to) = window(&mut a)?;
            Expectation::Frequency { net, range, from, to }
        }
        "pulses" => {
            let light = a.peek().and_then(|arg| find_part(d, arg).ok()).filter(|part| shines(d, *part));
            let of = match light {
                Some(part) => {
                    a.next("a light")?;
                    Err(part)
                }
                None => Ok(logic(&mut a)?),
            };
            let arg = a.peek();
            let range = number(&mut a)?;
            let whole = |v: f64| v.is_infinite() || (v >= 0.0 && v.fract() == 0.0);
            if let Some(arg) = arg.filter(|_| !whole(range.min) || !whole(range.max)) {
                return Err(wrong(arg, "a whole number of pulses, such as `4` or `3..5`"));
            }
            let (from, to) = window(&mut a)?;
            match of {
                Ok(net) => Expectation::Pulses { net, range, from, to },
                Err(part) => Expectation::Blinks { part, range, from, to },
            }
        }
        // expect lit oled 200.. by 3s
        "lit" => {
            let part = shining(&mut a, d)?;
            let range = number(&mut a)?;
            match looks(&mut a, range.contains(0.0))? {
                Seen::Once(by) => Expectation::Lit { part, range, from: frame.start, by },
                Seen::Always(from, to) => Expectation::LitThroughout { part, range, from, to },
            }
        }
        // expect color d3 "#200000".."#ff1010" from 1s to 2s
        "color" => {
            let part = shining(&mut a, d)?;
            let range = colors(&mut a)?;
            match looks(&mut a, range.contains(Rgb::BLACK))? {
                Seen::Once(by) => Expectation::Color { part, range, from: frame.start, by },
                Seen::Always(from, to) => Expectation::ColorThroughout { part, range, from, to },
            }
        }
        // expect fault adc "beyond its range" from 1s by 2s
        "fault" => {
            let arg = a.next("a part")?;
            let part = find_part(d, arg)?;
            if d.def(part).behavior.is_none() {
                let e = Diag::error("E070", format!("nothing in {} reports a fault", d.parts[part].path)).at(&arg.span);
                return Err(e.help("the model of a part does, written in C; what a part bears is judged without being asked"));
            }
            let quoted = a.peek().is_some_and(|x| matches!(x.value, Value::Str(_)));
            let text = if quoted { a.string("a text")?.to_string() } else { String::new() };
            let from = if a.eat("from") { moment(&mut a, frame)? } else { frame.start };
            let by = if a.eat("by") || a.eat("to") { moment(&mut a, frame)? } else { frame.end };
            if from >= by {
                return Err(Diag::error("E070", "this window is empty").at(&n.head.span));
            }
            Expectation::Fault { part, text, from, by }
        }
        // expect glass shows "test/busy.png" ..20 by 3s
        _ if a.peek().and_then(Arg::word) == Some("shows") => {
            let part = find_part(d, first)?;
            if d.def(part).class != PartClass::Display {
                return Err(wrong(first, "a display").help("only a display shows a picture; a coloured light has a `color`"));
            }
            a.eat("shows");
            let picture = Box::new(picture(&mut a, d.def(part).screen)?);
            let is_range = |x: &Arg| matches!(x.value, Value::Num(_) | Value::Range(..));
            let differ = if a.peek().is_some_and(is_range) { number(&mut a)? } else { Range::new(f64::NEG_INFINITY, 0.0) };
            if !differ.contains(0.0) {
                let e = Diag::error("E070", "a display that shows just this picture would break the promise").at(&first.span);
                return Err(e.help("behind the picture stands how many points may differ at most, such as `..20`"));
            }
            match looks(&mut a, differ.contains(picture.lit() as f64))? {
                Seen::Once(by) => Expectation::Shows { part, picture, differ, from: frame.start, by },
                Seen::Always(from, to) => Expectation::ShowsThroughout { part, picture, differ, from, to },
            }
        }
        // expect term "T=25" by 1s
        _ => {
            let part = find_part(d, first)?;
            shows_text(d, part, first)?;
            let (never, always) = (a.eat("never"), a.peek().filter(|_| a.eat("always")));
            if let Some(word) = always.filter(|_| d.def(part).class != PartClass::Display) {
                let e = Diag::error("E070", "what comes to a terminal comes once and does not stay").at(&word.span);
                return Err(e.help("`always` is for what stands on a display; a line that has to come again wants a promise each time"));
            }
            let text = a.string("a text")?.to_string();
            if text.is_empty() {
                return Err(Diag::error("E070", "an empty text has always arrived").at(&first.span));
            }
            if never {
                let (from, to) = window(&mut a)?;
                Expectation::NotReceived { part, text, from, to }
            } else if always.is_some() {
                let (from, to) = window(&mut a)?;
                Expectation::Stays { part, text, from, to }
            } else if a.eat("by") {
                Expectation::Received { part, text, from: frame.start, by: moment(&mut a, frame)? }
            } else {
                let (from, by) = window(&mut a)?;
                Expectation::Received { part, text, from, by }
            }
        }
    };
    a.done()?;
    Ok((node, check))
}

/// Text of a statement as written, for reports.
pub fn source_text(sources: &std::collections::BTreeMap<String, String>, s: &Span) -> String {
    let Some(text) = sources.get(&s.file) else { return String::new() };
    let mut out = String::new();
    for (i, line) in nihilo_ir::lines(text).enumerate() {
        let n = i as u32 + 1;
        if n < s.line || n > s.end_line {
            continue;
        }
        let from = if n == s.line { s.col as usize - 1 } else { 0 };
        let to = if n == s.end_line { s.end_col as usize - 1 } else { usize::MAX };
        let part: String = line.chars().skip(from).take(to.saturating_sub(from)).collect();
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(part.trim());
    }
    out
}
