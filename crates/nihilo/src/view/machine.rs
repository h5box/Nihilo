//! The page of a machine: its scenarios as films, and what was expected of them.

use super::{escaped, failed};
use crate::check::checked_machine;
use crate::sim::{Moved, Together, together};
use crate::whole::packaged_page;
use crate::{Context, Done, Outcome};
use nihilo_ir::machine::{Machine, MachineScenario};
use nihilo_ir::*;
use nihilo_lang::MachineProject;
use nihilo_motion::film::{Film, PLAYER, STYLE};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

const HTML: &str = include_str!("../../view/machine.html");
/// Puts a player into every place that waits for one, sharing each link's skins from the first film.
const START: &str = r#"
document.documentElement.lang = { en: "en-US", zh: "zh-CN" }[filmLanguage()];
const films = JSON.parse(document.getElementById("data").textContent);
const skins = films[0]?.links.map((l) => l.skins) ?? [];
films.forEach((film, i) => {
  if (i > 0) film.links.forEach((link, j) => { if (!link.skins.length && skins[j]?.length) link.skins = skins[j]; });
  document.getElementById(`film-${i}`).replaceChildren(filmPlayer(film).node);
});
"#;

pub fn run(project: &MachineProject, ctx: &mut Context) -> Done {
    let write = |page: &[u8]| {
        let (dir, file) = (project.root.join("build"), project.root.join("build/view.html"));
        std::fs::create_dir_all(&dir).map_err(|e| failed(&dir, &e))?;
        std::fs::write(&file, page).map_err(|e| failed(&file, &e))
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
    let scenarios: Vec<&MachineScenario> = m.scenarios.iter().collect();
    let ran = match together(&project.root, &c, m, &scenarios, &[], false, Some(Fidelity::Fast), false, ctx)? {
        Ok(ran) => ran,
        Err(diags) => {
            out.diags.extend(diags);
            return Ok(out);
        }
    };
    write(page(m, &ran, &doubts, false).as_bytes())?;
    out.diags.extend(ran.diags);
    out.text = "build/view.html shows a draft: nothing is verified before `nihilo fab` has made a package\n".into();
    out.result = json!({ "page": "build/view.html", "package": false });
    Ok(out)
}

/// A word in both languages; the page shows one of them.
fn both(en: &str, zh: &str) -> String {
    format!("<span class=\"en\">{en}</span><span class=\"zh\" lang=\"zh-CN\">{zh}</span>")
}

/// The page as one file that needs nothing else.
/// `doubts`: stops that nobody has proved.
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
        let title = both("A stop is not proved", "有停机未被证明");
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
    let data = serde_json::to_string(&nihilo_motion::film::pack(&films)).expect("a film is plain data").replace('<', "\\u003c");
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hits::Hits;
    use crate::sim::with_boards;
    use nihilo_ir::math::Exact as _;
    use nihilo_motion::machine::Moving;
    use std::path::Path;

    #[test]
    fn arm6_dressed_page_is_below_8_mb() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/arm6");
        let nihilo_lang::Found::Machine(project) = nihilo_lang::Found::load(&root).unwrap() else {
            panic!("examples/arm6 should be a machine");
        };
        let c = nihilo_lang::compile_machine(&project);
        let m = c.machine.as_ref().expect("examples/arm6 compiles");
        let (moving, _) = Moving::new(m, |_| None);
        let hits = Hits::with_skins(m, &moving, c.bodies.as_ref());
        let bodies = &moving.bodies;
        let pose = bodies.poses(&bodies.at_start());
        let still = with_boards(m, &moving, hits.skins(), Film::new(bodies, 1.0, std::slice::from_ref(&pose)));

        let mut runs = Vec::new();
        let mut more = Vec::new();
        let mut films = Vec::new();
        for sc in &m.scenarios {
            let frames = ((sc.duration / 0.01).ceil() as usize).max(1);
            let mut pictures = Vec::with_capacity(frames);
            for i in 0..frames {
                let mut q = bodies.at_start();
                for (k, v) in q.iter_mut().enumerate() {
                    *v = 0.2 * ((i as f64 * 0.05) + k as f64).sin_();
                }
                pictures.push(bodies.poses(&q));
            }
            let film = with_boards(m, &moving, hits.skins(), Film::new(bodies, 0.01, &pictures));
            runs.push(SimReport {
                scenario: sc.name.clone(),
                fidelity: Fidelity::Fast,
                passed: true,
                seconds: sc.duration,
                host_seconds: 0.0,
                checks: Vec::new(),
                nodes: Vec::new(),
            });
            more.push(Moved::default());
            films.push(film);
        }
        let ran = Together { design: Design::default(), runs, more, tables: Vec::new(), films, still, diags: Diags::default() };
        let html = page(m, &ran, &[], false);
        let tag = "<script type=\"application/json\" id=\"data\">";
        let start = html.find(tag).unwrap() + tag.len();
        let end = html[start..].find("</script>").unwrap() + start;
        let parsed: serde_json::Value = serde_json::from_str(&html[start..end]).unwrap();
        let out_films = parsed.as_array().unwrap();
        assert_eq!(out_films.len(), m.scenarios.len());
        let first_links = out_films[0]["links"].as_array().unwrap();
        let mut total_skins = 0usize;
        let mut total_tris = 0usize;
        for link in first_links {
            let link_skins = link["skins"].as_array().unwrap();
            total_skins += link_skins.len();
            for s in link_skins {
                let colour = s["colour"].as_str().unwrap();
                assert!(
                    colour.len() == 7 && colour.starts_with('#') && colour[1..].bytes().all(|b| b.is_ascii_hexdigit()),
                    "invalid skin colour {colour:?} on link {}",
                    link["name"]
                );
                assert!(!s["corners"].as_array().unwrap().is_empty());
                let tris = s["triangles"].as_array().unwrap().len();
                assert!(tris > 0 && tris % 3 == 0);
                total_tris += tris / 3;
            }
        }
        println!("arm6 view.html: {} bytes ({total_skins} skins, {total_tris} triangles)", html.len());

        for name in ["base", "turret", "upper", "fore", "nod", "aside"] {
            let link = first_links.iter().find(|l| l["name"] == name).unwrap();
            assert!(!link["skins"].as_array().unwrap().is_empty(), "body link `{name}` should be dressed");
        }
        let grip = first_links.iter().find(|l| l["name"] == "grip").unwrap();
        assert!(grip["skins"].as_array().unwrap().is_empty(), "grip has no body and should stay bare");
        for film in &out_films[1..] {
            for link in film["links"].as_array().unwrap() {
                assert!(link["skins"].as_array().unwrap().is_empty(), "skins must not repeat per film");
            }
        }
        assert!(html.len() < 8_000_000, "examples/arm6 view.html is {} bytes (>= 8 MB)", html.len());
    }
}
