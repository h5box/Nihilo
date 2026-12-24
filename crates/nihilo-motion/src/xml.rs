//! As much XML as robot descriptions need: elements, attributes, comments, the five
//! entities and characters by number. No namespaces, no definitions of entities. Text between
//! elements is skipped: neither MJCF nor URDF has any.

use nihilo_ir::{Diag, Span};

/// Descriptions of robots are less than thirty deep.
const DEEPEST: usize = 200;

#[derive(Clone, Debug, Default)]
pub struct Element {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<Element>,
    /// 1-based, of the `<`.
    pub line: u32,
    pub col: u32,
}

impl Element {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attributes.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
    pub fn child<'a>(&'a self, name: &'a str) -> Option<&'a Element> {
        self.all(name).next()
    }
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Element> {
        self.children.iter().filter(move |c| c.name == name)
    }
    pub fn span(&self, file: &str) -> Span {
        let end = self.col + self.name.chars().count() as u32 + 1;
        Span { file: file.into(), line: self.line, col: self.col, end_line: self.line, end_col: end }
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
    /// A place that was asked for, its line, and where that begins.
    seen: (usize, u32, usize),
}

/// Where and why it could not go on.
type Broken = (usize, String);

fn is_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ':')
}

impl<'a> Reader<'a> {
    /// Line and column of a place that is not before the last one asked for.
    fn place(&mut self, at: usize) -> (u32, u32) {
        let (from, line, start) = self.seen;
        let new = &self.text[from..at];
        let start = new.rfind('\n').map_or(start, |i| from + i + 1);
        self.seen = (at, line + new.matches('\n').count() as u32, start);
        (self.seen.1, self.text[start..at].chars().count() as u32 + 1)
    }
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }
    fn eat(&mut self, what: &str) -> bool {
        let there = self.rest().starts_with(what);
        if there {
            self.at += what.len();
        }
        there
    }
    fn spaces(&mut self) {
        self.at += self.rest().len() - self.rest().trim_start().len();
    }
    fn past(&mut self, end: &str, what: &str) -> Result<(), Broken> {
        let length = self.rest().find(end).ok_or_else(|| (self.at, format!("{what} does not end")))?;
        self.at += length + end.len();
        Ok(())
    }
    fn name(&mut self) -> Result<String, Broken> {
        let rest = self.rest();
        let length = rest.find(|c| !is_name(c)).unwrap_or(rest.len());
        if length == 0 {
            return Err((self.at, "a name is expected here".into()));
        }
        self.at += length;
        Ok(rest[..length].into())
    }

    /// Goes to the next tag; whether there is one.
    fn next_tag(&mut self) -> Result<bool, Broken> {
        loop {
            let Some(length) = self.rest().find('<') else {
                self.at = self.text.len();
                return Ok(false);
            };
            self.at += length;
            if self.rest().starts_with("<!--") {
                self.past("-->", "a comment")?;
            } else if self.rest().starts_with("<![CDATA[") {
                self.past("]]>", "a CDATA section")?;
            } else if self.rest().starts_with("<?") {
                self.past("?>", "an instruction")?;
            } else if self.rest().starts_with("<!") {
                let stop = self.rest().find(['>', '[']).unwrap_or(0);
                if self.rest()[stop..].starts_with('[') {
                    return Err((self.at, "definitions inside of the document type are not supported".into()));
                }
                self.past(">", "a definition")?;
            } else {
                return Ok(true);
            }
        }
    }

    fn value(&mut self) -> Result<String, Broken> {
        let start = self.at;
        let quote = self.rest().chars().next().filter(|c| matches!(c, '"' | '\''));
        let quote = quote.ok_or_else(|| (start, "a value in quotes is expected here".to_string()))?;
        self.at += 1;
        let length = self.rest().find(quote).ok_or_else(|| (start, "a value is not closed".to_string()))?;
        let raw = &self.rest()[..length];
        let mut out = String::new();
        let mut rest = raw;
        while let Some(i) = rest.find('&') {
            out.push_str(&rest[..i]);
            let bad = || (self.at + raw.len() - rest.len() + i, "an unknown entity".to_string());
            let end = rest[i..].find(';').ok_or_else(bad)?;
            let entity = &rest[i + 1..i + end];
            out.push(match entity {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => {
                    let number = match entity.strip_prefix("#x") {
                        Some(hex) => u32::from_str_radix(hex, 16).ok(),
                        None => entity.strip_prefix('#').and_then(|n| n.parse().ok()),
                    };
                    number.and_then(char::from_u32).ok_or_else(bad)?
                }
            });
            rest = &rest[i + end + 1..];
        }
        out.push_str(rest);
        self.at += length + 1;
        Ok(out)
    }

    /// Stands in front of a `<` that opens an element.
    fn element(&mut self, depth: usize) -> Result<Element, Broken> {
        let start = self.at;
        if depth > DEEPEST {
            return Err((start, format!("elements are nested more than {DEEPEST} deep")));
        }
        self.at += 1;
        let (line, col) = self.place(start);
        let mut e = Element { name: self.name()?, line, col, ..Default::default() };
        loop {
            self.spaces();
            if self.eat("/>") {
                return Ok(e);
            }
            if self.eat(">") {
                break;
            }
            let at = self.at;
            let name = self.name()?;
            self.spaces();
            if !self.eat("=") {
                return Err((self.at, format!("`{name}` has no value")));
            }
            self.spaces();
            let value = self.value()?;
            if e.get(&name).is_some() {
                return Err((at, format!("`{name}` is given twice")));
            }
            e.attributes.push((name, value));
        }
        loop {
            if !self.next_tag()? {
                return Err((start, format!("`<{}>` is not closed", e.name)));
            }
            let at = self.at;
            if self.eat("</") {
                let name = self.name()?;
                self.spaces();
                if name != e.name || !self.eat(">") {
                    return Err((at, format!("`</{}>` is expected here", e.name)));
                }
                return Ok(e);
            }
            e.children.push(self.element(depth + 1)?);
        }
    }
}

/// The outermost element.
pub fn parse(file: &str, text: &str) -> Result<Element, Diag> {
    let mut r = Reader { text: text.strip_prefix('\u{feff}').unwrap_or(text), at: 0, seen: (0, 1, 0) };
    let read = (|| {
        if !r.next_tag()? {
            return Err((0, "there is no element in it".to_string()));
        }
        let root = r.element(0)?;
        if r.next_tag()? {
            return Err((r.at, "something follows the outermost element".to_string()));
        }
        Ok(root)
    })();
    read.map_err(|(at, why)| {
        r.seen = (0, 1, 0);
        let (line, col) = r.place(at);
        let span = Span { file: file.into(), line, col, end_line: line, end_col: col + 1 };
        Diag::error("B001", format!("`{file}` is not proper XML: {why}")).at(&span)
    })
}

/// For the value of an attribute.
pub fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_robots_are_written_in() {
        let text = "\u{feff}<?xml version='1.0'?>\n<!DOCTYPE robot>\n<!-- <a> -->\n<a x=\"1 &lt; 2 &#65;&#x42;\" y = 'q\"'>\n text <b/>\n  <c:d z='ü'><b n='2'/></c:d>\n</a>\n";
        let a = parse("r.xml", text).unwrap();
        assert_eq!((a.name.as_str(), a.get("x"), a.get("y")), ("a", Some("1 < 2 AB"), Some("q\"")));
        assert_eq!((a.children[1].line, a.children[1].col, a.children[1].name.as_str()), (6, 3, "c:d"));
        assert_eq!(a.children[1].child("b").unwrap().get("n"), Some("2"));
        assert_eq!(escaped("a<\"&"), "a&lt;&quot;&amp;");
    }

    #[test]
    fn says_what_is_wrong_and_where() {
        let deep = "<a>".repeat(300);
        for (text, line, col, why) in [
            ("", 1, 1, "no element"),
            ("<a>", 1, 1, "`<a>` is not closed"),
            ("<a>\n <b></a>", 2, 5, "`</b>` is expected"),
            ("<a x=1/>", 1, 6, "quotes"),
            ("<a x='1' x='2'/>", 1, 10, "twice"),
            ("<a x/>", 1, 5, "no value"),
            ("<a x='&foo;'/>", 1, 7, "entity"),
            ("<a x='é&'/>", 1, 8, "entity"),
            ("<a/><b/>", 1, 5, "follows"),
            ("<!-- ", 1, 1, "comment"),
            ("<a x='1", 1, 6, "not closed"),
            ("<!DOCTYPE a [<!ENTITY b 'c'>]><a/>", 1, 1, "definitions"),
            (&deep, 1, 604, "nested"),
        ] {
            let d = parse("r.xml", text).unwrap_err();
            let s = d.span.clone().unwrap();
            assert!(d.message.contains(why), "{text}: {}", d.message);
            assert_eq!((s.line, s.col), (line, col), "{text}: {}", d.message);
        }
    }
}
