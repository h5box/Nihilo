//! The page that people see, held against the reports it is made from and opened
//! in a browser. The browser is a referee: where it is not installed, its part of
//! the tests says so and passes.

#[path = "view/expected.rs"]
mod expected;
#[path = "view/scene.rs"]
mod scene;

use nihilo::view;
use nihilo::words::Words;
use nihilo_geom::exact::circle;
use nihilo_ir::*;
use nihilo_mech::{Enclosure, Screws, Solid};
use scene::{Show, device, sentinel};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, PoisonError, RwLock};

const ZOO: &str = include_str!("view/zoo.nhl");

/// The page of a device that nothing moves in the page itself.
fn page(s: &view::Scene) -> String {
    view::page(None, s, Value::Null, &Words::english(), None).unwrap().0
}

/// The example with everything there is to show, and its page.
static WHOLE: LazyLock<(Show, String)> = LazyLock::new(|| {
    let show = everything();
    let text = page(&show.scene());
    (show, text)
});

fn everything() -> Show {
    let mut design = sentinel();
    // The factory cannot fit what comes without an angle.
    let q = design.part_by_path("buzzer.q").unwrap();
    design.parts[q].source.cpl = None;
    Show::whole(design)
}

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

/// Browsers run side by side, but not beside the check that measures time.
static TIMED: RwLock<()> = RwLock::new(());

/// Runs a check of `view/browser.js` and fails with what it does not like.
fn browse(check: &str, dir: &Dir, job: &Value) {
    if !*BROWSER {
        println!("node, Playwright or its Chromium is not installed: `{check}` was not tried");
        return;
    }
    let timed = check == "rest";
    let _alone = timed.then(|| TIMED.write().unwrap_or_else(PoisonError::into_inner));
    let _beside = (!timed).then(|| TIMED.read().unwrap_or_else(PoisonError::into_inner));
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/view/browser.js");
    let begin = std::time::Instant::now();
    let out = Command::new("node").arg(script).arg(check).arg(dir.write("job.json", &job.to_string())).output().unwrap();
    let said: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&out.stderr)));
    println!("{check}: {:.0} s, {}", begin.elapsed().as_secs_f64(), said["numbers"]);
    let problems: Vec<&str> = said["problems"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

fn whole(dir: &Dir) -> PathBuf {
    dir.write("whole.html", &WHOLE.1)
}

/// What there is to read about a device whose reports are whole: every line of it, in both languages.
#[test]
fn sheets_are_those_of_the_reports() {
    let dir = Dir::new("sheets");
    let all = data(&WHOLE.1);
    let nets = |n: &Value| all["report"][0]["nets"][n.as_u64().unwrap() as usize]["name"].as_str().unwrap().to_string();
    let eyes: Vec<(String, u32, f64)> = (all["played"]["eyes"].as_array().unwrap().iter())
        .map(|e| (nets(&e["net"]), e["edges"].as_u64().unwrap() as u32, e["bit_seconds"].as_f64().unwrap()))
        .collect();
    assert!(!eyes.is_empty());
    let looks = json!([{ "page": whole(&dir), "wanted": expected::sheets(&WHOLE.0, &eyes) }]);
    browse("sheets", &dir, &json!({ "looks": looks }));
}

#[test]
fn it_speaks_as_the_browser_does() {
    let dir = Dir::new("texts");
    browse("texts", &dir, &json!({ "page": whole(&dir) }));
}

/// At any moment of any run: the clock, the requirements, what it said, what shone and what went wrong.
#[test]
fn a_run_is_played_as_it_was() {
    let dir = Dir::new("moments");
    browse("moments", &dir, &json!({ "page": whole(&dir) }));
}

/// The zoo has every kind of requirement, too, and everything goes wrong in it.
#[test]
fn runs_that_went_wrong_are_played_as_they_were() {
    let dir = Dir::new("moments-of-the-zoo");
    let page = dir.write("zoo.html", &page(&failed().scene()));
    browse("moments", &dir, &json!({ "page": page }));
}

/// The lever of the examples, from its source to the films of both scenarios.
#[test]
fn a_machine_moves() {
    let dir = Dir::new("machine");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever");
    for file in [
        "nihilo.toml",
        "hw/main.nhl",
        "hub/nihilo.toml",
        "hub/hw/main.nhl",
        "hub/fw/main.c",
        "tip/nihilo.toml",
        "tip/hw/main.nhl",
        "tip/fw/main.c",
    ] {
        dir.write(file, &std::fs::read_to_string(source.join(file)).unwrap());
    }
    // Names of people in a page are text and nothing else.
    let hardware = std::fs::read_to_string(source.join("hw/main.nhl")).unwrap();
    let brief = "A lever that says when somebody touches its tip";
    assert!(hardware.contains(brief) && hardware.contains("    expect rest by 2.8s\n"));
    let hardware = hardware.replace(brief, "<b>{{data}}</b></script>");
    // Nobody computes how warm the computer at the other end gets.
    dir.write("hw/main.nhl", &hardware.replace("    expect rest by 2.8s\n", "    expect temperature hub/term 0C..90C\n"));
    let out = Command::new(env!("CARGO_BIN_EXE_nihilo")).args(["--json", "view"]).current_dir(&dir.0).output().unwrap();
    let said: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!((said["ok"].as_bool(), said["result"]["package"].as_bool()), (Some(true), Some(false)), "{said:#}");
    let page = dir.0.join("build/view.html");
    let d = data(&std::fs::read_to_string(&page).unwrap());
    let runs = d["played"]["runs"].as_array().unwrap();
    assert!(runs.len() == 2 && runs.iter().all(|r| r["film"]["tracks"].as_array().is_some_and(|t| !t.is_empty())));
    assert_eq!(d["about"]["brief"], "<b>{{data}}</b></script>");
    // Both links, and the board of its unit on each.
    let boards: Vec<u64> = d["scene"]["boards"].as_array().unwrap().iter().filter_map(|b| b["link"].as_u64()).collect();
    assert_eq!(boards, [0, 1]);
    let runs = json!([
        { "name": "touched", "says": ["tip 7 touched"], "at": 0.0 },
        { "name": "falls", "says": ["temperature hub/term 0C..90C"], "at": 60.0 },
    ]);
    browse("machine", &dir, &json!({ "page": page, "runs": runs }));
}

#[test]
fn waves_and_pictures_are_those_that_were_recorded() {
    let dir = Dir::new("samples");
    let d = &WHOLE.0.design;
    let nodes = || WHOLE.0.runs.iter().map(|r| (&r.scenario, &r.nodes[0]));
    let volts = nodes().flat_map(|(run, n)| {
        n.waves.iter().flat_map(move |w| {
            let id = format!("volts {}", d.nets[w.net].name);
            let one = move |(at, volts, steep)| json!({ "run": run, "id": id, "at": at, "volts": volts, "steep": steep });
            expected::moments(&w.points).into_iter().map(one)
        })
    });
    let films = nodes().flat_map(|(run, n)| {
        n.frames.iter().step_by(2).map(move |f| json!({ "run": run, "id": d.parts[f.part].path, "at": f.at, "pixels": f.pixels }))
    });
    browse("samples", &dir, &json!({ "page": whole(&dir), "volts": volts.collect::<Vec<_>>(), "films": films.collect::<Vec<_>>() }));
}

/// A device that has gone to sleep is not shown asleep.
#[test]
fn a_run_opens_where_something_can_be_seen() {
    let dir = Dir::new("first");
    let mut s = Show::whole(sentinel());
    s.runs.truncate(1);
    let end = s.runs[0].seconds;
    let awake = dir.write("awake.html", &page(&s.scene()));
    let part = s.runs[0].nodes[0].frames[0].part;
    let frame = |at: f64, shade: u8| Frame { part, at, width: 128, height: 64, channels: 1, pixels: base64::encode(&[shade; 128 * 64]) };
    let n = &mut s.runs[0].nodes[0];
    n.frames = vec![frame(0.0, 0), frame(0.2, 90), frame(0.3, 200), frame(0.7, 0)];
    // Its lights do not count either: nobody knows when they were on.
    n.waves.clear();
    let asleep = dir.write("asleep.html", &page(&s.scene()));
    s.runs[0].nodes[0].frames = vec![frame(0.0, 0)];
    let never = dir.write("never.html", &page(&s.scene()));
    browse("first", &dir, &json!({ "opens": [(awake, end), (asleep, 0.3), (never, end)] }));
}

/// The last thing that a display showed.
fn screens(s: &Show) -> Vec<Value> {
    let lit = |f: &&Frame| base64::decode(&f.pixels).unwrap().iter().any(|v| *v > 0);
    let last = s.runs[0].nodes[0].frames.iter().rfind(lit);
    last.map(|f| json!({ "run": s.runs[0].scenario, "at": f.at, "part": f.part, "width": f.width, "height": f.height, "pixels": f.pixels }))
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
    let open = dir.write("open.html", &page(&open_board().scene()));
    browse("rest", &dir, &json!({ "page": whole(&dir), "open": open }));
}

#[test]
fn a_flat_face_has_one_shade() {
    let dir = Dir::new("shades");
    browse("shades", &dir, &json!({ "page": whole(&dir) }));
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
        odd("bare", Show::bare(sentinel()), ""),
        odd("no-layout", Show { layout: None, enclosure: None, physics: None, package: false, ..Show::whole(sentinel()) }, ""),
        odd("no-runs", Show { runs: Vec::new(), attacks: None, plan: None, coverage: None, ..Show::whole(sentinel()) }, ""),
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

type Change = fn(&mut Show);

/// One more situation, of which no run tells.
fn unplayed(s: &mut Show, name: &str) {
    let more = Scenario { name: name.into(), ..s.design.scenarios[0].clone() };
    s.design.scenarios.push(more);
}

/// Whatever does not hold is named and keeps the device from being ordered.
#[test]
fn only_what_holds_is_ready() {
    let told = |change: Change| {
        let mut s = open_board();
        change(&mut s);
        let verdict = data(&page(&s.scene()))["report"][0]["verdict"].clone();
        (verdict["ready"] == true, verdict["broken"].as_array().unwrap().iter().map(|b| b.as_str().unwrap().into()).collect())
    };
    let is = |ready: bool, broken: &[&str]| (ready, broken.iter().map(|b| b.to_string()).collect::<Vec<String>>());
    assert_eq!(told(|_| ()), is(true, &[]));
    // Exactly at the limit is within it.
    assert_eq!(told(|s| s.design.limits.cost_usd = Some(s.cost.as_ref().unwrap().total_usd)), is(true, &[]));
    assert_eq!(told(|s| s.found.push(Diag::error("P001", "two tracks touch"))), is(false, &[]));
    assert_eq!(told(|s| s.package = false), is(false, &[]));
    // However well the others went.
    assert_eq!(told(|s| unplayed(s, "on a hill")), is(false, &[]));
    let cases: [(&str, Change); 7] = [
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
    // Hardly warmer than the room, and too warm for what it is.
    let cool = |s: &mut Show| {
        let t = s.physics.as_mut().unwrap().thermal.as_mut().unwrap();
        t.parts.iter_mut().for_each(|p| (p.junction_c, p.limit_c) = (t.ambient_c + 40.0, Some(t.ambient_c + 100.0)));
        (t.parts[0].junction_c, t.parts[0].limit_c) = (t.ambient_c + 0.2, Some(t.ambient_c - 1.0));
    };
    assert_eq!(told(cool), is(false, &["heat"]));
}

/// A supply that is too low before any copper is in its way has less than no reserve.
#[test]
fn a_reserve_may_be_negative() {
    let spare = |need: Option<f64>| {
        let mut s = open_board();
        for def in &mut s.design.defs {
            for pin in def.pins.iter_mut().filter(|p| p.kind == PinKind::PowerIn) {
                if let (Some(range), Some(volts)) = (&mut pin.operating, need) {
                    (range.min, range.max) = (volts, volts + 1.0);
                }
            }
        }
        let rails = data(&page(&s.scene()))["report"][0]["rails"].clone();
        rails.as_array().unwrap().iter().filter_map(|r| r["spare_volts"].as_f64()).collect::<Vec<_>>()
    };
    assert!(!spare(None).is_empty() && spare(None).iter().all(|v| *v > 0.0), "{:?}", spare(None));
    assert!(!spare(Some(30.0)).is_empty() && spare(Some(30.0)).iter().all(|v| *v < -20.0), "{:?}", spare(Some(30.0)));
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
    physics.edges[0].high_margin_volts = Some(-0.12);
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
    let mut again = everything();
    again.runs.iter_mut().for_each(|r| r.host_seconds *= 7.0);
    again.attacks.as_mut().unwrap().host_seconds = 0.5;
    assert!(page(&again.scene()) == WHOLE.1);
}

#[test]
fn one_small_file() {
    let page = &WHOLE.1;
    println!("{} bytes", page.len());
    assert!(page.len() < 6_000_000, "{}", page.len());
    // Its data, two for a simulation, the program, and the licence of what is in it.
    assert_eq!((page.matches("<script").count(), page.matches("</script>").count()), (SCRIPTS, SCRIPTS));
    // A browser asks nobody for anything, whatever the program in it says; browser.js watches that.
    let rules = page.split_once("Content-Security-Policy\" content=\"").unwrap().1.split_once('"').unwrap().0;
    assert!(rules.contains("default-src 'none'") && rules.contains("connect-src 'none'"), "{rules}");
    // To compile a simulation is allowed, to run a text is not.
    let rules = rules.replace("'wasm-unsafe-eval'", "");
    assert!(!rules.contains("unsafe") && !rules.contains('*') && !rules.contains("http"), "{rules}");
    // The only address in it names a kind of drawing and is never asked for.
    let start = page.find("id=\"data\">").unwrap();
    let end = start + page[start..].find("</script>").unwrap();
    let rest = [&page[..start], &page[end..]].concat();
    for forbidden in ["src=\"http", "url(", "@import", "XMLHttpRequest", "sendBeacon", "eval(", "innerHTML"] {
        assert!(!rest.contains(forbidden), "{forbidden}");
    }
}

/// All scripts of a page, whatever is in them.
const SCRIPTS: usize = 5;

/// Lines rise with their supply. That is no message, and not in the eye.
#[test]
fn eyes_wait_for_the_supply() {
    let net = |s: &Show, name: &str| s.design.net_by_name(name).unwrap();
    let seen = |s: &Show| -> Vec<(u64, u64)> {
        let eyes = data(&page(&s.scene()))["played"]["eyes"].clone();
        eyes.as_array().unwrap().iter().map(|e| (e["net"].as_u64().unwrap(), e["edges"].as_u64().unwrap())).collect()
    };
    let wave = |s: &mut Show, net: NetId, change: fn(&mut Wave)| {
        let waves = s.runs[0].nodes[0].waves.iter_mut();
        waves.filter(|w| w.net == net).for_each(change);
    };
    // The chip that drives the second one is behind a resistor.
    for name in ["BUS_SCL", "link.P2"] {
        let mut s = Show::whole(sentinel());
        s.runs.truncate(1);
        let before = seen(&s);
        let (line, supply) = (net(&s, name), net(&s, "V3V3"));
        wave(&mut s, line, |w| drop(w.points.splice(..1, [(0.0, 0.0), (0.0006, 0.3), (0.0022, 3.1), (0.0028, 3.3)])));
        assert!(before.iter().any(|e| e.0 == line as u64 && e.1 > 100), "{before:?}");
        assert_eq!(seen(&s), before, "{name}");
        // With the supply there from the beginning somebody has pulled the line up.
        wave(&mut s, supply, |w| w.points.iter_mut().take_while(|x| x.0 < 0.01).for_each(|x| x.1 = 3.3));
        let one_more: Vec<(u64, u64)> = before.iter().map(|e| (e.0, e.1 + u64::from(e.0 == line as u64))).collect();
        assert_eq!(seen(&s), one_more, "{name}");
    }
}

/// When the device opens, a button that is pressed through the floor leaves with it.
#[test]
fn plungers_go_with_their_half() {
    let block = |name: &str, from: f64, to: f64| {
        let mut s = Solid::new(name, "#808080");
        s.add(from, to, &[circle((5.0, 5.0), 1.0)]);
        s
    };
    let mut s = open_board();
    s.enclosure = Some(Enclosure {
        base: block("base", -8.0, 0.0),
        lid: block("lid", 0.0, 8.0),
        plungers: vec![block("button-SW1", 2.0, 9.0), block("button-SW2", -8.0, -3.0)],
        screws: Screws { count: 0, thread_mm: 2.5, length_mm: 8.0 },
        doors: vec![block("base-door", -8.0, -6.0), block("lid-door-2", 6.0, 8.0)],
        door_screws: None,
        stand: None,
        notes: Default::default(),
    });
    let page = data(&page(&s.scene()));
    let kinds: Vec<&str> = page["scene"]["models"][0]["items"].as_array().unwrap().iter().map(|i| i["kind"].as_str().unwrap()).collect();
    assert_eq!(
        kinds.iter().filter(|k| **k != "part").collect::<Vec<_>>(),
        [&"board", &"base", &"lid", &"plunger", &"base", &"base", &"lid"]
    );
}

/// A kind of part without its words would be told by the name that the source has for it.
#[test]
fn every_kind_of_part_has_its_words() {
    let source = include_str!("../../nihilo-ir/src/part.rs");
    let kinds = source.split_once("pub enum PartClass {").unwrap().1.split_once("\n}").unwrap().0;
    let kinds: Vec<String> = kinds.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")).map(snake).collect();
    assert!(kinds.len() > 25 && kinds.contains(&"test_point".into()), "{kinds:?}");
    let tables: Vec<&str> = include_str!("../page/report-texts.js")
        .match_indices(" classes: {")
        .map(|(i, m)| i + m.len())
        .map(|i| {
            let rest = &include_str!("../page/report-texts.js")[i..];
            &rest[..rest.find('}').unwrap()]
        })
        .collect();
    assert_eq!(tables.len(), 2);
    for language in tables {
        let without: Vec<&String> = kinds.iter().filter(|k| !language.contains(&format!(" {k}: \""))).collect();
        assert!(without.is_empty(), "{without:?}");
    }
}

/// `TestPoint,` as `test_point`.
fn snake(name: &str) -> String {
    let parts = name.trim_end_matches(',').chars().map(|c| if c.is_uppercase() { format!("_{}", c.to_lowercase()) } else { c.to_string() });
    parts.collect::<String>().trim_start_matches('_').into()
}

/// Of two texts with the same name one would never be seen, in whichever of the two tables they stand.
#[test]
fn every_text_has_a_name_of_its_own() {
    let tables = [include_str!("../page/texts.js"), include_str!("../page/report-texts.js")];
    for language in 0..2 {
        let mut seen = BTreeSet::new();
        for table in tables {
            let text = table.split("\n  zh: {").nth(language).unwrap();
            // Tables within a table have names of their own.
            let mut deep = 0;
            for (i, c) in text.char_indices() {
                match c {
                    '{' if text[..i].ends_with(": ") && !text[i + 1..].starts_with(char::is_alphanumeric) => deep += 1,
                    '}' if deep > 0 && !text[..i].ends_with(|c: char| c.is_alphanumeric()) => deep -= 1,
                    ':' if deep == usize::from(language == 0) && text[i..].starts_with(": \"") => {
                        let name = text[..i].rsplit(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap();
                        assert!(seen.insert(name), "{name}");
                    }
                    _ => {}
                }
            }
        }
        assert!(seen.len() > 200, "{}", seen.len());
    }
}

#[test]
fn texts_cannot_leave_their_place() {
    let show = failed();
    let text = page(&show.scene());
    assert_eq!(text.matches("<script").count(), SCRIPTS);
    let d = data(&text);
    assert_eq!(
        d["report"][0]["found"][0]["help"].as_str(),
        show.found.0.iter().find(|x| x.severity == Severity::Error).unwrap().help.as_deref()
    );
    assert_eq!(d["played"]["runs"][0]["consoles"][0]["text"], show.runs[0].nodes[0].consoles.values().next().unwrap().as_str());
}

/// What the sheets do not show: the runs.
#[test]
fn runs_are_those_of_the_reports() {
    let (show, text) = &*WHOLE;
    let all = data(text);
    let runs = all["played"]["runs"].as_array().unwrap();
    // A scenario with several devices is as many runs.
    let nodes: Vec<(&SimReport, usize)> = show.runs.iter().flat_map(|r| (0..r.nodes.len()).map(move |i| (r, i))).collect();
    assert!(runs.len() == nodes.len() && nodes.len() > show.runs.len());
    for (seen, (r, index)) in runs.iter().zip(nodes) {
        let sc = show.design.scenarios.iter().find(|s| s.name == r.scenario).unwrap();
        let several = r.nodes.len() > 1;
        let name = if several { format!("{}/{}", r.scenario, index + 1) } else { r.scenario.clone() };
        assert_eq!((&seen["name"], &seen["passed"], &seen["seconds"]), (&json!(name), &json!(r.passed), &json!(r.seconds)));
        assert_eq!(seen["ambient_c"], json!(sc.ambient_c));
        let told: Vec<&Value> = seen["events"].as_array().unwrap().iter().map(|e| &e["at"]).collect();
        assert_eq!(json!(told), json!(sc.steps.iter().filter(|s| s.node.is_none_or(|n| n == index)).map(|s| s.at).collect::<Vec<_>>()));
        let mine: Vec<&CheckResult> = r.checks.iter().filter(|c| !several || c.node == index).collect();
        for (p, c) in seen["promises"].as_array().unwrap().iter().zip(&mine) {
            assert_eq!((&p["text"], &p["passed"], &p["measured"]), (&json!(c.text), &json!(c.passed), &json!(c.measured)));
            assert_eq!(p["at"].as_f64(), c.at);
        }
        assert_eq!(seen["promises"].as_array().unwrap().len(), mine.len());
        let n = &r.nodes[index];
        assert_eq!(seen["supply"], json!(n.supply));
        for (x, f) in seen["firmware"].as_array().unwrap().iter().zip(&n.firmware) {
            assert_eq!(
                (&x["of"], &x["busy"], &x["flash_bytes"]),
                (&json!(show.design.parts[f.chip].path), &json!(f.busy), &json!(f.flash_bytes))
            );
        }
        assert_eq!(seen["firmware"].as_array().unwrap().len(), n.firmware.len());
        let faults: Vec<&LogLine> = n.log.iter().filter(|l| l.fault).collect();
        assert_eq!(seen["log"], json!(faults));
        let console = &seen["consoles"][0];
        assert_eq!(console["text"], json!(n.consoles["term"]));
        // Every line has its moment, in order, within the run.
        let at: Vec<f64> = serde_json::from_value(console["at"].clone()).unwrap();
        assert_eq!(at.len(), n.consoles["term"].lines().count());
        assert!(at.windows(2).all(|w| w[0] < w[1]) && at[0] > 0.0 && *at.last().unwrap() < r.seconds);
        assert_eq!(seen["waves"].as_array().unwrap().len(), n.waves.len());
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
         scenario on for 600ms {\n    expect volts V3V3 3.2V..3.4V from 400ms\n}\n";
    dir.write("hw/main.nhl", source);
    let said = nihilo(&dir.0, &["view"]);
    assert_eq!((&said["result"]["page"], &said["result"]["package"]), (&json!("build/view.html"), &json!(false)), "{said:#}");
    let file = dir.0.join("build/view.html");
    let shown = || data(&std::fs::read_to_string(&file).unwrap());
    let d = shown();
    assert_eq!((&d["about"]["name"], &d["about"]["version"], &d["about"]["package"]), (&json!("lamp"), &json!("0.3.0"), &json!(false)));
    assert_eq!(d["report"][0]["verdict"]["ready"], json!(false));
    // The quick stages never try to mistreat it or to test it.
    let missing: Vec<&str> = d["report"][0]["verdict"]["missing"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(["attacks", "plan", "coverage"].iter().all(|m| missing.contains(m)), "{missing:?}");
    assert_eq!(said["result"]["missing"], d["report"][0]["verdict"]["missing"]);
    // Whatever failed is told on the page as well.
    let told: Vec<&str> = d["report"][0]["found"].as_array().unwrap().iter().filter_map(|f| f["code"].as_str()).collect();
    for x in said["diagnostics"].as_array().unwrap().iter().filter(|x| x["severity"] == "error") {
        assert!(told.contains(&x["code"].as_str().unwrap()), "{x}");
    }

    // A device that would destroy itself still shows what there is.
    dir.write("hw/main.nhl", &source.replace("V3V3 -- r: Res(1k) -- d", "V3V3 -- d"));
    let said = nihilo(&dir.0, &["view"]);
    assert_eq!((&said["ok"], &said["result"]["page"]), (&json!(false), &json!("build/view.html")), "{said:#}");
    assert_eq!(shown()["report"][0]["found"][0]["code"], json!("C020"));
    // Where there is none the old page would be taken for new.
    dir.write("hw/main.nhl", &source.replace("V3V3 -- r: Res(1k)", "GND -- V3V3 -- r: Res(1k)"));
    assert_eq!(nihilo(&dir.0, &["view"])["ok"], json!(false));
    assert!(!file.exists());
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
