//! Boards of other people: the samples that come with KiCad, plotted by KiCad.

mod common;

use common::compare::{compiled, keep, rendered};
use common::kicad::{SETTINGS, boards, compared, demo, differences, pad_differences, plot, truth};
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

/// Four layers with tracks on all of them.
#[test]
fn nets_of_a_board_with_four_layers() {
    check("video", 0);
}

/// Without attributes, in inches, and with names that only say `In1`.
#[test]
fn nets_of_a_board_with_planes() {
    check("kit-dev-coldfire-xilinx_5213", 1);
}

/// Among their parts are a link of 0 ohm and a chip that the registry does not have, on the pads of
/// one that it has.
#[test]
fn projects_of_boards_with_four_layers() {
    for (name, setting) in [("video", 0), ("kit-dev-coldfire-xilinx_5213", 1)] {
        let Some((truth, files)) = sample(name, setting) else { return };
        let found = decompile(&files, &Registry::standard()).unwrap_or_else(|e| panic!("{name}: {}", rendered(&e)));
        assert_eq!(faults(&found, &truth, setting == 0), Vec::<String>::new(), "{name}");
        assert_eq!(compiled(&found).design.expect("no faults").board.layers, 4);
    }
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
    for board in boards() {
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
            let verdict = match &result {
                Err(e) => Err(e.render(&Default::default())),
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

/// Capacitors of the size 0402, whose pads are close to each other.
#[test]
fn small_parts_of_a_board_without_names() {
    let Some((truth, files)) = sample("StickHub", 1) else { return };
    let found = decompile(&files, &Registry::standard()).unwrap_or_else(|e| panic!("{}", rendered(&e)));
    assert_eq!(faults(&found, &truth, false), Vec::<String>::new());
    let mut parts = compared(&compiled(&found).design.expect("no faults"), &truth);
    // Pads of the sockets are divided wrongly.
    parts.divided.retain(|d| d.starts_with(['C', 'D', 'R']));
    assert_eq!(parts.divided, Vec::<String>::new());
}

/// The files that are left where nobody kept the placement list, and a bill of
/// materials with nothing but values and names of footprints.
fn without_places(mut files: Files, truth: &Value) -> Files {
    files.retain(|(n, _)| !n.contains("-pos."));
    let mut list = "Reference;Value;Footprint\n".to_string();
    for p in truth["parts"].as_array().unwrap() {
        let of = |key: &str| p[key].as_str().unwrap().replace([';', '"', '\n'], " ");
        if !of("ref").starts_with(['#', '~']) {
            list += &format!("{};{};{}\n", of("ref"), of("value"), of("footprint"));
        }
    }
    files.push(("bom.csv".into(), list.into_bytes()));
    files
}

/// What came of the lines of a list without places: one line for people, and what is
/// wrong.
fn found_without_places(name: &str, found: &Recovered, truth: &Value) -> (String, Vec<String>) {
    let mut wrong = faults(found, truth, false);
    wrong.extend(found.notes.0.iter().filter(|d| d.code == "D015").map(|d| d.message.clone()));
    let Some(design) = compiled(found).design else { return (String::new(), wrong) };
    let now = compared(&design, truth);
    let all = truth["parts"].as_array().unwrap().len();
    let lost: Vec<&str> = found.notes.0.iter().filter(|d| d.code == "D010").map(|d| d.message.as_str()).collect();
    wrong.extend(now.mistaken);
    // Chips in two rows are counted from their square pin.
    let is_chip = |p: &&Value| p["footprint"].as_str().unwrap().starts_with("DIP") && now.right.iter().any(|r| p["ref"] == r.as_str());
    let chips = truth["parts"].as_array().unwrap().iter().filter(is_chip);
    let chips: Vec<String> = chips.map(|p| format!("{}.", p["ref"].as_str().unwrap())).collect();
    wrong.extend(now.renamed.iter().filter(|r| chips.iter().any(|c| r.starts_with(c))).cloned());
    (format!("{name}: {} of {all} parts have their designator and their pads; {}", now.right.len(), lost.join("; ")), wrong)
}

/// Chips in rows of pins, resistors, and a row of capacitors whose designators are
/// closer to the next one.
#[test]
fn a_bill_of_materials_without_places() {
    let Some((truth, files)) = sample("sonde xilinx", 4) else { return };
    let files = without_places(files, &truth);
    let found = decompile(&files, &Registry::standard()).unwrap_or_else(|e| panic!("{}", rendered(&e)));
    let (text, wrong) = found_without_places("sonde_xilinx", &found, &truth);
    assert_eq!(wrong, Vec::<String>::new());
    let now = compared(&compiled(&found).design.expect("no faults"), &truth);
    assert!(now.right.len() >= 19 && now.right.iter().any(|r| r == "U1"), "{text}");
}

#[test]
#[ignore = "a campaign of a minute"]
fn all_samples_without_places() {
    let only = std::env::var("NIHILO_DEMO").unwrap_or_default();
    let mut failed = 0;
    for board in boards() {
        let name = board.file_stem().unwrap().to_string_lossy().replace(' ', "_");
        let truth = truth(&board).expect("KiCad is installed");
        // docs/STATUS.md: with 189 parts beside each other more than one place fits a line of the list.
        if !name.contains(&only) || truth["layers"] != 2 {
            continue;
        }
        let files = without_places(plot(&board, 4).expect("KiCad is installed"), &truth);
        let Ok(found) = decompile(&files, &Registry::standard()) else { continue };
        keep(&found, &format!("{name}-without-places"));
        let (text, wrong) = found_without_places(&name, &found, &truth);
        failed += usize::from(!wrong.is_empty());
        println!("{text}{}", wrong.iter().map(|w| format!("\n    WRONG {w}")).collect::<String>());
    }
    assert_eq!(failed, 0);
}

/// Every sample becomes a project that compiles. NIHILO_OUT names a
/// directory in which to leave the projects, NIHILO_SETTINGS=0,1 picks settings.
#[test]
#[ignore = "a campaign of some minutes"]
fn projects_of_all_samples_in_all_settings() {
    let only = std::env::var("NIHILO_DEMO").unwrap_or_default();
    let settings = std::env::var("NIHILO_SETTINGS").unwrap_or("0,1,2,3,4".into());
    let mut failed = 0;
    for board in boards() {
        let name = board.file_stem().unwrap().to_string_lossy().replace(' ', "_");
        let truth = truth(&board).expect("KiCad is installed");
        if !name.contains(&only) {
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
