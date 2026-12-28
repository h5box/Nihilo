//! Modules of a page as one script: a page is one file that fetches nothing, so nothing in it can import. They are written as any
//! browser and `node` take them, in two forms: `import { a, b as c } from "./x.js";` or `import * as x from "./x.js";` at the beginning
//! of a line, and `export` before what is declared or as `export { a, b };`.

use std::fmt::Write as _;

/// A file below one root, and what is in it.
pub type File = (&'static str, &'static str);

/// `entry` with everything that it needs, each once and behind what it needs itself. What does not fit together is a mistake in the
/// files of the program, not of a user; a test puts every page together.
pub fn bundle(files: &[File], entry: &str) -> String {
    let mut out = String::from("\"use strict\";\n");
    let mut done = Vec::new();
    add(files, entry, &mut done, &mut Vec::new(), &mut out);
    out
}

fn add<'a>(files: &'a [File], name: &str, done: &mut Vec<(&'a str, Vec<String>)>, open: &mut Vec<String>, out: &mut String) -> usize {
    if let Some(i) = done.iter().position(|d| d.0 == name) {
        return i;
    }
    let circle = || format!("{} -> {name}", open.join(" -> "));
    assert!(!open.iter().any(|o| o == name), "modules that need each other: {}", circle());
    let (path, text) = files.iter().find(|f| f.0 == name).unwrap_or_else(|| panic!("no module {}", circle()));
    open.push(name.into());
    let (mut body, mut gives) = (String::new(), Vec::new());
    for line in text.lines() {
        if let Some((what, from)) = line.strip_prefix("import ").map(|l| l.trim_end().trim_end_matches(';')).map(imported) {
            let i = add(files, &beside(path, from), done, open, out);
            match what {
                Some(What::Names(names)) => {
                    for n in names.split(',').filter_map(|n| n.split_whitespace().next()) {
                        assert!(done[i].1.iter().any(|g| g == n), "{path} wants `{n}` of {}, which does not give it", done[i].0);
                    }
                    let _ = writeln!(body, "const {{{}}} = m{i};", names.replace(" as ", ": "));
                }
                Some(What::All(name)) => _ = writeln!(body, "const {name} = m{i};"),
                None => {}
            }
        } else if let Some(list) = line.strip_prefix("export {").and_then(|l| l.trim_end().strip_suffix("};")) {
            gives.extend(list.split(',').map(|n| n.trim().to_string()));
        } else if let Some(rest) = line.strip_prefix("export ") {
            gives.extend(declared(rest));
            let _ = writeln!(body, "{rest}");
        } else {
            let _ = writeln!(body, "{line}");
        }
    }
    open.pop();
    let i = done.len();
    let _ = write!(out, "\n// {path}\nconst m{i} = (() => {{\n{body}return {{ {} }};\n}})();\n", gives.join(", "));
    done.push((path, gives));
    i
}

enum What<'a> {
    Names(&'a str),
    All(&'a str),
}

/// What an import takes, and from where.
fn imported(text: &str) -> (Option<What<'_>>, &str) {
    let (what, from) = text.rsplit_once(" from ").map_or((None, text), |(w, f)| (Some(w), f));
    let what = what.map(|w| match w.strip_prefix("* as ") {
        Some(name) => What::All(name),
        None => What::Names(w.trim_start_matches('{').trim_end_matches('}')),
    });
    (what, from.trim_matches('"'))
}

/// The names of `const a =`, `function a(`, `class a`, `const { a, b } =`.
fn declared(rest: &str) -> Vec<String> {
    let rest = rest.trim_start_matches("async ");
    let (kind, more) = rest.split_once(' ').unwrap_or_default();
    assert!(["const", "function", "class"].contains(&kind), "nobody can export this: {rest}");
    let name = |s: &str| s.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$').collect::<String>();
    match more.strip_prefix("{ ") {
        Some(list) => list.split('}').next().unwrap_or_default().split(',').map(|n| name(n.trim())).collect(),
        None => vec![name(more)],
    }
}

/// `./x.js` and `../y/x.js` as seen from a file.
fn beside(path: &str, from: &str) -> String {
    let mut at: Vec<&str> = path.split('/').collect();
    at.pop();
    for step in from.split('/') {
        match step {
            "." => {}
            ".." if at.last().is_some_and(|l| *l != "..") => drop(at.pop()),
            _ => at.push(step),
        }
    }
    at.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_module_once_and_behind_what_it_needs() {
        let files: &[File] = &[
            (
                "page/main.js",
                "import { a, b as c } from \"./kit/x.js\";\nimport * as y from \"../y.js\";\nimport \"./z.js\";\ngo(a, c, y);\n",
            ),
            ("page/kit/x.js", "import { d } from \"../../y.js\";\nexport const a = d;\nexport async function b() {}\n"),
            ("y.js", "const d = 1;\nexport { d };\nexport const { e, f } = g;\n"),
            ("page/z.js", "import { a } from \"./kit/x.js\";\n"),
            ("never.js", "nobody asks for this\n"),
        ];
        let text = bundle(files, "page/main.js");
        let order: Vec<&str> = text.lines().filter_map(|l| l.strip_prefix("// ")).collect();
        assert_eq!(order, ["y.js", "page/kit/x.js", "page/z.js", "page/main.js"]);
        for line in ["return { d, e, f };", "return { a, b };", "const { a, b: c } = m1;", "const y = m0;", "async function b() {}"] {
            assert!(text.contains(line), "{line} is not in\n{text}");
        }
        assert!(!text.contains("export ") && !text.contains("import ") && !text.contains("nobody"), "{text}");
    }

    #[test]
    #[should_panic(expected = "a.js wants `c` of b.js, which does not give it")]
    fn nothing_that_is_not_there() {
        bundle(&[("a.js", "import { b, c } from \"./b.js\";\n"), ("b.js", "export const b = 1, c = 2;\n")], "a.js");
    }

    #[test]
    #[should_panic(expected = "modules that need each other: a.js -> b.js -> a.js")]
    fn no_circles() {
        bundle(&[("a.js", "import { b } from \"./b.js\";\n"), ("b.js", "import { a } from \"./a.js\";\n")], "a.js");
    }
}
