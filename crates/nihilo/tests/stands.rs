//! Machines that nothing holds: what stands, slides and tips on the ground, against sums that anybody can do.

use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn run(name: &str, source: &str, args: &[&str]) -> (Value, Dir) {
    let dir = Dir(std::env::temp_dir().join(format!("nihilo-stands-{name}-{}", std::process::id())));
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    std::fs::write(dir.0.join("nihilo.toml"), "[machine]\nname = \"crate\"\n").unwrap();
    std::fs::write(dir.0.join("hw/main.nhl"), source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).arg("--json").args(args).current_dir(&dir.0).output().unwrap();
    let v = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    (v, dir)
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

/// 1 kg, 100 x 100 x 100 mm, its middle at 0, on four balls whose lowest points are its corners.
fn crate_of(friction: f64, scenarios: &str) -> String {
    let pads: String = [(-49, -49), (-49, 49), (49, -49), (49, 49)].map(|(x, y)| format!("pad 1mm at {x}mm {y}mm -49mm; ")).concat();
    format!(
        "machine Crate {{
    loose at 0mm 0mm 52mm
    ground friction {friction} stiffness 20kN/m
    link body {{ box 100mm x 100mm x 100mm at 0mm 0mm -50mm; mass 1kg; {pads}}}
}}
{scenarios}"
    )
}

/// Falls by 2 mm. Then each pad carries 1 kg x 9.81 m/s2 / 4 and gives way by 0.123 mm. 3 N along the ground are less than the
/// friction. 8 N are 3.095 N more: 0.139 m in 0.3 s, and from 0.93 m/s the friction needs 0.088 m to stop it.
#[test]
fn what_stands_stands_and_what_is_pushed_slides() {
    let (v, dir) = run(
        "slides",
        &crate_of(
            0.5,
            "scenario falls for 700ms {
    at 400ms push body 3N 0N 0N for 200ms
    expect height body 49.87mm..49.885mm from 350ms to 400ms
    expect ahead body -0.1mm..0.1mm
    expect tilt body ..0.1deg
}
scenario slides for 1300ms {
    at 400ms push body 8N 0N 0N for 300ms
    expect ahead body 222mm..232mm from 1s
    expect ahead body 100mm..120mm by 700ms
    expect aside body -1mm..1mm
    expect tilt body ..2deg
}
",
        ),
        &["sim", "--frames"],
    );
    assert_eq!(v["ok"], true, "{v:#}");

    // The film and the table have it where it is.
    let page = std::fs::read_to_string(dir.0.join("build/sim/slides/film.html")).unwrap();
    let film = film_of(&page);
    let end = film.poses(1.3)[0].at;
    assert!((0.222..0.232).contains(&end[0]) && (end[2] - 0.04988).abs() < 1e-4, "{end:?}");
    let table = std::fs::read_to_string(dir.0.join("build/sim/slides/motion.csv")).unwrap();
    let last: Vec<f64> = table.lines().last().unwrap().split(',').map(|x| x.parse().unwrap()).collect();
    assert_eq!(table.lines().next().unwrap(), "time,base.x,base.y,base.z,base.qw,base.qx,base.qy,base.qz");
    assert!((last[1] - end[0]).abs() < 1e-3 && (last[4] - 1.0).abs() < 1e-3, "{last:?}");
}

/// Its weight of 9.81 N acts 49 mm beside the edge about which it tips, a push at its upper edge 100 mm above that: 4.8 N are borne.
/// With 5.5 N it goes over, and what lies on its side is 90 degrees from upright.
#[test]
fn a_push_high_up_tips_it() {
    let (v, _dir) = run(
        "tips",
        &crate_of(
            2.0,
            "scenario bears for 1s {
    at 300ms push body 4.6N 0N 0N at 0mm 0mm 50mm
    expect tilt body ..0.5deg
}
scenario tips for 2s {
    at 300ms push body 5.5N 0N 0N at 0mm 0mm 50mm for 1s
    expect tilt body 60deg.. by 2s
}
",
        ),
        &["sim"],
    );
    assert_eq!(v["ok"], true, "{v:#}");
}

#[test]
fn what_would_fall_for_ever_is_told() {
    let told = |source: &str, words: &str| {
        let (v, _dir) = run("told", source, &["check"]);
        let all = v["diagnostics"].as_array().unwrap();
        let found = all.iter().any(|d| d["severity"] == "error" && d["message"].as_str().unwrap().contains(words) && d["help"].is_string());
        assert!(found && v["ok"] == false, "{words}: {v:#}");
    };
    let whole = crate_of(0.5, "");
    told(&whole.replace("    ground friction 0.5 stiffness 20kN/m\n", ""), "falls for ever");
    told(&whole.replace("pad 1mm at", "cylinder 1mm x 1mm at"), "falls for ever");
    told(
        &whole.replace("    loose at 0mm 0mm 52mm\n", "").replace("    ground friction 0.5 stiffness 20kN/m\n", ""),
        "nothing to stand on",
    );
    told(&whole.replace("ground friction 0.5", "ground"), "how well does it hold");
    told(&(whole + "scenario x for 1s { expect height bod 1mm.. }\n"), "bod");
}
