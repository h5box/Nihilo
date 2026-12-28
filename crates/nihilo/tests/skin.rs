//! A skin that somebody else has drawn, around the lever of the examples: `check` says what is wrong with it, and where.

#[path = "../../nihilo-solid/tests/common/skin.rs"]
mod skin;

use nihilo_ir::solid::Pose;
use nihilo_solid::Mesh;
use serde_json::Value;
use skin::{Shell, stl};
use std::path::{Path, PathBuf};
use std::process::Command;

const SOLIDS: &str = r#"
solid Left { file "skins/left.stl" in mm; material "PLA"; made printed }
solid Right { file "skins/right.stl" in mm; material "PLA"; made printed }
solid Core { material "PLA"; made printed; box block 108mm x 20mm x 60mm }
solid Horn { material "PLA"; made printed; box block 6mm x 6mm x 40mm }
assembly Stand {
    put Core at 0mm -20mm 20mm
    put Left from y glued
    put Right from back y glued
    put Horn at 0mm 0mm 125mm glued
    skin Left Right shows Horn hides hub/usb hub/log
}
"#;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn empty(name: &str) -> Dir {
        let dir = Dir(std::env::temp_dir().join(format!("nihilo-skin-{name}-{}", std::process::id())));
        std::fs::create_dir_all(&dir.0).unwrap();
        dir
    }
    fn new(name: &str) -> Dir {
        let dir = Dir::empty(name);
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever");
        for device in ["hub", "tip"] {
            for file in ["nihilo.toml", "hw/main.nhl", "fw/main.c"] {
                dir.write(&format!("{device}/{file}"), &std::fs::read(source.join(device).join(file)).unwrap());
            }
        }
        dir.write("nihilo.toml", &std::fs::read(source.join("nihilo.toml")).unwrap());
        let lever = std::fs::read_to_string(source.join("hw/main.nhl")).unwrap();
        let lever = lever
            .replace("use tip\n", &format!("use tip\n{SOLIDS}"))
            .replace(
                "link stand { box 80mm x 80mm x 60mm; material PETG }",
                "link stand { body Stand; mass 200g; centre 0mm 0mm 50mm; inertia 1e-3kgm2 1e-3kgm2 1e-3kgm2 }",
            )
            .replace("at 0mm -40mm 30mm turn x 90deg", "at 0mm 25mm 40mm turn z 180deg");
        assert!(lever.contains("body Stand") && lever.contains("at 0mm 25mm 40mm turn z 180deg"));
        dir.write("hw/main.nhl", lever.as_bytes());
        dir
    }
    fn write(&self, file: &str, bytes: &[u8]) {
        let path = self.0.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    fn run(&self, command: &str) -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).args(["--json", command]).current_dir(&self.0).output().unwrap();
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
    }
    /// What `check` finds that belongs to the skin.
    fn found(&self, skin: &[Mesh; 2]) -> Vec<String> {
        for (name, mesh) in ["left", "right"].iter().zip(skin) {
            self.write(&format!("skins/{name}.stl"), &stl(mesh));
        }
        let v = self.run("check");
        let ours = |d: &&Value| d["severity"] == "error" || d["code"].as_str().is_some_and(|c| c.starts_with('M'));
        let one = |d: &Value| format!("{} {}", d["code"].as_str().unwrap(), d["message"].as_str().unwrap());
        v["diagnostics"].as_array().unwrap().iter().filter(ours).filter(|d| d["severity"] != "note").map(one).collect()
    }
}

fn good() -> Shell {
    Shell { open_deg: 15.0, ..Shell::default() }
}

fn halves(shell: &Shell) -> [Mesh; 2] {
    [true, false].map(|left| Shell { half: Some(left), columns: shell.columns / 2, ..*shell }.mesh())
}

fn moved(by: [f64; 3]) -> [Mesh; 2] {
    halves(&good()).map(|m| m.placed(&Pose::at(by[0], by[1], by[2])))
}

fn scaled(by: f64) -> [Mesh; 2] {
    halves(&good()).map(|m| Mesh { corners: m.corners.iter().map(|c| c.map(|v| v * by)).collect(), triangles: m.triangles })
}

#[test]
fn a_good_skin_passes_and_comes_out_as_it_went_in() {
    let dir = Dir::new("good");
    let skin = halves(&good());
    assert_eq!(dir.found(&skin), [""; 0]);
    let v = dir.run("solids");
    assert_eq!(v["ok"], true, "{v:#}");
    let written: Vec<&str> = v["result"]["files"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(written.contains(&"build/solids/Left.stl") && !written.contains(&"build/solids/Left.step"), "{written:?}");
    assert_eq!(std::fs::read(dir.0.join("build/solids/Left.stl")).unwrap(), stl(&skin[0]));
    let sheet = std::fs::read_to_string(dir.0.join("build/solids/machine.md")).unwrap();
    assert!(sheet.contains("Nor has it Left, Right: their files are triangles"), "{sheet}");

    // The same skin, and nobody has said that the horn may be seen.
    let main = std::fs::read_to_string(dir.0.join("hw/main.nhl")).unwrap();
    dir.write("hw/main.nhl", main.replace(" shows Horn", "").as_bytes());
    let found = dir.found(&skin);
    assert!(found.len() == 1 && found[0].starts_with("M017 Stand: Horn sticks out of the skin by at least 25.0 mm"), "{found:#?}");
}

#[test]
fn spoilt_copies_are_refused_where_they_are_wrong() {
    let dir = Dir::new("spoilt");
    let said = |skin: [Mesh; 2], codes: &[&str], words: &[&str]| {
        let found = dir.found(&skin);
        let hit = |f: &String| codes.iter().any(|c| f.starts_with(c)) && words.iter().all(|w| f.contains(w));
        assert!(found.iter().any(hit), "{codes:?} {words:?}: {found:#?}");
    };
    said(scaled(0.001), &["M016"], &["skins/left.stl", "unit is wrong"]);
    let mut torn = halves(&good());
    torn[1].triangles.drain(400..405);
    said(torn, &["M016"], &["skins/right.stl is not closed"]);
    said(halves(&Shell { wall_mm: 0.5, ..good() }), &["M006"], &["Left has a wall of 0.4"]);
    said(scaled(0.9), &["M009", "M017"], &["Core"]);
    said(scaled(0.7), &["M017"], &["Core"]);
    said(moved([5.0, 0.0, 0.0]), &["M009", "M017"], &["Core"]);
    said(moved([30.0, 0.0, 0.0]), &["M017"], &["Core sticks out"]);
    said(moved([0.0, -22.0, 0.0]), &["M017"], &["the board of hub sticks out"]);
    said(moved([0.0, -14.0, 0.0]), &["M009"], &["the board of hub is", "deep in Left"]);
}

/// A solid that is bought holds the place of the board in the assembly: it has its weight and its step, and no more is held against it.
#[test]
fn a_solid_may_stand_in_for_the_board() {
    let dir = Dir::new("stand-in");
    let skin = halves(&good());
    let main = std::fs::read_to_string(dir.0.join("hw/main.nhl")).unwrap();
    let unit = "    hub: Hub {\n";
    assert!(main.contains(unit));
    let with = |high: &str, put: &str, says: &str| {
        // Half a millimetre more than the board at each side, and low enough for the arm above it.
        let solid = format!("solid Room {{ bought \"a board\" 20g; box all 41mm x 41mm x {high} }}\nassembly Stand {{");
        let source = main.replace("assembly Stand {", &solid).replace("    put Left", &format!("    {put}\n    put Left"));
        dir.write("hw/main.nhl", source.replace(unit, &format!("{unit}        {says}\n")).as_bytes());
        dir.found(&skin)
    };
    let there = "put Room at 0mm 25mm 39.5mm turn z 180deg glued";
    assert_eq!(with("5mm", there, "stand-in Room"), [""; 0]);
    // Without the word both are there.
    let twice = with("5mm", there, "");
    assert!(twice.iter().any(|f| f.starts_with("M009 the board of hub is ") && f.contains(" deep in Room")), "{twice:#?}");
    let one = |found: Vec<String>, words: &str| assert!(found.len() == 1 && found[0].contains(words), "{words}: {found:#?}");
    one(
        with("5mm", "put Room at 0mm 25mm 45mm turn z 180deg glued", "stand-in Room"),
        "M009 the board of hub is 5.0 mm outside of Room, which stands in for it",
    );
    one(with("5mm", "", "stand-in Core"), "M009 no solid Core that is bought is in the body of stand, to stand in for hub");
    one(with("5mm", there, "stand-in Rom"), "E040 there is no solid `Rom`");
    // What is said to hold it is in the same body.
    assert_eq!(with("5mm", there, "stand-in Room; held by Left"), [""; 0]);
    one(with("5mm", there, "stand-in Room; held by Lefd"), "E040 there is no solid `Lefd`");
    one(with("5mm", "", "held by Room"), "M009 Room, which holds the board of hub, is not in the body of stand");
    // Its socket is higher than that.
    one(
        with("2.4mm", there, "stand-in Room"),
        "M009 Room, which stands in for hub, is smaller than that: beyond it reach hub/usb.j by 3.0 mm",
    );
}

/// What a program for solids makes of a skin and the bodies that are to be cut out of it.
fn cut(dir: &Dir) -> Option<Value> {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or_else(|_| "python3".into());
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/cut.py");
    let [skin, bodies, out] = ["skins/left.stl", "build/solids/Stand-openings.stl", "cut.stl"].map(|f| dir.0.join(f));
    let out = Command::new(python).arg(script).args([skin, bodies, out]).output().ok()?;
    let text = String::from_utf8(out.stdout).unwrap();
    if text.trim() == "missing" {
        eprintln!("skipped: OpenCASCADE or trimesh is not installed");
        return None;
    }
    // OpenCASCADE may have words of its own around the answer.
    let line = text.lines().find(|l| l.starts_with('{'));
    let line = line.unwrap_or_else(|| panic!("no answer, {}: {text}{}", out.status, String::from_utf8_lossy(&out.stderr)));
    Some(serde_json::from_str(line).unwrap())
}

#[test]
fn a_plug_needs_an_opening() {
    let dir = Dir::new("plug");
    let main = std::fs::read_to_string(dir.0.join("hw/main.nhl")).unwrap();
    let hides = |names: &str| dir.write("hw/main.nhl", main.replace(" hides hub/usb hub/log", names).as_bytes());
    let skin = halves(&good());
    hides(" hides hub/log");
    let found = dir.found(&skin);
    let [one] = &found[..] else { panic!("{found:#?}") };
    // The socket of the hub, 20 mm from the corner of a board of 40 mm that is turned around.
    let says = ["M018 Stand: Left is before hub/usb.j (plug)", "13 x 7.2 mm open from 0 45.5 43.3 towards 0 1 0: 100 %"];
    assert!(says.iter().all(|s| one.contains(s)), "{one}");
    // Nobody knows where the header of the hub will stand, and nobody asks for the socket of the cable.
    hides(" hides hub/usb");
    let found = dir.found(&skin);
    assert!(found.len() == 1 && found[0] == "M018 nobody knows yet where the openings for hub/log have to be", "{found:#?}");
    hides(" hides hub/usb hub/logg hub/log");
    let found = dir.found(&skin);
    assert!(found.len() == 1 && found[0].contains("`hides hub/logg`: no board"), "{found:#?}");

    // What is written is cut out by another program, and then there is an opening.
    hides(" hides hub/log");
    dir.run("solids");
    let Some(v) = cut(&dir) else { return };
    let (size, wall) = (13.0 * 7.2, 2.6);
    let long = v["ends"][1][1].as_f64().unwrap() - v["ends"][0][1].as_f64().unwrap();
    assert!(v["closed"] == true && (v["volume"].as_f64().unwrap() / (size * long) - 1.0).abs() < 1e-3, "{v}");
    assert!((v["cut"].as_f64().unwrap() / (size * wall) - 1.0).abs() < 0.02, "{v}");
    let main = dir.0.join("skins/left.stl");
    std::fs::rename(dir.0.join("cut.stl"), main).unwrap();
    let said = dir.run("check");
    let of = |code: &str| said["diagnostics"].as_array().unwrap().iter().filter(|d| d["code"] == code).count();
    assert_eq!((of("M018"), of("M016"), of("M017")), (0, 0, 0), "{said:#}");
}

/// What whoever draws a skin gets to know, against the sizes in the source.
#[test]
fn the_bones_are_handed_out() {
    let dir = Dir::new("bones");
    dir.found(&halves(&good()));
    dir.run("solids");
    let at = |file: &str| dir.0.join("build/solids/bones").join(file);
    let v: Value = serde_json::from_slice(&std::fs::read(at("bones.json")).unwrap()).unwrap();
    assert_eq!(v["joints"][0]["at_mm"], serde_json::json!([0.0, 0.0, 60.0]));
    assert_eq!(
        (&v["joints"][0]["axis"], &v["joints"][0]["range_deg"]),
        (&serde_json::json!([0.0, 1.0, 0.0]), &serde_json::json!([-60.0, 60.0]))
    );
    let of = |part: &str| v["parts"].as_array().unwrap().iter().find(|p| p["part"] == part).unwrap_or_else(|| panic!("{part}: {v:#}"));
    assert_eq!(of("Core")["box_mm"], serde_json::json!([[-54.0, -30.0, 20.0], [54.0, -10.0, 80.0]]));
    assert_eq!(of("hub")["box_mm"], serde_json::json!([[-20.0, 5.0, 40.0], [20.0, 45.0, 41.6]]));
    assert!(of("hub/usb.j")["of"] == "stand" && !v["parts"].to_string().contains("Left"));
    let usb = &v["openings"][0];
    assert_eq!((&usb["part"], &usb["kind"], &usb["towards"]), (&"hub/usb.j".into(), &"plug".into(), &serde_json::json!([0.0, 1.0, 0.0])));
    assert_eq!(v["openings_without_a_place"], serde_json::json!(["hub/log", "tip/touch"]));
    // An arm of 200 mm that turns by 60 degrees to both sides takes a third of a disc, 12 mm deep, and half of itself at each end;
    // the board of the tip goes along.
    let room = std::fs::read(at("rooms/arm.stl")).unwrap();
    let corner = |t: &[u8], i: usize| [0, 1, 2].map(|k| f64::from(f32::from_le_bytes(t[12 + 12 * i + 4 * k..][..4].try_into().unwrap())));
    let triangles: Vec<[[f64; 3]; 3]> = room[84..].chunks(50).map(|t| [0, 1, 2].map(|i| corner(t, i))).collect();
    let volume: f64 = triangles
        .iter()
        .map(|[a, b, c]| (0..3).map(|i| a[i] * (b[(i + 1) % 3] * c[(i + 2) % 3] - b[(i + 2) % 3] * c[(i + 1) % 3])).sum::<f64>() / 6.0)
        .sum();
    let more = v["links"][1]["room"]["larger_mm"].as_f64().unwrap();
    let least = (std::f64::consts::PI / 3.0 * 200.0f64.powi(2) + 200.0 * 20.0) * 12.0;
    assert!(volume > least && volume < 2.0 * least, "{volume} and {least}");
    let across = triangles.iter().flatten().map(|c| c[0]).fold(0.0, f64::max);
    let tip = 200.0 * 60f64.to_radians().sin() + 10.0 * 60f64.to_radians().cos();
    assert!((tip..tip + more).contains(&across), "{across} and {tip}");
}

/// A device in a case that its source draws: the program knows where all of its parts stand.
#[test]
fn a_case_around_a_device_has_openings_too() {
    let dir = Dir::empty("device");
    let nihilo = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).arg("--json").args(args).current_dir(&dir.0).output().unwrap();
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    nihilo(&["init", "--name", "thing"]);
    let device = std::fs::read_to_string(dir.0.join("hw/main.nhl")).unwrap();
    let device = device
        .replace("enclosure { wall 2mm }", "")
        .replace("place usb.j edge bottom", "place usb.j edge bottom at 20mm\nplace led at 12mm 12mm");
    let said = |low: &str, high: &str| {
        let case = format!(
            "solid Low {{ box b from -3mm -3mm -10mm to 43mm 33mm 0mm; cut box room from -1mm -1mm -8mm to 41mm 31mm 0mm\n{low} }}\n\
             solid High {{ box b from -3mm -3mm 0mm to 43mm 33mm 14mm; cut box room from -1mm -1mm 0mm to 41mm 31mm 12mm\n{high} }}\n\
             assembly Case {{ put Low; put Thing.board glued; put High glued; skin Low High }}\n"
        );
        dir.write("hw/main.nhl", format!("{device}\n{case}").as_bytes());
        let v = nihilo(&["solids"]);
        let one = |d: &Value| (d["code"] == "M018").then(|| d["message"].as_str().unwrap().to_string());
        v["diagnostics"].as_array().unwrap_or_else(|| panic!("{v:#}")).iter().filter_map(one).collect::<Vec<_>>()
    };
    let found = said("", "");
    assert!(found.len() == 2 && found[0].contains("High is before led (light)") && found[1].contains("usb.j (plug)"), "{found:#?}");
    // The socket is 13 x 7.2 mm around its middle, 1.7 mm above the board, and lies in both halves.
    let window = "cut box usb from 13.4mm -4mm -2mm to 26.6mm 0mm 5.4mm";
    let found = said("", &format!("{window}\ncut cylinder light 2.2mm x 5mm at 12mm 12mm 10mm"));
    assert!(found.len() == 1 && found[0].contains("Low is before usb.j"), "{found:#?}");
    assert_eq!(said(window, &format!("{window}\ncut cylinder light 2.2mm x 5mm at 12mm 12mm 10mm")), [""; 0]);
}

/// The page shows what covers a thing with no more triangles than a page bears, and says so.
#[test]
fn a_page_shows_a_large_skin_coarsely() {
    let dir = Dir::empty("page");
    let nihilo = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_nihilo")).arg("--json").args(args).current_dir(&dir.0).output().unwrap();
    };
    nihilo(&["init", "--name", "thing"]);
    let device = std::fs::read_to_string(dir.0.join("hw/main.nhl")).unwrap().replace("enclosure { wall 2mm }", "");
    let case = "solid Dome { file \"dome.stl\" in mm; material \"PLA\"; made printed }\nsolid Foot { material \"PLA\"; box b 5mm x 5mm x 5mm }\n\
                assembly Case { put Thing.board; put Dome at 20mm 15mm -20mm glued; put Foot at 20mm 15mm -40mm glued; skin Dome }\n";
    dir.write("hw/main.nhl", format!("{device}\n{case}").as_bytes());
    let dome = Shell { half_mm: [60.0, 50.0, 40.0], high_mm: 20.0, rows: 160, columns: 320, ..Shell::default() }.mesh();
    assert!(dome.triangles.len() > 200_000);
    dir.write("dome.stl", &stl(&dome));
    nihilo(&["view"]);
    let page = std::fs::read_to_string(dir.0.join("build/view.html")).unwrap();
    assert!(page.contains("{\"gap\":\"coarse\",\"names\":\"Dome\"}"));
    assert!(page.len() < 4_000_000, "{} bytes", page.len());
}

const HOODED: &str = r#"
solid Shin { material "PLA"; made printed; box b from -35mm -35mm 0mm to 35mm 35mm 50mm; cut box room from -32mm -32mm 3mm to 32mm 32mm 50mm }
solid Post { material "PLA"; made printed; box b from -28mm -5mm 3mm to -22mm 5mm 45mm }
solid Horn { material "PLA"; made printed; box b from 52mm -3mm 42mm to 58mm 3mm 48mm }
solid Hood { material "PLA"; made printed; box b from -45mm -45mm -20mm to 45mm 45mm 40mm; cut box room from -42mm -42mm -20mm to 42mm 42mm 37mm }
solid Beam { material "PLA"; made printed; box b from -5mm -5mm 0mm to 5mm 5mm 30mm }
assembly Stand { put Shin; put Post glued; skin Shin openings 30mm }
assembly Arm { put Beam; put Hood glued; skin Hood }
"#;

/// The hood of the arm closes the shin of the stand from above: what is in there is bare for the skin of its own link, and covered on
/// the machine until the hood swings aside.
#[test]
fn the_skin_of_the_next_link_covers_too() {
    let dir = Dir::new("hood");
    let lever = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever/hw/main.nhl")).unwrap();
    let mass = "mass 200g; centre 0mm 0mm 20mm; inertia 1e-3kgm2 1e-3kgm2 1e-3kgm2";
    let arm = "link arm {\n        box 20mm x 12mm x 200mm\n        material aluminium\n    }";
    let machine = lever
        .replace("link stand { box 80mm x 80mm x 60mm; material PETG }", &format!("link stand {{ body Stand; {mass} }}"))
        .replace(arm, &format!("link arm {{ body Arm; {mass} }}"))
        .replace("at 0mm -40mm 30mm turn x 90deg", "at 5mm 0mm 20mm")
        .replace("at 0mm 7mm 180mm turn x -90deg", "at 0mm 0mm 32mm");
    assert_eq!(machine.matches("{ body ").count(), 2);
    let found = |solids: &str, range: &str| -> Vec<(bool, String)> {
        let source = format!("{solids}\n{}", machine.replace("-60deg..60deg", range));
        let source = source.replacen("use hub\nuse tip\n", "", 1);
        dir.write("hw/main.nhl", format!("use hub\nuse tip\n{source}").as_bytes());
        let v = dir.run("check");
        let all = v["diagnostics"].as_array().unwrap_or_else(|| panic!("{v:#}"));
        assert!(all.iter().all(|d| !d["code"].as_str().unwrap().starts_with('E')), "{v:#}");
        let one = |d: &Value| (d["severity"] == "error", d["message"].as_str().unwrap().to_string());
        all.iter().filter(|d| d["code"] == "M017").map(one).collect()
    };
    assert_eq!(found(HOODED, "-12deg..12deg"), []);

    // Turned aside it shows them, and that is a warning with the joint and the angle.
    let wide = found(HOODED, "-60deg..60deg");
    let says =
        |x: &(bool, String)| !x.0 && x.1.starts_with("lever: with pivot at ") && x.1.contains("60° something looks out of the skins");
    assert!(!wide.is_empty() && wide.len() <= 2 && wide.iter().all(says), "{wide:#?}");
    let all = wide.iter().map(|x| x.1.as_str()).collect::<String>();
    assert!(all.matches("Stand.Post by ").count() == 1 && all.matches("the board of hub by ").count() == 1, "{all}");

    // A hood that is no skin covers nothing.
    let bare = found(&HOODED.replace("glued; skin Hood", "glued"), "-12deg..12deg");
    let behind = "behind that lie Post, the board of hub";
    assert!(bare.iter().any(|x| x.0 && x.1.contains("Stand: the skin is open at ") && x.1.contains(behind)), "{bare:#?}");
    // One opening, one finding.
    assert_eq!(bare.iter().filter(|x| x.1.contains("is open at ")).count(), 1, "{bare:#?}");

    // Beside both: 13 mm from the hood, less what the cells of 1 mm swallow, and the place in the axes of the link.
    let horned = found(&HOODED.replace("put Post glued", "put Post glued; put Horn glued"), "-12deg..12deg");
    let [(true, one)] = &horned[..] else { panic!("{horned:#?}") };
    assert!(
        one.starts_with("lever: Stand.Horn sticks out of all skins by ")
            && one.contains(" at 58.0 ")
            && one.ends_with("in the axes of stand"),
        "{one}"
    );
    let mm: f64 = one.split("skins by ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!((11.0..=13.5).contains(&mm), "{one}");
}

/// A camera behind a plate with a hole.
#[test]
fn a_solid_of_its_own_link_stands_in_the_picture() {
    let dir = Dir::new("camera");
    let device = "[device]\nname = \"eye\"\nversion = \"0.1.0\"\nhardware = \"hw/main.nhl\"\n";
    dir.write("eye/nihilo.toml", device.as_bytes());
    dir.write("eye/hw/main.nhl", b"use sensor/camera-module-3\ndevice Eye {\n    net GND ground\n    eye: Camera3\n}\n");
    let main = std::fs::read_to_string(dir.0.join("hw/main.nhl")).unwrap();
    let skin = halves(&good());
    let with = |hole: &str, plate: &str| {
        // Above all the rest, looking up.
        let solids = format!("use eye\n{}", SOLIDS.replace("    put Horn", &format!("    {plate}\n    put Horn")));
        let solids =
            solids.replace("solid Horn", "solid Plate { material \"PLA\"; made printed; box block 60mm x 60mm x 2mm; HOLE }\nsolid Horn");
        let hole = format!("cut box hole {hole} x 10mm at 0mm 0mm -4mm");
        let source = main.replace(SOLIDS, &solids.replace("HOLE", &hole));
        let unit = "    eye: Eye {\n        on stand at 0mm 0mm 300mm\n        mass 4g\n    }\n    hub: Hub {\n";
        dir.write("hw/main.nhl", source.replace("    hub: Hub {\n", unit).as_bytes());
        dir.found(&skin);
        let v = dir.run("check");
        let ours = |d: &&Value| d["code"] == "M021" || d["code"].as_str().unwrap().starts_with('E');
        let one =
            |d: &Value| format!("{} {} {}", d["severity"].as_str().unwrap(), d["code"].as_str().unwrap(), d["message"].as_str().unwrap());
        v["diagnostics"].as_array().unwrap().iter().filter(ours).map(one).collect::<Vec<_>>()
    };
    let middle = "put Plate at 0mm 2.469mm 320mm glued";
    assert_eq!(with("14mm x 8mm", ""), [""; 0]);
    assert_eq!(with("20mm x 12mm", middle), [""; 0]);
    // The far side of the plate is 322 - 306.98 mm before the glass, where 66 x 41 degrees are so much to each side.
    let (wide, high) = (15.02 * 33_f64.to_radians().tan(), 15.02 * 20.5_f64.to_radians().tan());
    let share = |found: &[String]| found[0].split(": ").nth(2).unwrap().split(" %").next().unwrap().parse::<f64>().unwrap() / 100.0;
    let small = with("14mm x 8mm", middle);
    assert!(small.len() == 1 && small[0].starts_with("warning M021 eye/eye: Plate of its own link stands in its picture"), "{small:#?}");
    assert!((share(&small) - (1.0 - 7.0 / wide * 4.0 / high)).abs() < 0.03, "{small:#?}");
    // The upper edge of the picture is at -y, and there the hole now ends 3 mm beside the middle.
    let beside = with("20mm x 12mm", "put Plate at 0mm 5.469mm 320mm glued");
    assert!(beside.len() == 1 && beside[0].starts_with("note M021") && beside[0].contains(" at the upper edge: "), "{beside:#?}");
    assert!((share(&beside) - (high - 3.0) / (2.0 * high)).abs() < 0.03, "{beside:#?}");
}
