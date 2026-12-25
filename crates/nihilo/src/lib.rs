//! The commands of `nihilo`. Terminal, `--json` and MCP all go through
//! [`Command::run`]: one set of arguments, one result.
#![deny(clippy::disallowed_methods)]

mod add;
mod assumed;
mod board_picture;
mod card;
mod check;
mod compare;
mod decompile;
mod deploy;
mod diff;
mod evolve;
mod explain;
mod fab;
mod faults;
mod firmware;
mod fit;
mod frame;
mod hits;
mod init;
mod jig_sheet;
mod known;
mod live;
pub mod mcp;
mod motion;
mod outside;
mod package;
mod parts;
mod picture;
mod pieces;
mod redteam;
mod replay;
mod report;
mod sim;
mod solids;
mod stages;
pub mod step;
pub mod view;
mod warmth;
mod weight;
mod whole;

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
                    $(stringify!($module) => Some(serde_json::from_value(args).map(Command::$name).map_err(|e| e.to_string())),)*
                    _ => None,
                }
            }

            pub fn run(&self, ctx: &mut Context) -> Outcome {
                nihilo_lab::kept::begins();
                let done = match self {
                    $(Command::$name(c) => c.run(ctx),)*
                };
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
    /// Compile the hardware source and hold it against the static laws; takes milliseconds
    check: Check, Effect::Build;
    /// Run the real firmware on the simulated circuit, scenario by scenario, and hold it to its promises
    sim: Sim, Effect::Build;
    /// Try the variants the `evolve` block allows and list those that no other beats
    evolve: Evolve, Effect::Build;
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
}

/// What a command changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    /// Generated files only: `build/` and `nihilo.lock`.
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

type Done = Result<Outcome, Diags>;

fn fail(d: Diag) -> Done {
    Err(Diags(vec![d]))
}
