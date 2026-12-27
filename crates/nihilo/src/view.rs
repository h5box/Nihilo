//! `nihilo view`: one page for the person who decides whether the device is
//! built. It shows what the stages report and computes nothing about the device
//! that they did not; see "The view" in docs/ARCHITECTURE.md.

mod data;
pub mod machine;
mod model;
pub use model::{Around, board, loose};
pub use shapes::{colour_named, light_colour};
pub(crate) mod pack;
mod runs;
mod shapes;
mod waves;

use crate::check::checked;
use crate::deploy::damaged;
use crate::known::Known;
use crate::package::{DIR, MANIFEST, Manifest, source_state};
use crate::report;
use crate::stages::{Seen, Sound, keep_report, sound};
use crate::words::Table;
use crate::{Context, Done, Outcome};
use nihilo_fab::LayoutOptions;
use nihilo_ir::*;
use nihilo_lab::Watch;
use nihilo_lang::{Found, Project};
use nihilo_mech::Enclosure;
use nihilo_native::RunOptions;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::atomic::Ordering;

/// The page inside a package, and the page that people open.
pub const IN_PACKAGE: &str = "report/view.html";
const PAGE: &str = "view.html";

/// Seconds between two looks at the displays.
const LOOK_EVERY: f64 = 0.1;

const HTML: &str = include_str!("../view/page.html");
const STYLE: &str = include_str!("../view/style.css");
/// In the order in which they build on each other.
const SCRIPTS: &[&str] = &[
    include_str!("../view/texts.js"),
    include_str!("../view/base.js"),
    include_str!("../view/charts.js"),
    include_str!("../view/bodies.js"),
    include_str!("../view/stage.js"),
    include_str!("../view/sections.js"),
    include_str!("../view/main.js"),
];
/// Tells the style that the static summary is not needed.
const EARLY: &str = "document.documentElement.className='js'";

/// What is known about a device. Everything but the design may be missing.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub design: &'a Design,
    pub layout: Option<&'a Layout>,
    pub enclosure: Option<&'a Enclosure>,
    /// What an assembly puts beside the device.
    pub around: &'a [Around],
    /// Solids of the source that are not in `around`.
    pub unseen: &'a [String],
    /// Of all that, as far as it was measured.
    pub size_mm: Option<[f64; 3]>,
    /// The same with plugs in, and in which sockets.
    pub plugged: Option<&'a ([f64; 3], Vec<String>)>,
    pub runs: &'a [SimReport],
    pub physics: Option<&'a PhysicsReport>,
    pub cost: Option<&'a CostReport>,
    pub attacks: Option<&'a RedteamReport>,
    pub plan: Option<&'a TestPlan>,
    pub coverage: Option<&'a Coverage>,
    /// What any stage had to say.
    pub found: &'a Diags,
    /// This is what `nihilo fab` verified, not a draft.
    pub package: bool,
}

/// The page as one file that needs nothing else.
pub fn page(s: &Scene) -> String {
    let mut data = data::data(s);
    let pictures = data.model.as_mut().map(|m| (std::mem::take(&mut m.board.top), std::mem::take(&mut m.board.bottom)));
    let script = SCRIPTS.concat();
    let hash = |text: &str| format!("'sha256-{}'", base64::encode(&Sha256::digest(text)));
    // Nothing is fetched, and nothing runs but what is written here.
    let policy = format!(
        "default-src 'none'; img-src data: blob:; style-src {}; script-src {} {}; base-uri 'none'; form-action 'none'",
        hash(STYLE),
        hash(EARLY),
        hash(&script)
    );
    // Inside a script element only `<` could end it.
    let json = serde_json::to_string(&data).expect("reports are plain data").replace('<', "\\u003c");
    fill(HTML, |name| match name {
        "policy" => policy.clone(),
        "title" => escaped(&s.design.name),
        "early" => EARLY.into(),
        "style" => STYLE.into(),
        "still" => still(&data, pictures.as_ref()),
        "data" => json.clone(),
        "script" => script.clone(),
        _ => String::new(),
    })
}

/// The bodies of a device, for a page that shows them its own way: no displays and no lights.
pub fn bodies(d: &Design, l: &Layout, e: Option<&Enclosure>, around: &[Around]) -> impl serde::Serialize {
    model::model(d, l, e, around, &std::collections::BTreeMap::new())
}

/// What the stages have found out about a board, for a page that has its bodies already: what one reads, and no recordings.
pub fn told(s: &Scene) -> serde_json::Value {
    let mut all = json!(data::told(s));
    for name in ["model", "signals"] {
        all.as_object_mut().map(|o| o.remove(name));
    }
    for run in all["runs"].as_array_mut().into_iter().flatten() {
        run.as_object_mut()
            .into_iter()
            .for_each(|r| r.retain(|name, _| ["name", "seconds", "passed", "promises"].contains(&name.as_str())));
    }
    all
}

/// Puts texts in the places of `{{name}}`.
pub fn fill(template: &str, text: impl Fn(&str) -> String) -> String {
    let mut parts = template.split("{{");
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (name, rest) = part.split_once("}}").unwrap_or((part, ""));
        out.push_str(&text(name));
        out.push_str(rest);
    }
    out
}

pub fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// What a mail program shows that runs no scripts: the decision, the key figures
/// and the board. The scripts take the pictures from here.
fn still(d: &data::Data, pictures: Option<&(String, String)>) -> String {
    let v = &d.verdict;
    let verdict = match (v.ready, d.device.package) {
        (true, _) => "Ready to be ordered. 可以下单。",
        (false, true) => "Not ready to be ordered. 还不能下单。",
        (false, false) => "A draft: not ready to be ordered. 草稿：还不能下单。",
    };
    let f = &d.facts;
    let limit = |l: Option<String>| l.map(|l| format!(" (≤ {l})")).unwrap_or_default();
    let mm = |v: [f64; 3]| format!("{:.1} × {:.1} × {:.1} mm", v[0], v[1], v[2]);
    let share = |s: &data::Share| format!("{} / {}", s.good, s.all);
    let stood = |s: &data::Stood| {
        let open = if s.unjudged > 0 { format!(" ({} not judged 未能判定)", s.unjudged) } else { String::new() };
        share(&s.survived) + &open
    };
    let rows = [
        (
            "Cost of one device 单台成本",
            f.cost.as_ref().map(|c| format!("{:.2} USD{}", c.each_usd, limit(c.limit_usd.map(|l| format!("{l:.2} USD"))))),
        ),
        ("Outer size 外形尺寸", Some(format!("{}{}", mm(f.size.mm), limit(f.size.limit_mm.map(mm))))),
        ("Promises kept 兑现的承诺", f.promises.as_ref().map(share)),
        ("Attacks survived 经受住的攻击", f.attacks.as_ref().map(stood)),
        ("Assembly mistakes found 能查出的装配错误", f.test.as_ref().map(share)),
    ];
    let rows: String = rows.into_iter().filter_map(|(k, v)| Some(format!("<tr><th>{k}</th><td>{}</td></tr>", escaped(&v?)))).collect();
    let pictures = pictures.map(|(top, bottom)| {
        let img = |id: &str, src: &str, alt: &str| format!("<img id=\"{id}\" src=\"{src}\" alt=\"{alt}\">");
        img("board-top", top, "Board, component side 电路板正面") + &img("board-bottom", bottom, "Board, solder side 电路板背面")
    });
    format!(
        "<h1>{} {}</h1><p>{}</p><p><strong>{verdict}</strong></p><table>{rows}</table>\
         <p>Open this file in a browser that runs scripts to see everything. 请用允许运行脚本的浏览器打开本文件，以查看全部内容。</p>{}",
        escaped(d.device.name),
        escaped(d.device.version),
        escaped(d.device.brief),
        pictures.unwrap_or_default()
    )
}

/// What a run has to record for the page.
pub fn recording(d: &Design) -> RunOptions {
    RunOptions { waves: runs::wires(d).iter().map(|w| w.net).collect(), frames_every: Some(LOOK_EVERY), ..RunOptions::default() }
}

// ---------------------------------------------------------------------------

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct View {
    /// Write build/page.html instead, on which people press, turn, plug in and pull at what there is, and see and hear it answer: a simulation
    /// of the device or the machine runs in it, simplified, so that it proves nothing
    #[arg(long)]
    #[serde(default)]
    page: bool,
    /// Also put the names and sentences of the project on that page in the language of this table, words.zh.csv: build/words.csv has all
    /// that is to be translated
    #[arg(long, value_name = "CSV", requires = "page")]
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    words: Option<Table>,
}

impl View {
    pub fn run(&self, ctx: &mut Context) -> Done {
        if self.page {
            return crate::page::run(self.words.as_ref(), ctx);
        }
        if let Found::Machine(m) = Found::load(&ctx.dir)? {
            return machine::run(&m, ctx);
        }
        let project = ctx.project()?;
        if let Some((page, whole)) = packaged(&project)? {
            write(&project, &page)?;
            let lacks = if whole { "\n".into() } else { format!(", {}\n", crate::fab::NO_TEST) };
            let missing: &[&str] = if whole { &[] } else { &data::OF_THE_TEST };
            let text = format!("build/view.html shows the package in build/fab{lacks}");
            return Ok(Outcome {
                text,
                result: json!({ "page": "build/view.html", "package": true, "missing": missing }),
                ..Outcome::default()
            });
        }
        match sound(ctx)? {
            Ok(s) => draft(s, &mut ctx.watch()),
            // Errors are worth a page as long as there is a device to show.
            Err(outcome) => {
                let Some(d) = checked(&project).0.design else {
                    remove(&project)?;
                    return Ok(outcome);
                };
                let page = drawn(&project, &Scene { found: &outcome.diags, ..nothing(&d) })?;
                Ok(Outcome { text: page.0, result: page.1, ..outcome })
            }
        }
    }
}

/// The page of a package that was made from the present source, and whether nothing is missing in it.
fn packaged(p: &Project) -> Result<Option<(Vec<u8>, bool)>, Diags> {
    let dir = p.build_dir().join(DIR);
    let read = |name: &str| std::fs::read(dir.join(name)).ok();
    let Some(m) = read(MANIFEST).and_then(|b| serde_json::from_slice::<Manifest>(&b).ok()) else { return Ok(None) };
    if m.source != source_state(p)? || !m.files.iter().any(|f| f.path == IN_PACKAGE) || damaged(&dir, &m).has_errors() {
        return Ok(None);
    }
    Ok(read(IN_PACKAGE).map(|page| (page, m.lacks.is_none())))
}

fn nothing(d: &Design) -> Scene<'_> {
    const NONE: &Diags = &Diags(Vec::new());
    Scene {
        design: d,
        layout: None,
        enclosure: None,
        around: &[],
        unseen: &[],
        size_mm: None,
        plugged: None,
        runs: &[],
        physics: None,
        cost: None,
        attacks: None,
        plan: None,
        coverage: None,
        found: NONE,
        package: false,
    }
}

/// Whatever the quick stages find out about the present source, with coarse
/// tolerances. A stage that fails leaves a gap, and the page says so.
fn draft(mut s: Sound, w: &mut Watch) -> Done {
    let mut k = Known::new(&s.design);
    k.simulate(&s, Fidelity::Fast, w);
    k.lay_out(&s, &LayoutOptions::default(), w);
    s.answered(&k.runs, k.physics.is_some());
    if w.cancel.load(Ordering::Relaxed) {
        return Err(Diag::error("T011", "interrupted").into());
    }
    let (text, result) = drawn(&s.project, &k.scene(&s.design, &s.remarks(&k.found), false))?;
    Ok(Outcome { text, result, ..s.outcome(k.found) })
}

/// Writes the page of a draft. Returns what to tell people and programs.
pub fn drawn(p: &Project, s: &Scene) -> Result<(String, serde_json::Value), Diags> {
    keep_report(p, Seen::Draft, &told(s));
    write(p, page(s).as_bytes())?;
    let missing = data::missing(s);
    let heat = s.physics.map(|p| report::warmest(s.design, p)).unwrap_or_default();
    let text = format!(
        "{heat}build/view.html shows a draft: nothing is verified before `nihilo fab` has made a package\nmissing in it: {}\n",
        if missing.is_empty() { "nothing".to_string() } else { missing.join(", ") }
    );
    Ok((text, json!({ "page": "build/view.html", "package": false, "missing": missing })))
}

pub fn write(p: &Project, page: &[u8]) -> Result<(), Diags> {
    let dir = p.build_dir();
    std::fs::create_dir_all(&dir).map_err(|e| failed(&dir, &e))?;
    nihilo_lang::replace_file(&dir.join(PAGE), page).map_err(|e| failed(&dir.join(PAGE), &e))
}

/// Without a device there is no page, and an old one would be taken for new.
fn remove(p: &Project) -> Result<(), Diags> {
    let page = p.build_dir().join(PAGE);
    if page.exists() { std::fs::remove_file(&page).map_err(|e| failed(&page, &e)) } else { Ok(()) }
}

fn failed(path: &Path, e: &std::io::Error) -> Diags {
    Diag::error("T001", format!("cannot write {}: {e}", path.display())).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package::Package;

    #[test]
    fn a_package_counts_only_for_its_own_source() {
        let root = std::env::temp_dir().join(format!("nihilo-view-package-{}", std::process::id()));
        for (name, text) in [
            ("nihilo.toml", "[device]\nname = \"x\"\nfirmware = [\"fw/main.c\"]\n"),
            ("nihilo.lock", ""),
            ("hw/main.nhl", "device X { net GND ground }"),
            ("fw/main.c", "int main(void) { }"),
        ] {
            std::fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
            std::fs::write(root.join(name), text).unwrap();
        }
        let p = Project::load(&root).unwrap();
        let d = nihilo_lang::compile(&p).design.unwrap();
        let make = |files: &[(&str, &[u8])]| {
            let mut package = Package::new(&d, &source_state(&p).unwrap());
            files.iter().for_each(|(name, bytes)| package.add(name, "", bytes.to_vec()));
            package.write(&p).unwrap();
        };
        let page = || packaged(&p).unwrap();
        assert_eq!(page(), None, "there is no package");
        make(&[("order.md", b"1. wait")]);
        assert_eq!(page(), None, "the package has no page");
        make(&[(IN_PACKAGE, b"<p>"), ("order.md", b"1. wait")]);
        assert_eq!(page().unwrap(), (b"<p>".to_vec(), true));

        let order = p.build_dir().join(DIR).join("order.md");
        std::fs::write(&order, "2. go").unwrap();
        assert_eq!(page(), None, "a file of the package has changed");
        std::fs::remove_file(&order).unwrap();
        assert_eq!(page(), None, "a file of the package is gone");
        std::fs::write(&order, "1. wait").unwrap();
        assert!(page().is_some());
        std::fs::write(root.join("fw/main.c"), "int main(void) { return 1; }").unwrap();
        assert_eq!(page(), None, "the source has changed");
        std::fs::remove_dir_all(root).unwrap();
    }
}
