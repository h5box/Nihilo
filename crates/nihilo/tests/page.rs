//! The one page of plan/view.md: the same face for a device, for a machine that moves and for one of which nobody knows how it moves.

mod cli;

use cli::{Dir, copied, copy, nihilo};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

/// An example with its page, and what the program said when it made it.
struct Made {
    at: PathBuf,
    said: Value,
}

/// The page of an example, made once for all tests of this program: they only look at it.
fn made(name: &'static str) -> &'static Made {
    static ALL: Mutex<BTreeMap<&str, &OnceLock<Made>>> = Mutex::new(BTreeMap::new());
    let one = *ALL.lock().unwrap_or_else(|e| e.into_inner()).entry(name).or_insert_with(|| Box::leak(Box::default()));
    one.get_or_init(|| {
        let at = PLACE.join(name);
        copy_beside(&at, name);
        let at = at.join(name);
        let said = nihilo(&at, &page_of(&at));
        assert!(said["ok"] == true, "{name}: {said:#}");
        Made { at, said }
    })
}

/// Nothing runs after the last test, so whoever begins takes away what others left a day ago.
static PLACE: LazyLock<PathBuf> = LazyLock::new(|| {
    let all = Path::new(env!("CARGO_TARGET_TMPDIR")).join("pages");
    std::fs::create_dir_all(&all).unwrap();
    for old in std::fs::read_dir(&all).unwrap().flatten() {
        let age = old.metadata().and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
        if age.is_some_and(|a| a > Duration::from_secs(86_400)) {
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    let own = all.join(std::process::id().to_string());
    let _ = std::fs::remove_dir_all(&own);
    own
});

fn copy_beside(to: &Path, project: &str) {
    for p in [project, "joint24"] {
        copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(p), &to.join(p));
    }
}

fn page_of(at: &Path) -> Vec<&'static str> {
    let words: &[&str] = if at.join("words.zh.csv").exists() { &["--words", "words.zh.csv"] } else { &[] };
    [&["view", "--page"], words].concat()
}

fn looked(made: &Path) -> Option<Value> {
    seen_by("look.mjs", made)
}

/// What a script of tests/page finds on the page, and nothing wrong. None without a browser.
fn seen_by(script: &str, made: &Path) -> Option<Value> {
    seen_on(script, &made.join("build/page.html"))
}

fn seen_on(script: &str, page: &Path) -> Option<Value> {
    seen(script, &[page.as_os_str()])
}

fn seen(script: &str, args: &[&OsStr]) -> Option<Value> {
    let ask = "process.exit(require('fs').existsSync(require('playwright').chromium.executablePath()) ? 0 : 1)";
    if !Command::new("node").args(["-e", ask]).output().is_ok_and(|o| o.status.success()) {
        println!("node, Playwright or its Chromium is not installed: nobody has looked at the page");
        return None;
    }
    let script = format!("{}/tests/page/{script}", env!("CARGO_MANIFEST_DIR"));
    let out = {
        // One browser at a time: each paints with all processors where there is no graphics card, and several wait for each other's frames.
        static BROWSER: Mutex<()> = Mutex::new(());
        let _alone = BROWSER.lock().unwrap_or_else(|e| e.into_inner());
        let begin = Instant::now();
        let out = Command::new("node").arg(&script).args(args).output().unwrap();
        println!("{:.1} s: {script}", begin.elapsed().as_secs_f64());
        out
    };
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let told: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(told["problems"].as_array().unwrap().is_empty(), "{:#}", told["problems"]);
    Some(told)
}

#[test]
fn a_pulse_does_not_press_a_curve_flat() {
    seen_on("curves.mjs", Path::new("-"));
}

#[test]
fn one_face_for_everything() {
    let dir = Dir::new("page");
    for (name, tabs) in [
        ("sentinel", json!(["run", "plots", "explode", "parts", "board", "heat", "signals", "checks"])),
        ("skeleton", json!(["run", "plots", "explode", "parts"])),
        // It has no joints.toml: its joints can be put somewhere, and nothing runs.
        ("lever", json!(["run", "explode", "parts", "board", "heat", "checks"])),
        // Its boards have bare copper that is no body.
        ("blower", json!(["run", "explode", "parts", "board", "heat", "checks"])),
    ] {
        let Made { at, said } = made(name);
        assert!(!said["diagnostics"].to_string().contains("M020"), "{name}: {said:#}");
        let page = std::fs::read_to_string(at.join("build/page.html")).unwrap();
        assert!(page.len() < 10_000_000, "{name}: {} bytes", page.len());
        // The same source gives the same bytes, wherever it lies. What was compiled is known already.
        let there = copied(&dir, name);
        nihilo(&there, &page_of(&there));
        assert!(std::fs::read_to_string(there.join("build/page.html")).unwrap() == page, "{name}: another page");
        if let Some(told) = looked(at) {
            assert_eq!(told["tabs"], tabs, "{name}");
        }
    }
}

/// Who makes a page for the first time gets it before the board is laid out, and again before the small form has been held against the device
/// in full, and each time it says so. Who makes it again waits for neither.
#[test]
fn the_page_is_there_before_the_comparison() {
    let dir = Dir::new("page-early");
    let at = dir.0.join("lens");
    copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/page/lens"), &at);
    let data = || {
        let page = std::fs::read_to_string(at.join("build/page.html")).unwrap();
        let data = page.split("id=\"data\"").nth(1).and_then(|t| t.split_once('>')).and_then(|t| t.1.split_once("</script>")).unwrap().0;
        serde_json::from_str::<Value>(data).unwrap()
    };
    let routed = |page: &Value| page["scene"]["models"][0]["routed"].as_bool().unwrap();
    let mut run = Command::new(env!("CARGO_BIN_EXE_nihilo"));
    let mut run = run.current_dir(&at).args(["view", "--page"]).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().unwrap();
    let (mut before, mut best, mut compared) = (Vec::new(), Vec::new(), false);
    for line in BufReader::new(run.stderr.take().unwrap()).lines().map(Result::unwrap) {
        if line.contains("can be opened already") {
            before.push(data());
        }
        if line.contains("shows the best board so far") {
            assert_eq!(before.len(), 1, "only where there is none yet");
            best.push(data());
        }
        compared |= line.contains("holding the small form");
        assert!(!compared || before.len() == 2, "{line}");
        assert!(!line.contains("placing and routing") || before.len() == 1, "{line}");
    }
    assert!(run.wait().unwrap().success() && compared);
    let late = data();
    let stands = |page: &Value| (routed(page), page["scene"]["models"][0]["early"] == true);
    assert_eq!(before.iter().chain([&late]).map(stands).collect::<Vec<_>>(), [(false, false), (true, false), (true, false)]);
    assert!(!best.is_empty() && best.iter().all(|page| stands(page) == (true, true) && page["own"]["kind"] == "own"));
    assert!(before[0]["own"]["kind"] == "own", "it moves before there is a board");
    let (early, late) = (&before[1]["own"]["setup"], &late["own"]["setup"]);
    assert!(early["tried"].is_null() && early["stories"].as_array().unwrap().iter().all(|s| s["open"] == true), "{early:#}");
    assert!(late["tried"].is_array() && late["stories"][0]["open"] == false, "{late:#}");
    let again = Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&at).args(["view", "--page"]).output().unwrap();
    assert!(!String::from_utf8_lossy(&again.stderr).contains("build/page.html"));
}

/// The reasons why something was not judged are sentences of the stages, and the page says them in the language of the reader. If one is written anew the page has to know it.
#[test]
fn what_nobody_has_judged() {
    let src = |file: &str| std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(file)).unwrap();
    let (verdict, report, physics) = (src("src/verdict.rs"), src("src/report.rs"), src("../nihilo-physics/src/judge.rs"));
    let (stages, faults) = (src("src/stages.rs"), src("../nihilo-lab/src/faults/report.rs"));
    let groups = [
        "Contacts of plugs that are loose or soldered together",
        "Capacitors that are missing or not soldered, which others beside them hide",
        "Parts against surges that are missing, turned around or not soldered",
        "Mistakes that no instrument shows, for the board works with them",
        "Solder between two leads",
        "Leads that are not soldered",
        "Other parts that are missing or turned around",
    ];
    // Where it is written, a piece of it as it stands there, one such sentence, and what of it is the same in every language.
    let mut all = vec![
        (&verdict, "no scenario would notice what it does", "no scenario would notice what it does".to_string(), vec![]),
        (
            &verdict,
            "its package names no temperature that it bears",
            "its package names no temperature that it bears, so nobody has judged how warm it gets".into(),
            vec![],
        ),
        (
            &verdict,
            "what happens when one of its parts breaks: the source has no `safety`",
            "what happens when one of its parts breaks: the source has no `safety`, which says what has to hold then".into(),
            vec!["safety"],
        ),
        (
            &verdict,
            "how a finished board is tested: that was not worked out yet",
            "how a finished board is tested: that was not worked out yet".into(),
            vec![],
        ),
        (
            &verdict,
            "{path} carries the pulses of {}, of which these runs have only the mean",
            "catch carries the pulses of buck, of which these runs have only the mean: its current was counted in buck, and how hot it gets was not judged".into(),
            vec!["catch", "buck"],
        ),
        (
            &physics,
            "{net} is made for {made}, and {seen} is the most that any scenario brings (`{scenario}`)",
            "V5 is made for 3 A, and 1.2 A is the most that any scenario brings (`works`): P001, P002 and P003 have judged no more than that".into(),
            vec!["V5", "3 A", "1.2 A", "works"],
        ),
        (
            &physics,
            "{net} is made for {made}, and no scenario tells what flows in it",
            "V5 is made for 3 A, and no scenario tells what flows in it: P001, P002 and P003 have not judged it".into(),
            vec!["V5", "3 A"],
        ),
        (
            &physics,
            "{pin} feeds {net} with up to {amps} and touches no contact of the board",
            "bat.P1 feeds VBAT with up to 2 A and touches no contact of the board: where it comes in nobody can tell, so P002 and P003 have not judged VBAT".into(),
            vec!["bat.P1", "VBAT", "2 A"],
        ),
        (
            &physics,
            "{path} makes {} and gets {:.0} C inside. Its package names the air that it bears, {limit:.0} C, and what is around it gets {around:.0} C",
            "coil makes 1.5 W and gets 131 C inside. Its package names the air that it bears, 85 C, and what is around it gets 60 C: whether its inside bears its own heat was not judged".into(),
            vec!["coil", "1.5 W", "131", "85", "60"],
        ),
        (&stages, "off in {}: not played here", "pins come off in `a`, `b`: not played here".into(), vec!["a", "b"]),
        (&faults, "scenario `{s}`: it has several devices", "scenario `pair`: it has several devices".into(), vec!["pair"]),
    ];
    for group in groups {
        let said = format!("the test does not find: {group}: 3 possible mistakes. Look at U2, D2 and 4 more.");
        all.push((&report, group, said, vec!["3", "U2, D2"]));
    }
    for (file, piece, ..) in &all {
        assert!(file.contains(piece), "{piece:?} is said in other words now: page/panels/judged.js has to know them");
    }
    let sentences = json!(all.iter().map(|(_, _, why, names)| json!({ "why": why, "names": names })).collect::<Vec<_>>()).to_string();
    let page = made("lever").at.join("build/page.html");
    if let Some(told) = seen("judged.mjs", &[page.as_os_str(), sentences.as_ref()]) {
        println!("{told:#}");
    }
}

/// Who has opened the page before the board was finished need not open it again.
#[test]
fn a_draft_becomes_the_page() {
    let dir = Dir::new("page-renews");
    let at = dir.0.join("lens");
    copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/page/lens"), &at);
    if let Some(told) = seen("renews.mjs", &[at.as_os_str(), env!("CARGO_BIN_EXE_nihilo").as_ref()]) {
        println!("{told}");
    }
}

/// A step-up converter that is computed pulse by pulse is slow in its small form, too. Nobody waits for a comparison of it, and whoever plays
/// the page reads that there was none.
#[test]
fn a_slow_form_is_not_compared() {
    let dir = Dir::new("page-slow");
    let at = dir.0.join("valve-guard");
    copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/blocks/valve-guard"), &at);
    let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(&at).args(["view", "--page", "--json"]).output().unwrap();
    assert!(!String::from_utf8_lossy(&out.stderr).contains("holding the small form"));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    let said = v["diagnostics"].as_array().unwrap().iter().find(|d| d["code"] == "S054").expect("nobody says that it was not compared");
    assert!(v["ok"] == true && said["help"].as_str().unwrap().contains("`nihilo small`"), "{v:#}");
    let Some(told) = seen_by("warned.mjs", &at) else { return };
    let words = "The simplified circuit has not been validated against the full one.";
    assert_eq!((&told["first"][0], &told["later"][0]), (&json!(words), &json!(words)), "{told:#}");
}

/// No edge cuts through the shine of a lamp below a cover: a white disc in its hole shines as a whole, with a ring around it that is as bright on all
/// sides, from wherever one looks; through an open hole the lamp itself is seen. And nobody waits for a scenario of an hour.
#[test]
fn a_lamp_below_a_cover() {
    let dir = Dir::new("page-lens");
    let at = dir.0.join("lens");
    copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/page/lens"), &at);
    let v = nihilo(&at, &["view", "--page"]);
    let said = v["diagnostics"].as_array().unwrap().iter().find(|d| d["code"] == "S050").expect("nobody says that it was left out");
    assert!(v["ok"] == true && said["message"].as_str().unwrap().starts_with("`hour` (3640 s)"), "{v:#}");
    let page = std::fs::read_to_string(at.join("build/page.html")).unwrap();
    let data = page.split("id=\"data\"").nth(1).and_then(|t| t.split_once('>')).and_then(|t| t.1.split_once("</script>")).unwrap().0;
    let data: Value = serde_json::from_str(data).unwrap();
    let stories = data["own"]["setup"]["stories"].as_array().unwrap();
    let open: Vec<_> = stories.iter().map(|s| (s["name"].as_str().unwrap(), s["open"].as_bool().unwrap())).collect();
    assert_eq!(open, [("dark", false), ("hour", true)]);
    assert_eq!(data["report"][0]["unplayed"], json!(["hour"]));
    // Nobody can press or pull anything here, and the sheet for it says so.
    looked(&at);
    let Some(told) = seen_by("halo.mjs", &at) else { return };
    let seen = told["seen"].as_array().unwrap();
    assert_eq!(seen.len(), 2 * 4 * 12);
    for x in seen {
        let of = |name: &str| x[name].as_f64().unwrap();
        // From low down the walls of the open hole hide the lamp.
        if x["behind"] == true {
            assert!(of("ring") > 8.0 && of("disc") > 200.0 && of("uneven") < 5.0, "{x}");
        } else if of("tilt") > 1.0 {
            assert!(of("ring") > 0.7 && of("core") > 30.0, "{x}");
        } else {
            continue;
        }
        assert!(of("jump") < 1.5 + 0.15 * of("ring"), "{x}");
    }
}

/// Taken apart nothing has gone through the board: what lay above it is still above it, and what lay below it below, in the order in which it was put
/// together. Once lid first and with something glued into it, once as a closed device between two plates.
#[test]
fn nothing_goes_through_the_board() {
    let dir = Dir::new("page-case");
    let closed = "assembly Finished {\n    put Foot at 25mm 20mm -30mm\n    put Air glued\n    put Lens at 25mm 20mm 12mm glued\n}\n";
    for (name, pieces) in [("pieces", None), ("closed", Some(closed))] {
        let at = dir.0.join(name);
        copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/page/case"), &at);
        if let Some(pieces) = pieces {
            let file = at.join("hw/main.nhl");
            let text = std::fs::read_to_string(&file).unwrap();
            let (before, rest) = text.split_once("assembly Finished {").unwrap();
            let after = rest.split_once("\n}\n").unwrap().1;
            std::fs::write(&file, format!("{before}{pieces}{after}")).unwrap();
        }
        let v = nihilo(&at, &["view", "--page"]);
        assert!(v["ok"] == true, "{v:#}");
        let Some(told) = seen_by("pieces.mjs", &at) else { return };
        // By kind, the two solids in the order of the assembly: its lowest and its highest point.
        let of = |when: &str, kind: &str, i: usize| -> [f64; 2] {
            let body = told[when].as_array().unwrap().iter().filter(|b| b["kind"] == kind).nth(i).unwrap();
            [&body["low"][2], &body["high"][2]].map(|v| v.as_f64().unwrap())
        };
        let (lens, foot) = if pieces.is_none() { (0, 1) } else { (1, 0) };
        let mut order = [("lid", 0), ("solid", lens), ("board", 0), ("base", 0), ("screw", 0), ("solid", foot)];
        if pieces.is_some() {
            order.swap(0, 1);
        }
        for w in order.windows(2) {
            let [above, below] = [w[0], w[1]].map(|(kind, i)| of("apart", kind, i));
            assert!(above[0] > below[1] + 3.0, "{name}: {:?} at {above:?} is not above {:?} at {below:?}", w[0], w[1]);
        }
        // They are what the assembly has put there.
        assert!(of("whole", "solid", lens)[0] > 0.0 && of("whole", "solid", foot)[1] < -1.6, "{told:#}");
    }
}

/// The page of a machine has of each board what somebody has computed for that, and nothing of one that has changed since.
#[test]
fn a_machine_knows_what_its_boards_have_shown() {
    let dir = Dir::new("page-reports");
    let at = copied(&dir, "lever");
    let reports = || {
        let v = nihilo(&at, &["view", "--page"]);
        assert!(v["ok"] == true, "{v:#}");
        let page = std::fs::read_to_string(at.join("build/page.html")).unwrap();
        let data = page.split("id=\"data\"").nth(1).and_then(|t| t.split_once('>')).and_then(|t| t.1.split_once("</script>")).unwrap().0;
        serde_json::from_str::<Value>(data).unwrap()["report"].clone()
    };
    // What the source says alone is there at once. Nobody claims a run or a temperature, and what was not done is named.
    let only_said = |r: &Value, name: &str, laid: bool| {
        assert!(r["device"]["name"] == name && r["runs"] == json!([]) && r["heat"].is_null() && r["facts"]["promises"].is_null(), "{r:#}");
        let missing = r["verdict"]["missing"].as_array().unwrap();
        assert!(r["verdict"]["ready"] == false && ["runs", "physics"].iter().all(|m| missing.contains(&json!(m))), "{r:#}");
        assert_eq!(missing.contains(&json!("layout")), !laid, "{r:#}");
        assert!(r["facts"]["cost"]["each_usd"].as_f64().unwrap() > 0.0 && !r["parts"].as_array().unwrap().is_empty(), "{r:#}");
    };
    let before = reports();
    let first = before[0]["device"]["name"].as_str().unwrap();
    only_said(&before[0], first, false);
    only_said(&before[1], "lever-tip", false);
    assert!(nihilo(&at.join("tip"), &["view", "--page"])["ok"] == true);
    let after = reports();
    only_said(&after[0], first, false);
    assert!(after[1]["device"]["name"] == "lever-tip", "{after:#}");
    assert!(after[1]["runs"][0]["passed"] == true && after[1]["heat"]["board_c"].is_number(), "{after:#}");
    let source = at.join("tip/fw/main.c");
    let text = std::fs::read_to_string(&source).unwrap();
    std::fs::write(&source, text.replace("touched", "poked")).unwrap();
    // Another program runs on the same board.
    only_said(&reports()[1], "lever-tip", true);
}

/// Everything that a device can be asked or told is in the description, each once, and belongs to something of the tree.
#[test]
fn the_description_is_whole() {
    let what = &made("sentinel").said["result"]["what"];
    let things = what["things"].as_array().unwrap();
    let ids = |kinds: &[&str]| -> Vec<&str> {
        things.iter().filter(|x| kinds.contains(&x["kind"].as_str().unwrap())).map(|x| x["id"].as_str().unwrap()).collect()
    };
    let controls = ids(&["button", "plug", "switch", "slider"]);
    for id in ["env.temperature", "env.humidity", "host.connected", "sw.pressed"] {
        assert!(controls.contains(&id), "{id}: {controls:?}");
    }
    let curves = ids(&["curve"]);
    assert!(curves.starts_with(&["volts VBUS", "volts V3V3", "current host.mains"]), "{curves:?}");
    assert_eq!(ids(&["display", "lamp", "sound"]), ["dled", "oled", "buzzer.bz"]);
    let once = |mut all: Vec<&str>| {
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count, "something is there twice");
    };
    once(things.iter().map(|x| x["id"].as_str().unwrap()).collect());
    let damp = things.iter().find(|x| x["id"] == "env.humidity").unwrap();
    assert!(damp["share"] == true && damp.get("unit").is_none() && damp["range"][1] == 1.0, "{damp}");
    assert_eq!(things.iter().find(|x| x["id"] == "env.temperature").unwrap()["unit"], "degC");
    fn walk<'a>(nodes: &'a Value, all: &mut Vec<&'a str>) {
        for n in nodes.as_array().into_iter().flatten() {
            all.push(n["id"].as_str().unwrap());
            walk(&n["children"], all);
        }
    }
    let mut tree = Vec::new();
    walk(&what["tree"], &mut tree);
    once(tree.clone());
    for x in things.iter().filter(|x| !x["id"].as_str().unwrap().starts_with("volts ")) {
        assert!(tree.contains(&x["of"].as_str().unwrap()), "nobody has {x}");
    }
}

/// A link and its joint may have one name, and every curve of a joint says whose it is.
#[test]
fn a_machine_is_described_in_the_same_list() {
    let things = made("skeleton").said["result"]["what"]["things"].as_array().unwrap();
    let mut ids: Vec<&str> = things.iter().map(|x| x["id"].as_str().unwrap()).collect();
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count, "something is there twice");
    let joints: Vec<&Value> = things.iter().filter(|x| x["kind"] == "joint").collect();
    assert_eq!(joints.len(), 32);
    for j in joints {
        assert!(ids.contains(&j["of"].as_str().unwrap()) && j["unit"] == "rad" && j["max_torque"].as_f64().unwrap() > 0.0, "{j}");
        let curves = things.iter().filter(|x| x["kind"] == "curve" && x["of"] == j["id"]).count();
        assert_eq!(curves, 6, "{j}");
    }
}

/// Whoever turns the view and lets go sees the same light: the shadow on the ground stays as it was, and nothing gets brighter or darker.
#[test]
fn what_comes_to_rest_keeps_its_light() {
    for name in ["sentinel", "arm6", "skeleton"] {
        if let Some(told) = seen_by("light.mjs", &made(name).at) {
            println!("{name}: {told}");
        }
    }
}

/// The light goes from one side to the other on the way below a device and never jumps; a display that shows something else, or an arm that reaches
/// farther, changes no dot of what stands still.
#[test]
fn no_light_changes_by_itself() {
    for name in ["sentinel", "arm6", "skeleton"] {
        if let Some(told) = seen_by("calm.mjs", &made(name).at) {
            println!("{name}: {told}");
        }
    }
}

/// Around a cup on a table one saw each place from which the light was looked at, as an arc of its own.
#[test]
fn shadows_are_soft() {
    let dir = Dir::new("page-soft");
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    std::fs::write(dir.0.join("nihilo.toml"), "[machine]\nname = \"still\"\n").unwrap();
    let source = "machine Still {
    link stand { box 200mm x 200mm x 20mm; material PETG }
    link arm { box 20mm x 20mm x 200mm at 0mm 0mm 100mm; material aluminium }
    joint swing from stand to arm { hinge y; at -80mm 0mm 20mm; endless }
    scene {
        friction 0.6
        link table { box 400mm x 300mm x 20mm; at 300mm 0mm 120mm }
        link cup { cylinder 80mm x 110mm; at 250mm -40mm 140mm }
        link block { box 60mm x 60mm x 60mm; at 380mm 60mm 140mm turn z 30deg }
    }
}
";
    std::fs::write(dir.0.join("hw/main.nhl"), source).unwrap();
    let v = nihilo(&dir.0, &["view", "--page"]);
    assert!(v["ok"] == true, "{v:#}");
    if let Some(told) = seen_on("soft.mjs", &dir.0.join("build/page.html")) {
        println!("{told}");
    }
}

/// Something thin and high stood between the places from which a light was looked at, and threw a pale shadow on the ground for each of them.
#[test]
fn a_mast_throws_one_shadow() {
    let dir = Dir::new("page-mast");
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    std::fs::write(dir.0.join("nihilo.toml"), "[machine]\nname = \"mast\"\n").unwrap();
    let source = "machine Mast {
    link base { box 120mm x 120mm x 20mm; material PETG }
    link arm { box 20mm x 20mm x 60mm at 0mm 0mm 30mm; material aluminium }
    joint swing from base to arm { hinge y; at -40mm 0mm 20mm; endless }
    scene {
        friction 0.6
        link mast { box 15mm x 15mm x 500mm; at 300mm 0mm 0mm }
    }
}
";
    std::fs::write(dir.0.join("hw/main.nhl"), source).unwrap();
    let v = nihilo(&dir.0, &["view", "--page"]);
    assert!(v["ok"] == true, "{v:#}");
    if let Some(told) = seen_on("mast.mjs", &dir.0.join("build/page.html")) {
        println!("{told}");
    }
}

/// A cell in the closed handle of a fan shone through its side as a thin line.
#[test]
fn nothing_shines_through_a_closed_shell() {
    if let Some(told) = seen_by("closed.mjs", &made("lever").at) {
        assert_eq!(told["seen"]["SwiftShader"], 2, "{told}");
    }
}

/// On two makes of graphics that need no card: no large black pieces from any side, in the light and in the dark, whole and taken apart.
#[test]
fn no_black_pieces() {
    if let Some(told) = seen_by("makes.mjs", &made("sentinel").at) {
        println!("{}", told["numbers"]);
    }
}

/// Browsers on Windows draw on Direct3D 11, and there lines of the program that paints the bodies came out as large black triangles.
#[test]
fn nothing_is_drawn_as_a_line() {
    let scene = include_str!("../page/scene.js");
    assert!(scene.contains("gl.TRIANGLES") && !scene.contains("gl.LINES") && !scene.contains("gl.LINE_"));
}

/// A way that something else has worked out: 6 m in 4 s, with some sway, while an arm turns.
#[test]
fn a_machine_that_goes_away_stays_on_the_picture() {
    let dir = Dir::new("page-film");
    std::fs::create_dir_all(dir.0.join("hw")).unwrap();
    std::fs::write(dir.0.join("nihilo.toml"), "[machine]\nname = \"goer\"\n").unwrap();
    let source = "machine Goer {
    link crate { box 200mm x 200mm x 200mm; material PETG }
    link arm { box 20mm x 20mm x 200mm at 0mm 0mm 100mm; material aluminium }
    joint swing from crate to arm { hinge y; at 0mm 0mm 100mm; endless }
    // Around the axis of the joint: its length is the same at every angle.
    rod stay from crate at 0mm -80mm 100mm to arm at 0mm -80mm 250mm { round 12mm; material 304; force 1kN }
    scene { friction 0.6; link shelf { box 100mm x 100mm x 300mm; at 0mm 200mm 0mm } }
}
";
    std::fs::write(dir.0.join("hw/main.nhl"), source).unwrap();
    let row = |i: i32| {
        let t = f64::from(i) * 0.01;
        format!("{t:.2},{:.6},{:.6},0.1,1,0,0,0,{:.6}\n", 1.5 * t, 0.02 * (12.0 * t).sin(), 0.4 * t)
    };
    let table: String = (0..=400).map(row).collect();
    std::fs::write(dir.0.join("way.csv"), format!("time,base.x,base.y,base.z,base.qw,base.qx,base.qy,base.qz,swing.angle\n{table}"))
        .unwrap();
    let v = nihilo(&dir.0, &["motion", "--play", "way.csv"]);
    assert_eq!(v["result"]["played"]["seconds"], 4.0, "{v:#}");
    if let Some(told) = seen_on("film.mjs", &dir.0.join("build/motion/film.html")) {
        println!("{told}");
    }
}

/// A shelf that stands beside a machine is on the page, and a camera that hangs on a cable is as large as its maker says, and no board.
#[test]
fn what_is_no_board_is_not_drawn_as_one() {
    let dir = Dir::new("page-eye");
    let at = copied(&dir, "lever");
    std::fs::create_dir_all(at.join("eye/hw")).unwrap();
    std::fs::write(at.join("eye/nihilo.toml"), "[device]\nname = \"eye\"\nversion = \"0.1.0\"\nhardware = \"hw/main.nhl\"\n").unwrap();
    std::fs::write(at.join("eye/hw/main.nhl"), "use sensor/camera-module-3\ndevice Eye {\n    net GND ground\n    eye: Camera3\n}\n")
        .unwrap();
    let main = std::fs::read_to_string(at.join("hw/main.nhl")).unwrap();
    let more = "    aside: Eye { on stand at 0mm -500mm 160mm turn x -90deg; mass 4g }
    scene { friction 0.6; link shelf { box 200mm x 30mm x 20mm; box 10mm x 30mm x 300mm at -90mm 0mm -300mm; box 10mm x 30mm x 300mm at 90mm 0mm -300mm; at -300mm 500mm 300mm } }
    cable lead";
    let main = main.replace("use tip\n", "use tip\nuse eye\n").replacen("    cable lead", more, 1);
    std::fs::write(at.join("hw/main.nhl"), main).unwrap();
    let v = nihilo(&at, &["view", "--page"]);
    assert!(v["ok"] == true, "{v:#}");
    let page = std::fs::read_to_string(at.join("build/page.html")).unwrap();
    let data = page.split_once("id=\"data\">").unwrap().1.split_once("</script>").unwrap().0;
    let scene = serde_json::from_str::<Value>(data).unwrap()["scene"].take();
    assert_eq!(
        (scene["boards"].as_array().unwrap().len(), scene["around"][0]["name"].as_str()),
        (2, Some("shelf/0")),
        "{:#}",
        scene["around"]
    );
    let stand = scene["links"].as_array().unwrap().iter().find(|l| l["name"] == "stand").unwrap();
    let eye = stand["solids"].as_array().unwrap().iter().find(|s| s["name"] == "aside").unwrap();
    let half: Vec<f64> = eye["shape"]["Box"]["half"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() * 2e3).collect();
    assert!(half.iter().zip([25.0, 23.862, 6.98]).all(|(a, b)| (a - b).abs() < 1e-9), "{eye:#}");
    if let Some(told) = looked(&at) {
        println!("{told}");
    }
    // A board on two legs, and each of the three has its own place.
    if let Some(told) = seen_on("stands.mjs", &at.join("build/page.html")) {
        assert_eq!(told["drawn"], 3, "{told}");
    }
}
