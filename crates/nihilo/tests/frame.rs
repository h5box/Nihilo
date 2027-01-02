//! A machine whose links are solids: `solids` puts them where the joints say, and tells how they go together.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;

// 20 x 20 x 50 mm of PLA are 24.8 g; the lever is 60 x 10 x 5 mm without its eye.
const MACHINE: &str = r#"
solid Post { brief "post of steel"; material "PLA"; box body 20mm x 20mm x 50mm; hole pin 3.3mm in body.top depth 12mm }
solid Lever { material "PLA"; box bar from -10mm -5mm 0mm to 50mm 5mm 5mm; hole eye 4.5mm in bar.top through at 0mm 0mm }
solid Washer { bought "washer 5.3 x 10" 0.4g; cylinder ring 10mm x 1mm; cut cylinder bore 5.3mm x 1mm }
assembly Foot { put Post; put Washer at 0mm 0mm 50mm glued }
assembly Whole {
    put Foot as foot
    put Lever at 0mm 0mm 51mm turn z 90deg
    screws pivot "M4" 16mm in Lever.eye
}
machine Swing {
    body Whole
    link foot { body Foot; mass 24.7g; centre 0mm 0mm 25.4mm; inertia 6.03e-6kgm2 6.03e-6kgm2 1.66e-6kgm2 }
    link lever { body Lever; mass 3.62g; centre 20.5mm 0mm 2.5mm; inertia 3.8e-8kgm2 1.07e-6kgm2 1.09e-6kgm2 }
    joint swing from foot to lever { hinge z; at 0mm 0mm 51mm turn z 90deg; range -30deg..30deg }
}
"#;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = Dir(std::env::temp_dir().join(format!("nihilo-frame-{name}-{}", std::process::id())));
        std::fs::create_dir_all(dir.0.join("hw")).unwrap();
        std::fs::write(dir.0.join("nihilo.toml"), "[machine]\nname = \"swing\"\n").unwrap();
        dir
    }
    fn run(&self, source: &str, command: &str) -> Value {
        std::fs::write(self.0.join("hw/main.nhl"), source).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).args(["--json", command]).current_dir(&self.0).output().unwrap();
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
    }
    fn codes(&self, source: &str) -> Vec<String> {
        let v = self.run(source, "solids");
        let one =
            |d: &Value| format!("{} {} {}", d["code"].as_str().unwrap(), d["message"].as_str().unwrap(), d["help"].as_str().unwrap_or(""));
        v["diagnostics"].as_array().unwrap().iter().filter(|d| d["severity"] != "note").map(one).collect()
    }
}

/// What OpenCASCADE reads in a file. None without it.
fn read(file: &Path) -> Option<Value> {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or_else(|_| "python3".into());
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nihilo-solid/tests/step.py");
    let out = Command::new(python).arg(script).arg(file).output().ok()?;
    let text = String::from_utf8(out.stdout).unwrap();
    if text.trim() == "missing" || text.is_empty() {
        eprintln!("skipped: OpenCASCADE is not installed");
        return None;
    }
    Some(serde_json::from_str::<Value>(&text).unwrap()[0].clone())
}

#[test]
fn the_links_stand_where_the_joints_say() {
    let dir = Dir::new("stand");
    let v = dir.run(MACHINE, "solids");
    let loud: Vec<&Value> = v["diagnostics"].as_array().unwrap().iter().filter(|d| d["severity"] != "note").collect();
    assert!(loud.is_empty(), "{loud:#?}");
    let files: Vec<&str> = v["result"]["files"].as_array().unwrap().iter().map(|f| f.as_str().unwrap()).collect();
    for name in ["Post.step", "Post.stl", "Lever.step", "Lever.stl", "machine.step", "machine.md"] {
        assert!(files.contains(&format!("build/solids/{name}").as_str()), "{files:?}");
    }
    let at = dir.0.join("build/solids");
    let sheet = std::fs::read_to_string(at.join("machine.md")).unwrap();
    for line in ["| 1 | Post | printed, PLA | 20.0 x 20.0 x 50.0 |", "| 1 | washer 5.3 x 10 |", "| 1 | screw M4 x 16 ISO 4762 8.8 |"] {
        assert!(sheet.contains(line), "{sheet}");
    }
    // The foot is put together before the whole.
    assert!(sheet.find("### Foot").unwrap() < sheet.find("### Whole").unwrap());
    // A picture for each step, beside its words, and once more in a page that needs no other file.
    assert!(
        sheet.contains("3. turn 1 screw M4 x 16 in through Lever.eye, 10.0 mm into foot.Post\n\n   ![Step 3](steps/Whole-3.png)"),
        "{sheet}"
    );
    let page = std::fs::read_to_string(at.join("steps.html")).unwrap();
    for name in ["Foot-1", "Foot-2", "Whole-1", "Whole-2", "Whole-3"] {
        assert!(files.contains(&format!("build/solids/steps/{name}.png").as_str()), "{files:?}");
        let png = std::fs::read(at.join(format!("steps/{name}.png"))).unwrap();
        assert!(page.contains(&nihilo_ir::base64::encode(&png)), "{name} is not in the page");
    }
    for says in [
        "<h1>Putting swing together</h1>",
        "<b>3</b>Turn in 1 screw M4 x 16, cylinder head, through: Lever. Their thread holds 10.0 mm deep in: post of steel.",
        // No axes, and what holds is no glue.
        "<b>2</b>Put in place: Lever. It stops at: Washer.",
        "<b>2</b>Glue in place: Washer. It stops at: post of steel.",
    ] {
        assert!(page.contains(says), "{says}\n{}", page.split("<img").map(|p| p.split_once("\">").map_or(p, |x| x.1)).collect::<String>());
    }
    assert!(page.matches("<figure>").count() == 5 && !page.contains("src=\"steps/") && !page.contains("http"));

    let first = std::fs::read(at.join("machine.step")).unwrap();
    if let Some(r) = read(&at.join("machine.step")) {
        assert_eq!((&r["valid"], &r["solids"]), (&json!(true), &json!(3)));
        let tau = std::f64::consts::TAU;
        let disc = |d: f64, h: f64| tau / 8.0 * d * d * h;
        let volume = 20_000.0 - disc(3.3, 12.0) + 3000.0 - disc(4.5, 5.0) + disc(10.0, 1.0) - disc(5.3, 1.0);
        assert!((r["volume"].as_f64().unwrap() - volume).abs() < 1e-3, "{r}");
        // The lever points along y, for the joint turns it by 90 degrees.
        let corners = [-10.0, -10.0, 0.0, 10.0, 50.0, 56.0];
        for (i, want) in corners.iter().enumerate() {
            assert!((r["box"][i].as_f64().unwrap() - want).abs() < 1e-5, "{r}");
        }
    }
    dir.run(MACHINE, "solids");
    assert!(std::fs::read(at.join("machine.step")).unwrap() == first, "the same source gives another file");
}

/// A rod that is round stands between its two balls, in the file of the machine and in the table of its bones. One of which nobody knows how
/// thick it is has no solid.
#[test]
fn rods_reach_from_ball_to_ball() {
    let dir = Dir::new("rods");
    let rods = "link lever { body Lever; mass 3.62g; centre 20.5mm 0mm 2.5mm; inertia 3.8e-8kgm2 1.07e-6kgm2 1.09e-6kgm2 }
    rod stay from foot at 40mm 0mm 25mm to lever at 30mm 0mm 5mm { round 4mm; material 304; force 100N }
    rod tube from foot at 40mm 0mm 25mm to lever at 30mm 0mm 5mm { stiffness 1MN/m; mass 2g; force 100N }";
    let (before, after) = MACHINE.split_once("    link lever").unwrap();
    let v = dir.run(&format!("{before}    {rods}{}", &after[after.find('\n').unwrap()..]), "solids");
    assert_eq!(v["ok"], true, "{v:#}");
    let at = dir.0.join("build/solids");
    let bones: Value = serde_json::from_slice(&std::fs::read(at.join("bones/bones.json")).unwrap()).unwrap();
    // The lever points along y.
    let long = (40.0f64 * 40.0 + 30.0 * 30.0 + 31.0 * 31.0).sqrt();
    assert_eq!(
        bones["rods"][0]["ends"],
        json!([{ "link": "foot", "at_mm": [40.0, 0.0, 25.0] }, { "link": "lever", "at_mm": [0.0, 30.0, 56.0] }])
    );
    assert!((bones["rods"][0]["length_mm"].as_f64().unwrap() - long).abs() < 0.01 && bones["rods"][1]["round_mm"].is_null(), "{bones:#}");
    if let Some(r) = read(&at.join("machine.step")) {
        assert_eq!((&r["valid"], &r["solids"]), (&json!(true), &json!(4)));
        let disc = |d: f64, h: f64| std::f64::consts::FRAC_PI_4 * d * d * h;
        let volume = 20_000.0 - disc(3.3, 12.0) + 3000.0 - disc(4.5, 5.0) + disc(10.0, 1.0) - disc(5.3, 1.0) + disc(4.0, long);
        assert!((r["volume"].as_f64().unwrap() - volume).abs() < 1e-3, "{r}");
        // How far its round ends reach beside the balls.
        let beside = |way: f64| 2.0 * (1.0 - (way / long) * (way / long)).sqrt();
        let corners = [-10.0, -10.0, 0.0, 40.0 + beside(40.0), 50.0, 56.0 + beside(31.0)];
        for (i, want) in corners.iter().enumerate() {
            assert!((r["box"][i].as_f64().unwrap() - want).abs() < 1e-3, "{i}: {want} mm, {r}");
        }
    }
}

/// The page in another language, from a table: what it does not have is counted, not passed over.
#[test]
fn the_steps_are_told_in_another_language() {
    let dir = Dir::new("words");
    // What hands do to what has just come stands in the same picture.
    let source = MACHINE.replace("glued }", "glued; do \"Oil it, it's dry.\" at Washer }");
    dir.run(&source, "solids");
    let at = dir.0.join("build/solids");
    let list = std::fs::read_to_string(at.join("words.csv")).unwrap();
    assert!(list.contains("\n\"Oil it, it's dry.\",,Foot 2\n") && list.contains("\npost of steel,,Foot"), "{list}");
    let page = std::fs::read_to_string(at.join("steps.html")).unwrap();
    assert!(page.contains("<b>2\u{2013}3</b>Glue in place: Washer. It stops at: post of steel.<p>Oil it, it's dry.</p>"));
    let german = list
        .replace("\"Oil it, it's dry.\",", "\"Oil it, it's dry.\",\"Ölen, es ist trocken.\"")
        .replace("post of steel,", "post of steel,Pfosten");
    let german = german.replace("Glue in place: {what}.,", "Glue in place: {what}.,{what} ankleben.");
    std::fs::write(dir.0.join("words.de.csv"), &german).unwrap();
    let run = |words: &str| {
        let out =
            Command::new(env!("CARGO_BIN_EXE_nihilo")).args(["--json", "solids", "--words", words]).current_dir(&dir.0).output().unwrap();
        serde_json::from_slice::<Value>(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
    };
    let v = run("words.de.csv");
    let page = std::fs::read_to_string(at.join("steps.de.html")).unwrap();
    assert!(page.starts_with("<!DOCTYPE html>\n<html lang=\"de\">"));
    assert!(page.contains("Washer ankleben. It stops at: Pfosten.<p>Ölen, es ist trocken.</p>"));
    let told = |v: &Value| v["diagnostics"].as_array().unwrap().iter().find(|d| d["code"] == "M020").cloned();
    let missing = told(&v).unwrap();
    let all = list.lines().count() - 1;
    assert!(
        missing["severity"] == "warning" && missing["message"].as_str().unwrap().starts_with(&format!("{} of the {all} ", all - 3)),
        "{missing}"
    );
    assert_eq!(std::fs::read_to_string(at.join("words.csv")).unwrap(), german);
    // The name is lost.
    std::fs::write(dir.0.join("words.de.csv"), german.replace("{what} ankleben.", "Ankleben.")).unwrap();
    assert!(run("words.de.csv")["diagnostics"].as_array().unwrap().iter().any(|d| d["code"] == "M020" && d["severity"] == "error"));
    assert!(run("words.fr.csv")["diagnostics"].as_array().unwrap().iter().any(|d| d["code"] == "T001"));
}

/// A board says itself what it is screwed down with.
#[test]
fn a_board_brings_its_screws() {
    let dir = Dir::new("board");
    let board = |name: &str, screws: &str| {
        let text = format!(
            "use passive\ndevice {name} {{\n    net GND ground\n    net V 3.3V\n    V -- r: Res(10k) -- GND\n    \
             board {{ size 30mm x 20mm; {screws} }}\n}}\n"
        );
        let at = dir.0.join(name.to_lowercase());
        std::fs::create_dir_all(at.join("hw")).unwrap();
        std::fs::write(at.join("nihilo.toml"), format!("[device]\nname = \"{}\"\n", name.to_lowercase())).unwrap();
        std::fs::write(at.join("hw/main.nhl"), text).unwrap();
    };
    board("Held", "screws \"M2.5\" inset 3.5mm");
    board("Loose", "");
    let source = format!("use held loose\n{MACHINE}").replace(
        "    joint swing",
        "    a: Held { on foot at 0mm 0mm 10mm; mass 5g }\n    b: Loose { on foot at 0mm 0mm 30mm; mass 5g }\n    joint swing",
    );
    let v = dir.run(&source, "solids");
    let at = dir.0.join("build/solids/machine.md");
    let sheet = std::fs::read_to_string(at).unwrap_or_else(|e| panic!("{e} {v:#}"));
    for line in [
        "| a | held | foot | 0 0 10 | 4 screws M2.5 |",
        "- Fix `a` to `foot` with 4 screws M2.5, as long as what lies below asks.",
        "- Fix `b` to `foot`, which has no holes for screws.",
    ] {
        assert!(sheet.contains(line), "{line}\n{sheet}\n{:#}", v["diagnostics"]);
    }
}

/// The mass of a link is that of its solids, and what else hangs on it.
#[test]
fn a_link_weighs_what_its_body_does() {
    let dir = Dir::new("weighed");
    let foot = "mass 24.7g; centre 0mm 0mm 25.4mm; inertia 6.03e-6kgm2 6.03e-6kgm2 1.66e-6kgm2";
    let lever = "mass 3.62g; centre 20.5mm 0mm 2.5mm; inertia 3.8e-8kgm2 1.07e-6kgm2 1.09e-6kgm2";
    assert!(MACHINE.contains(foot) && MACHINE.contains(lever));
    let with = |a: &str, b: &str| MACHINE.replace(foot, a).replace(lever, b);
    let plain = with("mass from body", "mass from body");
    assert_eq!(dir.codes(&plain), [""; 0]);
    let grams = |source: &str| {
        let v = dir.run(source, "check");
        v["result"]["mass_kg"].as_f64().unwrap_or_else(|| panic!("{v:#}")) * 1e3
    };
    // 1.24 g/cm3 of PLA less the holes, the pin with a cone of 118 degrees at its end or none, and 0.4 g of the washer.
    let hole = |d: f64, deep: f64| std::f64::consts::PI * 0.25 * d * d * deep;
    let made = (20.0 * 20.0 * 50.0 - hole(3.3, 12.0) + 60.0 * 10.0 * 5.0 - hole(4.5, 5.0)) * 1.24e-3 + 0.4;
    let all = grams(&plain);
    assert!((all - made).abs() < 0.02, "{all} {made}");
    let more = grams(&with("mass from body and 12g", "mass from body and 3g at 50mm 0mm 2.5mm"));
    assert!((more - all - 15.0).abs() < 1e-6, "{more} {all}");
    // The solids change, and the link with them.
    let thicker = grams(&plain.replace("50mm 5mm 5mm; hole eye", "50mm 5mm 5mm; box rib from 0mm -1mm 5mm to 40mm 1mm 9mm; hole eye"));
    assert!(thicker > all + 0.3, "{thicker} {all}");
    for (one, code, text) in [
        ("mass from body; centre 0mm 0mm 1mm", "E031", "`mass from body` and `centre`"),
        ("mass from body; material PLA", "E031", "`material`"),
        ("mass from box", "E022", "from what is this mass?"),
        ("mass from body and -1g", "E021", "greater than zero"),
    ] {
        let codes = dir.codes(&with(one, "mass from body"));
        assert!(codes.len() == 1 && codes[0].starts_with(code) && codes[0].contains(text), "{one}: {codes:#?}");
    }
    let bare = dir.codes(&plain.replace("body Lever; mass", "mass"));
    assert!(bare.iter().any(|c| c.starts_with("E022") && c.contains("no body")), "{bare:#?}");
    let light = dir.codes(&plain.replace("solid Lever { material \"PLA\"", "solid Lever { bought \"a lever\" 0g"));
    assert!(light.iter().any(|c| c.starts_with("E022") && c.contains("link lever weighs nothing")), "{light:#?}");
}

/// Whoever orders gets the files of the links, too.
#[test]
fn a_package_has_the_links() {
    let dir = Dir::new("package");
    let v = dir.run(MACHINE, "fab");
    assert_eq!(v["ok"], true, "{v:#}");
    let at = dir.0.join("build/fab");
    for name in ["Post.step", "Lever.stl", "machine.step", "machine.md", "print.md", "steps.html", "steps/Whole-3.png"] {
        assert!(at.join("mechanics").join(name).is_file(), "{name}: {v:#}");
    }
    let order = std::fs::read_to_string(at.join("order.md")).unwrap();
    assert!(order.contains("mechanics/machine.md") && !order.contains("No drawing of them"), "{order}");
    // The links of a source that has changed are not those of the package.
    let v = dir.run(&MACHINE.replace("box bar from -10mm", "box bar from -11mm"), "deploy");
    assert_eq!(v["ok"], false, "{v:#}");
}

/// A camera from a shop needs no factory: it is bought. Whatever has anything to solder, to wire or to keep is judged as ever.
#[test]
fn a_bought_thing_needs_no_package() {
    let dir = Dir::new("bought");
    std::fs::create_dir_all(dir.0.join("eye/hw")).unwrap();
    std::fs::write(dir.0.join("eye/nihilo.toml"), "[device]\nname = \"eye\"\nversion = \"0.1.0\"\n").unwrap();
    let eye = |more: &str| {
        let text = format!(
            "use sensor/camera-module-3\nuse battery/cells\npart Hood {{ class other; off-board; brief \"hood of a shop\"; pin 1 A passive; source {{ maker \"A shop\"; mpn \"Hood\"; supplier \"A shop\" }} }}\ndevice Eye {{\n    net GND ground\n    eye: Camera3\n    hood: Hood\n{more}}}\n"
        );
        std::fs::write(dir.0.join("eye/hw/main.nhl"), text).unwrap();
    };
    let units = "machine Swing {\n    limits { quantity 3 }\n    left: Eye { on foot at -20mm 0mm 60mm }\n    right: Eye { on foot at 20mm 0mm 60mm }\n";
    let machine = format!("use eye\n{}", MACHINE.replace("machine Swing {\n", units));
    eye("");
    let v = dir.run(&machine, "fab");
    assert_eq!(v["ok"], true, "{v:#}");
    let boards = &v["result"]["boards"];
    assert!(boards[0]["bought"] == true && boards[0]["units"] == json!(["left", "right"]) && boards[0]["verdict"].is_null(), "{boards:#}");
    let read = |file: &str| std::fs::read_to_string(dir.0.join("build/fab").join(file)).unwrap();
    // Two for each of three machines. One has a price and its date, the other has none, and that is said.
    let (list, order) = (read("purchase.csv"), read("order.md"));
    let line = |of: &str| list.lines().find(|l| l.contains(of)).unwrap_or_else(|| panic!("{of}: {list}"));
    let (camera, hood) = (line("Camera Module 3"), line("hood of a shop"));
    let usd = v["result"]["cost"]["usd"].as_f64().unwrap();
    assert!(camera.starts_with("you,") && camera.contains(&format!(",2 x eye,2,6,{usd},202")) && usd > 6.0 * 20.0, "{camera}");
    assert_eq!(hood, "you,hood of a shop,2 x eye,2,6,,,A shop,Hood,");
    assert!(order.contains("lacks parts without a price in their package: hood of a shop."), "{order}");
    assert!(order.contains("- eye (left and right): bought, nothing to make\n") && !order.contains("devices/eye"), "{order}");
    assert!(order.contains("- Nothing was simulated or attacked of what is only bought: eye.\n"), "{order}");
    assert!(!dir.0.join("build/fab/devices").exists() && v["result"]["cost"]["orders"] == json!([]), "{v:#}");
    assert_eq!(dir.run(&machine, "deploy")["ok"], true);

    for more in [
        "    net V 3.7V\n    cell: Lp503035\n    cell.PLUS -- V\n    cell.MINUS -- GND\n    r: Res(1k)\n    r.A -- V\n    r.B -- GND\n",
        "    r: Res(1k)\n",
        "    cell: Lp503035\n    cell.MINUS -- GND\n",
        "    board { size 20mm x 20mm }\n",
        "    limits { cost 30USD }\n",
    ] {
        eye(more);
        let v = dir.run(&machine, "fab");
        let none = v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == "E040" && d["message"] == "eye: the device has no scenario, so nothing shows that the device works");
        assert!(v["ok"] == false && none, "{more}: {v:#}");
    }
}

#[test]
fn what_does_not_fit_together_is_told() {
    let dir = Dir::new("wrong");
    let said = |from: &str, to: &str, code: &str, text: &str| {
        assert!(MACHINE.contains(from), "{from}");
        let codes = dir.codes(&MACHINE.replacen(from, to, 1));
        assert!(codes.len() == 1 && codes[0].starts_with(code) && codes[0].contains(text), "{codes:#?}");
    };
    said("mass 24.7g", "mass 30g", "J018", "mass 25.1g; centre 0mm 0mm 25.");
    said("centre 20.5mm", "centre 2.5mm", "J018", "link lever");
    said("at 0mm 0mm 51mm turn z 90deg; range", "at 0mm 0mm 53mm turn z 90deg; range", "J019", "Lever of link lever stands 2.0 mm from");
    said("at 0mm 0mm 51mm turn z 90deg; range", "at 0mm 0mm 51mm; range", "J019", "Lever of link lever stands");
    said("body Lever; ", "", "J019", "Whole has 1 Lever that no link has");
    said("body Foot; ", "body Fot; ", "E040", "Foot");
    said(
        "body Lever; mass 3.62g; centre 20.5mm 0mm 2.5mm; inertia 3.8e-8kgm2 1.07e-6kgm2 1.09e-6kgm2",
        "body Lever",
        "E022",
        "`nihilo solids` tells",
    );
    // A machine without solids is told how to say what it is made of.
    let plain = "machine Swing { link foot { box 20mm x 20mm x 50mm; material steel } }";
    let v = dir.run(plain, "solids");
    assert!(v["diagnostics"].as_array().unwrap().is_empty() && v["result"].is_null(), "{v:#}");
}

/// The film of a page shows the links as the solids that are made, each solid once, as large as OpenCASCADE finds them in the
/// STEP files. What is kept is not made again, and a page made without it is the same.
#[test]
fn a_film_shows_what_is_made() {
    let dir = Dir::new("film");
    let source = MACHINE.replace(
        "    joint swing",
        "    link second { body Lever; mass 3.62g; centre 20.5mm 0mm 2.5mm; inertia 3.8e-8kgm2 1.07e-6kgm2 1.09e-6kgm2 }\n    \
             link plain { box 5mm x 5mm x 5mm; material aluminium }\n    \
             joint turn from lever to second { hinge z; at 50mm 0mm 20mm; endless }\n    joint fixed from second to plain { fixed; at 0mm 0mm 20mm }\n    joint swing",
    );
    std::fs::write(dir.0.join("hw/main.nhl"), &source).unwrap();
    let view = |cache: &str| {
        let mut c = Command::new(env!("CARGO_BIN_EXE_nihilo"));
        let out = c.arg("view").env("NIHILO_CACHE", dir.0.join(cache)).current_dir(&dir.0).output().unwrap();
        let (said, wrong) = (String::from_utf8(out.stdout).unwrap(), String::from_utf8_lossy(&out.stderr).into_owned());
        let page = std::fs::read_to_string(dir.0.join("build/view.html")).unwrap_or_else(|e| panic!("{e} {said} {wrong}"));
        (page, said)
    };
    let kept = |cache: &str| {
        let mut all = Vec::new();
        let mut open = vec![dir.0.join(cache).join("skins")];
        while let Some(at) = open.pop() {
            for e in std::fs::read_dir(at).unwrap().map(|e| e.unwrap()) {
                let what = e.metadata().unwrap();
                if what.is_dir() { open.push(e.path()) } else { all.push(e.path()) }
            }
        }
        all.sort();
        all
    };
    let (page, said) = view("one");
    assert!(said.contains("plain as the box or cylinder of its source"), "{said}");
    let first = kept("one");
    assert_eq!(first.len(), 3, "{first:?}");
    assert!(view("one").0 == page && kept("one") == first);
    assert!(view("two").0 == page, "the same source gives another page");
    let read_data = |page: &str| -> Value {
        let data = page.split_once("id=\"data\"").unwrap().1.split_once('>').unwrap().1.split_once("</script>").unwrap().0;
        serde_json::from_str(data).unwrap()
    };
    let data = read_data(&page);
    let shapes = data["scene"]["shapes"].as_array().unwrap();
    assert_eq!(shapes.len(), 3, "a post, a washer and two levers");
    // Whoever puts one shape into the place of the others gets it back: nothing is made that is there.
    for other in &first[1..] {
        std::fs::copy(&first[0], other).unwrap();
    }
    let put = read_data(&view("one").0);
    assert!(put["scene"]["shapes"].as_array().unwrap().iter().all(|s| *s == put["scene"]["shapes"][0]), "what is kept was made again");
    let links = data["scene"]["links"].as_array().unwrap();
    let link = |name: &str| links.iter().find(|l| l["name"] == name).unwrap();
    assert_eq!(link("lever")["skins"], link("second")["skins"]);
    assert_eq!((link("plain")["skins"].as_array().unwrap().len(), link("plain")["solids"].as_array().unwrap().len()), (0, 1));
    // The film of one scenario, a page of its own, in which the washer covers the post.
    let source = source.replace("50mm glued }", "50mm glued; skin Washer }");
    std::fs::write(dir.0.join("hw/main.nhl"), format!("{source}\nscenario falls for 100ms {{ at 0ms block swing }}\n")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).args(["--json", "sim", "--frames"]).current_dir(&dir.0).output().unwrap();
    let said: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(said["result"]["runs"][0]["film"], "build/sim/falls/film.html", "{said:#}");
    let film = std::fs::read_to_string(dir.0.join("build/sim/falls/film.html")).unwrap();
    assert!(film.contains(&serde_json::to_string(&data["scene"]["shapes"][0]["corners"]).unwrap()), "the film has no shapes");
    let worn = |film: &Value| film["scene"]["links"][0]["skins"].as_array().unwrap().iter().map(|s| s["cover"] == true).collect::<Vec<_>>();
    assert_eq!((worn(&data), worn(&read_data(&film))), (vec![false, false], vec![false, true]));

    dir.run(&source, "solids");
    for (name, nth, file) in [("foot", 0, "Post"), ("foot", 1, "Washer"), ("lever", 0, "Lever")] {
        let corners = shapes[link(name)["skins"][nth]["shape"].as_u64().unwrap() as usize]["corners"].as_array().unwrap();
        let (mut at, mut ends) = ([0i64; 3], [i64::MAX, i64::MAX, i64::MAX, i64::MIN, i64::MIN, i64::MIN]);
        for (i, d) in corners.iter().enumerate() {
            let a = i % 3;
            at[a] += d.as_i64().unwrap();
            (ends[a], ends[a + 3]) = (ends[a].min(at[a]), ends[a + 3].max(at[a]));
        }
        let step = dir.0.join(format!("build/solids/{file}.step"));
        if let Some(r) = step.exists().then(|| read(&step)).flatten() {
            for (i, seen) in ends.iter().enumerate() {
                assert!((r["box"][i].as_f64().unwrap() - *seen as f64 * 0.01).abs() < 0.21, "{file} {ends:?} {r}");
            }
        }
    }
}
