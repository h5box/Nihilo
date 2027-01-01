//! `nihilo diff`: two states of a project side by side, in the words of the device, for whoever has to
//! approve the newer one.

use crate::check::{self, checked, checked_machine};
use crate::sim::Sim;
use crate::{Command, Context, Done, Outcome};
use nihilo_ir::machine::{CableEnd, RodEnd, Wire};
use nihilo_ir::solid::{Form, Pose};
use nihilo_ir::*;
use nihilo_lang::{Found, LOCK_FILE, MachineProject, Project};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Diff {
    /// Directory of the older state, such as one that `git worktree add` made
    old: PathBuf,
    /// Directory of the newer state; the current project by default
    #[serde(default)]
    new: Option<PathBuf>,
    /// Also run the scenarios of both and tell which measured numbers differ
    #[arg(long)]
    #[serde(default)]
    measured: bool,
}

/// Headings in the order in which somebody wants to know, each with its lines.
#[derive(Default)]
struct Page(Vec<(&'static str, Vec<String>)>);

impl Page {
    fn add(&mut self, heading: &'static str, lines: Vec<String>) {
        if !lines.is_empty() {
            self.0.push((heading, lines));
        }
    }
    fn text(&self) -> String {
        let mut s = String::new();
        for (heading, lines) in &self.0 {
            s.extend(["\n", heading, "\n"]);
            lines.iter().for_each(|l| s.extend(["  ", l, "\n"]));
        }
        s
    }
    fn json(&self) -> Value {
        self.0.iter().map(|(h, lines)| (h.to_string(), json!(lines))).collect::<serde_json::Map<_, _>>().into()
    }
}

impl Diff {
    pub fn run(&self, ctx: &mut Context) -> Done {
        // Both are seen from the directory that `-C` names.
        let old = ctx.dir.join(&self.old);
        let new = self.new.as_ref().map_or_else(|| ctx.dir.clone(), |n| ctx.dir.join(n));
        // The old state was made with other packages, which is one of the differences.
        let load = |dir: &Path| {
            Found::load(dir).map(|mut found| {
                match &mut found {
                    Found::Device(p) => p.any_package = true,
                    Found::Machine(m) => m.any_package = true,
                }
                found
            })
        };
        let (first, page, result) = match (load(&old)?, load(&new)?) {
            (Found::Device(a), Found::Device(b)) => {
                let (page, first) = devices(&a, &b)?;
                let result = page.json();
                (first, page, result)
            }
            (Found::Machine(a), Found::Machine(b)) => return self.machines(&a, &b, ctx, &old, &new),
            _ => {
                let help = "compare a device with a device, and a machine with a machine";
                return Err(Diag::error("E002", "one of the two is a machine and the other a device").help(help).into());
            }
        };
        let mut page = page;
        let mut result = result;
        if self.measured {
            let lines = measured(&old, &new, ctx)?;
            result["measured"] = json!(lines);
            page.add("measured", lines);
        }
        Ok(told(first, page.text(), result))
    }

    /// The devices that both have, one after the other, and what joins them.
    fn machines(&self, a: &MachineProject, b: &MachineProject, ctx: &mut Context, old: &Path, new: &Path) -> Done {
        let (before, after) = (checked_machine(a, true, ctx.progress)?, checked_machine(b, true, ctx.progress)?);
        let (Some(m), Some(n)) = (&before.0.machine, &after.0.machine) else {
            let (c, diags) = if before.0.machine.is_none() { before } else { after };
            return Ok(Outcome { diags, sources: c.sources, refused: true, ..Outcome::default() });
        };
        let first = titled(&m.name, &m.version, &n.name, &n.version);
        let mut page = Page::default();
        page.add("promises", promises(&stories_of_machine(m), &stories_of_machine(n)));
        page.add("emergency stops", things(&stops(m), &stops(n)));
        page.add("machine", things(&built(m), &built(n)));
        let asks = |m: &machine::Machine| check::told(&nihilo_check::numbers(m)).lines().map(|l| l.trim().to_string()).collect::<Vec<_>>();
        page.add("what its parts ask of each other", sets(&asks(m), &asks(n), str::to_string));
        page.add("what `nihilo check` says", sets(&findings(&before.1), &findings(&after.1), str::to_string));
        let mut text = page.text();
        let mut result = page.json();
        let mut all = serde_json::Map::new();
        for place in n.places.iter().filter(|p| m.places.contains(p)) {
            let load = |p: &MachineProject| Project::load(&p.root.join(place)).map(|d| Project { any_package: true, ..d });
            let (page, _) = devices(&load(a)?, &load(b)?)?;
            if !page.0.is_empty() {
                text.extend(["\n---- ", place, "\n", &page.text()]);
                all.insert(place.clone(), page.json());
            }
        }
        result["devices"] = all.into();
        if self.measured {
            let lines = measured(old, new, ctx)?;
            result["measured"] = json!(lines);
            let mut page = Page::default();
            page.add("measured", lines);
            text.push_str(&page.text());
        }
        Ok(told(first, text, result))
    }
}

fn told(first: String, text: String, result: Value) -> Outcome {
    let same = text.is_empty();
    let text = if same { format!("{first}\n\nnothing differs that concerns the device\n") } else { format!("{first}\n{text}") };
    Outcome { text, result: json!({ "same": same, "changes": result }), ..Outcome::default() }
}

fn titled(a: &str, v: &str, b: &str, w: &str) -> String {
    if (a, v) == (b, w) { format!("{b} {w}, before and after") } else { format!("{a} {v} -> {b} {w}") }
}

fn changed(what: &str, was: &str, is: &str) -> Option<String> {
    (was != is).then(|| format!("{what}: {was} -> {is}"))
}

/// `+` for what came, `-` for what went.
fn sets(was: &[String], is: &[String], show: impl Fn(&str) -> String) -> Vec<String> {
    let gone = was.iter().filter(|x| !is.contains(x)).map(|x| format!("- {}", show(x)));
    let came = is.iter().filter(|x| !was.contains(x)).map(|x| format!("+ {}", show(x)));
    gone.chain(came).collect()
}

fn findings(all: &Diags) -> Vec<String> {
    // E013: an old lock file says nothing about the device.
    let worth = all.0.iter().filter(|d| d.severity > Severity::Note && d.code != "E013");
    let word = |s| if s == Severity::Error { "error" } else { "warning" };
    worth.map(|d| format!("{} {}: {}", word(d.severity), d.code, d.message)).collect()
}

fn devices(a: &Project, b: &Project) -> Result<(Page, String), Diags> {
    let ((before, wrong_before), (after, wrong_after)) = (checked(a), checked(b));
    let (Some(old), Some(new)) = (&before.design, &after.design) else {
        let (which, c) = if before.design.is_none() { ("old", before) } else { ("new", after) };
        let mut diags = c.diags;
        diags.push(
            Diag::error("T003", format!("the {which} state cannot be compiled, so there is nothing to compare"))
                .help("`nihilo check` in its directory shows where in the source"),
        );
        return Err(diags);
    };
    let mut page = Page::default();
    page.add("promises", promises(&stories(old), &stories(new)));
    page.add("limits", limits(old, new));
    page.add("price", price(old, new));
    page.add("board and housing", board(old, new));
    page.add("parts", parts(old, new));
    page.add("connections", connections(old, new));
    page.add("firmware and other files", files(&a.root, &b.root));
    page.add("packages from elsewhere", hashes(&before.lock.packages, &after.lock.packages));
    let all = |mut c: Diags, more: Diags| {
        c.extend(more);
        findings(&c)
    };
    page.add("what `nihilo check` says", sets(&all(before.diags, wrong_before), &all(after.diags, wrong_after), str::to_string));
    Ok((page, titled(&old.name, &old.version, &new.name, &new.version)))
}

// ------------------------------------------------------------------ promises

/// When a promise has to hold within its time.
#[derive(Clone, Copy, PartialEq)]
enum When {
    /// At every moment.
    Throughout,
    /// At one moment at least.
    Sometime,
    /// Something counted or averaged over the whole of it: over another time it is another number.
    Mean,
    /// There is no order between two of these.
    Alone,
}

/// One expectation, of a device or of a machine, by what decides which of two asks for more.
struct Promise {
    /// What it is about, whatever it wants of it.
    subject: String,
    text: String,
    when: When,
    time: (f64, f64),
    range: Option<Range>,
}

impl Promise {
    fn of_device(d: &Design, node: Option<usize>, check: &Expectation, text: &str) -> Promise {
        use When::*;
        let part = |p: &PartId| d.parts[*p].path.clone();
        let net = |n: &NetId| d.nets[*n].name.clone();
        let shown = |p: &PartId, x: &nihilo_ir::Picture| format!("{} {}", part(p), x.file);
        let (what, of, when, time) = match check {
            Expectation::Received { part: p, text, from, by } => ("receives", format!("{} {text}", part(p)), Sometime, (*from, *by)),
            Expectation::NotReceived { part: p, text, from, to } => ("never", format!("{} {text}", part(p)), Throughout, (*from, *to)),
            Expectation::Stays { part: p, text, from, to } => ("always", format!("{} {text}", part(p)), Throughout, (*from, *to)),
            Expectation::Blinks { part: p, from, to, .. } => ("pulses", part(p), Mean, (*from, *to)),
            Expectation::Fault { part: p, text, from, by } => ("fault", format!("{} {text}", part(p)), Sometime, (*from, *by)),
            Expectation::Volts { net: n, from, to, .. } => ("volts", net(n), Throughout, (*from, *to)),
            Expectation::Amps { part: p, from, to, .. } => ("current", part(p), Mean, (*from, *to)),
            Expectation::Temperature { part: p, from, to, .. } => ("temperature", part(p), Throughout, (*from, *to)),
            Expectation::Busy { part: p, from, to, .. } => ("busy", part(p), Throughout, (*from, *to)),
            Expectation::Frequency { net: n, from, to, .. } => ("frequency", net(n), Mean, (*from, *to)),
            Expectation::Pulses { net: n, from, to, .. } => ("pulses", net(n), Mean, (*from, *to)),
            Expectation::Lit { part: p, from, by: Some(by), .. } => ("lit", part(p), Sometime, (*from, *by)),
            Expectation::Lit { part: p, by: None, .. } => ("lit", part(p), Alone, (0.0, 0.0)),
            Expectation::LitThroughout { part: p, from, to, .. } => ("lit", part(p), Throughout, (*from, *to)),
            // Two pictures are two promises; how many points may differ is a limit.
            Expectation::Shows { part: p, picture, from, by: Some(by), .. } => ("shows", shown(p, picture), Sometime, (*from, *by)),
            Expectation::Shows { part: p, picture, by: None, .. } => ("shows", shown(p, picture), Alone, (0.0, 0.0)),
            Expectation::ShowsThroughout { part: p, picture, from, to, .. } => ("shows", shown(p, picture), Throughout, (*from, *to)),
            Expectation::Color { part: p, .. } | Expectation::ColorThroughout { part: p, .. } => ("color", part(p), Alone, (0.0, 0.0)),
        };
        let subject = format!("{} {what} {of}", node.unwrap_or_default());
        Promise { subject, text: text.to_string(), when, time, range: check.range() }
    }

    fn of_machine(m: &machine::Machine, e: &machine::MachineExpect) -> Promise {
        use machine::MachineExpectation as Of;
        let joint = |j: &usize| &m.joints[*j].name;
        let camera = |unit: usize, part: usize| format!("{}/{}", m.units[unit].name, m.design(unit).parts[part].path);
        // There is no more and no less of seeing.
        let all = Range::new(0.0, 0.0);
        let (subject, when, time, range) = match &e.check {
            Of::Unit { unit, check } => {
                let p = Promise::of_device(m.design(*unit), None, check, &e.text);
                return Promise { subject: format!("{} {}", m.units[*unit].name, p.subject), ..p };
            }
            Of::Motion { joint: j, what, range, from, to } => (format!("{what:?} {}", joint(j)), When::Throughout, (*from, *to), *range),
            Of::MotionBy { joint: j, what, range, from, by } => (format!("{what:?} {} by", joint(j)), When::Sometime, (*from, *by), *range),
            Of::Stands { of, what, range, from, to } => (format!("{what:?} {}", m.called(*of)), When::Throughout, (*from, *to), *range),
            Of::StandsBy { of, what, range, from, by } => (format!("{what:?} {} by", m.called(*of)), When::Sometime, (*from, *by), *range),
            Of::Temperature { unit, part, range, from, to } => {
                let part = &m.design(*unit).parts[*part].path;
                (format!("temperature {}/{part}", m.units[*unit].name), When::Throughout, (*from, *to), *range)
            }
            Of::Sees { unit, part, what, from, to } => {
                (format!("{} sees {}", camera(*unit, *part), m.called(*what)), When::Throughout, (*from, *to), all)
            }
            Of::SeesBy { unit, part, what, from, by } => {
                (format!("{} sees {} by", camera(*unit, *part), m.called(*what)), When::Sometime, (*from, *by), all)
            }
            Of::Touch { of: [a, b], range, from, to } => {
                let range = range.unwrap_or(Range::new(0.0, f64::INFINITY));
                (format!("{} touches {}", m.called(*a), m.called(*b)), When::Throughout, (*from, *to), range)
            }
            Of::TouchBy { of: [a, b], range, from, by } => {
                let range = range.unwrap_or(Range::new(0.0, f64::INFINITY));
                (format!("{} touches {} by", m.called(*a), m.called(*b)), When::Sometime, (*from, *by), range)
            }
            Of::Bears { rod, range, from, to } => (format!("rod {}", m.rods[*rod].name), When::Throughout, (*from, *to), *range),
            Of::BearsBy { rod, range, from, by } => (format!("rod {} by", m.rods[*rod].name), When::Sometime, (*from, *by), *range),
            Of::Rest { joint: j, by } => {
                let all = Range::new(0.0, machine::REST_SPEED);
                (format!("rest {}", j.as_ref().map_or("", |j| joint(j).as_str())), When::Throughout, (*by, f64::INFINITY), all)
            }
        };
        Promise { subject, text: e.text.clone(), when, time, range: Some(range) }
    }

    /// Whether every device that keeps this one keeps `loose` as well. `None`: nobody can say from these two alone.
    fn covers(&self, loose: &Promise) -> Option<bool> {
        let within = |a: (f64, f64), b: (f64, f64)| b.0 <= a.0 && a.1 <= b.1;
        let time = match (self.when, loose.when) {
            (When::Throughout, When::Throughout) => within(loose.time, self.time),
            (When::Sometime, When::Sometime) => within(self.time, loose.time),
            (When::Mean, When::Mean) => self.time == loose.time,
            _ => return None,
        };
        let range = match (self.range, loose.range) {
            (Some(a), Some(b)) => within((a.min, a.max), (b.min, b.max)),
            (None, None) => true,
            _ => return None,
        };
        Some(time && range)
    }

    /// This one in place of `was`.
    fn against(&self, was: &Promise) -> &'static str {
        match (self.covers(was), was.covers(self)) {
            (Some(true), Some(false)) => "stricter",
            (Some(false), Some(true)) => "LOOSER",
            _ => "different",
        }
    }
}

/// A scenario as far as somebody who approves it wants to know.
struct Story {
    name: String,
    /// What happens and under which conditions.
    events: Vec<String>,
    promises: Vec<Promise>,
}

fn seconds(t: f64) -> String {
    format_si(t, Unit::Second)
}

fn action(d: &Design, a: &Action) -> String {
    let part = |p: &PartId| &d.parts[*p].path;
    let slowly = |over: &f64| if *over > 0.0 { format!(" over {}", seconds(*over)) } else { String::new() };
    match a {
        Action::Set { part: p, stimulus, value, over } => format!("{}.{stimulus} becomes {value}{}", part(p), slowly(over)),
        Action::Pulse { part: p, stimulus, value, hold } => format!("{}.{stimulus} is {value} for {}", part(p), seconds(*hold)),
        Action::Send { part: p, bytes } => format!("{} sends \"{}\"", part(p), bytes.escape_ascii()),
        Action::Ambient { celsius, over } => format!("the air becomes {celsius} C{}", slowly(over)),
        Action::Hang { part: p } => format!("the program of {} hangs", part(p)),
    }
}

fn stories(d: &Design) -> Vec<Story> {
    let story = |s: &Scenario| {
        let mut events = vec![format!("lasts {}", seconds(s.duration)), format!("begins at {} C", s.ambient_c)];
        if s.nodes > 1 {
            events.push(format!("{} devices in a row", s.nodes));
        }
        let air = |a: &Air| format!("at {} the air goes along the board with {}", seconds(a.at), format_si(a.speed, Unit::MetrePerSecond));
        events.extend(s.air.iter().map(air));
        events.extend(s.steps.iter().map(|x| {
            let node = x.node.map(|n| format!("node {n} ")).unwrap_or_default();
            format!("at {} {node}{}", seconds(x.at), action(d, &x.action))
        }));
        events.extend(s.cuts.iter().map(|c| {
            let node = c.node.map(|n| format!("node {n} ")).unwrap_or_default();
            format!("at {} {node}{}", seconds(c.at), c.told(d))
        }));
        let promises = s.expects.iter().map(|e| Promise::of_device(d, e.node, &e.check, &e.text)).collect();
        Story { name: s.name.clone(), events, promises }
    };
    d.stories().map(story).collect()
}

fn stories_of_machine(m: &machine::Machine) -> Vec<Story> {
    use machine::MachineAction as Do;
    let held = |hold: &Option<f64>| hold.map(|h| format!(" for {}", seconds(h))).unwrap_or_default();
    let event = |a: &Do| match a {
        Do::Unit { unit, action: a } => format!("{}: {}", m.units[*unit].name, action(m.design(*unit), a)),
        Do::Ambient { celsius, over } => format!("the air becomes {celsius} C over {}", seconds(*over)),
        Do::Block { joint, hold } => format!("{} is blocked{}", m.joints[*joint].name, held(hold)),
        Do::Release { joint } => format!("{} is released", m.joints[*joint].name),
        Do::Load { joint, torque, hold } => format!("{torque} N m, or N, act on {}{}", m.joints[*joint].name, held(hold)),
        Do::Push { of, newtons, at_mm, hold } => {
            format!("{newtons:?} N push {} at {at_mm:?} mm{}", m.called(*of), held(hold))
        }
        Do::Pinch { joint, thing: t, hold } => {
            let j = &m.joints[*joint];
            let how = format!(
                "{} thick, {} N/m, {} from the axis",
                format_si(t.thick, Unit::Metre),
                t.stiffness,
                format_si(t.lever, Unit::Metre)
            );
            format!("{} has something before {} in its way{}: {how}", j.name, position(j, t.closed), held(hold))
        }
        Do::Cut { cable, wire, hold } => {
            let wire = wire.map(|w| format!(" wire {}", w + 1)).unwrap_or_default();
            format!("cable {}{wire} is cut{}", m.cables[*cable].name, held(hold))
        }
        Do::Stop { stop } => format!("stop {} is pressed", m.stops[*stop].name),
        Do::Go { to } => {
            let all: Vec<String> = to.iter().map(|(j, x)| format!("{} to {}", m.joints[*j].name, position(&m.joints[*j], *x))).collect();
            format!("goes {}", all.join(", "))
        }
        Do::Follow { file } => format!("follows {file}"),
        Do::LetGo => "all joints lose their power".into(),
    };
    let story = |s: &machine::MachineScenario| {
        let mut events = vec![format!("lasts {}", seconds(s.duration)), format!("begins at {} C", s.ambient_c)];
        events.extend(s.pose.iter().map(|(j, at)| format!("begins with {} at {}", m.joints[*j].name, position(&m.joints[*j], *at))));
        events.extend(s.steps.iter().map(|x| format!("at {} {}", seconds(x.at), event(&x.action))));
        let promises = s.expects.iter().map(|e| Promise::of_machine(m, e)).collect();
        Story { name: s.name.clone(), events, promises }
    };
    m.scenarios.iter().map(story).collect()
}

fn position(j: &machine::Joint, at: f64) -> String {
    match j.kind {
        machine::JointKind::Slide => format_si(at, Unit::Metre),
        _ => machine::show_angle(at),
    }
}

fn promises(old: &[Story], new: &[Story]) -> Vec<String> {
    let mut out = Vec::new();
    for s in old {
        let Some(n) = new.iter().find(|n| n.name == s.name) else {
            out.push(format!("- scenario {} with {} is GONE", s.name, counted(s.promises.len(), "promise")));
            continue;
        };
        let mut lines = sets(&s.events, &n.events, str::to_string);
        // Each new one that differs takes the first old one about the same thing that nobody kept.
        let same = |a: &Promise, b: &Promise| a.subject == b.subject && a.text == b.text;
        let mut left: Vec<&Promise> = s.promises.iter().filter(|a| !n.promises.iter().any(|b| same(a, b))).collect();
        for b in n.promises.iter().filter(|b| !s.promises.iter().any(|a| same(a, b))) {
            match left.iter().position(|a| a.subject == b.subject) {
                Some(at) => {
                    let a = left.remove(at);
                    lines.push(format!("{}: {} -> {}", b.against(a), a.text, b.text));
                }
                None => lines.push(format!("+ {}", b.text)),
            }
        }
        lines.extend(left.iter().map(|a| format!("- {} is GONE", a.text)));
        if !lines.is_empty() {
            out.push(format!("scenario {}", n.name));
            out.extend(lines.iter().map(|l| format!("  {l}")));
        }
    }
    for n in new.iter().filter(|n| !old.iter().any(|s| s.name == n.name)) {
        out.push(format!("+ scenario {}", n.name));
        out.extend(n.promises.iter().map(|e| format!("  + {}", e.text)));
    }
    out
}

// ------------------------------------------------------------------ what makes a machine of devices

/// Everything that a machine says about one of its things, as `what of it: value`.
type Said = Vec<(String, String)>;

fn stops(m: &machine::Machine) -> Vec<(String, Said)> {
    let one = |s: &machine::Stop| {
        let mut said = vec![
            ("is".to_string(), format!("{}/{}", m.units[s.unit].name, m.design(s.unit).parts[s.part].path)),
            ("works within".to_string(), seconds(s.within)),
        ];
        said.extend(s.cuts.iter().map(|c| {
            let net = &m.design(c.unit).nets[c.net].name;
            (format!("leaves on {}/{net}", m.units[c.unit].name), c.range.show(Unit::Volt))
        }));
        (format!("stop {}", s.name), said)
    };
    m.stops.iter().map(one).collect()
}

fn built(m: &machine::Machine) -> Vec<(String, Said)> {
    let pose = |p: &solid::Pose| {
        let [x, y, z] = p.at_mm;
        let turned = if p.quat == solid::Pose::default().quat { String::new() } else { format!(", turned by {:?}", p.quat) };
        format!("{x} {y} {z} mm{turned}")
    };
    let said = |all: Vec<(&str, String)>| all.into_iter().map(|(k, v)| (k.to_string(), v)).collect::<Said>();
    let mut all = Vec::new();
    for u in &m.units {
        let on = u.mount.as_ref().map_or("nothing".into(), |(l, p)| format!("{} at {}", m.links[*l].name, pose(p)));
        let mut of = said(vec![("is", m.places[u.design].clone()), ("sits on", on)]);
        of.extend(u.held.iter().map(|h| ("is held by".to_string(), format!("{} {}", h.by, h.how).trim_end().to_string())));
        of.extend(u.defines.iter().map(|(k, v)| (format!("defines {k}"), v.clone())));
        of.extend(u.given.iter().map(|g| (format!("{} of its harness", m.designs[u.design].parts[g.part].path), g.said.clone())));
        of.extend(u.set.iter().map(|s| (format!("{}.{}", m.designs[u.design].parts[s.part].path, s.stimulus), s.value.to_string())));
        all.push((format!("unit {}", u.name), of));
    }
    for (l, link) in m.links.iter().enumerate() {
        let kg = format!("{:.3} kg", m.mass(l).kg);
        all.push((format!("link {}", link.name), said(vec![("weighs", kg), ("shapes", link.shapes.len().to_string())])));
    }
    for s in m.stands() {
        let form = |(f, at): &(Form, Pose)| match f {
            Form::Box { low, high } => format!("box {} at {}", [0, 1, 2].map(|k| format!("{} mm", high[k] - low[k])).join(" x "), pose(at)),
            Form::Cylinder { radius, height } => format!("cylinder {} mm x {height} mm at {}", 2.0 * radius, pose(at)),
            other => format!("{other:?} at {}", pose(at)),
        };
        all.push((format!("scene {}", s.name), said(vec![("is", s.forms.iter().map(form).collect::<Vec<_>>().join(", "))])));
    }
    if let Some(hold) = m.scene.as_ref().and_then(|s| s.hold) {
        let stiffness = hold.stiffness.map_or("not said".into(), |s| format!("{s} N/m"));
        all.push(("scene".into(), said(vec![("friction", hold.friction.to_string()), ("stiffness", stiffness)])));
    }
    for j in &m.joints {
        let number = |v: Option<f64>| v.map_or("no limit".into(), |v| format!("{v}"));
        let mut of = said(vec![
            ("is a", format!("{:?} from {} to {}", j.kind, m.links[j.parent].name, m.links[j.child].name).to_lowercase()),
            ("sits at", pose(&j.at)),
            ("axis", format!("{:?}", j.axis)),
            ("range", machine::show_range(&j.range, j.kind)),
            ("fastest", number(j.max_speed)),
            ("bears", number(j.max_torque)),
            ("friction", j.friction.to_string()),
            ("damping", j.damping.to_string()),
            ("without orders", format!("{:?}", j.safe).to_lowercase()),
        ]);
        if let Some(d) = &j.drive {
            let part = format!("{}/{}", m.units[d.unit].name, m.design(d.unit).parts[d.part].path);
            of.extend(said(vec![("is driven by", part), ("gear", format!("{} : 1, {} of the power", d.ratio, d.efficiency))]));
            of.extend(said(vec![("stiffness", number(d.stiffness)), ("play", d.backlash.to_string()), ("shaft at 0", d.zero.to_string())]));
            let over = d.over.iter().map(|o| format!("{} by {}", m.joints[o.joint].name, o.by)).collect::<Vec<_>>().join(", ");
            of.extend(said(vec![("its belt runs over", if over.is_empty() { "nothing".into() } else { over })]));
        }
        if let Some(t) = &j.turns {
            let part = format!("{}/{}", m.units[t.unit].name, m.design(t.unit).parts[t.part].path);
            of.extend(said(vec![("turns", part), ("turns by", t.ratio.to_string()), ("that shaft at 0", t.zero.to_string())]));
        }
        all.push((format!("joint {}", j.name), of));
    }
    for r in &m.rods {
        let end = |e: &RodEnd| format!("{} at {:.3} {:.3} {:.3} mm", m.links[e.link].name, e.at_mm[0], e.at_mm[1], e.at_mm[2]);
        let force = r.force.map_or("not said".into(), |f| format!("{f} N"));
        let made = r.round_mm.zip(r.material.as_ref()).map_or("not said".into(), |(d, m)| format!("round {d} mm of {m}"));
        let mut of =
            said(vec![("holds", format!("{} to {}", end(&r.ends[0]), end(&r.ends[1]))), ("length", format!("{:.3} mm", r.length_mm))]);
        of.extend(said(vec![
            ("is", made),
            ("stiffness", format!("{:.4e} N/m", r.stiffness)),
            ("mass", format!("{:.2} g", r.mass_kg * 1e3)),
            ("bears", force),
        ]));
        all.push((format!("rod {}", r.name), of));
    }
    for c in &m.cables {
        let end = |e: &CableEnd| e.parts.iter().map(|p| m.part_name(e.unit, *p)).collect::<Vec<_>>().join(" and ");
        let wire = |w: &Wire| format!("{} to {} {:.3} mm2", m.contact(&c.from, w.from), m.contact(&c.to, w.to), w.section_mm2);
        let wires = c.wires.iter().map(wire).collect::<Vec<_>>().join(", ");
        let ends = format!("{} to {}", end(&c.from), end(&c.to));
        all.push((
            format!("cable {}", c.name),
            said(vec![("goes from", ends), ("length", format!("{} mm", c.length_mm)), ("wires", wires)]),
        ));
    }
    let l = &m.limits;
    let kg = l.mass_kg.map_or("no limit".into(), |kg| format!("{kg} kg"));
    let air = l.ambient.show(Unit::Celsius);
    let drop = format_si(l.cable_drop, Unit::Percent);
    all.push(("limits".into(), said(vec![("air", air), ("lost in cables", drop), ("pieces", l.quantity.to_string()), ("mass", kg)])));
    all
}

fn things(old: &[(String, Said)], new: &[(String, Said)]) -> Vec<String> {
    let mut out = Vec::new();
    for (name, was) in old {
        let Some((_, is)) = new.iter().find(|(n, _)| n == name) else {
            out.push(format!("- {name} is GONE"));
            continue;
        };
        let of = |all: &Said, key: &str| all.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
        let nothing = || "nothing".to_string();
        for (key, v) in was {
            out.extend(changed(&format!("{name} {key}"), v, &of(is, key).unwrap_or_else(nothing)));
        }
        for (key, v) in is.iter().filter(|(key, _)| of(was, key).is_none()) {
            out.extend(changed(&format!("{name} {key}"), &nothing(), v));
        }
    }
    let fresh = new.iter().filter(|(n, _)| !old.iter().any(|(o, _)| o == n));
    out.extend(fresh.map(|(name, said)| {
        let all: Vec<String> = said.iter().map(|(k, v)| format!("{k} {v}")).collect();
        format!("+ {name}: {}", all.join(", "))
    }));
    out
}

fn counted(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn limits(old: &Design, new: &Design) -> Vec<String> {
    let unsaid = || "no limit".to_string();
    let all = |d: &Design| {
        let l = &d.limits;
        [
            ("pieces", l.quantity.to_string()),
            ("cost of a device", l.cost_usd.map_or_else(unsaid, |c| format!("{c} USD"))),
            ("air around it", l.ambient_c.show(Unit::Celsius)),
            ("supply current", l.supply_amps.map_or_else(unsaid, |a| format_si(a, Unit::Ampere))),
            ("size", l.size_mm.map_or_else(unsaid, |(x, y, z)| format!("{x} x {y} x {z} mm"))),
            ("hottest spot of the board", l.board_c.map_or_else(unsaid, |c| format!("{c} C"))),
        ]
    };
    all(old).iter().zip(&all(new)).filter_map(|((what, was), (_, is))| changed(what, was, is)).collect()
}

// ------------------------------------------------------------------ the thing itself

fn price(old: &Design, new: &Design) -> Vec<String> {
    let mut quantities = vec![new.limits.quantity];
    if old.limits.quantity != new.limits.quantity {
        quantities.insert(0, old.limits.quantity);
    }
    let usd = |d: &Design, n| d.parts_usd(n).map_or("a price is missing".to_string(), |p| format!("{p:.2} USD"));
    quantities.iter().filter_map(|&n| changed(&format!("parts of one device at {n} pieces"), &usd(old, n), &usd(new, n))).collect()
}

fn board(old: &Design, new: &Design) -> Vec<String> {
    let all = |d: &Design| {
        let b = &d.board;
        let (x, y, z) = d.size_mm();
        let holes: Vec<String> = b.holes.iter().map(|h| format!("M{} at {} {}", h.thread_mm, h.x_mm, h.y_mm)).collect();
        let cut: Vec<String> = b.cutouts.iter().map(|c| format!("{} x {} at {} {}", c.w_mm, c.h_mm, c.x_mm, c.y_mm)).collect();
        let corners: Vec<String> = b.outline.iter().map(|c| format!("{} {}", c.x_mm, c.y_mm)).collect();
        let printed: Vec<String> = b.texts.iter().map(|t| format!("{:?}", t.text)).collect();
        [
            ("board", format!("{} x {} mm", b.width_mm, b.height_mm)),
            ("outline", if corners.is_empty() { format!("corners of {} mm", b.corner_mm) } else { corners.join(", ") }),
            ("thickness", format!("{} mm", b.thickness_mm)),
            ("layers", b.layers.to_string()),
            ("copper", format!("{} um", b.copper_um)),
            ("finish", format!("{:?}", b.finish).to_lowercase()),
            ("colour", b.color.clone()),
            ("holes", if holes.is_empty() { "none".into() } else { holes.join(", ") }),
            ("cutouts", if cut.is_empty() { "none".into() } else { cut.join(", ") }),
            ("printed on it", if printed.is_empty() { "nothing".into() } else { printed.join(", ") }),
            ("housing", d.enclosure.as_ref().map_or("none".into(), |e| format!("walls of {} mm, {}, {}", e.wall_mm, e.material, e.color))),
            ("outside", format!("{x:.1} x {y:.1} x {z:.1} mm")),
        ]
    };
    all(old).iter().zip(&all(new)).filter_map(|((what, was), (_, is))| changed(what, was, is)).collect()
}

/// `Res 1k 0603WAF1001T5E`
fn called(d: &Design, id: PartId) -> String {
    let p = &d.parts[id];
    let value = p.value.map(|v| format!(" {v}")).unwrap_or_default();
    let number = if p.source.mpn.is_empty() { String::new() } else { format!(" {}", p.source.mpn) };
    format!("{}{value}{number}", d.def(id).name)
}

fn hint(d: &Design, h: &PlacementHint) -> String {
    match h {
        PlacementHint::At { x_mm, y_mm, rot_deg } => format!("at {x_mm} {y_mm} mm, turned by {rot_deg}"),
        PlacementHint::Edge { side, at_mm } => {
            format!("edge {}{}", format!("{side:?}").to_lowercase(), at_mm.map(|a| format!(" at {a} mm")).unwrap_or_default())
        }
        PlacementHint::Near { part, pin, within_mm } => {
            let pin = pin.map(|p| format!(".{}", d.def(*part).pins[p].name)).unwrap_or_default();
            format!("within {within_mm} mm of {}{pin}", d.parts[*part].path)
        }
        PlacementHint::Away { part, at_least_mm } => format!("{at_least_mm} mm away from {}", d.parts[*part].path),
        PlacementHint::Feels { part } => format!("feels the heat of {}", d.parts[*part].path),
        PlacementHint::Bottom => "on the solder side".into(),
    }
}

/// Of the device and of the harness: what a scenario is played with is part of what it promises.
fn parts(old: &Design, new: &Design) -> Vec<String> {
    let whose = |d: &Design, id| if d.def(id).is_virtual() { " (harness)" } else { "" };
    let mut out = Vec::new();
    for (id, p) in old.parts.iter().enumerate() {
        let Some(is) = new.part_by_path(&p.path) else {
            out.push(format!("- {}: {}{}", p.path, called(old, id), whose(old, id)));
            continue;
        };
        out.extend(changed(&p.path, &called(old, id), &called(new, is)));
        let n = &new.parts[is];
        let options = |p: &Part| {
            let numbers = p.params.iter().map(|(k, v)| format!("{k}: {v}"));
            numbers.chain(p.options.iter().map(|(k, v)| format!("{k}: {v}"))).collect::<Vec<_>>()
        };
        if called(old, id) == called(new, is) && options(p) != options(n) {
            out.extend(changed(&p.path, &options(p).join(", "), &options(n).join(", ")));
        }
        let place = |d: &Design, p: &Part| {
            let all: Vec<String> = p.hints.iter().map(|h| hint(d, h)).collect();
            if all.is_empty() { "wherever it fits".to_string() } else { all.join("; ") }
        };
        out.extend(changed(&format!("{} lies", p.path), &place(old, p), &place(new, n)));
    }
    for (id, p) in new.parts.iter().enumerate().filter(|(_, p)| old.part_by_path(&p.path).is_none()) {
        out.push(format!("+ {}: {}{}", p.path, called(new, id), whose(new, id)));
    }
    out
}

/// Nets go by the pins that they join: a name alone changes nothing, and is only told.
fn connections(old: &Design, new: &Design) -> Vec<String> {
    let pins = |d: &Design| -> Vec<BTreeSet<String>> { d.nets.iter().map(|n| n.pins.iter().map(|r| d.pin_path(*r)).collect()).collect() };
    let (was, is) = (pins(old), pins(new));
    // The two that share most belong together, by name if several share as many.
    let mut pairs: Vec<(usize, bool, usize, usize)> = Vec::new();
    let mut of: BTreeMap<&String, usize> = BTreeMap::new();
    for (n, pins) in is.iter().enumerate() {
        of.extend(pins.iter().map(|p| (p, n)));
    }
    for (o, pins) in was.iter().enumerate() {
        let mut shared: BTreeMap<usize, usize> = BTreeMap::new();
        pins.iter().filter_map(|p| of.get(p)).for_each(|n| *shared.entry(*n).or_default() += 1);
        pairs.extend(shared.iter().map(|(&n, &count)| (count, old.nets[o].name == new.nets[n].name, o, n)));
    }
    pairs.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)).then((a.2, a.3).cmp(&(b.2, b.3))));
    let (mut to, mut from): (BTreeMap<usize, usize>, BTreeSet<usize>) = Default::default();
    for (_, _, o, n) in pairs {
        if !to.contains_key(&o) && from.insert(n) {
            to.insert(o, n);
        }
    }
    let list = |pins: &BTreeSet<String>| pins.iter().cloned().collect::<Vec<_>>().join(" ");
    let mut out = Vec::new();
    for (o, net) in old.nets.iter().enumerate() {
        let Some(&n) = to.get(&o) else {
            out.push(format!("- {}: {}", net.name, list(&was[o])));
            continue;
        };
        let other = &new.nets[n];
        out.extend(changed("called", &net.name, &other.name));
        let (gone, came) = (list(&(&was[o] - &is[n])), list(&(&is[n] - &was[o])));
        if !gone.is_empty() || !came.is_empty() {
            let gone = if gone.is_empty() { gone } else { format!(" without {gone}") };
            let came = if came.is_empty() { came } else { format!(" with {came}") };
            out.push(format!("{}:{came}{gone}", other.name));
        }
        let asks = |n: &Net| {
            let volts = n.volts.map(|v| format_si(v, Unit::Volt));
            let amps = n.class.amps.map(|a| format!("{} of copper", format_si(a, Unit::Ampere)));
            let peak = n.class.peak_volts.map(|v| format!("up to {}", format_si(v, Unit::Volt)));
            let all: Vec<String> = [volts, amps, peak].into_iter().flatten().collect();
            if all.is_empty() { "nothing said".to_string() } else { all.join(", ") }
        };
        out.extend(changed(&other.name, &asks(net), &asks(other)));
    }
    let fresh = new.nets.iter().enumerate().filter(|(n, _)| !from.contains(n));
    out.extend(fresh.map(|(n, net)| format!("+ {}: {}", net.name, list(&is[n]))));
    out
}

// ------------------------------------------------------------------ files and runs

/// What people write: every file of the project but what `nihilo` makes. Names with `/`.
fn written(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut all = BTreeMap::new();
    let mut open = vec![PathBuf::new()];
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(root.join(&folder)).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = folder.join(&name);
            let Ok(kind) = entry.file_type() else { continue };
            if name.starts_with('.') || name == LOCK_FILE || (folder.as_os_str().is_empty() && name == "build") {
                continue;
            }
            if kind.is_dir() {
                open.push(path);
            } else if let (true, Ok(bytes)) = (kind.is_file(), std::fs::read(root.join(&path))) {
                all.insert(path.to_string_lossy().replace('\\', "/"), bytes);
            }
        }
    }
    all
}

fn files(old: &Path, new: &Path) -> Vec<String> {
    let (was, is) = (written(old), written(new));
    let mut out = Vec::new();
    for (name, a) in &was {
        match is.get(name) {
            None => out.push(format!("- {name}")),
            Some(b) if a != b => out.push(match (std::str::from_utf8(a), std::str::from_utf8(b)) {
                (Ok(a), Ok(b)) => {
                    let (came, gone) = lines(a, b);
                    format!("{name}: {} new, {} gone", counted(came, "line"), gone)
                }
                _ => format!("{name}: {} -> {} bytes", a.len(), b.len()),
            }),
            _ => {}
        }
    }
    out.extend(is.keys().filter(|n| !was.contains_key(*n)).map(|n| format!("+ {n}")));
    out
}

/// How many lines came and went, wherever they stand.
fn lines(a: &str, b: &str) -> (usize, usize) {
    let mut count: BTreeMap<&str, isize> = BTreeMap::new();
    b.lines().for_each(|l| *count.entry(l).or_default() += 1);
    a.lines().for_each(|l| *count.entry(l).or_default() -= 1);
    let sum = |sign: isize| count.values().map(|n| (n * sign).max(0).unsigned_abs()).sum();
    (sum(1), sum(-1))
}

/// What is different in the packages of two lock files.
pub fn hashes(was: &BTreeMap<String, nihilo_lang::LockedPackage>, is: &BTreeMap<String, nihilo_lang::LockedPackage>) -> Vec<String> {
    let mut out = Vec::new();
    for (name, a) in was {
        match is.get(name) {
            None => out.push(format!("- {name}")),
            Some(b) if a.version != b.version => out.extend(changed(name, &a.version, &b.version)),
            Some(b) if a.sha256 != b.sha256 => out.push(format!("{name}: another content under the same version {}", b.version)),
            _ => {}
        }
    }
    out.extend(is.keys().filter(|n| !was.contains_key(*n)).map(|n| format!("+ {n}")));
    out
}

/// What each scenario gives on both sides: verdict and number of every expectation that both have.
fn measured(old: &Path, new: &Path, ctx: &mut Context) -> Result<Vec<String>, Diags> {
    let mut seen = Vec::new();
    for (which, dir) in [("old", old), ("new", new)] {
        ctx.watch().say(format!("running the scenarios of the {which} state"));
        let mut inner = Context { dir: dir.to_path_buf(), progress: &mut *ctx.progress, cancel: ctx.cancel.clone() };
        let done = Command::Sim(Sim::default()).run(&mut inner);
        let Some(runs) = done.result["runs"].as_array().cloned() else {
            let mut diags = done.diags;
            diags.push(Diag::error("T003", format!("the {which} state cannot be simulated, so there is nothing to compare")));
            return Err(diags);
        };
        seen.push(runs);
    }
    let checks = |runs: &[Value]| -> Vec<(String, String)> {
        let of = |r: &Value| {
            let name = r["scenario"].as_str().unwrap_or_default().to_string();
            let line = move |c: &Value| {
                let text = |key: &str| c[key].as_str().unwrap_or_default().to_string();
                let verdict = if c["passed"] == true { "" } else { "FAILS, " };
                (format!("{name}: {}", text("text")), format!("{verdict}{}", text("measured")))
            };
            let mut all: Vec<_> = r["checks"].as_array().into_iter().flatten().map(line).collect();
            for (i, n) in r["nodes"].as_array().into_iter().flatten().enumerate() {
                let node = if i > 0 { format!(" of node {i}") } else { String::new() };
                if let Some(amps) = n["supply"]["avg_amps"].as_f64() {
                    let round = format!("{amps:.2e}").parse().unwrap_or(amps);
                    all.push((
                        format!("{}: supply{node} on average", r["scenario"].as_str().unwrap_or_default()),
                        format_si(round, Unit::Ampere),
                    ));
                }
            }
            all
        };
        runs.iter().flat_map(of).collect()
    };
    let before: BTreeMap<String, String> = checks(&seen[0]).into_iter().collect();
    Ok(checks(&seen[1])
        .iter()
        .filter_map(|(what, is)| match before.get(what) {
            Some(was) => changed(what, was, is),
            None if is.starts_with("FAILS") => Some(format!("{what}: {is}")),
            None => None,
        })
        .collect())
}
