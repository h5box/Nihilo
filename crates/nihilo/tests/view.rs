//! The page that people see, held against the reports it is made from and opened
//! in a browser. The browser is a referee: where it is not installed, its part of
//! the tests says so and passes.

#[path = "view/expected.rs"]
mod expected;
#[path = "view/scene.rs"]
mod scene;

use nihilo::view::page;
use nihilo_ir::*;
use scene::{Show, device, sentinel};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, Mutex};

const ZOO: &str = include_str!("view/zoo.nhl");

/// The example with everything there is to show, and its page.
static WHOLE: LazyLock<(Show, String)> = LazyLock::new(|| {
    let show = Show::whole(sentinel());
    let text = page(&show.scene());
    (show, text)
});

/// A directory that goes away with the test, unless the test fails: then one
/// wants to look at the page.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = std::env::temp_dir().join(format!("nihilo-view-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        if std::thread::panicking() {
            println!("the page is in {}", self.0.display());
        } else {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// The data inside a page.
fn data(page: &str) -> Value {
    let start = "<script type=\"application/json\" id=\"data\">";
    let from = page.find(start).unwrap() + start.len();
    serde_json::from_str(&page[from..from + page[from..].find("</script>").unwrap()]).unwrap()
}

// ---------------------------------------------------------------------------
// In a browser

static BROWSER: LazyLock<bool> = LazyLock::new(|| {
    let ask = "process.exit(require('fs').existsSync(require('playwright').chromium.executablePath()) ? 0 : 1)";
    Command::new("node").args(["-e", ask]).output().is_ok_and(|o| o.status.success())
});

/// Each browser keeps every core busy: one after the other.
static TURN: Mutex<()> = Mutex::new(());

/// Runs a check of `view/browser.js` and fails with what it does not like.
fn browse(check: &str, dir: &Dir, job: &Value) {
    if !*BROWSER {
        println!("node, Playwright or its Chromium is not installed: `{check}` was not tried");
        return;
    }
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/view/browser.js");
    let out = Command::new("node").arg(script).arg(check).arg(dir.write("job.json", &job.to_string())).output().unwrap();
    let said: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)));
    println!("{check}: {}", said["numbers"]);
    let problems: Vec<&str> = said["problems"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn whole(dir: &Dir) -> PathBuf {
    dir.write("whole.html", &WHOLE.1)
}

#[test]
fn numbers_are_those_of_the_data() {
    let dir = Dir::new("numbers");
    browse("numbers", &dir, &json!({ "page": whole(&dir) }));
}

#[test]
fn tables_are_those_of_the_reports() {
    let dir = Dir::new("tables");
    browse("tables", &dir, &json!({ "page": whole(&dir), "wanted": expected::tables(&WHOLE.0) }));
}

#[test]
fn waves_and_pictures_are_those_that_were_recorded() {
    let dir = Dir::new("samples");
    let runs = &WHOLE.0.runs;
    let nodes = || runs.iter().enumerate().flat_map(|(r, run)| run.nodes.iter().enumerate().map(move |(n, node)| (r, n, node)));
    let volts = nodes().flat_map(|(run, device, n)| {
        n.waves.iter().flat_map(move |w| {
            let all = expected::moments(&w.points);
            all.into_iter().map(
                move |(at, volts, steep)| json!({ "run": run, "device": device, "net": w.net, "at": at, "volts": volts, "steep": steep }),
            )
        })
    });
    let films = nodes().flat_map(|(run, device, n)| {
        n.frames.iter().skip(1).step_by(3).map(
            move |f| json!({ "run": run, "device": device, "part": f.part, "at": f.at, "pixels": f.pixels, "width": f.width, "height": f.height }),
        )
    });
    // Black pictures before anything is drawn say little.
    let films: Vec<Value> = films.filter(|f| base64::decode(f["pixels"].as_str().unwrap()).unwrap().iter().any(|v| *v > 0)).collect();
    browse("samples", &dir, &json!({ "page": whole(&dir), "volts": volts.collect::<Vec<_>>(), "films": films }));
}

/// The last thing that a display showed.
fn screens(s: &Show) -> Vec<Value> {
    let lit = |f: &&Frame| base64::decode(&f.pixels).unwrap().iter().any(|v| *v > 0);
    let last = s.runs[0].nodes[0].frames.iter().rfind(lit);
    last.map(|f| json!({ "run": 0, "at": f.at, "part": f.part, "width": f.width, "height": f.height, "pixels": f.pixels }))
        .into_iter()
        .collect()
}

#[test]
fn everything_is_in_its_place() {
    let dir = Dir::new("places");
    browse("places", &dir, &expected::places(&WHOLE.0, &whole(&dir), screens(&WHOLE.0)));
}

/// Parts on the solder side, a blue board plated with gold, a light case.
#[test]
fn everything_is_in_its_place_on_both_sides() {
    let dir = Dir::new("zoo");
    let show = Show::whole(device("百宝箱", ZOO));
    let file = dir.write("zoo.html", &page(&show.scene()));
    browse("places", &dir, &expected::places(&show, &file, screens(&show)));
}

#[test]
fn every_size_language_and_light() {
    let dir = Dir::new("looks");
    browse("looks", &dir, &json!({ "page": whole(&dir) }));
}

#[test]
fn rests_when_nobody_moves_it() {
    let dir = Dir::new("rest");
    browse("rest", &dir, &json!({ "page": whole(&dir) }));
}

#[test]
fn hands_can_move_it() {
    let dir = Dir::new("hands");
    browse("hands", &dir, &expected::hands(&WHOLE.0, &whole(&dir)));
}

/// Whatever may be missing, wrong or strange.
#[test]
fn copes_with_odd_devices() {
    let dir = Dir::new("odd");
    let odd = |name: &str, show: Show, verdict: &str| {
        let file = dir.write(&format!("{name}.html"), &page(&show.scene()));
        json!({ "name": name, "file": file, "verdict": verdict, "board": show.layout.is_some() })
    };
    let pages = vec![
        odd("bare", Show::bare(sentinel()), "warning"),
        odd("no-layout", Show { layout: None, enclosure: None, physics: None, package: false, ..Show::whole(sentinel()) }, "warning"),
        odd("no-runs", Show { runs: Vec::new(), attacks: None, plan: None, coverage: None, ..Show::whole(sentinel()) }, "bad"),
        odd("open-board", open_board(), "good"),
        odd("failed", failed(), "bad"),
        odd("large", large(), "good"),
    ];
    browse("odd", &dir, &json!({ "pages": pages }));
}

/// A device without a case, without a display and without a word.
fn open_board() -> Show {
    Show::whole(device(
        "lamp",
        "use power/usb-c-3v3\nuse led/indicator\nuse passive\nuse world/usb-host\n\
         device Lamp {\n net V3V3 3.3V\n net GND ground\n usb: UsbPower\n usb.v3v3 -- V3V3\n usb.gnd -- GND\n\
         V3V3 -- r: Res(1k) -- d: Led(red) -- GND\n harness {\n host: UsbHost\n host.cable -- usb.cable\n }\n\
         board {\n size 30mm x 20mm\n place usb.j edge bottom at 15mm\n }\n}\n\
         scenario on for 1s {\n expect volts V3V3 3.2V..3.4V from 100ms\n}\n",
    ))
}

/// Whatever does not hold is named and keeps the device from being ordered.
#[test]
fn only_what_holds_is_ready() {
    let told = |change: fn(&mut Show)| {
        let mut s = open_board();
        change(&mut s);
        let verdict = data(&page(&s.scene()))["verdict"].clone();
        (verdict["ready"] == true, verdict["broken"].as_array().unwrap().iter().map(|b| b.as_str().unwrap().into()).collect())
    };
    let is = |ready: bool, broken: &[&str]| (ready, broken.iter().map(|b| b.to_string()).collect::<Vec<String>>());
    assert_eq!(told(|_| ()), is(true, &[]));
    // Exactly at the limit is within it.
    assert_eq!(told(|s| s.design.limits.cost_usd = Some(s.cost.as_ref().unwrap().total_usd)), is(true, &[]));
    assert_eq!(told(|s| s.found.push(Diag::error("P001", "two tracks touch"))), is(false, &[]));
    assert_eq!(told(|s| s.package = false), is(false, &[]));
    let cases: [(&str, fn(&mut Show)); 7] = [
        ("promises", |s| s.runs[0].checks[0].passed = false),
        ("attacks", |s| s.attacks.as_mut().unwrap().attacks[0].verdict = Verdict::Damaged),
        ("cost", |s| s.design.limits.cost_usd = Some(s.cost.as_ref().unwrap().total_usd - 0.01)),
        ("size", |s| s.design.limits.size_mm = Some((30.0, 19.9, 10.0))),
        ("supply", |s| s.design.limits.supply_amps = Some(0.02)),
        ("heat", |s| s.physics.as_mut().unwrap().thermal.as_mut().unwrap().parts[0].junction_c = 300.0),
        ("board", |s| s.design.limits.board_c = Some(41.0)),
    ];
    for (name, change) in cases {
        assert_eq!(told(change), is(false, &[name]));
    }
}

/// Everything goes wrong, and the texts want to do harm.
fn failed() -> Show {
    let mut s = Show::whole(device("百宝箱", ZOO));
    let evil = "</script><script>hacked=1</script>\u{0}\u{1b}[31m\u{202e}<img src=x onerror=hacked=1>\u{7f}";
    for run in &mut s.runs {
        run.passed = false;
        for (i, c) in run.checks.iter_mut().enumerate() {
            c.passed = i % 2 == 0;
            c.measured = evil.into();
            c.at = c.at.or(Some(0.7));
        }
        for n in &mut run.nodes {
            n.consoles.values_mut().for_each(|text| text.push_str(evil));
            n.log.push(LogLine { at: 0.6, part: "红灯".into(), text: format!("31 mA, more than it survives {evil}"), fault: true });
        }
    }
    s.design.limits = Limits {
        cost_usd: Some(1.0),
        supply_amps: Some(0.01),
        size_mm: Some((40.0, 40.0, 10.0)),
        board_c: Some(40.0),
        ..s.design.limits.clone()
    };
    for (i, a) in s.attacks.iter_mut().flat_map(|a| &mut a.attacks).enumerate().filter(|(i, _)| i % 4 == 0) {
        a.verdict = [Verdict::Stuck, Verdict::Damaged][i / 4 % 2];
        a.findings.push(Diag::error("R001", format!("mcu took {evil}")).help(evil).about("mcu"));
    }
    let physics = s.physics.as_mut().unwrap();
    physics.edges[0].high_margin_volts = -0.12;
    // More than the bus allows.
    physics.edges[1].rise_seconds = 412e-9;
    physics.emissions[0].dbuv_per_m = 58.1;
    physics.rails[0].worst_volts = 3.1;
    physics.thermal.as_mut().unwrap().parts.iter_mut().for_each(|p| p.junction_c += 90.0);
    let lines = &mut s.cost.as_mut().unwrap().lines;
    (lines[0].unit_usd, lines[0].usd) = (None, None);
    s.found.push(Diag::error("F040", "one device costs 6.69 USD, the limit is 1 USD").help(evil));
    s.found.push(Diag::error("C001", evil));
    s
}

/// Three hundred parts in rows.
fn large() -> Show {
    let mut parts = String::new();
    for i in 0..150 {
        let (x, y) = (8.0 + 7.0 * f64::from(i % 15), 12.0 + 7.0 * f64::from(i / 15));
        parts.push_str(&format!(
            " V3V3 -- r{i}: Res(1k) {{ at {x}mm {y}mm }} -- d{i}: Led(red) {{ at {}mm {y}mm rot 90deg }} -- GND\n",
            x + 3.0
        ));
    }
    Show::whole(device(
        "wall",
        &format!(
            "use power/usb-c-3v3\nuse led/indicator\nuse passive\nuse world/usb-host\n\
         device Wall {{\n net V3V3 3.3V\n net GND ground\n usb: UsbPower\n usb.v3v3 -- V3V3\n usb.gnd -- GND\n{parts}\
         harness {{\n host: UsbHost\n host.cable -- usb.cable\n }}\n\
         board {{\n size 120mm x 110mm\n corner 3mm\n screws \"M3\" inset 4mm\n color black\n place usb.j edge top at 60mm\n }}\n\
         enclosure {{ wall 2mm; gap 0.4mm; below 3mm; above 0.8mm; corner 3mm; material \"PLA\" }}\n}}\n\
         scenario on for 1s {{\n expect volts V3V3 3.2V..3.4V from 100ms\n}}\n"
        ),
    ))
}

// ---------------------------------------------------------------------------
// As a file

/// The same reports give the same bytes, however long the computer took.
#[test]
fn reproducible() {
    let mut again = Show::whole(sentinel());
    again.runs.iter_mut().for_each(|r| r.host_seconds *= 7.0);
    again.attacks.as_mut().unwrap().host_seconds = 0.5;
    assert!(page(&again.scene()) == WHOLE.1);
}

#[test]
fn one_small_file() {
    let page = &WHOLE.1;
    println!("{} bytes", page.len());
    assert!(page.len() < 6_000_000, "{}", page.len());
    assert_eq!(page.matches("<script").count(), 3);
    assert_eq!(page.matches("</script>").count(), 3);
    assert!(page.contains("default-src 'none'"));
    // The only address in it names a kind of drawing and is never asked for.
    let start = page.find("id=\"data\">").unwrap();
    let end = start + page[start..].find("</script>").unwrap();
    let rest = [&page[..start], &page[end..]].concat();
    assert_eq!(rest.matches("://").count(), rest.matches("http://www.w3.org/2000/svg").count());
    for forbidden in ["src=\"http", "url(", "@import", "fetch(", "XMLHttpRequest", "WebSocket", "sendBeacon", "eval(", "innerHTML"] {
        assert!(!rest.contains(forbidden), "{forbidden}");
    }
}

/// Lines rise with their supply. That is no message, and not in the eye.
#[test]
fn eyes_wait_for_the_supply() {
    let mut s = Show::whole(sentinel());
    s.runs.truncate(1);
    let net = |s: &Show, name: &str| s.design.net_by_name(name).unwrap();
    let seen = |s: &Show| -> Vec<(u64, u64)> {
        let eyes = data(&page(&s.scene()))["signals"]["eyes"].clone();
        eyes.as_array().unwrap().iter().map(|e| (e["net"].as_u64().unwrap(), e["edges"].as_u64().unwrap())).collect()
    };
    let before = seen(&s);
    let clock = net(&s, "BUS_SCL");
    let supply = net(&s, "V3V3");
    let wave = |s: &mut Show, net: NetId, change: &dyn Fn(&mut Vec<(f64, f64)>)| {
        s.runs[0].nodes[0].waves.iter_mut().filter(|w| w.net == net).for_each(|w| change(&mut w.points));
    };
    wave(&mut s, clock, &|p| drop(p.splice(..1, [(0.0, 0.0), (0.0006, 0.3), (0.0022, 3.1), (0.0028, 3.3)])));
    assert!(before.iter().any(|e| e.0 == clock as u64 && e.1 > 1000), "{before:?}");
    assert_eq!(seen(&s), before);
    // With the supply there from the beginning somebody has pulled the line up.
    wave(&mut s, supply, &|p| p.iter_mut().take_while(|x| x.0 < 0.01).for_each(|x| x.1 = 3.3));
    let one_more: Vec<(u64, u64)> = before.iter().map(|e| (e.0, e.1 + u64::from(e.0 == clock as u64))).collect();
    assert_eq!(seen(&s), one_more);
}

/// Of two texts with the same name one would never be seen.
#[test]
fn every_text_has_a_name_of_its_own() {
    for language in include_str!("../view/texts.js").split("\n  zh: {") {
        let mut seen = BTreeSet::new();
        for (i, _) in language.match_indices(": \"") {
            let name = language[..i].rsplit(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap();
            assert!(seen.insert(name), "{name}");
        }
        assert!(seen.len() > 300);
    }
}

#[test]
fn texts_cannot_leave_their_place() {
    let show = failed();
    let text = page(&show.scene());
    assert_eq!(text.matches("<script").count(), 3);
    let d = data(&text);
    assert_eq!(d["found"][0]["help"].as_str(), show.found.0.iter().find(|x| x.severity == Severity::Error).unwrap().help.as_deref());
    assert_eq!(d["runs"][0]["devices"][0]["consoles"][0]["text"], show.runs[0].nodes[0].consoles.values().next().unwrap().as_str());
}

/// What the tables do not show: the runs.
#[test]
fn runs_are_those_of_the_reports() {
    let (show, text) = &*WHOLE;
    let all = data(text);
    for (seen, r) in all["runs"].as_array().unwrap().iter().zip(&show.runs) {
        let sc = show.design.scenarios.iter().find(|s| s.name == r.scenario).unwrap();
        assert_eq!((&seen["name"], &seen["passed"], &seen["seconds"]), (&json!(r.scenario), &json!(r.passed), &json!(r.seconds)));
        assert_eq!(seen["ambient_c"], json!(sc.ambient_c));
        let told: Vec<&Value> = seen["events"].as_array().unwrap().iter().map(|e| &e["at"]).collect();
        assert_eq!(json!(told), json!(sc.steps.iter().map(|s| s.at).collect::<Vec<_>>()));
        for (p, c) in seen["promises"].as_array().unwrap().iter().zip(&r.checks) {
            assert_eq!(p["text"], json!(c.text));
            assert_eq!(
                (&p["device"], &p["passed"], &p["measured"], &p["at"]),
                (&json!(c.node), &json!(c.passed), &json!(c.measured), &json!(c.at))
            );
        }
        assert_eq!(seen["promises"].as_array().unwrap().len(), r.checks.len());
        assert_eq!(seen["devices"].as_array().unwrap().len(), r.nodes.len());
        for (x, n) in seen["devices"].as_array().unwrap().iter().zip(&r.nodes) {
            assert_eq!((&x["supply"], &x["firmware"], &x["log"]), (&json!(n.supply), &json!(n.firmware), &json!(n.log)));
            let console = &x["consoles"][0];
            assert_eq!(console["text"], json!(n.consoles["term"]));
            // Every line has its moment, in order, within the run.
            let at: Vec<f64> = serde_json::from_value(console["at"].clone()).unwrap();
            assert_eq!(at.len(), n.consoles["term"].lines().count());
            assert!(at.windows(2).all(|w| w[0] < w[1]) && at[0] > 0.0 && *at.last().unwrap() < r.seconds);
            assert_eq!(x["waves"].as_array().unwrap().len(), n.waves.len());
        }
    }
}

// ---------------------------------------------------------------------------
// The command

fn nihilo(dir: &Path, args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).current_dir(dir).arg("--json").args(args).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}\n{}", String::from_utf8_lossy(&out.stderr)))
}

/// Whatever stages work, there is a page, and it says what it is.
#[test]
fn the_command_writes_a_draft() {
    let dir = Dir::new("command");
    dir.write("nihilo.toml", "[device]\nname = \"lamp\"\nversion = \"0.3.0\"\n");
    let source = "use power/usb-c-3v3\nuse led/indicator\nuse passive\nuse world/usb-host\n\n\
         device Lamp {\n    net V3V3 3.3V\n    net GND ground\n    usb: UsbPower\n    usb.v3v3 -- V3V3\n    usb.gnd -- GND\n\
         \x20   V3V3 -- r: Res(1k) -- d: Led(red) -- GND\n    harness {\n        host: UsbHost\n        host.cable -- usb.cable\n    }\n\
         \x20   board {\n        size 30mm x 20mm\n        place usb.j edge bottom at 15mm\n    }\n}\n\n\
         scenario on for 200ms {\n    expect volts V3V3 3.2V..3.4V from 100ms\n}\n";
    dir.write("hw/main.nhl", source);
    let said = nihilo(&dir.0, &["view"]);
    assert_eq!((&said["result"]["page"], &said["result"]["package"]), (&json!("build/view.html"), &json!(false)), "{said:#}");
    let d = data(&std::fs::read_to_string(dir.0.join("build/view.html")).unwrap());
    assert_eq!((&d["device"]["name"], &d["device"]["version"], &d["device"]["package"]), (&json!("lamp"), &json!("0.3.0"), &json!(false)));
    assert_eq!(d["verdict"]["ready"], json!(false));
    // The quick stages never try to mistreat it or to test it.
    let missing: Vec<&str> = d["verdict"]["missing"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(["attacks", "plan", "coverage"].iter().all(|m| missing.contains(m)), "{missing:?}");
    assert_eq!(said["result"]["missing"], d["verdict"]["missing"]);
    // Whatever failed is told on the page as well.
    let told: Vec<&str> = d["found"].as_array().unwrap().iter().filter_map(|f| f["code"].as_str()).collect();
    for x in said["diagnostics"].as_array().unwrap().iter().filter(|x| x["severity"] == "error") {
        assert!(told.contains(&x["code"].as_str().unwrap()), "{x}");
    }

    // A source with a mistake in its wires still shows what there is.
    dir.write("hw/main.nhl", &source.replace("V3V3 -- r: Res(1k)", "GND -- V3V3 -- r: Res(1k)"));
    let said = nihilo(&dir.0, &["view"]);
    assert_eq!(said["ok"], json!(false));
}

/// Pages to look at: `cargo test --test view -- --ignored write_pages`. `LAYOUT`
/// may name a layout that a real router has made.
#[test]
#[ignore = "writes files for people"]
fn write_pages() {
    let dir = std::env::temp_dir().join("pages");
    std::fs::create_dir_all(&dir).unwrap();
    let mut show = Show::whole(sentinel());
    if let Ok(file) = std::env::var("LAYOUT") {
        let l: Layout = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        show.enclosure = Some(scene::case(&show.design, &l));
        show.physics = Some(scene::physics(&show.design, &l));
        show.layout = Some(l);
    }
    let pages = [
        ("whole", show),
        ("zoo", Show::whole(device("百宝箱", ZOO))),
        ("failed", failed()),
        ("large", large()),
        ("open-board", open_board()),
        ("bare", Show::bare(sentinel())),
    ];
    for (name, show) in &pages {
        let begin = std::time::Instant::now();
        let text = page(&show.scene());
        println!("{name}: {} bytes in {:?}", text.len(), begin.elapsed());
        std::fs::write(dir.join(format!("{name}.html")), text).unwrap();
    }
}
