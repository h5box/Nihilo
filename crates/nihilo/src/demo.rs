//! `nihilo demo`: a page on which people play with the device before there is one. The firmware is that which goes into the
//! chip, the circuit is the small form of [`nihilo_native::small`], both as WebAssembly in the page. What one can press,
//! turn, plug in, see and hear is found in the source; nobody draws or writes anything for the page.

use crate::known::Known;
use crate::small::{self, Tried};
use crate::stages::{building, running};
use crate::view::{self, escaped, fill};
use crate::words::{Table, Words};
use crate::{Context, Done, Outcome};
use nihilo_fab::LayoutOptions;
use nihilo_ir::*;
use nihilo_lang::Found;
use nihilo_native::{Within, build_firmware, page};
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const HTML: &str = include_str!("../demo/page.html");
const STYLE: &str = include_str!("../demo/style.css");
/// Runs beside the page, or in it where a page gets no worker.
pub const SIMULATOR: &str = concat!(include_str!("../demo/simulator.js"), include_str!("../demo/worker.js"));
/// In the order in which they build on each other.
const SCRIPTS: &[&str] = &[
    include_str!("../demo/texts.js"),
    include_str!("../view/base.js"),
    include_str!("../view/bodies.js"),
    include_str!("../demo/shapes.js"),
    include_str!("../demo/stage.js"),
    include_str!("../demo/sound.js"),
    include_str!("../demo/main.js"),
];
/// Pins at which a page can listen; `NH_TONES` in `rt/web/page.h`.
const EARS: usize = 8;
/// Seconds, 46 days: nobody keeps a page open for longer.
const FOREVER: f64 = 4e6;

#[derive(Clone, Debug, Default, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Demo {
    /// Also put the names and sentences of the device on the page in the language of this table, words.zh.csv:
    /// build/demo/words.csv has all that is to be translated
    #[arg(long, value_name = "FILE")]
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    words: Option<Table>,
}

impl Demo {
    pub fn run(&self, ctx: &mut Context) -> Done {
        if let Found::Machine(_) = Found::load(&ctx.dir)? {
            let help = "take one of its devices: `nihilo -C` with the directory of that";
            return Err(Diag::error("E002", "a machine has no page to play with yet, only a device has").help(help).into());
        }
        let s = match running(ctx)? {
            Ok(s) => s,
            Err(outcome) => return Ok(outcome),
        };
        let d = &s.design;
        let words = self.words.as_ref().map(|w| Words::read(&ctx.dir, w)).transpose()?;
        let (module, image) = building("compiling the device for a page", &mut ctx.watch(), || {
            let firmware = build_firmware(&s.project, d)?;
            Ok((page::build(&s.project, d, &firmware)?, nihilo_native::small::build(&s.project, d, &firmware)?))
        })?;
        let tried = small::tried(&s, &image, ctx)?;
        let mut k = Known::default();
        k.lay_out(&s, &LayoutOptions::default(), &mut ctx.watch());
        let Some(layout) = &k.layout else { return Ok(s.outcome(k.found)) };
        let model = json!(view::bodies(d, layout, k.enclosure.as_ref(), &k.around));
        let mut setup = Setup::of(d, &tried)?;
        let said = sentences(d, &setup);
        setup.words = words.as_ref().map(|w| {
            let table = said.iter().map(|s| (s.clone(), w.say(s))).filter(|(a, b)| a != b).collect();
            Spoken { lang: w.lang.clone(), table }
        });
        let wasm = std::fs::read(&module).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", module.display())))?;
        let html = document(d, &json!({ "setup": setup, "model": model }), &wasm);
        let dir = s.project.build_dir().join("demo");
        let file = dir.join("index.html");
        let failed = |e| Diag::error("T001", format!("cannot write {}: {e}", file.display()));
        std::fs::create_dir_all(&dir).map_err(failed)?;
        nihilo_lang::replace_file(&file, html.as_bytes()).map_err(failed)?;
        // All that is to be translated, with what is translated already.
        let list = dir.join("words.csv");
        let english = Words::english();
        let asked = words.as_ref().unwrap_or(&english);
        said.iter().for_each(|s| drop(asked.say(s)));
        nihilo_lang::replace_file(&list, asked.csv().as_bytes()).map_err(failed)?;
        let main = setup.knobs.iter().filter(|k| k.main).count();
        let text = format!(
            "build/demo/index.html: open it in a browser, on a phone too; it is one file of {:.1} MB and fetches nothing\n\
             on it: {main} things to do and {} more, {} displays, {} lamps, {} sounders, {} terminals, {} stories\n\
             {}\n\
             it says by itself when it is slower than the clock, and why\n",
            html.len() as f64 / 1e6,
            setup.knobs.len() - main,
            setup.screens.len(),
            setup.lamps.len(),
            setup.sounders.len(),
            setup.terminals.len(),
            setup.stories.len(),
            held(&setup),
        );
        let result = json!({ "page": "build/demo/index.html", "bytes": html.len(), "setup": setup });
        // What the board still lacks for the factory is no matter of the page.
        k.found.0.retain(Diag::is_error);
        for x in &mut k.found.0 {
            x.severity = Severity::Warning;
        }
        k.found.extend(words.as_ref().map(Words::missing).unwrap_or_default());
        Ok(Outcome { text, result, ..s.outcome(k.found) })
    }
}

/// What has been compared, in a line.
fn held(s: &Setup) -> String {
    let differs: Vec<&str> = s.stories.iter().filter(|s| s.differs).map(|s| &*s.name).collect();
    match (&s.tried, differs.is_empty()) {
        (None, _) => "nobody has held its simplified circuit against the whole one, and it says so".into(),
        (Some(_), true) => {
            "its simplified circuit does what the whole one does in every scenario; it says when somebody leaves what was tried".into()
        }
        (Some(_), false) => format!(
            "its simplified circuit does what the whole one does but in {}, and it says so there; `nihilo small` tells what differs",
            differs.join(", ")
        ),
    }
}

/// What of the page comes from the source as a name or a sentence for people.
pub(crate) fn sentences(d: &Design, s: &Setup) -> Vec<String> {
    let parts: BTreeSet<PartId> = s.knobs.iter().map(|k| k.part).chain(s.terminals.iter().map(|t| t.part)).collect();
    let name = |p: PartId| d.parts[p].path.clone();
    let all = [d.name.clone(), d.brief.clone()].into_iter();
    let all = all.chain(s.stories.iter().map(|s| s.name.clone())).chain(parts.into_iter().map(name));
    let mut out: Vec<String> = Vec::new();
    all.chain(s.knobs.iter().map(|k| k.brief.clone())).filter(|s| !s.is_empty()).for_each(|s| {
        if !out.contains(&s) {
            out.push(s);
        }
    });
    out
}

/// What a policy calls a piece of the page that it allows.
pub(crate) fn hashed(text: &str) -> String {
    format!("'sha256-{}'", base64::encode(&Sha256::digest(text)))
}

/// The page as one file that needs nothing else.
fn document(d: &Design, data: &serde_json::Value, wasm: &[u8]) -> String {
    let script = SCRIPTS.concat();
    let (kept, blank) = without_blank(wasm);
    // Nothing is fetched. `unsafe-eval` would be more than WebAssembly needs. The worker is a piece of this page.
    let policy = format!(
        "default-src 'none'; img-src data: blob:; style-src {}; script-src {} 'wasm-unsafe-eval' blob:; worker-src blob:; base-uri 'none'; form-action 'none'",
        hashed(STYLE),
        hashed(&script)
    );
    // Inside a script element only `<` could end it.
    let safe = |text: String| text.replace('<', "\\u003c");
    fill(HTML, |name| match name {
        "policy" => policy.clone(),
        "title" => escaped(&d.name),
        "style" => STYLE.into(),
        "data" => safe(data.to_string()),
        "simulator" => safe(json!(SIMULATOR).to_string()),
        "licence" => page::LICENCE.replace('<', "&lt;"),
        "module" => base64::encode(&kept),
        "blank" => blank.iter().map(|(at, length)| format!("{at} {length}")).collect::<Vec<_>>().join(" "),
        "script" => script.clone(),
        _ => String::new(),
    })
}

/// Without the empty flash of a chip, which is megabytes of 0xFF: what is left, and where how many bytes are missing.
pub(crate) fn without_blank(wasm: &[u8]) -> (Vec<u8>, Vec<(usize, usize)>) {
    const SHORTEST: usize = 256;
    let (mut kept, mut blank, mut at) = (Vec::new(), Vec::new(), 0);
    for run in wasm.chunk_by(|a, b| (*a == 0xff) == (*b == 0xff)) {
        if run[0] == 0xff && run.len() >= SHORTEST {
            blank.push((at, run.len()))
        } else {
            kept.extend_from_slice(run)
        }
        at += run.len();
    }
    (kept, blank)
}

/// What the page has to know about the device beside its bodies. Numbers of parts, stimuli, pins and parameters are those by
/// which the module counts.
#[derive(Clone, Debug, Serialize)]
pub struct Setup {
    pub name: String,
    pub version: String,
    pub brief: String,
    /// The request that starts the device.
    pub start: String,
    /// The request that begins to play; the temperature of the air is in it.
    pub begin: String,
    /// Paths of all parts, and what they are.
    pub parts: Vec<(String, String)>,
    /// First pin of each part, and one behind the last.
    pub pins: Vec<usize>,
    pub knobs: Vec<Knob>,
    pub screens: Vec<Screen>,
    pub lamps: Vec<Lamp>,
    pub sounders: Vec<Sounder>,
    pub terminals: Vec<Terminal>,
    pub stories: Vec<Story>,
    /// With what the simplified circuit was the same as the whole one. None: with nothing.
    pub tried: Option<Vec<TriedNet>>,
    /// The coldest and the warmest air in which that was, °C.
    pub weather: Option<(f64, f64)>,
    /// The sentences of the device in another language.
    pub words: Option<Spoken>,
}

/// V, and for a supply A: as long as it stays within, somebody has held the page against the device in full.
#[derive(Clone, Debug, Serialize)]
pub struct TriedNet {
    pub net: NetId,
    pub name: String,
    pub low: f64,
    pub high: f64,
    pub amps: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Spoken {
    pub lang: String,
    pub table: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum How {
    /// As long as a finger is on it.
    Press,
    /// Something goes in or comes out.
    Plug,
    /// Yes or no.
    Switch,
    Slide,
}

/// Something that hands or the world do to the device.
#[derive(Clone, Debug, Serialize)]
pub struct Knob {
    pub number: usize,
    pub part: PartId,
    pub name: String,
    pub how: How,
    pub now: f64,
    pub low: f64,
    pub high: f64,
    pub unit: String,
    /// Shown in this many of the unit: a percentage is stored as a share.
    pub scale: f64,
    pub brief: String,
    /// It belongs to what one does with the device. The others are what else may differ.
    pub main: bool,
    /// From where to where it went in the scenarios in which the simplified circuit was the same as the whole one.
    pub tried: (f64, f64),
    /// Where on the device one finds it.
    pub place: Option<Place>,
}

/// A place at a part, in the frame of its footprint, mm.
#[derive(Clone, Debug, Serialize)]
pub struct Place {
    pub part: PartId,
    pub at: (f64, f64, f64),
    pub size: (f64, f64),
    /// Which way a plug comes out.
    pub out: (f64, f64),
}

#[derive(Clone, Debug, Serialize)]
pub struct Screen {
    pub part: PartId,
    /// Middle and size of its window.
    pub at: (f64, f64, f64),
    pub size: (f64, f64),
}

#[derive(Clone, Debug, Serialize)]
pub struct Lamp {
    pub part: PartId,
    pub at: (f64, f64, f64),
    pub size: f64,
    /// By this one asks for its current. None: the model of the part says what light it gives.
    pub param: Option<usize>,
    pub colour: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Sounder {
    pub part: PartId,
    pub at: (f64, f64, f64),
    /// The pins that make its tone.
    pub pins: Vec<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Terminal {
    pub part: PartId,
    /// What scenarios send to the device.
    pub words: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Story {
    pub name: String,
    pub seconds: f64,
    pub ambient: f64,
    pub steps: Vec<Deed>,
    /// In this one the simplified circuit does not do quite what the whole one does.
    pub differs: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Deed {
    pub at: f64,
    /// The request that does it.
    pub act: String,
    /// The stimulus, its value and for how many seconds, for the page to show it. A press ends by itself.
    pub knob: Option<(usize, f64, f64)>,
    pub press: bool,
    pub says: Option<String>,
    pub air: Option<f64>,
}

impl Setup {
    pub fn of(d: &Design, tried: &Tried) -> Result<Setup, Diag> {
        let within = tried.range.as_ref().map(|r| r.within(d)).unwrap_or_default();
        Ok(Setup {
            start: base64::encode(&page::start(d)),
            begin: base64::encode(&page::begin(d, FOREVER, within)?),
            stories: d.scenarios.iter().filter(|s| s.nodes == 1).map(|s| story(d, s, &tried.differs)).collect::<Result<_, _>>()?,
            ..Setup::seen(d, tried)
        })
    }

    /// What there is to touch and to see, without what only the module of a page understands.
    pub fn seen(d: &Design, tried: &Tried) -> Setup {
        let within = tried.range.as_ref().map(|r| r.within(d)).unwrap_or_default();
        let net = |w: &Within| {
            let name = d.nets[w.net].name.clone();
            let span = tried.range.as_ref()?.nets.get(&name)?;
            Some(TriedNet { net: w.net, name, low: span.low, high: span.high, amps: span.amps })
        };
        let nets = tried.range.as_ref().map(|_| within.iter().filter_map(net).collect());
        let mut pins = vec![0];
        pins.extend(d.parts.iter().scan(0, |n, p| {
            *n += p.pins.len();
            Some(*n)
        }));
        let sounders: Vec<Sounder> = d.real_parts().filter_map(|(id, _)| sounder(d, id)).collect();
        let mut ears = 0;
        let sounders = sounders
            .into_iter()
            .take_while(|s| {
                ears += s.pins.len();
                ears <= EARS
            })
            .collect();
        Setup {
            name: d.name.clone(),
            version: d.version.clone(),
            brief: d.brief.clone(),
            start: String::new(),
            begin: String::new(),
            parts: (0..d.parts.len()).map(|id| (d.parts[id].path.clone(), d.def(id).name.clone())).collect(),
            pins,
            knobs: knobs(d, &tried.differs),
            screens: d.real_parts().filter(|(id, _)| d.def(*id).class == PartClass::Display).map(|(id, _)| screen(d, id)).collect(),
            lamps: d.real_parts().filter(|(id, _)| d.def(*id).class == PartClass::Led).flat_map(|(id, _)| lamps(d, id)).collect(),
            sounders,
            terminals: terminals(d),
            stories: Vec::new(),
            tried: nets,
            weather: tried.range.as_ref().map(|r| (r.coldest, r.warmest)),
            words: None,
        }
    }
}

/// The opening of this kind that the part wants in its case.
fn opening(d: &Design, part: PartId, kind: OpeningKind) -> Option<&Opening> {
    d.body(part).openings.iter().find(|o| o.kind == kind)
}

fn top(d: &Design, part: PartId) -> (f64, f64, f64) {
    let b = d.body(part);
    (b.offset_mm.0, b.offset_mm.1, b.top_mm())
}

/// What scenarios make of each stimulus.
fn used(d: &Design) -> BTreeMap<(PartId, &str), Vec<f64>> {
    let mut all: BTreeMap<_, Vec<f64>> = BTreeMap::new();
    for step in d.scenarios.iter().flat_map(|s| &s.steps) {
        if let Action::Set { part, stimulus, value, .. } | Action::Pulse { part, stimulus, value, .. } = &step.action {
            all.entry((*part, stimulus.as_str())).or_default().push(*value);
        }
    }
    all
}

/// How far a stimulus goes in the scenarios that count. One called `temperature` is that of the air until somebody sets it.
fn way(d: &Design, differs: &[String], part: PartId, name: &str, start: f64) -> (f64, f64) {
    let counts = d.scenarios.iter().filter(|s| !differs.contains(&s.name));
    let to = |a: &Action| match a {
        Action::Set { part: p, stimulus, value, .. } | Action::Pulse { part: p, stimulus, value, .. } => {
            (*p == part && stimulus == name).then_some(*value)
        }
        Action::Ambient { celsius, .. } => (name == "temperature").then_some(*celsius),
        _ => None,
    };
    let air = |s: &Scenario| (name == "temperature").then_some(s.ambient_c);
    let values = counts.flat_map(|s| s.steps.iter().filter_map(move |step| to(&step.action)).chain(air(s)));
    values.fold((start, start), |(low, high), v| (low.min(v), high.max(v)))
}

fn knobs(d: &Design, differs: &[String]) -> Vec<Knob> {
    let used = used(d);
    let mut out = Vec::new();
    for part in 0..d.parts.len() {
        for s in &d.def(part).stimuli {
            let (Some(number), Some(range)) = (page::knob(d, part, &s.name), s.range) else { continue };
            let values = used.get(&(part, s.name.as_str()));
            let whole = |v: f64| v == 0.0 || v == 1.0;
            let yes_or_no = s.default.unit == Unit::One
                && (range.min, range.max) == (0.0, 1.0)
                && whole(s.default.value)
                && values.is_none_or(|v| v.iter().all(|v| whole(*v)));
            let how = match s.name.as_str() {
                "pressed" => How::Press,
                "connected" => How::Plug,
                _ if yes_or_no => How::Switch,
                _ => How::Slide,
            };
            let place = match how {
                How::Press => finger(d, part),
                How::Plug => socket(d, part),
                _ => None,
            };
            // What is another in every piece is no deed. Such a stimulus may have all of its range on the bench, too.
            let of_the_piece =
                s.differs || s.instrument || s.aside || (s.ask.is_none() && s.hand.is_none() && s.bench.is_some_and(|b| b == range));
            let cells = how == How::Plug && d.def(part).class == PartClass::Battery;
            // Several thermometers that nobody sets watch the device itself, as one beside each cell does. One alone feels the air.
            let several = || {
                let more = |id: PartId| id != part && d.def(id).stimuli.iter().any(|o| o.name == s.name);
                values.is_none() && (0..d.parts.len()).any(more)
            };
            let known = matches!(s.name.as_str(), "temperature" | "humidity" | "light" | "position" | "angle") && !several();
            let by_hand = how == How::Press || place.is_some() || cells || known || s.ask.is_some() || s.hand.is_some();
            out.push(Knob {
                number,
                part,
                name: s.name.clone(),
                how,
                now: s.default.value,
                low: range.min,
                high: range.max,
                unit: s.default.unit.symbol().into(),
                scale: if s.default.unit == Unit::Percent { 100.0 } else { 1.0 },
                brief: s.brief.clone(),
                main: !(s.instrument || s.aside) && (by_hand || (values.is_some() && !of_the_piece)),
                tried: way(d, differs, part, &s.name, s.default.value),
                place,
            });
        }
    }
    out
}

/// Where a finger goes: the button that the part has, else its top.
fn finger(d: &Design, part: PartId) -> Option<Place> {
    d.def(part).on_board().then(|| {
        let size = d.body(part).size_mm;
        match opening(d, part, OpeningKind::Button) {
            Some(o) => Place { part, at: o.at_mm, size: o.size_mm, out: (0.0, 0.0) },
            None => Place { part, at: top(d, part), size: (size.0, size.1), out: (0.0, 0.0) },
        }
    })
}

/// The socket on the board to which this part of the harness is connected: that with which it shares the most.
fn socket(d: &Design, harness: PartId) -> Option<Place> {
    let nets: BTreeSet<NetId> = d.parts[harness].pins.iter().flatten().copied().filter(|n| *n != d.ground).collect();
    let shared = |id: PartId| d.parts[id].pins.iter().flatten().filter(|n| nets.contains(n)).count();
    let plugs = d.real_parts().filter(|(id, _)| opening(d, *id, OpeningKind::Plug).is_some());
    let (part, count) = plugs.map(|(id, _)| (id, shared(id))).max_by_key(|&(id, n)| (n, std::cmp::Reverse(id)))?;
    let o = opening(d, part, OpeningKind::Plug).filter(|_| count > 0)?;
    let out = match d.footprint(part).edge?.faces {
        Side::Left => (-1.0, 0.0),
        Side::Right => (1.0, 0.0),
        Side::Top => (0.0, 1.0),
        Side::Bottom => (0.0, -1.0),
    };
    Some(Place { part, at: o.at_mm, size: o.size_mm, out })
}

fn screen(d: &Design, part: PartId) -> Screen {
    let b = d.body(part);
    match opening(d, part, OpeningKind::Window) {
        Some(o) => Screen { part, at: o.at_mm, size: o.size_mm },
        None => Screen { part, at: top(d, part), size: (0.9 * b.size_mm.0, 0.9 * b.size_mm.1) },
    }
}

/// One for each diode in the case; one with a chip in it tells its colour itself.
fn lamps(d: &Design, part: PartId) -> Vec<Lamp> {
    let (p, b) = (&d.parts[part], d.body(part));
    let lamp = |param, colour| Lamp { part, at: top(d, part), size: b.size_mm.0.min(b.size_mm.1), param, colour };
    let diodes: Vec<usize> = (0..p.elements.len()).filter(|&i| p.elements[i].kind == ElementKind::Diode).collect();
    if d.def(part).behavior.is_some() || diodes.is_empty() {
        return vec![lamp(None, view::light_colour(p).to_string())];
    }
    let named = |name: &str| ["red", "green", "blue", "yellow", "white"].into_iter().find(|c| c.starts_with(&name.to_lowercase()));
    let colour = |i: usize| match (diodes.len(), named(&p.elements[i].name)) {
        (2.., Some(name)) => view::colour_named(name).to_string(),
        _ => view::light_colour(p).to_string(),
    };
    diodes.iter().map(|&i| lamp(page::param(d, part, i), colour(i))).collect()
}

/// A tone is what the pins do that drive the sounder: those that one reaches from it through whatever is no controller,
/// without going along a supply.
fn sounder(d: &Design, part: PartId) -> Option<Sounder> {
    let found = tone_pins(d, part);
    let at = opening(d, part, OpeningKind::Sound).map_or_else(|| top(d, part), |o| o.at_mm);
    let pins: BTreeSet<usize> = found.into_iter().map(|pin| page::pin(d, pin)).collect();
    (!pins.is_empty()).then(|| Sounder { part, at, pins: pins.into_iter().collect() })
}

/// The pins of controllers that make the tone of a sounder; none for other parts.
pub(crate) fn tone_pins(d: &Design, part: PartId) -> Vec<PinRef> {
    if d.def(part).class != PartClass::Sounder {
        return Vec::new();
    }
    let through = |id: PartId| {
        use PartClass::*;
        matches!(d.def(id).class, Resistor | Capacitor | Inductor | Diode | Transistor | Logic | Connector)
    };
    let (mut nets, mut found) = (BTreeSet::new(), Vec::new());
    let mut open: Vec<NetId> = d.parts[part].pins.iter().flatten().copied().collect();
    while let Some(net) = open.pop() {
        if d.nets[net].kind != NetKind::Signal || d.nets[net].volts.is_some() || !nets.insert(net) {
            continue;
        }
        for pin in &d.nets[net].pins {
            match d.def(pin.part).class {
                PartClass::Mcu | PartClass::Module => {
                    found.push(*pin);
                }
                _ if through(pin.part) => open.extend(d.parts[pin.part].pins.iter().flatten()),
                _ => {}
            }
        }
    }
    found
}

fn terminals(d: &Design) -> Vec<Terminal> {
    // The text of a display is what a test reads on it: here one sees it.
    let shows = |id: &PartId| {
        let def = d.def(*id);
        // Without a port it has no line to the device, and what it says is for tests.
        def.class != PartClass::Display && !def.ports.is_empty() && def.behavior.as_ref().is_some_and(|b| b.shows_text)
    };
    let one = |part: PartId| {
        let mut words: Vec<String> = Vec::new();
        for step in d.scenarios.iter().flat_map(|s| &s.steps) {
            if let Action::Send { part: to, bytes } = &step.action
                && *to == part
                && let Ok(text) = String::from_utf8(bytes.clone())
                && !words.contains(&text)
            {
                words.push(text);
            }
        }
        // One sentence, and whole: some scenarios cut a line in pieces, or send several at once.
        let ends = |w: &String| w.ends_with(['\n', '\r']);
        let cut = words.iter().any(ends);
        let whole = |w: &String| {
            let line = w.trim_end_matches(['\r', '\n']);
            !line.trim().is_empty() && !line.contains(char::is_control) && (ends(w) || !cut)
        };
        words.retain(whole);
        Terminal { part, words }
    };
    (0..d.parts.len()).filter(shows).map(one).collect()
}

fn story(d: &Design, s: &Scenario, differs: &[String]) -> Result<Story, Diag> {
    let deed = |step: &Step| -> Result<Deed, Diag> {
        let act = base64::encode(&page::act(d, &step.action)?);
        let plain = Deed { at: step.at, act, knob: None, press: false, says: None, air: None };
        Ok(match &step.action {
            Action::Set { part, stimulus, value, over } => {
                Deed { knob: page::knob(d, *part, stimulus).map(|n| (n, *value, *over)), ..plain }
            }
            Action::Pulse { part, stimulus, value, hold } => {
                Deed { knob: page::knob(d, *part, stimulus).map(|n| (n, *value, *hold)), press: true, ..plain }
            }
            Action::Send { bytes, .. } => Deed { says: Some(String::from_utf8_lossy(bytes).into_owned()), ..plain },
            Action::Ambient { celsius, .. } => Deed { air: Some(*celsius), ..plain },
            Action::Hang { .. } => plain,
        })
    };
    let steps = s.steps.iter().map(deed).collect::<Result<_, _>>()?;
    Ok(Story { name: s.name.clone(), seconds: s.duration, ambient: s.ambient_c, steps, differs: differs.contains(&s.name) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    #[test]
    fn empty_flash_is_left_out() {
        let wasm = [&[1, 255, 2][..], &[255; 300], &[3], &[255; 255], &[4], &[255; 256]].concat();
        let (kept, blank) = without_blank(&wasm);
        assert_eq!((kept.len(), &blank[..]), (3 + 1 + 255 + 1, &[(3, 300), (560, 256)][..]));
        assert_eq!(wasm.len(), kept.len() + 556);
    }

    /// Among the deeds is what a hand or the weather does. What a scenario tells a bench or a fault is not, nor what such a bench says.
    #[test]
    fn a_panel_for_hands() {
        let of = |name: &str| {
            let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(name);
            let d = compile(&Project::load(&dir).unwrap()).design.unwrap();
            let s = Setup::of(&d, &Tried::default()).unwrap();
            let path = |p: PartId| d.parts[p].path.clone();
            let main: Vec<String> = s.knobs.iter().filter(|k| k.main).map(|k| format!("{}.{}", path(k.part), k.name)).collect();
            let terminals: Vec<String> = s.terminals.iter().map(|t| format!("{}: {}", path(t.part), t.words.concat())).collect();
            (main.join(" "), terminals.join("; "))
        };
        let says = |name: &str, main: &str, terminals: &str| assert_eq!(of(name), (main.into(), terminals.into()), "{name}");
        says("sentinel", "env.temperature env.humidity host.volts host.connected sw.pressed", "term: beep\nmute\n");
        says("blind/freezer-door", "cells.volts magnet.gap", "");
        says("blind/hand-warmer", "cell.charge glove.hand glove.skin host.connected sw.pressed", "term: THERMOSTAT");
        says(
            "blind/light-bar",
            "host.connected pc.connected pc.open pc.restart",
            "pc: red\ngreen 30\noff\n#FF8000 50\r\n3 off\nhello?\n3 blue\nwhite\n",
        );
        says(
            "blind/honey-scale",
            "adc.temperature bench.jar bench.honey bench.weight bench.push bench.lift host.connected sw.pressed",
            "term: ",
        );
    }

    /// Beyond these the page says that nobody has checked it. A scenario in which the two circuits differ has checked nothing.
    #[test]
    fn how_far_each_knob_was_tried() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/sentinel");
        let d = compile(&Project::load(&dir).unwrap()).design.unwrap();
        let of = |differs: &[&str]| {
            let tried = Tried { range: None, differs: differs.iter().map(|s| s.to_string()).collect() };
            let s = Setup::of(&d, &tried).unwrap();
            ["temperature", "humidity", "volts"].map(|name| s.knobs.iter().find(|k| k.name == name).unwrap().tried)
        };
        assert_eq!(of(&[]), [(23.0, 50.0), (0.15, 0.95), (0.0, 5.0)]);
        // It is 50 degrees in one scenario only, and there it is the air.
        assert!(of(&["left-alone"])[0].1 < 50.0);
    }

    /// The tables of the examples have all that the pages of these devices show, also what comes from the packages.
    #[test]
    fn the_examples_speak_chinese() {
        for name in ["sentinel", "blind/freezer-door", "blind/honey-scale", "blind/hand-warmer", "blind/light-bar"] {
            let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(name);
            let d = compile(&Project::load(&dir).unwrap()).design.unwrap();
            let said = sentences(&d, &Setup::of(&d, &Tried::default()).unwrap());
            for k in d.scenarios.iter().filter(|s| s.nodes == 1).map(|s| &s.name).chain([&d.name, &d.brief]) {
                assert!(said.contains(k), "{name}: {k}");
            }
            let words = Words::read(&dir, &"words.zh.csv".parse().unwrap()).unwrap();
            said.iter().for_each(|s| drop(words.say(s)));
            assert!(words.missing().0.is_empty(), "{name}: {:#?}", words.missing());
        }
    }
}
