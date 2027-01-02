//! The commands of `nihilo`. Terminal, `--json` and MCP all go through
//! [`Command::run`]: one set of arguments, one result.
#![deny(clippy::disallowed_methods)]

mod add;
mod answers;
mod apart;
mod arranged;
mod assumed;
mod bare;
mod bed_picture;
mod beds;
mod between;
mod board_picture;
mod bones;
mod brush;
mod bundle;
mod cables;
mod card;
mod check;
mod compare;
mod decompile;
mod deploy;
pub mod dev;
mod diff;
mod dressed;
mod evolve;
mod explain;
mod exposed;
mod fab;
mod faults;
mod film;
mod firmware;
mod fit;
mod frame;
mod hits;
mod import;
mod init;
mod jig_sheet;
mod known;
mod labels;
mod live;
/// Sums over the text of the crates that work something out, see `build.rs`.
mod made_by {
    include!(concat!(env!("OUT_DIR"), "/made_by.rs"));
}
pub mod mcp;
mod motion;
mod openings;
mod outside;
mod package;
mod page;
mod parts;
mod picture;
mod pieces;
mod play;
mod prints;
mod quick;
mod record;
mod redteam;
mod replay;
mod report;
mod scene;
mod sees;
pub mod setup;
mod sight;
mod sim;
pub mod small;
mod solids;
mod stages;
pub mod step;
mod step_picture;
mod steps;
mod things;
mod update;
mod verdict;
pub mod view;
mod warmth;
mod watch;
mod weighed;
mod weight;
mod whole;
mod wiring;
pub mod words;

use nihilo_ir::{Diag, Diags, Summary};
use nihilo_lab::Watch;
use nihilo_lang::Project;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// One list of commands makes the command line, the MCP tools and their
/// argument schemas. The doc comment is what `--help` and agents read.
macro_rules! commands {
    ($($(#[doc = $doc:literal])* $module:ident: $name:ident, $effect:expr;)*) => {
        #[derive(Clone, Debug, clap::Subcommand)]
        pub enum Command {
            $($(#[doc = $doc])* $name($module::$name),)*
        }

        impl Command {
            /// Name, effect and argument schema of every command.
            pub fn all() -> Vec<(&'static str, Effect, schemars::Schema)> {
                vec![$((stringify!($module), $effect, schemars::schema_for!($module::$name)),)*]
            }

            pub fn name(&self) -> &'static str {
                match self {
                    $(Command::$name(_) => stringify!($module),)*
                }
            }

            /// The command `name` with arguments as a JSON object. `None` if
            /// there is no such command.
            pub fn parse(name: &str, args: Value) -> Option<Result<Command, String>> {
                match name {
                    $(stringify!($module) => {
                        let read = serde_json::from_value(args.clone()).map(Command::$name).map_err(|e| e.to_string());
                        Some(read.and_then(|c| allowed(name, &args).map(|()| c)))
                    })*
                    _ => None,
                }
            }

            pub fn run(&self, ctx: &mut Context) -> Outcome {
                nihilo_lab::kept::begins();
                nihilo_lab::times::begins();
                nihilo_native::session::keep_answers();
                nihilo_native::session::give_up_with(Some(ctx.cancel.clone()));
                let done = match self {
                    $(Command::$name(c) => c.run(ctx),)*
                };
                nihilo_lab::times::told().iter().for_each(|text| (ctx.progress)(text.trim_end()));
                done.unwrap_or_else(|diags| Outcome { refused: true, diags, ..Outcome::default() })
            }
        }
    };
}

commands! {
    /// Start a project: a small device that already works, and instructions for the agent that will change it
    init: Init, Effect::Source;
    /// Bring a physical package into the device and wire what follows from its electrical types
    add: Add, Effect::Source;
    /// Begin a package of your own from a symbol and a footprint of KiCad and a `.model` of SPICE, and say what is missing
    import: Import, Effect::Source;
    /// Compile the hardware source and hold it against the static laws; takes milliseconds
    check: Check, Effect::Build;
    /// Run the real firmware on the simulated circuit, scenario by scenario, and hold it to its promises
    sim: Sim, Effect::Build;
    /// Try the variants the `evolve` block allows and list those that no other beats
    evolve: Evolve, Effect::Build;
    /// Make the small form of the device, play every scenario with it and in full, and say how fast it is and where the two differ
    small: Small, Effect::Build;
    /// Attack the simulated device: supply, sparks, heat, cut power, disturbed buses
    redteam: Redteam, Effect::Build;
    /// Name what can break in the device, every part by itself, in the words that `exclude` takes
    faults: Faults, Effect::None;
    /// Compile the firmware alone, write it to build/firmware and say which command writes it into the chip, for a board that is there already
    firmware: Firmware, Effect::Build;
    /// Lay out the board, build enclosure and test jig, verify everything and write the package for the factory to build/fab
    fab: Fab, Effect::Build;
    /// Make sure the package is what was verified and prepare the order; ordering itself is left to a person
    deploy: Deploy, Effect::None;
    /// Write build/view.html, one page that shows people the device in 3D, its promises, its cost and what nobody has verified
    view: View, Effect::Build;
    /// Make the brackets, links and housings of the source and write them to build/solids as STEP and STL
    solids: Solids, Effect::Build;
    /// Tell what the joints of a machine have to hold and write its bodies to build/motion as MJCF and URDF
    motion: Motion, Effect::Build;
    /// Turn the factory files of an existing board into a project
    decompile: Decompile, Effect::Source;
    /// Find what the joints of a robot are like, stiffness, friction, rotor, delay, from a record of its commands and angles
    fit: Fit, Effect::Source;
    /// Play what the black box of a real device has recorded to the simulated one, and say when the two part and why
    replay: Replay, Effect::Source;
    /// Hold the simulated device against a real one: a file with what that wrote to its terminal, line by line beside what the simulated one writes
    compare: Compare, Effect::Build;
    /// Tell what changed between two states of a project in the words of the device: promises, price, size, parts, connections, firmware
    diff: Diff, Effect::Build;
    /// Take the packages that came with a new program into nihilo.lock, and say which are different
    update: Update, Effect::Source;
    /// Look up a diagnostic code, a package, or a topic such as `language`
    explain: Explain, Effect::None;
    /// Find parts by what they are and what they stand: `nihilo parts "transistor volts>=60V amps>=20A"`
    parts: Parts, Effect::None;
}

/// Compiles hardware: one source, simulated as a native program and built as a real device
#[derive(clap::Parser)]
#[command(name = "nihilo", version, propagate_version = true)]
pub struct Cli {
    /// Project directory; the current one, or the nearest one above it with a nihilo.toml
    #[arg(long, short = 'C', global = true, value_name = "DIR", default_value = ".")]
    pub dir: PathBuf,
    /// Print one JSON object instead of text
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub command: Top,
}

#[derive(clap::Subcommand)]
pub enum Top {
    #[command(flatten)]
    Command(Command),
    /// Serve the commands to an agent: MCP over standard input and output
    Mcp,
    /// Let a program move the simulation on step by step: requests and answers as lines of JSON over standard input and output
    Step(step::Step),
    /// Work on a device while it runs: whatever is saved is checked, built and running again at once, and pages, brains and
    /// other programs look on and join in over one address
    Dev(dev::Dev),
}

/// What everybody needs, in the order in which it is needed. These stay as they are from the first preview on.
pub const DAILY: [&str; 10] = ["init", "add", "update", "dev", "check", "sim", "view", "fab", "deploy", "explain"];

/// The command line with a help that begins with what everybody needs.
pub fn command_line() -> clap::Command {
    let cli = <Cli as clap::CommandFactory>::command();
    let wide = cli.get_subcommands().map(|c| c.get_name().len()).max().unwrap_or(0);
    let line = |c: &clap::Command| format!("  {:wide$}  {}\n", c.get_name(), c.get_about().map(ToString::to_string).unwrap_or_default());
    let daily: String = DAILY.iter().filter_map(|name| cli.find_subcommand(name)).map(line).collect();
    let more: String = cli.get_subcommands().filter(|c| !DAILY.contains(&c.get_name())).map(line).collect();
    let help = format!(
        "{{about}}\n\n{{usage-heading}} {{usage}}\n\nEvery day:\n{daily}\nMore, and these may still change:\n{more}\nOptions:\n{{options}}"
    );
    cli.help_template(help)
}

/// Holds arguments that came as a JSON object against the rules of the command line: smallest and largest values, what
/// excludes and what needs each other. They stand there once, so each is written as it would be typed.
fn allowed(name: &str, args: &Value) -> Result<(), String> {
    let cli = <Command as clap::Subcommand>::augment_subcommands(clap::Command::new("nihilo"));
    let command = cli.find_subcommand(name).ok_or("no such command")?;
    let (mut typed, mut last) = (vec![name.to_string()], vec!["--".to_string()]);
    for arg in command.get_arguments() {
        let values = match args.get(arg.get_id().as_str()) {
            None | Some(Value::Null | Value::Bool(false)) => continue,
            Some(Value::Bool(true)) => {
                typed.extend(arg.get_long().map(|long| format!("--{long}")));
                continue;
            }
            Some(Value::Array(all)) => all.as_slice(),
            Some(one) => std::slice::from_ref(one),
        };
        let choice = !arg.get_possible_values().is_empty();
        for v in values {
            let v = v.as_str().map_or_else(|| v.to_string(), |s| if choice { s.replace('_', "-") } else { s.to_string() });
            match arg.get_long() {
                Some(long) => typed.push(format!("--{long}={v}")),
                None => last.push(v),
            }
        }
    }
    match command.clone().try_get_matches_from(typed.into_iter().chain(last)) {
        Ok(_) => Ok(()),
        Err(e) => {
            let text = e.render().to_string();
            Err(text.split("\n\n").next().unwrap_or(&text).trim().trim_start_matches("error: ").to_string())
        }
    }
}

/// What a command changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    /// Generated files only: `build/`, `nihilo.lock`, `nihilo.board` and `nihilo.copper`.
    Build,
    /// Files people write.
    Source,
}

/// Where a command works, and its line to whoever started it.
pub struct Context<'a> {
    /// Any directory of the project.
    pub dir: PathBuf,
    /// Told now and then what is going on.
    pub progress: &'a mut dyn FnMut(&str),
    /// Set when nobody waits for the result any more.
    pub cancel: Arc<AtomicBool>,
}

/// A path in an answer that programs read: the same on all systems, and Windows opens it like this as well.
fn answered(path: &Path) -> String {
    let text = path.display().to_string();
    // Elsewhere a file may have a backslash in its name.
    if cfg!(windows) { text.replace('\\', "/") } else { text }
}

/// What a command found out.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// The command could not do its job; the diagnostics say why. A device with
    /// errors is not a refusal: finding them is the job.
    pub refused: bool,
    /// The device failed in a way the diagnostics do not show.
    pub failed: bool,
    pub diags: Diags,
    /// Source text the diagnostics point into.
    pub sources: BTreeMap<String, String>,
    /// For people.
    pub text: String,
    /// For programs.
    pub result: Value,
    /// PNG files worth looking at, by name. An agent gets them with the answer.
    pub images: Vec<(String, Vec<u8>)>,
}

impl Outcome {
    pub fn ok(&self) -> bool {
        !self.refused && !self.failed && !self.diags.has_errors()
    }

    /// Diagnostics with source lines, then the text.
    pub fn render(&self) -> String {
        let mut out = self.diags.render(&self.sources);
        if !out.is_empty() && !self.text.is_empty() {
            out.push('\n');
        }
        out.push_str(&self.text);
        out
    }

    pub fn json(&self, command: &str) -> Value {
        json!({
            "command": command,
            "ok": self.ok(),
            "summary": Summary::of(&self.diags),
            "diagnostics": self.diags.0,
            "result": self.result,
        })
    }
}

impl Context<'_> {
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    fn project(&self) -> Result<Project, Diags> {
        Project::load(&self.dir)
    }
    fn watch(&mut self) -> Watch<'_> {
        Watch { progress: self.progress, cancel: &self.cancel }
    }
}

/// Puts the files of a new project below `root`, all of them or none: if one cannot be written, the others go again,
/// with the directories that were made for them.
fn settle(root: &Path, files: &[(String, Vec<u8>)]) -> Result<(), Diag> {
    fn make(dir: &Path, made: &mut Vec<PathBuf>) -> std::io::Result<()> {
        if dir.as_os_str().is_empty() || dir.is_dir() {
            return Ok(());
        }
        dir.parent().map_or(Ok(()), |above| make(above, made))?;
        std::fs::create_dir(dir)?;
        made.push(dir.to_path_buf());
        Ok(())
    }
    let (mut dirs, mut written) = (Vec::new(), Vec::new());
    for (name, bytes) in files {
        let path = root.join(name);
        let done = path.parent().map_or(Ok(()), |dir| make(dir, &mut dirs)).and_then(|()| nihilo_lang::replace_file(&path, bytes));
        if let Err(e) = done {
            written.iter().for_each(|file| _ = std::fs::remove_file(file));
            // Not one into which somebody else has put something.
            dirs.iter().rev().for_each(|dir| _ = std::fs::remove_dir(dir));
            return Err(Diag::error("T001", format!("cannot write {}: {e}", path.display())));
        }
        written.push(path);
    }
    Ok(())
}

type Done = Result<Outcome, Diags>;

fn fail(d: Diag) -> Done {
    Err(Diags(vec![d]))
}
