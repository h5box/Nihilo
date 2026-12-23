//! The commands of `nihilo`. Terminal, `--json` and MCP all go through
//! [`Command::run`]: one set of arguments, one result.

mod add;
mod card;
mod check;
mod explain;
mod init;

use nihilo_ir::{Diag, Diags, Summary};
use nihilo_lang::Project;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, clap::Subcommand)]
pub enum Command {
    /// Start a project: a small device that already works, and instructions for the agent that will change it
    Init(init::Init),
    /// Bring a physical package into the device and wire what follows from its electrical types
    Add(add::Add),
    /// Compile the hardware source and hold it against the static laws; takes milliseconds
    Check(check::Check),
    /// Look up a diagnostic code, a package, or a topic such as `language`
    Explain(explain::Explain),
}

/// Where a command works and whom it tells how far it is.
pub struct Context<'a> {
    /// Any directory of the project.
    pub dir: PathBuf,
    pub progress: &'a mut dyn FnMut(&str),
}

/// What a command found out.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// Set by commands that can fail without a diagnostic.
    pub failed: bool,
    pub diags: Diags,
    /// Source text the diagnostics point into.
    pub sources: BTreeMap<String, String>,
    /// For people.
    pub text: String,
    /// For programs.
    pub result: Value,
}

impl Command {
    pub fn name(&self) -> &'static str {
        match self {
            Command::Init(_) => "init",
            Command::Add(_) => "add",
            Command::Check(_) => "check",
            Command::Explain(_) => "explain",
        }
    }

    pub fn run(&self, ctx: &mut Context) -> Outcome {
        let done = match self {
            Command::Init(c) => c.run(ctx),
            Command::Add(c) => c.run(ctx),
            Command::Check(c) => c.run(ctx),
            Command::Explain(c) => c.run(ctx),
        };
        done.unwrap_or_else(|diags| Outcome { diags, ..Outcome::default() })
    }
}

impl Outcome {
    pub fn ok(&self) -> bool {
        !self.failed && !self.diags.has_errors()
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
    fn project(&self) -> Result<Project, Diags> {
        Project::load(&self.dir)
    }
}

impl From<Diag> for Outcome {
    fn from(d: Diag) -> Self {
        Outcome { diags: Diags(vec![d]), ..Outcome::default() }
    }
}

type Done = Result<Outcome, Diags>;

fn fail(d: Diag) -> Done {
    Err(Diags(vec![d]))
}
