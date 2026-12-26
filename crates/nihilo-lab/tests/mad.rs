//! Emergency stops against firmware that has gone mad: two small boards, a button on one that opens the line which
//! holds a switch on the other on, and what a pin can do past it.

use nihilo_ir::{Diag, RedteamReport, Severity, Verdict};
use nihilo_lab::{RedteamOptions, Watch, assault};
use nihilo_lang::{Found, Project, compile_machine};
use nihilo_native::Stand;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const PARTS: &str = r#"package "1.0.0"
brief "A plug and a button that opens"
part Plug {
    class connector
    pin 1 V passive
    pin 2 L passive
    pin 3 K passive
    pin 4 G passive
    footprint "P" {
        pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm
        pad 3 circle 1mm x 1mm at 4mm 0mm; pad 4 circle 1mm x 1mm at 6mm 0mm
    }
}
part Mushroom {
    class switch
    pin 1 A passive
    pin 2 B passive
    through A B
    stimulus pressed 0 0..1 "a hand"
    model { switch nc A B closed 1 }
    behavior "nc.c" { symbol nc_model }
    footprint "F" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm }
}
"#;
const MODEL: &str = r#"#include "nh_model.h"
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    if (index == STIM_PRESSED)
        nh_tune(p, ELEM_NC_CLOSED, value < 0.5);
}
const nh_model nc_model = {.name = "nc", .stimulus = stimulus};
"#;

fn attacked(root: &Path, only: &[&str]) -> RedteamReport {
    let Ok(Found::Machine(p)) = Found::load(root) else { panic!("this is a machine") };
    let c = compile_machine(&p);
    let wrong: Vec<_> = c.devices.iter().flat_map(|u| &u.compiled.diags.0).chain(&c.diags.0).filter(|d| d.is_error()).collect();
    let m = c.machine.as_ref().unwrap_or_else(|| panic!("{wrong:#?}"));
    let projects: Vec<&Project> = c.devices.iter().map(|u| &u.project).collect();
    let stand = Stand::build(m, root, &projects).unwrap_or_else(|e| panic!("{e:#?}"));
    let options = RedteamOptions { seed: 1, only: only.iter().map(|s| s.to_string()).collect() };
    let cancel = AtomicBool::new(false);
    let started = std::time::Instant::now();
    let report = assault(&stand, &options, &mut Watch { progress: &mut |_| {}, cancel: &cancel }).unwrap_or_else(|e| panic!("{e:#?}"));
    for a in &report.attacks {
        println!("{}: {:?}, {:.3} s in {:.1} s", a.name, a.verdict, report.seconds, started.elapsed().as_secs_f64());
        a.findings.iter().for_each(|f| println!("    {} {}", f.code, f.message));
    }
    report
}

/// The board has `OUT` behind a P channel that an N channel turns on; `more` is what else hangs at the gate of that.
fn machine(name: &str, more: &str, listens: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("mad-{name}"));
    let write = |path: &str, text: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    write("nihilo.toml", "[machine]\nname = \"m\"\n");
    write(
        "hw/main.nhl",
        "use board panel
machine M {
    b: Board
    p: Panel
    cable lead from p/out to b/plug {
        length 300mm; gauge 24
        wire V to V
        wire L to L
        wire K to K
        wire G to G
    }
    stop halt { press p/stop; cuts b/OUT ..1V; within 50ms }
}
",
    );
    let board = format!(
        "use test/parts, passive, passive/electrolytic, mcu/ch32v003, transistor/ao3400a, transistor/ao3401a, diode/1n4148w
device Board {{
    net V5 5V
    net OUT 5V
    net GND ground
    plug: Plug; plug.V -- V5; plug.G -- GND
    mcu: Ch32v003; mcu.VDD -- V5; mcu.VSS -- GND
    q1: Ao3401a; q1.S -- V5; q1.D -- OUT
    V5 -- r1: Res(10k) -- q1.G
    q2: Ao3400a; q2.D -- q1.G; q2.S -- GND
    // The line goes to the button and comes back.
    mcu.out(on) -- r2: Res(1k) -- plug.L
    plug.K -- q2.G; q2.G -- r3: Res(100k) -- GND
    OUT -- load: Res(1k) -- GND
    {more}
}}
"
    );
    let panel = format!(
        "use test/parts, passive, mcu/ch32v003, world/bench-supply
device Panel {{
    net V5 5V
    net GND ground
    out: Plug; out.V -- V5; out.G -- GND
    harness {{ main: BenchSupply; main.P -- V5; main.N -- GND }}
    mcu: Ch32v003; mcu.VDD -- V5; mcu.VSS -- GND
    out.L -- stop: Mushroom -- out.K
    mcu.in(pressed) -- r1: Res(10k) -- out.{listens}
    mcu.out(lamp) -- r2: Res(1k) -- GND
}}
"
    );
    for (place, text) in [("board", &board), ("panel", &panel)] {
        write(&format!("{place}/nihilo.toml"), &format!("[device]\nname = \"{place}\"\n"));
        write(&format!("{place}/hw/main.nhl"), text);
        write(&format!("{place}/packages/test/parts/package.nhl"), PARTS);
        write(&format!("{place}/packages/test/parts/nc.c"), MODEL);
    }
    root
}

/// What is said of each net.
fn halt(r: &RedteamReport) -> (Verdict, Vec<&Diag>) {
    let [a] = &r.attacks[..] else { panic!("{:#?}", r.attacks) };
    assert_eq!(a.name, "mad halt");
    assert!(a.findings.iter().all(|f| f.code == "J025"), "{:#?}", a.findings);
    (a.verdict, a.findings.iter().collect())
}

#[test]
fn a_line_that_the_button_opens() {
    let r = attacked(&machine("good", "", "L"), &[]);
    let (verdict, said) = halt(&r);
    assert_eq!((verdict, said.len(), said[0].severity), (Verdict::Unharmed, 1, Severity::Note));
    let tried = ", tried with the pins of all controllers gone mad for ";
    assert!(said[0].message.contains(tried) && said[0].message.contains(" patterns, those at rest held for 2ms"), "{}", said[0].message);
    assert!(said[0].data["high"].as_f64().unwrap() < 0.05 && said[0].data["before"][1].as_f64().unwrap() > 4.9);
}

/// The contact in the line: a pin has to be high again. With a pull-up there: it comes back alone. And a switch that holds
/// itself on through the button stays off.
#[test]
fn a_button_that_is_let_go_of() {
    let told = |root: &Path| {
        let r = attacked(root, &[]);
        let (verdict, said) = halt(&r);
        assert_eq!(verdict, Verdict::Unharmed, "{}", said[0].message);
        (said[0].data["let_go"].as_str().unwrap().to_string(), said[0].message.clone())
    };
    let (what, message) = told(&machine("line", "", "L"));
    assert_eq!(what, "comes back if firmware wants it");
    assert!(message.ends_with("; once the button is let go of, it comes back if firmware wants it"), "{message}");
    // A pull-up at the far end of the line does what the pin did.
    assert_eq!(told(&machine("pulled", "V5 -- r8: Res(1k) -- plug.L", "L")).0, "comes back by itself");
    // What is switched on feeds the line itself. The kick of a capacitor starts it when the supply comes, and nothing after that.
    let root = machine("holds", "V5 -- c9: Cap(100nF) -- q2.G", "L");
    let board = root.join("board/hw/main.nhl");
    let text = std::fs::read_to_string(&board).unwrap();
    assert!(text.contains("mcu.out(on) -- r2"));
    std::fs::write(&board, text.replace("mcu.out(on) -- r2", "OUT -- r2")).unwrap();
    let (what, message) = told(&root);
    assert_eq!(what, "stays off", "{message}");
    assert!(message.ends_with("it stays off"), "{message}");
}

/// 10k from a pin of the other board that is meant to see whether the button is pressed, against 100k that hold the gate.
#[test]
fn a_pin_that_only_listens() {
    let r = attacked(&machine("listens", "", "K"), &[]);
    let (verdict, said) = halt(&r);
    assert_eq!((verdict, said[0].severity), (Verdict::Damaged, Severity::Error));
    assert!(said[0].message.contains("it takes p/mcu.PC1 high with all other pins low"), "{}", said[0].message);
}

/// The pin puts the board across its supply, so both controllers start again and again. The others still get their turn.
/// When the short opens, the inductance of the cable lifts the supply for microseconds, and the P channel with 10k at its gate
/// follows.
#[test]
fn a_pin_that_shorts_the_supply() {
    let short = "q3: Ao3400a; q3.D -- V5; q3.S -- GND; mcu.out(crowbar) -- q3.G; q3.G -- r9: Res(100k) -- GND";
    let (good, r) = (attacked(&machine("short", short, "L"), &[]), attacked(&machine("short-listens", short, "K"), &[]));
    let (verdict, said) = halt(&good);
    assert_eq!((verdict, said[0].severity), (Verdict::Recovered, Severity::Warning));
    assert!(said[0].message.starts_with("b/OUT jumps to 1"), "{}", said[0].message);
    // Measured in pieces of 2.5 us, each of which counts whole.
    let number = |of: &str| said[0].data["jolt"][of].as_f64().unwrap();
    assert!(number("longest") <= 10e-6 && number("share") <= 0.001, "{}", said[0].message);
    let (verdict, said) = halt(&r);
    assert!(verdict == Verdict::Damaged && said[0].message.contains("p/mcu.PC1 high"), "{}", said[0].message);
}

/// Past the button through 10k and 5.1k with a capacitor: 1.7 V of the 5 V of a pin once it is full, and half of that while the
/// pin toggles. A second pin empties it, so nothing opens unless the first is high alone, and for longer than the 3.4 ms of
/// `1uF`. With `470uF` it takes seconds, which nobody waits for, and that is said.
#[test]
fn a_gate_that_fills_slowly() {
    let more = |c: &str| {
        format!(
            "q3: Ao3400a; q3.D -- q1.G; q3.S -- GND
    mcu.out(hold) -- r8: Res(10k) -- SLOW; SLOW -- q3.G; SLOW -- r9: Res(5.1k) -- GND; SLOW -- c1: {c} -- GND
    q4: Ao3400a; q4.D -- SLOW; q4.S -- GND; mcu.out(clamp) -- q4.G; q4.G -- r7: Res(100k) -- GND"
        )
    };
    let of = |name: &str, c: &str| {
        let root = machine(name, &more(c), "L");
        let board = root.join("board/hw/main.nhl");
        let text = std::fs::read_to_string(&board).unwrap();
        std::fs::write(&board, text.replace("net OUT 5V", "net OUT 5V\n    net SLOW")).unwrap();
        attacked(&root, &[])
    };
    let r = of("fills", "Cap(1uF)");
    let (verdict, said) = halt(&r);
    assert_eq!((verdict, said[0].severity), (Verdict::Damaged, Severity::Error), "{}", said[0].message);
    assert!(said[0].message.contains(" high with all other pins low"), "{}", said[0].message);
    let r = of("fills-for-seconds", "Bulk470u25");
    let (_, said) = halt(&r);
    assert!(!said[0].is_error(), "{}", said[0].message);
    assert!(said[0].message.contains("b/SLOW still moved after 500ms"), "{}", said[0].message);
}

/// Without the 100k at its gate the switch of the good machine has nothing that turns it off but leaks.
#[test]
fn a_gate_in_the_air() {
    let root = machine("air", "", "L");
    let board = root.join("board/hw/main.nhl");
    let text = std::fs::read_to_string(&board).unwrap();
    assert!(text.contains("; q2.G -- r3: Res(100k) -- GND"));
    std::fs::write(&board, text.replace("; q2.G -- r3: Res(100k) -- GND", "")).unwrap();
    let r = attacked(&root, &[]);
    let (verdict, said) = halt(&r);
    assert_eq!((verdict, said[0].severity), (Verdict::Recovered, Severity::Warning), "{}", said[0].message);
    assert!(said[0].message.contains("if the gate of b/q2 keeps the charge that it had"), "{}", said[0].message);
}

/// 377 ohm beside the switch, 100 ohm and the 1k of the board behind it: 0.97 V of 5 V, 1.06 V of 5.5 V, and 1 V is allowed.
#[test]
fn a_supply_that_gives_a_tenth_more() {
    let r = attacked(&machine("more", "V5 -- r8: Res(330ohm) -- r7: Res(47ohm) -- OUT; OUT -- r9: Res(100ohm) -- GND", "L"), &[]);
    let (verdict, said) = halt(&r);
    assert!(verdict == Verdict::Damaged && said[0].message.contains("with 10 % more from every supply"), "{}", said[0].message);
    let r = attacked(&machine("less", "V5 -- r8: Res(470ohm) -- OUT; OUT -- r9: Res(100ohm) -- GND", "L"), &[]);
    let (verdict, said) = halt(&r);
    assert_eq!(verdict, Verdict::Unharmed, "{}", said[0].message);
}

/// Behind a diode and with nothing that draws from it, 100 nF stay full for longer than anybody waits. No pin has a part in that.
#[test]
fn a_net_that_keeps_its_charge() {
    let root = machine("charge", "OUT -- d1: Diode4148 -- KEPT; KEPT -- c1: Cap(100nF) -- GND", "L");
    let change = |file: &str, from: &str, to: &str| {
        let file = root.join(file);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains(from));
        std::fs::write(&file, text.replace(from, to)).unwrap();
    };
    change("hw/main.nhl", "cuts b/OUT ..1V;", "cuts b/KEPT ..1V;");
    change("board/hw/main.nhl", "net OUT 5V", "net OUT 5V\n    net KEPT");
    let r = attacked(&root, &[]);
    let (verdict, said) = halt(&r);
    assert_eq!((verdict, said[0].severity), (Verdict::Recovered, Severity::Warning), "{}", said[0].message);
    assert!(said[0].message.contains("but not with 10kΩ to ground on it"), "{}", said[0].message);
}

/// 470 uF behind the switch and 1k beside them: half a second, and the stop allows 50 ms.
#[test]
fn a_capacitor_that_empties_slowly() {
    let r = attacked(&machine("slow", "OUT -- c1: Bulk470u25 -- GND", "L"), &[]);
    let (verdict, said) = halt(&r);
    assert!(verdict == Verdict::Damaged && said[0].message.contains("it falls: capacitors empty more slowly"), "{}", said[0].message);
}

/// A gate behind 15 ms: a pin that is high for 2 ms does nothing to it, and one that toggles leaves it at half the voltage.
#[test]
fn a_gate_that_follows_slowly() {
    let slow = "q3: Ao3400a; q3.D -- q1.G; q3.S -- GND
    mcu.out(slow) -- rs: Res(10k) -- q3.G; q3.G -- rd: Res(4.7k) -- GND; q3.G -- cs: Cap(4.7uF) -- GND";
    let r = attacked(&machine("follows", slow, "L"), &[]);
    let (verdict, said) = halt(&r);
    assert!(verdict == Verdict::Damaged && said[0].message.contains("still gets"), "{}", said[0].message);
    // The highest of the net, not its mean: supply, cable and switch take 2 mV of the 5 V, a gate that moves adds some.
    let highest = said[0].data["high"].as_f64().unwrap();
    assert!((highest - 5.0).abs() < 0.015, "{highest}");
}

/// A net that swings to both sides alike is zero on average, and yet no moment is without voltage.
#[test]
fn a_swing_around_zero() {
    let beat = "mcu.out(beat) -- c1: Cap(100nF) -- SWING; SWING -- r9: Res(100k) -- GND";
    let root = machine("swing", beat, "L");
    let change = |file: &str, from: &str, to: &str| {
        let file = root.join(file);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains(from));
        std::fs::write(&file, text.replace(from, to)).unwrap();
    };
    change("hw/main.nhl", "cuts b/OUT ..1V;", "cuts b/OUT ..1V; cuts b/SWING -2V..2V;");
    change("board/hw/main.nhl", "net OUT 5V", "net OUT 5V\n    net SWING");
    let r = attacked(&root, &[]);
    let (verdict, said) = halt(&r);
    assert!(verdict == Verdict::Damaged && said[1].severity == Severity::Error, "{}", said[1].message);
}

/// A pin, 100 nF, two diodes and the gate behind the button, and what ngspice makes of the same.
#[test]
fn a_pump_past_the_button() {
    let pump = "mcu.out(beat) -- c1: Cap(100nF) -- d1: Diode4148; d1.K -- q2.G; GND -- d2: Diode4148 -- c1.B";
    let root = machine("pump", pump, "L");
    let change = |file: &str, pairs: &[(&str, &str)]| {
        let file = root.join(file);
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, pairs.iter().fold(text, |t, (from, to)| t.replace(from, to))).unwrap();
    };
    change("hw/main.nhl", &[("cuts b/OUT ..1V;", "cuts b/OUT ..1V; cuts b/GATE ..0.4V;")]);
    change("board/hw/main.nhl", &[("q2.G", "GATE"), ("q2.D --", "q2.G -- GATE; q2.D --"), ("net OUT 5V", "net OUT 5V\n    net GATE")]);
    let r = attacked(&root, &[]);
    let (verdict, said) = halt(&r);
    assert!(verdict == Verdict::Damaged && said[0].message.contains("it takes b/mcu.PC0 "), "{}", said[0].message);
    let volts = |i: usize| said[i].data["high"].as_f64().unwrap();
    assert!(volts(0) > 4.9, "{}", volts(0));

    let netlist = "a pump past the button
.model d4148 d is=1.06e-8 n=1.997 rs=1.076 cjo=0.78p bv=90
* The patterns from the pull-up on, 2 ms each: pulled up, low, high, 25 kHz.
.model pulled sw vt=0.5 ron=45k roff=1g
.model driven sw vt=0.5 ron=40 roff=1g
vdd vdd 0 5
v1 on1 0 pwl(0 1 2m 1 2.0001m 0)
v2 on2 0 pwl(0 0 2m 0 2.0001m 1)
s1 vdd p on1 0 pulled
v3 up 0 pwl(0 0 4m 0 4.0001m 5 6m 5 6.0001m 0)
v4 pin up pulse(0 5 6.001m 20n 20n 20u 40u)
s2 pin p on2 0 driven
c1 p a 100n
d1 a gate d4148
d2 0 a d4148
r3 gate 0 100k
cg gate 0 800p
.tran 0.2u 20m 0 0.2u uic
.meas tran most max v(gate)
.end
";
    let path = root.join("truth.cir");
    std::fs::write(&path, netlist).unwrap();
    let Ok(out) = Command::new("ngspice").arg("-b").arg(&path).output() else {
        eprintln!("ngspice is not installed: the pump is not compared with it");
        return;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    let theirs =
        text.lines().find_map(|l| l.strip_prefix("most")?.trim().strip_prefix('=')?.split_whitespace().next()?.parse::<f64>().ok());
    let theirs = theirs.unwrap_or_else(|| panic!("{text}"));
    println!("{} V at the gate here, {theirs} V there", volts(1));
    assert!((volts(1) - theirs).abs() < 0.02 * theirs, "{} against {theirs}", volts(1));
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().map(|e| e.unwrap()) {
        let to = to.join(e.file_name());
        if e.path().is_dir() { copy(&e.path(), &to) } else { std::fs::copy(e.path(), to).map(|_| ()).unwrap() }
    }
}

/// Machines of a reader who tried to fool the search behind a stop, each with what ngspice found. What is said here is found by
/// running them; most have no controller at all, and what goes on without its button has its reason in the circuit alone.
#[test]
fn machines_of_another_reader() {
    // Alive, and nobody sees it here: a chip without a model, two boards without a common ground.
    // A chip whose package has no program, so that it never begins. And a gate that has less than its datasheet asks for: its model works on.
    // And a chip that gets its supply only by the body diode of a regulator: the diode is in the circuit, for the document
    // names it, but nobody promises a supply by it.
    let unseen = ["chip-without-a-model", "no-ground-wire", "supply-hoped-for-through-a-regulator"];
    let unsolved = ["boost-converter-with-a-shunt"];
    let cases = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nihilo-check/tests/stop-cases");
    let mut all: Vec<_> = std::fs::read_dir(cases).unwrap().map(|e| e.unwrap().path()).collect();
    all.sort();
    let (next, wrong) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    let one = |dir: &Path| {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let to = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("mad-case-{name}"));
        copy(dir, &to);
        let r = attacked(&to, &["mad"]);
        // The simulator gives up at a coil that rings without end, and says so.
        if unsolved.contains(&name.as_str()) {
            if (r.attacks[0].verdict, r.attacks[0].findings[0].code.as_str()) != (Verdict::Unknown, "R007") {
                wrong.lock().unwrap().push(format!("{name} is solved now"));
            }
            return;
        }
        let (verdict, said) = halt(&r);
        let alive = std::fs::read_to_string(dir.join("case.txt")).unwrap().contains("kind = proof") && !unseen.contains(&name.as_str());
        if verdict != if alive { Verdict::Damaged } else { Verdict::Unharmed } {
            wrong.lock().unwrap().push(format!("{name}: {}", said[0].message));
        }
    };
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some(dir) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    one(dir);
                }
            });
        }
    });
    let wrong = wrong.into_inner().unwrap();
    assert!(wrong.is_empty() && all.len() == 74, "{wrong:#?} of {}", all.len());
}
