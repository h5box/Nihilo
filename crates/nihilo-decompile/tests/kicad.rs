//! Boards of other people: the samples that come with KiCad, plotted by KiCad.

mod common;

use common::compare::{compiled, keep, rendered};
use common::kicad::{SETTINGS, demo, demos, differences, pad_differences, plot, truth};
use nihilo_decompile::{Board, Recovered, decompile};
use nihilo_ir::Severity;
use nihilo_lang::Registry;
use serde_json::Value;
use std::collections::BTreeSet;
use std::time::Instant;

fn check(name: &str, setting: usize) {
    let Some((board, truth, files)) = demo(name).and_then(|b| Some((truth(&b)?, plot(&b, setting)?)).map(|(t, f)| (b, t, f))) else {
        println!("KiCad or its samples are not installed: nothing compared");
        return;
    };
    let (found, notes) = Board::read(&files).unwrap_or_else(|e| panic!("{}: {}", board.display(), e.render(&Default::default())));
    let wrong = differences(&found, &truth);
    assert!(wrong.is_empty(), "{name}, {}: {}\n{}", SETTINGS[setting].0, wrong.join("\n"), notes.render(&Default::default()));
}

#[test]
fn nets_of_a_board_with_pours() {
    check("StickHub", 0);
}

#[test]
fn nets_of_a_board_in_inches() {
    check("pic_programmer", 1);
}

#[test]
#[ignore = "a campaign of some minutes"]
fn nets_of_all_samples_in_all_settings() {
    let mut failed = 0;
    let only = std::env::var("NIHILO_DEMO").unwrap_or_default();
    for board in demos() {
        let name = board.file_stem().unwrap().to_string_lossy().into_owned();
        if !name.contains(&only) {
            continue;
        }
        let truth = truth(&board).expect("KiCad is installed");
        for (i, setting) in SETTINGS.iter().enumerate() {
            let files = plot(&board, i).expect("KiCad is installed");
            let start = Instant::now();
            let result = Board::read(&files);
            let took = start.elapsed().as_millis();
            let two = truth["layers"] == 2;
            let verdict = match &result {
                Err(e) if !two && e.0.iter().any(|d| d.code == "D005") => Ok("refused, as it should".to_string()),
                Err(e) => Err(e.render(&Default::default())),
                Ok(_) if !two => Err("not refused".to_string()),
                Ok((b, _)) => match differences(b, &truth) {
                    w if w.is_empty() => {
                        let pads = pad_differences(b, &truth);
                        let few = pads[..pads.len().min(20)].join("\n        ");
                        Ok(format!("{} pads agree; places: {}\n        {few}", truth["pads"].as_array().unwrap().len(), pads.len()))
                    }
                    w => Err(format!("{} pads\n    {}", w.len(), w[..w.len().min(12)].join("\n    "))),
                },
            };
            failed += usize::from(verdict.is_err());
            println!("{name} {}: {took} ms, {}", setting.0, verdict.unwrap_or_else(|e| format!("WRONG {e}")));
        }
    }
    assert_eq!(failed, 0);
}

/// What is wrong with a project made from a sample: it has to compile, say what the
/// copper says, and have as many parts as the board.
fn faults(found: &Recovered, truth: &Value) -> Vec<String> {
    let new = compiled(found);
    let mut out: Vec<String> =
        new.diags.0.iter().filter(|d| d.severity == Severity::Error).map(|d| format!("{} {} {:?}", d.code, d.message, d.span)).collect();
    out.extend(found.notes.0.iter().filter(|d| d.code == "D018" || d.is_error()).map(|d| format!("{} {}", d.code, d.message)));
    let Some(design) = new.design else { return out };
    let refs: BTreeSet<&str> =
        truth["pads"].as_array().unwrap().iter().filter(|p| p["plated"] != false).filter_map(|p| p["ref"].as_str()).collect();
    let real = common::layout::real(&design).iter().filter(|p| design.parts[**p].inferred.is_none()).count();
    if real != refs.len() {
        out.push(format!("{} parts instead of {}", real, refs.len()));
    }
    out
}

/// Every two-layer sample becomes a project that compiles. NIHILO_OUT names a
/// directory in which to leave the projects.
#[test]
#[ignore = "a campaign of some minutes"]
fn projects_of_all_samples_in_all_settings() {
    let only = std::env::var("NIHILO_DEMO").unwrap_or_default();
    let mut failed = 0;
    for board in demos() {
        let name = board.file_stem().unwrap().to_string_lossy().replace(' ', "_");
        let truth = truth(&board).expect("KiCad is installed");
        if !name.contains(&only) || truth["layers"] != 2 {
            continue;
        }
        for (i, setting) in SETTINGS.iter().enumerate() {
            let files = plot(&board, i).expect("KiCad is installed");
            let start = Instant::now();
            let found = decompile(&files, &Registry::standard()).unwrap_or_else(|e| panic!("{name}: {}", rendered(&e)));
            let took = start.elapsed().as_millis();
            let wrong = faults(&found, &truth);
            failed += usize::from(!wrong.is_empty());
            println!(
                "{name} {}: {took} ms, {}",
                setting.0,
                if wrong.is_empty() { "right".into() } else { wrong[..wrong.len().min(8)].join("\n    ") }
            );
            keep(&found, &format!("{name}-{}", setting.0));
        }
    }
    assert_eq!(failed, 0);
}
