//! Where a name stands in C text. The linker knows only the file.

use std::collections::BTreeSet;

struct Token<'a> {
    text: &'a str,
    line: u32,
    column: u32,
    /// How many braces are open around it.
    depth: u32,
}

/// Line and column, both from 1.
pub type Place = (u32, u32);

/// Names and signs, one character each. Comments, literals and directives are
/// left out.
fn tokens(text: &str) -> Vec<Token<'_>> {
    let bytes = text.as_bytes();
    let (mut at, mut line, mut line_start, mut depth) = (0, 1, 0, 0u32);
    let mut found = Vec::new();
    let mut fresh_line = true;
    while at < bytes.len() {
        let from = at;
        let column = (from - line_start) as u32 + 1;
        // All bytes of letters outside ASCII are above it.
        let in_name = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_' || !b.is_ascii();
        match bytes[at] {
            b'\n' => at += 1,
            b if b.is_ascii_whitespace() => {
                at += 1;
                continue;
            }
            b'#' if fresh_line => at = end_of_line(bytes, at),
            b'/' if bytes.get(at + 1) == Some(&b'/') => at = end_of_line(bytes, at),
            b'/' if bytes.get(at + 1) == Some(&b'*') => at = text[at + 2..].find("*/").map_or(bytes.len(), |n| at + n + 4),
            quote @ (b'"' | b'\'') => {
                at += 1;
                while at < bytes.len() && bytes[at] != quote && bytes[at] != b'\n' {
                    at += if bytes[at] == b'\\' { 2 } else { 1 };
                }
                at = (at + 1).min(bytes.len());
            }
            b if in_name(&b) => {
                at += bytes[at..].iter().take_while(|b| in_name(b)).count();
                found.push(Token { text: &text[from..at], line, column, depth });
            }
            b if b.is_ascii() => {
                at += 1;
                depth = if b == b'}' { depth.saturating_sub(1) } else { depth };
                found.push(Token { text: &text[from..at], line, column, depth });
                depth += u32::from(b == b'{');
            }
            _ => at += 1,
        }
        fresh_line = bytes[from] == b'\n';
        for (n, _) in bytes[from..at.min(bytes.len())].iter().enumerate().filter(|(_, b)| **b == b'\n') {
            line += 1;
            line_start = from + n + 1;
        }
    }
    found
}

/// The end of a line that does not go on after a backslash.
fn end_of_line(bytes: &[u8], from: usize) -> usize {
    let ends = |at: &usize| bytes[*at] == b'\n' && bytes[at - 1] != b'\\' && !bytes[..*at].ends_with(b"\\\r");
    (from + 1..bytes.len()).find(ends).unwrap_or(bytes.len())
}

/// All names that a header mentions or defines as a macro.
pub fn names(text: &str) -> BTreeSet<&str> {
    let is_sign = |c: char| c.is_ascii() && !c.is_ascii_alphanumeric() && c != '_';
    let macros = text.lines().filter_map(|l| l.trim_start().strip_prefix("#define ")?.trim_start().split(is_sign).next());
    tokens(text).iter().map(|t| t.text).chain(macros).filter(|n| !n.is_empty() && !n.starts_with(is_sign)).collect()
}

/// Where a function or variable is used first.
pub fn usage(text: &str, name: &str) -> Option<Place> {
    let tokens = tokens(text);
    let named = || tokens.iter().enumerate().filter(|(_, t)| t.text == name);
    // Outside of all braces it is a declaration, except as a start value.
    let value = |i: usize| tokens[..i].iter().rev().take_while(|t| t.text != ";").any(|t| t.text == "=");
    let used = named().find(|(i, t)| t.depth > 0 || value(*i)).or_else(|| named().next());
    used.map(|(_, t)| (t.line, t.column))
}

/// Where a function or variable is defined, not only declared.
pub fn definition(text: &str, name: &str) -> Option<Place> {
    let tokens = tokens(text);
    let is_definition = |i: usize| {
        let begin = tokens[..i].iter().rev().take_while(|t| t.depth > 0 || !matches!(t.text, ";" | "}"));
        let declared = begin.into_iter().any(|t| t.text == "extern" || t.text == "=");
        let next = tokens[i + 1..].iter().map(|t| t.text).find(|t| matches!(*t, "(" | ";" | "=" | "[" | ","));
        // int f(int); or int f(int) { .. }
        let body = || tokens[i..].iter().map(|t| t.text).find(|t| matches!(*t, ";" | "{")) == Some("{");
        if next == Some("(") { body() } else { !declared }
    };
    let mut named = tokens.iter().enumerate().filter(|(_, t)| t.text == name && t.depth == 0);
    named.find(|(i, _)| is_definition(*i)).map(|(_, t)| (t.line, t.column))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "/* helper buffer */ #\n\
                        #include \"helper.h\"\n\
                        #define TWICE(x) \\\n    helper(x) + buffer\n\
                        extern int buffer[4], other;\n\
                        int helper(int); // helper\n\
                        static const char *text = \"helper { \\\" buffer\", brace = '{';\n\
                        int main(void) {\n    int *p = buffer;\n    return helper(p[0]);\n}\n\
                        int buffer[4] = {1};\n\
                        int helper(int a) { return a; }\n\
                        int (*table)(int) = helper;\n";

    #[test]
    fn places() {
        assert_eq!(usage(TEXT, "helper"), Some((10, 12)));
        assert_eq!(usage(TEXT, "buffer"), Some((9, 14)));
        assert_eq!(definition(TEXT, "helper"), Some((13, 5)));
        assert_eq!(definition(TEXT, "buffer"), Some((12, 5)));
        assert_eq!(definition(TEXT, "main"), Some((8, 5)));
        assert_eq!(definition(TEXT, "other"), None);
        assert_eq!(usage(TEXT, "nothing"), None);
        assert_eq!(usage("int f(void);\nint (*g)(void) = f;\n", "f"), Some((2, 18)));
    }

    #[test]
    fn all_names() {
        let expected = ["TWICE", "a", "brace", "buffer", "char", "const", "extern", "helper", "int", "main", "other", "p", "return"];
        let found: Vec<&str> = names(TEXT).into_iter().filter(|n| n.as_bytes()[0].is_ascii_alphabetic()).collect();
        assert_eq!(found, [&expected[..], &["static", "table", "text", "void"]].concat());
    }

    #[test]
    fn any_text() {
        for end in 0..TEXT.len() {
            definition(&TEXT[..end], "helper");
        }
        for odd in ["", "#", "\"", "'\\", "/*", "//", "/", "}", "é\u{1F600}x", "a\\\n#b", "\"\\"] {
            usage(odd, "x");
            definition(odd, "x");
        }
    }
}
