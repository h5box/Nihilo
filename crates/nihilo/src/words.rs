//! What a page says to people, in another language: a table has every sentence and every name of it in English and in that language.

use nihilo_ir::{Diag, Diags};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

/// `words.zh.csv`, whose language stands before the last dot.
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(try_from = "String")]
pub struct Table {
    file: String,
    lang: String,
}

impl std::str::FromStr for Table {
    type Err = String;

    fn from_str(file: &str) -> Result<Table, String> {
        let name = Path::new(file).file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let lang = name.strip_suffix(".csv").and_then(|n| n.rsplit_once('.')).map(|(_, lang)| lang);
        let is_lang =
            |l: &&str| l.len() >= 2 && l.starts_with(char::is_alphabetic) && l.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        let lang = lang.filter(is_lang).ok_or("name the file after its language: words.zh.csv, words.pt-BR.csv")?;
        Ok(Table { file: file.into(), lang: lang.into() })
    }
}

impl TryFrom<String> for Table {
    type Error = String;

    fn try_from(file: String) -> Result<Table, String> {
        file.parse()
    }
}

/// Of what has no translation so many are named.
const NAMED: usize = 8;

/// What is said, and in which words. It remembers what it was asked for.
pub struct Words {
    pub lang: String,
    /// The file, if this is no English.
    file: String,
    table: BTreeMap<String, String>,
    /// Each with where it was asked for first.
    asked: RefCell<Vec<(String, String)>>,
    at: RefCell<String>,
    /// Nobody has asked for this table, it only stands there.
    found: bool,
    /// Tables of which nobody has said which one it is to be.
    open: Vec<String>,
}

impl Words {
    pub fn english() -> Words {
        let (table, asked, at, open) = (BTreeMap::new(), RefCell::default(), RefCell::default(), Vec::new());
        Words { lang: "en".into(), file: String::new(), table, asked, at, found: false, open }
    }

    /// The table that somebody asks for, or else the only one that stands in this directory.
    pub fn beside(dir: &Path, asked: Option<&Table>) -> Result<Words, Diag> {
        if let Some(table) = asked {
            return Words::read(dir, table);
        }
        let names = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok());
        let mut all: Vec<Table> = names.filter(|n| n.starts_with("words.")).filter_map(|n| n.parse().ok()).collect();
        all.sort_by(|a, b| a.file.cmp(&b.file));
        match &all[..] {
            [] => Ok(Words::english()),
            [one] => Ok(Words { found: true, ..Words::read(dir, one)? }),
            _ => Ok(Words { open: all.into_iter().map(|t| t.file).collect(), ..Words::english() }),
        }
    }

    pub fn read(dir: &Path, from: &Table) -> Result<Words, Diag> {
        let bad = |what: String| {
            Diag::error("M020", what).help("the first line is `english,translation,first`, and every other has a sentence, what it is in the other language, and if you like where it stands; `nihilo solids` writes one to begin with, build/solids/words.csv")
        };
        let text =
            std::fs::read_to_string(dir.join(&from.file)).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", from.file)))?;
        let mut table = BTreeMap::new();
        for (line, fields) in
            rows(text.trim_start_matches('\u{feff}')).map_err(|line| bad(format!("{}:{line}: a quote is not closed", from.file)))?
        {
            let ([english, other] | [english, other, _]) = &fields[..] else {
                return Err(bad(format!("{}:{line} has {} fields", from.file, fields.len())));
            };
            if !other.trim().is_empty() {
                table.insert(english.clone(), other.trim().to_string());
            }
        }
        Ok(Words { lang: from.lang.clone(), file: from.file.clone(), table, ..Words::english() })
    }

    /// From here on it is asked for the step of this name.
    pub fn at(&self, place: &str) {
        *self.at.borrow_mut() = place.into();
    }

    /// What somebody has written with numbers in it, `Plug the cable of 110 mm in.`: the table has `{1}` in place of the first and so on, so a
    /// length may change without another translation.
    pub fn tell(&self, text: &str) -> String {
        let (key, numbers) = without_numbers(text);
        let names: Vec<String> = (1..=numbers.len()).map(|i| i.to_string()).collect();
        self.fill(&key, &names.iter().zip(&numbers).map(|(a, b)| (&**a, &**b)).collect::<Vec<_>>())
    }

    /// Whether the table has this text; asking for it here is not asking for a translation.
    pub fn knows(&self, english: &str) -> bool {
        self.table.contains_key(english)
    }

    /// This text as it stands, for a page.
    pub fn say(&self, english: &str) -> String {
        self.fill(english, &[])
    }

    /// `{n}` and the like are replaced.
    pub fn fill(&self, english: &str, with: &[(&str, &str)]) -> String {
        let mut asked = self.asked.borrow_mut();
        if english.is_empty() {
            return String::new();
        }
        if !asked.iter().any(|a| a.0 == english) {
            asked.push((english.into(), self.at.borrow().clone()));
        }
        let text = self.table.get(english).map_or(english, String::as_str);
        with.iter().fold(text.to_string(), |t, (name, value)| t.replace(&format!("{{{name}}}"), value))
    }

    /// All that was asked for, with what the table has for it.
    pub fn csv(&self) -> String {
        let quoted = |s: &str| if s.contains([',', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.into() };
        let mut out = "english,translation,first\n".to_string();
        for (a, at) in self.asked.borrow().iter() {
            let _ = writeln!(out, "{},{},{}", quoted(a), quoted(self.table.get(a).map_or("", String::as_str)), quoted(at));
        }
        out
    }

    /// What stays English, or loses a number or a name on its way.
    pub fn missing(&self) -> Diags {
        let mut out = Diags::default();
        let asked = self.asked.borrow();
        if !self.open.is_empty() {
            let text = format!("the names stay English, for there are several tables of words: {}", self.open.join(", "));
            out.push(Diag::note("M020", text).help("`--words` says which one it is to be"));
        }
        if self.file.is_empty() {
            return out;
        }
        let some = |list: &[&(String, String)]| {
            let one =
                |(s, at): &&(String, String)| if at.is_empty() { format!("\"{}\"", short(s)) } else { format!("\"{}\" ({at})", short(s)) };
            let told = list.iter().take(NAMED).map(one).collect::<Vec<_>>().join(", ");
            if list.len() > NAMED { format!("{told} and {} more", list.len() - NAMED) } else { told }
        };
        let none: Vec<&(String, String)> = asked.iter().filter(|a| !self.table.contains_key(&a.0)).collect();
        if !none.is_empty() {
            let text =
                format!("{} of the {} sentences and names have no translation in {}: {}", none.len(), asked.len(), self.file, some(&none));
            // Whoever asked for no translation is not warned of it.
            let of = if self.found { Diag::note } else { Diag::warning };
            out.push(of("M020", text).help("words.csv beside that page has all of them, with what is translated already"));
        }
        let loses = |a: &&(String, String)| self.table.get(&a.0).is_some_and(|t| holes(&a.0).iter().any(|h| !t.contains(h)));
        let lost: Vec<&(String, String)> = asked.iter().filter(loses).collect();
        if !lost.is_empty() {
            let text = format!("{} translations in {} leave out what stands in braces: {}", lost.len(), self.file, some(&lost));
            out.push(Diag::error("M020", text).help("numbers and names are put there: keep `{n}` and the like as they are"));
        }
        out
    }
}

/// Numbers that stand alone become `{1}`, `{2}`; those of `M2` and `XT30` are part of a name.
fn without_numbers(text: &str) -> (String, Vec<String>) {
    let (mut key, mut numbers) = (String::new(), Vec::new());
    let mut rest = text;
    while let Some(i) = rest.find(|c: char| c.is_ascii_digit()) {
        let alone = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && !"-_{".contains(c));
        let mut end = i + rest[i..].find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len() - i);
        if rest[end..].strip_prefix('.').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit())) {
            end += 1 + rest[end + 1..].find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len() - end - 1);
        }
        let before = rest[..i].chars().next_back().or(key.chars().next_back());
        key += &rest[..i];
        if alone(before) && alone(rest[end..].chars().next()) {
            numbers.push(rest[i..end].to_string());
            key += &format!("{{{}}}", numbers.len());
        } else {
            key += &rest[i..end];
        }
        rest = &rest[end..];
    }
    (key + rest, numbers)
}

fn short(s: &str) -> String {
    if s.chars().count() <= 60 { s.into() } else { s.chars().take(57).chain("...".chars()).collect() }
}

/// `{n}` and the like in a sentence.
fn holes(s: &str) -> Vec<String> {
    s.split('{').skip(1).filter_map(|p| Some(format!("{{{}}}", p.split_once('}')?.0))).collect()
}

/// Of a file after RFC 4180 but for its first line, each with the number of its line. The error is where a quote begins that never ends.
fn rows(text: &str) -> Result<Vec<(usize, Vec<String>)>, usize> {
    let (mut out, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
    let (mut line, mut began, mut quoted) = (1, 1, None);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        line += usize::from(c == '\n');
        match c {
            '"' if quoted.is_some() && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if quoted.is_some() => quoted = None,
            '"' if field.is_empty() => quoted = Some(line),
            _ if quoted.is_some() => field.push(c),
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                out.push((began, std::mem::take(&mut row)));
                began = line;
            }
            _ => field.push(c),
        }
    }
    if let Some(line) = quoted {
        return Err(line);
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        out.push((began, row));
    }
    out.retain(|(line, row)| *line > 1 && row.iter().any(|f| !f.is_empty()));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The only table beside a project is taken without a word; which of two somebody has to say.
    #[test]
    fn a_table_that_stands_there_is_taken() {
        let dir = std::env::temp_dir().join(format!("nihilo-words-beside-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let here = |asked: Option<&str>| Words::beside(&dir, asked.map(|f| f.parse().unwrap()).as_ref()).unwrap();
        assert_eq!((&*here(None).lang, here(None).missing().0.len()), ("en", 0));
        std::fs::write(dir.join("words.zh.csv"), "english,translation,first\nhub,主控板,\n").unwrap();
        let w = here(None);
        assert_eq!((&*w.lang, &*w.say("hub"), &*w.say("driver")), ("zh", "主控板", "driver"));
        assert_eq!(w.missing().0[0].severity, nihilo_ir::Severity::Note);
        std::fs::write(dir.join("words.de.csv"), "english,translation,first\nhub,Zentrale,\n").unwrap();
        let w = here(None);
        assert_eq!((&*w.say("hub"), w.missing().0.len()), ("hub", 1));
        assert!(w.missing().0[0].message.ends_with("words.de.csv, words.zh.csv"));
        let w = here(Some("words.de.csv"));
        assert_eq!((&*w.say("hub"), &*w.say("driver")), ("Zentrale", "driver"));
        assert_eq!(w.missing().0[0].severity, nihilo_ir::Severity::Warning);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_table_goes_out_and_comes_back() {
        let dir = std::env::temp_dir().join(format!("nihilo-words-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let table: Table = "words.zh.csv".parse().unwrap();
        let read = |text: &str| {
            std::fs::write(dir.join("words.zh.csv"), text).unwrap();
            Words::read(&dir, &table)
        };
        let ask =
            |w: &Words| [w.fill("Turn in {n} screws, \"{size}\".", &[("n", "4"), ("size", "M3")]), w.say("left leg"), w.say("Orange")];
        let english = Words::english();
        assert_eq!(ask(&english), ["Turn in 4 screws, \"M3\".", "left leg", "Orange"]);
        assert!(english.missing().0.is_empty());
        assert_eq!(english.csv(), "english,translation,first\n\"Turn in {n} screws, \"\"{size}\"\".\",,\nleft leg,,\nOrange,,\n");

        // As a spreadsheet writes it: with a mark in front and other ends of lines.
        let half = "\u{feff}english,translation\r\n\"Turn in {n} screws, \"\"{size}\"\".\",\"拧入 {n} 颗螺丝，“{size}”。\"\r\nleft leg,左腿\r\nOrange,\r\n";
        let w = read(half).unwrap();
        assert_eq!((ask(&w), &*w.lang), (["拧入 4 颗螺丝，“M3”。".into(), "左腿".into(), "Orange".into()], "zh"));
        let said = w.missing();
        assert!(said.0.len() == 1 && said.0[0].message.starts_with("1 of the 3 sentences and names have no translation"), "{said:#?}");
        assert!(!said.has_errors() && said.0[0].message.ends_with("\"Orange\""));
        assert_eq!(read(&w.csv()).unwrap().table, w.table);

        // Each with where it is said, and none is dropped in silence.
        w.at("link upper");
        (1..=9).for_each(|n| drop(w.say(&format!("Part {}", ["a", "b", "c", "d", "e", "f", "g", "h", "i"][n - 1]))));
        let text = &w.missing().0[0].message;
        assert!(text.contains("\"Orange\", \"Part a\" (link upper)") && text.ends_with("\"Part g\" (link upper) and 2 more"), "{text}");

        let w = read("english,translation\n\"Turn in {n} screws, \"\"{size}\"\".\",拧入螺丝\nleft leg,左腿\nOrange,橙\n").unwrap();
        ask(&w);
        let said = w.missing();
        assert!(said.0.len() == 1 && said.has_errors() && said.0[0].message.contains("leave out what stands in braces"), "{said:#?}");

        for (wrong, says) in [
            ("english,translation\nleft leg\n", ":2 has 1 fields"),
            ("english,translation\na,b\n\"left leg,x\n", ":3: a quote is not closed"),
        ] {
            let e = read(wrong).err().unwrap();
            assert!(e.code == "M020" && e.message.ends_with(says), "{e:?}");
        }
        let w = read("english,translation,first\nPlug {1} into servo {2} by the XT30 of M2.,伺服 {2} 接 {1}（XT30）,Leg 2\n").unwrap();
        w.at("Arm 1");
        assert_eq!(w.tell("Plug 0.25 into servo 14 by the XT30 of M2."), "伺服 14 接 0.25（XT30）");
        w.at("Arm 2");
        assert_eq!(w.tell("Plug 7 into servo 8 by the XT30 of M2."), "伺服 8 接 7（XT30）");
        assert!(w.missing().0.is_empty() && w.csv().ends_with("XT30 of M2.,伺服 {2} 接 {1}（XT30）,Arm 1\n"), "{}", w.csv());
        let same = "Keep 3. and 2-4, 5x and a7: 1";
        assert_eq!(Words::english().tell(same), same);
        assert_eq!(without_numbers(same).0, "Keep {1}. and 2-4, 5x and a7: {2}");

        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(Words::read(&dir, &table).err().unwrap().code, "T001");
        for wrong in ["words.csv", "words.zh", "words.中文.csv"] {
            assert!(wrong.parse::<Table>().is_err(), "{wrong}");
        }
        assert_eq!("a/words.pt-BR.csv".parse::<Table>().unwrap().lang, "pt-BR");
    }
}
