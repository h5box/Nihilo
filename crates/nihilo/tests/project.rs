//! The commands the way a person or an agent uses them: from an empty directory.

mod cli;

use cli::{Dir, codes, nihilo, nihilo_with};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

#[test]
fn templates_start_clean() {
    let dir = Dir::new("templates");
    for from in ["blank", "battery", "wifi", "sentinel", "lever", "gripper", "arm", "walker"] {
        let made = nihilo(&dir.0, &["init", from, "--from", from]);
        assert_eq!(made["ok"], true, "{made:#}");
        let project = dir.0.join(from);
        assert!(project.join("AGENTS.md").exists());
        let found = nihilo(&project, &["check"]);
        assert_eq!(found["ok"], true, "{found:#}");
        // A cell behind a linear regulator is seen down to some 3.3 V, as is told; the firmware acts at 3.45 V.
        // And its plug has to be measured before it is connected: shops fit it either way round.
        let told: &[&str] = match from {
            "battery" => &["C082", "C069"],
            // Where the heads of the screws are sunk, the printer needs a little support.
            "gripper" => &["M006"],
            "arm" => &["M006", "M006", "M006"],
            // Both feet of the walker are turned together, so they pass each other; one alone would not at every angle of its ankle.
            "walker" => &["M006", "M006", "M006", "J028"],
            _ => &[],
        };
        assert_eq!(codes(&found), told);
        // The first check wrote the lock file, the next one agrees with it.
        assert_eq!(nihilo(&project, &["check", "--locked"])["ok"], true);
        assert_eq!(codes(&nihilo(&dir.0, &["init", from, "--from", from])), ["E001"]);
    }
    // A machine with another name, and the names of its devices after it.
    assert_eq!(nihilo(&dir.0, &["init", "seesaw", "--from", "lever"])["ok"], true);
    let read = |file: &str| std::fs::read_to_string(dir.0.join("seesaw").join(file)).unwrap();
    assert!(read("hw/main.nhl").contains("\nmachine Seesaw {"));
    assert!(read("nihilo.toml").contains("\"seesaw\"") && read("tip/nihilo.toml").contains("\"seesaw-tip\""));

    // What the registry has can be looked up there, and what belongs to one device names the devices.
    let machine = dir.0.join("seesaw");
    assert!(nihilo(&machine, &["explain", "sensor/sht40"])["result"].to_string().contains("Sht40"));
    assert_eq!(codes(&nihilo(&machine, &["explain", "board.h"])), ["E002"]);
    // A package without parts shows what firmware can include.
    assert!(nihilo(&machine, &["explain", "sts_servo.h"])["result"].to_string().contains("firmware/sts-servo"));
    let shown = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo"))
        .current_dir(&machine)
        .args(["explain", "firmware/sts-servo"])
        .output()
        .unwrap();
    let servo = String::from_utf8(shown.stdout).unwrap();
    assert!(servo.contains("without a part") && servo.contains("---- sts_servo.h"), "{servo}");
}

/// A package that an example uses is renamed, and nobody opens the example for days. So each is looked at here, a new one
/// by itself.
#[test]
fn every_example_passes_its_check() {
    fn projects(dir: &Path, found: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|e| e.is_dir()) {
            projects(&e, found);
            if e.join("nihilo.toml").exists() {
                found.push(e);
            }
        }
    }
    let dir = Dir::new("examples");
    copy(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples")), &dir.0);
    let mut found = Vec::new();
    projects(&dir.0, &mut found);
    found.sort();
    assert!(found.len() > 10, "{found:?}");
    let bad = |project: &PathBuf| {
        let name = project.strip_prefix(&dir.0).unwrap().display();
        let Ok(made) = std::panic::catch_unwind(|| nihilo(project, &["check"])) else {
            return Some(format!("{name}: no answer, see above"));
        };
        (made["ok"] != true).then(|| format!("{name}: {:#}", made["diagnostics"]))
    };
    // Two at a time, for the tests beside this one need processors as well. What is wrong is told in the order of the names.
    let (next, told) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    let work = || {
        while let Some((i, project)) = Some(next.fetch_add(1, Relaxed)).and_then(|i| Some((i, found.get(i)?))) {
            let bad = bad(project);
            told.lock().unwrap().extend(bad.map(|what| (i, what)));
        }
    };
    std::thread::scope(|s| (0..2).for_each(|_| drop(s.spawn(work))));
    let mut told = told.into_inner().unwrap();
    told.sort();
    assert_eq!(next.into_inner(), found.len() + 2, "not all were looked at");
    assert!(told.is_empty(), "{}", told.into_iter().map(|x| x.1).collect::<Vec<_>>().join("\n"));
}

/// Whoever starts from one starts from a device that keeps its promises, under whatever name.
#[test]
fn templates_keep_their_promises() {
    let dir = Dir::new("promises");
    for from in ["blank", "battery", "wifi", "gripper", "arm", "walker"] {
        assert_eq!(nihilo(&dir.0, &["init", "my-own", "--name", "my own", "--from", from])["ok"], true, "{from}");
        let ran = nihilo(&dir.0.join("my-own"), &["sim"]);
        assert_eq!(ran["ok"], true, "{from}: {ran:#}");
        assert!(ran["result"]["runs"].as_array().is_some_and(|r| !r.is_empty()), "{from}: {ran:#}");
        std::fs::remove_dir_all(dir.0.join("my-own")).unwrap();
    }
}

/// Windows and a page give a program 1 MB of stack where Linux gives eight. Bodies that lean on something take the most of it.
#[cfg(unix)]
#[test]
fn a_megabyte_of_stack_is_enough() {
    let dir = Dir::new("stack");
    assert_eq!(nihilo(&dir.0, &["init", "grip", "--from", "gripper"])["ok"], true);
    // The program itself is a part of it, and more than anything it plays needs.
    let command = format!("ulimit -s 1024 && exec {} --json sim holds_a_cube", env!("CARGO_BIN_EXE_nihilo"));
    let ran = std::process::Command::new("sh").current_dir(dir.0.join("grip")).args(["-c", &command]).output().unwrap();
    let said = String::from_utf8_lossy(&ran.stdout);
    assert!(ran.status.success(), "{said}\n{}", String::from_utf8_lossy(&ran.stderr));
}

#[test]
fn solids_are_written() {
    let dir = Dir::new("solids");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    let made = |text: &str| {
        std::fs::write(&main, format!("{device}\n{text}")).unwrap();
        nihilo(&dir.0, &["solids"])
    };
    let files = || {
        let of = |e: std::io::Result<std::fs::DirEntry>| e.unwrap().file_name().into_string().unwrap();
        let mut all: Vec<String> = std::fs::read_dir(dir.0.join("build/solids")).unwrap().map(of).collect();
        all.sort();
        all
    };
    let block = |name: &str| format!("solid {name} {{ material \"6061\"\nmade milled\nbox b 100mm x 50mm x 20mm }}\n");

    let two = made(&(block("Foot") + &block("Arm")));
    assert_eq!(two["ok"], true, "{two:#}");
    assert_eq!(files(), ["Arm.step", "Arm.stl", "Foot.step", "Foot.stl"]);
    // 100 cm3 of 6061 at 2.70 g/cm3.
    assert!((two["result"]["solids"][0]["kg"].as_f64().unwrap() - 0.27).abs() < 1e-9, "{two:#}");
    let check = nihilo(&dir.0, &["check"]);
    assert_eq!(check["result"]["solids"], two["result"]["solids"]);

    // What is no longer in the source is no longer there.
    made(&block("Foot"));
    assert_eq!(files(), ["Foot.step", "Foot.stl"]);
    let wrong = made("solid Foot { box b 100mm x 50mm x 20mm\ncut box all 100mm x 50mm x 20mm }\n");
    assert_eq!((wrong["ok"].as_bool(), codes(&wrong)), (Some(false), vec!["M003"]), "{wrong:#}");
    assert_eq!(codes(&nihilo(&dir.0, &["check"])), ["M003"]);
    assert!(files().is_empty());
}

/// A plate on a leg is printed upside down, twice, for the assembly has two of them; what is milled is on nobody's sheet.
#[test]
fn what_is_printed_lies_on_its_best_side() {
    let dir = Dir::new("print");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    let made = |text: &str| {
        std::fs::write(&main, format!("{device}\n{text}")).unwrap();
        nihilo(&dir.0, &["solids"])
    };
    let table = "solid Table { material \"PLA\"; made printed; box leg 10mm x 10mm x 30mm; box plate 60mm x 60mm x 4mm at 0mm 0mm 30mm }\n\
                 solid Block { material \"6061\"; made milled; box b 60mm x 60mm x 20mm }\n";
    let v = made(&format!(
        "{table}assembly Pair {{ put Block; put Table as a at 0mm 0mm 20mm glued; put Table as b at 0mm 0mm 54mm glued }}\n"
    ));
    assert_eq!(v["ok"], true, "{v:#}");
    let prints = v["result"]["prints"].as_array().unwrap();
    assert_eq!(prints.len(), 1, "{v:#}");
    assert_eq!((&prints[0]["name"], &prints[0]["count"], &prints[0]["hangs_mm2"]), (&json!("Table"), &json!(2), &json!(0.0)), "{v:#}");
    let at = dir.0.join("build/solids");
    let stl = std::fs::read(at.join("print/Table.stl")).unwrap();
    // Corners of the triangles of a binary STL: those of the plate are on the bed, the end of the leg is above.
    let heights =
        stl[84..].as_chunks::<50>().0.iter().flat_map(|t| [20, 32, 44].map(|i| f32::from_le_bytes(t[i..i + 4].try_into().unwrap())));
    let (low, high) = heights.fold((f32::MAX, f32::MIN), |(a, b), z| (a.min(z), b.max(z)));
    assert_eq!((low, high), (0.0, 34.0));
    let sheet = std::fs::read_to_string(at.join("print.md")).unwrap();
    assert!(sheet.contains("| 2 | `print/Table.stl` | PLA | 60 x 60 x 34 | 3600 |") && sheet.contains("2 pieces"), "{sheet}");
    assert!(!sheet.contains("Block") && !sheet.contains("yourself"), "{sheet}");
    assert!(sheet.contains("![Table on the bed](print/Table.png)"), "{sheet}");
    // Both on one bed, each a thing of its own.
    let bed = String::from_utf8_lossy(&std::fs::read(at.join("print/bed-1.3mf")).unwrap()).into_owned();
    assert!(bed.starts_with("PK") && bed.matches("<item ").count() == 2 && bed.matches("name=\"Table\"").count() == 1);
    assert!(sheet.contains("| 1 | `print/bed-1.3mf` | PLA, any colour | 2 | 34 |") && !at.join("print/bed-2.3mf").exists(), "{sheet}");
    // On beds of 80 mm there is room for one each, and on those of 60 for none.
    let on = |bed: &str| {
        nihilo(&dir.0, &["solids", "--bed", bed]);
        (std::fs::read_to_string(at.join("print.md")).unwrap(), at.join("print/bed-2.3mf").exists())
    };
    assert!(on("80x80").1);
    let (none, second) = on("60x60");
    assert!(none.contains("**On none of these beds**, for they are too large for one: `Table`") && !second, "{none}");
    assert!(std::fs::read(at.join("print/Table.png")).unwrap().starts_with(b"\x89PNG"));

    // The numbers were never held against a slicer for what gives way.
    made("solid Sole { material \"tpu\"; made printed; box b 60mm x 40mm x 4mm }\nassembly Foot { put Sole }\n");
    let sheet = std::fs::read_to_string(at.join("print.md")).unwrap();
    assert!(sheet.contains("**Slice these yourself:** `Sole.stl`. They are of rubber"), "{sheet}");

    // Without anything to print neither the sheet nor the old file is left.
    made(&table[table.find("solid Block").unwrap()..]);
    assert!(["print.md", "print/Table.stl", "print/Table.png", "print/bed-1.3mf"].iter().all(|f| !at.join(f).exists()));
}

/// A scale for honey, printed: two screws hold its disc to the bar, through a post that nobody drilled.
#[test]
fn screws_that_go_nowhere() {
    let dir = Dir::new("tray");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    let check = |text: &str| {
        std::fs::write(&main, format!("{device}\n{text}")).unwrap();
        nihilo(&dir.0, &["check"])
    };
    let tray = |hole: &str, deep: &str| {
        format!(
            "solid Tray {{ material \"PA12\"; cylinder disc 100mm x 4mm; box post 25mm x 12mm x 12.3mm at 0mm 0mm 3mm\n\
             hole {hole} 4.4mm in disc.bottom {deep} grid 2 x 1 by 15mm x 1mm }}\n"
        )
    };
    let bar = "solid Bar { bought \"bar\" 30g; box body 30mm x 12mm x 12mm; hole threads 3.3mm in body.bottom through grid 2 x 1 by 15mm x 1mm }\n";
    let nut = "solid Screw { bought \"screw M4 x 20\" 2g; cylinder body 4mm x 20mm }\n";
    let found = check(&tray("screws", "through"));
    assert_eq!(codes(&found), ["M014", "M015"], "{found:#}");
    let text = |i: usize| found["diagnostics"][i]["message"].as_str().unwrap().to_string();
    assert!(text(0).contains("ends 4.0 mm deep: behind it lie 11.3 mm more, as far as post"), "{}", text(0));
    assert!(text(1).contains("Tray") && text(1).contains("screws"), "{}", text(1));
    assert_eq!(codes(&check(&tray("cable", "through"))), ["M014"]);
    // Drilled through, and still nobody says what for.
    assert_eq!(codes(&check(&tray("screws", "depth 15.3mm"))), ["M015"]);
    // The screw is bought, whatever the hole is called.
    let found = check(&(tray("eyes", "depth 15.3mm") + nut));
    assert!(codes(&found) == ["M015"] && found["diagnostics"][0]["message"].as_str().unwrap().contains("\"screw M4 x 20\""), "{found:#}");
    let whole = "assembly Scale { put Bar; put Tray at 0mm 0mm 27.3mm turn x 180deg; screws hold \"M4\" 25mm in Tray.screws }\n";
    let found = check(&(tray("screws", "depth 15.3mm") + bar + whole));
    // The screws are fine. What is told is that the device is no part of the scale.
    assert_eq!(codes(&found), ["M019"], "{found:#}");
}

/// Computed once, told each time, beside the line where the load stands now.
#[test]
fn what_a_solid_holds() {
    let dir = Dir::new("holds");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    let solids = |text: &str| {
        std::fs::write(&main, format!("{device}\n{text}")).unwrap();
        // Looked into below, so it is no other's, whatever the environment names.
        nihilo_with(&dir.0, &["solids"], &[("NIHILO_CACHE", dir.0.join("build/cache").to_str().unwrap())])
    };
    let shelf =
        "solid Shelf { material \"PLA\"; box b from 0mm 0mm 0mm to 60mm 20mm 4mm\nhold b.left\nload jar 30N along back z on b.right }\n";
    let kept = || {
        std::fs::read_dir(dir.0.join("build/cache/strength")).unwrap().flat_map(|e| std::fs::read_dir(e.unwrap().path()).unwrap()).count()
    };

    let first = solids(shelf);
    assert_eq!((codes(&first), kept()), (vec!["M007"], 1), "{first:#}");
    let line = |v: &Value| v["diagnostics"][0]["span"]["line"].as_u64().unwrap();
    let moved = solids(&format!("// a line more\n{shelf}"));
    assert_eq!((line(&moved), kept()), (line(&first) + 1, 1), "{moved:#}");
    assert_eq!(first["result"]["solids"], moved["result"]["solids"]);
    assert_eq!(solids(&shelf.replace("30N", "3N"))["ok"], true);
    assert_eq!(kept(), 2);

    // The wrong way round it is as strong; only this tells.
    let said = |text: &str| {
        std::fs::write(&main, format!("{device}\n{text}")).unwrap();
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).arg("solids").current_dir(&dir.0).output().unwrap();
        String::from_utf8(out.stdout).unwrap()
    };
    let down = said(shelf);
    assert!(down.contains("times the load jar: 30 N towards -z\n") && down.contains(" mm towards -z\n"), "{down}");
    let up = said(&shelf.replace("back z", "z"));
    assert!(up.contains("times the load jar: 30 N towards +z\n") && up.contains(" mm towards +z\n"), "{up}");
    assert!(up.contains("not looked at: whether Shelf goes through a board"), "{up}");
}

/// A foot under the case: the device is in the assembly, closed or in pieces.
#[test]
fn a_device_stands_on_its_foot() {
    let dir = Dir::new("foot");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    let write = |text: &str| std::fs::write(&main, format!("{device}\n{text}")).unwrap();
    let foot =
        "solid Foot { material \"PLA\"; box plate 60mm x 50mm x 5mm; hole screws 3mm in plate.top through grid 2 x 2 by 52mm x 42mm }\n";
    let stand = |what: &str, z: f64| format!("{foot}assembly Stand {{ put Foot at 20mm 15mm {z}mm\nput {what} glued }}\n");
    let name = device.lines().find_map(|l| l.strip_prefix("device ")).unwrap().trim_end_matches(" {").to_string();

    write(&stand(&name, -50.0));
    let check = nihilo(&dir.0, &["check"]);
    assert_eq!((check["ok"].as_bool(), codes(&check)), (Some(true), Vec::new()), "{check:#}");
    assert!(check["result"]["assemblies"].as_array().unwrap().is_empty());
    let far = nihilo(&dir.0, &["solids"]);
    assert_eq!(far["ok"], true, "{far:#}");
    let low = far["result"]["device_mm"]["base"][2][0].as_f64().unwrap();
    // The board of 1.6 mm, 3 mm for the solder below it and a floor of 2 mm at least.
    assert!(low <= -6.6 && low > -12.0, "{low}");
    assert_eq!(far["result"]["device_mm"]["board"][0], serde_json::json!([0.0, 40.0]), "{far:#}");
    // Walls of 2 mm, and 0.4 mm of air.
    assert_eq!(far["result"]["device_mm"]["base"][0], serde_json::json!([-2.4, 42.4]));

    // The upper side of the foot is the lower one of the case, and then half a millimetre in it.
    let near = |up: f64, what: &str| {
        write(&stand(what, low - 5.0 + up));
        nihilo(&dir.0, &["solids"])
    };
    let good = near(0.0, &name);
    assert_eq!((good["ok"].as_bool(), codes(&good)), (Some(true), Vec::new()), "{good:#}");
    let steps = good["result"]["assemblies"][0]["steps"].to_string();
    assert!(steps.contains("until it meets Foot"), "{steps}");
    let deep = near(0.5, &format!("{name}.base"));
    assert_eq!(codes(&deep), ["M009"], "{deep:#}");
    assert_eq!(codes(&near(0.5, &format!("{name}.board"))), Vec::<String>::new());

    // `fab` goes the same way, and the page shows what stands around the device.
    write(&stand(&name, low - 4.0));
    assert!(codes(&nihilo(&dir.0, &["fab", "--draft"])).contains(&"M009"));
    write(&stand(&name, low - 5.0));
    nihilo(&dir.0, &["view"]);
    let page = std::fs::read_to_string(dir.0.join("build/view.html")).unwrap();
    assert!(page.contains("\"kind\":\"solid\""));

    std::fs::write(&main, format!("{}\n{}", device.replace("enclosure { wall 2mm }", ""), stand(&format!("{name}.lid"), 0.0))).unwrap();
    assert_eq!(codes(&nihilo(&dir.0, &["check"])), ["E030"]);
}

/// A designer heard of a post under a socket 24 minutes after `check` had said yes.
#[test]
fn what_stands_in_the_way_of_a_fixed_part_is_known_before_the_layout() {
    let dir = Dir::new("early");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap().replace("enclosure { wall 2mm }", "");
    let device = device.replace("place usb.j edge bottom", "place usb.j edge bottom at 14mm");
    assert!(device.contains("bottom at 14mm"), "{device}");
    let found = |post: &str, at: &str| {
        let solids =
            format!("solid Post {{ material \"PETG\"; box b {post} }}\nassembly Stand {{ put Thing.board\nput Post at {at} glued }}\n");
        std::fs::write(&main, format!("{device}\n{solids}")).unwrap();
        let v = nihilo(&dir.0, &["check"]);
        let of = |d: &&Value| d["code"] == "M009";
        v["diagnostics"].as_array().unwrap().iter().filter(of).map(|d| d["message"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    // Through the board itself.
    let board = found("4mm x 4mm x 20mm", "20mm 15mm -10mm");
    assert!(board.len() == 1 && board[0].contains("Post") && !board[0].contains("usb"), "{board:#?}");
    // Above it only the socket at the edge stands where the source says.
    let socket = found("60mm x 1mm x 20mm", "20mm 2mm 1mm");
    assert!(socket.len() == 1 && socket[0].contains("usb.j"), "{socket:#?}");
    assert_eq!(found("60mm x 1mm x 20mm", "20mm 15mm 1mm"), Vec::<String>::new());
}

/// Half a millimetre of air between an aluminium bar and the test points is one crooked screw away from a short.
#[test]
fn metal_keeps_away_from_contacts() {
    let dir = Dir::new("metal");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    let found = |device: &str, material: &str, air: f64, more: &str| {
        // The lower side of the board is at -1.6 mm.
        let bar = format!(
            "solid Bar {{ material \"{material}\"; box b 60mm x 50mm x 4mm }}\nsolid Sheet {{ material \"PETG\"; box s 60mm x 50mm x 0.2mm }}\n"
        );
        let bar = bar
            .replace("material \"bought\"", "bought \"a film\" 1g")
            .replace("material \"film\"", "bought \"a film\" 1g; material \"PETG\"");
        let stand = format!("assembly Stand {{ put Bar at 20mm 15mm {}mm\n{more}\n}}\n", -5.6 - air);
        std::fs::write(&main, format!("{device}\n{bar}{stand}")).unwrap();
        let v = nihilo(&dir.0, &["solids"]);
        let about = |d: &Value| d["code"] == "M013";
        let all: Vec<Value> = v["diagnostics"].as_array().unwrap().iter().filter(|d| about(d)).cloned().collect();
        assert!(v["diagnostics"].as_array().unwrap().iter().all(|d| about(d) || d["code"] != "M009"), "{v:#}");
        all
    };
    let open = device.replace("enclosure { wall 2mm }", "");
    let near = found(&open, "6061", 0.5, "put Thing.board glued");
    assert!(near.len() == 1 && near[0]["message"].as_str().unwrap().contains("0.50 mm"), "{near:#?}");
    assert_eq!(near[0]["subject"].as_array().unwrap().len(), 2);
    assert!(found(&open, "6061", 1.1, "put Thing.board glued").is_empty());
    assert!(found(&open, "PLA", 0.5, "put Thing.board glued").is_empty());
    // What is bought is metal until somebody says of what it is.
    assert_eq!(found(&open, "bought", 0.5, "put Thing.board glued").len(), 1);
    assert!(found(&open, "film", 0.5, "put Thing.board glued").is_empty());
    assert!(found(&open, "6061", 0.5, "put Sheet at 20mm 15mm -2mm glued\nput Thing.board glued").is_empty());
    // The floor of the case is in between.
    assert!(found(&device, "6061", 5.2, "put Thing glued").is_empty());
}

/// The limit holds for what somebody gets: with the socket that the placer lets stand over the edge, and with what an
/// assembly puts around the board.
#[test]
fn the_size_is_that_of_the_whole() {
    let dir = Dir::new("whole-size");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    // What the source places, `check` knows before.
    let kept = |l: &&str| !l.trim_start().starts_with("place ") && !l.contains("enclosure { wall 2mm }");
    let device = std::fs::read_to_string(&main).unwrap().lines().filter(kept).collect::<Vec<_>>().join("\n");
    let draft = |limit: &str, more: &str| {
        let mut text = device.replacen("board {", &format!("limits {{ {limit} }}\n board {{"), 1);
        assert_ne!(text, device);
        text.push_str(more);
        std::fs::write(&main, text).unwrap();
        let v = nihilo(&dir.0, &["fab", "--draft"]);
        let said: Vec<String> =
            v["diagnostics"].as_array().unwrap().iter().filter(|d| d["code"] == "C032").map(|d| d["message"].to_string()).collect();
        let size: Vec<f64> =
            v["result"]["size_mm"].as_array().unwrap_or_else(|| panic!("{v:#}")).iter().map(|x| x.as_f64().unwrap()).collect();
        (size, said)
    };
    let (alone, said) = draft("size 100mm x 100mm x 50mm", "");
    assert!(said.is_empty());
    // Of the board 40 x 30 mm; the shell of the socket stands over one edge.
    assert!(alone[0] + alone[1] > 70.3 && alone[0] + alone[1] < 72.0 && alone[2] > 4.0 && alone[2] < 6.0, "{alone:?}");
    let (_, said) = draft("size 40.1mm x 30.1mm x 50mm", "");
    assert!(said.len() == 1 && said[0].contains("usb"), "{said:?}");
    let tray =
        "\nsolid Tray { material \"PLA\"; box floor 50mm x 40mm x 3mm }\nassembly Whole { put Tray at 20mm 15mm -5mm; put Thing glued }\n";
    let (with, said) = draft("size 100mm x 100mm x 7mm", tray);
    assert!((with[0], with[1]) == (50.0, 40.0) && (with[2] - alone[2] - 3.4).abs() < 0.41, "{with:?} {alone:?}");
    assert!(said.len() == 1 && said[0].contains("Whole") && said[0].contains("from Tray to"), "{said:?}");
}

/// A hand warmer of a trial: a foot below its case and a cable that comes out beyond the wall. The page gave the size of the case, so
/// 59.4 x 39.6 x 11.9 mm for a thing of 59.9 x 39.6 x 14.35 mm.
#[test]
fn the_size_has_what_stands_out_of_the_case() {
    let dir = Dir::new("warmer-size");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    assert!(device.contains("enclosure { wall 2mm }"));
    let write = |more: &str| std::fs::write(&main, format!("{device}{more}")).unwrap();
    // Where the closed device is, in the axes of its board.
    write("\nsolid Pin { material \"PLA\"; box pin 1mm x 1mm x 1mm }\nassembly Whole { put Thing; put Pin at 0mm 0mm 90mm glued }\n");
    let v = nihilo(&dir.0, &["solids"]);
    let mut case = [[f64::MAX, f64::MIN]; 3];
    for reach in v["result"]["device_mm"].as_object().unwrap_or_else(|| panic!("{v:#}")).values() {
        for (k, axis) in case.iter_mut().enumerate() {
            *axis = [axis[0].min(reach[k][0].as_f64().unwrap()), axis[1].max(reach[k][1].as_f64().unwrap())];
        }
    }
    let [[x0, x1], [y0, y1], [z0, z1]] = case;
    let (x, y) = (f64::midpoint(x0, x1), f64::midpoint(y0, y1));
    write(&format!(
        "\nsolid Foot {{ material \"PLA\"; box pad 20mm x 10mm x 2.45mm }}\nsolid Outlet {{ material \"PLA\"; box tube 5mm x 5mm x 0.5mm }}\n\
         assembly Whole {{ put Foot at {x}mm {y}mm {}mm; put Thing glued; put Outlet at {x1}mm {y}mm {}mm along x glued from x }}\n",
        z0 - 2.45,
        f64::midpoint(z0, z1)
    ));
    let v = nihilo(&dir.0, &["fab", "--draft"]);
    let size: Vec<f64> = v["result"]["size_mm"].as_array().unwrap_or_else(|| panic!("{v:#}")).iter().map(|x| x.as_f64().unwrap()).collect();
    let want = [x1 - x0 + 0.5, y1 - y0, z1 - z0 + 2.45];
    // `solids` rounds to a hundredth.
    assert!(size.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.03), "{size:?} {want:?} {:#}", v["diagnostics"]);
    nihilo(&dir.0, &["view"]);
    let page = std::fs::read_to_string(dir.0.join("build/view.html")).unwrap();
    let told = page.split("\"size\":{\"mm\":").nth(1).unwrap().split(']').next().unwrap();
    let told: Vec<f64> = serde_json::from_str(&format!("{told}]")).unwrap();
    assert!(told.iter().zip(&size).all(|(a, b)| (a - b).abs() < 1e-3), "{told:?} {size:?}");
}

/// A module of 53 mm was 61.5 mm long with the plug in its socket. The drawing of this plug: 16.3 mm long, 6.7 mm of it go in.
#[test]
fn the_size_with_the_plug_in() {
    let dir = Dir::new("plugged");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    let device = device
        .replacen("use led/indicator", "use led/indicator\nuse connector/plug-3mm81", 1)
        .replacen("    harness {", "    j: Plug2\n    j.P1 -- V3V3\n    j.P2 -- GND\n\n    harness {", 1)
        .replacen("place usb.j edge bottom", "place usb.j edge bottom\n        place j edge right", 1)
        .replacen("enclosure { wall 2mm }", "", 1);
    std::fs::write(&main, device).unwrap();
    let v = nihilo(&dir.0, &["fab", "--draft"]);
    let read = |key: &str| {
        let all = v["result"][key].as_array().unwrap_or_else(|| panic!("{key} {v:#}"));
        all.iter().map(|x| x.as_f64().unwrap()).collect::<Vec<_>>()
    };
    let (alone, with) = (read("size_mm"), read("plugged_mm"));
    assert!((with[0] - alone[0] - (16.3 - 6.7)).abs() < 0.01 && with[1..] == alone[1..], "{alone:?} {with:?}");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&dir.0).args(["fab", "--draft"]).output().unwrap();
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(said.contains("mm with the plugs in j, without their cables"), "{said}");
    assert!(said.contains("without what is plugged into usb.j"), "{said}");
}

/// Whoever orders by the sheet has everything, and hears what the picture and the price lack.
#[test]
fn what_is_drawn_is_ordered() {
    let dir = Dir::new("drawn");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    let more = "\nsolid Bar { material \"6061\"; made milled; box bar 60mm x 20mm x 20mm; hole ends 3.3mm in bar.top depth 12mm at 10mm 0mm }\n\
                solid Cap { material \"PLA\"; box cap 60mm x 20mm x 4mm; hole ends 4.5mm in cap.top through at 10mm 0mm }\n\
                assembly Rail { put Bar; put Cap at 0mm 0mm 20mm; screws end \"M4\" 12mm in Cap.ends }\n";
    std::fs::write(&main, format!("{device}{more}")).unwrap();
    let v = nihilo(&dir.0, &["fab"]);
    assert_eq!(v["ok"], true, "{:#}", v["diagnostics"]);
    let order = std::fs::read_to_string(dir.0.join("build/fab/order.md")).unwrap();
    for line in [
        "| base | printed, PLA | 10 | `mechanics/base.stl`, `.step` | only its plastic is known: ask |",
        "| Bar | milled, 6061 | 10 | `mechanics/solids/Bar.stl`, `.step` | no price: ask |",
        "| screw M4 x 12 ISO 4762 8.8 | bought | 10 | none: it is bought | no price: ask |",
        "around the board",
    ] {
        assert!(order.contains(line), "{line}\n{order}");
    }
    for file in ["mechanics/base.stl", "mechanics/base.step", "mechanics/solids/Bar.step"] {
        assert!(dir.0.join("build/fab").join(file).is_file(), "{file}");
    }
    let cost = v["result"]["cost"].to_string();
    assert!(cost.contains("the sum lacks these") && cost.contains("Bar (milled, 6061)") && cost.contains("screw M4 x 12"), "{cost}");
    let page = std::fs::read_to_string(dir.0.join("build/view.html")).unwrap();
    assert!(page.contains("{\"gap\":\"unseen\",\"names\":\"Bar, Cap\"}"));
}

/// Between two screw holes side by side the clamp has no wall. The test needs contacts all the same, and nobody should look for
/// the parts to print.
#[test]
fn a_package_without_a_jig_says_so() {
    let dir = Dir::new("no-jig");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    let holes = "corner 2mm\n        hole \"M2.5\" at 8mm 15mm\n        hole \"M2.5\" at 11.2mm 15mm";
    let device = device.replacen("corner 2mm", holes, 1).replacen("enclosure { wall 2mm }", "", 1);
    std::fs::write(&main, device.replacen("net V3V3 3.3V", "net V3V3 3.3V amps 1A", 1)).unwrap();
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&dir.0).arg("fab").output().unwrap();
    // What the runs say of the board is heard before the attacks and the test, which take most of the time.
    let heard = String::from_utf8_lossy(&out.stderr).into_owned();
    let early = heard.split("to come: the attacks").next().unwrap();
    assert!(early.len() < heard.len() && early.contains("warning[P013]: V3V3 is made for 1A"), "{heard}");
    let said = String::from_utf8(out.stdout).unwrap();
    assert!(said.contains("THERE IS NO JIG"), "{said}{}", String::from_utf8_lossy(&out.stderr));
    assert!(said.contains("without what is plugged into usb.j"), "{said}");
    let read = |file: &str| std::fs::read_to_string(dir.0.join("build/fab").join(file)).unwrap();
    assert!(read("order.md").contains("**There is no jig for this test.**"));
    let sheet = read("test/jig.md");
    for line in ["There is no test jig for", "Either change the board", "Or hold the contacts by hand", "| P1 |"] {
        assert!(sheet.contains(line), "{line}\n{sheet}");
    }
    assert!(!dir.0.join("build/fab/test/jig-bed.stl").exists());
    let plan: Value = serde_json::from_str(&read("test/plan.json")).unwrap();
    assert!(plan["no_jig"].as_array().is_some_and(|why| !why.is_empty()));
    let script = include_str!("../operator/test.py");
    assert!(script.contains("need_no_jig") && read("test/test.py") == script);
}

/// Between two bounds, the lower of which is what can be worked out by hand.
#[test]
fn the_weight_has_a_limit() {
    let dir = Dir::new("weight");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap().replace("enclosure { wall 2mm }", "");
    let draft = |limit: &str, more: &str| {
        let text = device.replacen("board {", &format!("limits {{ {limit} }}\n board {{"), 1) + more;
        std::fs::write(&main, text).unwrap();
        let v = nihilo(&dir.0, &["fab", "--draft"]);
        let said = v["diagnostics"].as_array().unwrap().iter().filter(|d| d["code"] == "C066");
        let said: Vec<String> = said.map(|d| format!("{} {}", d["severity"], d["message"])).collect();
        let grams = v["result"]["mass_g"].as_array().unwrap_or_else(|| panic!("{v:#}")).iter().map(|x| x.as_f64().unwrap());
        (grams.collect::<Vec<_>>(), said)
    };
    let (alone, said) = draft("mass 1kg", "");
    assert!(said.is_empty(), "{said:?}");
    // 40 x 30 x 1.6 mm of FR-4 are 3.55 g, less the holes.
    assert!((3.3..3.56).contains(&alone[0]) && (4.0..20.0).contains(&alone[1]), "{alone:?}");
    // What lies over the board is weighed.
    let laden = device.replacen("board {", "board { body \"cell\" 20mm x 10mm x 10mm at 35mm 15mm below 3mm GRAMS;", 1);
    let cell = |grams: &str| {
        std::fs::write(&main, laden.replacen("board {", "limits { mass 1kg }\n board {", 1).replace("GRAMS", grams)).unwrap();
        nihilo(&dir.0, &["fab", "--draft"])
    };
    let v = cell("weighs 20g");
    assert!((v["result"]["mass_g"][0].as_f64().unwrap() - alone[0] - 20.0).abs() < 0.01, "{v:#}");
    let size = |v: &Value| -> Vec<f64> { v["result"]["size_mm"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect() };
    // It reaches 5 mm over the right edge, and 13 mm down.
    std::fs::write(&main, &device).unwrap();
    let (without, with) = (size(&nihilo(&dir.0, &["fab", "--draft"])), size(&v));
    assert!((with[0] - without[0] - 5.0).abs() < 0.01 && with[2] > 14.6 && with[2] < without[2] + 13.0 + 0.01, "{without:?} {with:?}");
    let v = cell("");
    assert!(v["diagnostics"].to_string().contains("nobody says what cell weighs"), "{v:#}");
    let (_, said) = draft("mass 4g", "");
    assert!(said.len() == 1 && said[0].starts_with("\"warning") && said[0].contains("between"), "{said:?}");
    // 50 x 40 x 3 mm of PLA are 7.44 g.
    let tray =
        "\nsolid Tray { material \"PLA\"; box floor 50mm x 40mm x 3mm }\nassembly Whole { put Tray at 20mm 15mm -5mm; put Thing glued }\n";
    let (with, said) = draft("mass 10g", tray);
    assert!((with[0] - alone[0] - 7.44).abs() < 0.01 && (with[1] - alone[1] - 7.44).abs() < 0.01, "{with:?} {alone:?}");
    assert!(said.len() == 1 && said[0].starts_with("\"error"), "{said:?}");
    let (_, said) = draft("mass 1kg", &tray.replace("material \"PLA\"; ", ""));
    assert!(said.len() == 1 && said[0].contains("nobody says what Tray weighs"), "{said:?}");
    // Off the board, without a body: a part says what it weighs or nobody knows.
    let motor = |mass: &str| {
        format!(
            "\npart Hummer {{ class motor; off-board; {mass}; source {{ maker \"Works\"; mpn \"M-130\"; supplier \"Motor shop\"; price 1.20USD }}; pin 1 A passive; pin 2 B passive; model {{ resistor r A B ohms 10ohm }} }}\n"
        )
    };
    let with_motor = |mass: &str| {
        let text = device.replacen("board {", "limits { mass 1kg }\n hummer: Hummer\n hummer.A -- GND\n hummer.B -- GND\n board {", 1)
            + &motor(mass);
        std::fs::write(&main, text).unwrap();
        nihilo(&dir.0, &["fab", "--draft"])
    };
    let v = with_motor("brief \"motor\"; mass 17.5g");
    assert!(v["result"].is_object(), "{v:#}");
    assert!((v["result"]["mass_g"][0].as_f64().unwrap() - alone[0] - 17.5).abs() < 0.01, "{v:#}");
    assert!(with_motor("brief \"motor\"").to_string().contains("nobody says what hummer weighs"));
}

/// 484 g of plastic beside a board are no gift.
#[test]
fn a_solid_is_in_the_bill() {
    let dir = Dir::new("bill");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    let usd = |text: &str| {
        std::fs::write(&main, format!("{device}\n{text}")).unwrap();
        let v = nihilo(&dir.0, &["fab", "--draft"]);
        v["result"]["cost"]["total_usd"].as_f64().unwrap_or_else(|| panic!("{v:#}"))
    };
    let bare = usd("");
    let block = "solid Block { material \"PLA\"; box b 100mm x 100mm x 10mm }\n";
    // 100 cm3 of 1.24 g at 19.99 a kilogram.
    assert!((usd(block) - bare - 0.124 * 19.99).abs() < 1e-6);
    // As often as it is put there, also from inside of another assembly.
    let twice = "assembly Pair { put Block as a; put Block as b at 0mm 0mm 10mm glued }\nassembly Four { put Pair as low; put Pair as high at 0mm 0mm 20mm glued }\n";
    assert!((usd(&format!("{block}{twice}")) - bare - 4.0 * 0.124 * 19.99).abs() < 1e-6);
}

/// The assemblies of the guide, and what becomes of them when a solid cannot be made.
#[test]
fn solids_are_put_together() {
    let dir = Dir::new("assembly");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    let guide = include_str!("../../../docs/LANGUAGE.md");
    let to = guide.find("assembly Hub {").unwrap();
    let from = guide[..to].rfind("```\n").unwrap() + 4;
    let text = &guide[from..from + guide[from..].find("\n```").unwrap()];
    let made = |text: &str| {
        std::fs::write(&main, format!("{device}\n{text}\n")).unwrap();
        nihilo(&dir.0, &["solids"])
    };
    let good = made(text);
    assert_eq!((good["ok"].as_bool(), codes(&good)), (Some(true), vec![]), "{good:#}");
    let all = &good["result"]["assemblies"];
    assert_eq!((all[0]["name"].as_str(), all[1]["bought"][1]["count"].as_u64()), (Some("Hub"), Some(8)), "{all:#}");
    let kg = |i: usize| all[i]["kg"].as_f64().unwrap();
    assert!((kg(1) - 2.0 * kg(0)).abs() < 1e-12);
    // What is bought is not for anybody to make.
    assert!(!dir.0.join("build/solids/Bearing.step").exists());
    let sheet = std::fs::read_to_string(dir.0.join("build/solids/Pair.md")).unwrap();
    assert!(sheet.contains("| 8 | screw M4 x 12 ISO 4762 8.8 |") && sheet.contains("2. glue Hub as right, from +x"), "{sheet}");
    assert_eq!(nihilo(&dir.0, &["check"])["result"]["assemblies"], *all);

    let wrong = made(&text.replace("depth 20mm", "depth 19mm"));
    assert_eq!((wrong["ok"].as_bool(), codes(&wrong)[0]), (Some(false), "M009"), "{wrong:#}");
    let wrong = made(&text.replace("hole eye 30mm in plate.top through", "cut box all 90mm x 90mm x 6mm"));
    assert_eq!((wrong["ok"].as_bool(), codes(&wrong)), (Some(false), vec!["M003"]), "{wrong:#}");
}

/// The lamp of the first device in the guide, at its USB socket: whoever copies it gets one that bears a spark into that.
#[test]
fn the_lamp_of_the_guide_bears_a_spark() {
    let dir = Dir::new("lamp");
    let guide = include_str!("../../../docs/LANGUAGE.md");
    let device = &guide[guide.find("device Sentinel {").unwrap()..];
    let line = |of: &str| device.lines().find(|l| l.trim_start().starts_with(of)).unwrap_or_else(|| panic!("no line with {of}"));
    let lines = ["net VRGB", "rgb: Ws2812b", "usb.vbus -- drgb", "VRGB -- crgb", "rgb.VDD", "rgb.VSS"].map(line).join("\n");
    std::fs::write(dir.0.join("nihilo.toml"), "[device]\nname = \"lamp\"\nversion = \"0.1.0\"\nhardware = \"main.nhl\"\n").unwrap();
    let source = format!(
        "use passive\nuse diode/m7\nuse led/ws2812b\nuse power/usb-c-3v3\nuse world/usb-host\ndevice Lamp {{\nnet V3V3 3.3V\nnet GND ground\n\
         usb: UsbPower\nusb.v3v3 -- V3V3\nusb.gnd -- GND\n{lines}\nrgb.DIN -- low: Res(10k) -- GND\n\
         harness {{ host: UsbHost\nhost.cable -- usb.cable }}\nboard {{ size 50mm x 38mm; place usb.j edge bottom }}\n}}\n\
         scenario on for 1s {{ expect volts V3V3 3.2V..3.4V from 500ms }}\n"
    );
    std::fs::write(dir.0.join("main.nhl"), source).unwrap();
    let found = nihilo(&dir.0, &["redteam", "esd"]);
    let broken = codes(&found).into_iter().filter(|c| ["R002", "R003"].contains(c)).count();
    assert!(!found["result"].is_null() && broken == 0, "{found:#}");
}

/// Tests run side by side, and what one of them clears away is not for another.
#[test]
fn no_two_tests_share_a_directory() {
    let (one, other) = (Dir::new("shared"), Dir::new("shared"));
    std::fs::write(one.0.join("file"), "").unwrap();
    drop(other);
    assert!(one.0.join("file").exists());
}

/// The first device of the README says its name and its version once after power-up. The attacks have to hear that as `sim` does, and
/// blame a device that says something else.
#[test]
fn the_attacks_hear_the_greeting_of_the_sentinel() {
    let dir = Dir::new("greeting");
    nihilo(&dir.0, &["init", "--from", "sentinel", "--name", "guard"]);
    let attacked = || nihilo(&dir.0, &["redteam", "esd +8kV on usb.j.VBUS at rest"]);
    let good = attacked();
    assert!(good["ok"] == true && !codes(&good).contains(&"R012"), "{good:#}");
    // It comes once, so this spark into a device at work is not judged by it, and that is said.
    assert_eq!(good["result"]["after_power_up"], serde_json::json!(["expect term \"guard 0.1.0\" by 1s"]), "{good:#}");
    let main = dir.0.join("fw/main.c");
    let program = std::fs::read_to_string(&main).unwrap();
    assert!(program.contains("BOARD_VERSION"));
    std::fs::write(&main, program.replace("BOARD_VERSION", "\"9\"")).unwrap();
    let bad = attacked();
    let blamed = bad["diagnostics"].as_array().unwrap().iter().find(|d| d["code"] == "R012").unwrap_or_else(|| panic!("{bad:#}"));
    assert!(blamed["severity"] == "warning" && blamed["message"].as_str().unwrap().contains("guard 0.1.0"), "{blamed:#}");
}

/// What `nihilo explain example` tells people to copy, put into the project that `init` makes, as it says there. Without the two
/// resistors, or with the pin read by hand, it fails in the way that it warns of.
#[test]
fn the_example_to_copy_from_works_as_it_stands() {
    let dir = Dir::new("example");
    nihilo(&dir.0, &["init", "--name", "lamp"]);
    let told = nihilo(&dir.0, &["explain", "example"])["result"]["text"].as_str().unwrap().to_string();
    let block = |begins: &str| {
        let from = told.find(begins).unwrap_or_else(|| panic!("no {begins} in {told}"));
        &told[from..from + told[from..].find("\n```").unwrap()]
    };
    let (source, program) = (block("// Lamp:"), block("#include \"board.h\""));
    let plays = |source: &str, program: &str| {
        std::fs::write(dir.0.join("hw/main.nhl"), source).unwrap();
        std::fs::write(dir.0.join("fw/main.c"), program).unwrap();
        nihilo(&dir.0, &["sim"])
    };
    let good = plays(source, program);
    assert_eq!((good["ok"].as_bool(), codes(&good)), (Some(true), vec![]), "{good:#}");
    let attacked = nihilo(&dir.0, &["redteam", "miswire"]);
    assert!(attacked["ok"] == true && !attacked["result"].is_null(), "{attacked:#}");

    let wired = source.replace("rrx: Res(4.7k)", "rrx: Res(1)").replace("V3V3 -- rbleed: Res(3.3k) -- GND", "");
    assert_ne!(wired, source);
    let fed = plays(&wired, program);
    assert!(fed["ok"] == false && fed["diagnostics"].to_string().contains("as `nihilo explain example` shows"), "{fed:#}");

    let by_hand = program.replace("button_pressed(&key)", "!hal_pin_read(BOARD_KEY)");
    assert_ne!(by_hand, program);
    assert_eq!(plays(source, &by_hand)["ok"], false);

    // `add` cannot know where the plug is to be, and says so.
    let blank = Dir::new("example-add");
    nihilo(&blank.0, &["init", "--name", "lamp"]);
    let added = nihilo(&blank.0, &["add", "world/terminal", "--name", "term"]);
    assert!(added["result"]["added"][0]["open"].to_string().contains("`nihilo explain example`"), "{added:#}");

    // Words that people ask for first lead there, also several of them without quotes.
    for asked in [&["serial"][..], &["printf"], &["serial", "port"]] {
        let found = nihilo(&dir.0, &[&["explain"], asked].concat());
        assert!(found["result"]["text"].as_str().is_some_and(|t| t.contains("`nihilo explain example`")), "{asked:?}: {found:#}");
    }
    let several = nihilo(&dir.0, &["explain", "press", "a", "button"]);
    assert_eq!(codes(&several), ["E010"]);
    assert!(several.to_string().contains("`nihilo explain press`, `nihilo explain button`"), "{several:#}");
}

/// What the gear of the guide does, and one that is asked for too much.
#[test]
fn a_gear_is_judged() {
    let dir = Dir::new("gear");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    let guide = include_str!("../../../docs/LANGUAGE.md");
    let from = guide.find("gear Reducer {").unwrap();
    let gear = &guide[from..from + guide[from..].find("\n```").unwrap()];
    let check = |torque: &str| {
        std::fs::write(&main, format!("{device}\n{}\n", gear.replace("torque 10Nm", torque))).unwrap();
        nihilo(&dir.0, &["check"])
    };
    let good = check("torque 10Nm");
    assert_eq!((good["ok"].as_bool(), codes(&good)), (Some(true), vec![]), "{good:#}");
    let safety = |v: &Value| v["result"]["gears"][0]["load"]["safety"].as_f64().unwrap();
    let warned = check("torque 30Nm");
    assert_eq!((warned["ok"].as_bool(), codes(&warned)), (Some(true), vec!["M005"]), "{warned:#}");
    assert!(safety(&good) > 2.0 && (1.0..2.0).contains(&safety(&warned)));
    let broken = check("torque 300Nm");
    assert_eq!((broken["ok"].as_bool(), codes(&broken)), (Some(false), vec!["M005"]), "{broken:#}");
    assert!(gear.contains("material \"PA12\""));
    std::fs::write(&main, format!("{device}\n{}\n", gear.replace("material \"PA12\"", "material \"TPU\""))).unwrap();
    let soft = nihilo(&dir.0, &["check"]);
    assert!(soft["ok"] == false && codes(&soft).contains(&"M005"), "{soft:#}");
    assert!(soft["result"]["gears"][0]["load"].is_null(), "{soft:#}");
}

/// A bracket that holds, one that is loaded too much, and one that nothing holds.
#[test]
fn loads_are_judged() {
    let dir = Dir::new("loads");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let device = std::fs::read_to_string(&main).unwrap();
    let check = |rest: &str| {
        let solid = format!("solid Arm {{ material \"6061\"\nmade milled\nbox bar 60mm x 10mm x 10mm\n{rest} }}\n");
        std::fs::write(&main, format!("{device}\n{solid}")).unwrap();
        nihilo(&dir.0, &["check"])
    };
    let good = check("hold bar.left\nload tip 100N along z on bar.right");
    assert_eq!((good["ok"].as_bool(), codes(&good)), (Some(true), vec![]), "{good:#}");
    // 276 MPa against 100 N x 60 mm x 6 / 1000 mm3.
    let safety = good["result"]["solids"][0]["loads"][0]["safety"].as_f64().unwrap();
    assert!((7.2..9.0).contains(&safety), "{safety}");
    let broken = check("hold bar.left\nload tip 1200N along z on bar.right");
    assert_eq!((broken["ok"].as_bool(), codes(&broken)), (Some(false), vec!["M007"]), "{broken:#}");
    // A bracket that breaks does not stop the circuit from running, only the package.
    let runs = nihilo(&dir.0, &["sim"]);
    let said = &runs["diagnostics"][0];
    assert_eq!((runs["ok"].as_bool(), codes(&runs), said["severity"].as_str()), (Some(true), vec!["M007"], Some("warning")), "{runs:#}");
    assert!(said["help"].as_str().unwrap().ends_with("the circuit runs without it, `nihilo fab` does not"), "{said:#}");
    assert!(!runs["result"]["runs"].as_array().unwrap().is_empty(), "{runs:#}");
    assert_eq!(codes(&nihilo(&dir.0, &["fab"])), ["M007"]);
    let loose = check("load tip 100N along z on bar.right");
    assert_eq!((loose["ok"].as_bool(), codes(&loose)), (Some(false), vec!["M007"]), "{loose:#}");
}

/// The sample is a start for one's own device, which goes by its own name.
#[test]
fn the_sample_takes_another_name() {
    let dir = Dir::new("renamed");
    assert_eq!(nihilo(&dir.0, &["init", "weather", "--from", "sentinel"])["result"]["name"], "weather");
    let project = dir.0.join("weather");
    let found = nihilo(&project, &["check"]);
    assert_eq!((found["ok"].as_bool(), found["result"]["device"].as_str()), (Some(true), Some("weather")), "{found:#}");
    let text = std::fs::read_to_string(project.join("hw/main.nhl")).unwrap();
    assert!(text.contains("device Weather {") && text.contains("expect term \"weather 0.1.0\""), "{text}");
    nihilo(&dir.0, &["init", "porch", "--from", "wifi"]);
    let text = std::fs::read_to_string(dir.0.join("porch/hw/main.nhl")).unwrap();
    assert!(text.contains("device Porch {"), "{text}");
    assert!(std::fs::read_to_string(dir.0.join("porch/nihilo.toml")).unwrap().contains("name = \"porch\""));
}

#[test]
fn add_wires_by_type() {
    let dir = Dir::new("add");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let wrote = |v: &Value| -> Vec<String> {
        assert_eq!(v["ok"], true, "{v:#}");
        v["result"]["added"][0]["wrote"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect()
    };

    let first = nihilo(&dir.0, &["add", "sensor/sht40", "--name", "env"]);
    assert_eq!(wrote(&first), ["env: Sht40", "V3V3 -- env.VDD", "GND -- env.VSS", "mcu.i2c(bus) -- env.i2c"]);
    assert_eq!(first["result"]["added"][0]["headers"][0], "sht40_drv.h");
    // The second device on the bus joins it; names stay unique.
    let second = nihilo(&dir.0, &["add", "display/oled-096"]);
    assert_eq!(wrote(&second)[3], "mcu.i2c(bus) -- oled096.i2c");
    let clash = nihilo(&dir.0, &["add", "sensor/sht40", "--name", "env"]);
    assert_eq!(wrote(&clash)[0], "env2: Sht40");
    let found: Vec<&str> = clash["result"]["findings"].as_array().unwrap().iter().map(|d| d["code"].as_str().unwrap()).collect();
    assert!(found.contains(&"C012"), "two sensors with one address: {found:?}");
    // What a regulator takes lies above what it makes, whatever the others run on.
    let regulator = nihilo(&dir.0, &["add", "power/ap2112k", "--name", "ldo"]);
    assert!(wrote(&regulator).contains(&"VBUS -- ldo.VIN".to_string()), "{regulator:#}");

    // An interface of one wire tells which function drives it.
    let lamp = nihilo(&dir.0, &["add", "led/ws2812b", "--name", "lamp"]);
    assert!(wrote(&lamp).contains(&"mcu.pwm(lamp) -- lamp.data".to_string()), "{lamp:#}");

    // Simulated parts go into the harness, links of a chain only get a `use`.
    nihilo(&dir.0, &["add", "world/terminal", "--name", "term"]);
    assert_eq!(wrote(&nihilo(&dir.0, &["add", "switch/ts1187a"])), [""; 0]);
    let text = std::fs::read_to_string(&main).unwrap();
    let harness = &text[text.find("harness {").unwrap()..];
    assert!(harness[..harness.find("\n    }").unwrap()].contains("term: Terminal"), "{text}");
    assert_eq!(text.matches("use sensor/sht40").count(), 1);
    assert!(text.contains("use switch/ts1187a"));
}

#[test]
fn add_makes_missing_supplies_but_not_voltages() {
    let dir = Dir::new("supply");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let bare = "device Thing {\n    net GND ground\n}\n";
    std::fs::write(&main, bare).unwrap();
    let refused = nihilo(&dir.0, &["add", "sensor/sht40"]);
    assert_eq!(codes(&refused), ["E061"]);
    assert_eq!(std::fs::read_to_string(&main).unwrap(), bare, "a refused package leaves no trace");

    let v = nihilo(&dir.0, &["add", "power/usb-c-3v3", "--name", "usb"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let text = std::fs::read_to_string(&main).unwrap();
    assert!(text.contains("net VBUS 5V") && text.contains("net V3V3 3.3V") && text.contains("usb.v3v3 -- V3V3"), "{text}");
    assert_eq!(nihilo(&dir.0, &["add", "sensor/sht40"])["ok"], true);
}

/// A device that has 5 V from a socket and 3.3 V from a regulator, and no controller yet.
fn two_supplies(name: &str) -> Dir {
    let dir = Dir::new(name);
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let text = "use power/usb-c-3v3\n\ndevice Thing {\n    net VBUS 5V\n    net V3V3 3.3V\n    net GND ground\n\n    usb: UsbPower\n    usb.vbus -- VBUS\n    usb.v3v3 -- V3V3\n    usb.gnd -- GND\n}\n";
    std::fs::write(dir.0.join("hw/main.nhl"), text).unwrap();
    dir
}

fn first_added(v: &Value, what: &str) -> Vec<String> {
    v["result"]["added"][0][what].as_array().unwrap_or_else(|| panic!("{v:#}")).iter().map(|x| x.as_str().unwrap().to_string()).collect()
}

fn news(v: &Value) -> Vec<String> {
    v["result"]["findings"].as_array().unwrap().iter().map(|d| format!("{} {}", d["code"], d["message"])).collect()
}

/// Of several supplies that a part can live on: one that stays within its limits whatever the
/// makers promise, and of those the one that a regulator keeps.
#[test]
fn add_takes_the_supply_that_fits_best() {
    let dir = two_supplies("best");
    // 2.7 V to 5.5 V: both would do.
    let mcu = nihilo(&dir.0, &["add", "mcu/ch32v003", "--name", "mcu"]);
    assert!(first_added(&mcu, "wrote").contains(&"V3V3 -- mcu.VDD".to_string()), "{mcu:#}");
    // From 3.3 V on: a regulator for 3.3 V may make less, and 5.5 V from the socket are allowed.
    let package = dir.0.join("packages/logic/fan/package.nhl");
    std::fs::create_dir_all(package.parent().unwrap()).unwrap();
    let text = "package \"0.1.0\"\nbrief \"a fan\"\npart Fan {\nclass other\nbrief \"a fan\"\n\
                pin 1 VDD power-in operating 3.3V..5.5V absolute -0.3V..6V\npin 2 GND ground\n\
                source { maker \"x\"; mpn \"y\" }\nfootprint \"F\" { dual 2 pitch 1mm span 4mm pad 1mm x 0.5mm }\nbody 3mm x 3mm x 1mm\n}\n";
    std::fs::write(package, text).unwrap();
    let fan = nihilo(&dir.0, &["add", "logic/fan", "--name", "fan"]);
    assert!(first_added(&fan, "wrote").contains(&"VBUS -- fan.VDD".to_string()), "{fan:#}");
    assert!(!news(&fan).iter().any(|f| f.contains("C003")), "{fan:#}");
    // 5.5 V would destroy this one, so the supply that is a little low at worst is the better, and is told.
    let lamp = nihilo(&dir.0, &["add", "led/ws2812b", "--name", "lamp"]);
    assert!(first_added(&lamp, "wrote").contains(&"V3V3 -- lamp.VDD".to_string()), "{lamp:#}");
    let found = news(&lamp);
    assert!(found.iter().any(|f| f.contains("C003")) && !found.iter().any(|f| f.contains("C004")), "{lamp:#}");
}

/// A button in a chain has no place of its own, but the name it was given.
#[test]
fn add_keeps_the_name_of_a_link() {
    let dir = two_supplies("link");
    let v = nihilo(&dir.0, &["add", "switch/ts1187a", "--name", "btn"]);
    assert!(first_added(&v, "open")[0].contains("-- btn: Button --"), "{v:#}");
}

/// The chip makes the voltage of its cores itself, with a coil that its package has ready.
#[test]
fn add_names_the_module_that_feeds_a_chip() {
    let dir = two_supplies("core");
    let bare = nihilo(&dir.0, &["add", "mcu/rp2350", "--type", "Rp2354a", "--name", "mcu"]);
    assert_eq!(codes(&bare), ["E061"]);
    let help = bare["diagnostics"][0]["help"].to_string();
    assert!(help.contains("Rp2354aCore") && !help.contains("add a package"), "{help}");
    let core = nihilo(&dir.0, &["add", "mcu/rp2350", "--type", "Rp2354aCore", "--name", "brain"]);
    assert_eq!(core["ok"], true, "{core:#}");

    // Its controller is reached through the module.
    let sensor = nihilo(&dir.0, &["add", "sensor/sht40", "--name", "env"]);
    assert!(first_added(&sensor, "wrote").contains(&"brain.mcu.i2c(bus) -- env.i2c".to_string()), "{sensor:#}");
    assert_eq!(first_added(&sensor, "open"), [""; 0]);
    let second = nihilo(&dir.0, &["add", "sensor/aht20", "--name", "skin"]);
    assert!(first_added(&second, "wrote").contains(&"brain.mcu.i2c(bus) -- skin.i2c".to_string()), "{second:#}");
    for v in [&sensor, &second] {
        assert!(!news(v).iter().any(|f| f.contains("C011")), "{v:#}");
    }
    nihilo(&dir.0, &["add", "memory/spi-flash", "--type", "W25q16", "--name", "disk"]);
    let card = nihilo(&dir.0, &["add", "memory/spi-flash", "--type", "W25q16", "--name", "spare"]);
    assert!(first_added(&card, "wrote").contains(&"brain.mcu.out(spare_cs) -- spare.CS".to_string()), "{card:#}");
}

/// Whatever is added, the device compiles afterwards, or nobody could add the next part.
#[test]
fn add_leaves_open_what_only_a_person_knows() {
    let dir = two_supplies("asked");
    nihilo(&dir.0, &["add", "mcu/ch32v003", "--name", "mcu"]);
    let y = nihilo(&dir.0, &["add", "crystal/yxc-3225", "--name", "y"]);
    assert_eq!(first_added(&y, "wrote"), [""; 0], "{y:#}");
    assert_eq!(first_added(&y, "open"), ["y: Crystal3225(hertz: ..)"]);
    let clamp = nihilo(&dir.0, &["add", "diode/bus-clamp"]);
    let open = first_added(&clamp, "open");
    assert_eq!(first_added(&clamp, "wrote"), [""; 0], "{clamp:#}");
    assert!(open[0].starts_with("busclamp: BusClamp(\"") && open[0].contains("PESD2CAN"), "{open:?}");
}

/// The select line of a bus belongs to the first part at it, and every further one gets an output.
#[test]
fn add_selects_every_part_of_a_bus_once() {
    for (mcu, of) in [("mcu/stm32f4", "Stm32f405rg"), ("mcu/rp2350", "Rp2354aCore")] {
        let dir = two_supplies(&format!("select-{of}"));
        nihilo(&dir.0, &["add", mcu, "--type", of, "--name", "brain"]);
        for (name, ty) in [("one", "W25q16"), ("two", "W25q32"), ("three", "W25q64")] {
            let v = nihilo(&dir.0, &["add", "memory/spi-flash", "--type", ty, "--name", name]);
            let wrote = first_added(&v, "wrote");
            let own = wrote.iter().filter(|l| l.contains(&format!("({name}_cs)"))).count();
            assert_eq!(own, usize::from(name != "one"), "{v:#}");
            assert!(!first_added(&v, "open").iter().any(|l| l.contains("cs")), "{v:#}");
            let new = v["result"]["findings"].as_array().unwrap();
            assert!(!new.iter().any(|f| f["severity"] == "error"), "{v:#}");
        }
        // The firmware knows the bus, whose line selects the first, and the outputs for the others.
        let header = nihilo(&dir.0, &["explain", "board.h"]).to_string();
        for name in ["BOARD_SPI ", "BOARD_TWO_CS ", "BOARD_THREE_CS "] {
            assert!(header.contains(&format!("#define {name}")), "{header}");
        }
        assert!(!header.contains("BOARD_ONE_CS"), "{header}");
    }
}

/// The pins of a part tell what goes where, more than their ranges and the names of a port do.
#[test]
fn add_reads_the_pins_of_a_part() {
    let dir = two_supplies("pins");
    nihilo(&dir.0, &["add", "mcu/ch32v003", "--name", "mcu"]);
    // The lower supply of this switch may be ground, and here there is no other.
    let switch = nihilo(&dir.0, &["add", "analog/multiplexer", "--type", "Mux4051", "--name", "choose"]);
    assert_eq!(switch["ok"], true, "{switch:#}");
    assert!(first_added(&switch, "wrote").contains(&"GND -- choose.VEE".to_string()), "{switch:#}");
    // It makes 3.3 V by itself, which it cannot do from 3.3 V.
    let hub = nihilo(&dir.0, &["add", "comms/usb-hub", "--name", "hub"]);
    assert!(first_added(&hub, "wrote").contains(&"VBUS -- hub.V5".to_string()), "{hub:#}");
    // It names its pins as a controller does: what one sends the other hears.
    let node = nihilo(&dir.0, &["add", "world/serial-node", "--type", "SerialNode", "--name", "far"]);
    let wires = first_added(&node, "wrote").join("\n");
    assert!(wires.contains("mcu.uart(far).tx -- far.RX\nmcu.uart(far).rx -- far.TX"), "{node:#}");
    assert!(!news(&node).iter().any(|f| f.contains("C007")), "{node:#}");
}

/// Two that change the source at the same time take turns, and neither loses the other's part.
#[test]
fn two_adds_at_once_both_count() {
    let dir = two_supplies("turns");
    let parts = [("sensor/sht40", "env"), ("sensor/tmp117", "skin"), ("led/ws2812b", "lamp"), ("sensor/bme280", "air")];
    std::thread::scope(|s| {
        for (package, name) in parts {
            let root = &dir.0;
            s.spawn(move || assert_eq!(nihilo(root, &["add", package, "--name", name])["ok"], true));
        }
    });
    let text = std::fs::read_to_string(dir.0.join("hw/main.nhl")).unwrap();
    for (package, name) in parts {
        assert!(text.contains(&format!("use {package}\n")) && text.contains(&format!("{name}: ")), "{package}: {text}");
    }
}

/// Whoever edits a package of the project knows that it changed.
#[test]
fn own_packages_change_without_a_word() {
    let dir = Dir::new("own");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, format!("use test/mark\n{text}")).unwrap();
    let package = dir.0.join("packages/test/mark/package.nhl");
    std::fs::create_dir_all(package.parent().unwrap()).unwrap();
    for version in ["1.0.0", "1.1.0"] {
        std::fs::write(&package, format!("package \"{version}\"\nmodule Mark {{ port gnd ground }}\n")).unwrap();
        assert_eq!(codes(&nihilo(&dir.0, &["check"])), [""; 0]);
        let lock = std::fs::read_to_string(dir.0.join("nihilo.lock")).unwrap();
        assert!(lock.contains("test/mark") && lock.contains(version), "{lock}");
    }
}

/// What is written for a later Nihilo may hold words that this one does not know: it says that, and not which word it is.
#[test]
fn what_is_written_for_a_later_nihilo_says_so() {
    let dir = Dir::new("later");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let (manifest, main) = (dir.0.join("nihilo.toml"), dir.0.join("hw/main.nhl"));
    let (told, text) = (std::fs::read_to_string(&manifest).unwrap(), std::fs::read_to_string(&main).unwrap());
    assert!(told.starts_with("nihilo = 1\n\n[device]\n"), "{told}");
    let answer = |told: &str| {
        std::fs::write(&manifest, told).unwrap();
        nihilo(&dir.0, &["check"])
    };
    let later = answer(&format!("{}colour = 7\n", told.replace("nihilo = 1", "nihilo = 2\nlanguage = \"new\"")));
    assert_eq!(codes(&later), ["E006"]);
    let said = &later["diagnostics"][0];
    assert!(said["message"].as_str().unwrap().contains("nihilo.toml is written for Nihilo 2, and this program knows 1"), "{said}");
    assert!(said["help"].as_str().unwrap().contains("newer program"), "{said}");
    assert_eq!(codes(&answer("nihilo = 2\n[machine]\nname = \"thing\"\nwings = 2\n")), ["E006"]);
    // Nobody has to say it.
    assert_eq!(codes(&answer(&told.replace("nihilo = 1\n\n", ""))), [""; 0]);
    for wrong in ["nihilo = 0", "nihilo = \"1\"", "nihilo = 1.5", "nihilo = -1"] {
        let said = answer(&told.replace("nihilo = 1", wrong));
        assert_eq!(codes(&said), ["E002"], "{wrong}");
        assert!(said["diagnostics"][0]["help"].as_str().unwrap().contains("`nihilo = 1`"), "{said}");
    }
    let below = answer(&told.replace("nihilo = 1\n\n[device]", "[device]\nnihilo = 1"));
    assert_eq!(codes(&below), ["E002"]);
    assert!(below["diagnostics"][0]["help"].as_str().unwrap().contains("above `[device]`"), "{below}");

    std::fs::write(&manifest, &told).unwrap();
    std::fs::write(&main, format!("use test/mark\n{}", text.replacen(" {\n", " {\n    mark: Mark\n    mark.gnd -- GND\n", 1))).unwrap();
    let package = dir.0.join("packages/test/mark/package.nhl");
    std::fs::create_dir_all(package.parent().unwrap()).unwrap();
    let answer = |needs: &str, more: &str| {
        std::fs::write(&package, format!("package \"1.0.0\"{needs}\nmodule Mark {{ port gnd ground }}\n{more}")).unwrap();
        nihilo(&dir.0, &["check"])
    };
    assert_eq!(codes(&answer("\nneeds nihilo 1", "")), [""; 0]);
    for needs in ["\nneeds nihilo 2", "; needs nihilo 2 // for the \u{a7}"] {
        let later = answer(needs, "\u{a7} what = { no one )\n");
        assert_eq!(codes(&later), ["E006"], "{needs}");
        let said = &later["diagnostics"][0];
        assert!(said["message"].as_str().unwrap().contains("the package test/mark is written for Nihilo 2"), "{said}");
        assert_eq!(said["span"]["line"], if needs.starts_with(';') { 1 } else { 2 }, "{said}");
    }
    for (needs, code) in [("0", "E021"), ("1 2", "E021"), ("\"1\"", "E021"), ("", "E021"), ("1\nneeds nihilo 1", "E041")] {
        assert_eq!(codes(&answer(&format!("\nneeds nihilo {needs}"), "")), [code], "{needs}");
    }
    assert_eq!(codes(&answer("\nneeds water 1", "")), ["E021"]);
}

/// A new project says for which Nihilo it is, and each device of a machine does.
#[test]
fn a_new_project_says_what_it_is_written_for() {
    for from in ["blank", "battery", "wifi", "sentinel", "lever", "gripper", "arm", "walker"] {
        let dir = Dir::new(&format!("for-{from}"));
        let made = nihilo(&dir.0, &["init", "--name", "thing", "--from", from]);
        let files = made["result"]["files"].as_array().unwrap().iter().map(|f| f.as_str().unwrap());
        let manifests: Vec<&str> = files.filter(|f| f.ends_with("nihilo.toml")).collect();
        assert!(!manifests.is_empty(), "{made}");
        for file in manifests {
            let text = std::fs::read_to_string(dir.0.join(file)).unwrap();
            assert!(text.starts_with("nihilo = 1\n\n") && text.matches("nihilo = ").count() == 1, "{from} {file}: {text}");
        }
    }
}

/// A board that exists has its pins in `nihilo.lock`. Whoever brings it without that file is told, once.
#[test]
fn a_lost_lock_file_is_told() {
    let dir = Dir::new("lost");
    nihilo(&dir.0, &["init", "--name", "thing", "--from", "battery"]);
    let told = || {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&dir.0).arg("check").output().unwrap();
        String::from_utf8(out.stdout).unwrap().contains("there was no nihilo.lock: the pins of ")
    };
    assert_eq!((told(), told()), (true, false));
    std::fs::remove_file(dir.0.join("nihilo.lock")).unwrap();
    assert_eq!(nihilo(&dir.0, &["check"])["result"]["pins_chosen_anew"], true);
    assert_eq!(nihilo(&dir.0, &["check"])["result"]["pins_chosen_anew"], false);
}

/// The same button in another package: what somebody wrote for the one works for the other.
#[test]
fn a_package_uses_the_files_of_another() {
    let dir = Dir::new("lent");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let package = dir.0.join("packages/switch/small/package.nhl");
    std::fs::create_dir_all(package.parent().unwrap()).unwrap();
    let text = |uses: &str| {
        format!(
            "package \"1.0.0\"\n{uses}\npart Button {{\nclass switch\npin 1 A passive\npin 2 B passive\nthrough A B\n\
             stimulus pressed 0 0..1 \"a finger\"\nstimulus bounce 10ms 0ms..20ms \"how long it bounces\"\n\
             model {{ switch contact A B ron 0.1ohm roff 50Mohm }}\nbehavior \"switch/ts1187a/contact.c\" {{ symbol button }}\n\
             driver \"switch/ts1187a/button.c\" \"switch/ts1187a/button.h\"\nsource {{ maker \"x\"; mpn \"y\"; by-hand }}\n\
             footprint \"F\" {{ dual 2 pitch 1mm span 4mm pad 1mm x 1mm }}\nbody 3mm x 3mm x 1mm\n}}\n"
        )
    };
    std::fs::write(&package, text("")).unwrap();
    let main = dir.0.join("hw/main.nhl");
    let source = std::fs::read_to_string(&main).unwrap();
    let wires = "    b: Button\n    mcu.in(key) -- b.A\n    b.B -- GND\n    pull: Res(10k)\n    V3V3 -- pull -- mcu.in(key)\n    board {";
    let source = source
        .replacen("    board {", wires, 1)
        .replace("scenario alive", "scenario press for 600ms { at 400ms press b for 100ms; expect pulses status 1 }\n\nscenario alive");
    std::fs::write(&main, format!("use switch/small\n{source}")).unwrap();
    let found = nihilo(&dir.0, &["check"]);
    let wrong = &found["diagnostics"][0];
    assert_eq!(
        (&wrong["code"], &wrong["help"]),
        (&"E023".into(), &"to take it from there, write `use switch/ts1187a` above the part".into()),
        "{found:#}"
    );

    std::fs::write(&package, text("use switch/ts1187a")).unwrap();
    // The driver sees one press, the model has bounced.
    let c = "#include \"board.h\"\n#include \"button.h\"\nint main(void) {\nbutton_state b;\nhal_pin_mode(BOARD_STATUS, HAL_OUT);\n\
             button_init(&b, BOARD_KEY, HAL_IN);\nfor (;;) {\nhal_pin_write(BOARD_STATUS, button_held(&b) > 0);\nhal_sleep_ms(1);\n}\n}\n";
    std::fs::write(dir.0.join("fw/main.c"), c).unwrap();
    let ran = nihilo(&dir.0, &["sim", "press"]);
    assert_eq!(ran["ok"], true, "{ran:#}");
    let lock = std::fs::read_to_string(dir.0.join("nihilo.lock")).unwrap();
    assert!(lock.contains("switch/small") && lock.contains("switch/ts1187a"), "{lock}");
    let header = nihilo(&dir.0, &["explain", "button.h"])["result"].to_string();
    assert_eq!(header.matches("of package switch/ts1187a").count(), 1, "{header}");
}

/// Who reads that something went wrong at an address wants to know which line that is. The second time the run is
/// taken from the cache, though the line stands elsewhere by then.
#[test]
fn a_program_that_goes_wrong_is_told_by_its_line() {
    let dir = Dir::new("lines");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let program = |above: &str| {
        let c = format!(
            "#include \"board.h\"\n#include \"hal.h\"\n{above}__attribute__((noinline)) static void go_wrong(void) {{\n    hal_pin_mode(BOARD_STATUS, \
             HAL_OUT);\n    __asm__ volatile(\".word 0xffffffff\");\n}}\nint main(void) {{\n    go_wrong();\n    for (;;) {{\n    }}\n}}\n"
        );
        std::fs::write(dir.0.join("fw/main.c"), c).unwrap();
        nihilo(&dir.0, &["sim"]).to_string()
    };
    let (first, second) = (program(""), program("// Something new\n\n"));
    assert!(first.contains("illegal instruction 0xffffffff at 0x") && first.contains(" (in `go_wrong`, fw/main.c:5)"), "{first}");
    assert!(second.contains(" (in `go_wrong`, fw/main.c:7)") && second.contains("\"kept\":[\""), "{second}");
}

/// Pins may be called anything, and what `add` writes has to be read again.
#[test]
fn add_writes_odd_names_of_pins() {
    let dir = Dir::new("odd");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let package = dir.0.join("packages/logic/odd/package.nhl");
    std::fs::create_dir_all(package.parent().unwrap()).unwrap();
    let text = "package \"1.0.0\"\npart Odd {\nclass logic\npin 1 \"V+\" power-in operating 3V..3.6V\npin 2 2G ground\n\
                pin 3 1B input vih 2V vil 1V\npin 4 \"Q-\" output supply \"V+\"\n\
                source { maker \"x\"; mpn \"y\" }\nfootprint \"F\" { dual 4 pitch 1mm span 4mm pad 1mm x 0.5mm }\nbody 3mm x 3mm x 1mm\n}\n";
    std::fs::write(package, text).unwrap();
    let added = nihilo(&dir.0, &["add", "logic/odd", "--name", "odd"]);
    assert_eq!(added["ok"], true, "{added:#}");
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    assert!(text.contains("V3V3 -- odd.\"V+\"") && text.contains("GND -- odd.2G"), "{text}");
    let open: Vec<&str> = added["result"]["added"][0]["open"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
    let wires: Vec<&str> = open.iter().map(|x| x.split("  (").next().unwrap()).collect();
    assert_eq!(wires, ["mcu.out(p1b) -- odd.1B", "mcu.in(q) -- odd.\"Q-\""]);
    let end = text.find("    board {").unwrap();
    std::fs::write(&main, format!("{}{}\n{}", &text[..end], wires.join("\n"), &text[end..])).unwrap();
    let found = nihilo(&dir.0, &["check"]);
    let errors = found["diagnostics"].as_array().unwrap().iter().filter(|d| d["severity"] == "error").count();
    assert_eq!(errors, 0, "{found:#}");
}

#[test]
fn add_inserts_lines_and_touches_nothing_else() {
    let dir = Dir::new("lines");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    for name in ["foo bar", "3x", "a--b", "", "x: Res(1k) -- GND //"] {
        assert_eq!(codes(&nihilo(&dir.0, &["add", "sensor/sht40", "--name", name])), ["E021"], "{name}");
        assert_eq!(std::fs::read_to_string(&main).unwrap(), text);
    }
    // Some editors end lines with two characters.
    let text = text.replace('\n', "\r\n");
    std::fs::write(&main, &text).unwrap();
    assert_eq!(nihilo(&dir.0, &["add", "sensor/sht40"])["ok"], true);
    let after = std::fs::read_to_string(&main).unwrap();
    assert!(after.contains("sht40: Sht40\r\n"), "{after:?}");
    assert_eq!(after.matches('\n').count(), after.matches("\r\n").count());
    let mut lines = after.split_inclusive('\n');
    assert!(text.split_inclusive('\n').all(|old| lines.any(|l| l == old)), "{after:?}");
    // A line behind the last wire would be outside.
    let tight = "use mcu/ch32v003\ndevice X {\nnet V3 3.3V\nnet GND ground\nmcu: Ch32v003\nmcu.VDD -- V3\nmcu.VSS -- GND }\n";
    std::fs::write(&main, tight).unwrap();
    assert_eq!(codes(&nihilo(&dir.0, &["add", "sensor/sht40"])), ["E020"]);
    assert_eq!(std::fs::read_to_string(&main).unwrap(), tight);
}

/// The same lock file, but for the hash of the first package that did not come from the project.
fn as_if_changed(lock: &Path) -> (String, String) {
    let text = std::fs::read_to_string(lock).unwrap();
    let at = text.find("sha256 = \"").unwrap() + 10;
    let other = format!("{}{}{}", &text[..at], "0".repeat(64), &text[at + 64..]);
    std::fs::write(lock, &other).unwrap();
    (text, other)
}

/// A device was judged with the packages that its lock file names. Others are an error for every command, and only `update` takes them.
#[test]
fn a_lock_file_locks() {
    let dir = Dir::new("lock");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    assert_eq!(nihilo(&dir.0, &["check"])["ok"], true);
    let lock = dir.0.join("nihilo.lock");
    let (text, other) = as_if_changed(&lock);
    assert!(text.contains("\nformat = 1\n") && text.contains(concat!("from = \"nihilo ", env!("CARGO_PKG_VERSION"), "\"")), "{text}");
    for command in [&["check"][..], &["check", "--locked"], &["sim"], &["redteam"], &["fab"], &["view"]] {
        let found = nihilo(&dir.0, command);
        assert_eq!((found["ok"].clone(), &codes(&found)[..1]), (false.into(), &["E012"][..]), "{command:?}: {found:#}");
        assert_eq!(std::fs::read_to_string(&lock).unwrap(), other, "{command:?}");
    }
    // Two states with other packages are compared, for that is what one wants to know.
    assert_eq!(nihilo(&dir.0, &["diff", "."])["ok"], true);

    let shown = nihilo(&dir.0, &["update", "--show"]);
    let told = shown["result"]["packages"].as_array().unwrap();
    assert!(told.len() == 1 && told[0].as_str().unwrap().contains(": another content under the same version "), "{shown:#}");
    assert_eq!((&shown["result"]["written"], std::fs::read_to_string(&lock).unwrap()), (&false.into(), other));
    let taken = nihilo(&dir.0, &["update"]);
    assert_eq!((&taken["result"]["written"], &taken["result"]["packages"]), (&true.into(), &shown["result"]["packages"]));
    assert_eq!(std::fs::read_to_string(&lock).unwrap(), text);
    assert_eq!(nihilo(&dir.0, &["check", "--locked"])["ok"], true);
    assert_eq!(nihilo(&dir.0, &["update"])["result"]["packages"], serde_json::json!([]));

    // Where the device does not compile with them, nothing is written.
    let (_, other) = as_if_changed(&lock);
    let main = dir.0.join("hw/main.nhl");
    let source = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, source.replacen("    board {", "    x: Nothing\n    board {", 1)).unwrap();
    let broken = nihilo(&dir.0, &["update"]);
    assert_eq!((codes(&broken), &broken["result"]["written"]), (vec!["E030"], &false.into()), "{broken:#}");
    assert_eq!(std::fs::read_to_string(&lock).unwrap(), other);
}

/// Which pins a board has stands in the same file, and stays when the packages change. That the file is older than its number
/// does not matter to either.
#[test]
fn an_update_keeps_the_pins() {
    let dir = Dir::new("lock-pins");
    nihilo(&dir.0, &["init", "--name", "thing", "--from", "battery"]);
    nihilo(&dir.0, &["check"]);
    let lock = dir.0.join("nihilo.lock");
    let text = std::fs::read_to_string(&lock).unwrap();
    let (before, pins) = text.split_once("[pins]").unwrap();
    // The source names no pin for these: a row that is turned round has to stay turned round.
    let mut rows: Vec<&str> = pins.trim().lines().collect();
    let names: Vec<String> = rows.iter().map(|r| r.split(" = ").nth(1).unwrap().to_string()).collect();
    let single: Vec<usize> = (0..rows.len()).filter(|i| !names[*i].contains(',')).collect();
    let swapped: Vec<String> = match single[..] {
        [a, b, ..] => {
            let of = |i: usize, to: usize| format!("{} = {}", rows[i].split(" = ").next().unwrap(), names[to]);
            vec![of(a, b), of(b, a)]
        }
        _ => Vec::new(),
    };
    if let [a, b] = &swapped[..] {
        (rows[single[0]], rows[single[1]]) = (a, b);
    }
    let old = before.replace("format = 1\n", "").lines().filter(|l| !l.starts_with("from = ")).collect::<Vec<_>>().join("\n");
    std::fs::write(&lock, format!("{old}\n[pins]\n{}\n", rows.join("\n"))).unwrap();
    as_if_changed(&lock);
    assert_eq!(codes(&nihilo(&dir.0, &["check"])), ["E012"]);
    let done = nihilo(&dir.0, &["update"]);
    assert_eq!((&done["result"]["written"], &done["result"]["pins"]), (&true.into(), &serde_json::json!([])), "{done:#}");
    let now = std::fs::read_to_string(&lock).unwrap();
    assert!(!swapped.is_empty() && swapped.iter().all(|row| now.contains(&**row)), "{swapped:?}\n{now}");
    assert!(now.starts_with(before), "{now}");
}

/// A scenario that expects nothing passes whatever the device does.
#[test]
fn a_package_takes_a_promise() {
    let dir = Dir::new("promise");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    let mute: Vec<&str> = text.lines().filter(|l| !l.trim_start().starts_with("expect")).collect();
    std::fs::write(&main, mute.join("\n")).unwrap();
    assert_eq!(codes(&nihilo(&dir.0, &["fab"])), ["E040"]);
    // An earlier package must not be taken for one of this run.
    std::fs::create_dir_all(dir.0.join("build/fab")).unwrap();
    assert_eq!(codes(&nihilo(&dir.0, &["fab"])), ["E040", "F040"]);
}

/// Whoever repairs a device wants to know what the others did.
#[test]
fn a_run_that_breaks_down_hides_no_other() {
    let dir = Dir::new("bomb");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let write = |name: &str, text: &str| {
        let path = dir.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "packages/test/bomb/package.nhl",
        "package \"1.0.0\"\npart Bomb {\n    class harness\n    pin 1 A input vih 2V vil 0.8V\n    pin 2 GND ground\n\
         \x20   stimulus fuse 0 0..1 \"lit or not\"\n    behavior \"bomb.c\" { symbol bomb }\n}\n",
    );
    write(
        "packages/test/bomb/bomb.c",
        "#include \"nh_model.h\"\n\nstatic void stimulus(nh_part *p, void *memory, int id, double value) {\n    (void)p, (void)memory, (void)id;\n\
         \x20   if (value > 0.5) {\n        *(volatile int *)(uintptr_t)16 = 1;\n    }\n}\n\n\
         const nh_model bomb = {.name = \"bomb\", .state_size = 1, .stimulus = stimulus};\n",
    );
    let main = std::fs::read_to_string(dir.0.join("hw/main.nhl")).unwrap();
    let host = "        host: UsbHost\n";
    assert!(main.contains(host));
    let main = main.replace(host, &format!("{host}        bomb: Bomb\n        bomb.A -- V3V3\n        bomb.GND -- GND\n"));
    write(
        "hw/main.nhl",
        &format!("use test/bomb\n{main}\nscenario bang for 100ms {{\n    at 50ms set bomb.fuse 1\n    expect volts GND 0V..0V\n}}\n"),
    );

    let said = nihilo(&dir.0, &["sim"]);
    assert_eq!(codes(&said), ["S021"], "{said:#}");
    assert!(said["diagnostics"][0]["message"].as_str().unwrap().starts_with("scenario `bang`: "), "{said:#}");
    let runs: Vec<_> = said["result"]["runs"].as_array().unwrap().iter().map(|r| (&r["scenario"], &r["passed"])).collect();
    assert_eq!(runs, [(&"alive".into(), &true.into())]);
    // There is no package, and a page of all that is known.
    let said = nihilo(&dir.0, &["fab"]);
    assert_eq!(codes(&said), ["S021"], "{said:#}");
    assert_eq!((&said["result"]["page"], &said["result"]["package"]), (&"build/view.html".into(), &false.into()));
    let missing: Vec<&str> = said["result"]["missing"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert_eq!(missing, ["situations", "attacks", "plan", "coverage"]);
    assert!(dir.0.join("build/view.html").exists() && !dir.0.join("build/fab").exists());
}

/// A heater of 5 A behind two contacts for 3 A each, which nobody has to lay out a board to see.
#[test]
fn a_contact_with_too_much_is_told_by_the_simulation() {
    let dir = Dir::new("contact");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let manifest = std::fs::read_to_string(dir.0.join("nihilo.toml")).unwrap();
    let manifest: String = manifest.lines().filter(|l| !l.starts_with("firmware")).flat_map(|l| [l, "\n"]).collect();
    std::fs::write(dir.0.join("nihilo.toml"), manifest).unwrap();
    let device = |amps: &str| {
        format!(
            "use connector/header\nuse passive\nuse world/bench-supply\nuse world/bench-load\n\ndevice Thing {{\n    brief \"Passes current on\"\n    net VIN 5V\n    \
             net GND ground\n    plug: Header4\n    plug.P1 -- VIN\n    plug.P2 -- GND\n    VIN -- r: Res(10k) -- GND\n    \
             out: Header4\n    out.P1 -- VIN\n    out.P2 -- GND\n    harness {{\n        power: BenchSupply\n        power.P -- plug.P1\n        \
             power.N -- GND\n        heater: BenchLoad\n        heater.P -- out.P1\n        heater.N -- out.P2\n    }}\n    \
             board {{ size 30mm x 20mm }}\n}}\n\nscenario warms for 100ms {{\n    set heater.amps {amps}\n    expect volts VIN 4.5V..5.5V\n}}\n"
        )
    };
    let said = |amps: &str| {
        std::fs::write(dir.0.join("hw/main.nhl"), device(amps)).unwrap();
        nihilo(&dir.0, &["sim"])
    };
    let much = said("5A");
    assert!(codes(&much).contains(&"P012"), "{much:#}");
    assert!(!codes(&said("1A")).contains(&"P012"));
}

/// WCH allows 10 mA out of V3 of a CH343P; its regulator gives more, so nothing breaks down that would show it.
#[test]
fn a_supply_of_a_chip_that_feeds_too_much() {
    let dir = Dir::new("supply-pin");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let manifest = std::fs::read_to_string(dir.0.join("nihilo.toml")).unwrap();
    let manifest: String = manifest.lines().filter(|l| !l.starts_with("firmware")).flat_map(|l| [l, "\n"]).collect();
    std::fs::write(dir.0.join("nihilo.toml"), manifest).unwrap();
    let device = |ohms: &str| {
        format!(
            "use comms/usb-serial\nuse connector/header\nuse passive\nuse world/bench-supply\n\ndevice Thing {{\n    brief \"Feeds others\"\n    \
             net VIN 5V\n    net V3 3.3V\n    net GND ground\n    plug: Header4\n    plug.P1 -- VIN\n    plug.P2 -- GND\n    uart: Ch343p\n    \
             uart.VIO -- V3; uart.VDD5 -- VIN; uart.VBUS -- VIN; uart.GND -- GND; uart.V3 -- V3\n    \
             V3 -- load: Res({ohms}) -- GND\n    harness {{\n        power: BenchSupply\n        power.P -- plug.P1\n        \
             power.N -- GND\n    }}\n    board {{ size 30mm x 20mm }}\n}}\n\nscenario feeds for 100ms {{\n    expect volts VIN 4.5V..5.5V\n}}\n"
        )
    };
    let said = |ohms: &str| {
        std::fs::write(dir.0.join("hw/main.nhl"), device(ohms)).unwrap();
        nihilo(&dir.0, &["sim"])
    };
    // 3.3 V over 330 ohm would be the limit.
    let much = said("150ohm");
    let found = much["diagnostics"].as_array().unwrap().iter().find(|x| x["code"] == "P012").unwrap_or_else(|| panic!("{much:#}"));
    assert_eq!((&found["severity"], &found["data"]["max_amps"]), (&"error".into(), &0.01.into()), "{found:#}");
    let amps = found["data"]["amps"].as_f64().unwrap();
    assert!((0.019..0.023).contains(&amps), "{amps}");
    let little = said("470ohm");
    assert!(!codes(&little).contains(&"P012"), "{little:#}");
}

/// `nihilo check --json > answer.json` on a full disk.
#[cfg(target_os = "linux")]
/// Who thinks in Chinese names things in Chinese, in the hardware and in the firmware.
#[test]
fn names_of_all_scripts() {
    let dir = Dir::new("names");
    let made = nihilo(&dir.0, &["init", "小夜灯 2"]);
    assert_eq!(made["result"]["name"], "小夜灯-2", "{made:#}");
    let project = dir.0.join("小夜灯 2");
    let rename = |file: &str, pairs: &[(&str, &str)]| {
        let path = project.join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(pairs.iter().all(|(old, _)| text.contains(old)), "{text}");
        std::fs::write(&path, pairs.iter().fold(text, |t, (old, new)| t.replace(old, new))).unwrap();
    };
    let names = [("device 小夜灯2", "device 夜灯"), ("status", "指示灯"), ("rled", "限流电阻"), ("V3V3", "主电源"), ("alive", "上电")];
    rename("hw/main.nhl", &names);
    rename("fw/main.c", &[("BOARD_STATUS", "BOARD_指示灯")]);
    let said = nihilo(&project, &["sim"]);
    assert_eq!((said["ok"].as_bool(), codes(&said)), (Some(true), vec![]), "{said:#}");
    assert_eq!(said["result"]["runs"][0]["scenario"], "上电");
}

#[test]
fn an_answer_that_gets_lost_is_a_failure() {
    let dir = Dir::new("lost");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let full = std::fs::File::options().write(true).open("/dev/full").unwrap();
    let mut check = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo"));
    let out = check.current_dir(&dir.0).args(["check", "--json"]).stdout(full).output().unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8(out.stderr).unwrap().starts_with("cannot write the answer"));
}

#[test]
fn mistakes_have_codes() {
    let dir = Dir::new("mistakes");
    assert_eq!(codes(&nihilo(&dir.0, &["check"])), ["E001"]);
    nihilo(&dir.0, &["init", "--name", "thing"]);
    assert_eq!(codes(&nihilo(&dir.0, &["add", "sensor/sht41"])), ["E010"]);
    assert_eq!(codes(&nihilo(&dir.0, &["add", "passive", "--type", "Coil"])), ["E030"]);
    assert_eq!(codes(&nihilo(&dir.0, &["explain", "C999"])), ["E010"]);
    // What was added to a device with errors is no news.
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, text.replace("for 3s", "for 3s 4s")).unwrap();
    assert_eq!(codes(&nihilo(&dir.0, &["check"])), ["E021"]);
    for known in ["language", "packages", "workflow", "C013", "Buzzer", "mcu/ch32v003"] {
        assert_eq!(nihilo(&dir.0, &["explain", known])["ok"], true, "{known}");
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).args(["explain", known]).output().unwrap();
        assert!(out.stdout.ends_with(b"\n") && !out.stdout.ends_with(b"\n\n"), "{known}");
    }
}

/// The supply comes up without firmware, too, but nobody orders empty chips.
#[test]
fn no_package_with_an_empty_chip() {
    let dir = Dir::new("empty-chip");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    for (file, gone) in [("nihilo.toml", "firmware ="), ("hw/main.nhl", "expect frequency")] {
        let path = dir.0.join(file);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(gone));
        std::fs::write(&path, text.lines().filter(|l| !l.contains(gone)).map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    }
    assert_eq!(nihilo(&dir.0, &["sim"])["ok"], true);
    let v = nihilo(&dir.0, &["fab"]);
    assert_eq!((v["ok"].as_bool(), codes(&v)), (Some(false), vec!["C050", "C050"]));
    assert!(!dir.0.join("build/fab").exists());
    // The board alone can be looked at.
    let v = nihilo(&dir.0, &["fab", "--draft"]);
    assert_eq!(v["ok"], true, "{v}");
    assert!(v["result"]["coverage"].is_null() && v.to_string().contains("has no firmware yet"), "{v}");
}

/// Two controllers, two programs: compiled, checked and explained, but not simulated.
#[test]
fn a_program_for_each_controller() {
    let dir = Dir::new("two-controllers");
    let chip = |name: &str| {
        format!(
            "{name}: Ch32v003\nV3 -- {name}.VDD\nGND -- {name}.VSS\n{name}.PD1 -- tp_{name}: TestPoint\n\
             {name}.out(lamp) -- r_{name}: Res(1k) -- d_{name}: Led(green) -- GND\n"
        )
    };
    let hardware = format!(
        "use mcu/ch32v003\nuse passive\nuse led/indicator\nuse connector/header\ndevice Pair {{\nnet V3 3.3V\nnet GND ground\nin: Header4\nin.P1 -- V3\nin.P4 -- GND\n{}{}hub.uart(link) -- radio.uart(host)\n}}\nscenario quiet for 10ms {{ }}\n",
        chip("hub"),
        chip("radio")
    );
    let program = |name: &str| {
        format!(
            "#include \"board.h\"\n#include \"hal.h\"\nstatic const hal_uart line = {name};\nint main(void) {{ hal_pin_write(BOARD_LAMP, RATE); (void)line; }}\n"
        )
    };
    std::fs::create_dir_all(dir.0.join("fw")).unwrap();
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    let manifest = "[device]\nname = \"pair\"\ndefines = { RATE = \"1\" }\n[firmware.hub]\nsources = [\"fw/hub.c\"]\n\
                    [firmware.radio]\nsources = [\"fw/radio.c\"]\n";
    for (file, text) in [
        ("nihilo.toml", manifest.into()),
        ("hw/main.nhl", hardware),
        ("fw/hub.c", program("BOARD_LINK")),
        ("fw/radio.c", program("BOARD_HOST")),
    ] {
        std::fs::write(dir.0.join(file), text).unwrap();
    }
    let v = nihilo(&dir.0, &["check"]);
    assert_eq!(v["ok"], true, "{v:#}");
    let v = nihilo(&dir.0, &["explain", "board.h"]);
    let text = v["result"]["text"].as_str().unwrap_or_else(|| panic!("{v:#}"));
    assert!(text.contains("BOARD_LINK") && text.contains("BOARD_HOST") && text.contains("radio"), "{text}");
    let v = nihilo(&dir.0, &["sim"]);
    assert_eq!(v["ok"], true, "{v:#}");
}

/// A project whose hardware is this text.
fn with_hardware(dir: &Dir, text: &str) -> Value {
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    std::fs::write(dir.0.join("nihilo.toml"), "[device]\nname = \"x\"\n").unwrap();
    std::fs::write(dir.0.join("hw/main.nhl"), text).unwrap();
    nihilo(&dir.0, &["check"])
}

/// A key is let go, and nothing happens afterwards: the table shows an edge there and no slope until the end of the run.
#[test]
fn an_edge_is_drawn_as_one() {
    let dir = Dir::new("edge");
    let device = "use passive, switch/ts1187a, world/bench-supply
device Key {
    net V 3.3V
    net KEY
    net GND ground
    V -- up: Res(10k) -- KEY
    KEY -- c: Cap(100pF) -- GND
    KEY -- sw: Button -- GND
    harness {
        s: BenchSupply
        s.P -- V
        s.N -- GND
    }
}
scenario held for 3s {
    set s.volts 3.3V
    press sw for 1.2s
}
";
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    std::fs::write(dir.0.join("nihilo.toml"), "[device]\nname = \"key\"\nhardware = \"hw/main.nhl\"\n").unwrap();
    std::fs::write(dir.0.join("hw/main.nhl"), device).unwrap();
    for exact in [&[][..], &["--exact"]] {
        let found = nihilo(&dir.0, &[&["sim", "held", "--wave", "KEY"], exact].concat());
        assert_eq!(found["ok"], true, "{found:#}");
        let table = std::fs::read_to_string(dir.0.join("build/sim/held/KEY.csv")).unwrap();
        let points: Vec<(f64, f64)> =
            table.lines().skip(1).map(|l| l.split_once(',').unwrap()).map(|(t, v)| (t.parse().unwrap(), v.parse().unwrap())).collect();
        // Straight lines between the points, a millisecond after the last contact and long after it.
        let at = |t: f64| {
            let w = points.windows(2).find(|w| w[0].0 <= t && t <= w[1].0).unwrap();
            w[0].1 + (w[1].1 - w[0].1) * (t - w[0].0) / (w[1].0 - w[0].0).max(1e-12)
        };
        assert!(at(1.0) < 0.01 && (3.29..3.31).contains(&at(1.21)) && (3.29..3.31).contains(&at(2.0)), "{exact:?}: {table}");
        assert_eq!(points.last().unwrap().0, 3.0);
    }
}

/// 5 V, a key with 10 kohm that is held for 1.2 s of 3 s, 47 kohm that somebody forgot, and a regulator with 47 kohm.
/// Currents by Ohm's law.
#[test]
fn who_takes_the_current() {
    let dir = Dir::new("who");
    let device = "\
use passive, switch/ts1187a, power/ap2112k, world/bench-supply
device Rests {
    net V 5V
    net OUT 3.3V
    net KEY
    net GND ground
    V -- up: Res(10k) -- KEY
    KEY -- sw: Button -- GND
    V -- forgotten: Res(47k) -- GND
    V -- c: Cap(1uF) -- GND
    reg: Ap2112k33
    reg.VIN -- V
    reg.EN -- V
    reg.GND -- GND
    reg.VOUT -- OUT
    OUT -- load: Res(47k) -- GND
    OUT -- co: Cap(1uF) -- GND
    harness {
        s: BenchSupply
        s.P -- V
        s.N -- GND
    }
}
scenario held for 3s {
    set s.volts 5V
    press sw for 1.2s
}
";
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    std::fs::write(dir.0.join("nihilo.toml"), "[device]\nname = \"rests\"\nhardware = \"hw/main.nhl\"\n").unwrap();
    std::fs::write(dir.0.join("hw/main.nhl"), device).unwrap();
    // The second time from what was kept.
    for _ in 0..2 {
        let found = nihilo(&dir.0, &["sim", "held", "--who", "V", "--who", "OUT"]);
        assert_eq!(found["ok"], true, "{found:#}");
        let who = found["result"]["who"].as_array().unwrap();
        println!("{}\n{who:#?}", found["text"].as_str().unwrap_or_default());
        assert_eq!((who.len(), &who[0]["net"], &who[1]["net"], &who[0]["end_seconds"]), (2, &json!("V"), &json!("OUT"), &json!(1.0)));
        let share = |net: usize, part: &str| {
            let shares = who[net]["shares"].as_array().unwrap();
            let s = shares.iter().find(|s| s["part"] == part).unwrap_or_else(|| panic!("no {part}: {who:#?}"));
            (s["way"].as_str().unwrap().to_string(), s["amps"].as_f64().unwrap() * 1e6, s["at_end"].as_f64().unwrap() * 1e6)
        };
        let near = |(way, amps, end): (String, f64, f64), wanted: (&str, f64, f64)| {
            assert_eq!(way, wanted.0);
            assert!((amps - wanted.1).abs() < 1.0 && (end - wanted.2).abs() < 1.0, "{amps} {end}, not {wanted:?}");
        };
        near(share(0, "forgotten"), ("takes", 106.4, 106.4));
        near(share(0, "up"), ("takes", 200.0, 0.0));
        near(share(1, "load"), ("takes", 70.2, 70.2));
        // 55 uA of its own (datasheet) and what it hands on.
        assert!((share(0, "reg").2 - 125.2).abs() < 1.0, "{who:#?}");
        assert_eq!(who[1]["uncounted"], json!(["reg"]));
        // The supply gives all of it, and 1.7 uA more: 5 V at the 3 Mohm inside EN, which is not the current that the
        // regulator is counted by.
        assert!((share(0, "s").2 - 125.2 - 106.4 - 1.7).abs() < 1.0 && share(0, "s").0 == "gives", "{who:#?}");
        let rest = who[0]["rest"][1].as_f64().unwrap() * 1e6;
        assert!((rest - 5.0 / 3.0).abs() < 0.1, "{rest}");
    }
}

/// 1.08 A h at 1.35 A are 48 minutes, whatever the brief says.
#[test]
fn how_long_a_battery_lasts() {
    let dir = Dir::new("lasts");
    let device = "\
use passive, world/battery-pack, world/bench-load
device Warm {
    net V 3.7V
    net GND ground
    V -- r: Res(10k) -- GND
    limits { lasts @WANTED in @NAME }
    harness {
        cell: LithiumPack(cells: 1, amp_hours: 1.08)
        cell.P -- V
        cell.N -- GND
        heat: BenchLoad
        heat.P -- V
        heat.N -- GND
    }
}
scenario same-heat for 4s {
    set heat.amps 1.35A
}
scenario rests for 4s {
    set heat.amps 1.35A
    at 2s set heat.amps 0A
}
";
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    std::fs::write(dir.0.join("nihilo.toml"), "[device]\nname = \"warm\"\nhardware = \"hw/main.nhl\"\n").unwrap();
    let played = |wanted: &str, name: &str| {
        std::fs::write(dir.0.join("hw/main.nhl"), device.replace("@WANTED", wanted).replace("@NAME", name)).unwrap();
        nihilo(&dir.0, &["sim", "--who", "V"])
    };
    let v = played("10h", "same-heat");
    let first = &v["result"]["who"][0];
    assert_eq!((&first["shares"][0]["part"], &first["shares"][0]["way"]), (&json!("cell"), &json!("gives")), "{first:#}");
    assert!(first["rest"][1].as_f64().unwrap().abs() < 1e-3, "{first:#}");
    let found = v["diagnostics"].as_array().unwrap().iter().find(|d| d["code"] == "S029").unwrap_or_else(|| panic!("{v:#}"));
    assert_eq!(v["ok"], false);
    assert_eq!(found["message"], "`cell` lasts 48 min at what `same-heat` draws, 1.35A on average; `limits` asks for 10 h");
    assert!(found["span"]["line"] == 6 && found["help"].as_str().unwrap().contains("`nihilo sim same-heat --who V`"), "{found:#}");
    let seconds = |run: usize| v["result"]["runs"][run]["nodes"][0]["batteries"][0]["lasts_seconds"].as_f64().unwrap();
    assert!((seconds(0) / 2880.0 - 1.0).abs() < 2e-3, "{}", seconds(0));
    // Half of the time nothing but 0.37 mA flows.
    assert!((seconds(1) / 5760.0 - 1.0).abs() < 2e-3, "{}", seconds(1));
    // It is the battery that feeds the device.
    let supply = |run: usize| v["result"]["runs"][run]["nodes"][0]["supply"]["avg_amps"].as_f64().unwrap();
    assert!((supply(0) / 1.3504 - 1.0).abs() < 1e-3 && (supply(1) / 0.6754 - 1.0).abs() < 1e-3, "{} {}", supply(0), supply(1));
    let end = v["result"]["runs"][1]["nodes"][0]["batteries"][0]["used"]["at_end"].as_f64().unwrap();
    assert!((3e-4..5e-4).contains(&end), "{end}");

    assert!(!codes(&played("47min", "same-heat")).contains(&"S029"));
    let v = played("47min", "same-heet");
    let wrong = v["diagnostics"].as_array().unwrap().iter().find(|d| d["code"] == "E040").unwrap_or_else(|| panic!("{v:#}"));
    assert_eq!(wrong["help"], "did you mean `same-heat`?");
}

/// One mistake can make a hundred thousand. They are not compared with each other until
/// the next morning.
#[test]
fn a_file_full_of_mistakes() {
    let dir = Dir::new("full-of-mistakes");
    for text in
        ["\0".repeat(200_000), "\"\n".repeat(200_000), "a(\n".repeat(200_000), format!("device X {{\n{}}}", "a()\n".repeat(200_000))]
    {
        let start = std::time::Instant::now();
        let v = with_hardware(&dir, &text);
        assert!(start.elapsed().as_secs() < 20, "{:?} for {:?}", start.elapsed(), &text[..5]);
        let codes = codes(&v);
        assert!(codes.last() == Some(&"T012") && codes.len() < 1100, "{} for {:?}", codes.len(), &text[..5]);
    }
}

/// Files that lie elsewhere, and things that have a path but are no files.
#[test]
fn only_files_of_the_project() {
    let dir = Dir::new("elsewhere");
    for path in ["/etc/passwd", "../../../../../../etc/passwd", "hw/../../x.nhl"] {
        std::fs::write(dir.0.join("nihilo.toml"), format!("[device]\nname = \"x\"\nhardware = \"{path}\"\n")).unwrap();
        assert_eq!(codes(&nihilo(&dir.0, &["check"])), ["E002"], "{path}");
    }
    with_hardware(&dir, "device X { net GND ground }");
    std::fs::create_dir_all(dir.0.join("packages/a")).unwrap();
    let pipe = |path: &str| {
        let _ = std::fs::remove_file(dir.0.join(path));
        std::process::Command::new("mkfifo").arg(dir.0.join(path)).status().is_ok_and(|s| s.success())
    };
    // Whoever opens a pipe waits until somebody writes into it.
    if pipe("packages/a/package.nhl") {
        assert_eq!(codes(&nihilo(&dir.0, &["check"])), ["T001"]);
        std::fs::remove_file(dir.0.join("packages/a/package.nhl")).unwrap();
        assert!(pipe("hw/main.nhl"));
        assert_eq!(codes(&nihilo(&dir.0, &["check"])), ["T001"]);
    }
}

/// Nobody knows the packages by heart: the last word of one is enough, and who asks for a part gets this part.
#[test]
fn a_part_is_explained_by_its_name() {
    let dir = Dir::new("names");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let shown = |what: &str| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).args(["-C", dir.0.to_str().unwrap(), "explain", what]).output();
        String::from_utf8(out.unwrap().stdout).unwrap()
    };
    let one = shown("Bss138");
    assert!(one.contains("    use transistor/mosfet\n    x: Bss138\n") && one.contains("\nBss138 - ") && one.contains("LCSC C"), "{one}");
    assert!(one.matches("\n  pin ").count() == 3 && !one.contains("Ao3407a - "), "{one}");
    let last = one.lines().last().unwrap();
    assert!(last.starts_with("transistor/mosfet has ") && last.contains("Ao3407a, "), "{one}");
    assert_eq!(shown("bss138"), one);
    // What it cannot do without is said.
    assert!(shown("cap").contains("    x: Cap(value)\n"), "{}", shown("cap"));
    for package in ["tp4056", "TP4056", "battery/tp4056"] {
        assert!(shown(package).starts_with("battery/tp4056 "), "{package}");
    }
    let v = nihilo(&dir.0, &["explain", "bss183"]);
    assert_eq!(codes(&v), ["E010"]);
    let help = v["diagnostics"][0]["help"].as_str().unwrap();
    assert!(help.starts_with("the nearest names are Bss138 of transistor/mosfet, ") && help.matches(" of ").count() == 3, "{help}");
}

/// What a command does is asked by its name, and a word of the language or a package of the same name does not hide it.
#[test]
fn every_command_is_explained_by_its_help() {
    let said = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    // Words of the language, a package, a directory of them, and one that is served apart from the others.
    for name in ["deploy", "solids", "init", "motion", "firmware", "mcp"] {
        let (help, text) = (said(&[name, "--help"]), said(&["explain", name]));
        assert!(text.starts_with(help.trim_end()), "{name}: {text}");
    }
    assert!(said(&["explain", "solids"]).contains("from `nihilo explain language`:"));
    let attack = said(&["explain", "attack"]);
    assert!(attack.starts_with("`nihilo redteam` does this") && attack.contains(said(&["redteam", "--help"]).trim_end()), "{attack}");
    assert!(said(&["explain", "motion"]).contains("use firmware/motion"));
    assert!(said(&["explain", "firmware"]).contains("\n  firmware/foc "));
}

/// Nobody has to read twenty-five lines to begin: what everybody needs stands first, and every command stands there once.
#[test]
fn help_begins_with_what_everybody_needs() {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).arg("--help").output().unwrap();
    let help = String::from_utf8(out.stdout).unwrap();
    let names = |from: &str| -> Vec<String> {
        let list = help.split_once(from).unwrap_or_else(|| panic!("{help}")).1.split("\n\n").next().unwrap();
        list.lines().skip(1).map(|line| line.split_whitespace().next().unwrap().to_string()).collect()
    };
    assert_eq!(names("\nEvery day:"), ["init", "add", "update", "dev", "check", "sim", "view", "fab", "deploy", "explain"]);
    let more = names("\nMore, and these may still change:");
    assert!(more.len() > 10 && more.iter().all(|m| !nihilo::DAILY.contains(&m.as_str())), "{more:?}");
    for (name, ..) in nihilo::Command::all() {
        assert!(nihilo::DAILY.contains(&name) || more.iter().any(|m| m == name), "{name}: {help}");
    }
    assert!(help.contains("--json") && help.contains("Usage: nihilo"), "{help}");
}

/// `world` is no package but where many are.
#[test]
fn a_directory_of_packages_is_explained_by_what_is_in_it() {
    let dir = Dir::new("below");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    for (what, there) in [("world", "world/bench-supply"), ("sensor/", "sensor/sht40"), ("display", "display/tft")] {
        let v = nihilo(&dir.0, &["explain", what]);
        let text = v["result"]["text"].as_str().unwrap();
        let (line, beginning) =
            (text.lines().find(|l| l.trim_start().starts_with(&format!("{there} "))), format!("{}/", what.trim_end_matches('/')));
        assert!(line.is_some_and(|l| l.trim().len() > there.len() + 10), "{what}: {text}");
        let listed: Vec<&str> = text.lines().skip(1).take_while(|l| !l.is_empty()).collect();
        assert!(listed.len() > 2 && listed.iter().all(|l| l.trim_start().starts_with(&beginning)), "{what}: {text}");
    }
    assert_eq!(codes(&nihilo(&dir.0, &["explain", "worl"])), ["E010"]);
}

/// The text about something that is known.
fn explained(from: &Path, what: &str) -> String {
    let answer = nihilo(from, &["explain", what]);
    let text = answer["result"]["text"].as_str().filter(|_| answer["ok"] == true);
    text.unwrap_or_else(|| panic!("{what}: {answer:#}")).to_string()
}

/// Whoever leads a servo has to know what to write again when its supply comes back.
#[test]
fn what_a_part_forgets_is_told() {
    let dir = Dir::new("forgets");
    let explain = ["explain", "servo/sts3215"];
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&dir.0).args(explain).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<&str> = text.lines().filter_map(|l| l.strip_prefix("  forgets without its supply: ")).collect();
    assert_eq!(lines.len(), 2, "{text}");
    for line in lines {
        for part in ["40 to 55", "5 to 39", "register 55 is 0", "80 to 86", "no document"] {
            assert!(line.contains(part), "{part}: {line}");
        }
    }
}

/// Each controller has a header of this name: a project means its own, and the others can be asked for.
#[test]
fn a_header_of_several_controllers_is_the_one_of_the_project() {
    let outside = Dir::new("no-project");
    let chips = ["mcu/ch32v003", "mcu/esp32c3", "mcu/rp2040", "mcu/rp2350", "mcu/stm32", "mcu/stm32f4"];
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/mcu/esp32c3/test");
    let shown = |text: &str| chips.into_iter().filter(|c| text.contains(&format!("`hal_mcu.h` of package {c}:\n"))).collect::<Vec<_>>();
    let own = explained(&project, "hal_mcu.h");
    assert_eq!(shown(&own), ["mcu/esp32c3"], "{own}");
    // Nobody has to guess that there are more, here or without a project.
    let elsewhere = explained(&outside.0, "hal_mcu.h");
    assert_eq!(shown(&elsewhere), chips, "{elsewhere}");
    for text in [&own, &elsewhere] {
        let head = text.split("\n\n").next().unwrap();
        assert!(
            chips.iter().filter(|c| !text.contains("of package mcu/esp32c3:\n\n") || **c != "mcu/esp32c3").all(|c| head.contains(c)),
            "{head}"
        );
    }
    for chip in chips {
        assert_eq!(shown(&explained(&project, &format!("{chip}/hal_mcu.h"))), [chip]);
    }
    // What the drivers of a controller share among themselves is not for programs.
    let list = nihilo(&project, &["explain"]);
    let headers: Vec<&str> = list["result"]["headers"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(headers.contains(&"hal_mcu.h") && headers.contains(&"button.h"));
    for inner in ["stm32.h", "stm32_io.h", "af_g4.h", "rp2350.h", "rp2.h", "irq.h", "uart.h", "esp32c3.h"] {
        assert!(!headers.contains(&inner), "{inner}");
    }
}

/// Whoever types the commands that `init` names must be where they work, and numbers that are names keep their digits.
#[test]
fn the_first_steps_are_told_from_where_one_stands() {
    let dir = Dir::new("first-steps");
    let next = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&dir.0).args(args).output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        text.lines().find_map(|l| l.strip_prefix("next: ")).unwrap_or_else(|| panic!("{text}")).to_string()
    };
    assert!(next(&["init", "lamp"]).starts_with("`cd lamp`, `nihilo check`, "));
    assert!(next(&["init", "my lamp"]).starts_with("`cd \"my lamp\"`, `nihilo check`, "));
    assert!(next(&["init", "--name", "thing"]).starts_with("`nihilo check`, "));
    let card = nihilo(&dir.0, &["explain", "mcu/stm32f4"])["result"].to_string();
    assert!(card.contains(r#""default":"4617""#), "{card}");
    let shown = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).args(["explain", "mcu/stm32f4"]).output().unwrap();
    let card = String::from_utf8(shown.stdout).unwrap();
    let vendor = card.lines().find(|l| l.contains("usb-vendor")).unwrap();
    assert!(vendor.contains("default 4617"), "{vendor}");
}

/// `sim` finds the currents that `fab` would, if it plays all scenarios as `fab` does. Until then a draft names the command.
#[test]
fn a_draft_after_a_run_by_hand_knows_the_currents() {
    for (device, how, other) in [(STRIP, "--exact", "--fine"), (STEP_DOWN, "--fine", "--exact")] {
        let dir = Dir::new(&format!("by-hand{how}"));
        assert_eq!(with_hardware(&dir, device)["ok"], true);
        let cache = dir.0.join("cache");
        let run = |args: &[&str]| nihilo_with(&dir.0, args, &[("NIHILO_CACHE", cache.to_str().unwrap())]);
        let draft = || {
            let mut said = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo"));
            said.current_dir(&dir.0).env("NIHILO_CACHE", &cache).args(["fab", "--draft", "--effort", "1"]);
            let text = String::from_utf8(said.output().unwrap().stdout).unwrap();
            assert!(text.contains("nothing but a draft: "), "{text}");
            text.lines().find(|l| l.contains("`nihilo sim --")).map(String::from)
        };
        for args in [&["sim"][..], &["sim", other]] {
            assert_eq!(run(args)["ok"], true);
            let missing = draft().unwrap_or_else(|| panic!("{args:?} is not what `fab` goes by"));
            assert!(missing.starts_with("a draft: not all scenarios") && missing.contains(&format!("`nihilo sim {how}`")), "{missing}");
        }
        assert_eq!(run(&["sim", how])["ok"], true);
        assert_eq!(draft(), None, "after `sim {how}`");
        // For the same currents `fab` need not lay it out again, and plays nothing again.
        assert_eq!(run(&["fab", "--draft", "--effort", "1"])["result"]["currents_known"], true);
    }
}

/// `--fine` takes the mean of the pulses of a bridge as `fab` does, and says as `fab` does by how much that is off. Who counts every pulse, or has no
/// bridge, has nothing to say of it.
#[test]
fn a_run_by_the_mean_of_pulses_says_so() {
    for (device, how, says) in [(STEP_DOWN, "--fine", true), (STEP_DOWN, "--exact", false), (STRIP, "--fine", false)] {
        let dir = Dir::new(&format!("means{how}{says}"));
        assert_eq!(with_hardware(&dir, device)["ok"], true);
        let r = nihilo(&dir.0, &["sim", how]);
        let codes: Vec<&str> = r["diagnostics"].as_array().unwrap().iter().filter_map(|d| d["code"].as_str()).collect();
        assert_eq!(codes.contains(&"S026"), says, "{how}: {codes:?}");
    }
}

/// 24 V to 5 V with a bridge whose pulses `fab` takes the mean of.
const STEP_DOWN: &str = "use connector/screw-terminal
use world/bench-supply
use world/bench-load
use world/bench-touch
use block/buck-3a
use passive

device StepDown {
    net VIN 24V amps 2A
    net GND ground
    net V5 5V amps 4A
    net GOOD
    five: Buck5
    five.vin -- VIN
    five.gnd -- GND
    five.vout -- V5
    five.enable -- VIN
    five.good -- GOOD
    V5 -- up: Res(10k) -- GOOD
    in: Screw2
    in.P1 -- VIN
    in.P2 -- GND
    out: Screw2
    out.P1 -- V5
    out.P2 -- GND
    harness {
        s: Source(0.02ohm)
        s.P -- in.P1
        s.N -- in.P2
        l: BenchLoad
        l.P -- out.P1
        l.N -- out.P2
    }
    limits { ambient 0C..25C }
    board { size 60mm x 50mm; layers 4; test-points none; place in edge left; place out edge right }
}

scenario works for 12ms {
    set s.volts 24V
    set l.amps 1A
    expect volts V5 4.8V..5.2V from 10ms
}
";

/// Whatever firmware includes without having written it can be looked up.
#[test]
fn headers_are_explained_by_name() {
    let dir = Dir::new("headers");
    let text = |what: &str| explained(&dir.0, what);
    for (header, package, holds) in [
        ("hal_mcu.h", "mcu/ch32v003", "HAL_UART_BUFFER"),
        ("ws2812b.h", "led/ws2812b", "ws2812b_show"),
        ("button.h", "switch/ts1187a", "button_held"),
    ] {
        for what in [header, holds] {
            let text = text(what);
            assert!(text.contains(holds) && text.contains(&format!("package {package}")), "{what}: {text}");
        }
    }
    // Models of displays keep this one to themselves.
    assert_eq!(codes(&nihilo(&dir.0, &["explain", "st77xx.h"])), ["E010"]);

    let v = nihilo(&dir.0, &["explain", "board.h"]);
    assert_eq!(codes(&v), ["E001"]);
    assert!(v["diagnostics"][0]["help"].as_str().unwrap().contains("in the directory of a project"), "{v:#}");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let sim = nihilo_with(&dir.0, &["sim"], &[("NIHILO_COMPILED", dir.0.join("build/cache").to_str().unwrap())]);
    assert_eq!(sim["ok"], true, "{sim:#}");
    let shown = text("board.h");
    assert!(shown.contains("#define BOARD_NAME \"thing\""), "{shown}");
    let mut left = vec![dir.0.join("build/cache")];
    let mut compiled = Vec::new();
    while let Some(d) = left.pop() {
        for path in std::fs::read_dir(d).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                left.push(path);
            } else if path.ends_with("board.h") {
                compiled.push(std::fs::read_to_string(path).unwrap());
            }
        }
    }
    assert!(compiled.contains(&shown), "not what firmware gets:\n{shown}");

    // The project's own package comes first.
    let own = dir.0.join("packages/switch/own");
    std::fs::create_dir_all(&own).unwrap();
    let package = "package \"1.0.0\"\npart Key {\n class switch\n pin 1 A passive\n driver \"button.c\" \"button.h\"\n\
                   source { maker \"x\"; mpn \"y\" }\n footprint \"P\" { pad 1 rect 1mm x 1mm at 0mm 0mm }\n body 1mm x 1mm x 1mm\n}\n";
    std::fs::write(own.join("package.nhl"), package).unwrap();
    std::fs::write(own.join("button.c"), "").unwrap();
    std::fs::write(own.join("button.h"), "int my_button(void);\n").unwrap();
    let mine = text("button.h");
    assert!(mine.contains("my_button") && mine.contains("package switch/own") && !mine.contains("button_held"), "{mine}");

    let main = dir.0.join("hw/main.nhl");
    let source = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, source.replace("for 3s", "for 3s 4s")).unwrap();
    let (header, check) = (nihilo(&dir.0, &["explain", "board.h"]), nihilo(&dir.0, &["check"]));
    assert_eq!(header["diagnostics"], check["diagnostics"]);
    assert_eq!(codes(&header), ["E021"]);
}

/// A project that cannot be read may be the reason why nothing is found.
#[test]
fn a_broken_manifest_is_not_ignored() {
    let dir = Dir::new("manifest");
    std::fs::write(dir.0.join("nihilo.toml"), "[device\n").unwrap();
    for what in ["board.h", "sensor/own"] {
        assert_eq!(codes(&nihilo(&dir.0, &["explain", what])), ["E002"], "{what}");
    }
    assert_eq!(nihilo(&dir.0, &["explain", "language"])["ok"], true);
}

#[test]
fn a_wrong_call_is_answered_as_it_was_asked() {
    let dir = Dir::new("misread");
    for args in [&["check", "--fast"][..], &["cheque"], &["sim", "--exact=7"], &[]] {
        let v = nihilo(&dir.0, args);
        assert_eq!((codes(&v), v["ok"] == false), (vec!["E004"], true), "{args:?}: {v:#}");
        let d = &v["diagnostics"][0];
        assert!(d["help"].is_string() && !d["message"].as_str().unwrap().starts_with("error"), "{d:#}");
    }
    let bare = |args: &[&str]| std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).args(args).output().unwrap();
    let wrong = bare(&["--json", "check", "--fast"]);
    assert_eq!(wrong.status.code(), Some(2));
    // Without `--json` a person reads it.
    let told = bare(&["check", "--fast"]);
    assert!(told.stdout.is_empty() && String::from_utf8_lossy(&told.stderr).starts_with("error: unexpected argument '--fast'"));
    assert_eq!(told.status.code(), Some(2));
    let help = bare(&["--json", "--help"]);
    assert!(help.status.success() && String::from_utf8_lossy(&help.stdout).contains("Usage: nihilo"));
}

/// Who mistypes a word is told the one that was meant, not whatever part is spelt a little like it.
#[test]
fn a_mistyped_word_leads_to_the_right_one() {
    let dir = Dir::new("mistyped");
    let told = |args: &[&str]| -> (String, String) {
        let v = nihilo(&dir.0, args);
        assert_eq!(v["ok"], false, "{args:?}: {v:#}");
        let d = &v["diagnostics"][0];
        (d["code"].as_str().unwrap().into(), d["help"].as_str().unwrap_or_else(|| panic!("no hint: {d:#}")).into())
    };
    let (code, help) = told(&["-C", "nowhere", "check"]);
    assert!(code == "T001" && help.contains("nihilo init"), "{help}");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    for (args, hint) in [
        (&["explain", "languge"][..], "did you mean `nihilo explain language`?"),
        (&["explain", "depoly"], "did you mean `nihilo explain deploy`?"),
        (&["explain", "C999"], "`nihilo explain C` lists those that begin with C"),
        (&["explain", "y123"], "`nihilo explain diagnostics` lists all codes"),
        (&["parts", "transistr volts>=60V"], "did you mean `transistor`?"),
        (&["add", "sensor/sht41"], "did you mean `sensor/sht40`?"),
        (&["add", "sht40"], "its whole name is `sensor/sht40`"),
    ] {
        assert_eq!(told(args), ("E010".into(), hint.into()), "{args:?}");
    }
    let (_, help) = told(&["add", "sht4"]);
    assert!(help.contains("Sht40 of sensor/sht40"), "{help}");
    // A part that is nearer than any topic.
    let (_, help) = told(&["explain", "bss183"]);
    assert!(help.contains("Bss138"), "{help}");
    let (code, help) = told(&["sim", "--scenario", "boot"]);
    assert!(code == "E004" && help.contains("`nihilo sim boot`") && !help.contains("--version"), "{help}");
    let (code, help) = told(&["build"]);
    assert!(code == "E004" && help.contains("`nihilo explain workflow`"), "{help}");
    // Words of earlier versions.
    for old in ["demo", "watch"] {
        let (code, help) = told(&[old]);
        assert!(code == "E004" && help.contains("`nihilo view --page`") && !help.contains("similar"), "{old}: {help}");
    }
    // Where clap knows better it has the word.
    assert!(told(&["cheque"]).1.contains("'check'") && told(&["check", "--netlst"]).1.contains("'--netlist'"));
}

#[test]
fn a_directory_is_named_as_people_do() {
    let dir = Dir::new("twice");
    assert_eq!(nihilo(&dir.0, &["init", ".", "--name", "lamp"])["ok"], true);
    let said = |path: &str| nihilo(&dir.0, &["init", path, "--name", "lamp"])["diagnostics"][0]["message"].as_str().unwrap().to_string();
    assert!(said(".").starts_with("this directory already holds a project: "), "{}", said("."));
    assert_eq!(nihilo(&dir.0, &["init", "sub", "--name", "lamp"])["ok"], true);
    assert!(said("./sub/").starts_with("sub already holds a project: "), "{}", said("./sub/"));
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
        let (path, to) = (e.path(), to.join(e.file_name()));
        if path.is_dir() {
            copy(&path, &to);
        } else {
            std::fs::copy(&path, &to).unwrap();
        }
    }
}

fn lever(name: &str) -> Dir {
    let dir = Dir::new(name);
    for part in ["nihilo.toml", "hw", "hub/nihilo.toml", "hub/hw", "hub/fw", "tip/nihilo.toml", "tip/hw", "tip/fw"] {
        let from = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/lever")).join(part);
        if from.is_dir() {
            copy(&from, &dir.0.join(part));
        } else {
            std::fs::create_dir_all(dir.0.join(part).parent().unwrap()).unwrap();
            std::fs::copy(from, dir.0.join(part)).unwrap();
        }
    }
    dir
}

/// Both boards with their firmware, the cable and the arm.
#[test]
fn a_machine_is_played_as_a_whole() {
    let dir = lever("machine-sim");
    let change = |old: &str, new: &str| {
        let path = dir.0.join("hw/main.nhl");
        let before = std::fs::read_to_string(&path).unwrap();
        assert!(before.contains(old), "{old}");
        std::fs::write(&path, before.replacen(old, new, 1)).unwrap();
    };
    change("    expect rest by 2.8s\n", "    expect temperature tip/mcu 0C..90C from 1s to 2s\n");
    let v = nihilo(&dir.0, &["sim", "--wave", "tip/V5"]);
    let runs = v["result"]["runs"].as_array().unwrap();
    assert_eq!((v["ok"].as_bool(), runs.len()), (Some(true), 2), "{v:#}");
    let touched = &runs[0];
    assert_eq!((touched["passed"].as_bool(), touched["not_judged"].as_array().unwrap().len()), (Some(true), 0), "{touched:#}");
    assert_eq!(touched["nodes"][0]["consoles"]["hub/term"], "tip 7 touched\n");
    assert!(dir.0.join("build/sim/touched/tip/V5.csv").is_file() && dir.0.join("build/sim/touched/hub/term.txt").is_file());

    // It falls from 10 degrees on its stop at 60. Friction and stop take some of the speed that a rod has whose
    // weight went down so far: w2 = 3 g / l (cos 10 - cos 60).
    let falls = &runs[1]["joints"][0];
    let of = |what: &str| falls[what].as_f64().unwrap();
    assert!((of("from").to_degrees() - 10.0).abs() < 0.01 && (of("to").to_degrees() - 60.0).abs() < 1.0, "{falls:#}");
    let free = (3.0 * 9.81 / 0.2 * (10f64.to_radians().cos() - 60f64.to_radians().cos())).sqrt();
    assert!(of("speed") > 0.8 * free && of("speed") < free, "{} of {free}", of("speed"));
    let table = std::fs::read_to_string(dir.0.join("build/sim/falls/motion.csv")).unwrap();
    assert!(table.starts_with("time,pivot.angle,pivot.speed,pivot.torque\n0.000000,0.174533,"), "{}", &table[..200]);

    // The controller turns some milliwatts into heat on its small board, in a room of 25 C.
    let warm = &runs[1]["checks"][1];
    let celsius: f64 = warm["measured"].as_str().unwrap().split('C').next().unwrap().parse().unwrap();
    assert!(warm["passed"] == true && (25.1..45.0).contains(&celsius), "{warm:#}");
    assert!(codes(&v).is_empty() && runs[1]["not_judged"].as_array().unwrap().is_empty(), "{v:#}");
    change("tip/mcu 0C..90C from 1s to 2s", "tip/mcu ..25C");
    let v = nihilo(&dir.0, &["sim", "falls"]);
    assert_eq!((v["ok"].as_bool(), codes(&v)), (Some(false), vec!["S001"]), "{v:#}");
    // What nobody can look at is not said to be good: this terminal is not on the board.
    change("tip/mcu ..25C", "hub/term 0C..90C");
    let v = nihilo(&dir.0, &["sim", "falls"]);
    assert_eq!(codes(&v), ["S007"], "{v:#}");
    assert_eq!(v["result"]["runs"][0]["not_judged"], serde_json::json!(["expect temperature hub/term 0C..90C"]));
    change("hub/term 0C..90C", "tip/mcu 0C..90C");
    assert!(runs[1]["checks"][0]["text"] == "expect angle pivot 55deg..60deg by 2s" && runs[1]["checks"][0]["passed"] == true);
    // It begins at 10 degrees: there it would be if it were nailed to the wall.
    change("55deg..60deg by 2s", "5deg..15deg by 2s");
    let v = nihilo(&dir.0, &["sim", "falls"]);
    assert_eq!((v["ok"].as_bool(), codes(&v)), (Some(true), vec!["S033"]), "{v:#}");
    change("5deg..15deg by 2s", "55deg..60deg by 2s");

    // It lies on its stop at 60 degrees long before it is held there, and fell before it: that is a try. Held at 0 it never moved.
    change("    pose pivot 10deg\n", "    pose pivot 10deg\n    at 2.5s block pivot\n");
    assert!(codes(&nihilo(&dir.0, &["sim", "falls"])).is_empty());
    change("    at 200ms press tip/touch for 100ms\n", "    at 200ms press tip/touch for 100ms\n    at 300ms block pivot\n");
    assert_eq!(codes(&nihilo(&dir.0, &["sim", "touched"])), ["S032"]);
    change("    at 300ms block pivot\n", "");

    // Something before its stop: how hard it presses, whether it came to it, and whether it had room.
    let falls = |more: &str| {
        change("    pose pivot 10deg\n    at 2.5s block pivot\n", &format!("    pose pivot 10deg\n{more}"));
        let v = nihilo(&dir.0, &["sim", "falls"]);
        change(&format!("    pose pivot 10deg\n{more}"), "    pose pivot 10deg\n    at 2.5s block pivot\n");
        (v["ok"].as_bool().unwrap(), codes(&v).join(" "))
    };
    let thing = |when: &str, thick: &str, most: &str| {
        format!("    {when}pinch pivot {thick} before 60deg at 0mm 0mm 180mm stiffness 10N/mm\n    expect pinch pivot ..{most}\n")
    };
    assert_eq!(falls(&thing("", "4mm", "100N")), (true, String::new()));
    assert_eq!(falls(&thing("", "4mm", "5N")), (false, "S001".into()));
    assert_eq!(falls(&thing("at 2.5s ", "4mm", "2000N")), (false, "J042".into()));
    assert_eq!(falls("    pinch pivot 4mm before -60deg at 0mm 0mm 180mm stiffness 10N/mm\n"), (true, "J042".into()));

    // A scenario says itself what it cut.
    change("    at 200ms press tip/touch for 100ms\n", "    at 100ms cut lead.P2\n    at 200ms press tip/touch for 100ms\n");
    let v = nihilo(&dir.0, &["sim", "touched"]);
    let (first, codes_of) = (&v["diagnostics"][0], codes(&v));
    assert_eq!((v["ok"].as_bool(), codes_of), (Some(false), vec!["S001"]), "{v:#}");
    let help = first["help"].as_str().unwrap();
    assert!(help.starts_with("before that the scenario cut the wire of lead from hub/out.P2 to tip/plug.P2 at 100ms; "), "{help}");
    change("    at 100ms cut lead.P2\n", "");

    // A wire that does not reach the hub.
    change("wire P2 to P2", "wire P2 to P3");
    let v = nihilo(&dir.0, &["sim", "touched"]);
    assert_eq!((v["ok"].as_bool(), v["result"]["runs"][0]["passed"].as_bool()), (Some(false), Some(false)), "{v:#}");
    assert!(codes(&v).contains(&"S001") || codes(&v).contains(&"J002"), "{v:#}");

    assert_eq!(codes(&nihilo(&dir.0, &["sim", "nowhere"])), ["E040"]);
    // Its firmware is that of a device, and is named from here.
    change("wire P2 to P3", "wire P2 to P2");
    std::fs::write(dir.0.join("tip/fw/main.c"), "int main(void) { return nothing; }\n").unwrap();
    let v = nihilo(&dir.0, &["sim"]);
    assert_eq!((codes(&v), v["diagnostics"][0]["span"]["file"].as_str()), (vec!["S010"], Some("tip/fw/main.c")), "{v:#}");
}

/// Whoever waits for many scenarios hears of each when it is over: whether it passed, what it broke, and how long it took. JSON has the
/// other output for itself.
#[test]
fn each_scenario_is_told_when_it_is_over() {
    let dir = Dir::new("told");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    let more = "\nscenario fine for 20ms { expect volts V3V3 0V..4V }\nscenario weak for 500ms { expect volts V3V3 5V..6V from 450ms }\n";
    std::fs::write(&main, text + more).unwrap();
    let heard = |at: &std::path::Path, args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(at).args(args).output().unwrap();
        (out.stdout, String::from_utf8(out.stderr).unwrap())
    };
    for json in [&["sim", "fine", "weak", "--json"][..], &["sim", "fine", "weak"]] {
        let _ = std::fs::remove_dir_all(dir.0.join("build"));
        let (out, said) = heard(&dir.0, json);
        let line = |name: &str| said.lines().find(|l| l.contains(&format!("/2: {name} "))).unwrap_or_else(|| panic!("{said}")).to_string();
        let (fine, weak) = (line("fine"), line("weak"));
        assert!(fine.contains("fine passed after ") && fine.ends_with(" s"), "{fine}");
        assert!(weak.contains("weak failed after ") && weak.contains(" s: `expect volts V3V3 5V..6V from 450ms`, seen: 3.3"), "{weak}");
        let whole = String::from_utf8(out).unwrap();
        match serde_json::from_str::<Value>(&whole) {
            Ok(v) => assert_eq!(v["result"]["runs"].as_array().unwrap().len(), 2),
            Err(_) => assert!(json.len() == 3 && whole.contains("weak         FAILED") && !whole.contains("/2: "), "{whole}"),
        }
    }

    // A machine tells what its joints broke, and not that all is well where something is judged later.
    let dir = lever("machine-told");
    let path = dir.0.join("hw/main.nhl");
    let source = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, source.replacen("55deg..60deg by 2s", "5deg..6deg by 2s", 1)).unwrap();
    let (_, said) = heard(&dir.0, &["sim"]);
    let falls = said.lines().find(|l| l.contains("/2: falls ")).unwrap_or_else(|| panic!("{said}"));
    assert!(falls.contains("failed after ") && falls.contains("`expect angle pivot 5deg..6deg by 2s`, seen: "), "{said}");
}

/// It falls faster than it may as soon as somebody says how fast that is, and no attack is to blame.
#[test]
fn a_machine_is_attacked_as_a_whole() {
    let dir = lever("machine-redteam");
    let v = nihilo(&dir.0, &["redteam"]);
    let attacks = v["result"]["attacks"].as_array().unwrap();
    let names: Vec<&str> = attacks.iter().map(|a| a["name"].as_str().unwrap()).collect();
    let of =
        |sc: &str| ["cable lead", "wire lead.P1", "wire lead.P2", "wire lead.P4", "loose lead"].map(|a| format!("{a} in {sc}")).to_vec();
    assert_eq!(names, [of("touched"), of("falls"), vec!["block pivot in falls".to_string()]].concat());
    assert_eq!((v["ok"].as_bool(), codes(&v)), (Some(true), vec![]), "{v:#}");
    let verdict = |name: &str| attacks[names.iter().position(|n| *n == name).unwrap()]["verdict"].as_str().unwrap();
    assert_eq!([verdict("wire lead.P2 in touched"), verdict("loose lead in touched")], ["stuck", "unharmed"]);
    // The list has the same and makes none of them.
    let v = nihilo(&dir.0, &["redteam", "--list"]);
    let listed = v["result"]["attacks"].as_array().unwrap();
    assert_eq!(listed.iter().map(|a| a["name"].as_str().unwrap()).collect::<Vec<_>>(), names);
    assert!(v["ok"] == true && listed.iter().all(|a| a["kind"].is_string() && a.get("verdict").is_none()), "{v:#}");

    let path = dir.0.join("hw/main.nhl");
    let source = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, source.replacen("friction 0.02Nm", "friction 0.02Nm; speed 90deg/s", 1)).unwrap();
    let v = nihilo(&dir.0, &["redteam", "block"]);
    assert_eq!((v["ok"].as_bool(), codes(&v)), (Some(true), vec!["R013"]), "{v:#}");
    let said = v["diagnostics"][0]["message"].as_str().unwrap();
    assert!(said.contains("without any attack, in `falls`: pivot reaches") && said.contains("it may 90 deg/s"), "{said}");
    assert_eq!(codes(&nihilo(&dir.0, &["redteam", "blok"])), ["E040"]);
    // It has no stop, and none that was pressed proves nothing.
    let v = nihilo(&dir.0, &["redteam", "stop"]);
    assert_eq!((v["ok"].as_bool(), codes(&v)), (Some(false), vec!["R030"]), "{v:#}");

    std::fs::write(&path, source.split("scenario").next().unwrap()).unwrap();
    assert_eq!(codes(&nihilo(&dir.0, &["redteam"])), ["E040"]);
}

/// The sample with two boards, a joint and a cable, and what is said of it when it is changed.
#[test]
fn a_machine_is_checked_as_a_whole() {
    let dir = lever("machine");
    // The first check writes the lock file of each device, the next one agrees with them.
    for args in [&["check"][..], &["check", "--locked"]] {
        let v = nihilo(&dir.0, args);
        assert_eq!((v["ok"].as_bool(), codes(&v)), (Some(true), vec![]), "{v:#}");
    }
    let v = nihilo(&dir.0, &["check"]);
    let names: Vec<&str> = v["result"]["units"].as_array().unwrap().iter().map(|u| u["name"].as_str().unwrap()).collect();
    assert_eq!((names, v["result"]["joints"][0].as_str()), (vec!["hub", "tip"], Some("pivot")));
    // 80 x 80 x 60 mm of PETG, 20 x 12 x 200 mm of aluminium, and the board of 12 g.
    let kg = 0.384 * 1.27 + 0.048 * 2.7 + 0.012;
    assert!((v["result"]["mass_kg"].as_f64().unwrap() - kg).abs() < 1e-9, "{v:#}");

    // Both boards have what a device has, and the whole has not.
    assert_eq!(nihilo(&dir.0.join("tip"), &["check"])["ok"], true);
    assert_eq!(codes(&nihilo(&dir.0, &["evolve"])), ["E002"]);

    // 141.6 g of arm with their middle at 100 mm and a board at 180 mm, in the range up to 60 degrees.
    let v = nihilo(&dir.0, &["motion"]);
    let by_hand = 9.80665 * (0.1296 * 0.1 + 0.012 * 0.18_f64.hypot(0.007)) * 60f64.to_radians().sin();
    let holds = v["result"]["joints"][0]["holds_torque"].as_f64().unwrap();
    assert!(v["ok"] == true && (holds / by_hand - 1.0).abs() < 0.03, "{by_hand} {v:#}");
    for name in ["lever.xml", "lever.urdf"] {
        assert!(std::fs::read_to_string(dir.0.join("build/motion").join(name)).unwrap().contains("pivot"));
    }
    assert_eq!(codes(&nihilo(&dir.0.join("tip"), &["motion"])), ["E002"]);

    let change = |file: &str, old: &str, new: &str| {
        let path = dir.0.join(file);
        let before = std::fs::read_to_string(&path).unwrap();
        assert!(before.contains(old), "{old}");
        std::fs::write(&path, before.replacen(old, new, 1)).unwrap();
        let v = nihilo(&dir.0, &["check"]);
        std::fs::write(&path, before).unwrap();
        v
    };
    assert_eq!(codes(&change("hw/main.nhl", "        wire P4 to P4\n", "")), ["J002"]);
    // A place in a device is named from here.
    let v = change("tip/hw/main.nhl", "touch: Button", "touch: Buton");
    assert_eq!((codes(&v), v["diagnostics"][0]["span"]["file"].as_str()), (vec!["E030"], Some("tip/hw/main.nhl")), "{v:#}");
}

/// The search behind a stop looks at what lasts. That a capacitor still holds the net when the time is up is seen in the
/// simulation alone, and is an error whatever the scenario expects.
#[test]
fn a_stop_is_seen_to_stop() {
    let dir = Dir::new("machine-stop");
    let write = |path: &str, text: &str| {
        let path = dir.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let board = |cap: &str| {
        let text = format!(
            "use passive\nuse b/button\npart Bench {{ class harness; pin 1 P power-out; pin 2 N ground; model {{ supply s P N volts 12V }} }}\n\
             device Rail {{ net V 12V; net OUT 12V; net GND ground\nharness {{ b: Bench; b.P -- V; b.N -- GND }}\nstop: Button\n\
             V -- stop -- OUT\nOUT -- r: Res(10k) -- GND\nOUT -- c: Cap({cap}, volts: 25V) -- GND }}\n"
        );
        write("rail/hw/main.nhl", &text);
    };
    write("nihilo.toml", "[machine]\nname = \"stopped\"\n");
    write("rail/nihilo.toml", "[device]\nname = \"rail\"\n");
    let button = "package \"1.0.0\"\npart Button { class switch; pin 1 A passive; pin 2 B passive; through A B; stimulus pressed 0 0..1 \"a hand\"\n\
        model { switch first A B ron 50mohm roff 100Mohm closed 1; switch second A B ron 50mohm roff 100Mohm closed 1 }\n\
        behavior \"stop.c\" { symbol stop_button }\n\
        footprint \"K\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n";
    write("rail/packages/b/button/package.nhl", button);
    write("rail/packages/b/button/stop.c", include_str!("../../../examples/arm6/hub/packages/stop-button/stop.c"));
    let machine = "use rail\nmachine Stopped { r: Rail; stop halt { press r/stop; cuts r/OUT -0.1V..1V; within 50ms } }\n";
    let pressed = "scenario pressed for 200ms { at 50ms stop halt; expect volts r/OUT 11V..13V from 20ms to 50ms }\n";
    write("hw/main.nhl", &format!("{machine}{pressed}"));

    board("100nF");
    let v = nihilo(&dir.0, &["check"]);
    let proof = v["diagnostics"].as_array().unwrap().iter().find(|d| d["code"] == "J021").unwrap_or_else(|| panic!("{v:#}"));
    assert!(proof["help"].as_str().unwrap().ends_with("; `nihilo sim pressed` presses it and measures these nets"), "{proof:#}");
    let v = nihilo(&dir.0, &["sim"]);
    assert_eq!((v["ok"].as_bool(), &v["result"]["runs"][0]["cut"][0]["passed"]), (Some(true), &serde_json::json!(true)), "{v:#}");

    // The search takes minutes for a large machine. Nobody waits for it again when a scenario or the place of a part is another.
    let cache = dir.0.join("cache");
    let check = || nihilo_with(&dir.0, &["check"], &[("NIHILO_CACHE", cache.to_str().unwrap())]);
    let kept = || std::fs::read_dir(std::fs::read_dir(cache.join("stops")).unwrap().next().unwrap().unwrap().path()).unwrap().count();
    let first = check();
    assert_eq!(kept(), 1);
    write("hw/main.nhl", &format!("\n{machine}{}", pressed.replace("200ms", "300ms")));
    let second = check();
    let line = |v: &Value| {
        let all = v["diagnostics"].as_array().unwrap();
        let d = all.iter().find(|d| d["code"] == "J021").unwrap();
        (d["help"].clone(), d["span"]["line"].as_u64().unwrap())
    };
    assert_eq!((kept(), line(&second)), (1, (line(&first).0, line(&first).1 + 1)));
    write("hw/main.nhl", &format!("{}{pressed}", machine.replace("..1V", "..2V")));
    check();
    assert_eq!(kept(), 2);
    write("hw/main.nhl", &format!("{machine}{pressed}"));

    // With 10 kohm and 10 uF 12 V fall to 7.3 V in 50 ms, and with what this capacitor loses at 12 V to less, but not to 1 V.
    board("10uF");
    let v = nihilo(&dir.0, &["sim"]);
    assert_eq!((v["ok"].as_bool(), codes(&v)), (Some(false), vec!["C041", "J023"]), "{v:#}");
    let said = v["diagnostics"][1]["message"].as_str().unwrap();
    assert!(said.starts_with("pressed: halt is pressed at 50ms, and from 50ms later on r/OUT has "), "{said}");
    assert!(said.ends_with(" where `cuts` allows -100mV..1V"), "{said}");

    // Let go before the time is up nothing is to be seen.
    write("hw/main.nhl", &format!("{machine}scenario tapped for 200ms {{ at 50ms press r/stop for 40ms }}\n"));
    let v = nihilo(&dir.0, &["sim"]);
    assert_eq!((v["ok"].as_bool(), v["result"]["runs"][0]["cut"].as_array().map(Vec::len)), (Some(true), Some(0)), "{v:#}");

    write("hw/main.nhl", machine);
    let v = nihilo(&dir.0, &["check"]);
    assert!(v.to_string().contains("no scenario presses it yet; `nihilo fab` does so once"), "{v:#}");

    // A transistor beside the button whose gate six resistors of 1 Mohm in a row hold may be on, and mostly is not. That stops nothing, and the page
    // of the machine begins with it.
    let rail = std::fs::read_to_string(dir.0.join("rail/hw/main.nhl")).unwrap();
    let beside = rail.replace("use passive\n", "use passive\nuse transistor/ao3400a\n").replace(
        "OUT -- r:",
        "net LOOSE\nnet K1\nnet K2\nnet K3\nnet K4\nnet K5\nq: Ao3400a; q.D -- V; q.S -- OUT; q.G -- LOOSE; LOOSE -- k1: Res(1M) -- K1 -- k2: Res(1M) -- K2 -- k3: Res(1M) -- K3 -- k4: Res(1M) -- K4 -- k5: Res(1M) -- K5 -- k6: Res(1M) -- GND\nOUT -- r:",
    );
    write("rail/hw/main.nhl", &beside);
    let v = nihilo(&dir.0, &["view"]);
    let said = v["diagnostics"].as_array().unwrap().iter().find(|d| d["code"] == "J024").unwrap_or_else(|| panic!("{v:#}"));
    assert_eq!((v["ok"].as_bool(), said["severity"].as_str()), (Some(true), Some("warning")), "{v:#}");
    let page = std::fs::read_to_string(dir.0.join("build/view.html")).unwrap();
    let doubt = page.find("Nobody can tell whether a stop cuts").unwrap();
    assert!(
        doubt < page.find("At rest").unwrap_or(page.len()) && page.contains("nobody can tell whether halt cuts r/OUT"),
        "{}",
        &page[doubt..]
    );
}

/// A box was played for twenty minutes, and then its size and its price were refused, which both stood in the source.
#[test]
fn what_the_source_makes_too_large_or_too_dear_is_said_first() {
    let dir = Dir::new("too-much");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    let with = |limit: &str, more: &str| {
        let new = text.replace("        quantity 10\n", &format!("        quantity 10\n        {limit}\n"));
        assert_ne!(new, text);
        std::fs::write(&main, new + more).unwrap();
    };
    let block = |high: f64| {
        format!(
            "\nsolid Block {{ material \"PLA\"; box b 20mm x 20mm x {high}mm }}\nassembly Whole {{ put Block at 20mm 15mm -80mm; put Thing glued }}\n"
        )
    };
    let refused = |code: &str, words: &str| {
        for args in [&["check"][..], &["fab"]] {
            let v = nihilo(&dir.0, args);
            let said = v["diagnostics"].as_array().unwrap().iter().find(|d| d["code"] == code).unwrap_or_else(|| panic!("{args:?} {v:#}"));
            assert!(said["severity"] == "error" && said["message"].as_str().unwrap().contains(words), "{said:#}");
            assert!(v["result"]["attacked_first"].is_null() && !dir.0.join("build/view.html").exists(), "it was played: {v:#}");
        }
    };
    // The parts alone would cost less, and of them C043 speaks.
    with("cost 2USD", "");
    refused("F030", "at the very least one device costs");
    with("size 60mm x 60mm x 50mm", &block(60.0));
    refused("C032", "Whole");
    // The same thing where there is room for it, and a price that it keeps.
    with("size 60mm x 60mm x 150mm\n        cost 100USD", &block(60.0));
    let v = nihilo(&dir.0, &["check"]);
    assert_eq!(v["ok"], true, "{v:#}");
    assert!(!codes(&v).contains(&"M019"), "{v:#}");
    // A hand warmer weighed twice what it does: its board stood once more in the assembly, as a solid.
    let stands_for = "\nsolid Board { bought \"the assembled board\" 10g; box b 40mm x 30mm x 1.6mm }\nassembly Whole { put Board }\n";
    with("cost 100USD", stands_for);
    let v = nihilo(&dir.0, &["check"]);
    assert_eq!((v["ok"].as_bool(), codes(&v).contains(&"M019")), (Some(true), true), "{v:#}");
}

/// Half an hour of tracks was thrown away because one word on the board moved.
#[test]
fn a_word_that_moves_keeps_the_board() {
    let dir = Dir::new("words");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    let draft = |words: &str| {
        let new = text.replace("        corner 2mm\n", &format!("        corner 2mm\n{words}"));
        std::fs::write(&main, new).unwrap();
        let cache = dir.0.join("cache");
        let made = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo"))
            .current_dir(&dir.0)
            .args(["fab", "--draft", "--json"])
            .env("NIHILO_CACHE", &cache)
            .output()
            .unwrap();
        let v: Value = serde_json::from_slice(&made.stdout).unwrap();
        let heard = String::from_utf8(made.stderr).unwrap();
        assert!(v["ok"] == true && !codes(&v).contains(&"F021"), "{v:#}");
        (v["result"]["placements"].clone(), v["result"]["tracks_mm"].clone(), heard.matches("placing and routing the board").count())
    };
    let first = draft("        text \"STATE\" near led\n");
    assert_eq!(first.2, 1);
    let picture = || std::fs::read(dir.0.join("build/draft/board-top.png")).unwrap();
    let before = picture();
    // Another word, another part, no word at all: nothing is laid out again, and it is the same board.
    for words in ["        text \"BLINKS\" near led\n", "        text \"CHIP\" near mcu\n", ""] {
        let (places, tracks, laid) = draft(words);
        assert_eq!((laid, &places, &tracks), (0, &first.0, &first.1), "{words}");
        assert_ne!(picture(), before, "{words}");
    }
}

/// A promise says how the device is judged and nothing about its board. Whoever changes a current hears why the board is laid out anew.
#[test]
fn a_promise_that_changes_keeps_the_board() {
    let dir = Dir::new("promise");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    // A wire that only passes through the board, from one terminal to the other.
    let device = text[..text.find("scenario ").unwrap()]
        .replace("use world/usb-host\n", "use world/usb-host\nuse world/bench-supply\nuse world/bench-load\nuse connector/screw-terminal\n")
        .replace("    net GND ground\n", "    net GND ground\n    net HEAVY 12V\n    x: Screw2\n    x.P1 -- HEAVY; x.P2 -- GND\n    y: Screw2\n    y.P1 -- HEAVY; y.P2 -- GND\n")
        .replace("    harness {\n", "    harness {\n        source: BenchSupply\n        source.P -- x.P1; source.N -- x.P2\n        heavy: BenchLoad\n        y.P1 -- heavy -- y.P2\n");
    let draft = |amps: &str, safety: &str, volts: &str| {
        let device = device.replace("    limits {\n", &format!("{safety}    limits {{\n"));
        let scenario = format!(
            "scenario draws for 1.2s {{\n    set source.volts 12V\n    at 100ms set heavy.amps {amps}\n    expect volts V3V3 {volts} from 400ms\n}}\n"
        );
        std::fs::write(&main, format!("{device}\n{scenario}")).unwrap();
        let run = |args: &[&str]| {
            let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo"));
            let made = command.current_dir(&dir.0).args(args).env("NIHILO_CACHE", dir.0.join("cache")).output().unwrap();
            (serde_json::from_slice::<Value>(&made.stdout).unwrap(), String::from_utf8(made.stderr).unwrap())
        };
        let (played, _) = run(&["sim", "--exact", "--json"]);
        assert_eq!(played["ok"], true, "{played:#}");
        let (drawn, heard) = run(&["fab", "--draft", "--json"]);
        assert_eq!(drawn["ok"], true, "{drawn:#}");
        (drawn["result"]["placements"].clone(), heard.matches("placing and routing the board").count(), heard)
    };
    let first = draft("3.1A", "", "3.2V..3.4V");
    assert_eq!(first.1, 1, "{}", first.2);
    let promise = draft("3.1A", "    safety { temperature any ..150C }\n", "3.1V..3.5V");
    assert_eq!((promise.1, &promise.0), (0, &first.0), "{}", promise.2);
    let heavier = draft("4.1A", "", "3.1V..3.5V");
    assert_eq!(heavier.1, 1, "{}", heavier.2);
    assert!(
        heavier.2.contains("the scenarios show other currents than for the last board, so it is laid out anew: HEAVY "),
        "{}",
        heavier.2
    );
}

/// Three attacks left 356 MB on the disk, and nobody said so.
#[test]
fn what_stays_on_the_disk_is_told() {
    let dir = Dir::new("disk");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let sim = |cache: Option<&std::path::Path>| {
        let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo"));
        command.current_dir(&dir.0).arg("sim").env_remove("NIHILO_CACHE").env_remove("NIHILO_CACHE_MB");
        if let Some(cache) = cache {
            command.env("NIHILO_CACHE", cache);
        }
        let said = command.output().unwrap();
        String::from_utf8(said.stdout).unwrap()
    };
    let large = |cache: &std::path::Path| {
        std::fs::create_dir_all(cache).unwrap();
        // As long as it says, and the disk gives nothing for it.
        std::fs::File::create(cache.join("large")).unwrap().set_len(300 << 20).unwrap();
    };
    let little = sim(None);
    assert!(little.contains("passed") && !little.contains(" MB, "), "{little}");
    let own = dir.0.join("build/cache");
    large(&own);
    let said = sim(None);
    let line = said.lines().find(|l| l.starts_with("build/cache holds 3")).unwrap_or_else(|| panic!("{said}"));
    assert!(line.contains(" up to 1024 MB (NIHILO_CACHE_MB)"), "{line}");
    let other = dir.0.join("other");
    large(&other);
    assert!(sim(Some(&other)).contains(&format!("{} holds 3", other.display())));
}

/// Two devices that are alike share what clang has made of them, and each is played: a result that another has computed proves nothing here.
#[test]
fn what_is_compiled_is_shared_and_no_result() {
    let dir = Dir::new("compiled");
    let made = dir.0.join("made");
    let files = |at: &std::path::Path| {
        std::fs::read_dir(at).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect::<std::collections::BTreeSet<_>>()
    };
    let objects = |at: &std::path::Path| files(at).into_iter().filter(|f| f.ends_with(".o")).collect::<std::collections::BTreeSet<_>>();
    let mut first = None;
    for name in ["one", "two"] {
        let at = dir.0.join(name);
        std::fs::create_dir_all(&at).unwrap();
        nihilo(&at, &["init", "--name", "thing"]);
        let mut sim = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo"));
        let said = sim.current_dir(&at).arg("sim").env("NIHILO_COMPILED", &made).env_remove("NIHILO_CACHE").output().unwrap();
        let said = String::from_utf8(said.stderr).unwrap();
        assert!(said.contains(" passed after "), "{name} has not been played: {said}");
        let own = at.join("build/cache");
        assert!(own.join("runs").is_dir() && objects(&own).is_empty(), "{:?}", files(&own));
        assert!(!made.join("runs").exists() && !objects(&made).is_empty(), "{:?}", files(&made));
        let had = first.get_or_insert_with(|| objects(&made));
        assert_eq!(*had, objects(&made), "{name} has compiled something once more");
    }
}

/// The package can be ordered long before the test of finished boards is known, and whoever is in a hurry stops there.
#[test]
fn the_test_of_the_boards_can_wait() {
    let dir = Dir::new("later");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let cache = dir.0.join("cache");
    let run = |args: &[&str]| nihilo_with(&dir.0, args, &[("NIHILO_CACHE", cache.to_str().unwrap())]);
    let there = |file: &str| dir.0.join("build/fab").join(file).exists();
    let v = run(&["fab", "--test-later"]);
    assert_eq!((v["ok"].as_bool(), codes(&v).contains(&"F040")), (Some(true), true), "{v:#}");
    assert!(there("order.md") && !there("test/plan.json"), "{v:#}");
    let order = std::fs::read_to_string(dir.0.join("build/fab/order.md")).unwrap().split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(order.contains("How is not worked out yet: the boards can be ordered meanwhile"), "{order}");
    // The rest is added by the usual command, and then there is nothing left to put off.
    let v = run(&["fab"]);
    assert!(v["ok"] == true && !codes(&v).contains(&"F040") && there("test/plan.json"), "{v:#}");
    let v = run(&["fab", "--test-later"]);
    assert!(v["ok"] == true && !codes(&v).contains(&"F040") && there("test/plan.json"), "{v:#}");
}

/// A draft without a layout left no picture and no word on how full the board is.
#[test]
fn a_board_that_is_too_small_is_drawn_all_the_same() {
    let dir = Dir::new("too-small");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    let kept = |l: &&str| !l.trim_start().starts_with("place ") && !l.contains("enclosure { wall 2mm }");
    let small = text.lines().filter(kept).collect::<Vec<_>>().join("\n").replace("size 40mm x 30mm", "size 23mm x 16mm");
    assert!(small.contains("size 23mm x 16mm"));
    std::fs::write(&main, small).unwrap();
    let v = nihilo(&dir.0, &["fab", "--draft"]);
    let said = v["diagnostics"].as_array().unwrap().iter().find(|d| d["code"] == "F001").unwrap_or_else(|| panic!("{v:#}"));
    let words = said["message"].as_str().unwrap();
    assert!(
        words.contains("the parts do not fit on a board of 23 mm x 16 mm (they take ") && words.contains(" of the component side"),
        "{words}"
    );
    for side in ["top", "bottom"] {
        assert!(dir.0.join(format!("build/draft/board-{side}.png")).exists(), "{v:#}");
    }
}

/// Whoever has to change the board anyway hears at once what destroys the circuit on it.
#[test]
fn a_board_that_cannot_be_made_is_attacked_a_little() {
    let dir = Dir::new("dear");
    nihilo(&dir.0, &["init", "--name", "thing"]);
    let main = dir.0.join("hw/main.nhl");
    let text = std::fs::read_to_string(&main).unwrap();
    // The socket stands over an edge, wherever the placer puts it.
    let kept = |l: &&str| !l.trim_start().starts_with("place ") && !l.contains("enclosure { wall 2mm }");
    let open = text.lines().filter(kept).collect::<Vec<_>>().join("\n");
    let large = open.replace("        quantity 10\n", "        quantity 10\n        size 40.1mm x 30.1mm x 50mm\n");
    assert_ne!(large, open);
    std::fs::write(&main, &large).unwrap();
    let said = nihilo(&dir.0, &["fab"]);
    // A socket with no edge chosen, too large, what no spark went into, and that nobody knows what the resistors of the socket make of one.
    assert_eq!(codes(&said), ["C033", "C032", "R009", "R020"], "{said:#}");
    // Who waits reads that it is an error and what comes of it, before the attacks.
    let again = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&dir.0).args(["fab"]).output().unwrap();
    let heard = String::from_utf8(again.stderr).unwrap();
    let wrong = heard.find("error[C032]: the device becomes").unwrap_or_else(|| panic!("{heard}"));
    assert!(heard[wrong..].contains("with these errors there will be no package"), "{heard}");
    let checked = heard.find("checking the board").unwrap_or_else(|| panic!("{heard}"));
    let of_board = heard[checked..].find("error[C032]").unwrap();
    assert!(heard[checked..].find("with these errors").unwrap() > of_board && heard.matches("error[C032]").count() == 1, "{heard}");
    let first = &said["result"]["attacked_first"];
    assert!(first["attacks"].as_u64().unwrap() >= 3 && first["harmful"] == 0, "{said:#}");
    // Nobody may take a few attacks for all of them.
    let missing: Vec<&str> = said["result"]["missing"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert_eq!(missing, ["attacks", "plan", "coverage"]);
}

/// What the attacks did does not hang on how the board is laid out, and a draft knows the currents
/// that a run of the same source has shown.
#[test]
fn currents_of_a_run_move_the_board_and_nothing_else() {
    let dir = Dir::new("currents");
    let hardware = |amps: &str| with_hardware(&dir, &STRIP.replace("10A", amps));
    hardware("10A");
    let cache = dir.0.join("cache");
    let run = |args: &[&str]| nihilo_with(&dir.0, args, &[("NIHILO_CACHE", cache.to_str().unwrap())]);
    let note = |v: &serde_json::Value| {
        let all = v["diagnostics"].as_array().unwrap();
        all.iter().find(|d| d["code"] == "F031").map(|d| d["help"].as_str().unwrap().to_string())
    };
    let kept = |kind: &str| {
        let program = std::fs::read_dir(cache.join(kind)).unwrap().next().unwrap().unwrap();
        std::fs::read_dir(program.path()).unwrap().count()
    };
    let draft = run(&["fab", "--draft", "--effort", "1"]);
    assert!(note(&draft).is_none() && draft["result"]["currents_known"] == false, "{draft:#}");
    run(&["redteam"]);
    let before = ["redteam", "attacks"].map(kept);
    let made = run(&["fab", "--effort", "1"]);
    assert_eq!(["redteam", "attacks"].map(kept), before);
    assert!(note(&made).is_some_and(|help| help.contains("`net VIN 12V amps 10A`")), "{made:#}");
    // Nor is a scenario played twice, whichever of the two comes first.
    let played = run(&["sim", "--exact"]);
    let names = |v: &serde_json::Value, of: &str| v["result"][of].as_array().unwrap().len();
    assert!(names(&played, "kept") > 0 && names(&played, "kept") == names(&played, "runs"), "{played:#}");
    let draft = run(&["fab", "--draft", "--effort", "1"]);
    assert!(note(&draft) == note(&made) && draft["result"]["currents_known"] == true, "{draft:#}");
    // Another source may be about other currents.
    hardware("9A");
    assert!(note(&run(&["fab", "--draft", "--effort", "1"])).is_none());
}

/// 24 V to 5 V and 2 A. Its converter is played by the mean of its pulses.
const BUCK: &str =
    "use passive, connector/header, power/lmr16030, diode/b5819w, diode/schottky, model/converter, world/bench-supply, world/bench-load
part Coil {
    class harness
    pin 1 A passive
    pin 2 B passive
    model { inductor l A B henries 10uH dcr 20mohm }
}
device Buck {
    net VIN 24V
    net VOUT 5V
    net SW
    net BOOT
    net FB
    net RT
    net GND ground
    board { size 50mm x 50mm }
    in: Header4
    in.P1 -- VIN
    in.P2 -- VOUT
    in.P3 -- SW
    in.P4 -- GND
    u: Lmr16030; u.VIN -- VIN; u.GND -- GND; u.EP -- GND; u.SW -- SW; u.BOOT -- BOOT; u.FB -- FB; u.EN -- VIN; u.RT_SYNC -- RT
    VIN -- cin: Cap(10uF, volts: 50V) -- GND
    VOUT -- c1: Cap(22uF, volts: 25V) -- GND
    VOUT -- c2: Cap(22uF, volts: 25V) -- GND
    SW -- cb: Cap(100nF) -- BOOT
    VOUT -- up: Res(100k) -- FB -- low: Res(18k) -- GND
    RT -- rt: Res(49.9k) -- GND
    catch: B5819w; catch.K -- SW; catch.A -- GND
    harness {
        psu: BenchSupply; psu.P -- VIN; psu.N -- GND
        coil: Coil; coil.A -- SW; coil.B -- VOUT
        load: BenchLoad; load.P -- VOUT; load.N -- GND
    }
}
scenario works for 40ms {
    set psu.volts 24V over 1ms
    at 5ms set load.amps 2A over 1ms
    expect volts VOUT 4.7V..5.1V from 10ms
}
";

/// The diode on the board carries 1.6 A. What the runs of such a device have shown is known to a draft as well.
#[test]
fn a_diode_that_its_converter_burns_is_no_package() {
    let dir = Dir::new("burnt");
    with_hardware(&dir, BUCK);
    let cache = dir.0.join("cache");
    let run = |args: &[&str]| nihilo_with(&dir.0, args, &[("NIHILO_CACHE", cache.to_str().unwrap())]);
    let made = run(&["fab", "--effort", "1"]);
    let burnt: Vec<&str> =
        (made["diagnostics"].as_array().unwrap().iter()).filter(|d| d["code"] == "S003").map(|d| d["message"].as_str().unwrap()).collect();
    assert!(burnt.iter().any(|m| m.starts_with("catch: average current of 1.3")), "{made:#}");
    assert!(burnt.iter().all(|m| m.starts_with("catch: ")), "{burnt:?}");
    assert!(made["ok"] == false && !dir.0.join("build/fab").exists());
    let draft = run(&["fab", "--draft", "--effort", "1"]);
    assert_eq!(draft["result"]["currents_known"], true, "{draft:#}");
}

/// Names of small parts give way first, and whoever orders the board hears of it.
#[test]
fn names_without_room_are_told() {
    let dir = Dir::new("unnamed");
    let rows = |n: usize| -> String { (0..n).map(|i| format!("V -- r{i}: Res(1kohm) -- n{i}: Res(1kohm) -- GND\n")).collect() };
    let draft = |n: usize, board: &str| {
        let rows = rows(n);
        let text = format!(
            "use connector/header, passive\ndevice Many {{\nnet V 5V; net GND ground\nin: Header4; in.P1 -- V; in.P2 -- GND
            {rows}board {{ {board}; test-points none; text \"5V\" near in.P1 }}\n}}"
        );
        with_hardware(&dir, &text);
        let v = nihilo(&dir.0, &["fab", "--draft", "--effort", "1"]);
        let names = v["result"]["unnamed"].as_array().unwrap_or_else(|| panic!("{v:#}")).clone();
        names.iter().map(|n| n.as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    assert_eq!(draft(2, "size 60mm x 50mm"), [""; 0]);
    let lost = draft(12, "size 20mm x 12mm");
    assert!(!lost.is_empty() && lost.iter().all(|n| n.starts_with('R')), "{lost:?}");
}

/// Two contacts of the jig need 2.4 mm from middle to middle, and the leads of this header are 2 mm apart. That is known as
/// soon as the board is laid out, and said before anything else is simulated. The header has no hole for a plug here, or the
/// jig would touch both through one.
#[test]
fn a_contact_without_room_is_heard_of_early() {
    let dir = Dir::new("contacts");
    let header =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry/connector/jst-ph/package.nhl")).unwrap();
    let blind: Vec<&str> = header.lines().filter(|line| !line.trim_start().starts_with("opening ")).collect();
    assert!(blind.len() < header.lines().count());
    std::fs::create_dir_all(dir.0.join("packages/blind-ph")).unwrap();
    std::fs::write(dir.0.join("packages/blind-ph/package.nhl"), blind.join("\n")).unwrap();
    let two = "net ONE\n    net TWO\n    mid: PhSide2\n    mid.P1 -- ONE\n    mid.P2 -- TWO\n    ONE -- r: Res(1k) -- TWO\n    VIN -- c:";
    let text = format!("use blind-ph\n{}", STRIP.replace("VIN -- c:", two));
    with_hardware(&dir, &text);
    let mut draft = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo"));
    let out = draft.current_dir(&dir.0).args(["fab", "--draft", "--effort", "1"]).output().unwrap();
    let [said, told] = [out.stderr, out.stdout].map(|b| String::from_utf8(b).unwrap());
    let at = |what: &str| said.find(what).unwrap_or_else(|| panic!("{what}: {said}\n{told}"));
    let (early, played) = (at("note[Q008]: no room for a contact on"), at("a good board in the jig"));
    assert!(early < played, "{said}");
    // Once more among the findings, and not twice.
    let findings = said[played..].to_string() + &told;
    assert_eq!(findings.matches("no room for a contact on").count(), 1, "{said}\n{told}");
}

const STRIP: &str = "use connector/screw-terminal
use world/bench-supply
use world/bench-load
use passive

device Strip {
    net VIN 12V
    net GND ground
    in: Screw2
    out: Screw2
    in.P1 -- VIN
    in.P2 -- GND
    out.P1 -- VIN
    out.P2 -- GND
    VIN -- c: Cap(100nF) -- GND
    harness {
        supply: BenchSupply
        supply.P -- in.P1
        supply.N -- in.P2
        motor: BenchLoad
        motor.P -- out.P1
        motor.N -- out.P2
    }
    board { size 40mm x 30mm; test-points none; place in edge left; place out edge right }
}

scenario runs for 20ms {
    set supply.volts 12V
    set motor.amps 10A
    expect volts VIN 11V..12.5V from 5ms
}
";

/// Whoever compares two moments is right for 49.7 days.
#[test]
fn a_clock_begins_anew() {
    let dir = Dir::new("clock-begins-anew");
    std::fs::create_dir_all(dir.0.join("fw")).unwrap();
    std::fs::write(
        dir.0.join("nihilo.toml"),
        "[device]\nname = \"anew\"\nversion = \"0.1.0\"\nhardware = \"main.nhl\"\nfirmware = [\"fw/main.c\"]\n",
    )
    .unwrap();
    let device = "use mcu/ch32v003\nuse passive, world/bench-supply\ndevice Anew {\nnet V 3.3V\nnet GND ground\nmcu: Ch32v003\nmcu.VDD -- V\n\
                  mcu.VSS -- GND\nV -- c: Cap(100nF) -- GND\nmcu.out(beat) -- r: Res(10k) -- GND\nharness {\nsupply: BenchSupply\nsupply.P -- V\n\
                  supply.N -- GND\n}\n}\nscenario beats for 1s {\nat 0s set supply.volts 3.3V\nexpect frequency beat 9.8Hz..10.2Hz from 0.1s\n}\n";
    std::fs::write(dir.0.join("main.nhl"), device).unwrap();
    let program = |begin: &str, asks: &str| {
        let c = format!(
            "#include \"board.h\"\n#include \"hal.h\"\nint main(void) {{\nhal_pin_mode(BOARD_BEAT, HAL_OUT);\nbool on = false;\n\
             for (uint32_t then = {begin};;)\nif ({asks}) {{\nthen += 50;\nhal_pin_write(BOARD_BEAT, on = !on);\n}}\n}}\n"
        );
        std::fs::write(dir.0.join("fw/main.c"), c).unwrap();
    };
    let ok = |args: &[&str]| nihilo(&dir.0, args)["ok"].as_bool().unwrap();
    program("hal_millis()", "hal_millis() - then >= 50");
    assert!(ok(&["sim"]) && ok(&["sim", "--wrap", "0.5"]));
    program("hal_millis() + 50", "hal_millis() >= then");
    assert!(ok(&["sim"]) && !ok(&["sim", "--wrap", "0.5"]));
    for seconds in ["0", "5e6", "nan"] {
        let v = nihilo(&dir.0, &["sim", "--wrap", seconds]);
        assert_eq!(codes(&v), ["T002"], "{seconds}: {v:#}");
    }
    // Nor is anything claimed where the clock is not ours.
    std::fs::write(dir.0.join("nihilo.toml"), "[device]\nname = \"anew\"\nversion = \"0.1.0\"\nhardware = \"main.nhl\"\nfirmware = []\n")
        .unwrap();
    let v = nihilo(&dir.0, &["sim", "--wrap", "0.5"]);
    assert_eq!(codes(&v).last(), Some(&"T002"), "{v:#}");
}

/// Sixty boards in three machines of one kind in a fourth: `examples/busbars`. What adds up adds up over the levels, and one mistake deep inside is
/// told once, however many boards have it.
#[test]
fn a_machine_of_machines_is_checked_as_one() {
    let dir = Dir::new("busbars");
    for of in ["busbars", "blind/busbar-thermometer"] {
        copy(&Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples")).join(of), &dir.0.join(of));
    }
    let of = |place: &str| nihilo(&dir.0.join("busbars").join(place), &["check"]);
    let near = |v: &serde_json::Value, want: f64| assert!((v.as_f64().unwrap() - want).abs() < 1e-6 * want, "{v}, not {want}");
    let (all, row) = (of(""), of("row"));
    assert_eq!((&all["ok"], &all["diagnostics"], &row["diagnostics"]), (&true.into(), &serde_json::json!([]), &serde_json::json!([])));
    let (all, row) = (&all["result"], &row["result"]);
    // Each module says 15 mA.
    near(&row["feeds"][0]["amps"], 0.3);
    near(&all["feeds"][0]["amps"], 0.9);
    assert_eq!((&all["feeds"][0]["from"], all["feeds"][0]["units"].as_array().unwrap().len()), (&"reader/VLINE".into(), 60));
    assert_eq!((all["units"].as_array().unwrap().len(), all["cables"].as_array().unwrap().len()), (62, 61));
    // 57 inside of the rows, two between them, one at each end, a metre each.
    near(&all["cable_mm"], 61_000.0);
    // The hall with 60 kg, three rows, the display and the end.
    near(&all["mass_kg"], 60.0 + 3.0 * row["mass_kg"].as_f64().unwrap() + 0.150 + 0.015);
    // A row is bought for three machines, so both buy sixty modules.
    let one = |place: &str| of(place)["result"]["parts_usd"].as_f64().unwrap();
    near(&all["parts_usd"], 3.0 * row["parts_usd"].as_f64().unwrap() + one("reader") + one("end"));
    // What is said of one row in the whole is what the row says of itself.
    let levels = all["levels"].as_array().unwrap();
    assert_eq!(levels.iter().map(|l| l["name"].as_str().unwrap()).collect::<Vec<_>>(), ["row1", "row2", "row3"]);
    for level in levels {
        assert_eq!(level["units"], 20);
        // Twenty times 15 mA, whatever goes on to the rows behind it.
        near(&level["takes"][0]["amps"], 0.3);
        assert!(level["takes"][0]["volts"] == 24.0 && level["takes"].as_array().unwrap().len() == 1, "{level}");
        for what in ["cable_mm", "mass_kg", "parts_usd"] {
            near(&level[what], row[what].as_f64().unwrap());
        }
    }
    // The reader has the supply, and a row alone gets it from outside.
    assert_eq!(all["takes"], serde_json::json!([]));
    near(&row["takes"][0]["amps"], 0.3);
    // A machine of devices alone has none.
    assert_eq!(row["levels"], serde_json::json!([]));

    let main = dir.0.join("busbars/row/hw/main.nhl");
    let good = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, good.replace("section 0.5mm2", "section 0.75mm2")).unwrap();
    let bad = of("");
    let found = bad["diagnostics"].as_array().unwrap();
    assert!(bad["ok"] == false && !found.is_empty() && found.len() < 6, "{found:#?}");
    let first = &found[0];
    assert!(first["code"] == "J001" && first["span"]["file"] == "row/hw/main.nhl", "{first:#}");
    let text = first["message"].as_str().unwrap();
    assert!(
        text.contains("row1/bar") && text.contains("P24 holds 0.5 mm2 each, not 0.75; the same of ") && text.ends_with(" more"),
        "{text}"
    );
}

/// Two levers on a bench do what each does alone, under names with one more stroke, also at a different moment. A wire cut in one is none of the
/// other's business.
#[test]
fn a_machine_in_a_machine_is_played_like_the_one_alone() {
    let dir = lever("nested-sim");
    std::fs::create_dir_all(dir.0.join("bench/hw")).unwrap();
    std::fs::write(dir.0.join("bench/nihilo.toml"), "[machine]\nname = \"bench\"\n[machine.devices]\nlever = \"..\"\n").unwrap();
    let main = "use lever\nmachine Bench {\n    link table { box 1000mm x 500mm x 30mm; mass 5kg }\n\
        repeat n 1..2 { l$n: Lever { on table at $n*500mm-750mm 0mm 30mm } }\n    limits { cable-drop 3% }\n}\n\
        scenario both for 3s {\n    pose l1/pivot 10deg\n    pose l2/pivot 10deg\n    at 100ms cut l2/lead.P2\n\
        at 200ms { press l1/tip/touch for 100ms; press l2/tip/touch for 100ms }\n\
        expect l1/hub/term \"tip 7 touched\" by 500ms\n    expect l2/hub/term never \"touched\"\n\
        expect angle l1/pivot 55deg..60deg by 2s\n    expect temperature l2/tip/mcu 0C..90C\n}\n";
    std::fs::write(dir.0.join("bench/hw/main.nhl"), main).unwrap();
    let bench = dir.0.join("bench");
    let v = nihilo(&bench, &["sim", "--wave", "l2/tip/V5"]);
    assert_eq!((v["ok"].as_bool(), codes(&v)), (Some(true), vec![]), "{v:#}");
    let run = &v["result"]["runs"][0];
    assert_eq!((run["passed"].as_bool(), run["not_judged"].as_array().unwrap().len()), (Some(true), 0), "{run:#}");
    assert!(bench.join("build/sim/both/l2/tip/V5.csv").is_file());

    // The same fall to the last digit but those that depend on which steps the circuit takes.
    assert_eq!(nihilo(&dir.0, &["sim", "falls"])["ok"], true);
    let ways = |at: &Path, columns: &[&str]| -> Vec<Vec<f64>> {
        let table = std::fs::read_to_string(at).unwrap();
        let head: Vec<&str> = table.lines().next().unwrap().split(',').collect();
        let at: Vec<usize> =
            columns.iter().map(|c| head.iter().position(|h| h == c).unwrap_or_else(|| panic!("{c} in {head:?}"))).collect();
        table
            .lines()
            .skip(1)
            .map(|l| l.split(',').collect::<Vec<_>>())
            .map(|l| at.iter().map(|i| l[*i].parse().unwrap()).collect())
            .collect()
    };
    let alone = ways(&dir.0.join("build/sim/falls/motion.csv"), &["pivot.angle"]);
    let two = ways(&bench.join("build/sim/both/motion.csv"), &["l1/pivot.angle", "l2/pivot.angle"]);
    assert!(alone.len() > 100 && alone.len() == two.len());
    for (a, b) in alone.iter().zip(&two) {
        assert!((a[0] - b[0]).abs() < 1e-3 && (a[0] - b[1]).abs() < 1e-3, "{a:?} {b:?}");
    }

    // A mistake in the firmware of a board deep inside is told with its place from here.
    let tip = dir.0.join("tip/fw");
    let file = std::fs::read_dir(&tip).unwrap().map(|e| e.unwrap().path()).find(|p| p.extension().is_some_and(|x| x == "c")).unwrap();
    let good = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("{good}\nint broken = nothing_at_all;\n")).unwrap();
    let v = nihilo(&bench, &["sim"]);
    let told = v["diagnostics"][0]["span"]["file"].as_str().unwrap();
    assert!(v["ok"] == false && told.starts_with("lever/tip/fw/"), "{v:#}");
    std::fs::write(&file, good).unwrap();

    let motion = nihilo(&bench, &["motion"]);
    assert_eq!(motion["ok"], true, "{motion:#}");
}
