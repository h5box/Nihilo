//! The whole way: Nihilo lays a device out and writes the files for the factory, or
//! KiCad does so from our project for it, and the device comes back. What came back
//! can be built like any other.

mod common;

use common::compare::{compiled, difference, keep, keep_files, other_error, other_text, rendered, text};
use common::devices::{design, example, sentinel, source};
use common::kicad::{SETTINGS, plot};
use common::scratch;
use nihilo_fab::{LayoutOptions, factory_files, kicad_project, layout};
use nihilo_ir::{Design, Layout};
use nihilo_lang::Registry;
use std::time::Instant;

type Files = Vec<(String, Vec<u8>)>;

fn laid_out(d: &Design) -> Option<Layout> {
    let l = match layout(d, &LayoutOptions { effort: 1, ..Default::default() }) {
        Ok(l) => Some(l).filter(|l| !factory_files(d, l).is_empty()),
        Err(e) if e.0.iter().any(|d| d.message.contains("not built yet")) => None,
        Err(e) => panic!("{}", rendered(&e)),
    };
    let Some(l) = l else {
        println!("nihilo-fab makes no boards yet: nothing compared");
        return None;
    };
    assert!(l.unrouted.is_empty(), "{:?}", l.unrouted);
    Some(l)
}

/// Reads files back and returns the device, or what differs. NIHILO_OUT names a
/// directory in which to leave the files and the project.
fn back(name: &str, old: &Design, l: &Layout, files: &Files) -> Result<Design, String> {
    keep_files(files, &format!("{name}-files"));
    let found = nihilo_decompile::decompile(files, &Registry::standard()).map_err(|e| rendered(&e))?;
    keep(&found, name);
    let new = compiled(&found);
    let told = || format!("{}\n{}\n{}", text(&found, "hw/main.nhl"), rendered(&found.notes), new.diags.render(&new.sources));
    let design = new.design.as_ref().ok_or_else(told)?;
    match difference(old, l, design).or_else(|| other_text(old, l, design)).or_else(|| other_error(old, design, &[])) {
        Some(what) => Err(format!("{what}\n{}", told())),
        None => Ok(design.clone()),
    }
}

/// Builds the device that came back, and reads the new files too.
fn once_more(name: &str, d: &Design) -> Result<(), String> {
    let l = laid_out(d).expect("there were files the first time");
    back(&format!("{name}-again"), d, &l, &factory_files(d, &l)).map(drop)
}

#[test]
fn the_sentinel() {
    let old = sentinel();
    let Some(l) = laid_out(&old) else { return };
    let new = back("sentinel", &old, &l, &factory_files(&old, &l)).unwrap_or_else(|e| panic!("{e}"));
    once_more("sentinel", &new).unwrap_or_else(|e| panic!("{e}"));
}

/// Texts of a single sign, which could be any line in the files of others.
#[test]
fn signs_beside_a_connector() {
    let source = r#"
use connector/header
use led/indicator
use passive

device Lamp {
    net VIN 5V
    net GND ground
    j: Header4
    j.P1 -- VIN
    j.P2 -- GND
    j.P3 -- VIN
    j.P4 -- GND
    VIN -- r: Res(1k) -- d: Led(green) -- GND
    board {
        size 30mm x 20mm
        text "+" near j.P1
        text "-" near j.P2
        text "1" at 25mm 16mm
    }
}
"#;
    let old = design(source);
    let Some(l) = laid_out(&old) else { return };
    assert_eq!(l.texts.iter().filter(|t| ["+", "-", "1"].contains(&t.text.as_str())).count(), 3, "{:?}", l.texts);
    back("signs", &old, &l, &factory_files(&old, &l)).unwrap_or_else(|e| panic!("{e}"));
}

/// Text beside a part on the solder side comes back as `text "..." near PART` (or `near PART.PIN`),
/// with a D020 note that the exact place on the old board is not kept.
#[test]
fn text_beside_a_part_on_the_solder_side() {
    let source = r#"
use connector/header
use passive

device Under {
    net VIN 5V
    net GND ground
    j: Header4
    j.P1 -- VIN
    j.P2 -- GND
    j.P3 -- VIN
    j.P4 -- GND
    VIN -- r: Res(10k) -- GND
    board {
        size 30mm x 20mm
        place r bottom
        text "BOT" near r
    }
}
"#;
    let old = design(source);
    let Some(l) = laid_out(&old) else { return };
    assert!(l.texts.iter().any(|t| t.text == "BOT" && t.face == nihilo_ir::Face::Bottom), "{:?}", l.texts);
    let files = factory_files(&old, &l);
    let found = nihilo_decompile::decompile(&files, &Registry::standard()).unwrap_or_else(|e| panic!("{}", rendered(&e)));
    assert!(
        !found.notes.0.iter().any(|d| d.code == "D020" && d.severity == nihilo_ir::Severity::Warning),
        "unexpected D020 warning: {}",
        rendered(&found.notes)
    );
    assert!(
        found.notes.0.iter().any(|d| d.code == "D020" && d.severity == nihilo_ir::Severity::Note && d.message.contains("place")),
        "expected D020 note that solder-side place is not kept: {}",
        rendered(&found.notes)
    );
    let new = back("solder-text", &old, &l, &files).unwrap_or_else(|e| panic!("{e}"));
    let on_bottom =
        new.board.texts.iter().any(|t| t.text == "BOT" && matches!(t.place, nihilo_ir::TextPlace::Near { part, .. } if new.is_below(part)));
    assert!(on_bottom, "expected bottom-side text near bottom part, got: {:?}", new.board.texts);
    once_more("solder-text", &new).unwrap_or_else(|e| panic!("{e}"));
}

/// Solder-side contact labels keep their pin (`near PART.PIN`) so a rebuilt board prints them beside
/// the same contact and `nihilo check` (`C017`) judges them.
#[test]
fn contact_labels_on_the_solder_side() {
    let good = r#"
use connector/header
use led/indicator
use passive

device Polar {
    net VIN 5V
    net GND ground
    j: Header4
    j.P1 -- VIN
    j.P2 -- GND
    j.P3 -- VIN
    j.P4 -- GND
    VIN -- r: Res(1k) -- d: Led(green) -- GND
    board {
        size 30mm x 20mm
        place d bottom
        text "+" near d.A
        text "-" near d.K
    }
}
"#;
    let old = design(good);
    let Some(l) = laid_out(&old) else { return };
    assert!(l.texts.iter().any(|t| t.text == "+" && t.face == nihilo_ir::Face::Bottom), "{:?}", l.texts);
    assert!(l.texts.iter().any(|t| t.text == "-" && t.face == nihilo_ir::Face::Bottom), "{:?}", l.texts);
    let files = factory_files(&old, &l);
    let found = nihilo_decompile::decompile(&files, &Registry::standard()).unwrap_or_else(|e| panic!("{}", rendered(&e)));
    assert!(
        found.notes.0.iter().any(|d| d.code == "D020" && d.severity == nihilo_ir::Severity::Note && d.message.contains("place")),
        "expected D020 note that solder-side place is not kept: {}",
        rendered(&found.notes)
    );
    let new = back("solder-pins", &old, &l, &files).unwrap_or_else(|e| panic!("{e}"));
    for (word, want_pin) in [("+", "A"), ("-", "K")] {
        let ok = new.board.texts.iter().any(|t| {
            t.text == word
                && matches!(t.place, nihilo_ir::TextPlace::Near { part, pin: Some(pin) }
                    if new.is_below(part) && new.def(part).pins[pin].name == want_pin)
        });
        assert!(ok, "expected `{word}` near bottom pin {want_pin}, got: {:?}\n{}", new.board.texts, text(&found, "hw/main.nhl"));
    }
    once_more("solder-pins", &new).unwrap_or_else(|e| panic!("{e}"));

    // A wrong contact label ("VCC" beside ground pin d.K) must still trigger C017 after decompile.
    let bad = good.replace("text \"+\" near d.A\n        text \"-\" near d.K", "text \"VCC\" near d.K");
    let old_bad = design(&bad);
    let Some(l_bad) = laid_out(&old_bad) else { return };
    assert!(l_bad.texts.iter().any(|t| t.text == "VCC" && t.face == nihilo_ir::Face::Bottom), "{:?}", l_bad.texts);
    let files_bad = factory_files(&old_bad, &l_bad);
    let found_bad = nihilo_decompile::decompile(&files_bad, &Registry::standard()).unwrap_or_else(|e| panic!("{}", rendered(&e)));
    let new_bad = compiled(&found_bad);
    let design_bad = new_bad.design.as_ref().unwrap_or_else(|| panic!("{}", text(&found_bad, "hw/main.nhl")));
    let diags = nihilo_check::check(design_bad);
    assert!(
        diags.0.iter().any(|d| d.code == "C017"),
        "expected C017 for solder-side \"VCC\" beside ground pin, got: {}\n{}",
        rendered(&diags),
        text(&found_bad, "hw/main.nhl")
    );
}

/// Pins whose names carry punctuation (`"SDO/SA0"`, `"SDx/AH1/Qvar1"`) must come back quoted
/// behind `.`, and nets named after them must be valid identifiers.
#[test]
fn pins_with_punctuation_come_back_quoted() {
    let source = r#"
use connector/header
use imu/lsm6dsv16x
use passive

device QuotedPins {
    net V3V3 3.3V
    net GND ground
    net BUS_SCL
    net BUS_SDA
    net SDO_BUS
    j: Header4
    j.P1 -- V3V3
    j.P2 -- GND
    j.P3 -- BUS_SCL -- r_scl: Res(4.7k) -- V3V3
    j.P4 -- BUS_SDA -- r_sda: Res(4.7k) -- V3V3
    u: Lsm6dsv16x
    u.Vdd_IO -- V3V3
    u.Vdd -- V3V3
    u.CS -- V3V3
    u.GND -- GND
    u.SCL -- BUS_SCL
    u.SDA -- BUS_SDA
    u."SDO/SA0" -- SDO_BUS -- r_lo: Res(10k) -- GND
    SDO_BUS -- r_hi: Res(100k) -- V3V3
    u."SDx/AH1/Qvar1" -- GND
    u."SCx/AH2/Qvar2" -- GND
    board {
        size 34mm x 26mm
        rules { track 0.15mm; clearance 0.15mm; via 0.5mm drill 0.3mm }
        place u bottom
        text "SA0" near u."SDO/SA0"
    }
}
"#;
    let old = design(source);
    let Some(l) = laid_out(&old) else { return };
    let files = factory_files(&old, &l);
    let found = nihilo_decompile::decompile(&files, &Registry::standard()).unwrap_or_else(|e| panic!("{}", rendered(&e)));
    assert!(
        !found.notes.0.iter().any(|d| d.code == "D018"),
        "decompiled source failed to compile: {}\n{}",
        rendered(&found.notes),
        text(&found, "hw/main.nhl")
    );
    let main = text(&found, "hw/main.nhl");
    assert!(main.contains(".\"SDO/SA0\""), "expected quoted pin reference:\n{main}");
    let new = back("quoted-pins", &old, &l, &files).unwrap_or_else(|e| panic!("{e}"));
    once_more("quoted-pins", &new).unwrap_or_else(|e| panic!("{e}"));

    // Without Gerber X2 net names, the 3-pin net on `SDO/SA0` is named from the pin itself.
    let stripped: Vec<(String, Vec<u8>)> = files
        .into_iter()
        .filter(|(name, _)| !name.ends_with(".zip"))
        .map(|(name, bytes)| {
            if name.ends_with(".GTL") || name.ends_with(".GBL") {
                let kept: String =
                    String::from_utf8_lossy(&bytes).lines().filter(|l| !l.contains("TO.N")).map(|l| format!("{l}\n")).collect();
                (name, kept.into_bytes())
            } else {
                (name, bytes)
            }
        })
        .collect();
    let found_nox2 = nihilo_decompile::decompile(&stripped, &Registry::standard()).unwrap_or_else(|e| panic!("{}", rendered(&e)));
    assert!(
        !found_nox2.notes.0.iter().any(|d| d.code == "D018"),
        "decompiled source without X2 failed to compile: {}\n{}",
        rendered(&found_nox2.notes),
        text(&found_nox2, "hw/main.nhl")
    );
    let main_nox2 = text(&found_nox2, "hw/main.nhl");
    assert!(main_nox2.contains("net SDO_SA0"), "expected sanitized net SDO_SA0 without X2:\n{main_nox2}");
    back("quoted-pins-nox2", &old, &l, &stripped).unwrap_or_else(|e| panic!("{e}"));
}

/// Plots of KiCad, from the project that Nihilo writes for it. Its lists have no
/// part numbers, so ours go with them.
fn through_kicad(name: &str, old: &Design, l: &Layout, setting: usize) -> Option<Result<Design, String>> {
    let project = kicad_project(old, l);
    let dir = scratch(&format!("project-{name}-{}", SETTINGS[setting].0));
    for (file, data) in &project {
        std::fs::write(dir.join(file), data).unwrap();
    }
    let (board, _) = project.iter().find(|(n, _)| n.ends_with(".kicad_pcb"))?;
    let mut files = plot(&dir.join(board), setting)?;
    files.extend(factory_files(old, l).into_iter().filter(|(n, _)| n.ends_with("bom.csv")));
    Some(back(&format!("{name}-kicad"), old, l, &files))
}

#[test]
fn the_sentinel_through_kicad() {
    let old = sentinel();
    let Some(l) = laid_out(&old) else { return };
    match through_kicad("sentinel", &old, &l, 0) {
        None => println!("KiCad is not installed: nothing compared"),
        Some(result) => drop(result.unwrap_or_else(|e| panic!("{e}"))),
    }
}

/// Designators close to each other: in two directions, and nearly on one line.
#[test]
fn crowded_devices() {
    for seed in [12, 250] {
        let old = design(&source(seed));
        let Some(l) = laid_out(&old) else { return };
        let name = format!("crowded-{seed}");
        back(&name, &old, &l, &factory_files(&old, &l)).unwrap_or_else(|e| panic!("{e}"));
        match through_kicad(&name, &old, &l, 0) {
            None => println!("KiCad is not installed: nothing compared"),
            Some(result) => drop(result.unwrap_or_else(|e| panic!("{e}"))),
        }
    }
}

/// The same device with copper inside, from our own files and through KiCad.
fn with_layers(seed: u64, layers: u8) {
    let words = if layers == 6 { "layers 6; finish enig; size" } else { "layers 4; size" };
    let old = design(&source(seed).replace("board { size", &format!("board {{ {words}")));
    assert_eq!(old.board.layers, layers);
    let Some(l) = laid_out(&old) else { return };
    let name = format!("layers-{layers}-{seed}");
    back(&name, &old, &l, &factory_files(&old, &l)).unwrap_or_else(|e| panic!("{e}"));
    for (setting, (way, ..)) in SETTINGS.iter().enumerate() {
        match through_kicad(&name, &old, &l, setting) {
            None => println!("KiCad is not installed: nothing compared"),
            Some(result) => drop(result.unwrap_or_else(|e| panic!("{way}: {e}"))),
        }
    }
}

#[test]
fn four_layers() {
    with_layers(12, 4);
}

#[test]
fn six_layers() {
    with_layers(250, 6);
}

/// `cargo test --release -p nihilo-decompile --test factory -- --ignored --nocapture`;
/// A lamp on boards that are no rectangle, with what is cut out of them.
fn lamp(board: &str) -> String {
    format!(
        "use led/indicator\nuse passive\nuse connector/header\ndevice Lamp {{\n    net V5 5V\n    net GND ground\n    feed: Header4\n    \
         feed.P1 -- V5\n    feed.P2 -- GND\n    V5 -- r: Res(1k) -- lamp: Led -- GND\n    board {{\n{board}\n    }}\n}}\n"
    )
}

/// The outline and the pieces cut out come back from our own files, and from those that KiCad writes for our project.
#[test]
fn boards_that_are_no_rectangle() {
    let boards = [
        "circle 40mm\ncutout circle 6mm at 20mm 31mm",
        // A slot aslant, a window, and a hole beside those for screws
        "size 50mm x 36mm\ncorner 2mm\ncutout 8mm x 2mm at 38mm 27mm corner 1mm rot 30deg\ncutout 6mm x 4mm at 40mm 9mm corner 0.8mm\n\
         cutout circle 5mm at 8mm 28mm",
        // Round, sharp and slanting corners, and one inwards
        "outline {\nat 0mm 0mm corner 3mm\nat 48mm 0mm\nat 48mm 20mm corner 4mm\nat 30mm 20mm corner 2mm\nat 30mm 38mm corner 1mm\n\
         at 6mm 38mm\nat 0mm 32mm corner 1.5mm\n}",
    ];
    for (i, board) in boards.iter().enumerate() {
        let old = design(&lamp(board));
        let Some(l) = laid_out(&old) else { return };
        let new = back(&format!("shape-{i}"), &old, &l, &factory_files(&old, &l)).unwrap_or_else(|e| panic!("{e}"));
        once_more(&format!("shape-{i}"), &new).unwrap_or_else(|e| panic!("{e}"));
        for (setting, (name, ..)) in SETTINGS.iter().enumerate() {
            if let Some(r) = through_kicad(&format!("shape-{i}"), &old, &l, setting) {
                r.unwrap_or_else(|e| panic!("{name}: {e}"));
            }
        }
    }
}

/// A board of this repository: the same parts, nets, outline and slots.
fn comes_back(name: &str) {
    let old = example(name);
    let l = laid_out(&old).expect("it has files");
    back(name, &old, &l, &factory_files(&old, &l)).unwrap_or_else(|e| panic!("{name}: {e}"));
}

#[test]
fn boards_with_a_radio() {
    comes_back("room-climate");
    comes_back("wifi-lamp");
}

/// 92 parts, among them transistors whose pads overlap, and servos on cables, of which the files know nothing.
#[test]
#[ignore = "takes a minute"]
fn the_board_of_the_arm() {
    comes_back("arm-driver");
}

/// The hub of the arm: three sockets for CAN, three for servos, one stop.
#[test]
#[ignore = "takes minutes"]
fn the_board_of_the_hub() {
    comes_back("arm6/hub");
}

/// A motor joint: round, four layers, six transistors with heat pads, a hole in the middle for nothing but air.
#[test]
#[ignore = "takes minutes"]
fn the_board_of_the_joint() {
    comes_back("joint24");
}

/// NIHILO_SEEDS=10..20 picks devices.
#[test]
#[ignore = "takes minutes"]
fn many_devices() {
    let range = std::env::var("NIHILO_SEEDS").unwrap_or("0..40".into());
    let (from, to) = range.split_once("..").expect("from..to");
    let mut failed = 0;
    for seed in from.parse::<u64>().unwrap()..to.parse().unwrap() {
        let old = design(&source(seed));
        let Some(l) = laid_out(&old) else { return };
        let mut line = format!("device {seed}: {} parts, {} nets;", l.placements.len(), old.nets.len());
        let mut tell = |of: &str, result: Result<(), String>| {
            line += &format!(" {of} {};", if result.is_ok() { "same" } else { "DIFFER" });
            if let Err(e) = result {
                failed += 1;
                println!("--- device {seed}, {of}\n{e}\n---");
            }
        };
        let start = Instant::now();
        let own = back(&seed.to_string(), &old, &l, &factory_files(&old, &l));
        let took = start.elapsed();
        if let Ok(new) = &own {
            tell("those of the new board", once_more(&seed.to_string(), new));
        }
        tell("own files", own.map(drop));
        let setting = seed as usize % SETTINGS.len();
        if let Some(r) = through_kicad(&seed.to_string(), &old, &l, setting) {
            tell(&format!("KiCad's, {},", SETTINGS[setting].0), r.map(drop));
        }
        println!("{line} read in {took:.0?}");
    }
    assert_eq!(failed, 0, "{failed} sets of files came back different");
}
