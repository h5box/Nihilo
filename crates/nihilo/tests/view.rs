//! The page that people see, held against the reports it is made from and opened
//! in a browser. The browser is a referee: where it is not installed, its part of
//! the tests says so and passes.

#[path = "view/expected.rs"]
mod expected;
#[path = "view/scene.rs"]
mod scene;

use nihilo::view::page;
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

/// The zoo has every kind of promise, too.
#[test]
fn numbers_of_the_zoo() {
    let dir = Dir::new("numbers-of-the-zoo");
    let page = dir.write("zoo.html", &page(&Show::whole(device("百宝箱", ZOO)).scene()));
    browse("numbers", &dir, &json!({ "page": page }));
}

#[test]
fn tables_are_those_of_the_reports() {
    let dir = Dir::new("tables");
    browse("tables", &dir, &json!({ "page": whole(&dir), "wanted": expected::tables(&WHOLE.0) }));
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
    let films = data(&std::fs::read_to_string(&page).unwrap());
    assert_eq!(films.as_array().unwrap().len(), 2);
    // Both links, and the board of its unit on each.
    let solids: Vec<&str> = films[1]["links"].as_array().unwrap().iter().filter_map(|l| l["solids"][1]["name"].as_str()).collect();
    assert_eq!(solids, ["hub", "tip"]);
    let says = ["<b>{{data}}</b></script>", "tip 7 touched", "temperature hub/term 0C..90C", "NUMBER=7"];
    browse("machine", &dir, &json!({ "page": page, "says": says, "ends": [0.0, 60.0] }));
}

/// A lamp has no case, no program, and little that one could do to it.
#[test]
fn sentences_fit_a_small_device() {
    let dir = Dir::new("small");
    let mut s = open_board();
    s.attacks.as_mut().unwrap().attacks.truncate(1);
    s.plan.as_mut().unwrap().probes.clear();
    s.physics.as_mut().unwrap().emissions.clear();
    let small = dir.write("small.html", &page(&s.scene()));
    let mut open = open_board();
    unplayed(&mut open, "on a hill");
    unplayed(&mut open, "在海边");
    let source = open.design.part_by_path("host").unwrap();
    let glow = StimulusDef {
        name: "glow".into(),
        default: Quantity::new(0.0, Unit::One),
        range: None,
        bench: None,
        passing: false,
        differs: false,
        instrument: false,
        brief: "light on it, in lux".into(),
        ask: None,
        hand: None,
    };
    let def = open.design.parts[source].def;
    open.design.defs[def].stimuli.push(glow);
    let set = |stimulus: &str, value| Action::Set { part: source, stimulus: stimulus.into(), value, over: 0.0 };
    let steps = [(0.1, "glow", 150.0), (0.2, "volts", 4.5), (0.3, "glow", 0.0)];
    open.design.scenarios[0].steps = steps.map(|(at, name, value)| Step { at, node: None, action: set(name, value) }).into();
    let holey = dir.write("holey.html", &page(&open.scene()));
    s.attacks = None;
    let spared = dir.write("spared.html", &page(&s.scene()));
    s.runs.clear();
    let never_tried = dir.write("never.html", &page(&s.scene()));
    // What a plan can hold besides that of the example. Nobody has thought of the
    // last step yet.
    let plan = json!({
        "steps": [
            { "name": "short", "do": "measure_ohms", "from": 0, "to": 0, "min": 4100.0, "max": 1e9 },
            { "name": "capacitors", "do": "measure_farads", "net": 0, "min": 11.2e-6, "max": 21.6e-6 },
            { "name": "report", "do": "expect", "text": "T={} H={}\tV={} 5\n", "within_seconds": 1.5, "never": ["ERR", "LOW 1"],
              "numbers": [{ "min": -3.25, "max": 35.75 }, { "min": 8, "max": null }, { "min": null, "max": 5.3 }] },
            { "name": "braces", "do": "expect", "text": "{}", "within_seconds": 2.0 },
            { "name": "button", "do": "operator", "prompt": "Press button SW1. Is light D2 lit?", "prompt_zh": "短按按键 SW1。指示灯 D2 是否亮着？" },
            { "name": "smell of smoke", "do": "sniff" },
            { "name": "exact", "do": "measure_volts", "net": 0, "min": 3.3, "max": 3.3 },
        ],
        "seconds": 46.8,
        "notes": [{ "severity": "note", "code": "Q006", "message": "`light` would take 71 s", "place": null, "help": null }],
        "missed": [
            { "kind": "missing", "at": "C1", "and": null, "harmless": false, "why": "14.1 uF is good, too" },
            { "kind": "bridge", "at": "u.1", "and": "u.2", "harmless": true, "why": "nothing is connected there" },
            { "kind": "bridge", "at": "u.3", "and": "u.4", "harmless": true, "why": null },
        ],
    });
    let net = s.design.nets[0].name.clone();
    let looks = json!([
        { "page": small, "locale": "en-US", "wanted": {
            "does": ["Every situation was played through on a simulated copy of the device. Choose one, then move through time and watch."],
            "physics": [
                "Estimate for the warmest room the device is made for, 40 °C, once it has been running for a long time.",
                "Copper is not perfect: on the way to the last chip a little voltage gets lost. \
                 The reserve is what every part on that supply can do without.",
                "No signal switched in any of the situations, so there was nothing to estimate.",
            ],
            "attacks": ["The simulated device was mistreated on purpose, the way it happens in daily life: one attack of one kind."],
            "test": [
                "Every finished board goes through these steps. A board that fails one of them is set aside.",
                "Each possible mistake was built into the simulated device, one at a time, and the test was run on it.",
            ],
            "kinds": [
                "sparks, on the simulated device",
                "sparks and failing power, on the simulated device",
                "sparks, wrong connections, extreme temperatures and more, on the simulated device",
                "on the simulated device",
            ],
            "nameless": [],
            "spaces": ["term never receives ERR", "电脑 never receives ERR"],
            "steps": [
                format!("Without power: measure the resistance from {net} to {net}. It must be at least 4.1 kΩ."),
                format!("Without power: measure the capacitance from {net} to ground. It must be between 11.2 µF and 21.6 µF."),
                "Wait until the device says “T=-3.25 … 35.75 H=≥ 8␉V=≤ 5.3 5␊”, for 1.5 s at most. \
                 Where a range stands, any number within it is right. It must not have said “ERR”, “LOW 1” by then.",
                "Wait until the device says “{}”, for 2 s at most.",
                "A person does this: Press button SW1. Is light D2 lit?",
                "smell of smoke",
                format!("Measure the voltage of {net}. It must be exactly 3.3 V."),
            ],
            "slips": [
                "Every finished board goes through these steps. A board that fails one of them is set aside. A good one takes about 47 s.",
                "Each possible mistake was built into the simulated device, one at a time, and the test was run on it.",
                "What the test leaves out", "Which mistakes it finds", "What would slip through",
                "2 others would slip through, too, but do no harm",
                "a part is missing: C1", "14.1 uF is good, too",
                "two neighbouring joints are connected: u.1 and u.2", "nothing is connected there",
                "two neighbouring joints are connected: u.3 and u.4",
                "Note: `light` would take 71 s",
            ],
            "harmless": [
                "two neighbouring joints are connected: u.3 and u.4",
                "No mistake that does harm slips through.",
                "One other would slip through, too, but does no harm",
            ],
            "situations": ["The device was tried in the one situation above, and in the attacks. In any other situation nobody knows what it does."],
            "marks": ["good", "good"],
        } },
        { "page": small, "locale": "zh-CN", "wanted": {
            "attacks": ["像日常生活中会发生的那样，有意粗暴对待仿真的设备：共 1 类、1 次攻击。"],
            "kinds": [
                "静电，施加在仿真设备上",
                "静电和突然断电，施加在仿真设备上",
                "静电、接错线、极端温度等，施加在仿真设备上",
                "施加在仿真设备上",
            ],
            // A space beside a Latin name, none between Chinese words.
            "spaces": ["term 始终不会收到 ERR", "电脑始终不会收到 ERR"],
            "steps": [
                format!("不通电，测量 {net} 到 {net} 的电阻，必须不低于 4.1 kΩ。"),
                format!("不通电，测量 {net} 对地的电容，必须在 11.2 µF 与 21.6 µF 之间。"),
                "等待设备发出 “T=-3.25 … 35.75 H=≥ 8␉V=≤ 5.3 5␊”，最多 1.5 s。标出范围的地方，数值落在范围之内即可。在此之前不得发出 “ERR”、“LOW 1”。",
                "等待设备发出 “{}”，最多 2 s。",
                "由人来做：短按按键 SW1。指示灯 D2 是否亮着？",
                "smell of smoke",
                format!("测量 {net} 的电压，必须正好为 3.3 V。"),
            ],
            "slips": [
                "每块做好的电路板都要依次完成以下步骤。任何一步不合格，这块板就会被挑出。一块合格的板大约需要 47 s。",
                "把每种可能的错误逐一放进仿真的设备，然后对它进行这套测试。",
                "测试没有做的事", "能查出哪些错误", "查不出来的错误",
                "另有 2 种也查不出，但不影响使用",
                "漏装元件：C1", "14.1 uF is good, too",
                "相邻焊点连在一起：u.1 与 u.2", "nothing is connected there",
                "相邻焊点连在一起：u.3 与 u.4",
                "说明：`light` would take 71 s",
            ],
            "harmless": ["相邻焊点连在一起：u.3 与 u.4", "凡是有害的错误都能查出。", "另有 1 种也查不出，但不影响使用"],
        } },
        { "page": spared, "locale": "en-US", "wanted": {
            "situations": ["The device was tried in the one situation above. In any other situation nobody knows what it does."],
        } },
        { "page": never_tried, "locale": "en-US", "wanted": { "situations": [] } },
        { "page": holey, "locale": "en-US", "wanted": {
            "holes": [
                "Not worked out yet: some of the situations.",
                "in one simulated situation; 2 others could not be simulated",
                "Not simulated: on a hill, 在海边",
                "Not worked out: some of the situations",
            ],
            "marks": ["warning", "good"],
            "events": ["0.10 s", "glow of host goes to 150 light on it, in lux", "0.20 s", "The voltage from host goes to 4.5 V", "0.30 s", "glow of host goes to 0"],
        } },
        { "page": holey, "locale": "zh-CN", "wanted": {
            "holes": ["尚未得出：部分情境的仿真结果。", "在 1 个仿真情境中，另有 2 个未能仿真", "未能仿真：on a hill、在海边", "尚未得出：部分情境的仿真结果"],
            "events": ["0.10 s", "host 的 glow 变为 150light on it, in lux", "0.20 s", "host 提供的电压变为 4.5 V", "0.30 s", "host 的 glow 变为 0"],
        } },
    ]);
    browse("sentences", &dir, &json!({ "looks": looks, "plan": plan }));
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
        n.frames.iter().step_by(2).map(
            move |f| json!({ "run": run, "device": device, "part": f.part, "at": f.at, "pixels": f.pixels, "width": f.width, "height": f.height }),
        )
    });
    let lit = |f: &Value| base64::decode(f["pixels"].as_str().unwrap()).unwrap().iter().any(|v| *v > 0);
    let (films, dark): (Vec<Value>, Vec<Value>) = films.partition(lit);
    assert!(!dark.is_empty());
    browse("samples", &dir, &json!({ "page": whole(&dir), "volts": volts.collect::<Vec<_>>(), "films": films, "dark": dark }));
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
    let open = dir.write("open.html", &page(&open_board().scene()));
    browse("rest", &dir, &json!({ "page": whole(&dir), "open": open }));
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
        let verdict = data(&page(&s.scene()))["verdict"].clone();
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
        let rails = data(&page(&s.scene()))["rails"].clone();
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
    let net = |s: &Show, name: &str| s.design.net_by_name(name).unwrap();
    let seen = |s: &Show| -> Vec<(u64, u64)> {
        let eyes = data(&page(&s.scene()))["signals"]["eyes"].clone();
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
        notes: Default::default(),
    });
    let page = data(&page(&s.scene()));
    let kinds: Vec<&str> = page["model"]["items"].as_array().unwrap().iter().map(|i| i["kind"].as_str().unwrap()).collect();
    assert_eq!(
        kinds.iter().filter(|k| **k != "part").collect::<Vec<_>>(),
        [&"board", &"base", &"lid", &"plunger", &"base", &"base", &"lid"]
    );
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
         scenario on for 600ms {\n    expect volts V3V3 3.2V..3.4V from 400ms\n}\n";
    dir.write("hw/main.nhl", source);
    let said = nihilo(&dir.0, &["view"]);
    assert_eq!((&said["result"]["page"], &said["result"]["package"]), (&json!("build/view.html"), &json!(false)), "{said:#}");
    let file = dir.0.join("build/view.html");
    let shown = || data(&std::fs::read_to_string(&file).unwrap());
    let d = shown();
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

    // A device that would destroy itself still shows what there is.
    dir.write("hw/main.nhl", &source.replace("V3V3 -- r: Res(1k) -- d", "V3V3 -- d"));
    let said = nihilo(&dir.0, &["view"]);
    assert_eq!((&said["ok"], &said["result"]["page"]), (&json!(false), &json!("build/view.html")), "{said:#}");
    assert_eq!(shown()["found"][0]["code"], json!("C020"));
    // Where there is none the old page would be taken for new.
    dir.write("hw/main.nhl", &source.replace("V3V3 -- r: Res(1k)", "GND -- V3V3 -- r: Res(1k)"));
    assert_eq!(nihilo(&dir.0, &["view"])["ok"], json!(false));
    assert!(!file.exists());
}

#[test]
fn a_machine_page_dresses_solid_links_once() {
    fn copy_tree(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().map(Result::unwrap) {
            if entry.file_name() == "build" {
                continue;
            }
            let dst = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_tree(&entry.path(), &dst);
            } else {
                std::fs::copy(entry.path(), dst).unwrap();
            }
        }
    }
    let dir = Dir::new("machine-dressed");
    let lever = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever");
    copy_tree(&lever, &dir.0);
    let main = dir.0.join("hw/main.nhl");
    let src = std::fs::read_to_string(&main).unwrap();
    let solid = "solid ArmBar {\n    material \"6061\"\n    color \"#c04020\"\n    box bar from -10mm -6mm 0mm to 10mm 6mm 200mm\n}\n\n";
    let patched = format!(
        "{solid}{}",
        src.replace(
            "box 20mm x 12mm x 200mm\n        material aluminium",
            "body ArmBar\n        mass 130g; centre 0mm 0mm 100mm; inertia 4.3e-4kgm2 4.3e-4kgm2 1e-5kgm2"
        )
    );
    std::fs::write(&main, patched).unwrap();

    let said = nihilo(&dir.0, &["view"]);
    assert_eq!(said["ok"], json!(true), "{said:#}");
    let html = std::fs::read_to_string(dir.0.join("build/view.html")).unwrap();
    let d = data(&html);
    let films = d.as_array().unwrap_or_else(|| panic!("expected film array in machine page data: {d}"));
    assert_eq!(films.len(), 2, "lever has two scenarios");
    let arm = films[0]["links"].as_array().unwrap().iter().find(|l| l["name"] == "arm").unwrap();
    let arm_skins = arm["skins"].as_array().unwrap();
    // Solid body + mounted tip PCB board.
    assert_eq!(arm_skins.len(), 2, "arm should have solid skin + board skin: {arm_skins:#?}");
    assert_eq!(arm_skins[0]["colour"], json!("#c04020"));
    assert!(!arm_skins[0]["triangles"].as_array().unwrap().is_empty());
    // Skins must not be duplicated inside subsequent films.
    for film in &films[1..] {
        for link in film["links"].as_array().unwrap() {
            assert!(link["skins"].as_array().unwrap().is_empty(), "link skins must be stored once per page, not per film");
        }
    }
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
