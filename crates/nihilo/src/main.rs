use clap::Parser;
use nihilo::{Command, Context};
use std::io::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;

/// Compiles hardware: one source, simulated as a native program and built as a real device
#[derive(Parser)]
#[command(name = "nihilo", version, propagate_version = true)]
struct Cli {
    /// Project directory; the current one, or the nearest one above it with a nihilo.toml
    #[arg(long, short = 'C', global = true, value_name = "DIR", default_value = ".")]
    dir: PathBuf,
    /// Print one JSON object instead of text
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Command,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let mut progress = |what: &str| eprintln!("{what}");
    let outcome = cli.command.run(&mut Context { dir: cli.dir, progress: &mut progress });
    let text = if cli.json {
        format!("{:#}\n", outcome.json(cli.command.name()))
    } else {
        outcome.render()
    };
    // Whoever reads this may stop early, as `head` does.
    let _ = std::io::stdout().write_all(text.as_bytes());
    if outcome.ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
