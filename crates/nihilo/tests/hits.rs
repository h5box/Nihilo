//! Links that hit each other while a machine moves, against angles that anybody can work out and against MuJoCo.

use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = Dir(std::env::temp_dir().join(format!("nihilo-hits-{name}-{}", std::process::id())));
        std::fs::create_dir_all(dir.0.join("hw")).unwrap();
        std::fs::write(dir.0.join("nihilo.toml"), "[machine]\nname = \"reach\"\n").unwrap();
        dir
    }
    fn run(&self, source: &str, command: &str) -> Value {
        std::fs::write(self.0.join("hw/main.nhl"), source).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).args(["--json", command]).current_dir(&self.0).output().unwrap();
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
    }
}

/// A forearm of 100 x 10 x 10 mm falls from level at an elbow `high` mm above a table, on an upper arm that is held.
fn arm(high: f64, solids: bool) -> String {
    let (own, forearm) = match solids {
        false => ("", "box 10mm x 10mm x 100mm turn y 90deg; material aluminium".to_string()),
        true => (
            "solid Bar { material \"6061\"; made milled; box bar 10mm x 10mm x 100mm }\n\
             assembly Lying { put Bar turn y 90deg }\nassembly Fore { put Lying at 0mm 0mm 0mm }\n",
            "body Fore; mass 27g; centre 50mm 0mm 0mm; inertia 4.5e-7kgm2 2.27e-5kgm2 2.27e-5kgm2".to_string(),
        ),
    };
    format!(
        "{own}machine Reach {{
    link table {{ box 350mm x 100mm x 20mm at 125mm 0mm -20mm; material aluminium }}
    link upper {{ box 60mm x 10mm x 10mm at 30mm 15mm -5mm; material aluminium }}
    link fore {{ {forearm} }}
    joint shoulder from table to upper {{ hinge y; at 0mm 0mm {high}mm; range -90deg..90deg }}
    joint elbow from upper to fore {{ hinge y; at 60mm 0mm 0mm; range -170deg..170deg; damping 0.0002Nms/rad }}
}}
scenario falls for 400ms {{
    at 0ms block shoulder
    expect rest by 100s
}}
"
    )
    .replace("    expect rest by 100s\n", "")
}

fn found(v: &Value) -> Vec<&Value> {
    coded(v, "J026")
}

fn coded<'a>(v: &'a Value, code: &str) -> Vec<&'a Value> {
    v["diagnostics"].as_array().unwrap().iter().filter(|d| d["code"] == code).collect()
}

/// What a page plays, as the film that its engine takes it for.
fn film_of(page: &str) -> nihilo_motion::film::Film {
    let data = page.split_once("id=\"data\">").unwrap().1.split_once("</script>").unwrap().0;
    let mut data: Value = serde_json::from_str(data).unwrap();
    let mut film = data["played"]["runs"][0]["film"].take();
    let links = data["scene"]["links"].take();
    let at = |name: &Value| links.as_array().unwrap().iter().position(|l| l["name"] == *name).unwrap();
    film["tracks"].as_array_mut().unwrap().iter_mut().for_each(|t| t["link"] = at(&t["link"]).into());
    let seconds = data["played"]["runs"][0]["seconds"].as_f64().unwrap();
    film["pictures"] = ((seconds / film["every"].as_f64().unwrap()).round() as u64 + 1).into();
    (film["links"], film["around"], film["curves"]) = (links, Value::Array(Vec::new()), Value::Array(Vec::new()));
    serde_json::from_value(film).unwrap()
}

/// The lower corner of the tip is on the table when `high = 100 sin q + 5 cos q`.
#[test]
fn a_forearm_hits_the_table() {
    for solids in [false, true] {
        let dir = Dir::new(if solids { "solid" } else { "box" });
        let v = dir.run(&arm(60.0, solids), "sim");
        let all = found(&v);
        assert_eq!(all.len(), 1, "{v:#}");
        let (d, data) = (all[0], &all[0]["data"]);
        assert_eq!((d["severity"].as_str(), v["ok"].as_bool()), (Some("error"), Some(false)), "{d:#}");
        let q = data["joints"]["elbow"].as_f64().unwrap();
        // It counts from 0.1 mm on, and a tenth of a millimetre at the tip is 0.001 rad.
        let want = (60.1_f64 / (100.0_f64.powi(2) + 25.0).sqrt()).asin() - (5.0_f64 / 100.0).atan();
        assert!((q - want).abs() < 2e-4, "{q} {want} {d:#}");
        assert_eq!(data["links"], serde_json::json!(["table", "fore"]));
        assert!(data["deep_mm"].as_f64().unwrap() > 5.0, "{d:#}");
        // The same bytes again.
        assert_eq!(found(&dir.run(&arm(60.0, solids), "sim"))[0], d);
    }
}

/// The farthest corner is 100.12 mm from the elbow: at 101.12 mm it swings through a millimetre above the table.
#[test]
fn a_millimetre_is_enough() {
    let dir = Dir::new("near");
    let v = dir.run(&arm(101.125, true), "sim");
    assert!(found(&v).is_empty() && v["ok"] == true, "{v:#}");
    // It did come by.
    let table = std::fs::read_to_string(dir.0.join("build/sim/falls/motion.csv")).unwrap();
    let column = table.lines().next().unwrap().split(',').position(|c| c == "elbow.angle").unwrap();
    let most = table.lines().skip(1).map(|l| l.split(',').nth(column).unwrap().parse::<f64>().unwrap()).fold(0.0, f64::max);
    assert!(most > 1.6, "{most}");
    assert_eq!(found(&dir.run(&arm(100.0, true), "sim")).len(), 1);
}

/// Nobody plays a scenario, and yet no angle beyond these can be reached: the lower corner of a bar of `long` mm is on the table
/// when `60 = long sin q + 5 cos q`.
#[test]
fn a_range_that_no_joint_reaches() {
    let lies = |long: f64| (60.1_f64 / long.hypot(5.0)).asin() - (5.0 / long).atan();
    for solids in [false, true] {
        let dir = Dir::new(if solids { "ranges-solid" } else { "ranges-box" });
        let v = dir.run(&arm(60.0, solids), "check");
        let all: Vec<&Value> = coded(&v, "J028").into_iter().filter(|d| d["severity"] == "error").collect();
        assert_eq!(all.len(), 2, "{v:#}");
        for (d, joint, long) in [(all[0], "shoulder", 160.0), (all[1], "elbow", 100.0)] {
            assert_eq!(d["data"]["joint"], joint);
            let end = &d["data"]["ends"][0];
            assert!((end["from"].as_f64().unwrap() - lies(long)).abs() < 2e-4, "{joint} {} {d:#}", lies(long));
            assert!(end["end"].as_f64().unwrap() > 1.5 && d["data"]["ends"].as_array().unwrap().len() == 1, "{d:#}");
            let most = lies(long).to_degrees().floor();
            assert!(d["help"].as_str().unwrap().contains(&format!("..{most}deg` is free")), "{d:#}");
        }
        assert_eq!(coded(&dir.run(&arm(60.0, solids), "check"), "J028"), coded(&v, "J028"), "what is kept says the same");
        // With what the help says the errors are gone, and that both joints together reach the table is a note.
        let limit = |long: f64| lies(long).to_degrees().floor();
        let source = arm(60.0, solids)
            .replace("range -90deg..90deg", &format!("range -90deg..{}deg", limit(160.0)))
            .replace("range -170deg..170deg", &format!("range -170deg..{}deg", limit(100.0)));
        let v = dir.run(&source, "check");
        let left = coded(&v, "J028");
        assert!(left.len() == 1 && left[0]["severity"] == "note", "{left:#?}");
        assert!(left[0]["message"].as_str().unwrap().contains(&format!("shoulder {}deg and elbow {}deg", limit(160.0), limit(100.0))));
        let pairs = left[0]["data"]["pairs"].as_array().unwrap();
        assert_eq!(pairs.len(), 1, "{left:#?}");
        assert_eq!((&pairs[0]["joints"][0]["joint"], &pairs[0]["joints"][1]["joint"]), (&"shoulder".into(), &"elbow".into()));
        let at = pairs[0]["joints"][1]["at"].as_f64().unwrap();
        assert!((at.to_degrees() - limit(100.0)).abs() < 1e-9 && pairs[0]["deep_mm"].as_f64().unwrap() > 0.0, "{pairs:#?}");
    }
}

/// A box as other programs write it, as text, `size` in whatever unit.
fn stl([low, high]: [[f64; 3]; 2]) -> String {
    let at = |i: usize| [0, 1, 2].map(|k| if i >> k & 1 == 1 { high[k] } else { low[k] });
    let mut out = String::from("solid box\n");
    for [a, b, c, d] in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] {
        for t in [[a, b, c], [a, c, d]] {
            let line = |i: usize| at(i).map(|v| v.to_string()).join(" ");
            out += &format!("facet normal 0 0 0\nouter loop\n{}endloop\nendfacet\n", t.map(|i| format!("vertex {}\n", line(i))).concat());
        }
    }
    out + "endsolid box\n"
}

/// The forearm as a file from somewhere else, in centimetres: heavy as the same one drawn here, it hits the table at the same angle,
/// goes out as it came in or in millimetres, and is seen in the film.
#[test]
fn a_shape_from_a_file_is_a_solid_like_others() {
    let drawn = arm(60.0, true);
    let of = |unit: &str| {
        drawn.replace(
            "material \"6061\"; made milled; box bar 10mm x 10mm x 100mm",
            &format!("file \"skins/bar.stl\" in {unit}; material \"6061\"; made milled"),
        )
    };
    let dir = Dir::new("file");
    std::fs::create_dir_all(dir.0.join("skins")).unwrap();
    let write = |scale: f64| {
        let text = stl([[-5.0, -5.0, 0.0], [5.0, 5.0, 100.0]].map(|p| p.map(|v| v * scale)));
        std::fs::write(dir.0.join("skins/bar.stl"), &text).unwrap();
        text
    };
    write(0.1);
    let v = dir.run(&of("cm"), "check");
    assert!(coded(&v, "J018").is_empty() && coded(&v, "M016").is_empty(), "{v:#}");
    let all: Vec<&Value> = coded(&v, "J028").into_iter().filter(|d| d["severity"] == "error").collect();
    let own = Dir::new("file-drawn").run(&drawn, "check");
    let want: Vec<&Value> = coded(&own, "J028").into_iter().filter(|d| d["severity"] == "error").collect();
    assert_eq!(all.len(), 2);
    for (a, b) in all.iter().zip(want) {
        let from = |d: &Value| d["data"]["ends"][0]["from"].as_f64().unwrap();
        assert!((from(a) - from(b)).abs() < 1e-5, "{a:#} {b:#}");
    }
    dir.run(&of("cm"), "solids");
    let made = |name: &str| std::fs::read(dir.0.join("build/solids").join(name));
    assert_eq!(made("Bar.stl").unwrap().len(), 84 + 12 * 50, "in millimetres, for the printer");
    assert!(made("Bar.step").is_err() && made("machine.step").is_err() && made("machine.md").is_ok());
    let text = write(1.0);
    let v = dir.run(&of("mm"), "solids");
    assert_eq!(made("Bar.stl").unwrap(), text.as_bytes(), "as it came");
    assert_eq!(v["result"]["solids"][0]["volume_mm3"], 10000.0, "{v:#}");
    let v = dir.run(&of("mm"), "sim");
    assert_eq!(found(&v).len(), 1, "{v:#}");
    let shown = Command::new(env!("CARGO_BIN_EXE_nihilo")).args(["sim", "--frames"]).current_dir(&dir.0).output().unwrap();
    let shown = String::from_utf8_lossy(&shown.stdout).into_owned();
    assert!(
        dir.0.join("build/sim/falls/film.html").exists() && shown.contains("links as their solids") && !shown.contains("fore as the box"),
        "{shown}"
    );

    // What nobody can mean.
    let told = |source: &str, code: &str, words: &str| {
        let v = dir.run(source, "check");
        let d = coded(&v, code);
        assert!(d.len() == 1 && d[0]["message"].as_str().unwrap().contains(words) && d[0]["help"].is_string(), "{v:#}");
    };
    told(&of("mm").replace(" in mm;", ";"), "E021", "does not know in what it is measured");
    told(&of("miles"), "E021", "miles");
    told(&of("mm").replace("made milled }", "made milled; hole eye 3mm in bar.top through }"), "E020", "taken as it is");
    told(&of("mm").replace("bar.stl", "none.stl"), "T001", "none.stl");
    std::fs::write(dir.0.join("skins/bar.stl"), &text[..text.len() / 2]).unwrap();
    told(&of("mm"), "M016", "skins/bar.stl");
}

/// A bar that stands 5 mm deep in a block and turns around an axis in the upper face of the block, both from files. At rest they share
/// what is within 5 sqrt 2 mm of the axis. The side of the bar, 5 mm from the axis, dips into the block at `5 / cos q` from it.
#[test]
fn shapes_from_files_may_lie_in_each_other_around_their_joint() {
    let dir = Dir::new("socket");
    std::fs::create_dir_all(dir.0.join("skins")).unwrap();
    for (name, ends) in [
        ("block", [[-30.0, -30.0, -20.0], [30.0, 30.0, 0.0]]),
        ("bar", [[-5.0, -5.0, -5.0], [5.0, 5.0, 60.0]]),
        ("ring", [[-20.0, -8.0, 40.0], [20.0, 8.0, 50.0]]),
    ] {
        std::fs::write(dir.0.join(format!("skins/{name}.stl")), stl(ends)).unwrap();
    }
    let source = |third: &str| {
        let solid = |n: &str| format!("solid {n} {{ file \"skins/{n}.stl\" in mm; material \"PLA\" }}\n");
        let link =
            |n: &str| format!("    link {n}_link {{ body {n}; mass 10g; centre 0mm 0mm 0mm; inertia 1e-6kgm2 1e-6kgm2 1e-6kgm2 }}\n");
        format!(
            "{}machine Ball {{\n{}    joint hip from block_link to bar_link {{ hinge y; at 0mm 0mm 0mm; range -30deg..80deg }}\n{third}}}\n",
            ["block", "bar", "ring"].map(solid).concat(),
            ["block", "bar", "ring"].map(link).concat()
        )
    };
    let with =
        |low: f64| source(&format!("    joint top from bar_link to ring_link {{ hinge z; at 0mm 0mm {low}mm; range -10deg..10deg }}\n"));
    let v = dir.run(&with(10.0), "check");
    let hits: Vec<&Value> = coded(&v, "J028").into_iter().filter(|d| d["severity"] == "error").collect();
    assert_eq!(hits.len(), 1, "{v:#}");
    let ends = hits[0]["data"]["ends"].as_array().unwrap();
    let want = (5.0 / (50.0_f64.sqrt() + 1.0)).acos();
    assert!(ends.len() == 1 && (ends[0]["from"].as_f64().unwrap() - want).abs() < 2e-4, "{want} {hits:#?}");
    // The bar in the block is a warning, and so is the ring that goes on the bar.
    let rest = coded(&v, "J040");
    assert!(rest.len() == 2 && rest.iter().all(|d| d["severity"] == "warning"), "{rest:#?}");
    assert!(rest[0]["message"].as_str().unwrap().contains("up to 5.0 mm"), "{rest:#?}");
    // The ring in the block, with the bar between: no joint excuses that.
    let v = dir.run(&with(-45.0), "check");
    let rest: Vec<&Value> = coded(&v, "J040").into_iter().filter(|d| d["severity"] == "error").collect();
    assert_eq!(rest.len(), 1, "{v:#}");
    assert!(rest[0]["message"].as_str().unwrap().contains("block of block_link and ring of ring_link"), "{rest:#?}");
}

/// Who writes down what J018 says is done with it, also where a gram is much.
#[test]
fn the_mass_of_a_light_body_is_told_well_enough() {
    let of = |numbers: &str| {
        format!(
            "solid Pin {{ material \"PLA\"; box pin 10mm x 10mm x 12mm }}\nmachine Light {{\n    link base {{ box 10mm x 10mm x 10mm at 0mm 0mm -90mm; material PLA }}\n    \
             link pin {{ body Pin; {numbers} }}\n    joint turn from base to pin {{ hinge z; range -10deg..10deg }}\n}}\n"
        )
    };
    let dir = Dir::new("light");
    let v = dir.run(&of("mass 9g; centre 0mm 0mm 0mm; inertia 1e-6kgm2 1e-6kgm2 1e-6kgm2"), "check");
    let help = coded(&v, "J018")[0]["help"].as_str().unwrap();
    let v = dir.run(&of(help.trim_start_matches("write `").trim_end_matches('`')), "check");
    assert!(coded(&v, "J018").is_empty(), "{v:#}");
}

/// Both links on one joint: a lever of 40 x 10 mm turns against a post beside its shaft, 20 mm from it.
#[test]
fn a_joint_turns_against_its_own_carrier() {
    let source = "machine Reach {
    link base { box 60mm x 60mm x 5mm at 0mm 0mm -10mm; box 4mm x 4mm x 30mm at 0mm 22mm -5mm; cylinder 6mm x 20mm at 0mm 0mm -5mm; material aluminium }
    link lever { box 40mm x 10mm x 5mm at 15mm 0mm 0mm; material aluminium }
    joint turn from base to lever { hinge z; at 0mm 0mm 0mm; range RANGE }
}
";
    let dir = Dir::new("carrier");
    let v = dir.run(&source.replace("RANGE", "-80deg..80deg"), "check");
    let all = coded(&v, "J028");
    assert_eq!(all.len(), 1, "{v:#}");
    // The long side is 5 mm from the axis, and the corner at 2, 20 is a tenth of a millimetre behind it.
    let ends = all[0]["data"]["ends"].as_array().unwrap();
    assert_eq!(ends.len(), 1, "{ends:#?}");
    let reached = ends[0]["from"].as_f64().unwrap();
    let want = (20.0_f64).atan2(2.0) - (4.9_f64 / 2.0_f64.hypot(20.0)).asin();
    assert!((reached - want).abs() < 2e-4, "{reached} {want} {all:#?}");
    let free = dir.run(&source.replace("RANGE", "-80deg..60deg"), "check");
    assert!(coded(&free, "J028").is_empty());
    // The shaft begins where the lever does, and nobody compares them: that is said to a person.
    let told = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&dir.0).arg("check").output().unwrap();
    let told = String::from_utf8(told.stdout).unwrap();
    assert!(told.contains("not looked at: what a joint can reach with cylinder 3 of base and lever"), "{told}");
}

/// Four links with boxes and cylinders fall over each other and through the table: MuJoCo, given the same way of the joints,
/// says at the same moments which of them stand in each other.
#[test]
fn mujoco_sees_the_same() {
    let source = "machine Reach {
    link table { box 400mm x 400mm x 20mm at 0mm 0mm -20mm; cylinder 40mm x 60mm at 90mm 60mm 0mm; material aluminium }
    link post { cylinder 30mm x 120mm; material aluminium }
    link upper { box 16mm x 16mm x 150mm; material aluminium }
    link fore { cylinder 14mm x 130mm; box 40mm x 12mm x 20mm at 0mm 0mm 120mm; material aluminium }
    joint turn from table to post { hinge z; at 0mm 0mm 1mm; range -170deg..170deg; damping 0.002Nms/rad }
    joint shoulder from post to upper { hinge y; at 0mm 25mm 110mm; range -170deg..170deg; damping 0.02Nms/rad }
    joint elbow from upper to fore { hinge x; at 0mm 0mm 145mm; range -170deg..170deg; damping 0.002Nms/rad }
}
scenario tumbles for 1500ms {
    pose shoulder 40deg; pose elbow 50deg
    at 0ms load turn 0.02Nm
}
";
    let dir = Dir::new("mujoco");
    let v = dir.run(source, "sim");
    assert!(found(&v).len() > 1, "{v:#}");
    assert_eq!(dir.run(source, "motion")["ok"], true);
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/hits_referee.py");
    let files = ["build/motion/reach.xml", "build/sim/tumbles/motion.csv"].map(|f| dir.0.join(f));
    let out = Command::new(python).arg("-B").arg(script).args(files).output();
    let text = out.map(|o| format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))).unwrap_or_default();
    if text.is_empty() || text.trim() == "missing" {
        eprintln!("skipped: MuJoCo is not installed");
        return;
    }
    let theirs: std::collections::BTreeMap<String, [f64; 2]> = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
    let ours = found(&v);
    println!("{theirs:?}");
    let named: std::collections::BTreeSet<String> =
        ours.iter().map(|d| format!("{} {}", d["data"]["links"][0].as_str().unwrap(), d["data"]["links"][1].as_str().unwrap())).collect();
    assert_eq!(named.iter().collect::<Vec<_>>(), theirs.keys().collect::<Vec<_>>(), "{ours:#?}");
    for d in ours {
        let data = &d["data"];
        println!("{} {}", d["message"], data["at"]);
        let key = format!("{} {}", data["links"][0].as_str().unwrap(), data["links"][1].as_str().unwrap());
        // A row of the table each half millisecond, and round solids that are not quite the same.
        assert!((data["at"].as_f64().unwrap() - theirs[&key][0]).abs() < 2e-3, "{key} {theirs:?} {d:#}");
    }
}

/// A way from a file. The elbow turns by 1 rad each second while the base goes along x, rises and turns: the forearm is on the table at the same
/// angle as when it falls, and the film has the base where the file has it.
#[test]
fn a_way_from_elsewhere() {
    let dir = Dir::new("play");
    std::fs::write(dir.0.join("hw/main.nhl"), arm(60.0, true)).unwrap();
    let play = |table: &str| -> Value {
        std::fs::write(dir.0.join("way.csv"), table).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_nihilo"))
            .args(["--json", "motion", "--play", "way.csv"])
            .current_dir(&dir.0)
            .output()
            .unwrap();
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
    };
    let head = "time,base.x,base.y,base.z,base.qw,base.qx,base.qy,base.qz,elbow.angle\n";
    let mut table = String::from(head);
    for i in 0..=100 {
        let t = f64::from(i) * 0.01;
        let half = 0.5 * t;
        table += &format!("{:.3},{:.4},0,{:.4},{:.9},0,0,{:.9},{:.4}\n", 2.0 + t, 0.3 * t, 0.1 + 0.2 * t, half.cos(), half.sin(), t);
    }
    let v = play(&table);
    let all = found(&v).into_iter().filter(|d| d["severity"] == "error").collect::<Vec<_>>();
    assert_eq!(all.len(), 1, "{v:#}");
    let want = (60.1_f64 / 100.0_f64.hypot(5.0)).asin() - (5.0_f64 / 100.0).atan();
    assert!((all[0]["data"]["at"].as_f64().unwrap() - 2.0 - want).abs() < 2e-4, "{want} {:#}", all[0]);
    assert!(coded(&v, "J041").is_empty(), "{v:#}");

    // As the page works it out: half a second in, the base has turned by half a radian and gone on by 0.15 and 0.1 m.
    let page = std::fs::read_to_string(dir.0.join("build/motion/film.html")).unwrap();
    let film = film_of(&page);
    assert_eq!(film.pictures, 101);
    let poses = film.poses(0.5);
    let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3);
    assert!(near(poses[0].at, [0.15, 0.0, 0.2]), "{:?}", poses[0]);
    assert!((poses[0].turn.0[3] - 0.25_f64.sin()).abs() < 1e-3, "{:?}", poses[0]);
    // The elbow, 60 mm before the shoulder and 60 mm above the base.
    assert!(near(poses[2].at, [0.15 + 0.06 * 0.5_f64.cos(), 0.06 * 0.5_f64.sin(), 0.26]), "{:?}", poses[2]);
    assert!(film.links.iter().any(|l| !l.skins.is_empty()));

    let refused = |table: String, words: &str| {
        let v = play(&table);
        let d = coded(&v, "J041");
        assert!(d.len() == 1 && d[0]["message"].as_str().unwrap().contains(words) && d[0]["help"].is_string(), "{words}: {v:#}");
        assert_eq!(v["ok"], false, "{v:#}");
    };
    refused(table.replace("elbow.angle", "elbo.angle"), "nothing for the column `elbo.angle`");
    refused(table.replace("time,", "seconds,"), "nothing for the column `seconds`");
    refused(table.replace("2.500,", "2.300,"), "the time does not go on in line 52");
    refused(table.replace("2.500,", "2.500,,"), "line 52 does not have 9 numbers");
    refused(head.into(), "there is no moment in it");
    refused(format!("{head}0,0,0,0,2,0,0,0,0\n"), "the turn of the base in line 2 has the length 2.000");
    refused("time,base.x,elbow.angle\n0,0,0\n".into(), "only some of the seven columns");
    refused("time,elbow.angle\n0,0\n0.5,3.1\n1,0\n".into(), "elbow is at 177.6deg at 0.500 s");
}
