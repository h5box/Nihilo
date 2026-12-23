//! Boards of other people: the samples that come with KiCad, plotted by KiCad.

mod common;

use common::compare::{compiled, keep, rendered};
use common::kicad::{SETTINGS, compared, demo, demos, differences, pad_differences, plot, truth};
use nihilo_decompile::{Board, Recovered, decompile};
use nihilo_ir::Severity;
use nihilo_lang::Registry;
use serde_json::Value;
use std::time::Instant;

type Files = Vec<(String, Vec<u8>)>;

/// What KiCad knows of a sample, and the files that it plots.
fn sample(name: &str, setting: usize) -> Option<(Value, Files)> {
    let found = demo(name).and_then(|b| Some((truth(&b)?, plot(&b, setting)?)));
    if found.is_none() {
        println!("KiCad or its samples are not installed: nothing compared");
    }
    found
}

fn check(name: &str, setting: usize) {
    let Some((truth, files)) = sample(name, setting) else { return };
    let (found, notes) = Board::read(&files).unwrap_or_else(|e| panic!("{name}: {}", rendered(&e)));
    let wrong = differences(&found, &truth);
    assert!(wrong.is_empty(), "{name}, {}: {}\n{}", SETTINGS[setting].0, wrong.join("\n"), rendered(&notes));
}

#[test]
fn nets_of_a_board_with_pours() {
    check("StickHub", 0);
}

#[test]
fn nets_of_a_board_in_inches() {
    check("pic_programmer", 1);
}

/// The files do not say which pads belong together, only where the parts are.
#[test]
fn parts_of_a_board_without_names() {
    let Some((truth, files)) = sample("ecc83-pp", 1) else { return };
    let found = decompile(&files, &Registry::standard()).unwrap_or_else(|e| panic!("{}", rendered(&e)));
    assert_eq!(faults(&found, &truth, false), Vec::<String>::new());
    let parts = compared(&compiled(&found).design.expect("no faults"), &truth);
    assert_eq!(parts.divided, Vec::<String>::new());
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

/// What is wrong with a project made from a sample: it has to compile and say what the
/// copper says. If the files name the parts and the pads, so does the source.
fn faults(found: &Recovered, truth: &Value, named: bool) -> Vec<String> {
    let new = compiled(found);
    let mut out: Vec<String> =
        new.diags.0.iter().filter(|d| d.severity == Severity::Error).map(|d| format!("{} {} {:?}", d.code, d.message, d.span)).collect();
    out.extend(found.notes.0.iter().filter(|d| d.code == "D018" || d.is_error()).map(|d| format!("{} {}", d.code, d.message)));
    let Some(design) = new.design else { return out };
    let now = compared(&design, truth);
    out.extend(now.wrong);
    if named {
        out.extend(now.renamed);
        out.extend(now.divided.iter().cloned());
    }
    let all = now.whole + now.divided.len();
    println!("    {} of {all} parts have the pads they had, {} became two; {} pads are elsewhere", now.whole, now.two_sided, now.gone);
    for d in now.divided.iter().take(12) {
        println!("        {d}");
    }
    out
}

/// Every two-layer sample becomes a project that compiles. NIHILO_OUT names a
/// directory in which to leave the projects, NIHILO_SETTINGS=0,1 picks settings.
#[test]
#[ignore = "a campaign of some minutes"]
fn projects_of_all_samples_in_all_settings() {
    let only = std::env::var("NIHILO_DEMO").unwrap_or_default();
    let settings = std::env::var("NIHILO_SETTINGS").unwrap_or("0,1,2,3,4".into());
    let mut failed = 0;
    for board in demos() {
        let name = board.file_stem().unwrap().to_string_lossy().replace(' ', "_");
        let truth = truth(&board).expect("KiCad is installed");
        if !name.contains(&only) || truth["layers"] != 2 {
            continue;
        }
        for (i, setting) in SETTINGS.iter().enumerate().filter(|(i, _)| settings.contains(&i.to_string())) {
            let files = plot(&board, i).expect("KiCad is installed");
            let start = Instant::now();
            let found = decompile(&files, &Registry::standard());
            let took = start.elapsed().as_millis();
            let found = match found {
                Ok(f) => f,
                Err(e) => {
                    // Copper alone, unless the files name what the mask covers.
                    let covered = truth["pads"].as_array().unwrap().iter().all(|p| p["open"] == false);
                    let right = covered && e.0.iter().any(|d| d.code == "D021");
                    failed += usize::from(!right);
                    println!("{name} {}: {took} ms, {} {}", setting.0, if right { "rightly refused:" } else { "REFUSED" }, rendered(&e));
                    continue;
                }
            };
            let named = files.iter().any(|(_, data)| data.windows(5).any(|w| w == b"TO.P,"));
            let wrong = faults(&found, &truth, named);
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
