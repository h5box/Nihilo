use clap::Parser;
use nihilo::{Command, Context};
use std::io::{ErrorKind, Write as _};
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
    command: Top,
}

#[derive(clap::Subcommand)]
enum Top {
    #[command(flatten)]
    Command(Command),
    /// Serve the commands to an agent: MCP over standard input and output
    Mcp,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let command = match cli.command {
        Top::Command(c) => c,
        Top::Mcp => {
            nihilo::mcp::serve(cli.dir);
            return ExitCode::SUCCESS;
        }
    };
    let mut progress = |what: &str| eprintln!("{what}");
    let outcome = command.run(&mut Context { dir: cli.dir, progress: &mut progress, cancel: Default::default() });
    let text = if cli.json { format!("{:#}\n", outcome.json(command.name())) } else { outcome.render() };
    let told = match std::io::stdout().write_all(text.as_bytes()) {
        // Whoever reads this may stop early, as `head` does.
        Err(e) if e.kind() != ErrorKind::BrokenPipe => {
            eprintln!("cannot write the answer: {e}");
            false
        }
        _ => true,
    };
    if outcome.ok() && told { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
