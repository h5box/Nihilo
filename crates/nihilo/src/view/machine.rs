//! The page of a machine, and what is recorded for it.

use super::{escaped, failed, runs};
use crate::check::checked_machine;
use crate::page::{self, Ran};
use crate::quick::chosen;
use crate::sim::{How, Seen, Together, together};
use crate::whole::packaged_page;
use crate::words::Words;
use crate::{Context, Done, Outcome};
use nihilo_ir::machine::{Machine, MachineScenario};
use nihilo_ir::*;
use nihilo_lang::MachineProject;
use serde_json::json;
use std::fmt::Write as _;

pub fn run(project: &MachineProject, words: &Words, ctx: &mut Context) -> Done {
    let file = project.root.join("build/view.html");
    let write = |page: &[u8]| {
        let dir = project.root.join("build");
        std::fs::create_dir_all(&dir).map_err(|e| failed(&dir, &e))?;
        nihilo_lang::replace_file(&file, page).map_err(|e| failed(&file, &e))
    };
    // The page of a package speaks the languages of the program alone.
    if let Some(page) = packaged_page(project)?.filter(|_| words.lang == "en") {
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
        if file.exists() {
            std::fs::remove_file(&file).map_err(|e| failed(&file, &e))?;
        }
        out.text = "a machine with errors has no page\n".into();
        return Ok(out);
    };
    let all: Vec<&MachineScenario> = m.scenarios.iter().collect();
    let large = chosen(m, &all, false)?;
    let scenarios: Vec<&MachineScenario> = all.iter().zip(&large).filter(|(_, large)| !**large).map(|(sc, _)| *sc).collect();
    let ran = if scenarios.is_empty() {
        None
    } else {
        match together(
            &project.root,
            &c,
            m,
            &scenarios,
            Seen::Told,
            How { fidelity: Some(Fidelity::Fast), loads: false, whole: false },
            ctx,
        )? {
            Ok(ran) => Some(ran),
            Err(diags) => {
                out.diags.extend(diags);
                return Ok(out);
            }
        }
    };
    let shown = shown(m, ran.as_ref(), &doubts, false);
    let (page, drawn) = match page::machine(project, words, true, shown, ctx)? {
        Ok((page, more)) => {
            // What `check` says stands there already.
            let known: Vec<String> = out.diags.0.iter().map(|d| d.message.clone()).collect();
            out.diags.extend(Diags(more.diags.0.into_iter().filter(|d| !known.contains(&d.message)).collect()));
            (page, more.text)
        }
        Err(refused) => return Ok(refused),
    };
    write(page::document(&page, "'none'").as_bytes())?;
    out.text = "build/view.html shows a draft: nothing is verified before `nihilo fab` has made a package\n".into();
    let left: Vec<&str> = all.iter().zip(&large).filter(|(_, large)| **large).map(|(sc, _)| sc.name.as_str()).collect();
    if !left.is_empty() {
        let _ = writeln!(out.text, "not recorded, for in full that takes long: {}; `nihilo sim` judges them", left.join(", "));
    }
    out.text += &drawn;
    if let Some(ran) = ran {
        out.diags.extend(ran.diags);
    }
    out.result = json!({ "page": "build/view.html", "package": false, "not_recorded": left });
    Ok(out)
}

/// The page inside a package, with nothing in it that depends on the computer.
pub fn page(
    project: &MachineProject,
    m: &Machine,
    ran: &Together,
    doubts: &[String],
    ctx: &mut Context,
) -> Result<Result<String, Outcome>, Diags> {
    let made = page::machine(project, &Words::english(), false, shown(m, Some(ran), doubts, true), ctx)?;
    Ok(made.map(|(page, _)| page::document(&page, "'none'")))
}

fn shown(m: &Machine, ran: Option<&Together>, doubts: &[String], package: bool) -> Ran {
    let played = ran.map(|ran| json!(runs::played_by(m, &ran.design, &ran.runs, &ran.more, &ran.films)));
    Ran { played, doubts: doubts.to_vec(), package, still: still(m, ran, doubts, package) }
}

/// What the page says to whoever opens it without scripts.
fn still(m: &Machine, ran: Option<&Together>, doubts: &[String], package: bool) -> String {
    let state = match package {
        true => "Played with the source of this package. 由本生产包的源码仿真得出。",
        false => "A draft: not ready to be ordered. 草稿：还不能下单。",
    };
    let mut out =
        format!("<h1>{} {}</h1><p>{}</p><p><strong>{state}</strong></p>", escaped(&m.name), escaped(&m.version), escaped(&m.brief));
    if !doubts.is_empty() {
        out += "<h2>Nobody can tell whether a stop cuts 无法确定停机是否切断</h2><ul>";
        doubts.iter().for_each(|text| out.extend(["<li>", &escaped(text), "</li>"]));
        out += "</ul>";
    }
    out += "<table>";
    for (r, more) in ran.iter().flat_map(|ran| ran.runs.iter().zip(&ran.more)) {
        let how = match (r.passed, more.open.is_empty()) {
            (false, _) => "failed 未通过",
            (true, false) => "not judged 未能判定",
            (true, true) => "passed 通过",
        };
        let _ = write!(out, "<tr><th>{}</th><td>{how}</td></tr>", escaped(&r.scenario));
    }
    out + "</table><p>Open this file in a browser that runs scripts to see everything. 请用允许运行脚本的浏览器打开本文件，以查看全部内容。</p>"
}
