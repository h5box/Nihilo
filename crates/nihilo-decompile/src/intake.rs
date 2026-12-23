//! From whatever was given to the files this crate reads.

mod inflate;
mod zip;

use crate::text::decode;
use nihilo_ir::{Diag, Diags};
use zip::Fault;

/// A layer of the largest boards has some ten megabytes.
pub const MAX_FILE: usize = 64 << 20;
pub const MAX_TOTAL: usize = 256 << 20;
pub const MAX_FILES: usize = 1000;
/// Archives in archives.
const MAX_DEPTH: usize = 3;

/// What a file is, by its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Gerber,
    Drill,
    Table,
    /// KiCad's description of a set of Gerber files.
    Job,
    Elf,
    IntelHex,
    /// Bytes for a chip, known only by the name of the file.
    Binary,
}

pub struct File {
    /// With the archive it was in: `order.zip/board.GTL`.
    pub path: String,
    pub kind: Kind,
    /// Empty for ELF and binary files.
    pub text: String,
    pub data: Vec<u8>,
}

impl File {
    /// Last part of the path.
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or_default()
    }
}

#[derive(Default)]
struct Intake {
    files: Vec<File>,
    notes: Diags,
    unused: Vec<String>,
    total: usize,
    count: usize,
    /// One of the limits is reached, and that was said.
    full: bool,
}

/// Unpacks archives and tells what every file is. Files nothing is known about
/// are named in a note.
pub fn take(files: &[(String, Vec<u8>)]) -> (Vec<File>, Diags) {
    let mut intake = Intake::default();
    for (path, data) in files {
        intake.file(path, data, 0);
    }
    let Intake { files, mut notes, unused, .. } = intake;
    if !unused.is_empty() {
        let shown = unused.iter().take(12).map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
        let more = if unused.len() > 12 { format!(" and {} more", unused.len() - 12) } else { String::new() };
        notes.push(Diag::note("D003", format!("not used, because they are neither factory files nor firmware: {shown}{more}")));
    }
    (files, notes)
}

impl Intake {
    fn file(&mut self, path: &str, data: &[u8], depth: usize) {
        if self.count == MAX_FILES {
            self.stop(format!("there are more than {MAX_FILES} files; the others were not read"));
        }
        if self.full {
            return;
        }
        self.count += 1;
        if data.len() > MAX_FILE {
            return self.too_large(path, data.len());
        }
        if data.len() > self.left() {
            return self.stop_at(path);
        }
        self.total += data.len();
        // Programs leave files of their own beside those that count.
        if path.split('/').any(|p| p == "__MACOSX" || p == ".DS_Store" || p == "Thumbs.db") {
            return;
        }
        if data.starts_with(b"PK\x03\x04") || data.starts_with(b"PK\x05\x06") {
            return self.archive(path, data, depth);
        }
        for (magic, name) in [(&b"Rar!"[..], "RAR"), (b"7z\xbc\xaf", "7z"), (b"\x1f\x8b", "gzip"), (b"\xfd7zXZ", "xz"), (b"BZh", "bzip2")] {
            if data.starts_with(magic) {
                return self.refuse(path, &format!("is packed with {name}, which cannot be read here"));
            }
        }
        match recognise(path, data) {
            Some((kind, text)) => {
                let data = if text.is_empty() { data.to_vec() } else { Vec::new() };
                self.files.push(File { path: path.to_string(), kind, text, data });
            }
            None => self.unused.push(path.to_string()),
        }
    }

    /// Bytes that may still come.
    fn left(&self) -> usize {
        MAX_TOTAL.saturating_sub(self.total)
    }

    fn stop(&mut self, why: String) {
        if !self.full {
            self.notes.push(Diag::warning("D002", why).help("give only the files of one board"));
        }
        self.full = true;
    }

    fn stop_at(&mut self, path: &str) {
        self.stop(format!("`{path}` and what follows was not read: a board has less than {} MB of files", MAX_TOTAL >> 20));
    }

    fn too_large(&mut self, path: &str, size: usize) {
        self.refuse(path, &format!("has {} MB, too much for a file of a board", size >> 20));
    }

    fn refuse(&mut self, path: &str, why: &str) {
        self.notes
            .push(Diag::warning("D002", format!("`{path}` {why}")).help("unpack it, or leave it out if it does not belong to the board"));
    }

    fn archive(&mut self, path: &str, data: &[u8], depth: usize) {
        let entries = match zip::entries(data) {
            Ok(entries) => entries,
            Err(_) => return self.refuse(path, "is a damaged archive: its end is missing or makes no sense"),
        };
        // Excel's files are archives, too.
        if entries.iter().any(|e| e.name == "[Content_Types].xml") {
            return self.refuse(path, "is a file of an office program; save the table in it as CSV");
        }
        if depth == MAX_DEPTH {
            return self.refuse(path, "is an archive in an archive in an archive");
        }
        for e in entries {
            let path = format!("{path}/{}", e.name);
            let left = self.left();
            match e.unpack(left.min(MAX_FILE)) {
                Ok(data) => self.file(&path, &data, depth + 1),
                Err(Fault::TooLarge) if e.size <= MAX_FILE => self.stop_at(&path),
                Err(Fault::TooLarge) => self.too_large(&path, e.size),
                Err(Fault::Damaged) => self.refuse(&path, "is damaged"),
                Err(Fault::Encrypted) => self.refuse(&path, "is locked with a password"),
                Err(Fault::Method(m)) => self.refuse(&path, &format!("is packed in a way that cannot be read here (method {m})")),
            }
            if self.full {
                return;
            }
        }
    }
}

/// Content decides, the name only where bytes say nothing about themselves.
fn recognise(path: &str, data: &[u8]) -> Option<(Kind, String)> {
    if data.starts_with(b"\x7fELF") {
        return Some((Kind::Elf, String::new()));
    }
    let Some(text) = decode(data) else {
        let extension = path.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
        return ["bin", "fw", "img", "rom"].contains(&extension.as_str()).then_some((Kind::Binary, String::new()));
    };
    let kind = if is_intel_hex(&text) {
        Kind::IntelHex
    } else if is_gerber(&text) {
        Kind::Gerber
    } else if is_drill(&text) {
        Kind::Drill
    } else if text.contains("\"GeneralSpecs\"") && text.contains("\"FilesAttributes\"") {
        Kind::Job
    } else if crate::tables::is_table(&text) {
        Kind::Table
    } else {
        return None;
    };
    Some((kind, text))
}

/// The beginning of a text; enough to tell what it is.
fn head(text: &str) -> &str {
    let end = (0..=text.len().min(1 << 17)).rev().find(|&i| text.is_char_boundary(i));
    &text[..end.unwrap_or(0)]
}

fn is_intel_hex(text: &str) -> bool {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty()).take(4).peekable();
    lines.peek().is_some() && lines.all(|l| l.len() >= 11 && l.starts_with(':') && l[1..].bytes().all(|b| b.is_ascii_hexdigit()))
}

fn is_gerber(text: &str) -> bool {
    let head = head(text);
    let command = |at: usize| {
        let rest = head[at + 1..].trim_start();
        ["FS", "MO", "AD", "AM", "LP", "TF", "TA", "IP", "SR"].iter().any(|c| rest.starts_with(c))
    };
    if head.match_indices('%').any(|(at, _)| command(at)) {
        return true;
    }
    // Files from before 1998 have no `%`: numbers of apertures without sizes.
    let operations = ["D01*", "D02*", "D03*", "D1*", "D2*", "D3*"];
    operations.iter().map(|o| head.matches(o).count()).sum::<usize>() > 2
}

fn is_drill(text: &str) -> bool {
    let (mut tools, mut places) = (false, false);
    let lines = head(text).lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(';'));
    for (i, l) in lines.take(20_000).enumerate() {
        if l == "M48" || i > 0 && (l == "M95" || l.starts_with("METRIC") || l.starts_with("INCH")) {
            return true;
        }
        let number = |s: &str| s.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c));
        tools |= l.strip_prefix('T').is_some_and(number);
        // Parts may be called T1 and X1.
        places |= l.strip_prefix(['X', 'Y']).is_some_and(number) && l.chars().all(|c| c.is_ascii_digit() || "XYGAIJRMN+-.".contains(c));
        if tools && places {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kind(name: &str, content: &str) -> Option<Kind> {
        recognise(name, content.as_bytes()).map(|(k, _)| k)
    }

    #[test]
    fn content_tells_the_kind() {
        assert_eq!(kind("a.txt", "%FSLAX46Y46*%\n%MOMM*%\nM02*\n"), Some(Kind::Gerber));
        assert_eq!(kind("a.csv", "G04 Layer: Top*\r\n%\r\nMOIN*%\r\n"), Some(Kind::Gerber));
        assert_eq!(kind("a.gbr", "D10*X1Y1D02*X2Y2D01*X3Y3D01*M02*"), Some(Kind::Gerber));
        assert_eq!(kind("a.gbr", "M48\nMETRIC\nT1C0.3\n%\nT1\nX1Y1\nM30\n"), Some(Kind::Drill));
        assert_eq!(kind("a.txt", "%\nT01\nX0010Y0020\nM30\n"), Some(Kind::Drill));
        let parts = "Designator Footprint Mid X Mid Y Layer Rotation\nT1 SOT-23 10mm 20mm T 0\nX1 CON-5 30mm 20mm T 90\n";
        assert_eq!(kind("a.txt", parts), Some(Kind::Table));
        assert_eq!(kind("a.hex", ":100000000C9434000C943E000C943E000C943E0082\n:00000001FF\n"), Some(Kind::IntelHex));
        assert_eq!(kind("a.bin", "\u{0}\u{1}\u{2}\u{3}\u{0}\u{0}\u{0}\u{0}"), Some(Kind::Binary));
        assert_eq!(kind("a.pdf", "%PDF-1.4\nsome text"), None);
        assert_eq!(kind("a.dat", "\u{0}\u{1}\u{2}\u{3}\u{0}\u{0}\u{0}\u{0}"), None);
        assert_eq!(kind("report.txt", "Drill report\nT1  0.30mm  0.012\"  (12 holes)\n"), None);
        assert_eq!(kind("readme.txt", "Please make 5 of these, green, 1.6 mm.\n"), None);
        assert_eq!(kind("empty", ""), None);
    }
}
