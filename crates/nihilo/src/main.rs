use clap::error::{ContextKind, ContextValue, ErrorKind as Misread};
use clap::{CommandFactory, FromArgMatches};
use nihilo::{Cli, Context, Outcome, Top};
use std::io::{ErrorKind, IsTerminal as _, Write as _};
use std::process::ExitCode;
use std::time::Duration;

/// Where nobody watches, how far a piece of work is stands there once in so long: an agent pays for each line, and who waits for a sign of life has one.
const STEPS: Duration = Duration::from_secs(10);

/// Commands of earlier versions, and what does their work now.
const GONE: [(&str, &str); 2] = [
    ("demo", "`nihilo view --page` writes that page now, and `nihilo dev` serves it while the source changes"),
    ("watch", "`nihilo view --page` writes a page with the machine in motion, and `nihilo sim` plays its scenarios and judges them"),
];

/// Adds what helps with a call that cannot be read, where clap knows nothing or guesses wrong.
fn advise(e: &mut clap::Error) {
    let gone = match e.get(ContextKind::InvalidSubcommand) {
        Some(ContextValue::String(name)) => GONE.iter().find(|(old, _)| old == name),
        _ => None,
    };
    if gone.is_some() {
        e.remove(ContextKind::SuggestedSubcommand);
    }
    let advice = match e.kind() {
        Misread::InvalidSubcommand if gone.is_some() => gone.map(|(_, now)| now.to_string()),
        Misread::InvalidSubcommand if e.get(ContextKind::SuggestedSubcommand).is_none() => {
            Some("`nihilo --help` lists the commands, and `nihilo explain workflow` tells in which order they lead to a device".into())
        }
        Misread::UnknownArgument => bare(e),
        _ => None,
    };
    if let Some(advice) = advice {
        e.insert(ContextKind::Suggested, ContextValue::StyledStrs(vec![advice.into()]));
    }
}

/// `sim --scenario boot` for `sim boot`: what is named like an option stands there without its name.
fn bare(e: &mut clap::Error) -> Option<String> {
    let Some(ContextValue::String(wrong)) = e.get(ContextKind::InvalidArg) else { return None };
    let wrong = wrong.split('=').next()?.to_string();
    let one = |name: &str| name.trim_end_matches('s').to_string();
    let mut all = Cli::command();
    all.build();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let name = args.iter().find(|a| all.find_subcommand(a).is_some())?;
    let command = all.find_subcommand_mut(name)?;
    let meant = command.get_positionals().map(|p| one(p.get_id().as_str())).find(|p| *p == one(wrong.trim_start_matches('-')))?;
    // What was written after it.
    let at = args.iter().position(|a| a.split('=').next() == Some(&wrong))?;
    let value = args[at].split_once('=').map(|(_, value)| value).or(args.get(at + 1).map(String::as_str));
    let value = value.filter(|v| !v.starts_with('-')).map_or(meant.to_uppercase(), String::from);
    e.remove(ContextKind::SuggestedArg);
    e.insert(ContextKind::Usage, ContextValue::StyledStr(command.render_usage()));
    Some(format!("it stands without `{wrong}`: `nihilo {name} {value}`"))
}

/// Whoever asked for JSON gets it for a command that cannot be read, too.
fn misread(mut e: clap::Error) -> ExitCode {
    advise(&mut e);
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
    let cli = match nihilo::command_line().try_get_matches().and_then(|found| Cli::from_arg_matches(&found)) {
        Ok(cli) => cli,
        Err(e) => return misread(e),
    };
    let command = match cli.command {
        Top::Command(c) => c,
        Top::Mcp => {
            nihilo::mcp::serve(cli.dir);
            return ExitCode::SUCCESS;
        }
        Top::Dev(d) => {
            let done = d.serve(cli.dir, cli.json, &mut say);
            return match done {
                Ok(true) => ExitCode::SUCCESS,
                Ok(false) => ExitCode::FAILURE,
                Err(diags) => {
                    say(&diags.render(&Default::default()));
                    ExitCode::FAILURE
                }
            };
        }
        Top::Step(s) => {
            let mut progress = say;
            let ctx = &mut Context { dir: cli.dir, progress: &mut progress, cancel: Default::default() };
            let served = s.serve(ctx, std::io::stdin().lock(), std::io::stdout().lock());
            return if served { ExitCode::SUCCESS } else { ExitCode::FAILURE };
        }
    };
    if !std::io::stderr().is_terminal() {
        nihilo_lab::steps_every(STEPS);
    }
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
