//! The page of a machine: its scenarios as films, and what was expected of them.

use super::{escaped, failed};
use crate::check::checked_machine;
use crate::sim::{Moved, Together, together};
use crate::whole::packaged_page;
use crate::{Context, Done, Outcome};
use nihilo_ir::machine::{Machine, MachineScenario};
use nihilo_ir::*;
use nihilo_lang::{CompiledMachine, MachineProject};
use nihilo_motion::film::{Film, PLAYER, STYLE};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

const HTML: &str = include_str!("../../view/machine.html");
/// Puts a player into every place that waits for one.
const START: &str = r#"
document.documentElement.lang = { en: "en-US", zh: "zh-CN" }[filmLanguage()];
const { shapes, films } = JSON.parse(document.getElementById("data").textContent);
films.forEach((film, i) => document.getElementById(`film-${i}`).replaceChildren(filmPlayer({ ...film, shapes }).node));
"#;

pub fn run(project: &MachineProject, ctx: &mut Context) -> Done {
    let write = |page: &[u8]| {
        let (dir, file) = (project.root.join("build"), project.root.join("build/view.html"));
        std::fs::create_dir_all(&dir).map_err(|e| failed(&dir, &e))?;
        nihilo_lang::replace_file(&file, page).map_err(|e| failed(&file, &e))
    };
    if let Some(page) = packaged_page(project)? {
        write(&page)?;
        let result = json!({ "page": "build/view.html", "package": true });
        return Ok(Outcome { text: "build/view.html shows the package in build/fab\n".into(), result, ..Outcome::default() });
    }
    let (c, mut diags) = checked_machine(project, false, ctx.progress)?;
    diags.0.retain(|x| x.severity > Severity::Note || x.code == "E012");
    let mut out = Outcome { diags, sources: c.sources.clone(), ..Outcome::default() };
    let doubts = crate::whole::doubts(&out.diags);
    let Some(m) = c.machine.as_ref().filter(|_| !out.diags.has_errors()) else {
        // An old page would be taken for new.
        let file = project.root.join("build/view.html");
        if file.exists() {
            std::fs::remove_file(&file).map_err(|e| failed(&file, &e))?;
        }
        out.text = "a machine with errors has no page\n".into();
        return Ok(out);
    };
    let ran = match draft(project, &c, m, &doubts, ctx)? {
        Ok(ran) => ran,
        Err(diags) => {
            out.diags.extend(diags);
            return Ok(out);
        }
    };
    write(ran.page.as_bytes())?;
    out.text = "build/view.html shows a draft: nothing is verified before `nihilo fab` has made a package\n".into();
    out.text += &ran.told;
    out.diags.extend(ran.diags);
    out.result = json!({ "page": "build/view.html", "package": false });
    Ok(out)
}

pub struct Draft {
    pub page: String,
    /// What it does not draw as it is, for people.
    told: String,
    diags: Diags,
}

/// Plays all scenarios for the page. The inner `Err` is what the machine itself has against that.
pub fn draft(
    project: &MachineProject,
    c: &CompiledMachine,
    m: &Machine,
    doubts: &[String],
    ctx: &mut Context,
) -> Result<Result<Draft, Diags>, Diags> {
    let scenarios: Vec<&MachineScenario> = m.scenarios.iter().collect();
    let ran = together(&project.root, c, m, &scenarios, &[], false, Some(Fidelity::Fast), false, ctx)?;
    Ok(ran.map(|ran| Draft { page: page(m, &ran, doubts, false), told: ran.dressed.told(), diags: ran.diags }))
}

/// A word in both languages; the page shows one of them.
fn both(en: &str, zh: &str) -> String {
    format!("<span class=\"en\">{en}</span><span class=\"zh\" lang=\"zh-CN\">{zh}</span>")
}

/// The page as one file that needs nothing else.
/// `doubts`: stops of which nobody can tell whether they cut.
pub fn page(m: &Machine, ran: &Together, doubts: &[String], package: bool) -> String {
    let script = format!("{PLAYER}{START}");
    let hash = base64::encode(&Sha256::digest(&script));
    // Nothing is fetched, and nothing runs but what is written here.
    let policy = format!(
        "default-src 'none'; img-src data:; style-src 'unsafe-inline'; script-src 'sha256-{hash}'; base-uri 'none'; form-action 'none'"
    );
    let mut films: Vec<&Film> = Vec::new();
    let mut body = String::new();
    if !doubts.is_empty() {
        let title = both("Nobody can tell whether a stop cuts", "无法确定停机是否切断");
        let _ = writeln!(body, "<section>\n<h2>{title}</h2>\n<ul class=\"bad\">");
        doubts.iter().for_each(|text| body.extend(["<li>", &escaped(text), "</li>\n"]));
        body += "</ul>\n</section>\n";
    }
    let mut player = |film, body: &mut String| {
        let _ = writeln!(body, "<div id=\"film-{}\"></div>", films.len());
        films.push(film);
    };
    for ((r, more), film) in ran.runs.iter().zip(&ran.more).zip(&ran.films) {
        let _ = writeln!(body, "<section>\n<h2>{} {}</h2>", escaped(&r.scenario), verdict(r, more));
        if !m.links.is_empty() {
            player(film, &mut body);
        }
        body += &expected(r, more);
        for (part, text) in r.nodes.iter().flat_map(|n| &n.consoles).filter(|(_, text)| !text.is_empty()) {
            let _ = writeln!(body, "<h3>{} {}</h3>\n<pre>{}</pre>", escaped(part), both("received", "收到"), escaped(&excerpt(text)));
        }
        body += "</section>\n";
    }
    if ran.runs.is_empty() && !m.links.is_empty() {
        let _ = writeln!(body, "<section>\n<h2>{}</h2>", both("At rest", "静止"));
        player(&ran.still, &mut body);
        body += "</section>\n";
    }
    body += &units(m);
    let state = match package {
        true => both("Played with the source of this package.", "由本生产包的源码仿真得出。"),
        false => both("A draft: not ready to be ordered.", "草稿：还不能下单。"),
    };
    // Inside a script element only `<` could end it.
    let data = serde_json::to_string(&json!({ "shapes": ran.dressed.shapes, "films": films }))
        .expect("a film is plain data")
        .replace('<', "\\u003c");
    super::fill(HTML, |name| match name {
        "policy" => policy.clone(),
        "title" => format!("{} {}", escaped(&m.name), escaped(&m.version)),
        "brief" => escaped(&m.brief),
        "state" => state.clone(),
        "style" => STYLE.into(),
        "body" => body.clone(),
        "data" => data.clone(),
        "script" => script.clone(),
        _ => String::new(),
    })
}

fn verdict(r: &SimReport, more: &Moved) -> String {
    let (class, text) = match (r.passed, r.checks.is_empty(), more.open.is_empty()) {
        (false, ..) => ("bad", both("failed", "未通过")),
        (true, _, false) => ("open", both("not judged", "未判定")),
        (true, true, _) => ("open", both("expects nothing", "没有预期")),
        (true, false, _) => ("good", both("passed", "通过")),
    };
    format!("<em class=\"{class}\">{text}</em>")
}

fn expected(r: &SimReport, more: &Moved) -> String {
    let wanted = |text: &str| escaped(text.strip_prefix("expect ").unwrap_or(text));
    let mut rows = String::new();
    for c in &r.checks {
        let (class, sign) = if c.passed { ("good", both("held", "符合")) } else { ("bad", both("broken", "不符")) };
        let _ = writeln!(
            rows,
            "<tr><td class=\"{class}\">{sign}</td><td><code>{}</code></td><td>{}</td></tr>",
            wanted(&c.text),
            escaped(&c.measured)
        );
    }
    for (good, text) in &more.cut {
        let (class, sign) = if *good { ("good", both("held", "符合")) } else { ("bad", both("broken", "不符")) };
        let _ = writeln!(rows, "<tr><td class=\"{class}\">{sign}</td><td colspan=\"2\">{}</td></tr>", escaped(text));
    }
    for text in &more.open {
        let _ = writeln!(
            rows,
            "<tr><td class=\"open\">{}</td><td><code>{}</code></td><td></td></tr>",
            both("not judged", "未判定"),
            wanted(text)
        );
    }
    if rows.is_empty() {
        return rows;
    }
    let head = [both("Outcome", "结果"), both("Expected", "预期"), both("Seen", "实际")].map(|h| format!("<th>{h}</th>")).concat();
    format!("<div class=\"wide\"><table class=\"plain\"><thead><tr>{head}</tr></thead><tbody>\n{rows}</tbody></table></div>\n")
}

/// Lines from the end of a terminal; all of them are in build/sim.
const LINES: usize = 40;

fn excerpt(text: &str) -> String {
    let all: Vec<&str> = text.lines().collect();
    let left_out = all.len().saturating_sub(LINES);
    let more = if left_out > 0 { format!(".. {left_out} lines before / 前面还有 {left_out} 行\n") } else { String::new() };
    more + &all[left_out..].join("\n")
}

fn units(m: &Machine) -> String {
    let mut rows = String::new();
    for u in &m.units {
        let on = u.mount.as_ref().map(|(l, _)| m.links[*l].name.as_str()).unwrap_or_default();
        let macros: Vec<String> = u.defines.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let cells = [&u.name, &m.places[u.design], on, &macros.join(" ")].map(|c| format!("<td>{}</td>", escaped(c)));
        let _ = writeln!(rows, "<tr>{}</tr>", cells.concat());
    }
    let head = [both("Unit", "单元"), both("Device", "设备"), both("On", "装在"), both("Macros", "宏")];
    format!(
        "<section>\n<h2>{}</h2>\n<div class=\"wide\"><table class=\"plain\"><thead><tr>{}</tr></thead><tbody>\n{rows}</tbody></table></div>\n</section>\n",
        both("What it is made of", "组成"),
        head.map(|h| format!("<th>{h}</th>")).concat()
    )
}
