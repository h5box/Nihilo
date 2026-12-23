//! `nihilo view`: one page for the person who decides whether the device is
//! built. It shows what the stages report and computes nothing about the device
//! that they did not; see "The view" in docs/ARCHITECTURE.md.

mod data;
mod model;
mod pack;
mod runs;
mod shapes;
mod waves;

use crate::check::checked;
use crate::fab::{printed, too_dear};
use crate::package::{DIR, MANIFEST, Manifest, sha256, source_state};
use crate::stages::{Sound, laid_out, sound};
use crate::{Context, Done, Outcome};
use nihilo_fab::LayoutOptions;
use nihilo_ir::*;
use nihilo_lab::Watch;
use nihilo_lang::Project;
use nihilo_mech::{Enclosure, Solid, enclosure};
use nihilo_native::{RunOptions, Session, SessionOptions, build, run_scenario};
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

/// Puts texts in the places of `{{name}}`.
fn fill(template: &str, text: impl Fn(&str) -> String) -> String {
    let mut parts = template.split("{{");
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let (name, rest) = part.split_once("}}").unwrap_or((part, ""));
        out.push_str(&text(name));
        out.push_str(rest);
    }
    out
}

fn escaped(text: &str) -> String {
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
    let rows = [
        (
            "Cost of one device 单台成本",
            f.cost.as_ref().map(|c| format!("{:.2} USD{}", c.each_usd, limit(c.limit_usd.map(|l| format!("{l:.2} USD"))))),
        ),
        ("Outer size 外形尺寸", Some(format!("{}{}", mm(f.size.mm), limit(f.size.limit_mm.map(mm))))),
        ("Promises kept 兑现的承诺", f.promises.as_ref().map(share)),
        ("Attacks survived 经受住的攻击", f.attacks.as_ref().map(share)),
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
    RunOptions { waves: runs::wires(d).iter().map(|w| w.net).collect(), frames_every: Some(LOOK_EVERY) }
}

// ---------------------------------------------------------------------------

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct View {}

impl View {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let project = ctx.project()?;
        if let Some(page) = packaged(&project)? {
            write(&project, &page)?;
            let text = "build/view.html shows the package in build/fab\n".to_string();
            return Ok(Outcome {
                text,
                result: json!({ "page": "build/view.html", "package": true, "missing": [] }),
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

/// The page of a complete package that was made from the present source.
fn packaged(p: &Project) -> Result<Option<Vec<u8>>, Diags> {
    let dir = p.build_dir().join(DIR);
    let read = |name: &str| std::fs::read(dir.join(name)).ok();
    let Some(m) = read(MANIFEST).and_then(|b| serde_json::from_slice::<Manifest>(&b).ok()) else { return Ok(None) };
    let whole = || m.files.iter().all(|f| read(&f.path).is_some_and(|b| sha256(&b) == f.sha256));
    if m.source != source_state(p)? || !m.files.iter().any(|f| f.path == IN_PACKAGE) || !whole() {
        return Ok(None);
    }
    Ok(read(IN_PACKAGE))
}

fn nothing(d: &Design) -> Scene<'_> {
    const NONE: &Diags = &Diags(Vec::new());
    Scene {
        design: d,
        layout: None,
        enclosure: None,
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

/// Whatever the quick stages find out about the present source. A stage that
/// fails leaves a gap, and the page says so.
fn draft(s: Sound, w: &mut Watch) -> Done {
    let d = &s.design;
    let mut found = Diags::default();
    let runs = played(&s, &mut found, w);
    found.extend(nihilo_native::findings(d, &runs));
    let layout = take(laid_out(&s, &LayoutOptions::default(), w), &mut found);
    let (mut printed_parts, mut physics, mut cost) = (None, None, None);
    if let Some(l) = &layout {
        w.say("checking the board");
        found.extend(nihilo_fab::drc(d, l));
        printed_parts = take(enclosure(d, l), &mut found).flatten();
        let plastic: f64 = printed_parts.iter().flat_map(printed).map(Solid::volume).sum();
        cost = Some(nihilo_fab::cost(d, l, plastic / crate::fab::MM3_PER_CM3, d.limits.quantity));
    }
    if !runs.is_empty() {
        let mut p = PhysicsReport { edges: nihilo_physics::edges(d, &runs), ..PhysicsReport::default() };
        if let Some(l) = &layout {
            p.thermal = Some(nihilo_physics::heat(d, l, &nihilo_physics::watts(d, &runs), d.limits.ambient_c.max));
            p.rails = nihilo_physics::rail_drop(d, l, &nihilo_physics::supply_amps(d, &runs));
            p.emissions = nihilo_physics::emissions(d, l, &runs);
        }
        found.extend(nihilo_physics::findings(d, &p));
        physics = Some(p);
    }
    found.extend(Diags(cost.iter().filter_map(|c| too_dear(d, c)).collect()));
    if w.cancel.load(Ordering::Relaxed) {
        return Err(Diag::error("T011", "interrupted").into());
    }

    let mut all = s.diags.clone();
    all.extend(found.clone());
    let scene = Scene {
        layout: layout.as_ref(),
        enclosure: printed_parts.as_ref(),
        runs: &runs,
        physics: physics.as_ref(),
        cost: cost.as_ref(),
        found: &all,
        ..nothing(d)
    };
    let (text, result) = drawn(&s.project, &scene)?;
    Ok(Outcome { text, result, ..s.outcome(found) })
}

fn take<T>(r: Result<T, Diags>, found: &mut Diags) -> Option<T> {
    r.map_err(|diags| found.extend(diags)).ok()
}

/// All scenarios with coarse tolerances. A simulation that breaks down does not
/// take away what the others have shown.
fn played(s: &Sound, found: &mut Diags, w: &mut Watch) -> Vec<SimReport> {
    let d = &s.design;
    if d.scenarios.is_empty() {
        let help = "write down what the device must do; `nihilo explain language` shows how";
        found.push(Diag::error("E040", "the device has no scenario, so nothing shows that it works").help(help));
        return Vec::new();
    }
    w.say("building firmware and simulator");
    let Some(image) = take(build(&s.project, d), found) else { return Vec::new() };
    let o = recording(d);
    let run = |sc: &Scenario| {
        let options = SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain };
        let report = Session::start(&image, d, &options).and_then(|mut s| run_scenario(&mut s, d, sc, &o));
        report.map_err(|e| Diags::from(Diag { message: format!("scenario `{}`: {}", sc.name, e.message), ..e }))
    };
    let news = |done, r: &Result<SimReport, Diags>| {
        let r = r.as_ref().ok()?;
        Some(format!("{done}/{}: {} {}", d.scenarios.len(), r.scenario, if r.passed { "passed" } else { "failed" }))
    };
    let runs = take(w.each(&d.scenarios, run, news), found).unwrap_or_default();
    runs.into_iter().filter_map(|r| take(r, found)).collect()
}

/// Writes the page of a draft. Returns what to tell people and programs.
fn drawn(p: &Project, s: &Scene) -> Result<(String, serde_json::Value), Diags> {
    write(p, page(s).as_bytes())?;
    let missing = data::missing(s);
    let text = format!(
        "build/view.html shows a draft: nothing is verified before `nihilo fab` has made a package\nmissing in it: {}\n",
        if missing.is_empty() { "nothing".to_string() } else { missing.join(", ") }
    );
    Ok((text, json!({ "page": "build/view.html", "package": false, "missing": missing })))
}

fn write(p: &Project, page: &[u8]) -> Result<(), Diags> {
    let dir = p.build_dir();
    std::fs::create_dir_all(&dir).map_err(|e| failed(&dir, &e))?;
    std::fs::write(dir.join(PAGE), page).map_err(|e| failed(&dir.join(PAGE), &e))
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
        assert_eq!(page().unwrap(), b"<p>");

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
