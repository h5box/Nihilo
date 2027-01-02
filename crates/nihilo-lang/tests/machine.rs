//! Machines from their source, with two devices of made-up parts.

use nihilo_ir::machine::*;
use nihilo_ir::{Action, Diag, Expectation, Range};
use nihilo_lang::{CompiledMachine, Found, compile_machine};
use std::path::{Path, PathBuf};

const HUB: &str = "use a/parts\ndevice Hub {\nnet V 12V\nnet GND ground\nharness { b: Bench\nb.P -- V\nb.N -- GND }\nout: Plug\nout.V -- V\nout.G -- GND\n\
                   out.D -- r: Res(1k) -- GND\nkey: Key\nkey.A -- V\nkey.B -- s: Res(1k) -- GND\n}\n";
const DRIVE: &str = "use a/parts\ndevice Drive {\nnet V 12V\nnet GND ground\nharness { b: Bench\nb.P -- V\nb.N -- GND }\nin: Plug\nin.V -- V\n\
                     in.G -- GND\nin.D -- r: Res(1k) -- GND\nmotor: Motor\nmotor.A -- V\nmotor.B -- GND\n}\n";
const PARTS: &str = "package \"1.0.0\"\n\
    part Bench { class harness; pin 1 P power-out; pin 2 N ground; stimulus volts 12V 0V..30V \"supply\"; model { supply s P N volts volts } }\n\
    part Plug { class connector; pin 1 V passive max 3A; pin 2 D passive max 3A; pin 3 G passive max 3A; pin M1 TAB no-connect\nfootprint \"P\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm; pad M1 circle 1mm x 1mm at 6mm 0mm } }\n\
    part Key { class switch; pin 1 A passive; pin 2 B passive; stimulus pressed 0 0..1 \"a finger\"; model { switch s A B }\nfootprint \"K\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n\
    part Motor { class other; pin 1 A passive; pin 2 B passive; pin 3 SHAFT passive\nport shaft SHAFT { shaft SHAFT }\nfootprint \"M\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n";

const HEAD: &str = "use hub drives/one\n";
const ARM: &str = "link base { box 100mm x 100mm x 50mm; material steel }\nlink arm { box 20mm x 20mm x 200mm; material aluminium }\n\
    joint turn from base to arm { hinge y; at 0mm 0mm 50mm; range -90deg..90deg; drive m/motor.SHAFT ratio 15 zero -3deg efficiency 90% stiffness 500Nm/rad backlash 0.2deg; safe brake; speed 60rpm; torque 20Nm; friction 0.1Nm; damping 0.01Nms/rad }\n\
    hub: Hub\nm: Drive { on base at 0mm 0mm 10mm turn z 90deg; mass 200g; without b }\n\
    cable bus from hub/out to m/in { length 1000mm; section 0.5mm2; over turn; over turn }\n\
    stop off { press hub/key; cuts m/V ..1V; within 50ms }\n";

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn project(name: &str) -> Dir {
    let dir = Dir(std::env::temp_dir().join(format!("nihilo-machine-{name}-{}", std::process::id())));
    let write = |path: &str, text: &str| {
        let path = dir.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("nihilo.toml", "[machine]\nname = \"arm\"\n");
    write("hw/main.nhl", "");
    for (place, text) in [("hub", HUB), ("drives/one", DRIVE)] {
        write(&format!("{place}/nihilo.toml"), &format!("[device]\nname = \"{}\"\n", place.replace('/', "-")));
        write(&format!("{place}/hw/main.nhl"), text);
        write(&format!("{place}/packages/a/parts/package.nhl"), PARTS);
    }
    dir
}

fn compiled(dir: &Path, source: &str) -> CompiledMachine {
    let Ok(Found::Machine(mut p)) = Found::load(dir) else { panic!("this is a machine") };
    p.overlay.insert("hw/main.nhl".into(), source.into());
    compile_machine(&p)
}

fn whole(body: &str, after: &str) -> String {
    format!("{HEAD}machine Arm {{\n{body}}}\n{after}")
}

fn machine(dir: &Path, source: &str) -> Machine {
    let c = compiled(dir, source);
    let of_devices: Vec<Diag> = c.devices.iter().flat_map(|u| u.compiled.diags.0.iter().filter(|d| d.is_error()).cloned()).collect();
    c.machine.unwrap_or_else(|| panic!("{:#?}\n{of_devices:#?}", c.diags.0))
}

/// Code, message and advice of all errors: one, if the source has one mistake.
fn error(dir: &Path, source: &str) -> String {
    let c = compiled(dir, source);
    let all: Vec<&Diag> = c.diags.0.iter().filter(|d| d.is_error()).collect();
    assert!(all.is_empty() == c.machine.is_some() && all.iter().all(|d| d.span.is_some()), "{all:?}");
    let said: Vec<String> = all.iter().map(|d| format!("{} {}; {}", d.code, d.message, d.help.as_deref().unwrap_or(""))).collect();
    said.join("\n")
}

/// All that is not said in one line as it should be.
fn compare(all: &[(String, String, &str)]) {
    let wrong = all.iter().filter(|(_, said, says)| said.lines().count() != 1 || !said.contains(says));
    let wrong: String = wrong.map(|(what, said, says)| format!("\n{what}\n  said: {said}\n  says: {says}\n")).collect();
    assert!(wrong.is_empty(), "{wrong}");
}

/// Times in the block of a moment count from there.
#[test]
fn promises_after_something() {
    let dir = project("after");
    let m = machine(
        &dir.0,
        &whole(
            ARM,
            "scenario s for 3s {\nat 1s {\n press hub/key\n expect angle turn -10deg..10deg by 500ms\n expect speed turn ..60rpm from 1s\n \
             expect height arm 0mm.. by 1s\n expect volts m/V 11V..13V to 1s\n expect rest by 1.5s\n}\n}\n",
        ),
    );
    let s = &m.scenarios[0];
    assert_eq!(s.steps.len(), 1);
    assert!(matches!(s.expects[0].check, MachineExpectation::MotionBy { from: 1.0, by: 1.5, .. }));
    assert_eq!(s.expects[0].text, "expect angle turn -10deg..10deg by 500ms after 1s");
    assert_eq!(s.expects[1].check.window(), Some((2.0, 3.0)));
    assert!(matches!(s.expects[2].check, MachineExpectation::StandsBy { from: 1.0, by: 2.0, .. }));
    assert_eq!(s.expects[3].check.window(), Some((1.0, 2.0)));
    assert_eq!(s.expects[4].check, MachineExpectation::Rest { joint: None, by: 2.5 });
}

#[test]
fn a_whole_machine() {
    let dir = project("whole");
    let after = "scenario swing for 2s {\nambient 30C\npose turn 45deg\npress hub/key for 10ms\nat 1s { block turn for 100ms; load turn -2Nm }\n\
        at 500ms push arm 0N 0N -20N at 0mm 0mm 200mm for 300ms\nat 1.5s cut bus.D for 20ms\nat 1.6s cut bus\nat 1.7s stop off\n\
        at 1.8s release turn\nexpect angle turn -10deg..10deg by 1s\nexpect speed turn ..60rpm\nexpect torque turn -5Nm..5Nm from 1s to 1.5s\n\
        expect temperature m/motor ..90C\nexpect volts m/V 11V..13V to 1s\nexpect rest turn by 1.9s\nexpect rest by 1.95s\nexpect rest from 1.96s\n}\n";
    // Statements may come in any order.
    let reversed: Vec<&str> = ARM.lines().rev().collect();
    let m = machine(&dir.0, &whole(ARM, after));
    let r = machine(&dir.0, &whole(&(reversed.join("\n") + "\n"), ""));
    assert_eq!((r.joints[0].parent, r.links.len(), r.cables[0].wires.len()), (1, 2, 3));
    assert_eq!(m.base(), Some(0));

    let j = &m.joints[0];
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9 * b.abs().max(1e-3), "{a} is not {b}");
    near(j.range.max, std::f64::consts::FRAC_PI_2);
    near(j.max_speed.unwrap(), std::f64::consts::TAU);
    let d = j.drive.as_ref().unwrap();
    near(d.backlash, 0.2f64.to_radians());
    near(d.zero, -3f64.to_radians());
    assert_eq!((d.ratio, d.efficiency, d.stiffness, j.safe, j.axis), (15.0, 0.9, Some(500.0), Safe::Brake, [0.0, 1.0, 0.0]));
    assert_eq!((m.units[1].name.as_str(), m.design(1).def(d.part).pins[d.pin].name.as_str()), ("m", "SHAFT"));

    // 20 x 20 x 200 mm of aluminium, 2.7 g/cm3; about its middle m (a2 + b2) / 12.
    let arm = &m.links[1];
    near(arm.mass_kg, 0.216);
    near(arm.inertia[0], 0.216 * (0.02f64.powi(2) + 0.2f64.powi(2)) / 12.0);
    near(arm.centre_mm[2], 100.0);
    // 5 kg of steel are 3.925 here, and the drive on it.
    near(m.mass(0).kg, 3.925 + 0.2);
    let (_, at) = m.units[1].mount.as_ref().unwrap();
    assert_eq!(at.direction([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]);
    assert_eq!(m.units[1].replaced.len(), 1);

    let c = &m.cables[0];
    assert_eq!((c.wires.len(), &c.over[..], c.length_mm), (3, &[0][..], 1000.0));
    assert_eq!(m.stops[0].within, 0.05);
    // One volt below ground is as far as one above.
    assert_eq!((m.stops[0].cuts[0].range.min, m.stops[0].cuts[0].range.max), (-1.0, 1.0));

    let s = &m.scenarios[0];
    near(s.pose[&0], std::f64::consts::FRAC_PI_4);
    let steps: Vec<(f64, &MachineAction)> = s.steps.iter().map(|x| (x.at, &x.action)).collect();
    assert!(matches!(steps[0], (0.0, MachineAction::Unit { unit: 0, action: Action::Pulse { .. } })), "{steps:?}");
    assert_eq!(
        steps[1],
        (0.5, &MachineAction::Push { of: Object::Link(1), newtons: [0.0, 0.0, -20.0], at_mm: [0.0, 0.0, 200.0], hold: Some(0.3) })
    );
    assert_eq!(steps[2], (1.0, &MachineAction::Block { joint: 0, hold: Some(0.1) }));
    assert_eq!(steps[3], (1.0, &MachineAction::Load { joint: 0, torque: -2.0, hold: None }));
    assert_eq!(steps[4], (1.5, &MachineAction::Cut { cable: 0, wire: Some(1), hold: Some(0.02) }));
    assert_eq!(steps[5], (1.6, &MachineAction::Cut { cable: 0, wire: None, hold: None }));
    assert_eq!(steps[6].1, &MachineAction::Stop { stop: 0 });
    assert_eq!(s.expects.len(), 8);
    assert!(matches!(&s.expects[0].check, MachineExpectation::MotionBy { what: Motion::Angle, by: 1.0, .. }));
    assert!(matches!(&s.expects[4].check, MachineExpectation::Unit { unit: 1, check: Expectation::Volts { .. } }));
    assert_eq!(s.expects[6].check, MachineExpectation::Rest { joint: None, by: 1.95 });
    assert_eq!(s.expects[7].check, MachineExpectation::Rest { joint: None, by: 1.96 });
    assert_eq!(s.expects[3].text, "expect temperature m/motor ..90C");

    let text = serde_json::to_string(&m).unwrap();
    assert_eq!(serde_json::from_str::<Machine>(&text).unwrap(), m);
}

/// The hub of a machine that is told its joints in lines. Its terminal hears, for its model has a `.console`.
fn told(name: &str) -> (Dir, String) {
    let dir = project(name);
    let hub = dir.0.join("hub");
    let part = "part Talk { class harness; pin 1 A passive; pin 2 B passive; behavior \"talk.c\" { symbol talk } }\n";
    std::fs::write(hub.join("packages/a/parts/package.nhl"), PARTS.replacen("part Bench", &format!("{part}part Bench"), 1)).unwrap();
    std::fs::write(hub.join("packages/a/parts/talk.c"), "#include \"nihilo_model.h\"\nconst nh_model talk = {.console = 0};\n").unwrap();
    let main = HUB.replace("harness { ", "harness { pc: Talk\npc.A -- V\npc.B -- GND\n");
    std::fs::write(hub.join("hw/main.nhl"), main).unwrap();
    let second = "link hand { box 20mm x 20mm x 20mm; material aluminium }\n\
                  joint grip from arm to hand { slide z; at 0mm 0mm 200mm; range 0mm..50mm }\n";
    let arm = ARM.replace("hub: Hub\n", &format!("{second}hub: Hub\ncommands hub/pc \"go {{turn}} {{grip}}!\\n\"\n"));
    (dir, arm)
}

/// Whoever writes `go` has the line sent that the board hears, and whoever sends that line has ordered the joints: a machine of boards and one of a
/// few numbers for each joint get the same.
#[test]
fn joints_that_are_told_where_to_go() {
    let (dir, arm) = told("go");
    let after = "scenario a for 3s {\npose grip 10mm\nat 1s go turn 80deg\nat 2s go grip 20mm turn -45.5deg\n}\n\
        scenario b for 3s {\npose grip 10mm\nat 1s send hub/pc \"go 80 10!\\n\"\nat 2s send hub/pc \"go -45.5 20!\\n\"\nat 2.5s send hub/pc \"stop\\n\"\n}\n";
    let m = machine(&dir.0, &whole(&arm, after));
    let said = |sc: &MachineScenario| -> Vec<(f64, String)> {
        let of = |s: &MachineStep| match &s.action {
            MachineAction::Unit { action: Action::Send { bytes, .. }, .. } => Some((s.at, String::from_utf8(bytes.clone()).unwrap())),
            _ => None,
        };
        sc.steps.iter().filter_map(of).collect()
    };
    let went = |sc: &MachineScenario| -> Vec<(f64, [f64; 2])> {
        let mut at = [0.0, 10.0];
        let mut all = Vec::new();
        for s in &sc.steps {
            let MachineAction::Go { to } = &s.action else { continue };
            to.iter().for_each(|&(j, x)| at[j] = if j == 0 { x.to_degrees() } else { x * 1e3 });
            all.push((s.at, at.map(|x| (x * 1e9).round() / 1e9)));
        }
        all
    };
    let [a, b] = &m.scenarios[..] else { panic!("{:?}", m.scenarios) };
    assert_eq!(said(a), [(1.0, "go 80 10!\n".to_string()), (2.0, "go -45.5 20!\n".to_string())]);
    assert_eq!(went(a), [(1.0, [80.0, 10.0]), (2.0, [-45.5, 20.0])]);
    assert_eq!(went(b), went(a));
    assert_eq!((said(b).len(), said(b)[2].1.as_str()), (3, "stop\n"));

    // A machine that runs has a board that hears of all joints at once.
    let live = nihilo_lang::machine_action("go turn 10deg grip 5mm", &m).unwrap();
    assert!(matches!(&live, MachineAction::Unit { unit: 0, action: Action::Send { bytes, .. } } if bytes == b"go 10 5!\n"), "{live:?}");
    assert_eq!(nihilo_lang::machine_action("go turn 10deg", &m).unwrap_err().code, "E022");

    // Without a drive in the source nobody has to hear it, and letting go of everything needs no button.
    let bare = "link base { box 100mm x 100mm x 50mm; material steel }\nlink arm { box 20mm x 20mm x 200mm; material aluminium }\n\
        joint turn from base to arm { hinge y; at 0mm 0mm 50mm; range -90deg..90deg }\n";
    let m = machine(
        &dir.0,
        &format!(
            "machine Arm {{\n{bare}}}\nscenario a for 1s {{ at 1ms go turn 9deg\nat 500ms stop }}\nscenario b for 1s {{ follow \"gait.csv\" }}\n"
        ),
    );
    assert!(matches!(
        &m.scenarios[0].steps[..],
        [MachineStep { action: MachineAction::Go { .. }, .. }, MachineStep { at: 0.5, action: MachineAction::LetGo }]
    ));
    assert_eq!(m.scenarios[1].steps[0].action, MachineAction::Follow { file: "gait.csv".into() });
}

#[test]
fn orders_that_nobody_can_follow() {
    let (dir, arm) = told("no-go");
    let line = "commands hub/pc \"go {turn} {grip}!\\n\"";
    let table = [
        ("commands hub/key \"go {turn}\"", "E021 expected a terminal from a `harness` block, found `key`"),
        ("commands hub/pc \"go {elbow}\"", "E040 there is no joint `elbow` that moves; it has turn, grip"),
        ("commands hub/pc \"go {turn} {turn}\"", "E041 `turn` is there twice"),
        ("commands hub/pc \"go {turn}{grip}\"", "E021 expected a line with the places of joints in it"),
        ("commands hub/pc \"go\"", "E021 expected a line with the places of joints in it"),
        ("commands hub/pc \"go {turn\"", "E021 expected a line with the places of joints in it"),
    ];
    compare(&table.map(|(new, says)| (new.to_string(), error(&dir.0, &whole(&arm.replace(line, new), "")), says)));
    let story = |arm: &str, text: &str| error(&dir.0, &whole(arm, &format!("scenario s for 1s {{\n{text}\n}}\n")));
    let table = [
        (&arm, "go turn 91deg", "E070 turn goes from -90deg..90deg"),
        (&arm, "go turn 9mm", "E021"),
        (&arm, "go turn 9deg turn 8deg", "E041 `turn` is there twice"),
        (&arm, "go", "E021 `go` needs a joint"),
        (&arm, "go elbow 9deg", "E040 there is no joint `elbow`"),
        (&arm, "follow \"gait.csv\"", "E070 no board follows a file, and one moves turn; order its places by `go`"),
    ];
    compare(&table.map(|(arm, text, says)| (text.to_string(), story(arm, text), says)));
    let deaf = arm.replace(&format!("{line}\n"), "");
    assert!(story(&deaf, "go turn 9deg").starts_with("E070 no board hears where turn has to go; say in the machine how one is told"));
    let half = arm.replace(line, "commands hub/pc \"go {grip}\"");
    assert!(story(&half, "go turn 9deg").starts_with("E070 no board hears where turn has to go"));
    let stopless = &arm[..arm.find("stop off").unwrap()];
    assert!(story(stopless, "stop").starts_with("E070 the machine has no `stop`, and a board moves turn"));
}

/// The same thing said in another way is the same machine.
/// A memory in a unit is filled with a file of the machine.
#[test]
fn a_memory_in_a_unit() {
    let dir = project("filled");
    let package = dir.0.join("hub/packages/a/parts");
    let memory = "part Holds { class other; pin 1 A passive; pin 2 B passive; through A B; behavior \"holds.c\" { symbol holds }\n\
                  footprint \"H\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n";
    std::fs::write(package.join("package.nhl"), format!("{PARTS}{memory}")).unwrap();
    std::fs::write(package.join("holds.c"), "const nh_model holds = { .console = fill };").unwrap();
    std::fs::write(dir.0.join("hub/hw/main.nhl"), HUB.replace("key: Key", "V -- mem: Holds -- GND\nkey: Key")).unwrap();
    std::fs::write(dir.0.join("holds.bin"), [0, 255, 7]).unwrap();
    let m = machine(&dir.0, &whole(ARM, "scenario s for 1s { at 0s fill hub/mem \"holds.bin\" }\n"));
    let action = &m.scenarios[0].steps[0].action;
    assert!(
        matches!(action, MachineAction::Unit { unit: 0, action: Action::Send { bytes, .. } } if bytes[..] == [0, 255, 7]),
        "{action:?}"
    );
}

#[test]
fn a_mass_beside_the_shape() {
    let dir = project("mass");
    let link = |text: &str| machine(&dir.0, &whole(&format!("link one {{ {text} }}\n"), "")).links.remove(0);
    let (a, b) = (link("cylinder 40mm x 100mm; material steel"), link("cylinder 40mm x 100mm; mass 986.460g"));
    assert!((a.mass_kg - b.mass_kg).abs() < 1e-6 && a.inertia.iter().zip(b.inertia).all(|(x, y)| (x - y).abs() < 1e-9), "{a:?} {b:?}");
    let c = link("mass 2kg; centre 1mm 2mm 3mm; inertia 1e-3kgm2 2e-3kgm2 20000gcm2 0gcm2 1e-4kgm2 0kgm2");
    assert_eq!((c.mass_kg, c.centre_mm, c.inertia), (2.0, [1.0, 2.0, 3.0], [1e-3, 2e-3, 2e-3, 0.0, 1e-4, 0.0]));
}

#[test]
fn what_people_get_wrong() {
    let dir = project("wrong");
    let change = |old: &str, new: &str| {
        assert!(ARM.contains(old), "{old}");
        error(&dir.0, &whole(&ARM.replacen(old, new, 1), ""))
    };
    let table = [
        ("hub: Hub", "hub: Hob", "E030 unknown device `Hob`; did you mean `Hub`?"),
        ("m: Drive", "m: Drive(NODE: 3)", "E031 `Drive` has no firmware that macros could be for"),
        ("m: Drive", "hub: Drive", "E041 `hub` is defined twice"),
        ("from base to arm", "from bose to arm", "E040 there is no link `bose`; did you mean `base`?"),
        ("from base to arm", "to arm", "E022 `joint turn` does not say what it joins; write `joint elbow from upper to forearm"),
        ("hinge y; ", "", "E022 `joint turn` does not say how it moves; `hinge z`"),
        ("hinge y; ", "hinge y; slide z; ", "E041 `joint turn` moves in two ways"),
        ("hinge y; ", "hinge 0 0 0; ", "`0 0 0` points nowhere"),
        ("range -90deg..90deg; ", "", "E022 `joint turn` does not say how far it goes; `range -90deg..90deg`, or `endless`"),
        ("range -90deg..90deg", "range -90deg..", "a joint that turns on and on is `endless`"),
        ("range -90deg..90deg", "range 0mm..90mm", "E021 expected a range of angle, found a range"),
        ("; safe brake", "", "E022 `joint turn` does not say what it does when its drive gets no orders"),
        ("safe brake", "safe break", "found `break`; one of coast, damp, hold, brake"),
        ("m/motor.SHAFT", "motor.SHAFT", "E021 expected a unit, found `motor.SHAFT`"),
        ("m/motor.SHAFT", "m/motor.A", "J015 m/motor.A is no shaft; in m there turn motor.SHAFT"),
        ("m/motor.SHAFT", "m/motor.AXLE", "E040 motor has no pin `AXLE`; in m there turn motor.SHAFT"),
        ("safe brake", "turns m/motor.A; safe brake", "J015 m/motor.A is no shaft; in m there turn motor.SHAFT"),
        ("safe brake", "turns m/motor.SHAFT stiffness 5Nm/rad; safe brake", "`stiffness` means nothing in a shaft that goes along"),
        ("safe brake", "turns m/motor.SHAFT ratio 0; safe brake", "a number that is not 0"),
        ("efficiency 90%", "efficiency 110%", "a percentage above 0% and up to 100%"),
        ("torque 20Nm", "force 20N", "E020 a hinge has a torque; `torque 20Nm`"),
        ("material steel", "material wood", "one of aluminium, steel, PLA"),
        ("; material steel", "", "E022 nobody knows what `base` is made of"),
        ("without b", "without motor", "what is soldered to the board is there in every machine"),
        ("length 1000mm; ", "", "E022 `cable bus` has no `length`"),
        ("section 0.5mm2; ", "", "E022 nobody knows how thick the wires of `cable bus` are; `section 0.25mm2`, or `gauge 24`"),
        ("section 0.5mm2; ", "section 0.5mm2; wire V to X; ", "E040 in has no contact `X`; it has V, D, G"),
        ("hub/out to m/in", "hub/out to hub/out", "E042 both ends of `cable bus` are in hub/out"),
        ("; within 50ms", "", "E022 `stop off` needs what is pressed, what that cuts and within what time"),
        ("press hub/key", "press hub/out", "expected something that can be pressed"),
        ("stop off", "shop off", "E020 `shop` means nothing in a machine; did you mean `stop`?"),
        ("hub: Hub\n", "hub: Hub\nhub.V -- m.V\n", "E020 units are not wired to each other pin by pin; a cable joins two connectors"),
    ];
    compare(&table.map(|(old, new, says)| (format!("{old} -> {new}"), change(old, new), says)));
    let pinched = |text: &str| error(&dir.0, &whole(ARM, &format!("scenario s for 1s {{ {text} }}\n")));
    let good = "pinch turn 4mm before 90deg at 0mm 0mm 150mm stiffness 10N/mm for 100ms";
    let table = [
        (good, "for 100ms", "for 100mm", "E021"),
        (good, "pinch turn 4mm before 90deg", "pinch turn 4mm", "E022 where would the gap be closed?; `pinch window 4mm before 0deg ..`"),
        (good, " at 0mm 0mm 150mm", "", "E022 at which point of the link does it lie?"),
        (good, " stiffness 10N/mm", "", "E022 how far does the thing give way? The blow depends on it"),
        (good, "90deg", "91deg", "E070 turn goes from -90deg..90deg"),
        (good, "0mm 0mm 150mm", "0mm 150mm 0mm", "E070 that is 0m from the axis of turn, nearer than the thing is thick"),
        (good, "4mm before", "240mm before", "from the axis of turn, nearer than the thing is thick"),
        (
            good,
            "pinch turn 4mm",
            "expect pinch turn ..5N #",
            "E070 nothing lies in the way of turn in this scenario; say what it presses on",
        ),
    ];
    let table = table.map(|(text, old, new, says)| {
        let text = text.replacen(old, new, 1);
        let text = text.split(" #").next().unwrap().to_string();
        (text.clone(), pinched(&text), says)
    });
    compare(&table);
    let both = ARM.replacen("without b", "without b; with b", 1);
    assert!(error(&dir.0, &whole(&both, "")).starts_with("E031 `with` and `without` both name"));
    let link = "link hand { mass 1g; inertia 1gcm2 1gcm2 3gcm2 }\n";
    assert!(error(&dir.0, &whole(&format!("{ARM}{link}"), "")).starts_with("E021 no body has these moments of inertia"));
    let link = link.replace("3gcm2", "1gcm2");
    assert!(
        error(&dir.0, &whole(&format!("{ARM}{link}"), "")).starts_with("E042 nothing holds `hand`; join it: `joint x from base to hand")
    );
    let twice = format!("{ARM}{link}joint a from arm to hand {{ fixed }}\njoint b from base to hand {{ fixed }}\n");
    assert!(error(&dir.0, &whole(&twice, "")).starts_with("E042 `hand` hangs on two joints"));
    let ring = format!(
        "{ARM}{link}link palm {{ mass 1g; inertia 1gcm2 1gcm2 1gcm2 }}\njoint a from palm to hand {{ fixed }}\njoint b from hand to palm {{ fixed }}\n"
    );
    assert!(error(&dir.0, &whole(&ring, "")).starts_with("E042 `hand` hangs on itself"));
}

#[test]
fn scenarios_that_make_no_sense() {
    let dir = project("scenarios");
    let table = [
        ("block elbow", "E040 there is no joint `elbow`; it has turn"),
        ("load turn 20N", "E021 expected a torque, found 20N, a force"),
        ("at 2s block turn", "E070 the scenario lasts 1s"),
        ("pose turn 100deg", "E070 turn goes from -90deg..90deg"),
        ("press key", "the unit comes first: `press hub/..`"),
        ("press hob/key", "E040 there is no unit `hob`; did you mean `hub`?"),
        ("press hub/kay", "E040 there is no part `kay`; did you mean `key`?"),
        ("cut bus.X", "E040 bus has no wire `X`; it has V, D, G"),
        ("expect angel turn 0deg..1deg", "did you mean `angle`?"),
        ("expect position turn 0mm..1mm", "E070 turn is a hinge: it has `angle`, `speed` and `torque`"),
        ("expect rest", "E022 by when does it have to stand still?"),
        ("expect rest at 1s", "E040 there is no joint `at`"),
        ("push arm 1N 0N 0N 5mm", "`push` takes no further argument here"),
        ("jump arm", "E020 `jump` means nothing in a scenario of a machine"),
        ("air 5m/s", "E070 in a machine the air does not go everywhere alike"),
        ("at 1s air 5m/s", "E070 in a machine the air does not go everywhere alike"),
    ];
    let shared = "before up { ambient 30C\npress hub/key for 10ms }\nscenario a for 1s { before up }\nscenario b for 2s { before up }\n";
    let m = machine(&dir.0, &whole(ARM, shared));
    assert_eq!(m.scenarios.iter().map(|s| (s.ambient_c, s.steps.len())).collect::<Vec<_>>(), [(30.0, 1), (30.0, 1)]);
    let story = |line: &str| error(&dir.0, &whole(ARM, &format!("scenario s for 1s {{\n{line}\n}}\n")));
    compare(&table.map(|(line, says)| (line.to_string(), story(line), says)));
}

/// A device that is a product of its own does not have to lie below the machine that uses it.
#[test]
fn a_device_from_elsewhere() {
    let dir = project("elsewhere");
    let arm = dir.0.join("arm");
    std::fs::create_dir_all(arm.join("hw")).unwrap();
    std::fs::write(arm.join("hw/main.nhl"), "").unwrap();
    let manifest = |devices: &str| {
        std::fs::write(arm.join("nihilo.toml"), format!("[machine]\nname = \"arm\"\n[machine.devices]\n{devices}\n")).unwrap();
    };
    manifest("hub = \"../hub\"\n\"drives/one\" = \"../drives/one\"");
    let m = machine(&arm, &whole(ARM, ""));
    assert_eq!(m.places, ["hub", "drives/one"]);

    manifest("hub = \"../hob\"");
    let said = error(&arm, "use hub\nmachine A { }\n");
    assert_eq!(
        said,
        "E010 there is no device in hub; `devices` in nihilo.toml says that it is in ../hob, and there is no ../hob/nihilo.toml"
    );
    let said = error(&arm, "use ../hub\nmachine A { }\n");
    assert!(said.starts_with("L010"), "{said}");
    // What is written for the machine would lie outside it.
    manifest("\"../hub\" = \"../hub\"");
    let Err(d) = Found::load(&arm) else { panic!("a name that leaves the machine") };
    assert!(d.0[0].code == "E002" && d.0[0].message.contains("no name for a device"), "{d:?}");
}

#[test]
fn devices_keep_their_own_mistakes() {
    let dir = project("devices");
    assert!(
        error(&dir.0, "use hob\nmachine A { }\n")
            .starts_with("E010 there is no device in hob; a machine uses projects below its own directory")
    );
    // One that does not compile is told from where the machine stands, and nothing is said of its units.
    std::fs::write(dir.0.join("hub/hw/main.nhl"), HUB.replace("key: Key", "key: Kay")).unwrap();
    let c = compiled(&dir.0, &whole(ARM, ""));
    assert!(c.machine.is_none() && c.diags.0.is_empty(), "{:#?}", c.diags.0);
    let told = c.devices[0].told(&c.devices[0].compiled.diags);
    let d = told.0.iter().find(|d| d.is_error()).unwrap();
    let place = d.span.as_ref().unwrap();
    assert_eq!((d.code.as_str(), place.file.as_str()), ("E030", "hub/hw/main.nhl"));
    assert!(c.devices[0].sources().any(|(file, text)| file == place.file && text.contains("Kay")));
}

/// What works on one device says so on a machine, and the other way round.
#[test]
fn a_machine_is_no_device() {
    let dir = project("no-device");
    std::fs::write(dir.0.join("hw/main.nhl"), whole("", "")).unwrap();
    let e = nihilo_lang::Project::load(&dir.0).unwrap_err();
    assert!(e.0[0].code == "E002" && e.0[0].message.contains("describes a machine"), "{e:?}");
    assert!(e.0[0].help.as_ref().unwrap().contains("`nihilo -C hub ..`, `nihilo -C drives/one ..`"), "{e:?}");
    assert!(matches!(Found::load(&dir.0.join("hub")), Ok(Found::Device(_))));
}

/// What stands beside the board alone may be another thing in the machine: a wheel that is a link there has no inertia of its own here.
#[test]
fn a_part_of_the_harness_has_other_parameters() {
    let dir = project("given");
    let one = dir.0.join("drives/one");
    let fan = "part Fan { class harness; param drag number 2; param ohms resistance; pin 1 A passive; pin 2 B passive\n\
               stimulus slows 1 0..10 \"it slows\"; model { resistor r A B ohms ohms } }\n";
    std::fs::write(one.join("packages/a/parts/package.nhl"), format!("{PARTS}{fan}")).unwrap();
    std::fs::write(one.join("hw/main.nhl"), DRIVE.replace("harness {", "harness { fan: Fan(3, ohms: 100ohm)\nfan.A -- V\nfan.B -- GND\n"))
        .unwrap();
    let with = |said: &str| {
        whole(&format!("{}second: Drive {{ on arm; mass 1g }}\n", ARM.replace("without b }", &format!("without b; {said} }}"))), "")
    };
    let m = machine(&dir.0, &with("with fan(drag: 0, ohms: 47ohm)"));
    let fan = m.design(1).part_by_path("fan").unwrap();
    let of = |d: &nihilo_ir::Design| (d.parts[fan].params["drag"].value, d.parts[fan].elements[0].params["ohms"]);
    // The device itself and its other unit are as they were.
    assert_eq!([of(&m.device(1)), of(&m.device(2)), of(m.design(1))], [(0.0, 47.0), (3.0, 100.0), (3.0, 100.0)]);
    assert_eq!((m.units[1].given[0].said.as_str(), &m.units[1].kept[..]), ("fan(drag: 0, ohms: 47ohm)", &[fan][..]));
    // What is not named stays.
    assert_eq!(of(&machine(&dir.0, &with("with fan(drag: 0)")).device(1)), (0.0, 100.0));
    assert!(machine(&dir.0, &with("with fan")).units[1].given.is_empty());

    let wrong = [
        ("with fan(drug: 0)", "E031 Fan has no parameter `drug`; did you mean `drag`?"),
        ("with fan(0)", "E021 expected a parameter with its value"),
        ("with fan(drag: 3V)", "E021"),
        ("without fan(drag: 0)", "E031 what is not there takes no parameters"),
        ("with fan(drag: 0) fan(ohms: 1ohm)", "E041 this part gets its parameters twice"),
        ("with r(value: 1k)", "E021 expected a part of its `harness` block"),
    ];
    compare(&wrong.map(|(said, says)| (said.into(), error(&dir.0, &with(said)), says)));
}

const GUIDE: &str = include_str!("../../../docs/LANGUAGE.md");

/// The first example of the guide that contains `mark`.
fn example(mark: &str) -> &'static str {
    let mut blocks = GUIDE.split("\n```").skip(1).step_by(2).filter_map(|b| b.split_once('\n'));
    blocks.find(|(_, b)| b.contains(mark)).unwrap_or_else(|| panic!("no example with {mark:?}")).1
}

/// Two devices that have what the example of the guide speaks of.
fn of_the_guide() -> Dir {
    let dir = project("guide");
    let parts = PARTS.to_string()
        + "part Bus { class connector; pin 1 VIN passive; pin 2 GND passive; pin 3 CANH passive; pin 4 CANL passive\n\
           footprint \"B\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm; pad 3 circle 1mm x 1mm at 4mm 0mm; pad 4 circle 1mm x 1mm at 6mm 0mm } }\n";
    let hub = "use a/parts\nuse mcu/ch32v003\nuse world/terminal\ndevice Hub {\nnet VSERVO 12V\nnet V3 3.3V\nnet GND ground\nj_out: Bus\nj_out.VIN -- VSERVO\nj_out.GND -- GND\n\
               estop: Key\nestop.A -- VSERVO\nestop.B -- s: Res(1k) -- GND\nmcu: Ch32v003\nmcu.VDD -- V3\nmcu.VSS -- GND\n\
               harness { bench: Bench\nbench.P -- VSERVO\nbench.N -- GND\nterm: Terminal\nterm.GND -- GND\nmcu.uart(link) -- term.uart }\n}\n";
    let joint = "use a/parts\nuse mcu/ch32v003\ndevice Joint24 {\nnet V 12V\nnet V3 3.3V\nnet GND ground\nj_in: Bus\nj_in.VIN -- V\nj_in.GND -- GND\n\
                 motor: Motor\nmotor.A -- V\nmotor.B -- GND\nq3: Motor\nq3.A -- V\nq3.B -- GND\nmcu: Ch32v003\nmcu.VDD -- V3\nmcu.VSS -- GND\n\
                 harness { bench: Bench\nbench.P -- V\nbench.N -- GND }\n}\n";
    for (place, text) in [("hub", hub), ("boards/joint", joint)] {
        let at = dir.0.join(place);
        for inner in ["hw", "fw", "packages/a/parts"] {
            std::fs::create_dir_all(at.join(inner)).unwrap();
        }
        std::fs::write(at.join("nihilo.toml"), "[device]\nname = \"x\"\nfirmware = [\"fw/main.c\"]\n").unwrap();
        std::fs::write(at.join("fw/main.c"), "int main(void) { return 0; }\n").unwrap();
        std::fs::write(at.join("hw/main.nhl"), text).unwrap();
        std::fs::write(at.join("packages/a/parts/package.nhl"), &parts).unwrap();
    }
    dir
}

#[test]
fn the_machine_of_the_guide_compiles() {
    let dir = of_the_guide();
    let m = machine(&dir.0, &format!("{}\n{}", example("machine Arm {"), example("scenario reach")));
    assert_eq!((m.units.len(), m.links.len(), m.joints.len(), m.cables[0].wires.len()), (2, 2, 1, 4));
    assert_eq!(m.device(1).firmware[0].defines["NODE"], "1");
    assert!(!m.design(1).firmware[0].defines.contains_key("NODE"));
    assert_eq!((m.scenarios[0].steps.len(), m.scenarios[0].expects.len()), (6, 6));
}

/// Where a machine does not know a word, it lists those that it knows, and the guide has them.
#[test]
fn the_guide_has_every_word_of_machines() {
    let dir = project("words");
    let (start, _) = GUIDE.split_once("\n## Machines\n").map(|(_, s)| s.split_once("\n## ").unwrap()).unwrap();
    let words: std::collections::BTreeSet<&str> = start.split(|c: char| !(c.is_alphanumeric() || "_-".contains(c))).collect();
    let mut missing = Vec::new();
    for source in [
        whole("qqqqqqqq 1\n", ""),
        whole("link a { qqqqqqqq 1 }\n", ""),
        whole("link a { box 1mm x 1mm x 1mm; material qqqqqqqq }\n", ""),
        whole(&ARM.replace("hinge y;", "hinge y; qqqqqqqq 1;"), ""),
        whole(&ARM.replace("safe brake", "safe qqqqqqqq"), ""),
        whole(&format!("{ARM}rod r from base to arm at 0mm 0mm 9mm {{ qqqqqqqq 1 }}\n"), ""),
        whole(&ARM.replace("ratio 15", "qqqqqqqq 15"), ""),
        whole(&ARM.replace("mass 200g;", "mass 200g; qqqqqqqq 1;"), ""),
        whole(&ARM.replace("over turn", "over turn; qqqqqqqq 1"), ""),
        whole(&ARM.replace("within 50ms", "within 50ms; qqqqqqqq 1"), ""),
        whole("limits { qqqqqqqq 1 }\n", ""),
        whole(ARM, "scenario s for 1s { qqqqqqqq 1 }\n"),
        whole(ARM, "scenario s for 1s { at 0s qqqqqqqq 1 }\n"),
        whole(ARM, "scenario s for 1s { expect qqqqqqqq turn 1deg..2deg }\n"),
    ] {
        let found = compiled(&dir.0, &source).diags;
        let helps: Vec<&str> = found.0.iter().flat_map(|d| [Some(d.message.as_str()), d.help.as_deref()]).flatten().collect();
        let lists = helps.iter().filter_map(|h| h.split_once("known here: ").or(h.split_once("one of ")));
        let offered: Vec<&str> = lists.flat_map(|(_, l)| l.split(';').next().unwrap().split(", ")).collect();
        assert!(!offered.is_empty(), "nothing is offered for\n{source}\n{helps:#?}");
        missing.extend(offered.into_iter().filter(|w| !words.contains(w)).map(str::to_string));
    }
    assert_eq!(missing, [""; 0]);
}

/// A rod is as long as its ends are apart; what it is made of says how much it gives and weighs.
#[test]
fn a_rod_closes_a_chain() {
    const CHAIN: &str = "link crank { box 10mm x 10mm x 50mm; mass 20g }\n\
        joint swing from base to crank { hinge y; at 100mm 0mm 50mm turn z 90deg; range -60deg..60deg }\n\
        rod push from crank at 0mm 0mm 40mm to arm at 30mm 0mm 80mm { round 5mm; material 7075; force 1.5kN }\n";
    let dir = project("rod");
    let m = machine(&dir.0, &whole(&format!("{ARM}{CHAIN}"), ""));
    let r = &m.rods[0];
    // From 100 0 90 to 30 0 130, both above the base.
    let length = 70f64.hypot(40.0);
    assert!((r.length_mm - length).abs() < 1e-9, "{r:?}");
    let area = std::f64::consts::PI * 2.5 * 2.5;
    // 71.7 GPa and 2.81 g/cm3.
    assert!((r.stiffness / (71.7e3 * area / (length * 1e-3)) - 1.0).abs() < 1e-9, "{r:?}");
    assert!((r.mass_kg / (2.81e-6 * area * length) - 1.0).abs() < 1e-9, "{r:?}");
    assert_eq!((r.force, r.round_mm, r.material.as_deref()), (Some(1500.0), Some(5.0), Some("7075")));
    let ends = r.ends.map(|e| m.links[e.link].name.as_str());
    assert_eq!(ends, ["crank", "arm"]);
    // Half of it goes with each end.
    let crank = m.links.iter().position(|l| l.name == "crank").unwrap();
    assert!((m.mass(crank).kg - 0.02 - 0.5 * r.mass_kg).abs() < 1e-12);

    let told = machine(&dir.0, &whole(&format!("{ARM}{}", CHAIN.replace("round 5mm; material 7075", "stiffness 2MN/m; mass 12g")), ""));
    assert_eq!((told.rods[0].stiffness, told.rods[0].mass_kg), (2e6, 0.012));

    let wrong = |old: &str, new: &str| {
        assert!(CHAIN.contains(old), "{old}");
        error(&dir.0, &whole(&format!("{ARM}{}", CHAIN.replacen(old, new, 1)), ""))
    };
    compare(
        &[
            ("from crank", wrong("push from crank", "push of crank"), "E022 `rod push` does not say what it joins"),
            ("crank", wrong("from crank at", "from crunk at"), "E040 there is no link `crunk`; did you mean `crank`?"),
            (
                "material",
                wrong("; material 7075", ""),
                "E022 nobody knows how much `rod push` gives and weighs; `round 5mm; material 7075`",
            ),
            ("wood", wrong("material 7075", "material wood"), "one of PLA"),
            ("one link", wrong("to arm", "to crank"), "J050 `rod push` holds what does not move"),
            ("no length", wrong("to arm at 30mm 0mm 80mm", "to arm at 100mm 0mm 40mm"), "J050 `rod push` has no length"),
            (
                "two joints",
                wrong("to crank {", "to arm {"),
                "E042 `arm` hangs on two joints; the links make a tree; a `rod` closes a chain of them",
            ),
        ]
        .map(|(name, got, want)| (name.to_string(), got, want)),
    );
}

/// What draws at a rod, and with less than 0 what pushes it: at every moment or until some moment.
#[test]
fn a_scenario_expects_something_of_a_rod() {
    const ROD: &str = "link crank { box 10mm x 10mm x 50mm; mass 20g }\n\
        joint swing from base to crank { hinge y; at 100mm 0mm 50mm; range -60deg..60deg }\n\
        rod push from crank at 0mm 0mm 40mm to arm at 30mm 0mm 80mm { round 5mm; material 7075; force 1.5kN }\n";
    let dir = project("expects-rod");
    let source = |expects: &str| whole(&format!("{ARM}{ROD}"), &format!("scenario s for 2s {{ {expects} }}\n"));
    let m = machine(&dir.0, &source("expect rod push -200N..1kN from 1s to 2s; expect rod push 50N.. by 1s"));
    let checks: Vec<_> = m.scenarios[0].expects.iter().map(|e| e.check.clone()).collect();
    let range = |min, max| Range { min, max };
    assert_eq!(checks[0], MachineExpectation::Bears { rod: 0, range: range(-200.0, 1000.0), from: 1.0, to: 2.0 });
    assert_eq!(checks[1], MachineExpectation::BearsBy { rod: 0, range: range(50.0, f64::INFINITY), from: 0.0, by: 1.0 });
    compare(
        &[
            ("name", error(&dir.0, &source("expect rod pull ..1N")), "E040 there is no rod `pull`; it has push"),
            ("unit", error(&dir.0, &source("expect rod push ..1mm")), "E021"),
        ]
        .map(|(name, got, want)| (name.to_string(), got, want)),
    );
}

/// A motor at the shoulder turns the elbow by a belt: whatever the shoulder does turns its shaft as well.
#[test]
fn a_belt_runs_over_a_joint() {
    let dir = project("belt");
    let source = |shoulder: &str, belt: &str| {
        let own = "drive m/motor.SHAFT ratio 15 zero -3deg efficiency 90% stiffness 500Nm/rad backlash 0.2deg; safe brake; ";
        let arm = ARM.replace(own, "");
        assert!(arm != ARM);
        let more = format!(
            "link fore {{ box 10mm x 10mm x 100mm; mass 100g }}\n\
             joint elbow from arm to fore {{ {shoulder}; range -90deg..90deg; drive m/motor.SHAFT ratio 5 {belt}; safe damp }}\n"
        );
        whole(&format!("{more}{arm}"), "")
    };
    let over = |shoulder: &str, belt: &str| {
        let m = machine(&dir.0, &source(shoulder, belt));
        let elbow = m.joints.iter().find(|j| j.name == "elbow").unwrap();
        let over = &elbow.drive.as_ref().unwrap().over;
        over.iter().map(|o| (m.joints[o.joint].name.clone(), o.by)).collect::<Vec<_>>()
    };
    const BELT: &str = "stiffness 200Nm/rad backlash 0deg over turn";
    const SAME: &str = "hinge y; at 0mm 0mm 100mm";
    assert_eq!(over(SAME, BELT), [("turn".to_string(), 1.0)]);
    // Turned half round about z its y goes the other way.
    assert_eq!(over("hinge y; at 0mm 0mm 100mm turn z 180deg", BELT), [("turn".to_string(), -1.0)]);
    assert_eq!(over(SAME, &format!("{BELT} by 0.5")), [("turn".to_string(), 0.5)]);
    let wrong = |shoulder: &str, belt: &str| error(&dir.0, &source(shoulder, belt));
    compare(
        &[
            ("corner", wrong("hinge x; at 0mm 0mm 100mm", BELT), "J051 `elbow` and `turn` do not turn about axes that go the same way"),
            ("itself", wrong(SAME, &BELT.replace("over turn", "over elbow")), "J051 the belt of `elbow` does not pass `elbow`"),
            ("nobody", wrong(SAME, &BELT.replace("over turn", "over town")), "E040 there is no joint `town`; it has elbow, turn"),
            ("twice", wrong(SAME, &format!("{BELT} over turn")), "E041 the belt runs twice over `turn`"),
            ("stiff", wrong(SAME, "backlash 0deg over turn"), "E022 how much does this belt give?; `stiffness 200Nm/rad`"),
        ]
        .map(|(name, got, want)| (name.to_string(), got, want)),
    );
}

/// Numbers of a gear without its play are asked for, all joints at once. A shaft that is the joint itself has no gear.
#[test]
fn a_gear_that_nobody_says_the_play_of() {
    let dir = project("play");
    const GEAR: &str = "ratio 15 zero -3deg efficiency 90% stiffness 500Nm/rad backlash 0.2deg";
    let said = |gear: &str| {
        let c = compiled(&dir.0, &whole(&ARM.replace(GEAR, gear), ""));
        assert!(c.machine.is_some(), "{:?}", c.diags);
        c.diags.0.iter().filter(|d| d.code == "J043").map(|d| d.message.clone()).collect::<Vec<_>>()
    };
    for silent in ["ratio 15", "ratio 1 efficiency 100%"] {
        let found = said(silent);
        assert!(matches!(&found[..], [one] if one.contains("the gear has at turn,")), "{silent}: {found:?}");
    }
    for fine in ["", "zero 3deg", GEAR, "ratio 15 backlash 0deg"] {
        assert_eq!(said(fine), [""; 0], "{fine}");
    }
}

/// `rig`, a machine of its own below that of [`project`]: a hub that feeds one drive, which carries a lever.
const RIG: &str = "use hub one\nmachine Rig {\nlink foot { box 100mm x 100mm x 50mm; material steel }\nlink lever { box 20mm x 20mm x 200mm; material aluminium }\n\
    joint turn from foot to lever { hinge y; at 0mm 0mm 50mm; range -90deg..90deg; drive m/motor.SHAFT ratio 15 backlash 0deg; safe brake; speed 60rpm; torque 20Nm }\n\
    hub: Hub { on foot }\nm: Drive { on lever at 0mm 0mm 10mm; mass 200g; without b }\n\
    cable bus from hub/out to m/in { length 1000mm; section 0.5mm2; over turn }\n\
    stop off { press hub/key; cuts m/V ..1V; within 50ms }\n\
    bus talk on m/V { rate 1MHz; frames 1 of 8 bytes every 10ms }\nfed hub/V\nlimits { ambient 0C..60C }\n}\n\
    scenario alone for 1s { at 100ms stop off }\n";

fn with_rig(name: &str, rig: &str) -> Dir {
    let dir = project(name);
    let write = |path: &str, text: &str| {
        std::fs::create_dir_all(dir.0.join(path).parent().unwrap()).unwrap();
        std::fs::write(dir.0.join(path), text).unwrap();
    };
    write("rig/nihilo.toml", "[machine]\nname = \"rig\"\n[machine.devices]\nhub = \"../hub\"\none = \"../drives/one\"\n");
    write("rig/hw/main.nhl", rig);
    dir
}

/// Without where things stand in the source, and with `a_b` for `a/b`, which nobody can write for a name.
fn plain(m: &Machine) -> String {
    let text = format!("{:?}", (&m.units, &m.links, &m.joints, &m.cables, &m.stops, &m.buses, &m.scenarios));
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(i) = rest.find("Some(Span {") {
        out += &rest[..i];
        rest = &rest[i + rest[i..].find("})").unwrap() + 2..];
    }
    (out + rest).replace('/', "_")
}

/// Two rigs on a floor are what somebody gets who writes every part of them down.
#[test]
fn a_machine_in_a_machine_is_the_same_as_written_out() {
    let dir = with_rig("nested", RIG);
    let scenario = "scenario go for 2s {\npose r1/turn 45deg\nat 1s stop r2/off\nat 500ms press r1/hub/key for 10ms\nat 1.5s cut r2/bus.D\n\
        at 1.6s push r1/lever 1N 0N 0N\nexpect angle r2/turn -10deg..10deg\nexpect volts r1/m/V 11V..13V\nexpect temperature r2/m/motor ..90C\n}\n";
    let nested = machine(
        &dir.0,
        &format!(
            "use hub rig\nmachine Line {{\nlink floor {{ box 2000mm x 1000mm x 100mm; material steel }}\nmain: Hub\n\
             repeat n 1..2 {{ r$n: Rig {{ on floor at $n*600mm-600mm 0mm 100mm turn z 90deg; without hub/b }}\n\
             cable feed$n from main/out to r$n/hub/out {{ length 500mm; section 1mm2 }} }}\n}}\n{scenario}"
        ),
    );
    let mut flat = "use hub drives/one\nmachine Line {\nlink floor { box 2000mm x 1000mm x 100mm; material steel }\n".to_string();
    let mut units = String::new();
    for (n, x) in [(1, 0), (2, 600)] {
        let mut rig = RIG[RIG.find('{').unwrap() + 1..RIG.find("limits").unwrap()].to_string();
        for name in ["foot", "lever", "turn", "bus from", "off {", "talk", "hub", "m/", "m:"] {
            for before in [" ", "\n"] {
                rig = rig.replace(&format!("{before}{name}"), &format!("{before}r{n}_{name}"));
            }
        }
        units += &(rig.replace("_hub: Hub { on", "_hub: Hub { without b; on")
            + &format!("joint r{n} from floor to r{n}_foot {{ fixed; at {x}mm 0mm 100mm turn z 90deg }}\n"));
    }
    flat += &(units + "main: Hub\ncable feed1 from main/out to r1_hub/out { length 500mm; section 1mm2 }\n");
    flat += "cable feed2 from main/out to r2_hub/out { length 500mm; section 1mm2 }\n}\n";
    let scenario = ["r1", "r2"].iter().fold(scenario.to_string(), |s, r| s.replace(&format!("{r}/"), &format!("{r}_")));
    let flat = machine(&dir.0, &(flat + &scenario));

    // Each device once, whoever uses it; of the same things the order may be another one.
    assert_eq!((nested.designs.len(), nested.places.join(" ")), (2, "hub rig/one".into()));
    let sorted = |m: &Machine| {
        let mut m = m.clone();
        let mut order: Vec<usize> = (0..m.units.len()).collect();
        order.sort_by_key(|u| m.units[*u].name.replace('/', "_"));
        let unit = |u: UnitId| order.iter().position(|o| *o == u).unwrap();
        let mut across: Vec<usize> = (0..m.joints.len()).collect();
        across.sort_by_key(|j| m.joints[*j].name.replace('/', "_"));
        let joint = |j: JointId| across.iter().position(|o| *o == j).unwrap();
        for j in &mut m.joints {
            j.drive.iter_mut().for_each(|d| d.unit = unit(d.unit));
        }
        for c in &mut m.cables {
            (c.from.unit, c.to.unit) = (unit(c.from.unit), unit(c.to.unit));
            c.over.iter_mut().for_each(|j| *j = joint(*j));
        }
        for s in &mut m.stops {
            s.unit = unit(s.unit);
            s.cuts.iter_mut().for_each(|c| c.unit = unit(c.unit));
        }
        m.buses.iter_mut().for_each(|b| b.unit = unit(b.unit));
        // What a scenario names by its number is compared by what the numbers mean, below.
        let scenarios = std::mem::take(&mut m.scenarios);
        m.units = order.iter().map(|u| m.units[*u].clone()).collect();
        m.joints = across.iter().map(|j| m.joints[*j].clone()).collect();
        m.cables.sort_by_key(|c| c.name.replace('/', "_"));
        (plain(&m), scenarios)
    };
    let ((ours, story), (theirs, written)) = (sorted(&nested), sorted(&flat));
    let apart = ours.bytes().zip(theirs.bytes()).position(|(a, b)| a != b).unwrap_or(ours.len().min(theirs.len()));
    let near = |s: &str| s[apart.saturating_sub(200)..(apart + 100).min(s.len())].to_string();
    assert!(ours == theirs, "{}\n{}", near(&ours), near(&theirs));
    let names = |m: &Machine, sc: &[MachineScenario]| {
        let sc = &sc[0];
        let mut all: Vec<String> = sc.pose.iter().map(|(j, v)| format!("{} {v}", m.joints[*j].name)).collect();
        all.extend(sc.steps.iter().map(|s| match &s.action {
            MachineAction::Stop { stop } => m.stops[*stop].name.clone(),
            MachineAction::Unit { unit, .. } => m.units[*unit].name.clone(),
            MachineAction::Cut { cable, wire, .. } => format!("{} {wire:?}", m.cables[*cable].name),
            MachineAction::Push { of, .. } => m.called(*of).to_string(),
            other => panic!("{other:?}"),
        }));
        all.extend(sc.expects.iter().map(|e| match &e.check {
            MachineExpectation::Motion { joint, .. } => m.joints[*joint].name.clone(),
            MachineExpectation::Unit { unit, .. } | MachineExpectation::Temperature { unit, .. } => m.units[*unit].name.clone(),
            other => panic!("{other:?}"),
        }));
        all.join(";").replace('/', "_")
    };
    assert_eq!(names(&nested, &story), names(&flat, &written));
    // What feeds a machine from outside is no news to the one around it.
    assert!(nested.fed.is_empty());
    assert_eq!(nested.parts().into_iter().collect::<Vec<_>>(), ["r1", "r2"]);
}

/// Rods and belts of a machine that stands in another one hold the links and run over the joints that they did.
#[test]
fn chains_in_a_machine_in_a_machine() {
    let more = "link fore { box 10mm x 10mm x 100mm; mass 100g }\n\
        joint elbow from lever to fore { hinge y; at 0mm 0mm 200mm turn z 180deg; range -90deg..90deg; drive low/motor.SHAFT ratio 5 stiffness 200Nm/rad backlash 0deg over turn; safe damp }\n\
        low: Drive { on foot; mass 200g; without b }\n\
        rod tie from foot at 50mm 0mm 0mm to fore at 0mm 0mm 50mm { stiffness 1MN/m; mass 10g }\n";
    let rig = RIG.replacen("link lever", &format!("{more}link lever"), 1);
    let dir = with_rig("chains", &rig);
    let source = "use hub rig\nmachine Line {\nlink floor { box 2000mm x 1000mm x 100mm; material steel }\nmain: Hub\n\
        repeat n 1..2 { r$n: Rig { on floor at $n*600mm-600mm 0mm 100mm; without hub/b }\n\
        cable feed$n from main/out to r$n/hub/out { length 500mm; section 1mm2 } }\n}\n";
    let m = machine(&dir.0, source);
    let belts = m.joints.iter().filter_map(|j| j.drive.as_ref()).flat_map(|d| &d.over);
    assert_eq!(belts.map(|o| (m.joints[o.joint].name.as_str(), o.by)).collect::<Vec<_>>(), [("r1/turn", -1.0), ("r2/turn", -1.0)]);
    let rods = m.rods.iter().map(|r| (r.name.as_str(), r.ends.map(|e| m.links[e.link].name.as_str()), (r.length_mm * 1e6).round() / 1e6));
    // The fore stands 250 above the foot, where the lever begins at 50 and is 200 long.
    let length = (50f64.hypot(300.0) * 1e6).round() / 1e6;
    assert_eq!(rods.collect::<Vec<_>>(), [("r1/tie", ["r1/foot", "r1/fore"], length), ("r2/tie", ["r2/foot", "r2/fore"], length)]);
}

/// Three levels: names get one more stroke with each, and a switch deep inside can be set from outside.
#[test]
fn machines_stand_in_machines_that_stand_in_machines() {
    let dir = with_rig("levels", RIG);
    let write = |path: &str, text: &str| {
        std::fs::create_dir_all(dir.0.join(path).parent().unwrap()).unwrap();
        std::fs::write(dir.0.join(path), text).unwrap();
    };
    write("hall/nihilo.toml", "[machine]\nname = \"hall\"\n[machine.devices]\nrig = \"../rig\"\n");
    write(
        "hall/hw/main.nhl",
        "use rig\nmachine Hall {\nlink floor { box 1000mm x 1000mm x 100mm; material steel }\na: Rig { on floor }\nb: Rig { on floor at 500mm 0mm 0mm }\nlimits { ambient 0C..50C }\n}\n",
    );
    let c = compiled(
        &dir.0,
        "use hall\nmachine City {\nh1: Hall { set b/hub/key.pressed 1; without a/hub/b }\n}\nscenario s for 1s { at 1ms stop h1/a/off }\n",
    );
    let m = c.machine.unwrap_or_else(|| panic!("{:#?}", c.diags));
    let names: Vec<&str> = m.units.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(names, ["h1/a/hub", "h1/a/m", "h1/b/hub", "h1/b/m"]);
    assert_eq!((m.units[2].set.len(), m.units[0].replaced.len(), m.units[2].replaced.len()), (1, 1, 0));
    assert_eq!(m.links[m.base().unwrap()].name, "h1/floor");
    assert_eq!(c.inner.iter().map(|i| i.place.as_str()).collect::<Vec<_>>(), ["hall/rig", "hall"]);
    assert_eq!(c.devices.iter().map(|u| u.place.as_str()).collect::<Vec<_>>(), ["hall/rig/hub", "hall/rig/one"]);
}

#[test]
fn what_is_wrong_with_a_machine_in_a_machine() {
    let dir = with_rig("inner-wrong", RIG);
    let said = |body: &str| {
        let c = compiled(
            &dir.0,
            &format!("use hub rig\nmachine Line {{\nlink floor {{ box 1000mm x 1000mm x 10mm; material steel }}\n{body}\n}}\n"),
        );
        let all: Vec<String> = c.diags.0.iter().map(|d| format!("{} {}; {}", d.code, d.message, d.help.as_deref().unwrap_or(""))).collect();
        all.join("\n")
    };
    for (body, expected) in [
        ("r: Rig { on floor }", ""),
        ("r: Rig { on ceiling }", "E040 there is no link `ceiling`"),
        (
            "r: Rig { on floor }\nq: Rig { on r/lever at 0mm 0mm 200mm }\njoint j from q/lever to tip { fixed }\nlink tip { box 5mm x 5mm x 5mm; material steel }",
            "",
        ),
        ("r: Rig { on floor }\nq: Rig { on r/leaver }", "E040 there is no link `r/leaver`; did you mean `r/lever`?"),
        ("r: Rig", "E042 nothing holds `r/foot`; say where it stands: `on floor at 0mm 0mm 0mm` in the block of r"),
        ("r: Rig(NODE: 1) { on floor }", "E031 `Rig` is a machine"),
        ("r: Rig { on floor }\nr: Hub", "E041 `r` is defined twice"),
        ("r: Rig { on floor; without hub/r }", "E021"),
        ("r: Rig { on floor; without huh/b }", "E040 there is no unit `huh`; did you mean `hub`?"),
        ("r: Rig { on floor; set hub/key.pressed 1; set hub/key.pressed 0 }", "E041 `pressed` is set twice"),
        ("r: Rig { on floor; mass 3kg }", "E020"),
        ("r: Rig { on floor }\ncable c from r/hub/out to r/n/in { length 1mm; section 1mm2 }", "E040 there is no unit `r/n`"),
        ("h: Hub\nfed h/GND", "E021"),
        ("h: Hub\nfed h/V\nfed h/V", "E041 h/V is `fed` twice"),
        ("r: Rag", "E030 unknown device `Rag`; did you mean `Rig`?"),
        ("d: Drive", "E030 unknown device `Drive`"),
        ("r: Rig { on floor }\nlimits { ambient -20C..40C }", "J044 r is made for 0C to 60C, and stands in air of -20C to 40C"),
    ] {
        let said = said(body);
        assert!(said.contains(expected) && said.is_empty() == expected.is_empty(), "{body}: {said}");
    }
    // Its mistakes are told with the place of its file.
    std::fs::write(dir.0.join("rig/hw/main.nhl"), "use hub\nmachine Rig { nothing }\n").unwrap();
    let c = compiled(&dir.0, "use rig\nmachine Line { r: Rig }\n");
    assert_eq!(c.diags.0.len(), 1, "{:?}", c.diags);
    assert_eq!(c.diags.0[0].span.as_ref().map(|s| s.file.as_str()), Some("rig/hw/main.nhl"));
    assert!(c.sources["rig/hw/main.nhl"].contains("nothing"));
    // And one that would never end is none.
    std::fs::write(dir.0.join("rig/nihilo.toml"), "[machine]\nname = \"rig\"\n[machine.devices]\nall = \"..\"\n").unwrap();
    std::fs::write(dir.0.join("rig/hw/main.nhl"), "use all\nmachine Rig { a: Line }\n").unwrap();
    std::fs::write(dir.0.join("hw/main.nhl"), "use rig\nmachine Line { r: Rig }\n").unwrap();
    let c = compiled(&dir.0, "use rig\nmachine Line { r: Rig }\n");
    assert!(c.diags.0.iter().any(|d| d.message == "all stands in itself"), "{:?}", c.diags);
}

const TABLE: &str = "link table { box 400mm x 400mm x 20mm; at 300mm 0mm 0mm }\n";
const CUP: &str = "link cup { cylinder 70mm x 95mm; mass 120g; loose at 300mm 0mm 20mm turn z 30deg }\n";

/// The arm with a pad at its tip, a scene and a scenario.
fn with_scene(scene: &str, scenario: &str) -> String {
    let arm = ARM.replace("material aluminium }", "material aluminium; pad 10mm at 0mm 0mm 200mm }");
    whole(&format!("{arm}scene {{\n{scene}}}\n"), &format!("scenario s for 3s {{\n{scenario}\n}}\n"))
}

#[test]
fn what_can_be_moved_in_a_scene() {
    let dir = project("loose");
    // What a friction names may come after it.
    let scene = format!(
        "friction arm cup 0.9\nfriction cup 0.3\nfriction 0.6\n{CUP}{TABLE}link brick {{ box 50mm x 100mm x 20mm; material steel; loose at 200mm 0mm 20mm }}\n"
    );
    let m = machine(
        &dir.0,
        &with_scene(
            &scene,
            "place cup at 260mm -80mm 20mm\nat 1s push cup 1N 0N 0N for 100ms\nexpect arm touches cup by 1s\n\
             expect cup touches arm 2N..15N from 2s\nexpect cup never touches table to 1s\nexpect height cup 10mm..\nexpect tilt brick ..5deg by 2s",
        ),
    );
    let cup = &m.loose_things()[0];
    assert_eq!((cup.name.as_str(), cup.mass.kg, cup.at.at_mm), ("cup", 0.12, [300.0, 0.0, 20.0]));
    // Filled evenly: its middle is half way up, its moments are those of a solid cylinder.
    assert!((cup.mass.centre_mm[2] - 47.5).abs() < 1e-9 && (cup.mass.inertia[2] - 0.12 * 0.035f64.powi(2) / 2.0).abs() < 1e-12);
    // 7850 kg/m3
    assert!((m.loose_things()[1].mass.kg - 0.785).abs() < 1e-9);
    assert_eq!(m.stands().len(), 1);
    let (arm, cup, brick, table) = (Object::Link(1), Object::Loose(0), Object::Loose(1), Object::Still(0));
    assert_eq!(m.friction(arm, cup), Some(0.9));
    assert_eq!(m.friction(cup, arm), Some(0.9));
    assert_eq!(m.friction(cup, table), Some(0.3));
    assert_eq!(m.friction(brick, table), None, "that of everything");
    let s = &m.scenarios[0];
    assert_eq!(s.places[&0].at_mm, [260.0, -80.0, 20.0]);
    // Without `at` on its middle.
    assert!(matches!(s.steps[0].action, MachineAction::Push { of, at_mm, .. } if of == cup && (at_mm[2] - 47.5).abs() < 1e-9));
    let checks: Vec<_> = s.expects.iter().map(|e| e.check.clone()).collect();
    assert_eq!(checks[0], MachineExpectation::TouchBy { of: [arm, cup], range: None, from: 0.0, by: 1.0 });
    assert!(
        matches!(checks[1], MachineExpectation::Touch { of, range: Some(r), from: 2.0, .. } if of == [cup, arm] && (r.min, r.max) == (2.0, 15.0))
    );
    assert!(matches!(checks[2], MachineExpectation::Touch { range: Some(r), to: 1.0, .. } if (r.min, r.max) == (0.0, 0.0)));
    assert!(matches!(checks[3], MachineExpectation::Stands { of, .. } if of == cup));
    assert!(matches!(checks[4], MachineExpectation::StandsBy { of, .. } if of == brick));
}

#[test]
fn scenes_that_make_no_sense() {
    let dir = project("scenes");
    let all = [
        ("link cup { cylinder 70mm x 95mm; loose at 300mm 0mm 20mm }\n", "", "E022 nobody knows what `cup` weighs"),
        ("link cup { cylinder 70mm x 95mm; mass 120g; loose }\n", "", "where is `cup` at the beginning?"),
        ("link cup { cylinder 70mm x 95mm; mass 120g; at 1mm 0mm 0mm; loose at 1mm 0mm 0mm }\n", "", "E031 `cup` stands at two places"),
        ("link cup { cylinder 70mm x 95mm; mass 120g; at 1mm 0mm 0mm }\n", "", "say `loose at 250mm 100mm 210mm` instead of `at`"),
        ("link cup { mass 120g; loose at 1mm 0mm 0mm }\n", "", "nobody knows what shape `cup` has"),
        ("link cup { cylinder 7mm x 9mm; pad 3mm at 0mm 0mm 0mm; loose at 1mm 0mm 0mm }\n", "", "a link of a scene has no `pad`"),
        ("link arm { cylinder 7mm x 9mm; mass 120g; loose at 1mm 0mm 0mm }\n", "", "E041"),
        ("link cup { cylinder 7mm x 9mm; mass 1g; loose at 1mm 0mm 0mm; color blue }\n", "", "expected a colour such as \"#202020\""),
        ("friction cap 0.3\n", "", "did you mean `cup`?"),
        ("friction cup cup 0.3\n", "", "`cup` does not touch itself"),
        ("friction base cup 0.3\n", "", "E070 `base` has no `pad`"),
        ("friction cup arm 0.3\nfriction arm cup 0.4\n", "", "E041 this friction is there twice"),
        ("friction 0.5\n", "", "E041 the friction of everything is there twice"),
        ("friction cup ground 0.5\n", "", "E040"),
        ("", "place table at 1mm 0mm 0mm", "E070 only what is `loose`"),
        ("", "place cup 1mm 0mm 0mm", "where does it stand?"),
        ("", "at 1s place cup at 1mm 0mm 0mm", "E070 things are put somewhere before a scenario begins"),
        ("", "at 1s push table 1N 0N 0N", "E070 nothing moves `table`"),
        ("", "expect base touches cup", "E070 `base` has no `pad`"),
        ("", "expect arm touches base", "are both of the machine"),
        ("", "expect arm never touches cup 2N..3N", "leave the range out"),
        ("", "expect height table 1mm..", "E070 nothing moves `table`"),
    ];
    let all: Vec<_> = all
        .into_iter()
        .map(|(scene, scenario, says)| {
            let cup = if scene.starts_with("link cup") { "" } else { CUP };
            (format!("{scene}{scenario}"), error(&dir.0, &with_scene(&format!("friction 0.6\n{TABLE}{cup}{scene}"), scenario)), says)
        })
        .collect();
    compare(&all);
    let none = error(&dir.0, &with_scene(CUP, "").replace("pad 10mm at 0mm 0mm 200mm", ""));
    assert!(none.contains("how well does what stands here hold `cup`?"), "{none}");
}

/// What something in a scene looks like is a solid that nobody makes.
#[test]
fn what_things_look_like() {
    let dir = project("looks");
    let solid =
        "solid Mug { brief \"mug\"; material \"ABS\"; cylinder outside 70mm x 95mm; cut cylinder inside 64mm x 95mm at 0mm 0mm 3mm }\n";
    let cup = "friction 0.6\nlink cup { body Mug; cylinder 70mm x 95mm; mass 120g; loose at 300mm 0mm 20mm }\n";
    let with =
        |scene: &str, more: &str| with_scene(&format!("{TABLE}{scene}"), "").replacen("machine ", &format!("{solid}{more}machine "), 1);
    let c = compiled(&dir.0, &with(cup, ""));
    let (m, bodies) = (c.machine.unwrap_or_else(|| panic!("{:#?}", c.diags.0)), c.bodies.unwrap());
    assert_eq!(m.loose_things()[0].body.as_deref(), Some("Mug"));
    assert!(bodies.solids.is_empty() && bodies.scenery.len() == 1, "{:?}", bodies.solids);
    // What the machine has as well is made.
    let both = with(cup, "").replace("material aluminium; pad", "body Mug; material aluminium; pad");
    let bodies = compiled(&dir.0, &both).bodies.unwrap();
    assert!(bodies.solids.len() == 1 && bodies.scenery.is_empty());
    let still = cup.replace("loose at", "at").replace(" mass 120g;", "");
    let all = [
        (still.as_str(), "", "E031 `cup` stands still"),
        (&cup.replace("Mug", "Mugg"), "", "did you mean `Mug`?"),
        (&cup.replace("Mug", "Set"), "assembly Set { put Mug }\n", "E031 Set is an assembly, and `cup` looks like one solid"),
    ];
    let all: Vec<_> = all.iter().map(|(scene, more, says)| (scene.to_string(), error(&dir.0, &with(scene, more)), *says)).collect();
    compare(&all);
}

/// What a camera tells from another thing, and how long its picture takes to whoever looks.
#[test]
fn what_a_camera_has_to_know() {
    let dir = project("seen");
    let scene = "friction 0.6\nlink table { box 400mm x 400mm x 20mm; at 300mm 0mm 0mm; color \"#a0522d\" }\n\
                 link cup { cylinder 70mm x 95mm; mass 120g; loose at 300mm 0mm 20mm; color \"#2b5fb0\" }\n\
                 link brick { box 9mm x 9mm x 9mm; mass 1g; loose at 400mm 0mm 20mm }\n";
    let m = machine(&dir.0, &with_scene(scene, ""));
    let colours: Vec<_> =
        m.stands().iter().map(|s| &s.color).chain(m.loose_things().iter().map(|l| &l.color)).map(Option::as_deref).collect();
    assert_eq!(colours, [Some("#a0522d"), Some("#2b5fb0"), None]);
    let lit = machine(&dir.0, &with_scene(&format!("light 50lx\n{scene}"), ""));
    assert_eq!((m.scene.unwrap().light_lx, lit.scene.unwrap().light_lx), (None, Some(50.0)));
    compare(&[("dark".to_string(), error(&dir.0, &with_scene(&format!("light 0lx\n{scene}"), "")), "E021")]);

    let write = |path: &str, text: &str| {
        std::fs::create_dir_all(dir.0.join(path).parent().unwrap()).unwrap();
        std::fs::write(dir.0.join(path), text).unwrap();
    };
    write("eye/nihilo.toml", "[device]\nname = \"eye\"\n");
    write("eye/hw/main.nhl", "use a/glass\ndevice Eye {\n    net GND ground\n    eye: Glass\n}\n");
    write(
        "eye/packages/a/glass/package.nhl",
        "package \"1.0.0\"\nbrief \"a camera\"\npart Glass {\n    class sensor\n    off-board\n    body 25mm x 24mm x 7mm\n    source { maker \"a\"; mpn \"b\"; supplier \"c\" }\n\
         lens { at 0mm 0mm 7mm; looks z up y; view 66deg x 41deg; pixels 1280 x 720; mode 1280 x 720 at 50Hz }\n}\n",
    );
    let with = |eye: &str, hub: &str| {
        let source = whole(&format!("{ARM}eye: Eye {{ on arm; mass 4g; {eye} }}\n{hub}"), "");
        source.replacen("use ", "use eye ", 1)
    };
    let late = |eye: &str| machine(&dir.0, &with(eye, "")).units.iter().find(|u| u.name == "eye").unwrap().late;
    assert_eq!((late("late 60ms"), late("")), (Some(0.06), None));
    let all = [
        ("late 0ms", "", "E021"),
        ("late 3s", "", "E021 a picture that comes 3 s late"),
        ("late 60", "", "E021"),
        ("late 1ms; late 2ms", "", "E041 `late` is given twice"),
        ("", "other: Hub { on arm; mass 1g; late 60ms }\n", "E031 `Hub` has no camera whose pictures could be late"),
    ];
    let all: Vec<_> = all.iter().map(|(eye, hub, says)| (format!("{eye}{hub}"), error(&dir.0, &with(eye, hub)), *says)).collect();
    compare(&all);
}
