//! Where in the sources of a firmware an address of its program is, for messages that name one.

use super::{Firmware, build_firmware, build_with_lines};
use crate::elf::Elf;
use nihilo_ir::{Design, FirmwareSpec, SimReport};
use nihilo_lang::Project;
use std::path::{Path, PathBuf};

/// Says behind each `at 0x..` in what a controller did wrong which function and line that is: `(in `main`,
/// fw/main.c:42)`. `whose` stands in front of the paths of `d` in the runs. The firmware is compiled a second
/// time for it, and only where there is something to say. What nobody can say is left out.
pub fn name_places(p: &Project, d: &Design, whose: &str, runs: &mut [SimReport]) {
    for spec in &d.firmware {
        let path = format!("{whose}{}", d.parts[spec.chip].path);
        let all = runs.iter_mut().flat_map(|r| &mut r.nodes).flat_map(|n| &mut n.log);
        let mut all = all.filter(|l| l.fault && l.part == path && address(&l.text).is_some()).peekable();
        if all.peek().is_none() {
            continue;
        }
        let Some(places) = Places::of(p, d, spec) else { continue };
        for l in all {
            if let Some(place) = address(&l.text).and_then(|(_, at)| places.name(at)) {
                let (end, _) = address(&l.text).unwrap_or_default();
                l.text.insert_str(end, &format!(" ({place})"));
            }
        }
    }
}

/// The last ` at 0x..` of a text: where it ends, and the number.
fn address(text: &str) -> Option<(usize, u32)> {
    let from = text.rfind(" at 0x")? + 6;
    let digits = text[from..].bytes().take_while(u8::is_ascii_hexdigit).count();
    Some((from + digits, u32::from_str_radix(&text[from..from + digits], 16).ok()?))
}

/// Functions and lines of a program that was compiled with `-gline-tables-only -gdwarf-4`.
#[doc(hidden)]
pub struct Places {
    /// From where to where, by address.
    functions: Vec<(u32, u32, String)>,
    lines: Vec<Line>,
}

impl Places {
    fn of(p: &Project, d: &Design, spec: &FirmwareSpec) -> Option<Places> {
        if spec.image().is_some() {
            return None;
        }
        let mut origins = Vec::new();
        let f = build_with_lines(p, d, spec, Some(&mut origins)).ok()?;
        // Only what is the same program can say anything of that which ran.
        let ran = build_firmware(p, d).ok()?;
        if !ran.iter().any(|r: &Firmware| r.chip == spec.chip && r.sha256 == f.sha256) {
            return None;
        }
        let bytes = std::fs::read(&f.elf).ok()?;
        Places::read(&bytes, &origins)
    }

    /// `origins`: directories to be left out of the names of files. None if the file is broken.
    pub fn read(bytes: &[u8], origins: &[PathBuf]) -> Option<Places> {
        let elf = Elf::parse(bytes).ok()?;
        let functions = elf.symbols.iter().filter(|s| s.function && s.defined && s.size > 0);
        let mut functions: Vec<_> = functions.map(|s| (s.address, s.address.saturating_add(s.size), s.name.clone())).collect();
        functions.sort();
        let table = elf.sections.iter().find(|s| s.name == ".debug_line");
        let table = table.and_then(|s| bytes.get(s.offset as usize..)?.get(..s.size as usize));
        let mut lines = table.and_then(|table| read_lines(table, origins)).unwrap_or_default();
        lines.sort_by_key(|l| (l.from, l.to));
        Some(Places { functions, lines })
    }

    pub fn name(&self, at: u32) -> Option<String> {
        let (.., function) = self.functions.iter().find(|(from, to, _)| (*from..*to).contains(&at))?;
        let line = self.lines.iter().find(|l| (l.from..l.to).contains(&at) && l.line > 0);
        Some(line.map_or(format!("in `{function}`"), |l| format!("in `{function}`, {}:{}", l.file, l.line)))
    }
}

/// Instructions that come from one line.
#[derive(Debug, PartialEq)]
struct Line {
    from: u32,
    to: u32,
    file: String,
    line: u32,
}

/// Bytes that are read one after the other. None behind their end.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (now, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(now)
    }
    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn half(&mut self) -> Option<u32> {
        self.take(2).map(|b| u32::from(u16::from_le_bytes([b[0], b[1]])))
    }
    fn word(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn text(&mut self) -> Option<String> {
        let text = self.take(self.0.iter().position(|b| *b == 0)?)?;
        self.byte()?;
        Some(String::from_utf8_lossy(text).into_owned())
    }
    /// Seven bits a byte, the lowest first.
    fn number(&mut self) -> Option<u64> {
        let (mut all, mut shift) = (0, 0);
        loop {
            let b = self.byte()?;
            all |= u64::from(b & 0x7f).checked_shl(shift).unwrap_or(0);
            shift += 7;
            if b & 0x80 == 0 {
                return Some(all);
            }
        }
    }
    /// The same with a sign.
    fn signed(&mut self) -> Option<i64> {
        let before = self.0;
        let all = self.number()?;
        let bits = 7 * (before.len() - self.0.len()) as u32;
        Some(if bits < 64 && all >> (bits - 1) & 1 == 1 { all as i64 - (1 << bits) } else { all as i64 })
    }
}

/// What a linker puts in place of the address of a function that it has left out.
const NOWHERE: u32 = u32::MAX;

/// The section `.debug_line` as clang writes it with `-gdwarf-4`: section 6.2 of the DWARF 4 standard.
fn read_lines(table: &[u8], origins: &[PathBuf]) -> Option<Vec<Line>> {
    let (mut table, mut all) = (Bytes(table), Vec::new());
    while !table.0.is_empty() {
        let size = table.word()?;
        let mut unit = Bytes(table.take(size as usize)?);
        if unit.half()? != 4 {
            return None;
        }
        let head = unit.word()?;
        let mut head = Bytes(unit.take(head as usize)?);
        let (shortest, _operations, _is_statement) = (u32::from(head.byte()?), head.byte()?, head.byte()?);
        let (base, range, first) = (head.byte()? as i8, head.byte()?, head.byte()?);
        let operands = head.take(usize::from(first.checked_sub(1)?))?;
        let mut directories = vec![String::new()];
        while let Some(name) = head.text().filter(|n| !n.is_empty()) {
            directories.push(name);
        }
        let mut files = vec![String::new()];
        while let Some(name) = head.text().filter(|n| !n.is_empty()) {
            let directory = directories.get(head.number()? as usize)?;
            head.number()?;
            head.number()?;
            files.push(own_name(&Path::new(directory).join(name), origins));
        }

        let (mut at, mut file, mut line, mut last) = (0u32, 1usize, 1i64, None::<(u32, usize, i64)>);
        // The line that was told last holds up to here.
        let mut upto = |at: u32, last: &mut Option<(u32, usize, i64)>, next| {
            if let Some((from, file, line)) = last.take().filter(|l| l.0 < at && at != NOWHERE) {
                let file = files.get(file).cloned().unwrap_or_default();
                all.push(Line { from, to: at, file, line: u32::try_from(line).unwrap_or(0) });
            }
            *last = next;
        };
        while let Some(code) = unit.byte() {
            match code {
                _ if code >= first => {
                    let special = code - first;
                    at = at.saturating_add(shortest * u32::from(special.checked_div(range)?));
                    line += i64::from(base) + i64::from(special % range);
                    upto(at, &mut last, Some((at, file, line)));
                }
                0 => {
                    let size = unit.number()? as usize;
                    let mut longer = Bytes(unit.take(size)?);
                    match longer.byte()? {
                        1 => {
                            upto(at, &mut last, None);
                            (at, file, line) = (0, 1, 1);
                        }
                        2 => at = longer.word()?,
                        _ => {}
                    }
                }
                1 => upto(at, &mut last, Some((at, file, line))),
                2 => at = at.saturating_add(shortest.saturating_mul(unit.number()? as u32)),
                3 => line += unit.signed()?,
                4 => file = unit.number()? as usize,
                8 => at = at.saturating_add(shortest * u32::from((255 - first).checked_div(range)?)),
                9 => at = at.saturating_add(unit.half()?),
                _ => {
                    for _ in 0..*operands.get(usize::from(code) - 1)? {
                        unit.number()?;
                    }
                }
            }
        }
    }
    // Those of functions that were left out begin at the end of all addresses.
    all.retain(|l| l.from < l.to);
    Some(all)
}

/// As the project calls a file, wherever the copy of it lies that was compiled.
fn own_name(file: &Path, origins: &[PathBuf]) -> String {
    // clang leaves out the directory in which it runs, which is the one above them.
    let own = origins.iter().find_map(|dir| file.strip_prefix(dir).ok().or_else(|| file.strip_prefix(dir.file_name()?).ok()));
    own.unwrap_or_else(|| file.file_name().map_or(file, Path::new)).display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_in_a_text() {
        assert_eq!(address("illegal instruction 0x0 at 0x00a2"), Some((33, 0xa2)));
        assert_eq!(address("access to 0x3, which is not aligned, at 0x10, twice"), Some((44, 0x10)));
        assert_eq!((address("there is nothing"), address("looks at 0xyz")), (None, None));
    }

    #[test]
    fn a_table_that_was_cut_off() {
        assert_eq!(read_lines(&[], &[]), Some(Vec::new()));
        for bytes in [&[1][..], &[4, 0, 0, 0, 4, 0], &[2, 0, 0, 0, 5, 0], &[8, 0, 0, 0, 4, 0, 255, 0, 0, 0, 0, 0]] {
            assert_eq!(read_lines(bytes, &[]), None, "{bytes:?}");
        }
    }
}
