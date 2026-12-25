use clap::Parser;
use nihilo::{Command, Context, Outcome};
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
    /// Let a program move the simulation on step by step: requests and answers as lines of JSON over standard input and output
    Step(nihilo::step::Step),
}

/// Whoever asked for JSON gets it for a command that cannot be read, too.
fn misread(e: &clap::Error) -> ExitCode {
    let as_json = std::env::args_os().skip(1).take_while(|a| a != "--").any(|a| a == "--json");
    if !as_json || !e.use_stderr() {
        e.exit();
    }
    let text = e.render().to_string();
    let (message, more) = text.split_once("\n\n").unwrap_or((&text, ""));
    let message = message.trim().strip_prefix("error: ").unwrap_or(message.trim());
    let help = match more.trim() {
        "" => "`nihilo --help` lists the commands",
        more => more,
    };
    let diags = nihilo_ir::Diags(vec![nihilo_ir::Diag::error("E004", message).help(help)]);
    let outcome = Outcome { diags, ..Outcome::default() };
    let told = writeln!(std::io::stdout(), "{:#}", outcome.json(""));
    // The code that clap gives, which tells a wrong call from a device with errors.
    if told.is_ok() { ExitCode::from(2) } else { ExitCode::FAILURE }
}

/// To whoever watches. If that cannot be written, as at the end of a full disk, the work goes on.
fn say(what: &str) {
    let _ = writeln!(std::io::stderr(), "{what}");
}

fn main() -> ExitCode {
    // A file that grows beyond `ulimit -f` would end the program without a word. With somebody who hears the signal the write
    // fails instead, like on a full disk, and is told like that.
    #[cfg(unix)]
    if let Err(e) = signal_hook::flag::register(signal_hook::consts::SIGXFSZ, std::sync::Arc::default()) {
        say(&format!("a limit for the size of files would end this program without a word: {e}"));
    }
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => return misread(&e),
    };
    let command = match cli.command {
        Top::Command(c) => c,
        Top::Mcp => {
            nihilo::mcp::serve(cli.dir);
            return ExitCode::SUCCESS;
        }
        Top::Step(s) => {
            let mut progress = say;
            let ctx = &mut Context { dir: cli.dir, progress: &mut progress, cancel: Default::default() };
            let served = s.serve(ctx, std::io::stdin().lock(), std::io::stdout().lock());
            return if served { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        }
    };
    let mut progress = say;
    let outcome = command.run(&mut Context { dir: cli.dir, progress: &mut progress, cancel: Default::default() });
    let text = if cli.json { format!("{:#}\n", outcome.json(command.name())) } else { outcome.render() };
    let told = match std::io::stdout().write_all(text.as_bytes()) {
        // Whoever reads this may stop early, as `head` does.
        Err(e) if e.kind() != ErrorKind::BrokenPipe => {
            say(&format!("cannot write the answer: {e}"));
            false
        }
        _ => true,
    };
    if outcome.ok() && told { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
