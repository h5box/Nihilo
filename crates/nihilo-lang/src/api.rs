//! What a source, a package and a program in C are written against: one number for the language, `hal.h` and
//! `nh_model.h`, where it is `NIHILO_API`. It rises when something that somebody has written would mean another thing
//! or nothing at all.
//!
//! Something newer may hold what this program cannot even read. So its number is looked for before the rest is.

use crate::project::MANIFEST_FILE;
use nihilo_ir::{Diag, Span};

/// The number of this program.
pub const API: u32 = 1;

fn later(what: &str, number: u32) -> Diag {
    let text = format!("{what} is written for Nihilo {number}, and this program knows {API}");
    Diag::error("E006", text).help("take a newer program from where this one is from: `nihilo explain E006`")
}

/// `nihilo = 1` above the tables of `nihilo.toml`. What is no TOML is told by whoever reads all of it.
pub(crate) fn manifest_fits(text: &str) -> Result<(), Diag> {
    let Ok(all) = text.parse::<toml::Table>() else { return Ok(()) };
    let Some(said) = all.get("nihilo") else {
        let place = ["device", "machine"].into_iter().find(|t| all.get(*t).is_some_and(|t| t.get("nihilo").is_some()));
        return place.map_or(Ok(()), |table| {
            let text = format!("{MANIFEST_FILE}: `nihilo` stands in `[{table}]`");
            Err(Diag::error("E002", text).help(format!("write `nihilo = {API}` above `[{table}]`")))
        });
    };
    match said.as_integer().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0) {
        Some(n) if n > API => Err(later(MANIFEST_FILE, n)),
        Some(_) => Ok(()),
        None => {
            let help = format!("`nihilo = {API}` says for which Nihilo the project is written; without this line it is 1");
            Err(Diag::error("E002", format!("{MANIFEST_FILE}: `nihilo` is a whole number, and no `{said}`")).help(help))
        }
    }
}

/// `needs nihilo 1` of a package, if it asks for more than there is here. Only what stands before the first block is
/// looked at; where it is not as it should be the parser tells.
pub(crate) fn package_is_later(path: &str, file: &str, text: &str) -> Option<Diag> {
    let head = text.split('{').next().unwrap_or_default();
    head.lines().enumerate().find_map(|(line, text)| {
        let mut from = 0;
        text.split("//").next().unwrap_or_default().split(';').find_map(|statement| {
            let begins = from + statement.len() - statement.trim_start().len();
            from += statement.len() + 1;
            let number = statement.trim().strip_prefix("needs")?.trim_start().strip_prefix("nihilo")?.trim().parse().ok()?;
            let (line, col) = (line as u32 + 1, text[..begins].chars().count() as u32 + 1);
            let end_col = col + statement.trim().chars().count() as u32;
            let at = Span { file: file.into(), line, col, end_line: line, end_col };
            (number > API).then(|| later(&format!("the package {path}"), number).at(&at))
        })
    })
}
