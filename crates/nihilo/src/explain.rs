//! `nihilo explain`: everything an agent has to look up, without a browser.

use crate::{Context, Done, Outcome, assumed, card, check, fail};
use nihilo_ir::{BehaviorKind, Diag, Diags};
use nihilo_lang::{Found, PackageInfo, Project, brief, closest, describe, describe_all, distance};
use serde_json::json;
use std::fmt::Write as _;

const DIAGNOSTICS: &str = include_str!("../../../docs/DIAGNOSTICS.md");

struct Topic {
    name: &'static str,
    /// Where the text stands in the repository of Nihilo, which its users do not have.
    file: &'static str,
    about: &'static str,
    text: &'static str,
}

/// What a controller adds to `hal.h`, or lacks of it.
const ADDS: &str = "hal_mcu.h";

/// Generated from the project at hand, so it is no fixed text.
const BOARD: &str = "board.h";

const TOPICS: &[Topic] = &[
    Topic {
        name: "workflow",
        file: "crates/nihilo/templates/blank/AGENTS.md",
        about: "from a wish to a device, step by step",
        text: include_str!("../templates/blank/AGENTS.md"),
    },
    Topic {
        name: "example",
        file: "docs/EXAMPLE.md",
        about: "a whole device to copy from: a button, a light and text on a serial port, source and firmware",
        text: include_str!("../../../docs/EXAMPLE.md"),
    },
    Topic {
        name: "language",
        file: "docs/LANGUAGE.md",
        about: "the source language: devices, solids, scenarios, machines",
        text: include_str!("../../../docs/LANGUAGE.md"),
    },
    Topic {
        name: "packages",
        file: "docs/PACKAGES.md",
        about: "how a part is written: pins, model, driver, footprint",
        text: include_str!("../../../docs/PACKAGES.md"),
    },
    Topic {
        name: "hal",
        file: "crates/nihilo-native/fw/hal.h",
        about: "what firmware and drivers can call",
        text: concat!(
            include_str!("../../nihilo-native/fw/hal.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_text.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_spi.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_i2s.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_half.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_can.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_usb.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_motor.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_encoder.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_timer.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_store.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_sleep.h"),
            "\n",
            include_str!("../../nihilo-native/fw/hal_dac.h"),
        ),
    },
    Topic {
        name: "model",
        file: "crates/nihilo-native/rt/nh_model.h",
        about: "what the behaviour of a part of your own is written against",
        text: include_str!("../../nihilo-native/rt/nh_model.h"),
    },
    Topic {
        name: "circuit",
        file: "crates/nihilo-native/rt/analog.md",
        about: "the equations of every circuit element",
        text: include_str!("../../nihilo-native/rt/analog.md"),
    },
    Topic {
        name: "step",
        file: "docs/STEP.md",
        about: "how a program of yours moves the simulation on and does things to it: JSON, with an example",
        text: include_str!("../../../docs/STEP.md"),
    },
    Topic {
        name: "dev",
        file: "docs/DEV.md",
        about: "a device that runs while it is written, and how pages, brains and other programs join it over a WebSocket",
        text: include_str!("../../../docs/DEV.md"),
    },
    Topic {
        name: "fab",
        file: "docs/FAB.md",
        about: "how board, enclosure and order files are made",
        text: include_str!("../../../docs/FAB.md"),
    },
    Topic {
        name: "physics",
        file: "docs/PHYSICS.md",
        about: "heat, copper, edges and emissions, and how far to trust them",
        text: include_str!("../../../docs/PHYSICS.md"),
    },
    Topic {
        name: "diagnostics",
        file: "docs/DIAGNOSTICS.md",
        about: "all codes in one line each; one letter or digit narrows them down: `nihilo explain F01`",
        text: DIAGNOSTICS,
    },
    Topic {
        name: "status",
        file: "docs/STATUS.md",
        about: "what was tried and what was not",
        text: include_str!("../../../docs/STATUS.md"),
    },
    Topic {
        name: "limits",
        file: "docs/LIMITS.md",
        about: "what a green run does not say: what the simulation leaves out",
        text: include_str!("../../../docs/LIMITS.md"),
    },
    Topic {
        name: "promises",
        file: "docs/PROMISES.md",
        about: "what stays as it is in later versions, and what may change",
        text: include_str!("../../../docs/PROMISES.md"),
    },
    Topic {
        name: "estimates",
        file: "docs/ESTIMATES.md",
        about: "numbers of parts that nobody has published, and what was assumed",
        text: include_str!("../../../docs/ESTIMATES.md"),
    },
    Topic {
        name: "truth",
        file: "docs/TRUTH.md",
        about: "what a real chip said to the simulation",
        text: include_str!("../../../docs/TRUTH.md"),
    },
];

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Explain {
    /// A code (C013), the beginning of codes (C), a package or the last word of it (sensor/sht40, sht40), a part (Sht40), a word of the language or a function (expect, hal_pwm, button_held), a command (deploy), a directory of packages (world), a header firmware includes (board.h as this project generates it, hal_mcu.h or mcu/esp32c3/hal_mcu.h, hal_text.h, button.h) or a model (nh_net.h), or a topic (workflow, example, language, packages, hal, model, circuit, step, fab, physics, diagnostics, status, limits, estimates, truth); nothing lists what there is
    #[serde(default)]
    what: Option<String>,
    /// More words of the same question, for whoever does not put it in quotes.
    #[arg(hide = true)]
    #[serde(skip)]
    more: Vec<String>,
}

impl Explain {
    /// The first device of the machine here that knows this, or the standard packages. `board.h` belongs to one device.
    fn of_a_machine(&self, ctx: &Context) -> Option<Project> {
        let Ok(Found::Machine(m)) = Found::load(&ctx.dir) else { return None };
        let what = self.what.as_deref().unwrap_or_default();
        if what == BOARD {
            return None;
        }
        let devices = Found::Machine(m.clone()).devices().into_iter().filter_map(|place| Project::load(&m.root.join(place)).ok());
        let knows = |p: &Project| !matches!(called(p, what), Called::Nothing(_)) || header(p, what).is_some();
        Some(devices.into_iter().find(knows).unwrap_or_else(Project::detached))
    }

    pub fn run(&self, ctx: &mut Context) -> Done {
        // Inside a project its own packages count too.
        let (project, missing) = match ctx.project() {
            Ok(p) => (p, None),
            Err(why) => match self.of_a_machine(ctx) {
                Some(p) => (p, None),
                None => (Project::detached(), Some(why)),
            },
        };
        let Some(first) = &self.what else { return Ok(contents(&project)) };
        let what = &std::iter::once(first).chain(&self.more).map(String::as_str).collect::<Vec<_>>().join(" ");
        if what == BOARD {
            return match missing {
                None => board(&project),
                Some(why) if is_outside(&why) => fail(
                    Diag::error("E001", "board.h is made from the hardware source of a device, and here is none")
                        .help("run this in the directory of a project"),
                ),
                Some(why) => Err(why),
            };
        }
        let text = TOPICS.iter().find(|t| t.is(what)).map(Topic::read).or_else(|| code(&what.to_uppercase()).map(readable));
        if let Some(text) = text.or_else(|| codes(&what.to_uppercase())).or_else(|| own_header(what)).or_else(|| header(&project, what)) {
            return Ok(Outcome { result: json!({ "text": text }), text, ..Outcome::default() });
        }
        // With a slash it is the name of a package.
        let written =
            if what.contains('/') { None } else { passages(&project, what).or_else(|| passages(&project, &format!("hal_{what}"))) };
        // What bears just this name comes before what is written about the word.
        let written = below(&project, what).into_iter().chain(written).reduce(|a, b| a + "\n" + &b);
        let command = command(what).or_else(|| shown(what));
        let (mut text, mut result) = match called(&project, what) {
            Called::Package(path) => {
                let info = describe(&project, &path)?;
                let assumed = assumed::about(&info);
                let mut result = json!(info);
                result["assumed"] = assumed.trim().into();
                (card::package(&info, &project.registry) + &assumed, result)
            }
            Called::Part(info, name) => one(&project, *info, &name),
            Called::Several(all) => {
                let list: String = all.iter().map(|(name, path)| format!("  {name:22} of {path}\n")).collect();
                (format!("`{what}` is the name of several\n{list}"), json!({ "several": all }))
            }
            Called::Nothing(near) => {
                if let Some(text) = command.into_iter().chain(written).reduce(|a, b| a + "\n" + &b) {
                    return Ok(Outcome { result: json!({ "text": text }), text, ..Outcome::default() });
                }
                // It may well be known to the project that cannot be read.
                if let Some(why) = missing.filter(|why| !is_outside(why)) {
                    return Err(why);
                }
                let words: Vec<&str> = what.split_whitespace().filter(|w| w.len() > 2 && *w != what.as_str()).collect();
                let parts = if words.is_empty() { Vec::new() } else { names(&project) };
                let alone: Vec<String> = words
                    .into_iter()
                    .filter(|w| passages(&project, w).is_some() || !matches!(among(&project, parts.clone(), w), Called::Nothing(_)))
                    .map(|w| format!("`nihilo explain {w}`"))
                    .collect();
                if !alone.is_empty() {
                    let none = Diag::error("E010", format!("nothing is known about `{what}`"));
                    return fail(none.help(format!("ask for one word: {}", alone.join(", "))));
                }
                return fail(nothing(what, &near));
            }
        };
        // What is written about the same word stands below.
        if let Some(written) = written {
            let _ = write!(text, "\n{written}");
            result["text"] = written.into();
        }
        if let Some(help) = command {
            text = format!("{help}\n{text}");
            result["command"] = help.into();
        }
        Ok(Outcome { text, result, ..Outcome::default() })
    }
}

/// Nothing has this name. A code is no misspelt part, and a topic or a command is nearer than a part that is no more alike.
fn nothing(what: &str, near: &[(String, String)]) -> Diag {
    let is_code = what.len() == 4 && what.starts_with(|c: char| c.is_ascii_alphabetic()) && what[1..].bytes().all(|b| b.is_ascii_digit());
    if is_code {
        let letter = what[..1].to_uppercase();
        let help = match codes(&letter) {
            Some(_) => format!("`nihilo explain {letter}` lists those that begin with {letter}"),
            None => "`nihilo explain diagnostics` lists all codes".into(),
        };
        return Diag::error("E010", format!("no message has the code {}", what.to_uppercase())).help(help);
    }
    let commands = <crate::Cli as clap::CommandFactory>::command();
    let own = TOPICS.iter().map(|t| t.name).chain([BOARD]).chain(commands.get_subcommands().map(|c| c.get_name()));
    let least = near.first().map_or(usize::MAX, |(name, _)| distance(&name.to_lowercase(), &what.to_lowercase()));
    let meant = closest(what, own).filter(|word| distance(word, &what.to_lowercase()) <= least);
    let help = match meant {
        Some(word) => format!("did you mean `nihilo explain {word}`?"),
        None => format!("the nearest names are {}; `nihilo explain` without arguments lists all packages", listed(near)),
    };
    Diag::error("E010", format!("nothing is known about `{what}`")).help(help)
}

fn listed(near: &[(String, String)]) -> String {
    near.iter().map(|(name, path)| format!("{name} of {path}")).collect::<Vec<_>>().join(", ")
}

/// Why there is no package of this name, for somebody who wants to use it, and what comes nearest.
pub fn unknown(project: &Project, what: &str) -> Diags {
    let help = match (closest(what, project.registry.paths()), called(project, what)) {
        (Some(near), _) => format!("did you mean `{near}`?"),
        (_, Called::Package(path)) => format!("its whole name is `{path}`"),
        (_, Called::Part(info, name)) => format!("{name} is a part of `{}`", info.path),
        (_, Called::Several(all)) => format!("several have that name: {}", listed(&all)),
        (_, Called::Nothing(near)) => format!("the nearest names are {}; `nihilo add` without arguments lists all packages", listed(&near)),
    };
    Diags(vec![Diag::error("E010", format!("there is no package `{what}`")).help(help)])
}

/// What a name means among the packages.
enum Called {
    Package(String),
    /// This one of a package that has others.
    Part(Box<PackageInfo>, String),
    /// Names, and the packages they are of.
    Several(Vec<(String, String)>),
    /// The nearest ones.
    Nothing(Vec<(String, String)>),
}

/// The parts and modules of all packages, each with its package.
fn names(project: &Project) -> Vec<(String, String)> {
    let all = describe_all(project).filter_map(|(path, info)| Some((path, info.ok()?)));
    all.flat_map(|(path, info)| info.types().map(|t| (t.to_string(), path.to_string())).collect::<Vec<_>>()).collect()
}

/// The whole name of a package, or the name of a part or module, or the last word of the name of a package. Small and large letters
/// are one, unless that would mean several.
fn called(project: &Project, what: &str) -> Called {
    if let Some(p) = project.registry.get(what) {
        return Called::Package(p.path.clone());
    }
    among(project, names(project), what)
}

fn among(project: &Project, parts: Vec<(String, String)>, what: &str) -> Called {
    let packages: Vec<(String, String)> = project.registry.paths().map(|p| (p.rsplit('/').next().unwrap_or(p).into(), p.into())).collect();
    let part = |(name, path): &(String, String)| match describe(project, path) {
        Ok(info) if info.types().count() > 1 => Called::Part(Box::new(info), name.clone()),
        _ => Called::Package(path.clone()),
    };
    if let Some(found) = parts.iter().find(|(name, _)| name == what) {
        return part(found);
    }
    let small = what.to_lowercase();
    let same = |all: &[(String, String)]| -> Vec<(String, String)> {
        all.iter().filter(|(name, path)| [name, path].iter().any(|x| x.to_lowercase() == small)).cloned().collect()
    };
    match (&same(&parts)[..], &same(&packages)[..]) {
        ([one], []) => part(one),
        // A package that is named after a part in it.
        ([one], [(_, path)]) if one.1 == *path => part(one),
        ([], [(_, path)]) => Called::Package(path.clone()),
        ([], []) => {
            let mut all: Vec<_> = parts.into_iter().chain(packages).map(|x| (distance(&x.0.to_lowercase(), &small), x)).collect();
            all.sort();
            all.dedup_by(|a, b| a.1.1 == b.1.1 && a.1.0.eq_ignore_ascii_case(&b.1.0));
            Called::Nothing(all.into_iter().take(3).map(|(_, x)| x).collect())
        }
        (parts, packages) => Called::Several(parts.iter().chain(packages).cloned().collect()),
    }
}

/// One part of a package, how to write it, and the names of the others.
fn one(project: &Project, mut info: PackageInfo, name: &str) -> (String, serde_json::Value) {
    let others: Vec<String> = info.types().filter(|t| *t != name).map(String::from).collect();
    info.parts.retain(|p| p.def.name == name);
    info.modules.retain(|m| m.name == name);
    let params = info.parts.iter().map(|p| &p.params).chain(info.modules.iter().map(|m| &m.params)).flatten();
    let asks: Vec<&str> = params.filter(|p| p.default.is_none()).map(|p| p.name.as_str()).collect();
    let asks = if asks.is_empty() { String::new() } else { format!("({})", asks.join(", ")) };
    let mut text = card::package(&info, &project.registry);
    let written = format!("    use {}\n", info.path);
    text = text.replacen(&written, &format!("{written}    x: {name}{asks}\n"), 1);
    let assumed = assumed::about(&info);
    text += &assumed;
    let _ = writeln!(text, "\n{} has {} more: {}", info.path, others.len(), others.join(", "));
    let mut result = json!(info);
    result["assumed"] = assumed.trim().into();
    result["others"] = json!(others);
    (text, result)
}

/// What is done, and the command that does it, where nobody would guess the one from the other.
const DONE_BY: [(&str, &str); 8] = [
    ("attack", "redteam"),
    ("attacks", "redteam"),
    ("gerber", "fab"),
    ("red-team", "redteam"),
    ("simulate", "sim"),
    ("simulation", "sim"),
    ("upload", "firmware"),
    ("wave", "sim"),
];

/// What `--help` says of a command.
fn command(name: &str) -> Option<String> {
    if let Some((_, by)) = DONE_BY.iter().find(|x| x.0 == name) {
        return Some(format!("`nihilo {by}` does this\n\n{}", command(by)?));
    }
    let all = <crate::Cli as clap::CommandFactory>::command();
    all.find_subcommand(name)?;
    let asked = <crate::Cli as clap::Parser>::try_parse_from(["nihilo", name, "--help"]).err()?;
    Some(asked.render().to_string())
}

/// Words that people come with and that nothing here is called, and where what they mean is written.
const MEANT: &[(&[&str], &str)] = &[
    (
        &[
            "blink", "console", "debounce", "debug", "gpio", "log", "message", "monitor", "print", "printf", "println", "puts", "rs232",
            "serial", "text", "uart",
        ],
        "`nihilo explain example` shows a whole device, source and firmware: a button, a light, and text on a serial port. In short: \
         `mcu.out(light) -- ..` in the source makes BOARD_LIGHT for `hal_pin_write()`, `mcu.uart(serial).tx -- ..` makes BOARD_SERIAL, \
         `hal_uart_init(BOARD_SERIAL, 115200)` and `hal_uart_puts(BOARD_SERIAL, \"ready\\n\")` print, `hal_text.h` puts numbers into a \
         text, and a `Terminal` of world/terminal in `harness` receives it. There is no printf.",
    ),
    (
        &["interrupt", "interrupts", "isr", "periodic"],
        "A steady beat from an interrupt, on the chips that have hal_timer.h: `nihilo explain hal_every`. When a pin changes, only \
         the ESP32-C3 calls a function, see `nihilo explain hal_pin_watch`; anywhere else the loop of main() asks it, as \
         `nihilo explain button.h` does, and sleeps between with `hal_sleep_ms()` or `hal_idle()`.",
    ),
    (
        &["pull-down", "pull-up", "pulldown", "pullup"],
        "Inside the chip: `hal_pin_mode(BOARD_KEY, HAL_IN_PULLUP)`, see `nihilo explain HAL_IN_PULLUP`. On the board: \
         `V3V3 -- rup: Res(10k) -- key`.",
    ),
    (
        &["bluetooth", "ble", "internet", "mqtt", "wi-fi", "wifi", "wireless"],
        "`nihilo init --from wifi` begins with a lamp that a server switches over WLAN; its radio is `nihilo explain radio/esp-at`, and \
         the network around it `nihilo explain world/wlan`. Of Bluetooth there is nothing. Other radios: `nihilo explain radio`.",
    ),
    (
        &["pinout", "pins"],
        "`nihilo explain sensor/sht40` lists the pins of a part. Which pin of the controller has which function is chosen by the compiler \
         and stands in nihilo.lock; `nihilo explain board.h` prints it, and `mcu.pwm(tone, out: PD2)` insists on one.",
    ),
];

fn shown(what: &str) -> Option<String> {
    let small = what.to_lowercase();
    let asked: Vec<&str> = small.split_whitespace().collect();
    let found = MEANT.iter().filter(|(words, _)| words.iter().any(|w| asked.contains(w)));
    found.map(|(_, text)| format!("{text}\n")).reduce(|a, b| a + "\n" + &b)
}

/// The packages in a directory of them, such as `world`.
fn below(project: &Project, what: &str) -> Option<String> {
    let beginning = format!("{}/", what.trim_end_matches('/'));
    let there = |path: &&str| path.starts_with(&beginning);
    let lines: String = project.registry.paths().filter(there).map(|path| line(project, path)).collect();
    (!lines.is_empty()).then(|| format!("packages below {beginning}; `nihilo explain <name>` shows one of them\n{lines}"))
}

/// Whether there is no project at all, as against one with a mistake.
fn is_outside(why: &Diags) -> bool {
    why.0.iter().any(|d| d.code == "E001")
}

/// What the firmware of this project gets as `board.h`, or why there is none.
fn board(project: &Project) -> Done {
    let (compiled, found) = check::checked(project);
    let mut diags = compiled.diags;
    diags.extend(found);
    let text = match &compiled.design {
        None => String::new(),
        // One without firmware may get some.
        Some(d) => {
            let chips: Vec<_> = d.mcus().collect();
            let one = |chip: &usize| {
                let whose =
                    if chips.len() > 1 { format!("/* ---- for the firmware of {} ---- */\n", d.parts[*chip].path) } else { String::new() };
                whose + &nihilo_native::board_header(d, *chip)
            };
            chips.iter().map(one).collect::<Vec<_>>().join("\n")
        }
    };
    // Everything else about a device that has a `board.h` is for `check` to say.
    diags.0.retain(|d| d.is_error());
    Ok(Outcome { result: json!({ "text": text }), text, diags, sources: compiled.sources, ..Outcome::default() })
}

/// A header that comes with a part or a package.
struct Header {
    /// As firmware includes it.
    name: String,
    package: String,
    is_own: bool,
    text: String,
}

/// Those of the project's own packages first. Of a controller only what it adds to `hal.h`: the others its drivers share.
fn headers(project: &Project) -> Vec<Header> {
    let mut all: Vec<Header> = Vec::new();
    for (path, info) in describe_all(project) {
        let Ok(info) = info else { continue };
        // What it brings without a part.
        for file in info.drivers.iter().filter(|f| f.ends_with(".h")) {
            if let Some((of, text)) = project.registry.file(path, file).and_then(|(of, name)| Some((of, of.text(name)?))) {
                let name = file.rsplit('/').next().unwrap_or(file).to_string();
                all.push(Header { is_own: project.owns(&of.path), name, text: text.into(), package: of.path.clone() });
            }
        }
        let is_chip = info.parts.iter().any(|p| matches!(p.def.behavior.as_ref().map(|b| &b.kind), Some(BehaviorKind::Mcu(_))));
        for h in info.parts.iter().flat_map(|p| nihilo_native::headers(project, &p.def)) {
            // Several packages may use the driver of one.
            let inner = is_chip && h.package == info.path && h.name != ADDS;
            if inner || all.iter().any(|x| x.package == h.package && x.name == h.name) {
                continue;
            }
            if let Some(text) = project.registry.get(&h.package).and_then(|p| p.text(&h.file)) {
                all.push(Header { is_own: project.owns(&h.package), name: h.name, text: text.into(), package: h.package });
            }
        }
    }
    all.sort_by_key(|h| !h.is_own);
    all
}

/// `button.h`, or `mcu/esp32c3/hal_mcu.h` where several packages have one of that name.
fn header(project: &Project, what: &str) -> Option<String> {
    if !what.ends_with(".h") {
        return None;
    }
    let (of, name) = what.rsplit_once('/').unwrap_or(("", what));
    let mut found: Vec<Header> = headers(project).into_iter().filter(|h| h.name == name && (of.is_empty() || h.package == of)).collect();
    let all: Vec<String> = found.iter().map(|h| h.package.clone()).collect();
    // Of several the project's own, or else that of its controller, for which its source has to be compiled.
    let chips = if found.len() > 1 { controllers(project) } else { Vec::new() };
    let is_own = |h: &Header| h.is_own;
    let is_of_a_chip = |h: &Header| chips.contains(&h.package);
    for is_meant in [&is_own as &dyn Fn(&Header) -> bool, &is_of_a_chip] {
        let (meant, others): (Vec<Header>, Vec<Header>) = found.into_iter().partition(is_meant);
        found = if meant.is_empty() { others } else { meant };
    }
    let texts: Vec<String> = found.iter().map(|h| format!("`{name}` of package {}:\n\n{}", h.package, h.text)).collect();
    let others: Vec<&str> = all.iter().filter(|p| texts.len() > 1 || found.iter().all(|h| h.package != **p)).map(String::as_str).collect();
    let head = match (others.len(), texts.len()) {
        (0, _) => String::new(),
        (_, 1) => {
            format!("others have a `{name}` as well: {}; `nihilo explain {}/{name}` shows that one\n\n", others.join(", "), others[0])
        }
        _ => {
            format!("several packages have a `{name}`: {}; `nihilo explain {}/{name}` shows one of them\n\n", others.join(", "), others[0])
        }
    };
    (!texts.is_empty()).then(|| head + &texts.join("\n"))
}

/// One of Nihilo itself: what firmware finds beside `hal.h`, or a model beside `nh_model.h`.
fn own_header(what: &str) -> Option<String> {
    let mut all = nihilo_native::firmware::HAL_HEADERS.iter().chain(nihilo_native::HEADERS);
    all.find(|(name, _)| *name == what && name.ends_with(".h")).map(|(_, text)| readable(text))
}

/// The packages of those that the device of this project has.
fn controllers(project: &Project) -> Vec<String> {
    let design = check::checked(project).0.design;
    design.iter().flat_map(|d| d.mcus().map(|chip| d.defs[d.parts[chip].def].package.clone())).collect()
}

impl Topic {
    /// People ask for `hal.h` as well.
    fn is(&self, what: &str) -> bool {
        self.name == what || self.file.rsplit('/').next() == Some(what)
    }

    fn read(&self) -> String {
        if self.text != DIAGNOSTICS {
            return readable(self.text);
        }
        let head = DIAGNOSTICS.split("\n## ").next().unwrap_or_default();
        format!("{}\n{}", readable(head), codes("").unwrap_or_default())
    }
}

/// A text with commands in place of files that only the repository of Nihilo has.
pub fn readable(text: &str) -> String {
    let mut text = text.to_string();
    for t in TOPICS.iter().filter(|t| t.name != "workflow") {
        let (file, command) = (t.file.rsplit('/').next().unwrap_or(t.file), format!("`nihilo explain {}`", t.name));
        for named in [format!("[{file}]({file})"), format!("`{}`", t.file), t.file.to_string()] {
            text = text.replace(&named, &command);
        }
    }
    // Of a link into the source only the words lead anywhere.
    while let Some(at) = text.find("](../") {
        let end = text[at..].find(')').map_or(text.len(), |n| at + n + 1);
        text.replace_range(at..end, "");
        let from = text[..at].rfind('[').unwrap_or(at);
        text.replace_range(from..(from + 1).min(at), "");
    }
    text
}

/// What the references say about a word of the language, a function of the firmware's
/// library or one of the models, and the headers that come with parts: the paragraphs and
/// examples that use it.
fn passages(project: &Project, what: &str) -> Option<String> {
    let topics = TOPICS.iter().filter(|t| ["language", "packages", "hal", "model"].contains(&t.name));
    let mut sources: Vec<(String, String, bool)> =
        topics.map(|t| (format!("`nihilo explain {}`", t.name), t.text.into(), t.file.ends_with(".h"))).collect();
    let of_parts = headers(project).into_iter();
    sources.extend(of_parts.map(|h| (format!("`nihilo explain {}`, package {}", h.name, h.package), h.text, true)));
    let mut text = String::new();
    for (origin, whole, is_code) in &sources {
        let mut found = String::new();
        let mut heading = "";
        for block in blocks(whole) {
            if block.starts_with('#') && !is_code {
                heading = block;
            } else if uses(block, what, *is_code) {
                let above = std::mem::take(&mut heading);
                let _ = write!(found, "{above}{}{block}\n\n", if above.is_empty() { "" } else { "\n\n" });
            }
        }
        if !found.is_empty() {
            let _ = write!(text, "from {origin}:\n\n{found}");
        }
    }
    (!text.is_empty()).then(|| readable(text.trim_end()) + "\n")
}

/// Paragraphs, headings, points of a list and whole examples.
fn blocks(text: &str) -> Vec<&str> {
    let mut all = Vec::new();
    let (mut start, mut at, mut fenced) = (0, 0, false);
    for line in text.split_inclusive('\n') {
        fenced ^= line.starts_with("```");
        if !fenced && line.starts_with("- ") {
            all.push(text[start..at].trim_end());
            start = at;
        }
        if line.trim().is_empty() && !fenced {
            all.push(text[start..at].trim_end());
            start = at + line.len();
        }
        at += line.len();
    }
    all.push(text[start..].trim_end());
    all.retain(|b| !b.is_empty());
    all
}

/// Whether all these words stand in the code of a block; the rest of a text is prose.
fn uses(block: &str, words: &str, is_code: bool) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    let quoted = |prose: &str| prose.split('`').skip(1).step_by(2).map(String::from).collect::<Vec<_>>();
    let code: Vec<String> = if is_code {
        // The comments of a header are prose as well.
        let pieces = block.split("/*").enumerate().flat_map(|(i, piece)| {
            let (comment, rest) = if i == 0 { ("", piece) } else { piece.split_once("*/").unwrap_or((piece, "")) };
            quoted(comment).into_iter().chain([rest.to_string()])
        });
        pieces.collect()
    } else if block.starts_with("```") {
        vec![block.to_string()]
    } else {
        quoted(block)
    };
    let there = |w: &str| code.iter().any(|c| c.split(|c| !is_part(c)).any(|x| x == w));
    let mut words = words.split(|c| !is_part(c)).filter(|w| !w.is_empty()).peekable();
    words.peek().is_some() && words.all(there)
}

/// A line for every code that begins like this, under the headings of the reference.
fn codes(beginning: &str) -> Option<String> {
    let (letter, digits) = beginning.split_at_checked(1).unwrap_or_default();
    if beginning.len() > 3 || !letter.chars().chain(digits.chars()).zip([true, false, false]).all(|(c, first)| first != c.is_ascii_digit())
    {
        return None;
    }
    let mut text = String::new();
    let mut heading = "";
    for line in DIAGNOSTICS.lines() {
        if let Some(name) = line.strip_prefix("## ") {
            heading = name;
        } else if let Some((code, about)) = line.strip_prefix("### ").filter(|l| l.starts_with(beginning)).and_then(|l| l.split_once(" - "))
        {
            if !heading.is_empty() {
                let _ = writeln!(text, "{}{}", if text.is_empty() { "" } else { "\n" }, std::mem::take(&mut heading));
            }
            let _ = writeln!(text, "  {code}  {about}");
        }
    }
    (!text.is_empty()).then(|| text + "\n`nihilo explain <code>` tells what one means and what to do.\n")
}

/// The section of the diagnostics reference about one code.
fn code(code: &str) -> Option<&'static str> {
    let start = DIAGNOSTICS.find(&format!("\n### {code} "))? + 1;
    let rest = &DIAGNOSTICS[start..];
    let end = rest[4..].find("\n#").map_or(rest.len(), |e| e + 4);
    Some(&rest[..end])
}

fn contents(project: &Project) -> Outcome {
    let mut text = String::from("topics\n");
    for t in TOPICS {
        let _ = writeln!(text, "  {:22} {}", t.name, t.about);
    }
    let _ = writeln!(text, "  {BOARD:22} what the hardware source of the project at hand tells its firmware");
    text.push_str("\nheaders that firmware can include\n");
    let headers = headers(project);
    for h in &headers {
        let _ = writeln!(text, "  {:22} of {}", h.name, h.package);
    }
    let (list, packages) = packages(project);
    text.push_str("\npackages\n");
    text.push_str(&list);
    text.push_str("\n`nihilo explain <name>` shows one of these, or a diagnostic code such as C013, or what is\nwritten about a word, such as `expect` or `hal_pwm`.\n");
    let topics: Vec<&str> = TOPICS.iter().map(|t| t.name).chain([BOARD]).collect();
    let headers: Vec<&str> = headers.iter().map(|h| h.name.as_str()).collect();
    Outcome { text, result: json!({ "topics": topics, "headers": headers, "packages": packages }), ..Outcome::default() }
}

/// A package and what it says about itself.
fn line(project: &Project, path: &str) -> String {
    format!("  {path:22} {}\n", about(project, path))
}

fn about(project: &Project, path: &str) -> String {
    project.registry.get(path).and_then(|p| p.text("package.nhl")).map(brief).unwrap_or_default()
}

/// Every package with one line about it. The finished circuits come first: whoever finds one there
/// has no need to look for its parts.
pub fn packages(project: &Project) -> (String, serde_json::Value) {
    let (mut blocks, mut others) = (String::new(), String::new());
    let mut all = serde_json::Map::new();
    for path in project.registry.paths() {
        *if path.starts_with("block/") { &mut blocks } else { &mut others } += &line(project, path);
        all.insert(path.into(), about(project, path).into());
    }
    if !blocks.is_empty() {
        blocks = format!("  Circuits that are finished, with rules for their place on the board:\n{blocks}\n  Everything else:\n");
    }
    (blocks + &others, all.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    /// Whoever asks what was not simulated is not sent past the pages beside it.
    #[test]
    fn status_names_the_two_other_pages() {
        let page = |name: &str| TOPICS.iter().find(|t| t.is(name)).expect("a topic").read();
        let last = page("status").trim_end().lines().last().unwrap_or_default().to_string();
        assert!(last.contains("`nihilo explain limits`") && last.contains("`nihilo explain estimates`"), "{last}");
        assert!(page("limits").contains("\n## What the simulation leaves out\n"));
        assert!(page("estimates").contains("\n## Numbers nobody has published\n"));
    }

    /// A program in C can ask for the same number as a source.
    #[test]
    fn one_number_for_all_that_people_write_against() {
        let said = format!("#define NIHILO_API {} ", nihilo_lang::API);
        for name in ["hal", "model"] {
            let page = TOPICS.iter().find(|t| t.is(name)).expect("a topic").read();
            assert_eq!(page.matches("NIHILO_API").count(), 1, "{name}");
            assert!(page.contains(&said), "{name}");
        }
    }

    /// A header that another one names can be read as well.
    #[test]
    fn headers_lead_to_headers() {
        let project = Project::detached();
        let mut seen = 0;
        for topic in ["hal", "model"] {
            let text = TOPICS.iter().find(|t| t.is(topic)).expect("a topic").read();
            for name in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '.').filter(|w| w.ends_with(".h")) {
                if [BOARD, "string.h", "stdbool.h", "stddef.h", "stdint.h"].contains(&name) {
                    continue;
                }
                let found = TOPICS.iter().any(|t| t.is(name)) || own_header(name).is_some() || header(&project, name).is_some();
                assert!(found, "{topic} names {name}");
                seen += 1;
            }
        }
        assert!(seen > 10, "{seen}");
        assert!(own_header("nh_net.h").is_some() && own_header("hal_text.h").is_some());
    }

    /// Path and text of the files below a directory of the repository that are
    /// neither tests nor built.
    fn files(dir: &str, extensions: &[&str]) -> Vec<(PathBuf, String)> {
        let mut dirs = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(dir)];
        let mut all = Vec::new();
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let path = e.path();
                if path.is_dir() {
                    if !path.ends_with("tests") && !path.ends_with("target") && !path.ends_with("build") {
                        dirs.push(path);
                    }
                } else if path.extension().is_some_and(|x| extensions.iter().any(|e| x == *e)) {
                    let text = std::fs::read_to_string(&path).unwrap();
                    let text = text.split("#[cfg(test)]\nmod tests {").next().unwrap().to_string();
                    all.push((path, text));
                }
            }
        }
        all
    }

    /// Whoever installs the program has no documents beside it.
    #[test]
    fn no_text_points_to_a_file_that_users_do_not_have() {
        // In every project and package.
        let there = ["AGENTS.md", "order.md", "report.md", "jig.md", "faults.md", "machine.md", "print.md"];
        let mut wrong = Vec::new();
        for t in TOPICS {
            let text = if t.text == DIAGNOSTICS { readable(t.text) } else { t.read() };
            for (i, _) in text.match_indices(".md") {
                let name: String = text[..i].chars().rev().take_while(|c| c.is_ascii_alphanumeric() || "/_-".contains(*c)).collect();
                let name = name.chars().rev().collect::<String>() + ".md";
                if !there.iter().any(|t| name.ends_with(t)) {
                    wrong.push(format!("{}: {name}", t.name));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn finished_circuits_come_before_parts() {
        let (text, _) = packages(&Project::detached());
        let at = |what: &str| text.find(what).unwrap_or_else(|| panic!("{what} is not in {text}"));
        assert!(at("  block/input-24v ") < at("Everything else") && at("Everything else") < at("  battery/dw01a "));
        assert!(at("Circuits that are finished") < at("  block/buck-3a "));
    }

    #[test]
    fn codes_are_listed_by_their_beginning() {
        let all = codes("").unwrap();
        let count = |text: &str| text.lines().filter(|l| l.starts_with("  ")).count();
        assert_eq!(count(&all), DIAGNOSTICS.matches("\n### ").count());
        let layout = codes("F0").unwrap();
        assert!(layout.starts_with("Layout, enclosure, physics\n  F001  "), "{layout}");
        assert!(count(&layout) > 5 && count(&layout) < count(&codes("F").unwrap()) + 1);
        assert!(!layout.contains("  M0") && layout.len() < 3000, "{layout}");
        for none in ["X", "C0131", "0", "CC", "\u{fc}"] {
            assert_eq!(codes(none), None, "{none}");
        }
    }

    #[test]
    fn words_are_explained_by_the_passages_that_use_them() {
        let project = Project::detached();
        let found = |what: &str| passages(&project, what).unwrap_or_else(|| panic!("nothing about {what}"));
        for (word, topic, section) in [
            ("expect", "language", "## Scenarios"),
            ("lit", "language", "## Scenarios"),
            ("enclosure", "language", "### Enclosure, limits, search"),
            ("place", "language", "### Board"),
            ("opening", "packages", "## Mechanics"),
            ("low-while-low", "packages", "## Parameters and catalogs"),
        ] {
            let text = found(word);
            assert!(text.starts_with(&format!("from `nihilo explain {topic}`:\n\n")) && text.contains(section), "{word}: {text}");
            assert!(text.len() < 12_000, "{word}: {} bytes", text.len());
        }
        assert!(found("expect lit").len() < found("expect").len());
        assert!(!found("place").contains("hal_can.h"), "a word of the prose in a comment");
        assert!(found("hal_millis").contains("from `nihilo explain hal`"));
        assert!(found("nh_wake_at").contains("from `nihilo explain model`"));
        for none in ["lorem", "", " ", "`"] {
            assert_eq!((passages(&project, none), command(none)), (None, None), "{none:?}");
        }
        for word in ["serial", "print", "printf", "UART", "serial port"] {
            assert!(shown(word).is_some_and(|text| text.contains("`nihilo explain example`")), "{word}");
        }
        assert_eq!(shown("expect"), None);
        // What the answers name is known.
        for (words, text) in MEANT {
            assert!(shown(words[0]).is_some_and(|t| t.contains(text)));
            for name in text.split("`nihilo explain ").skip(1).map(|rest| rest.split('`').next().unwrap()) {
                let known = name == BOARD
                    || TOPICS.iter().any(|t| t.is(name))
                    || header(&project, name).or_else(|| below(&project, name)).or_else(|| passages(&project, name)).is_some()
                    || !matches!(called(&project, name), Called::Nothing(_));
                assert!(known, "{name}");
            }
        }
        for (_, by) in DONE_BY {
            assert!(command(by).is_some(), "{by}");
        }
        assert!(command("deploy").is_some_and(|text| text.contains("Usage: nihilo deploy")));
        assert_eq!(command("help"), None);
        for (name, ..) in crate::Command::all() {
            assert!(command(name).is_some_and(|text| text.contains(&format!("Usage: nihilo {name}"))), "{name}");
        }
    }

    /// Whatever a text tells somebody to run can be run.
    #[test]
    fn every_command_that_is_named_exists() {
        // `mcp` serves the others.
        let commands: Vec<&str> = crate::Command::all().iter().map(|c| c.0).chain(["mcp", "step", "dev"]).collect();
        let mut wrong = Vec::new();
        let mut seen = 0;
        let everything =
            [("docs", &["md"][..]), ("crates", &["rs", "md", "py", "nhl"]), ("registry", &["nhl", "md"]), ("examples", &["nhl", "md"])];
        for (path, text) in everything.iter().flat_map(|(dir, ext)| files(dir, ext)) {
            for (i, _) in text.match_indices("`nihilo ") {
                let word: String = text[i + 8..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
                seen += 1;
                if !word.is_empty() && !word.starts_with('-') && !commands.contains(&&word[..]) {
                    wrong.push(format!("{}: nihilo {word}", path.display()));
                }
            }
        }
        assert!(seen > 30 && wrong.is_empty(), "{seen} seen, {wrong:#?}");
    }

    /// Every code the sources can emit has a section, and no section is stale.
    #[test]
    fn every_code_is_documented() {
        let mut used = std::collections::BTreeSet::new();
        for (_, text) in files("crates", &["rs"]) {
            for (i, _) in text.match_indices('"') {
                let Some(c) = text.get(i + 1..i + 6) else { continue };
                let b = c.as_bytes();
                if b[0].is_ascii_uppercase() && b[1..4].iter().all(u8::is_ascii_digit) && b[4] == b'"' {
                    used.insert(c[..4].to_string());
                }
            }
        }
        let sections: Vec<String> =
            DIAGNOSTICS.lines().filter_map(|l| Some(l.strip_prefix("### ")?.split(' ').next()?.to_string())).collect();
        let documented: std::collections::BTreeSet<String> = sections.iter().cloned().collect();
        // Two branches may take the same number, and a merge joins them without a word.
        let twice: Vec<_> = documented.iter().filter(|c| sections.iter().filter(|s| s == c).count() > 1).collect();
        assert!(twice.is_empty(), "two meanings: {twice:?}");
        let missing: Vec<_> = used.difference(&documented).collect();
        let stale: Vec<_> = documented.difference(&used).collect();
        assert!(missing.is_empty() && stale.is_empty(), "undocumented: {missing:?}, stale: {stale:?}");
        for c in &used {
            assert!(code(c).is_some(), "{c}");
        }
    }
}
