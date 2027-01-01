//! The whole way once: from an empty directory to an order, and from the files the
//! factory gets back to a device that runs the firmware it was shipped with.

mod cli;

use cli::{Dir, codes, nihilo, nihilo_with, started};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn fine(v: Value) -> Value {
    assert_eq!(v["ok"], true, "{v:#}");
    v
}

fn replace(file: &Path, old: &str, new: &str) {
    let text = std::fs::read_to_string(file).unwrap();
    assert_eq!(text.matches(old).count(), 1, "`{old}` in {text}");
    std::fs::write(file, text.replace(old, new)).unwrap();
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(|e| e.unwrap().path()) {
        let to = to.join(e.file_name().unwrap());
        if e.is_dir() { copy(&e, &to) } else { std::fs::copy(&e, &to).map(|_| ()).unwrap() }
    }
}

/// On its way it is killed four times: while it plays, while it attacks, when the package is there without its test, and while it tests boards. It
/// goes on each time where it was, and the factory gets the same as from one that nobody disturbed.
#[test]
fn from_nothing_to_an_order_and_back() {
    let dir = Dir::new("chain");
    fine(nihilo(&dir.0, &["init", "sentinel", "--from", "sentinel"]));
    let project = dir.0.join("sentinel");
    fine(nihilo(&project, &["check"]));

    // What was not verified is not ordered.
    assert_eq!(codes(&nihilo(&project, &["deploy"])), ["F040"]);
    let (cache, other) = (dir.0.join("cache"), dir.0.join("other"));
    let fab = || fine(nihilo_with(&project, &["fab"], &[("NIHILO_CACHE", cache.to_str().unwrap())]));

    // Whoever asks for the board alone sees it before anybody thinks of its test, and does not wait for a
    // long one.
    let mut out = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo"));
    out.current_dir(&project).env("NIHILO_CACHE", &other).args(["fab", "--draft"]);
    let out = out.output().unwrap();
    let [said, told] = [out.stderr, out.stdout].map(|b| String::from_utf8(b).unwrap());
    let at = |what: &str| said.find(what).unwrap_or_else(|| panic!("{what}: {said}"));
    assert!(at("board-top.png").max(at(" USD")) < at("a good board in the jig"), "{said}");
    assert!(told.contains("assembly mistakes") || told.contains("and `nihilo fab` does it"), "{told}");
    // Another computer writes the same but for the one field that says how long this one would take.
    let answer = nihilo_with(&project, &["fab", "--draft"], &[("NIHILO_CACHE", other.to_str().unwrap())]);
    let result = &answer["result"];
    let why = result["no_coverage"].as_str();
    assert!(why.is_none_or(|why| why == "it takes long, and `nihilo fab` does it"), "{result}");
    assert_eq!(why.is_some(), result["host_seconds"].is_number(), "{result}");
    // The second time most of it is known and it takes a fraction of the time: that changes nothing.
    assert_eq!(why.is_some(), told.contains("and `nihilo fab` does it"), "{told}{result}");

    // The compiled things lie there too, but results have one more directory: that of the program.
    let kept = |kind: &str| {
        let programs = std::fs::read_dir(cache.join(kind)).into_iter().flatten().flatten();
        programs.map(|p| std::fs::read_dir(p.path()).unwrap().count()).sum::<usize>()
    };
    let killed_with = |kind: &str, some: usize| {
        let mut early = started(&project, &["fab"], &[("NIHILO_CACHE", cache.to_str().unwrap())]);
        while kept(kind) < some {
            assert_eq!(early.try_wait().unwrap(), None, "over before {some} {kind} were kept");
            std::thread::sleep(Duration::from_millis(5));
        }
        early.kill().unwrap();
        early.wait().unwrap();
    };
    killed_with("runs", 1);
    killed_with("attacks", 20);

    // What the test finds takes longest, and the board does not depend on it: whoever has no patience
    // for it has a board to order, and hears everywhere what it lacks.
    let mut early = started(&project, &["fab"], &[("NIHILO_CACHE", cache.to_str().unwrap())]);
    let there = project.join("build/fab");
    while !there.join("manifest.json").exists() {
        assert_eq!(early.try_wait().unwrap(), None, "no package before the end");
        std::thread::sleep(Duration::from_millis(20));
    }
    early.kill().unwrap();
    early.wait().unwrap();
    assert!(there.join("electronics/sentinel-gerber.zip").exists() && !there.join("test").exists());
    let report = std::fs::read_to_string(there.join("report/report.md")).unwrap();
    assert!(report.contains("not counted yet"), "{report}");
    let gerber = std::fs::read(there.join("electronics/sentinel-gerber.zip")).unwrap();
    // That board stays from now on, and belongs to what was verified.
    assert!(std::fs::read_to_string(project.join("nihilo.board")).unwrap().contains("format = 1"));
    let ready = fine(nihilo(&project, &["deploy"]));
    assert_eq!((codes(&ready), &ready["result"]["state"]), (vec!["F040"], &json!("waiting for a person")));
    assert_eq!(fine(nihilo(&project, &["view"]))["result"]["missing"], json!(["plan", "coverage"]));

    killed_with("boards", 20);
    assert_eq!((kept("coverage"), kept("redteam")), (0, 1));
    let mut last = std::process::Command::new(env!("CARGO_BIN_EXE_nihilo"));
    let last = last.current_dir(&project).env("NIHILO_CACHE", &cache).arg("fab").output().unwrap();
    let told = String::from_utf8(last.stdout).unwrap();
    assert!(last.status.success(), "{told}");
    // What stays on the disk is told after it.
    let line = told.lines().find(|l| l.contains(" boards laid out")).unwrap_or_else(|| panic!("{told}"));
    let share = |what: &str| -> (usize, usize) {
        let part = line.split([':', ',']).find_map(|p| p.trim().strip_suffix(what)).unwrap_or_else(|| panic!("{what}: {line}"));
        let (known, of) = part.trim().split_once(" of ").unwrap();
        (known.parse().unwrap(), of.parse().unwrap())
    };
    for all in ["scenarios", "boards laid out", "attacks"] {
        assert_eq!(share(all).0, share(all).1, "{line}");
    }
    let (known, of) = share("boards in the test");
    assert!(20 <= known && known < of, "{line}");

    // On the other computer nobody kills it.
    let calm = dir.0.join("calm");
    std::fs::create_dir_all(&calm).unwrap();
    fine(nihilo(&calm, &["init", "sentinel", "--from", "sentinel"]));
    fine(nihilo_with(&calm.join("sentinel"), &["fab"], &[("NIHILO_CACHE", other.to_str().unwrap())]));
    let [calm, killed] = [&calm.join("sentinel"), &project].map(|p| all_of(&p.join("build/fab")));
    assert_eq!(calm.keys().collect::<Vec<_>>(), killed.keys().collect::<Vec<_>>());
    let differ: Vec<_> = calm.iter().filter(|(path, bytes)| killed[*path] != **bytes).map(|(path, _)| path).collect();
    assert!(differ.is_empty(), "{differ:?} differ");

    // `sim` asks for the same with `--exact`, so each finds what the other has kept.
    let sim = fine(nihilo_with(&project, &["sim", "--exact"], &[("NIHILO_CACHE", cache.to_str().unwrap())]));
    let (runs, known) = (&sim["result"]["runs"], &sim["result"]["kept"]);
    assert_eq!(runs.as_array().unwrap().len(), known.as_array().unwrap().len());
    assert!(!known.as_array().unwrap().is_empty());

    let packed = fab();
    assert!(there.join("test/plan.json").exists());
    assert!(std::fs::read(there.join("electronics/sentinel-gerber.zip")).unwrap() == gerber, "another board");

    // A draft says the same of the test of finished boards.
    let env = [("NIHILO_CACHE", cache.to_str().unwrap())];
    let draft = fine(nihilo_with(&project, &["fab", "--draft"], &env));
    assert!(draft["result"]["coverage"].as_f64().unwrap() > 0.2, "{draft}");
    assert_eq!(draft["result"]["coverage"], packed["result"]["coverage"]);
    // And how warm the device makes its own thermometer, by scenario.
    let warmth = &draft["result"]["own_warmth"][0];
    let rises: Vec<f64> = warmth["rises"].as_array().unwrap().iter().map(|x| x["kelvin"].as_f64().unwrap()).collect();
    assert!(warmth["part"] == "env" && rises.len() > 5 && rises.is_sorted() && rises[0] > 0.0 && rises[rises.len() - 1] < 10.0, "{warmth}");

    // A comment moves every place in the source and is nothing about the device: what took
    // minutes is known, and the factory gets the same.
    let kept = ["runs", "layout", "redteam", "attacks", "plan", "coverage"];
    let kept = || {
        kept.map(|kind| {
            let program = std::fs::read_dir(cache.join(kind)).unwrap().next().unwrap().unwrap();
            std::fs::read_dir(program.path()).unwrap().count()
        })
    };
    let made = ["test/plan.json", "test/jig.md", "report/coverage.json", "electronics/sentinel-gerber.zip", "firmware/sentinel.bin"];
    let made = || made.map(|file| std::fs::read(project.join("build/fab").join(file)).unwrap());
    let first = (kept(), made());
    let main = project.join("hw/main.nhl");
    std::fs::write(&main, format!("// A line more.\n{}", std::fs::read_to_string(&main).unwrap())).unwrap();
    fab();
    assert_eq!(kept(), first.0);
    assert!(made() == first.1);

    let ready = fine(nihilo(&project, &["deploy"]));
    assert_eq!(ready["result"]["state"], "waiting for a person");
    let fab = project.join("build/fab");
    for file in
        ["order.md", "report/view.html", "electronics/sentinel-gerber.zip", "test/plan.json", "test/jig.md", "firmware/sentinel.bin"]
    {
        assert!(fab.join(file).exists(), "{file}");
    }
    // Nothing in it tells how long the computer took: another one makes the same.
    for (report, first) in [("sim", "/0"), ("redteam", "")] {
        let text = std::fs::read(fab.join(format!("report/{report}.json"))).unwrap();
        let first = serde_json::from_slice::<Value>(&text).unwrap().pointer(first).unwrap().clone();
        assert!(first["seconds"].as_f64().unwrap() > 0.0 && first.get("host_seconds").is_none(), "{report}");
    }
    assert_eq!(fine(nihilo(&project, &["view"]))["result"]["package"], true);

    // Nobody has verified what somebody puts there, and a line less in the manifest hides
    // nothing.
    let deploy = || nihilo(&project, &["deploy"]);
    std::fs::write(fab.join("test/results-1.csv"), "1,PASS\n").unwrap();
    assert!(codes(&fine(deploy())).is_empty());
    std::fs::write(fab.join("electronics/sentinel.kicad_prl"), "{}").unwrap();
    assert_eq!(codes(&fine(deploy())), ["F040"]);
    std::fs::remove_file(fab.join("electronics/sentinel.kicad_prl")).unwrap();
    let another = fab.join("electronics/sentinel-gerber2.zip");
    std::fs::write(&another, "of another board").unwrap();
    assert_eq!((deploy()["ok"].as_bool(), nihilo(&project, &["view"])["result"]["package"].as_bool()), (Some(false), Some(false)));
    std::fs::remove_file(another).unwrap();
    fine(deploy());
    let list = std::fs::read_to_string(fab.join("manifest.json")).unwrap();
    let mut shorter: Value = serde_json::from_str(&list).unwrap();
    shorter["files"].as_array_mut().unwrap().retain(|f| f["path"] != "electronics/sentinel-gerber.zip");
    std::fs::write(fab.join("manifest.json"), shorter.to_string()).unwrap();
    std::fs::rename(fab.join("electronics/sentinel-gerber.zip"), project.join("aside.zip")).unwrap();
    assert_eq!(deploy()["ok"], false);
    std::fs::rename(project.join("aside.zip"), fab.join("electronics/sentinel-gerber.zip")).unwrap();
    std::fs::write(fab.join("manifest.json"), list).unwrap();
    fine(deploy());

    // The parts became others, by an update of Nihilo.
    let lock = std::fs::read_to_string(project.join("nihilo.lock")).unwrap();
    let registry = dir.0.join("registry");
    copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry"), &registry);
    let package = registry.join("sensor/sht40/package.nhl");
    std::fs::write(&package, std::fs::read_to_string(&package).unwrap() + "\n// Another one.\n").unwrap();
    let updated = nihilo_with(&project, &["deploy"], &[("NIHILO_REGISTRY", registry.to_str().unwrap())]);
    assert_eq!(updated["ok"], false, "{updated:#}");
    assert_eq!(std::fs::read_to_string(project.join("nihilo.lock")).unwrap(), lock);
    fine(deploy());

    // One more line in the source, and the package is about another device.
    let main = project.join("fw/main.c");
    let text = std::fs::read_to_string(&main).unwrap();
    std::fs::write(&main, format!("{text}\n")).unwrap();
    assert_eq!(codes(&nihilo(&project, &["deploy"])), ["F040"]);

    // Years later there is nothing left but what the factory got.
    let there = |file: &str| fab.join(file).to_str().unwrap().to_string();
    let files = ["gerber.zip", "bom.csv", "cpl.csv"].map(|f| there(&format!("electronics/sentinel-{f}")));
    let mut decompile = vec!["decompile", "--out", "back"];
    decompile.extend(files.iter().map(String::as_str));
    let image = there("firmware/sentinel.bin");
    decompile.push(&image);
    fine(nihilo(&dir.0, &decompile));
    let back = dir.0.join("back");
    fine(nihilo(&back, &["check"]));

    // Nobody told it what the device does. With somebody at the other end of its cable, it
    // shows.
    let source = back.join("hw/main.nhl");
    replace(&source, "use world/usb-host\n", "use world/usb-host\nuse world/terminal\n");
    replace(
        &source,
        "host.cable -- usb.usb\n",
        "host.cable -- usb.usb
        term: Terminal(115200baud)
        term.GND -- GND
        term.RX -- j1.P2
        term.TX -- j1.P3\n",
    );
    replace(
        &source,
        "expect volts V3V3",
        "expect term \"sentinel 0.1.0\" by 1s
    expect term \"T=25.0\" by 2s
    expect lit oled 200..
    expect volts V3V3",
    );
    fine(nihilo(&back, &["sim"]));
}

/// Every file below `dir` with what is in it.
fn all_of(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    let mut left = vec![dir.to_path_buf()];
    while let Some(next) = left.pop() {
        for path in std::fs::read_dir(next).unwrap().map(|e| e.unwrap().path()) {
            if path.is_dir() {
                left.push(path);
            } else {
                all.insert(path.strip_prefix(dir).unwrap().to_path_buf(), std::fs::read(&path).unwrap());
            }
        }
    }
    all
}

/// A wrong size is said, not guessed at.
#[test]
fn room_for_what_is_kept() {
    let dir = Dir::new("room");
    fine(nihilo(&dir.0, &["init", "sentinel", "--from", "sentinel"]));
    let check = |mb: &str| nihilo_with(&dir.0.join("sentinel"), &["sim"], &[("NIHILO_CACHE_MB", mb)]);
    for wrong in ["many", "-1", "1.5", "99999999999999"] {
        assert_eq!(codes(&check(wrong)), ["T015"], "{wrong}");
    }
    // With room for nothing the command still has what it needs.
    fine(check("0"));
}

fn copy_source(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(|e| e.unwrap().path()).filter(|e| !e.ends_with("build")) {
        let to = to.join(e.file_name().unwrap());
        if e.is_dir() { copy_source(&e, &to) } else { std::fs::copy(&e, &to).map(|_| ()).unwrap() }
    }
}

/// The sample machine: two boards, a cable, a joint.
#[test]
fn a_machine_is_packed_with_all_its_devices() {
    let dir = Dir::new("whole");
    let project = dir.0.join("lever");
    copy_source(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/lever")), &project);
    replace(&project.join("hw/main.nhl"), "mass 12g\n", "mass 12g; set touch.pressed 0\n");
    // Whoever crimps the cable finds the words of the board in the table.
    replace(
        &project.join("hub/hw/main.nhl"),
        "place out edge right",
        "place out edge right; text \"ARM\" near out; text \"H\" near out.P1",
    );
    // Its only button, as if it stopped something.
    replace(
        &project.join("tip/hw/main.nhl"),
        "mcu.in(touch) -- touch: Button -- GND",
        "net KEY; KEY -- mcu.in(touch); KEY -- touch: Button -- GND",
    );
    let stop = "    stop held { press tip/touch; cuts tip/KEY ..0.1V; within 10ms }\n    limits {";
    replace(&project.join("hw/main.nhl"), "    limits {", stop);
    assert_eq!(codes(&nihilo(&project, &["deploy"])), ["F040"]);
    let made = fine(nihilo(&project, &["fab"]));
    assert_eq!(made["result"]["pieces"][1], json!({ "device": "tip", "each": 1, "all": 1 }));

    let fab = project.join("build/fab");
    let read = |file: &str| std::fs::read(fab.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let text = |file: &str| String::from_utf8(read(file)).unwrap();
    // Each device can be ordered from here as from its own package.
    let alone = std::fs::read(project.join("tip/build/fab/order.md")).unwrap();
    assert_eq!(read("devices/tip/order.md"), alone);
    // The hub has no macros of its own, the tip has a number.
    assert_eq!(read("firmware/hub.bin"), read("devices/hub/firmware/lever-hub.bin"));
    assert_ne!(read("firmware/tip.bin"), read("devices/tip/firmware/lever-tip.bin"));
    assert!(text("order.md").contains("| tip | `firmware/tip.bin` | NUMBER=7 |"), "{}", text("order.md"));
    let order = text("order.md");
    assert!(order.contains("- `touched` passed\n  - held at 200ms cuts tip/KEY within 10ms  "), "{order}");
    assert!(order.contains("V\n- `falls` passed\n"), "{order}");
    let pressed = ["\n## The stops\n", "- after `held` tip/KEY has at most ", "mV, tried with the pins of all controllers gone mad for "];
    assert!(pressed.iter().all(|x| text("order.md").contains(x)), "{}", text("order.md"));
    assert!(text("order.md").contains("- on `tip` set `touch` ("), "{}", text("order.md"));
    // The verdicts of the boards are in their packages, and count here with what nobody has judged, under the names of the units.
    let boards: Value = serde_json::from_slice(&read("report/boards.json")).unwrap();
    assert_eq!(made["result"]["boards"], boards);
    for (i, unit) in ["hub", "tip"].into_iter().enumerate() {
        let (b, own) = (&boards[i], format!("devices/{unit}"));
        assert_eq!((&b["device"], &b["units"], &b["why"]), (&json!(unit), &json!([unit]), &Value::Null));
        assert_eq!(b["package"], serde_json::from_slice::<Value>(&read(&format!("{own}/manifest.json"))).unwrap()["seal"]);
        let verdict: Value = serde_json::from_slice(&read(&format!("{own}/report/verdict.json"))).unwrap();
        assert_eq!(b["verdict"], verdict);
        assert!(verdict["attacks"].as_u64().unwrap() > 20 && !verdict["open"].as_array().unwrap().is_empty(), "{verdict}");
        assert!(text(&format!("{own}/report/report.md")).contains("\n## What nobody has judged\n\n- "));
        assert!(order.contains(&format!("\n- {unit}: judged alone, ")) && order.contains(&format!("\n- on `{unit}`:\n  - ")), "{order}");
    }
    let cables = text("cables.csv");
    let wires: Vec<&str> = cables.lines().skip(1).collect();
    assert!(wires.len() == 3 && wires.iter().all(|w| w.starts_with("lead,1,350,0.129,hub/out,P")), "{cables}");
    assert!(wires[0].ends_with(",pivot"), "{cables}");
    let printed: Vec<&str> = wires.iter().map(|w| w.split(',').nth(7).unwrap()).collect();
    assert!(printed[0].starts_with('J') && printed[0].ends_with(" ARM H") && printed[1].ends_with(" ARM"), "{cables}");
    assert!(text("units.csv").contains("tip,tip,arm,0,7,180,0.707,-0.707,0,0,firmware/tip.bin,NUMBER=7"), "{}", text("units.csv"));
    // Every kind of board is an order of its own, and the sum stands where people look.
    let cost = &made["result"]["cost"];
    let orders: Vec<_> = cost["orders"].as_array().unwrap().iter().map(|o| (o["name"].as_str().unwrap(), &o["needed"])).collect();
    assert_eq!(orders, [("hub", &json!(1)), ("tip", &json!(1))]);
    let sum = |of: &Value, keys: &[&str]| -> f64 {
        of.as_array().unwrap().iter().flat_map(|x| keys.iter().map(move |k| x[*k].as_f64().unwrap_or(0.0))).sum()
    };
    let bought: Value = cost["parts"].as_array().unwrap().iter().filter(|p| p["by_assembler"] == false).cloned().collect();
    let usd = cost["usd"].as_f64().unwrap();
    assert!((sum(&cost["orders"], &["work_usd", "parts_usd"]) + sum(&bought, &["usd"]) - usd).abs() < 1e-6 && usd > 20.0, "{cost}");
    assert!(text("order.md").contains(&format!("The devices of one machine cost {usd:.2} USD")), "{}", text("order.md"));
    let parts = text("purchase.csv");
    assert!(parts.lines().any(|l| l.contains(" x hub, ") && l.contains(" x tip\"")), "{parts}");
    for file in ["report/view.html", "purchase.csv", "motion/lever.xml", "motion/lever.urdf"] {
        assert!(!read(file).is_empty(), "{file}");
    }

    assert_eq!(fine(nihilo(&project, &["deploy"]))["result"]["state"], "waiting for a person");
    // A package that still belongs to its source is not made again, and the whole is the same.
    let when = || std::fs::metadata(project.join("hub/build/fab/manifest.json")).unwrap().modified().unwrap();
    let (first, before) = (read("manifest.json"), when());
    fine(nihilo(&project, &["fab"]));
    assert!(read("manifest.json") == first && when() == before);

    // Attacks on the machine take over what was done to its boards, and a name of a board is asked there.
    let attacked = fine(nihilo(&project, &["redteam", "mad"]));
    assert!(attacked["result"]["boards"].is_null(), "{attacked}");
    let attacked = fine(nihilo(&project, &["redteam", "esd +4kV on tip/plug.P1 at rest"]));
    let asked = &attacked["result"]["boards"][0];
    assert_eq!((&asked["device"], &asked["units"]), (&json!("tip"), &json!(["tip"])), "{attacked}");
    assert_eq!(asked["result"]["attacks"][0]["name"], "esd +4kV on tip/plug.P1 at rest", "{attacked}");
    let listed = fine(nihilo(&project, &["faults", "--list", "tip/held"]));
    let held = listed["result"]["boards"][0]["result"]["faults"].as_array().unwrap();
    assert!(
        !held.is_empty() && held.iter().all(|f| f["part"] == "tip/held" && f["name"].as_str().unwrap().starts_with("tip/held")),
        "{listed}"
    );
    assert_eq!(codes(&nihilo(&project, &["faults", "--list", "held"])), ["E040"]);

    // A person sees the page of the package, not a draft.
    assert_eq!(fine(nihilo(&project, &["view"]))["result"]["package"], true);
    assert_eq!(std::fs::read(project.join("build/view.html")).unwrap(), read("report/view.html"));

    // The source of the machine and that of a device both count.
    for file in ["hw/main.nhl", "tip/fw/main.c"] {
        let source = std::fs::read_to_string(project.join(file)).unwrap();
        std::fs::write(project.join(file), format!("{source}\n")).unwrap();
        assert_eq!(codes(&nihilo(&project, &["deploy"])), ["F040"], "{file}");
        // A changed board loses its own verdict and no other, and the machine has none of its boards.
        let judged = fine(nihilo(&project, &["redteam"]))["result"]["boards"].clone();
        let why = judged[1]["why"].as_str();
        assert!(judged[0]["verdict"]["attacks"].is_number() && judged[1]["verdict"].is_null() == file.starts_with("tip"), "{judged}");
        assert!(why.is_none() || why.is_some_and(|why| why.contains("fw/main.c")), "{judged}");
        std::fs::write(project.join(file), source).unwrap();
    }
    std::fs::write(fab.join("firmware/tip.bin"), "x").unwrap();
    assert_eq!(codes(&nihilo(&project, &["deploy"])), ["F040"]);
}
