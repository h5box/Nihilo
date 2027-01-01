//! `view.toml` beside `nihilo.toml`: how the page of this device is arranged. Without it the page arranges itself.

use nihilo_ir::{Diag, Diags, Span};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;

pub const FILE: &str = "view.toml";
/// The sheets that a page may have, as it calls them.
const SHEETS: [&str; 9] = ["run", "plots", "explode", "parts", "signals", "board", "heat", "checks", "played"];
const HELP: &str = "`nihilo explain T021` says what such a file holds";

/// Its name, if a project has one.
pub fn file(root: &Path) -> Option<String> {
    root.join(FILE).is_file().then(|| FILE.to_string())
}

#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Told {
    /// Sheets in this order, a panel by its name. What is not named stands under "more".
    tabs: Vec<String>,
    /// Without one, that of the system of whoever looks.
    theme: Option<Theme>,
    background: Option<String>,
    ground: Option<bool>,
    #[serde(rename = "panel")]
    panels: Vec<Panel>,
    #[serde(rename = "look")]
    looks: Vec<Look>,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Theme {
    Light,
    Dark,
}

/// The same in one language, or in each of several.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
enum Name {
    One(String),
    Each(BTreeMap<String, String>),
}

impl Name {
    fn is(&self, name: &str) -> bool {
        match self {
            Name::One(x) => x == name,
            Name::Each(all) => all.values().any(|x| x == name),
        }
    }
    fn any(&self) -> &str {
        match self {
            Name::One(x) => x,
            Name::Each(all) => all.values().next().map_or("", |x| x),
        }
    }
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel {
    name: Name,
    #[serde(default)]
    show: Vec<Item>,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(untagged)]
enum Item {
    Plain(String),
    Named(Named),
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Named {
    id: String,
    name: Option<Name>,
    #[serde(rename = "as")]
    kind: Option<Kind>,
}

/// How something that is measured is shown.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Curve,
    Number,
}

#[derive(Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Look {
    name: Name,
    /// Degrees: around the vertical, and how far up: 0 from the side, 90 straight from above.
    turn: f64,
    tilt: f64,
    /// 1: as near as all of it allows; 0.5: twice as near.
    #[serde(default = "one")]
    near: f64,
    /// 0: whole, 1: taken apart.
    #[serde(default)]
    apart: f64,
}

fn one() -> f64 {
    1.0
}

/// What the page is told of it, and what is wrong with it: then the page is as it would be without that. `what` is what there is on the page,
/// `units` are the devices of a machine, of whose parts the full simulation knows more than the page.
pub fn read(root: &Path, what: &Value, units: &[&str]) -> (Value, Diags) {
    match std::fs::read_to_string(root.join(FILE)) {
        Ok(text) => arranged(&text, what, units),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Value::Null, Diags::default()),
        Err(e) => (Value::Null, Diags(vec![Diag::warning("T021", format!("cannot read {FILE}: {e}")).help(HELP)])),
    }
}

/// Whether a page may write this file: at most as long as anybody arranges by hand.
pub fn parses(text: &str) -> Result<(), Diag> {
    const MOST: usize = 256 * 1024;
    if text.len() > MOST {
        return Err(Diag::error("T021", format!("{FILE} with {} bytes: {MOST} are the most", text.len())).help(HELP));
    }
    toml::from_str::<Told>(text).map(|_| ()).map_err(|e| Diag::error("T021", format!("{FILE}: {}", e.message().trim())).help(HELP))
}

fn span(text: &str, at: std::ops::Range<usize>) -> Span {
    let place = |at: usize| {
        let before = &text.as_bytes()[..at.min(text.len())];
        let line = before.iter().filter(|b| **b == b'\n').count();
        let begins = before.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        (line as u32 + 1, String::from_utf8_lossy(&before[begins..]).chars().count() as u32 + 1)
    };
    let ((line, col), (end_line, end_col)) = (place(at.start), place(at.end));
    Span { file: FILE.into(), line, col, end_line, end_col }
}

fn arranged(text: &str, what: &Value, units: &[&str]) -> (Value, Diags) {
    let mut found = Diags::default();
    let told: Told = match toml::from_str(text) {
        Ok(told) => told,
        Err(e) => {
            let wrong = Diag::warning("T021", format!("{FILE}: {}", e.message().trim())).help(HELP);
            return (Value::Null, Diags(vec![wrong.at_opt(e.span().map(|s| span(text, s)).as_ref())]));
        }
    };
    let mut complain = |name: &str, message: String, help: String| {
        // The first place where it stands as a text of the file.
        let at = [format!("\"{name}\""), format!("'{name}'")].iter().find_map(|x| text.find(x.as_str()).map(|i| i..i + x.len()));
        found.push(Diag::warning("T021", message).help(help).at_opt(at.map(|at| span(text, at)).as_ref()));
    };
    let things: Vec<(&str, &str)> = {
        let all = what["things"].as_array().into_iter().flatten();
        all.filter_map(|t| Some((t["id"].as_str()?, t["kind"].as_str()?))).collect()
    };
    let is_shown = |kind: &str| !matches!(kind, "link" | "unit" | "stop" | "display" | "lamp" | "sound");
    // `volts hub/V5`, `hub/key.pressed`: of a unit that is there.
    let of_unit = |id: &str| id.rsplit(' ').next().and_then(|x| x.split_once('/')).is_some_and(|(unit, _)| units.contains(&unit));
    let mut panels = Vec::new();
    for p in &told.panels {
        let mut show = Vec::new();
        for item in &p.show {
            let (id, name, kind) = match item {
                Item::Plain(id) => (id, &None, None),
                Item::Named(x) => (&x.id, &x.name, x.kind),
            };
            match things.iter().find(|t| t.0 == id && is_shown(t.1)) {
                None if !of_unit(id) => {
                    let near = nihilo_lang::closest(id, things.iter().filter(|t| is_shown(t.1)).map(|t| t.0));
                    let help = near.map_or_else(
                        || "the page has a mode in which one arranges it, and that knows all names".into(),
                        |n| format!("did you mean `{n}`?"),
                    );
                    complain(id, format!("there is nothing called `{id}` for a panel"), help);
                    continue;
                }
                Some((_, other)) if kind.is_some() && *other != "curve" => {
                    let text = format!("`{id}` is a {other}, and only what is measured can be shown as a curve or a number");
                    complain(id, text, "leave `as` out: the page knows what it is".into());
                }
                _ => {}
            }
            show.push(json!({ "id": id, "name": name, "as": kind }));
        }
        panels.push(json!({ "id": format!("own {}", p.name.any()), "name": p.name, "show": show }));
    }
    for (i, p) in told.panels.iter().enumerate() {
        if told.panels[..i].iter().any(|o| o.name.any() == p.name.any()) {
            let name = p.name.any();
            complain(name, format!("two panels are called `{name}`"), "give one of them another name".into());
        }
    }
    let mut tabs = Vec::new();
    for tab in &told.tabs {
        let own = told.panels.iter().find(|p| p.name.is(tab)).map(|p| format!("own {}", p.name.any()));
        let known = SHEETS.contains(&tab.as_str()).then(|| tab.clone());
        match own.or(known) {
            Some(id) => tabs.push(id),
            None => {
                let all: Vec<&str> = told.panels.iter().map(|p| p.name.any()).chain(SHEETS).collect();
                let help = nihilo_lang::closest(tab, all.iter().copied())
                    .map_or_else(|| format!("there are {}", all.join(", ")), |n| format!("did you mean `{n}`?"));
                complain(tab, format!("there is no sheet `{tab}`"), help);
            }
        }
    }
    let background = told.background.filter(|c| {
        let fine = c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit());
        if !fine {
            complain(c, format!("`{c}` is no colour"), "write it as `#20242a`".into());
        }
        fine
    });
    let mut looks = Vec::new();
    for l in &told.looks {
        let fine = [l.turn, l.tilt].iter().all(|x| x.abs() <= 360.0) && (0.02..=2.6).contains(&l.near) && (0.0..=1.0).contains(&l.apart);
        if fine {
            looks.push(json!({ "name": l.name, "turn": l.turn, "tilt": l.tilt, "near": l.near, "apart": l.apart }));
        } else {
            let help = "`turn` and `tilt` are degrees, `near` is 0.02 to 2.6, `apart` 0 to 1";
            complain(l.name.any(), format!("nobody can look from `{}`", l.name.any()), help.into());
        }
    }
    let theme = told.theme;
    let out = json!({ "tabs": tabs, "panels": panels, "looks": looks, "theme": theme, "background": background, "ground": told.ground });
    (out, found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there() -> Value {
        json!({ "things": [
            { "id": "sw.pressed", "kind": "button" }, { "id": "volts V5", "kind": "curve" }, { "id": "lift", "kind": "joint" }, { "id": "link lift", "kind": "link" },
        ] })
    }

    #[test]
    fn what_somebody_wrote_is_what_the_page_gets() {
        let text = "tabs = [\"Cockpit\", \"board\"]\ntheme = \"dark\"\nbackground = \"#20242a\"\nground = false
[[panel]]\nname = { en = \"Cockpit\", zh = \"驾驶舱\" }\nshow = [\"sw.pressed\", { id = \"volts V5\", as = \"number\", name = \"Supply\" }, \"lift\", \"current hub/usb\"]
[[look]]\nname = \"Front\"\nturn = 0\ntilt = 10\n";
        let (got, wrong) = arranged(text, &there(), &["hub"]);
        assert!(wrong.0.is_empty(), "{wrong:?}");
        assert_eq!((&got["tabs"], &got["theme"], &got["ground"]), (&json!(["own Cockpit", "board"]), &json!("dark"), &json!(false)));
        assert_eq!(got["panels"][0]["name"]["zh"], "驾驶舱");
        assert_eq!(got["panels"][0]["show"][1], json!({ "id": "volts V5", "name": "Supply", "as": "number" }));
        assert_eq!(got["panels"][0]["show"].as_array().unwrap().len(), 4);
        assert_eq!(got["looks"][0], json!({ "name": "Front", "turn": 0.0, "tilt": 10.0, "near": 1.0, "apart": 0.0 }));
    }

    /// Whoever has only the documents writes it like this.
    #[test]
    fn the_examples_of_the_documents_hold() {
        let (guide, codes) = (include_str!("../../../docs/LANGUAGE.md"), include_str!("../../../docs/DIAGNOSTICS.md"));
        let there = json!({ "things": [
            { "id": "sw.pressed", "kind": "button" }, { "id": "volts V5", "kind": "curve" }, { "id": "current usb", "kind": "curve" },
        ] });
        for (text, after) in [(guide, "## The page\n"), (codes, "### T021 - ")] {
            let example = text.split(after).nth(1).unwrap().split("```toml\n").nth(1).unwrap().split("```").next().unwrap();
            let (got, wrong) = arranged(example, &there, &[]);
            assert!(wrong.0.is_empty(), "{after}: {wrong:#?}");
            assert_eq!(got["panels"][0]["show"][1]["id"], "volts V5");
        }
        let page = guide.split("## The page\n").nth(1).unwrap().split("\n## ").next().unwrap();
        for sheet in SHEETS {
            assert!(page.contains(&format!("`{sheet}`")), "nobody says that there is {sheet}");
        }
    }

    /// Each mistake is said with its line, and the rest holds.
    #[test]
    fn a_mistake_costs_only_itself() {
        let text = "tabs = [\"bord\", \"heat\"]\nbackground = \"grey\"\n[[panel]]\nname = \"A\"\nshow = [\n  \"volts V4\",\n  { id = \"lift\", as = \"curve\" },\n  \"link lift\",\n]
[[panel]]\nname = \"A\"\n[[look]]\nname = \"Far\"\nturn = 0\ntilt = 0\nnear = 0\n";
        let (got, wrong) = arranged(text, &there(), &[]);
        let said: Vec<(u32, &str)> = wrong.0.iter().map(|d| (d.span.as_ref().unwrap().line, d.help.as_deref().unwrap())).collect();
        assert_eq!(wrong.0.len(), 7, "{wrong:#?}");
        assert!(wrong.0.iter().all(|d| d.code == "T021" && !d.is_error()));
        for (line, help) in [(1, "did you mean `board`?"), (2, "write it as `#20242a`"), (6, "did you mean `volts V5`?")] {
            assert!(said.contains(&(line, help)), "{said:?}");
        }
        assert_eq!(got["tabs"], json!(["heat"]));
        assert_eq!(got["panels"][0]["show"].as_array().unwrap().len(), 1);
        assert_eq!((&got["background"], &got["looks"]), (&Value::Null, &json!([])));
        for (text, line) in [("tabs = 5", 1), ("theme = \"dark\"\ncolour = 1", 2), ("[[look]]\nname = \"x\"\n", 1), ("[[panel]\n", 1)] {
            let (got, wrong) = arranged(text, &there(), &[]);
            assert!(got.is_null() && wrong.0.len() == 1 && wrong.0[0].span.as_ref().unwrap().line == line, "{text}: {wrong:?}");
        }
    }
}
