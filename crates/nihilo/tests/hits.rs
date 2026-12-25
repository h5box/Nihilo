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
    v["diagnostics"].as_array().unwrap().iter().filter(|d| d["code"] == "J026").collect()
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
