//! `nihilo view`: one page for the person who decides whether the device is
//! built. It shows what the stages report and computes nothing about the device
//! that they did not; see "The view" in docs/ARCHITECTURE.md.

mod data;
pub mod machine;
mod model;
pub use model::{Around, Beside, below, board, in_lid, loose, screws};
pub use shapes::{colour_named, light_colour};
pub(crate) mod pack;
pub(crate) mod runs;
mod shapes;
mod waves;

use crate::check::checked;
use crate::deploy::damaged;
use crate::known::Known;
use crate::package::{DIR, MANIFEST, Manifest, source_state};
use crate::page::{self, Shown};
use crate::report;
use crate::stages::{Seen, Sound, keep_report, sound};
use crate::verdict;
use crate::words::{Table, Words};
use crate::{Context, Done, Outcome};
use nihilo_fab::LayoutOptions;
use nihilo_ir::*;
use nihilo_lang::{Found, Project};
use nihilo_mech::Enclosure;
use nihilo_native::RunOptions;
use serde_json::{Value, json};
use std::path::Path;

/// The same for all boards of a machine: their supplies, and what the scenarios expect something of. There may be hundreds of nets.
pub fn recorded(d: &Design, scenarios: &[Scenario]) -> RunOptions {
    let supply = |n: &NetId| d.nets[*n].kind == NetKind::Power && !d.nets[*n].name.contains('.');
    let mut waves: std::collections::BTreeSet<NetId> = (0..d.nets.len()).filter(supply).collect();
    waves.extend(scenarios.iter().flat_map(|s| &s.expects).filter_map(|e| match &e.check {
        Expectation::Volts { net, .. } | Expectation::Frequency { net, .. } | Expectation::Pulses { net, .. } => Some(*net),
        _ => None,
    }));
    RunOptions { waves: waves.into_iter().collect(), frames_every: Some(LOOK_EVERY), ..RunOptions::default() }
}

/// The page inside a package, and the page that people open.
pub const IN_PACKAGE: &str = "report/view.html";
const PAGE: &str = "view.html";

/// Seconds between two looks at the displays.
const LOOK_EVERY: f64 = 0.1;

/// What is known about a device. Everything but the design may be missing.
#[derive(Clone, Copy)]
pub struct Scene<'a> {
    pub design: &'a Design,
    pub layout: Option<&'a Layout>,
    /// Its parts only stand in rows.
    pub rows: bool,
    pub enclosure: Option<&'a Enclosure>,
    /// What an assembly puts beside the device.
    pub around: &'a Beside,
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

/// The bodies of a device, for a page that shows them.
pub fn bodies(d: &Design, l: &Layout, e: Option<&Enclosure>, around: &Beside) -> impl serde::Serialize {
    model::model(d, l, e, around)
}

/// What the stages have found out about a board: what one reads, and no recordings.
pub fn told(s: &Scene) -> serde_json::Value {
    json!(data::told(s))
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

/// What a mail program shows that runs no scripts: the decision and the key figures.
pub(crate) fn still(s: &Scene) -> String {
    let d = &data::told(s);
    let v = &d.verdict;
    let verdict = match (v.ready, d.device.package) {
        (true, _) => "All checks passed. 验证通过。",
        (false, true) => "Checks failed or incomplete. 验证未通过或未完成。",
        (false, false) => "Draft: verification incomplete. 草稿：验证未完成。",
    };
    let f = &d.facts;
    let limit = |l: Option<String>| l.map(|l| format!(" (≤ {l})")).unwrap_or_default();
    let mm = |v: [f64; 3]| format!("{:.1} × {:.1} × {:.1} mm", v[0], v[1], v[2]);
    let share = |s: &data::Share| format!("{} / {}", s.good, s.all);
    let stood = |s: &data::Stood| {
        let open = if s.unjudged > 0 { format!(" ({} not judged 未判定)", s.unjudged) } else { String::new() };
        share(&s.survived) + &open
    };
    let rows = [
        (
            "Unit cost 单台成本",
            f.cost.as_ref().map(|c| format!("{:.2} USD{}", c.each_usd, limit(c.limit_usd.map(|l| format!("{l:.2} USD"))))),
        ),
        ("Dimensions 外形尺寸", Some(format!("{}{}", mm(f.size.mm), limit(f.size.limit_mm.map(mm))))),
        ("Requirements 验收要求", f.promises.as_ref().map(share)),
        ("Stress tests 异常测试", f.attacks.as_ref().map(stood)),
        ("Production test coverage 产测覆盖", f.test.as_ref().map(share)),
    ];
    let rows: String = rows.into_iter().filter_map(|(k, v)| Some(format!("<tr><th>{k}</th><td>{}</td></tr>", escaped(&v?)))).collect();
    format!(
        "<h1>{} {}</h1><p>{}</p><p><strong>{verdict}</strong></p><table>{rows}</table>\
         <p>Enable JavaScript to see the full report. 启用 JavaScript 后可查看完整报告。</p>",
        escaped(d.device.name),
        escaped(d.device.version),
        escaped(d.device.brief)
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
    /// Write build/page.html instead, which is there sooner: only with the simplified simulation that runs in it, without what a full one has
    /// recorded
    #[arg(long)]
    #[serde(default)]
    page: bool,
    /// Also put the names and sentences of the project on the page in the language of this table, words.zh.csv, which is taken by itself if it
    /// is the only one beside nihilo.toml: build/words.csv has all that is to be translated
    #[arg(long, value_name = "CSV")]
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    words: Option<Table>,
}

impl View {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let words = Words::beside(&ctx.dir, self.words.as_ref())?;
        if self.page {
            return crate::page::run(&words, ctx);
        }
        if let Found::Machine(m) = Found::load(&ctx.dir)? {
            return machine::run(&m, &words, ctx);
        }
        let project = ctx.project()?;
        // The page of a package speaks the languages of the program alone.
        if let Some((page, whole)) = packaged(&project)?.filter(|_| self.words.is_none()) {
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
            Ok(s) => draft(s, &words, ctx),
            // Errors are worth a page as long as there is a device to show.
            Err(outcome) => {
                let Some(d) = checked(&project).0.design else {
                    remove(&project)?;
                    return Ok(outcome);
                };
                let (text, result, wrong) = drawn(&project, &Scene { found: &outcome.diags, ..nothing(&d) }, &words, None)?;
                let mut diags = outcome.diags;
                diags.extend(wrong);
                Ok(Outcome { text, result, diags, ..outcome })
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
    const NOTHING: &Beside = &Beside { solids: Vec::new(), pieces: std::collections::BTreeMap::new() };
    Scene {
        design: d,
        layout: None,
        rows: false,
        enclosure: None,
        around: NOTHING,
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
fn draft(mut s: Sound, words: &Words, ctx: &mut Context) -> Done {
    let mut k = Known::new(&s.design);
    k.simulate_draft(&s, &mut ctx.watch());
    k.lay_out(&s, &LayoutOptions::default(), &mut ctx.watch());
    s.answered(&k.runs, k.physics.is_some());
    let moves = page::moving(&s, &mut k.found, ctx)?;
    if ctx.cancelled() {
        return Err(Diag::error("T011", "interrupted").into());
    }
    let (text, result, wrong) = drawn(&s.project, &k.scene(&s.design, &s.remarks(&k.found), false), words, moves.as_ref())?;
    k.found.extend(wrong);
    Ok(Outcome { text, result, ..s.outcome(k.found) })
}

/// The page of a device with all its runs, and what is wrong with how `p` wants it arranged. `moves`: what moves in the page itself.
pub fn page(p: Option<&Project>, s: &Scene, judged: Value, words: &Words, moves: Option<&page::Moves>) -> Result<(String, Diags), Diag> {
    let shown = Shown { root: p.map(|p| p.root.as_path()), report: told(s), judged, stand: page::Stand::Done, runs: true };
    let page = page::of_device(words, s, shown, moves)?;
    Ok((page::document(&page, "'none'"), page.wrong))
}

/// Writes the page of a draft. Returns what to tell people and programs, and what is wrong with its arrangement.
pub fn drawn(p: &Project, s: &Scene, words: &Words, moves: Option<&page::Moves>) -> Result<(String, serde_json::Value, Diags), Diags> {
    keep_report(p, Seen::Draft, &told(s));
    let (page, wrong) = page(Some(p), s, verdict::of_device(p), words, moves)?;
    write(p, page.as_bytes())?;
    let missing = data::missing(s);
    let heat = s.physics.map(|p| report::warmest(s.design, p)).unwrap_or_default();
    let text = format!(
        "{heat}build/view.html shows a draft: nothing is verified before `nihilo fab` has made a package\nmissing in it: {}\n",
        if missing.is_empty() { "nothing".to_string() } else { missing.join(", ") }
    );
    Ok((text, json!({ "page": "build/view.html", "package": false, "missing": missing }), wrong))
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
