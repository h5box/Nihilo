//! Just enough Markdown to be read well both as it is and rendered.

/// Longest line of running text.
const WIDTH: usize = 96;

/// Blocks with an empty line between them.
#[derive(Default)]
pub struct Page(String);

impl Page {
    fn block(&mut self, text: &str) {
        if !self.0.is_empty() {
            self.0.push('\n');
        }
        self.0 += text;
    }
    pub fn title(&mut self, level: usize, text: &str) {
        self.block(&format!("{} {}\n", "#".repeat(level), one_line(text)));
    }
    pub fn say(&mut self, text: impl AsRef<str>) {
        self.block(&wrapped(text.as_ref(), ""));
    }
    pub fn list(&mut self, items: impl IntoIterator<Item = String>) {
        let lines: String = items.into_iter().map(|i| wrapped(&i, "- ")).collect();
        if !lines.is_empty() {
            self.block(&lines);
        }
    }
    pub fn table<const N: usize>(&mut self, head: [&str; N], rows: impl IntoIterator<Item = [String; N]>) {
        let line = |cells: [String; N]| format!("| {} |\n", cells.map(|c| one_line(&c).replace('|', "\\|")).join(" | "));
        let mut text = line(head.map(String::from)) + "|" + &"---|".repeat(N) + "\n";
        text.extend(rows.into_iter().map(line));
        self.block(&text);
    }
    /// Text that is meant to be copied.
    pub fn copy(&mut self, text: &str) {
        let lines: Vec<String> = text.lines().map(|l| wrapped(l, "")).collect();
        self.block(&format!("```\n{}\n```\n", lines.concat().trim_end()));
    }
    pub fn text(self) -> String {
        self.0
    }
}

/// What comes from the source may contain anything.
fn one_line(text: &str) -> String {
    text.split(char::is_control).collect::<Vec<_>>().join(" ")
}

/// Lines of at most [`WIDTH`] letters, the first after `bullet`, the others below its
/// text. Nothing between backticks is broken.
fn wrapped(text: &str, bullet: &str) -> String {
    let text = one_line(text);
    let mut out = String::from(bullet);
    let mut width = bullet.len();
    let mut code = false;
    for (i, word) in text.split(' ').enumerate() {
        let letters = word.chars().count();
        if i > 0 && !code && width + 1 + letters > WIDTH {
            out.push('\n');
            out.extend(std::iter::repeat_n(' ', bullet.len()));
            width = bullet.len();
        } else if i > 0 {
            out.push(' ');
            width += 1;
        }
        out += word;
        width += letters;
        code ^= word.matches('`').count() % 2 == 1;
    }
    out + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_wrapped() {
        let words = "word ".repeat(60);
        let text = wrapped(words.trim_end(), "- ");
        assert!(text.lines().all(|l| l.len() <= WIDTH), "{text}");
        assert!(text.lines().skip(1).all(|l| l.starts_with("  word")), "{text}");
        assert_eq!(text.split_whitespace().filter(|w| *w == "word").count(), 60);

        let code = format!("{}`a b c d`", "x".repeat(WIDTH - 4) + " ");
        assert!(wrapped(&code, "").contains("`a b c d`"));
    }

    #[test]
    fn nothing_escapes_from_a_cell() {
        let mut p = Page::default();
        p.table(["a", "b"], [["1 | 2\n3".into(), "ü".into()]]);
        assert_eq!(p.text(), "| a | b |\n|---|---|\n| 1 \\| 2 3 | ü |\n");
    }
}
