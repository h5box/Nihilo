//! Boards of other people: the samples that come with KiCad, plotted by KiCad.

mod common;

use common::kicad::{SETTINGS, demo, demos, differences, pad_differences, plot, truth};
use nihilo_decompile::Board;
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
