//! One small device per rule. The base design is clean; every test breaks
//! exactly one thing.

use nihilo_ir::{Design, Diags};
use nihilo_lang::{Project, Registry, compile};
use std::path::Path;

fn design(source: &str) -> Design {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut project = Project::detached();
    project.registry = Registry::default();
    project.registry.add_dir(&here.join("../nihilo-lang/tests/registry"));
    project.registry.add_dir(&here.join("tests/registry"));
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}
fn check(source: &str) -> Diags {
    nihilo_check::check(&design(source))
}

/// A regulator, a gate and a pulled-up input, all correct.
const BASE: &str = "
    net VIN 5V
    net V3 3.3V
    net GND ground
    j: Jack
    j.P -- VIN
    j.N -- GND
    reg: Reg33
    reg.IN -- VIN
    reg.OUT -- V3
    reg.GND -- GND
    g: Gate
    g.VCC -- V3
    g.GND -- GND
    g.EN -- V3
    g.A -- ra: Res(10k) -- V3
    board { size 40mm x 40mm; test-points none; place j edge left }
    limits { ambient 0C..50C; supply-current 100mA }
";

/// Two plugs pull at a board.
const HELD: &str = "board { screws \"M2\" inset 3mm }";

fn with(extra: &str) -> Vec<String> {
    codes(&format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\n{extra}\n}}"))
}
fn without(line: &str) -> Vec<String> {
    assert!(BASE.contains(line));
    codes(&format!("use checked\ndevice T {{ {} }}", BASE.replace(line, "")))
}
fn codes(source: &str) -> Vec<String> {
    names(check(source))
}
fn names(found: Diags) -> Vec<String> {
    let mut v: Vec<String> = found.0.into_iter().map(|d| d.code).collect();
    v.dedup();
    v
}
/// Codes that only warn are marked with a `?`.
fn severity(source: &str) -> Vec<String> {
    let mark = |d: &nihilo_ir::Diag| if d.severity == nihilo_ir::Severity::Error { "" } else { "?" };
    check(source).0.iter().map(|d| format!("{}{}", d.code, mark(d))).collect()
}
/// The base with some of its words replaced.
fn changed(old: &str, new: &str) -> String {
    assert!(BASE.contains(old), "{old}");
    format!("use checked\nuse chip/tiny\ndevice T {{ {} }}", BASE.replace(old, new))
}

/// What we show as examples has to pass our own rules, without a warning.
#[test]
fn examples_are_sound() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let sound = |project: &Project| {
        let c = compile(project);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let found = nihilo_check::check(&d);
        assert!(found.0.is_empty(), "{}", found.render(&c.sources));
    };
    sound(&Project::load(&root.join("examples/sentinel")).unwrap());
    let guide = std::fs::read_to_string(root.join("docs/LANGUAGE.md")).unwrap();
    let mut blocks = guide.split("\n```").skip(1).step_by(2).filter_map(|b| b.split_once('\n'));
    let mut example = |mark: &str| blocks.find(|(_, b)| b.contains(mark)).unwrap().1.to_string();
    let device = example("device Sentinel {");
    let rest = ["board {", "enclosure {", "harness {"].map(&mut example).join("\n");
    let day = example("scenario too-hot for");
    let mut project = Project::detached();
    // The guide shows no firmware.
    project.manifest.device.firmware = vec!["fw/main.c".into()];
    project.overlay.insert("fw/main.c".into(), String::new());
    project.overlay.insert("hw/main.nhl".into(), format!("{}{rest}\n}}\n{day}", device.trim_end().strip_suffix('}').unwrap()));
    sound(&project);
}

#[test]
fn clean_design_is_silent() {
    assert_eq!(with(""), [""; 0]);
    // An LED at a sensible current, from the supply and from the gate.
    assert_eq!(with("V3 -- r: Res(1k) -- d: Glow -- GND\ng.Y -- r2: Res(1k) -- d2: Glow -- GND"), [""; 0]);
}

#[test]
fn power() {
    assert_eq!(without("g.VCC -- V3"), ["C001"]);
    let open =
        |line: &str| check(&format!("use checked\ndevice T {{ {} }}", BASE.replace(&format!(" {line}\n"), "\n"))).0.remove(0).message;
    assert_eq!(open("g.VCC -- V3"), "g.VCC has no supply");
    assert_eq!(open("g.GND -- GND"), "g.GND is not wired to ground");
    assert_eq!(without("g.EN -- V3"), ["C001"]);
    assert_eq!(with("g.NC -- V3"), ["C001"]);
    assert_eq!(with("r: Res(1k)\nr.A -- V3"), ["C002"]);
    assert_eq!(with("g2: Gate\ng2.VCC -- net_x\nnet net_x 2.5V\ng2.GND -- GND\ng2.EN -- net_x\ng2.A -- net_x"), ["C006"]);
    // Even without a supply pin: somebody forgot to wire this net.
    assert_eq!(with("net V2 2.5V\nV2 -- r: Res(10k) -- GND"), ["C006"]);
    // The lower supply of an amplifier or a multiplexer is at home on ground.
    assert_eq!(with("s: Split\ns.VEE -- GND\ns.VDD -- V3\ns.VSS -- GND"), [""; 0]);
    // A Zener diode behind a resistor makes a supply, if it is of that voltage and the right way round.
    let shunt =
        |volts: &str, diode: &str| with(&format!("net own {volts}\nVIN -- r: Watt(1k) -- own\n{diode}\nown -- load: Watt(10k) -- GND"));
    assert_eq!(shunt("3.3V", "own -- z: Zener -- GND"), [""; 0]);
    assert_eq!(shunt("2.5V", "own -- z: Zener -- GND"), ["C006"]);
    assert_eq!(shunt("3.3V", ""), ["C006"]);
    assert_eq!(with("net low -5V\ns: Split\ns.VEE -- low\ns.VDD -- V3\ns.VSS -- GND"), ["C006"]);
    assert_eq!(with("m: Gate\nm.VCC -- VIN\nm.GND -- GND\nm.EN -- VIN\nm.A -- GND"), ["C004"]);
    assert_eq!(
        with(&format!(
            "{HELD}\nnet V1 1.5V\nm: Gate\nm.VCC -- V1\nm.GND -- GND\nm.EN -- V1\nm.A -- GND\nr: Res(1k)\nj2: Jack {{ edge right }}\nj2.P -- VIN\nj2.N -- V1\nr.A -- V1\nr.B -- GND"
        )),
        ["C003"]
    );
}

/// Whoever plugs a brick of 24 V into a net of 12 V has all rules look at the wrong voltage.
#[test]
fn a_brick_on_the_wrong_net() {
    let of = |volts: &str, net: &str| {
        let brick = "part Brick { class harness; param volts voltage 12V; pin 1 P power-out; pin 2 N ground }";
        let more = format!("net W {net}\nharness {{ b: Brick({volts})\nb.P -- W\nb.N -- GND }}\nw: Jack\nw.P -- W\nw.N -- GND");
        let all = check(&format!("use checked\n{brick}\ndevice T {{ {BASE}\n{more}\n}}"));
        all.0.iter().filter(|d| d.code == "C003").map(|d| d.message.clone()).collect::<Vec<_>>()
    };
    assert_eq!(of("24V", "12V"), ["b gives 24V to W, which is declared as 12V"]);
    assert_eq!(of("5V", "8V..25V"), ["b gives 5V to W, which is declared as 8V..25V"]);
    for (volts, net) in [("12V", "12V"), ("12V", "8V..25V"), ("8V", "8V..25V"), ("24V", "8V..25V"), ("5V", "5.2V")] {
        assert_eq!(of(volts, net), [""; 0], "{volts} on {net}");
    }
}

/// Each rule takes the end of the range that is worse for it.
#[test]
fn a_supply_with_a_range() {
    let of = |volts: &str| {
        let source = format!("use checked\ndevice T {{ {}\n}}", BASE.replace("net VIN 5V", &format!("net VIN {volts}")));
        check(&source).0.iter().map(|d| format!("{} {}", d.code, d.message)).collect::<Vec<_>>()
    };
    let none: [&str; 0] = [];
    assert_eq!(of("4.5V..6V"), none);
    // Only the lower end is too low for 3.3 V: a warning, after the errors. What the device takes leaves some 80 mV in half an ohm.
    let below =
        |volts: &str| format!("C024 below {volts} at VIN reg no longer holds V3: its 3.3V go down with it (with VIN at the lower end)");
    assert_eq!(of("2.2V..6V"), ["C003 reg.IN gets 2.2V but needs 2.5V..6V (with VIN at the lower end)".to_string(), below("3.375V")]);
    assert_eq!(of("4V..6.4V"), ["C003 reg.IN gets 6.4V but needs 2.5V..6V (with VIN at the upper end)"]);
    assert_eq!(of("4V..7V"), ["C004 7V on reg.IN destroys it (with VIN at the upper end)"]);
    // Both ends are wrong, each in its way.
    let lower = "C003 reg.IN gets 2V but needs 2.5V..6V (with VIN at the lower end)".to_string();
    assert_eq!(of("2V..7V"), [lower, "C004 7V on reg.IN destroys it (with VIN at the upper end)".into(), below("3.382V")]);
    // What is wrong at both in the same way is said once.
    assert_eq!(of("7V..8V").iter().filter(|x| x.starts_with("C004")).count(), 1);
}

/// A linear regulator whose input has sunk does not reach the upper end of what it makes: its output may go 0.3 V above the input.
#[test]
fn a_regulator_makes_no_more_than_it_gets() {
    let of = |volts: &str| {
        let base = BASE.replace("net VIN 5V", &format!("net VIN {volts}")).replace("Reg33", "Reg33Low");
        let source = format!("use checked\ndevice T {{ {base}\n}}");
        check(&source).0.iter().filter(|d| d.code == "C004").map(|d| d.message.clone()).collect::<Vec<_>>()
    };
    assert_eq!(of("3V..4.2V"), [""; 0]);
    assert_eq!(of("2.7V..4.2V"), [""; 0]);
    // Another supply may hold its output higher than it ever comes by itself.
    let held = BASE.replace("net VIN 5V", "net VIN 4.3V").replace("net V3 3.3V", "net V3 5V").replace("Reg33", "Reg33Low");
    let source = format!("use checked\nuse world/bench\ndevice T {{ {held}\nharness {{ b: Bench; b.P -- V3; b.N -- GND }} }}");
    let told = check(&source).0;
    assert!(told.iter().any(|d| d.code == "C004" && d.message.contains("reg.OUT")), "{told:?}");
}

/// A regulator keeps its output between two voltages, not at the one the net is named for.
#[test]
fn what_a_regulator_makes_of_3v3() {
    let fed = |part: &str, more: &str| {
        let source = format!("use checked\ndevice T {{ {BASE}\nx: {part}\nx.VCC -- V3\nx.GND -- GND\n{more}\n}}");
        check(&source).0.iter().map(|d| format!("{} {:?}: {}", d.code, d.severity, d.message)).collect::<Vec<_>>()
    };
    assert_eq!(fed("Fussy", ""), ["C003 Warning: reg.OUT makes 3.25V..3.35V, and x.VCC needs 3.3V..3.6V"]);
    assert_eq!(fed("Frail", ""), ["C004 Error: x.VCC may get 3.35V from reg.OUT and does not survive that"]);
    // A bench supply is as good as its number.
    let source = format!(
        "use checked\ndevice T {{ {BASE}\n{HELD}\nx: Fussy\nx.VCC -- V2\nx.GND -- GND\nnet V2 3.3V\nk: Jack {{ edge right }}\nk.P -- V2\nk.N -- GND\n}}"
    );
    assert_eq!(codes(&source), [""; 0]);
}

/// An adjustable regulator makes what its two resistors say, not all that it could.
/// The formula is that of every document of an LM317: 1.25 V x (1 + low / top) + 50 uA x low.
#[test]
fn what_two_resistors_make_of_a_regulator() {
    let said = |divider: &str| {
        let source = format!(
            "use checked\ndevice T {{\nnet GND ground\nnet VIN 12V\nnet V5 5V\nj: Jack {{ edge left }}\nj.P -- VIN\nj.N -- GND\n\
             a: RegAdj\na.IN -- VIN\na.OUT -- V5\n{divider}\nx: Reg33\nx.IN -- V5\nx.GND -- GND\nnet V3 3.3V\nx.OUT -- V3\n}}"
        );
        let told = check(&source).0;
        told.iter().filter(|d| ["C003", "C004"].contains(&d.code.as_str())).map(|d| format!("{} {}", d.code, d.message)).collect::<Vec<_>>()
    };
    let divider = |top: &str, low: &str| said(&format!("V5 -- t: Watt({top}) -- a.ADJ -- l: Watt({low}) -- GND"));
    // 5.087 V, and 4 % more at most.
    assert_eq!(divider("270", "820"), [""; 0]);
    // 1.25 V x (1 + 1200 / 240) + 0.06 V = 7.56 V, whatever the net is called: x bears 6.5 V.
    assert_eq!(divider("240", "1.2k"), ["C004 x.IN may get 7.862V from a.OUT and does not survive that"]);
    // 2.55 V, and less than x works from at the lowest.
    assert_eq!(divider("1k", "1k"), ["C003 a.OUT makes 2.448V..2.652V, and x.IN needs 2.5V..6V"]);
    // Something else sets it: only the voltage of the net is known, and the simulation shows the rest.
    assert_eq!(said("V5 -- t: Watt(270) -- a.ADJ -- l: Watt(820) -- GND\na.ADJ -- m: Watt(10k) -- V3"), [""; 0]);
}

/// What the last module in a row passes on may lead nowhere, a net of the device not.
/// A socket for 5 V may bring 5.5 V, straight or through a fuse.
#[test]
fn what_a_socket_may_bring() {
    let told = |text: &str| {
        check(&format!("use checked\ndevice T {{\nnet GND ground\nnet V5 5V\nu: Socket5 {{ edge right }}\nu.GND -- GND\n{text}\n}}"))
    };
    let said = |text: &str| told(text).0.iter().map(|d| format!("{} {:?}: {}", d.code, d.severity, d.message)).collect::<Vec<_>>();
    let lamp = |part: &str| format!("x: {part}\nx.VSS -- GND\n");
    let straight = "u.VBUS -- V5\nx.VDD -- V5";
    let destroyed = "C004 Error: x.VDD may get 5.5V from u.VBUS and does not survive that";
    assert_eq!(said(&(lamp("Lamp5") + straight)), [destroyed]);
    assert_eq!(said(&(lamp("Lamp5") + "net IN 5V\nu.VBUS -- IN\nIN -- f: Fuse -- V5\nx.VDD -- V5")), [destroyed]);
    assert_eq!(said(&(lamp("Lamp6") + straight)), ["C003 Warning: u.VBUS brings 4.75V..5.5V, and x.VDD needs 4.9V..6V"]);
    // Behind a regulator the socket is out of the matter.
    let behind = "u.VBUS -- V5\nnet V3 3.3V\nreg: Reg33\nreg.IN -- V5\nreg.GND -- GND\nreg.OUT -- V3\nx.VDD -- V3";
    assert!(said(&(lamp("Lamp5") + behind)).iter().all(|m| !m.starts_with("C004")));
}

/// Twelve lamps of 36 mA behind a switch whose resistor asks for 1 A or 0.4 A, and may get a quarter less.
#[test]
fn lamps_behind_a_limit() {
    let said = |ohms: &str| {
        let lamps: String = (0..12).map(|i| format!("l{i}: Greedy\nl{i}.VDD -- LIT\nl{i}.VSS -- GND\n")).collect();
        let source = format!(
            "use checked\ndevice T {{ {BASE}\nnet LIT 5V\ns: Limiter\ns.IN -- VIN\ns.GND -- GND\ns.OUT -- LIT\ns.SET -- rs: Res({ohms}) -- GND\n{lamps} }}"
        );
        let told = check(&source);
        told.0
            .iter()
            .filter(|d| d.code == "C024")
            .map(|d| format!("{} ({})", d.message, d.help.as_deref().unwrap_or("")))
            .collect::<Vec<_>>()
    };
    assert_eq!(said("1k"), [""; 0]);
    assert_eq!(said("2.2k"), ["s may stop at 340.9mA already, and what is behind it takes up to 432mA (1.736kΩ at most at s.SET)"]);
}

/// What has a price is paid for, also where a needle touches it. A bare pad costs nothing and has no number.
#[test]
fn a_test_point_that_is_bought() {
    let limited = |more: &str| {
        let d = design(&format!("use checked\nuse passive\ndevice T {{ {BASE}\nlimits {{ cost 5USD }}\n{more}\n}}"));
        let told: Vec<_> = nihilo_check::check(&d).0.iter().map(|d| d.code.to_string()).filter(|c| c == "C043" || c == "C041").collect();
        (d.bom(1).iter().any(|l| l.source.mpn == "SPRING"), told)
    };
    let bare = limited("t: TestPoint\nt.P -- V3");
    assert!(!bare.0 && !bare.1.contains(&"C043".to_string()), "{bare:?}");
    let bought = limited("t: Spring\nt.P -- V3");
    assert!(bought.0 && bought.1.contains(&"C043".to_string()), "{bought:?}");
}

#[test]
fn an_output_to_spare() {
    let stage = "module Stage {\nport vcc 3.3V\nport gnd ground\nport in\nport out\ng: Gate\ng.VCC -- vcc\ng.GND -- gnd\n\
                 g.EN -- vcc\nin -- g.A\ng.Y -- out\n}";
    let row = "a: Stage\nb: Stage\na.vcc -- V3\nb.vcc -- V3\na.gnd -- GND\nb.gnd -- GND\ng.Y -- a.in\na.out -- b.in";
    let device = |more: &str| codes(&format!("use checked\n{stage}\ndevice T {{ {BASE}\n{row}\n{more}\n}}"));
    assert_eq!(device(""), [""; 0]);
    assert_eq!(device("net ready\nb.out -- ready"), ["C002"]);
    // Nor need anybody listen to what a module could tell with its open drain. Of a net of the device that is not known.
    let teller =
        "module Told {\nport vcc 3.3V\nport gnd ground\nport good\nt: Teller\nt.VCC -- vcc\nt.GND -- gnd\nt.IN -- vcc\nt.GOOD -- good\n}";
    let told = |rest: &str| codes(&format!("use checked\n{teller}\ndevice T {{ {BASE}\nx: Told\nx.vcc -- V3\nx.gnd -- GND\n{rest} }}"));
    assert_eq!(told(""), [""; 0]);
    assert_eq!(told("net READY\nx.good -- READY"), ["C002"]);
}

/// The compiler has added what the datasheet asks for, a search changed it.
#[test]
fn capacitors_stay_as_large_as_the_datasheet_wants_them() {
    let mut d = design(&format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\nmcu: Tiny\nmcu.VDD -- V3\nmcu.VSS -- GND\n}}"));
    let c = d.part_by_path("mcu.c_vdd").unwrap();
    let before = names(nihilo_check::check(&d));
    let mut added = |farads: f64| {
        d.parts[c].value.as_mut().unwrap().value = farads;
        let found = nihilo_check::check(&d);
        found.0.into_iter().filter(|x| !before.contains(&x.code)).map(|x| format!("{} {}", x.code, x.message)).collect::<Vec<_>>()
    };
    assert_eq!(added(10e-6), [""; 0]);
    assert_eq!(added(51e-9), [""; 0]);
    assert_eq!(added(10e-9), ["C015 mcu.c_vdd has 10nF, but mcu.VDD asks for 100nF"]);
}

/// A chip whose ground is not that of the device has its capacitor there, and that one is judged.
#[test]
fn a_capacitor_is_judged_at_the_ground_of_its_chip() {
    let low = "net low\nmcu: Tiny\nmcu.VDD -- V3\nmcu.VSS -- low\nlow -- shunt: Res(1k) -- GND";
    let mut d = design(&format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\n{low}\n}}"));
    let c = d.part_by_path("mcu.c_vdd").unwrap();
    d.parts[c].value.as_mut().unwrap().value = 10e-9;
    let found = nihilo_check::check(&d).0;
    assert!(found.iter().any(|x| x.code == "C015" && x.message.contains("mcu.c_vdd has 10nF")), "{found:?}");
}

#[test]
fn capacitors_are_of_the_kind_that_the_datasheet_names() {
    let picky = "p: Picky\np.VCC -- V3\np.GND -- GND\n";
    assert_eq!(with(picky), [""; 0]);
    let mut d = design(&format!("use checked\ndevice T {{ {BASE}\n{picky}\n}}"));
    let pump = d.part_by_path("p.c_cp").unwrap();
    let ends: Vec<&str> = d.parts[pump].pins.iter().map(|n| d.nets[n.unwrap()].name.as_str()).collect();
    assert_eq!(ends, ["p.CP", "p.CN"]);

    let said = |d: &Design| nihilo_check::check(d).0.into_iter().filter(|x| x.code == "C015").map(|x| x.message).collect::<Vec<_>>();
    let supply = d.part_by_path("p.c_vcc").unwrap();
    for (ohms, wanted) in [(0.004, 1), (0.005, 0), (0.2, 0), (0.3, 1)] {
        d.parts[supply].elements[0].params.insert("esr".into(), ohms);
        assert_eq!(said(&d).len(), wanted, "{ohms}: {:?}", said(&d));
    }
    d.parts[supply].elements[0].params.insert("esr".into(), 0.01);
    d.parts[pump].value.as_mut().unwrap().value = 1e-6;
    assert_eq!(said(&d), ["1uF is on p.CP, which bears 200nF at most"]);

    // Of its own it counts if it lies there; and everything on the net counts together.
    assert_eq!(with(&format!("{picky}V3 -- a: Cap(10uF) -- GND")), ["C015"]);
    // Between a pin and ground it is not the one that goes to the other pin; next to that one a small one may lie.
    let astray = |farads: &str| said(&design(&format!("use checked\ndevice T {{ {BASE}\n{picky}p.CP -- a: Small({farads}) -- GND }}")));
    assert_eq!(astray("100nF"), ["a leads from p.CP to GND, but p.CP asks for its capacitor to p.CN"]);
    assert_eq!(astray("1nF"), [""; 0]);
    let own = format!("{picky}p.CP -- c: Cap(100nF) -- p.CN\n");
    assert_eq!(with(&format!("{own}board {{ place c near p.CP }}")), [""; 0]);
    let d = design(&format!("use checked\ndevice T {{ {BASE}\n{own}board {{ place c near p.CP }}\n}}"));
    assert!(d.part_by_path("p.c_cp").is_none());
}

/// AN2867 of STMicroelectronics: C1 = C2 = 2 (CL - Cs), and two alike are half of one.
#[test]
fn a_crystal_gets_the_load_it_is_made_for() {
    // Ends without a capacitor lead nowhere, which is another rule's.
    let quartz = |caps: &str| {
        let found = with(&format!("net XI\nnet XO\nXI -- y: Quartz -- XO\n{caps}"));
        found.into_iter().filter(|c| c != "C002").collect::<Vec<_>>()
    };
    let two = |c: &str| quartz(&format!("XI -- ca: Small({c}) -- GND\nXO -- cb: Small({c}) -- GND"));
    assert_eq!(two("15pF"), [""; 0]);
    assert_eq!(two("18pF"), [""; 0]);
    // Whoever takes the number of the datasheet for that of each capacitor is still near enough; three times it is not.
    assert_eq!(two("33pF"), ["C061"]);
    assert_eq!(two("4.7pF"), ["C061"]);
    assert_eq!(quartz(""), ["C061"]);
    // One alone leads nowhere for the current of the crystal, one from end to end does.
    assert_eq!(quartz("XI -- ca: Small(15pF) -- GND"), ["C061"]);
    assert_eq!(quartz("XI -- ca: Small(8.2pF) -- XO"), [""; 0]);
}

/// RM0440, 7.2.1: software that has set HSEON waits for HSERDY, and without a crystal that never comes.
#[test]
fn a_chip_and_its_crystal_know_each_other() {
    let on = |chip: &str, wires: &str| {
        let found = with(&format!("m: Clocked{chip}\nm.VCC -- V3\nm.GND -- GND\nnet XI\nnet XO\nm.XI -- XI\n{wires}"));
        found.into_iter().filter(|c| c == "C065").collect::<Vec<_>>()
    };
    let loads = "XI -- ca: Small(15pF) -- GND\nXO -- cb: Small(15pF) -- GND";
    let straight = format!("m.XO -- XO\nXI -- y: Quartz -- XO\n{loads}");
    let spared = format!("m.XO -- rx: Res(1k) -- XO\nXI -- y: Quartz -- XO\n{loads}");
    assert_eq!(on("(hse: 8MHz)", &straight), [""; 0]);
    assert_eq!(on("(hse: 8MHz)", &spared), [""; 0]);
    assert_eq!(on("", &format!("m.XO -- XO\n{loads}")), [""; 0]);
    // The hint names no frequency that nobody has said: this one may be the crystal of a clock.
    let source = format!(
        "use checked\nuse chip/tiny\ndevice T {{ {BASE}\nm: Clocked\nm.VCC -- V3\nm.GND -- GND\nnet XI\nnet XO\nm.XI -- XI\n{}\n}}",
        straight.replace("Quartz", "Fork")
    );
    let hint = check(&source).0.into_iter().find(|d| d.code == "C065").and_then(|d| d.help);
    assert_eq!(hint.as_deref(), Some("say with `hse` what frequency it has"));
    // Not told, told of another one, not there, and with only one end at the chip
    assert_eq!(on("", &straight), ["C065"]);
    assert_eq!(on("(hse: 16MHz)", &straight), ["C065"]);
    assert_eq!(on("(hse: 8MHz)", &format!("m.XO -- XO\n{loads}")), ["C065"]);
    assert_eq!(on("(hse: 8MHz)", &format!("XI -- y: Quartz -- XO\n{loads}")), ["C065"]);
}

#[test]
fn signals() {
    assert_eq!(with("g2: Gate\ng2.VCC -- V3\ng2.GND -- GND\ng2.EN -- V3\ng2.A -- V3\ng.Y -- g2.Y"), ["C007"]);
    assert_eq!(with("g.Y -- V3"), ["C008"]);
    assert_eq!(
        with("g2: Gate\ng2.VCC -- V3\ng2.GND -- GND\ng2.EN -- V3\nnet LOOSE\ng2.A -- LOOSE\nLOOSE -- c: Cap(100nF) -- GND"),
        ["C011"]
    );
    assert_eq!(without("g.A -- ra: Res(10k) -- V3"), ["C011"]);
}

/// Chips with all of the 45 ohm inside forbid what others ask for.
#[test]
fn what_stands_in_a_line() {
    let found = |need: &str, line: &str| {
        let chip = format!(
            "part Babbler {{ class other; pin 1 VCC power-in operating 3V..4V; pin 2 GND ground; pin 3 DP bidir supply VCC vih 2V vil 0.8V; pin 4 DM bidir supply VCC vih 2V vil 0.8V; {need}; footprint \"F\" {{ dual 4 pitch 1mm span 4mm pad 1mm x 0.5mm rect }}; body 3mm x 3mm x 1mm }}"
        );
        let choke = "part LineBoth { class inductor; pin 1 A passive; pin 2 B passive; pin 3 C passive; pin 4 D passive; model { resistor one A B ohms 0.3ohm; resistor other C D ohms 0.3ohm }; footprint \"F\" { dual 4 pitch 1mm span 4mm pad 1mm x 0.5mm rect }; body 3mm x 3mm x 1mm }";
        let bead = "part Bead { class inductor; pin 1 A passive; pin 2 B passive; model { inductor l A B henries 1uH dcr 0.1ohm }; footprint \"F\" { dual 2 pitch 1mm span 4mm pad 1mm x 0.5mm rect }; body 3mm x 3mm x 1mm }";
        let any = "part Any { class resistor; param ohms resistance; pin 1 A passive; pin 2 B passive; model { resistor r A B ohms ohms }; footprint \"F\" { dual 2 pitch 1mm span 4mm pad 1mm x 0.5mm rect }; body 3mm x 3mm x 1mm }";
        let out = check(&format!(
            "use checked\n{chip}\n{choke}\n{bead}\n{any}\ndevice T {{ {BASE}\nnet DP\nnet MID\nt: Babbler\nt.VCC -- V3\nt.GND -- GND\nplug: Jack\nplug.P -- DP\nplug.N -- GND\n{line}\n}}"
        ));
        out.0.into_iter().filter(|d| d.code == "C085").map(|d| d.message).collect::<Vec<_>>()
    };
    let (none, some) = ("need series DP none", "need series DP 22ohm..33ohm");
    let straight = "t.DP -- DP";
    let with = |ohms: &str| format!("r: Any(ohms: {ohms})\nt.DP -- r.A\nr.B -- DP");
    assert_eq!(found(none, straight), Vec::<String>::new());
    assert_eq!(found(none, "both: LineBoth\nt.DP -- both.A\nboth.B -- DP"), Vec::<String>::new());
    // A resistor that pulls is beside the line, and not in it.
    assert_eq!(found(none, "t.DP -- DP\nr: Any(ohms: 1.5k)\nDP -- r.A\nr.B -- V3"), Vec::<String>::new());
    assert_eq!(
        found(none, &with("22ohm")),
        ["between t.DP and plug.P stands r (22Ω); the maker wants nothing at all there, no resistor either"]
    );
    assert_eq!(found(none, "bead: Bead\nt.DP -- bead.A\nbead.B -- DP").len(), 1);
    assert_eq!(found(none, "both: LineBoth\nt.DP -- both.A\nboth.B -- MID\nr: Any(ohms: 22ohm)\nMID -- r.A\nr.B -- DP").len(), 1);
    assert_eq!(found(some, &with("27ohm")), Vec::<String>::new());
    assert_eq!(found(some, straight), ["between t.DP and plug.P stands nothing; the maker wants 22Ω to 33Ω there"]);
    assert_eq!(found(some, &with("100ohm")).len(), 1);
    // A line that leads nowhere, and a package that says nothing.
    assert_eq!(found(none, "r: Any(ohms: 22ohm)\nt.DP -- r.A\nr.B -- MID"), Vec::<String>::new());
    assert_eq!(found("need access DP", &with("22ohm")), Vec::<String>::new());
}

/// Some chips have a ground of their own beside that of the device, and inputs are set by tying them to it.
#[test]
fn what_a_chip_holds_itself() {
    let found = |line: &str| {
        let extra =
            format!("g2: Efuse\ng2.VCC -- V3\ng2.GND -- GND\ng3: Efuse\ng3.VCC -- V3\ng3.GND -- GND\ng3.SET -- GND\nnet OWN\n{line}");
        let part = "part Efuse { class other; pin 1 VCC power-in operating 3V..4V; pin 2 GND ground; pin 3 SET input vih 1.2V vil 1.1V absolute -0.3V..4V; pin 4 RTN analog; footprint \"F\" { dual 4 pitch 1mm span 4mm pad 1mm x 0.5mm rect }; body 3mm x 3mm x 1mm }";
        codes(&format!("use checked\n{part}\ndevice T {{ {BASE}\n{extra}\n}}"))
    };
    let tied = |line: &str| found(line).contains(&"C011".to_string());
    assert!(!tied("g2.SET -- OWN -- g2.RTN"));
    assert!(!tied("g2.SET -- r: Res(1k) -- OWN -- g2.RTN"));
    // That of another chip says nothing about it.
    assert!(tied("g2.SET -- OWN -- g3.RTN"));
    assert!(tied("g2.SET -- OWN"));
    // What a divider leaves over it is not the whole supply.
    let divided = |low: &str| {
        let found = found(&format!("VIN -- r1: Watt(10k) -- g2.SET -- r2: Watt(4.7k) -- OWN\n{low}"));
        found.contains(&"C010".to_string())
    };
    assert!(!divided("OWN -- g2.RTN"));
    assert!(divided("OWN -- g3.RTN"));
}

#[test]
fn dividers() {
    // 5 V over 10k and 22k leaves 3.44 V, over 10k and 68k 4.36 V.
    let part = "g2: Gate\ng2.VCC -- V3\ng2.GND -- GND\ng2.EN -- V3\n";
    let halves = |low: &str| with(&format!("{part}VIN -- t: Watt(10k) -- g2.A -- b: Watt({low}) -- GND"));
    assert_eq!(halves("22k"), [""; 0]);
    assert_eq!(halves("68k"), ["C010"]);
    assert_eq!(halves("4.7k"), ["C009"]);
}

/// A diode across the load of a full bridge is a short for one of the two directions, unless the bridge is wired
/// never to take that.
#[test]
fn a_diode_across_a_bridge() {
    let two = |second: &str| {
        with(&format!("b: Bridge\nb.VM -- VIN\nb.GND -- GND\nb.IN1 -- g.Y\nb.IN2 -- {second}\nb.OUT2 -- d: Freewheel -- b.OUT1"))
    };
    assert_eq!(two("GND"), [""; 0]);
    assert_eq!(two("g.Y"), ["C020"]);
}

/// An input that watches for too much voltage is low as long as all is well. What lies between its two
/// thresholds is no level, and what logic makes of it still has to be read.
#[test]
fn a_divider_for_too_much() {
    let watches = |low: &str| with(&format!("w: Guard\nw.GND -- GND\nVIN -- t: Watt(10k) -- w.OVLO -- b: Watt({low}) -- GND"));
    assert_eq!(watches("2.2k"), [""; 0]); // 0.9 V of 5 V
    assert_eq!(watches("3k"), ["C009"]); // 1.15 V
    // The upper arm is two resistors where one alone would not stand 65 V.
    assert_eq!(with("w: Guard\nw.GND -- GND\nVIN -- t: Watt(9k) -- m: Watt(1k) -- w.OVLO -- b: Watt(2.2k) -- GND"), [""; 0]);
    assert_eq!(with("w: Guard\nw.GND -- GND\ng.Y -- t: Watt(9k) -- m: Watt(1k) -- w.OVLO -- b: Watt(2.2k) -- GND"), ["C009"]);
    assert_eq!(with("w: Guard\nw.GND -- GND\ng.Y -- t: Watt(10k) -- w.OVLO -- b: Watt(2.2k) -- GND"), ["C009"]);
}

/// A resistor in series with a button divides what the pull-up leaves.
#[test]
fn a_low_level_that_is_none() {
    let part = "g2: Gate\ng2.VCC -- V3\ng2.GND -- GND\ng2.EN -- V3\nV3 -- up: Watt(10k) -- g2.A\n";
    let key = |ohms: &str| with(&format!("{part}g2.A -- r: Watt({ohms}) -- k: Key -- GND"));
    assert_eq!(key("1k"), [""; 0]);
    assert_eq!(key("10k"), ["C009"]);
    assert_eq!(with(&format!("{part}g2.A -- k: Key -- GND")), [""; 0]);
    assert_eq!(with(&format!("{part}g2.A -- r: Watt(4.7k) -- g.Y")), ["C009"]);
    assert_eq!(with(&format!("{part}g2.A -- r: Watt(1k) -- g.Y")), [""; 0]);
}

/// A pin of a controller that a contact inside leads to an amplifier takes any voltage, without a converter behind it.
#[test]
fn a_pin_that_leads_to_an_amplifier() {
    let level = |pin: &str, only: &str| {
        let part = "part Inside { class other; param amplifiers number 0; pin 1 VCC power-in operating 3V..4V; pin 2 GND ground; pin 3 PLUS bidir supply VCC; pin 4 PLAIN bidir supply VCC; pin 5 OUT passive; pin 6 NC no-connect; model { switch way PLUS IN ron 100ohm@; opamp amp IN OUT OUT VCC GND gbw 1MHz ohms 100ohm@ }; footprint \"F\" { dual 6 pitch 1mm span 4mm pad 1mm x 0.5mm rect }; body 3mm x 3mm x 1mm }".replace('@', only);
        let wired = format!("i: Inside\ni.VCC -- V3\ni.GND -- GND\nVIN -- t: Watt(10k) -- i.{pin} -- b: Watt(4.7k) -- GND");
        codes(&format!("use checked\n{part}\ndevice T {{ {BASE}\n{wired}\n}}")).into_iter().filter(|c| c == "C009").count()
    };
    // Also where the circuit does without it until somebody asks for it: the pin of the chip is the same.
    for only in ["", " only amplifiers"] {
        assert_eq!((level("PLAIN", only), level("PLUS", only)), (1, 0), "{only}");
    }
}

#[test]
fn a_pin_that_may_measure() {
    let level = |pin: &str| {
        let all = with(&format!("mcu: Tiny\nmcu.VDD -- V3\nmcu.VSS -- GND\nVIN -- t: Watt(10k) -- {pin} -- b: Watt(4.7k) -- GND"));
        all.into_iter().filter(|c| c != "C041" && c != "C050").collect::<Vec<_>>()
    };
    // Nobody says what firmware does with a pin wired by name. One leads to the converter.
    assert_eq!(level("mcu.P2"), [""; 0]);
    assert_eq!(level("mcu.P1"), ["C009"]);
    assert_eq!(level("mcu.in(key, pin: P2)"), ["C009"]);
}

#[test]
fn i2c() {
    let bus = "mcu: Tiny\nmcu.VDD -- V3\nmcu.VSS -- GND\nm: Meter\nm.VCC -- V3\nm.GND -- GND\nmcu.i2c(bus) -- m.i2c\n";
    let quiet = |v: Vec<String>| v.into_iter().filter(|c| c != "C041" && c != "C050").collect::<Vec<_>>();
    assert_eq!(quiet(with(bus)), [""; 0]);
    assert_eq!(quiet(with(&format!("{bus} n: Meter\nn.VCC -- V3\nn.GND -- GND\nmcu.i2c(bus) -- n.i2c"))), ["C012"]);
    // Four pull-ups in parallel ask too much of the drivers.
    let strong: String = (0..4).map(|i| format!("V3 -- r{i}: Res(1k) -- mcu.i2c(bus).sda\n")).collect();
    assert_eq!(quiet(with(&format!("{bus}{strong}"))), ["C013"]);
    let found = check(&format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\n{bus}{strong}\n}}"));
    let window = &found.0.iter().find(|d| d.code == "C013").unwrap().data;
    assert!(window["ohms"].as_f64() < window["low"].as_f64() && window["low"].as_f64() < window["high"].as_f64(), "{window}");
    // Capacitors that somebody draws at the wires count: the resistors that are added get smaller.
    let loaded = |farads: &str| {
        let caps = format!("mcu.i2c(bus).sda -- ca: Small({farads}) -- GND\nmcu.i2c(bus).scl -- cb: Small({farads}) -- GND\n");
        check(&format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\n{bus}{caps}\n}}")).0
    };
    assert!(loaded("330pF").iter().all(|d| d.code != "C013"));
    // Pulled up to 5 V, the 3.3 V side is overdriven.
    let five = "VIN -- p: Res(2.2k) -- mcu.i2c(bus).sda\nVIN -- q: Res(2.2k) -- mcu.i2c(bus).scl\n";
    assert_eq!(quiet(with(&format!("{bus}{five}"))), ["C010"]);
}

#[test]
fn contacts_bear_what_stands_between_them() {
    let found = |net: &str| with(&format!("k: Plug\nk.P -- {net}\nk.N -- GND")).into_iter().filter(|c| c == "C004").count();
    assert_eq!(found("V3"), 0);
    assert_eq!(found("VIN"), 1);
}

/// All that the supply has stands across a fuse that has opened.
#[test]
fn a_fuse_breaks_the_voltage_of_its_supply() {
    let told = |volts: &str| {
        let source = format!(
            "use checked\ndevice T {{\nnet GND ground\nnet MAIN {volts}\nnet behind\nj: Jack {{ edge left }}\nj.P -- MAIN\nj.N -- GND\n\
             MAIN -- f: Fuse -- behind -- r: Watt(100k) -- GND\n}}"
        );
        check(&source).0.iter().filter(|d| d.code == "C004").map(|d| d.message.clone()).collect::<Vec<_>>()
    };
    assert_eq!(told("24V"), [""; 0]);
    assert_eq!(told("48V"), ["f has to break 48V, and is made for 30V"]);
}

#[test]
fn the_right_way_round() {
    let bulk = |plus: &str, minus: &str| with(&format!("c: Bulk(100uF)\nc.PLUS -- {plus}\nc.MINUS -- {minus}"));
    assert_eq!(bulk("VIN", "GND"), [""; 0]);
    assert_eq!(bulk("GND", "VIN"), ["C018"]);
    // Between two supplies: 1.7 V the right way, and as much the wrong way.
    assert_eq!(bulk("VIN", "V3"), [""; 0]);
    assert_eq!(bulk("V3", "VIN"), ["C018"]);
    // As much as it bears.
    let low = BASE.replace("net V3 3.3V", "net V3 4.2V");
    let near = codes(&format!("use checked\ndevice T {{ {low}\nc: Bulk(100uF)\nc.PLUS -- V3\nc.MINUS -- VIN\n}}"));
    assert!(!near.contains(&"C018".to_string()), "{near:?}");
}

#[test]
fn a_pin_that_only_its_maker_needs() {
    let test = |wires: &str| {
        let found = with(&format!("s: Secret\ns.VCC -- V3\ns.GND -- GND\n{wires}"));
        found.into_iter().filter(|c| c == "C019").count()
    };
    assert_eq!(test("s.TEST -- GND"), 0);
    assert_eq!(test("s.TEST -- r: Res(10k) -- GND"), 0);
    assert_eq!(test("s.TEST -- V3"), 1);
    assert_eq!(test("s.TEST -- r: Res(10k) -- V3"), 1);
    assert_eq!(test(""), 1);
}

/// Codes about wires, not about what this device has no price or firmware for.
fn wires(parts: &str) -> Vec<String> {
    let all = severity(&format!("use checked\ndevice T {{ {BASE}\nmcu: Talker\nmcu.VDD -- V3\nmcu.VSS -- GND\n{parts}\n}}"));
    all.into_iter().filter(|c| !c.starts_with("C041") && !c.starts_with("C050")).collect()
}

#[test]
fn one_wire_for_both_sides_rests_high() {
    let bus = "net D\nmcu.half(bus).data -- D\nD -- r: Small(100pF) -- GND\n";
    assert_eq!(wires(bus), ["C013?"]);
    assert_eq!(wires(&format!("{bus}V3 -- up: Res(10k) -- D")), [""; 0]);
    // Also behind one that keeps sparks away from the chip.
    assert_eq!(wires(&format!("{bus}D -- rd: Res(1k) -- W\nnet W\nV3 -- up: Res(10k) -- W")), [""; 0]);
    // A resistor to ground holds it at the wrong level.
    assert_eq!(wires(&format!("{bus}GND -- down: Res(10k) -- D")), ["C013?"]);
}

/// What a level shifter catches while the controller starts goes on as characters.
#[test]
fn a_serial_line_before_the_firmware_runs() {
    let quiet = |v: Vec<String>| v.into_iter().filter(|c| c != "C002?").collect::<Vec<_>>();
    let base = "h: Gate\nh.VCC -- V3\nh.GND -- GND\nh.EN -- V3\nnet TX\nmcu.uart(gps).tx -- TX\nTX -- h.A\n";
    assert_eq!(quiet(wires(base)), ["C013?"]);
    assert_eq!(quiet(wires(&format!("{base}V3 -- up: Res(10k) -- TX"))), [""; 0]);
}

/// Row 288 of plan/reviews/blind: outputs of which one line switches on the one or the other take turns.
#[test]
fn outputs_that_let_go_take_turns() {
    let two = |a: &str, b: &str, by: [&str; 2]| {
        let part = |n: &str, by: &str| format!("{n}: Turns\n{n}.VCC -- V3\n{n}.GND -- GND\n{n}.OE -- {by}\n");
        let source = format!(
            "net SEL\nnet OTHER\nnet Y\nV3 -- u: Res(10k) -- SEL\nV3 -- v: Res(10k) -- OTHER\nmcu.P0 -- SEL\nmcu.P1 -- OTHER\n{}{}{a} -- Y\n{b} -- Y\nmcu.P2 -- Y",
            part("a", by[0]),
            part("b", by[1])
        );
        wires(&source).into_iter().filter(|c| c.starts_with("C007")).collect::<Vec<_>>()
    };
    assert_eq!(two("a.LOW", "b.HIGH", ["SEL", "SEL"]), [""; 0]);
    assert_eq!(two("a.LOW", "b.LOW", ["SEL", "OTHER"]), [""; 0]);
    assert_eq!(two("a.LOW", "b.LOW", ["SEL", "V3"]), [""; 0]);
    // At once, always, and one of them always.
    assert_eq!(two("a.LOW", "b.LOW", ["SEL", "SEL"]), ["C007"]);
    assert_eq!(two("a.LOW", "b.HIGH", ["GND", "V3"]), ["C007"]);
    assert_eq!(two("a.LOW", "b.HIGH", ["SEL", "V3"]), ["C007"]);
}

/// Row 288: what a pin may have above its supply does not count where it lies on that, for they rise together.
#[test]
fn a_pin_at_its_own_supply() {
    let on = |net: &str| with(&format!("t: Turns\nt.VCC -- V3\nt.GND -- GND\nt.OE -- GND\nt.REF -- {net}"));
    assert_eq!(on("V3"), [""; 0]);
    assert_eq!(on("VIN"), ["C004"]);
}

/// Row 285: what an output asks for, or bears, is held against the device.
#[test]
fn an_output_with_too_little_or_too_much() {
    let told = |parts: &str| {
        let found = check(&format!("use checked\ndevice T {{ {BASE}\n{parts}\n}}")).0.into_iter().filter(|d| d.code == "C079");
        found.map(|d| format!("{:?}: {}", d.severity, d.message)).collect::<Vec<_>>()
    };
    // 1.25 V over the upper one is the current: 2.5 mA, then 12.5.
    let made = |up: &str, low: &str, more: &str| {
        told(&format!(
            "net VA 5V\nk: Jack {{ edge right }}\nk.P -- VA\nk.N -- GND\nc: Climbs\nc.IN -- VIN\nc.OUT -- VA\nVA -- t: Watt({up}) -- c.ADJ -- l: Watt({low}) -- GND\n{more}"
        ))
    };
    assert_eq!(made("500", "1.5k", ""), ["Warning: c.OUT needs a load of 10mA, and its resistors take 2.5mA"]);
    assert_eq!(made("100", "300", ""), [""; 0]);
    assert_eq!(made("500", "1.5k", "VA -- r: Watt(600) -- GND"), [""; 0]);
    assert_eq!(
        made("500", "1.5k", "z: Reg33\nz.IN -- VA\nz.GND -- GND\nnet VB 3.3V\nz.OUT -- VB"),
        ["Note: c.OUT needs a load of 10mA, and its resistors take 2.5mA"]
    );
    let amplifier = |back: &str, more: &str| {
        told(&format!("net O\nnet B\na: Follows\na.VCC -- V3\na.GND -- GND\na.INP -- V3\na.OUT -- O\n{back}\n{more}"))
    };
    let follower = "a.INN -- O";
    assert_eq!(amplifier(follower, "O -- x: Cap(100nF) -- GND"), ["Warning: 100nF hang on a.OUT, which stays calm with 100pF"]);
    assert_eq!(amplifier(follower, "O -- r: Watt(100) -- B -- x: Cap(100nF) -- GND"), [""; 0]);
    // With a gain of 1001 it bears 100.1 nF; one from the output back to the input is no load.
    let gain = "O -- u: Watt(10k) -- a.INN -- d: Watt(1k) -- GND";
    assert_eq!(amplifier(&gain.replace("10k", "1M"), "O -- x: Cap(100nF) -- GND"), [""; 0]);
    assert_eq!(amplifier(gain, "O -- x: Cap(100nF) -- GND"), ["Warning: 100nF hang on a.OUT, which stays calm with 1.1nF"]);
    assert_eq!(amplifier(gain, "O -- x: Cap(100nF) -- a.INN"), [""; 0]);
}

/// Row 286: an address for all of a kind, beside that of its own.
#[test]
fn a_second_address() {
    let part = |n: &str, what: &str| format!("{n}: {what}\n{n}.VCC -- V3\n{n}.GND -- GND\nmcu.i2c(bus) -- {n}.i2c\n");
    let found = |parts: String| {
        let source = format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\nmcu: Tiny\nmcu.VDD -- V3\nmcu.VSS -- GND\n{parts}\n}}");
        let told = check(&source).0.into_iter().filter(|d| d.code == "C012");
        told.map(|d| format!("{:?}: {}", d.severity, d.message)).collect::<Vec<_>>()
    };
    assert_eq!(found(part("c", "Crier")), [""; 0]);
    let text = "Warning: c answers to I2C address 0x44 as well, which is that of m";
    assert_eq!(found(part("c", "Crier") + &part("m", "Meter")), [text]);
    assert_eq!(found(part("m", "Meter") + &part("c", "Crier")), [text]);
}

/// The driver of a bus or of a motor keeps still until the firmware runs.
#[test]
fn an_enable_that_floats() {
    let found =
        |de: &str, enn: &str, more: &str| wires(&format!("x: Enabled\nx.VCC -- V3\nx.GND -- GND\nx.DE -- {de}\nx.ENN -- {enn}\n{more}"));
    // On a rail it is so by intention.
    assert_eq!(found("GND", "GND", ""), [""; 0]);
    assert_eq!(found("mcu.out(talk)", "V3", ""), ["C029?"]);
    assert_eq!(found("mcu.out(talk)", "V3", "GND -- d: Res(10k) -- x.DE"), [""; 0]);
    assert_eq!(found("GND", "mcu.out(hold)", ""), ["C029?"]);
    assert_eq!(found("GND", "mcu.out(hold)", "V3 -- u: Res(10k) -- x.ENN"), [""; 0]);
    // The other way round it is held on.
    assert_eq!(found("mcu.out(talk)", "V3", "V3 -- d: Res(10k) -- x.DE"), ["C029?"]);
}

/// Two outputs on one wire that nobody tells apart.
#[test]
fn two_that_answer_at_once() {
    let memory = |n: usize, cs: &str| {
        let part = if n == 1 { "Memory" } else { "Both" };
        format!("m{n}: {part}\nm{n}.VCC -- V3\nm{n}.GND -- GND\nm{n}.CK -- SCK\nm{n}.DI -- MOSI\nm{n}.DO -- MISO\nm{n}.CS -- {cs}\n")
    };
    let bus = "net SCK\nnet MOSI\nnet MISO\nmcu.P1 -- SCK\nmcu.P2 -- MOSI\nmcu.P3 -- MISO\nnet CS1\nnet CS2\nmcu.P0 -- CS1\nmcu.P4 -- CS2\nV3 -- a: Res(10k) -- CS1\nV3 -- b: Res(10k) -- CS2\n";
    let found = |first: &str, second: &str| {
        let all = wires(&(bus.to_string() + &memory(1, first) + &memory(2, second)));
        all.into_iter().filter(|c| c == "C007").collect::<Vec<_>>()
    };
    assert_eq!(found("CS1", "CS2"), [""; 0]);
    assert_eq!(found("CS1", "CS1"), ["C007"]);
    assert_eq!(found("CS1", "GND"), ["C007"]);
    assert_eq!(found("GND", "GND"), ["C007"]);
    // The second one speaks I2C, and its answering pin is a bit of its address.
    assert_eq!(found("CS1", "V3"), [""; 0]);
    let address = "x: Both\nx.VCC -- V3\nx.GND -- GND\nx.CS -- V3\nx.CK -- V3\nx.DI -- V3\nx.DO -- GND";
    assert_eq!(wires(address), [""; 0]);
}

#[test]
fn a_shared_bus_and_nobody_selected() {
    let memory =
        |n: usize| format!("m{n}: Memory\nm{n}.VCC -- V3\nm{n}.GND -- GND\nmcu.spi(bus) -- m{n}.spi\nmcu.out(select{n}) -- m{n}.CS\n");
    let (one, two) = (memory(1), memory(1) + &memory(2));
    // One alone may believe what it likes: nobody else talks.
    assert_eq!(wires(&one), [""; 0]);
    assert_eq!(wires(&two), ["C013?", "C013?"]);
    assert_eq!(wires(&format!("{two}V3 -- a: Res(10k) -- m1.CS")), ["C013?"]);
    // With one select line for both they answer at once.
    let same = two.replace("mcu.out(select2) -- m2.CS", "m1.CS -- m2.CS");
    assert_ne!(same, two);
    assert!(wires(&format!("{same}V3 -- a: Res(10k) -- m1.CS")).iter().any(|c| c.starts_with("C007")));
    assert_eq!(wires(&format!("{two}V3 -- a: Res(10k) -- m1.CS\nV3 -- b: Res(10k) -- m2.CS")), [""; 0]);
}

#[test]
fn i2c_wire_by_wire() {
    let parts = "mcu: Tiny\nmcu.VDD -- V3\nmcu.VSS -- GND\nm: Meter\nm.VCC -- V3\nm.GND -- GND\n";
    let found = |wires: &str| {
        let all = severity(&format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\n{parts}{wires}\n}}"));
        all.into_iter().filter(|c| !c.starts_with("C041") && !c.starts_with("C050")).collect::<Vec<_>>()
    };
    assert_eq!(found("mcu.i2c(bus).sda -- m.SDA\nmcu.i2c(bus).scl -- m.SCL"), [""; 0]);
    assert_eq!(found("mcu.i2c(bus).sda -- m.SCL\nmcu.i2c(bus).scl -- m.SDA"), ["C014", "C014"]);
    // Pull-ups are added to a bus, and to pins with a name there is none.
    assert_eq!(found("mcu.P0 -- m.SDA\nmcu.P1 -- m.SCL"), ["C013?", "C013?"]);
    let pulled = "mcu.P0 -- m.SDA\nmcu.P1 -- m.SCL\nV3 -- a: Res(2.2k) -- m.SDA\nV3 -- b: Res(2.2k) -- m.SCL";
    assert_eq!(found(pulled), [""; 0]);
    // 4.7 kilohm and 330 pF rise in 1.3 us, and 1 us is allowed at 100 kHz.
    let slow = pulled.replace("2.2k", "4.7k");
    let caps = |farads: &str| format!("\nm.SDA -- ca: Small({farads}) -- GND\nm.SCL -- cb: Small({farads}) -- GND");
    assert_eq!(found(&(slow.clone() + &caps("100pF"))), [""; 0]);
    assert_eq!(found(&(slow + &caps("330pF"))), ["C013?", "C013?"]);
    assert_eq!(found(&(pulled.to_string() + &caps("330pF"))), [""; 0]);
    let second = "n: Meter\nn.VCC -- V3\nn.GND -- GND\nn.SDA -- m.SDA\nn.SCL -- m.SCL";
    assert_eq!(found(&format!("{pulled}\n{second}")), ["C012"]);
}

#[test]
fn loads() {
    // LED straight on the supply.
    assert_eq!(with("V3 -- d: Glow -- GND"), ["C020"]);
    // A hand may stay on a switch. A short that a story makes for a moment is for the story to judge.
    let through = |what: &str| with(&format!("V3 -- d: Glow -- s\nnet s\nharness {{ x: {what}\ns -- x -- GND }}"));
    assert_eq!([through("Holds"), through("Shorts")], [vec!["C020".to_string()], vec![]]);
    // 1.5 V over 100 ohm is fine for the LED but not for the output behind it.
    assert_eq!(with("g.Y -- r: Watt(100ohm) -- d: Glow -- GND"), ["C021"]);
    assert_eq!(with("g.Y -- r: Watt(330ohm) -- GND"), ["C021"]);
    // Three times 3.5 mA is too much for 8 mA, half of them when the output is low is not.
    let three = "g.Y -- r1: Watt(900ohm) -- GND\ng.Y -- r2: Watt(900ohm) -- GND\ng.Y -- r3: Watt(900ohm) --";
    let found = check(&format!("use checked\ndevice T {{ {BASE}\n{three} GND\n}}"));
    assert_eq!(names(found.clone()), ["C021"]);
    assert!(found.0[0].message.contains("9.7") && found.0[0].message.contains("to r1, r2, r3"), "{}", found.0[0].message);
    assert_eq!(with(&format!("{three} V3")), [""; 0]);
    let light = |r: &str, d: &str, to: &str| format!("g.Y -- {r}: Watt(150ohm) -- {d}: Glow -- {to}\n");
    assert_eq!(with(&light("r1", "d1", "GND")), [""; 0]);
    assert_eq!(with(&(light("r1", "d1", "GND") + &light("r2", "d2", "GND"))), ["C021"]);
    // 25 V² / 200 ohm = 125 mW in a 100 mW part.
    assert_eq!(with("VIN -- r: Watt(200ohm) -- GND"), ["C022"]);
    // As much as long as a transistor or a switch conducts, on either side of it.
    let switched = |wires: &str| severity(&format!("use checked\ndevice T {{ {BASE}\n{wires}\n}}"));
    let low = |ohms: u32| format!("VIN -- r: Watt({ohms}ohm)\nq: Low\nr.B -- q.D\nq.S -- GND\nq.G -- g.Y");
    assert_eq!(switched(&low(200)), ["C022?"]);
    assert_eq!(switched(&low(300)), [""; 0]);
    assert_eq!(switched("VIN -- k: Key -- r: Watt(200ohm) -- GND"), ["C022?"]);
    // Two in series share it.
    assert_eq!(with("VIN -- r: Watt(200ohm) -- s: Watt(200ohm) -- GND"), [""; 0]);
    assert_eq!(with("VIN -- c: Cap(100nF, volts: 6.3V) -- GND"), [""; 0]);
}

/// It feeds what is behind it, carries what the device may take, and is no wire.
#[test]
fn fuses() {
    let source = |budget: &str| {
        let base = BASE.replace("j.P -- VIN", "net IN 5V\nj.P -- IN -- f: Fuse -- VIN").replace("supply-current 100mA", budget);
        format!("use checked\nuse world/bench\ndevice T {{ {base}\nharness {{ b: Bench; b.P -- IN; b.N -- GND }} }}")
    };
    assert_eq!(severity(&source("supply-current 100mA")), [""; 0]);
    assert_eq!(severity(&source("supply-current 150mA")), ["C022?"]);
    assert_eq!(severity(&source("")), [""; 0]);
    let d = design(&source(""));
    assert_eq!(d.parts[d.part_by_path("f").unwrap()].refdes, "F1");
    assert_eq!(with("VIN -- f: Fuse -- GND"), ["C022"]);
}

#[test]
fn parts_the_wrong_way_round() {
    let found = |extra: &str| severity(&format!("use checked\ndevice T {{ {BASE}\n{extra}\n}}"));
    assert_eq!(found("V3 -- r: Watt(1k) -- d: Glow -- GND"), [""; 0]);
    assert_eq!(found("V3 -- r: Watt(1k) -- d: Glow -- g.Y"), [""; 0]);
    assert_eq!(found("GND -- d: Glow -- r: Watt(1k) -- V3"), ["C026?"]);
    assert_eq!(found("g.Y -- r: Watt(1k) -- d: Glow -- V3"), ["C026?"]);
    assert_eq!(found("VIN -- z: Clamp -- GND"), [""; 0]);
    assert_eq!(found("GND -- z: Clamp -- VIN"), ["C020"]);
    // Clamps a surge on 5 V, and conducts for ever where there are 6 V or may be.
    assert_eq!(found("VIN -- z: Surge -- GND"), [""; 0]);
    assert_eq!(
        found(&format!("{HELD}\nnet V6 6V\nj2: Jack\nj2.P -- V6\nj2.N -- GND\nboard {{ place j2 edge right }}\nV6 -- z: Surge -- GND")),
        ["C020"]
    );
    // A Zener conducts for a living, 5 mA here, but not 136 mA. A rectifier does not.
    assert_eq!(found("V3 -- z: Zener -- GND"), [""; 0]);
    assert_eq!(found("VIN -- z: Zener -- GND"), ["C020"]);
    assert!(found("V3 -- z: Blocks -- GND").contains(&"C020".to_string()));
}

#[test]
fn a_button_shorts_nothing() {
    assert_eq!(with("V3 -- k: Key -- GND"), ["C028"]);
    assert_eq!(with("V3 -- k: Key -- VIN"), ["C028"]);
    // An output pushes the other way with all it has.
    assert_eq!(with("g.Y -- k: Key -- GND"), ["C021"]);
    // Limited, between two places with one voltage, or on an input that is pulled up.
    assert_eq!(with("V3 -- k: Key -- r: Res(1k) -- GND"), [""; 0]);
    assert_eq!(with("g.Y -- r: Res(1k) -- k: Key -- GND"), [""; 0]);
    assert_eq!(with("k: Key\ng.A -- k.A\nk.B -- GND"), [""; 0]);
}

#[test]
fn transistors_can_be_switched_off() {
    let found = |extra: &str| severity(&format!("use checked\ndevice T {{ {BASE}\n{extra}\n}}"));
    let high = |supply: &str, gate: &str| found(&format!("q: High\nq.S -- {supply}\nq.D -- r: Watt(1k) -- GND\n{gate}"));
    assert_eq!(high("V3", "g.Y -- q.G"), [""; 0]);
    // 3.3 V at the gate are 1.7 V below 5 V.
    assert_eq!(high("VIN", "g.Y -- q.G"), ["C027?"]);
    assert_eq!(high("VIN", "g.Y -- s: Watt(1k) -- q.G"), ["C027?"]);
    assert_eq!(high("VIN", "n: Low\nn.S -- GND\nn.G -- g.Y\nn.D -- q.G\nq.G -- p: Watt(10k) -- VIN"), [""; 0]);
    // On for good, as in a protection against a supply that is turned around.
    assert_eq!(found("q: High\nq.D -- VIN\nq.G -- GND\nq.S -- r: Watt(1k) -- GND"), [""; 0]);
    // The same where the minus of a battery is a signal, behind the shunt that measures it: an output that is held there by
    // 1 Mohm does not switch it, and one with 1 kohm beside 10 kohm does.
    let minus = |held: &str| format!("q: High\nq.D -- VIN\nq.S -- r: Watt(1k) -- GND\nnet BM\nq.G -- BM\n{held}");
    assert_eq!(found(&minus("BM -- s: Watt(0.002) -- GND\ng.Y -- h: Watt(1M) -- BM")), [""; 0]);
    assert_eq!(found(&minus("BM -- s: Watt(10k) -- GND\ng.Y -- h: Watt(1k) -- BM")), ["C027?"]);
    // Drain and source swapped, unless a second one blocks the other direction.
    assert_eq!(found("n: Low\nn.D -- GND\nn.G -- g.Y\nn.S -- r: Watt(1k) -- VIN"), ["C027?"]);
    assert_eq!(found("q: High\nq.D -- V3\nq.G -- g.Y\nq.S -- r: Watt(1k) -- GND"), ["C027?"]);
    assert_eq!(found("a: High\nb: High\na.D -- V3\na.S -- b.S\nb.D -- r: Watt(1k) -- GND\ng.Y -- a.G\na.G -- b.G"), [""; 0]);
}

/// An N-channel transistor above its load gives away its threshold.
#[test]
fn transistors_can_be_switched_on() {
    let found = |extra: &str| check(&format!("use checked\ndevice T {{ {BASE}\n{extra}\n}}"));
    let above = |supply: &str, gate: &str| found(&format!("q: Low\nq.D -- {supply}\nq.S -- r: Watt(1k) -- GND\n{gate}"));
    let d = above("V3", "g.Y -- q.G");
    assert_eq!(d.0.len(), 1, "{d:?}");
    assert_eq!((d.0[0].code.as_str(), d.0[0].is_error()), ("C027", false));
    assert_eq!(d.0[0].message, "q is never fully on: g.Y lifts its gate to 3.3V, so its source stays 1.4V or more below V3");
    // Always on, as a follower, or with a gate that is lifted far enough.
    assert_eq!(names(above("V3", "q.G -- V3")), [""; 0]);
    assert_eq!(names(found("q: Low\nq.S -- GND\nq.D -- r: Watt(1k) -- VIN\ng.Y -- q.G")), [""; 0]);
}

/// Until the firmware runs nobody drives the pins of a microcontroller.
#[test]
fn gates_are_held() {
    // The controller has no firmware here, and nobody sells it.
    let found = |extra: &str| -> Vec<String> {
        let all = severity(&format!(
            "use checked\nuse chip/tiny\ndevice T {{ {BASE}\nmcu: Tiny\nmcu.VDD -- V3\nmcu.VSS -- GND\n\
             q: Low\nq.S -- GND\nq.D -- r: Watt(1k) -- VIN\n{extra}\n}}"
        ));
        all.into_iter().filter(|c| !["C041?", "C050?"].contains(&c.as_str())).collect()
    };
    assert_eq!(found("mcu.out(load) -- q.G"), ["C029?"]);
    assert_eq!(found("mcu.out(load) -- s: Res(1k) -- q.G"), ["C029?"]);
    assert_eq!(found("mcu.P2 -- q.G"), ["C029?"]);
    // On either side of the resistor that slows the edges.
    assert_eq!(found("mcu.out(load) -- s: Res(1k) -- q.G\nq.G -- h: Res(10k) -- GND"), [""; 0]);
    assert_eq!(found("mcu.out(load) -- s: Res(1k) -- q.G\nmcu.out(load) -- h: Res(10k) -- GND"), [""; 0]);
    // A gate of its own never lets go.
    assert_eq!(found("g.Y -- q.G"), [""; 0]);
}

#[test]
fn a_supply_has_one_source() {
    let second = "r2: Reg33\nr2.IN -- VIN\nr2.OUT -- V3\nr2.GND -- GND";
    let d = check(&format!("use checked\ndevice T {{ {BASE}\n{second}\n}}"));
    assert_eq!(d.0.len(), 1, "{d:?}");
    assert_eq!((d.0[0].code.as_str(), d.0[0].is_error(), d.0[0].message.as_str()), ("C016", false, "r2 and reg both feed V3"));
    // One socket feeds the device, two of them each other.
    let sockets = |names: &[&str]| {
        let one = |n: &&str| {
            format!(
                "{n}: Socket\n{n}.VBUS -- VIN\n{n}.GND -- GND\n{n}.CC1 -- {n}_1: Watt(5.1k) -- GND\n{n}.CC2 -- {n}_2: Watt(5.1k) -- GND\nboard {{ place {n} edge top }}\n"
            )
        };
        let lines: String = names.iter().map(one).collect();
        with(&format!("{HELD}\n{lines}"))
    };
    assert_eq!(sockets(&["a"]), [""; 0]);
    assert_eq!(sockets(&["a", "b"]), ["C016"]);
}

/// It uses the element of a regulator and makes no voltage of its own.
#[test]
fn an_electronic_fuse_is_no_regulator() {
    assert_eq!(with("net SAFE 5V\nb: Breaker\nb.IN -- VIN\nb.OUT -- SAFE\nb.GND -- GND\nSAFE -- r: Res(10k) -- GND"), [""; 0]);
}

#[test]
fn regulator() {
    // Whether all of the budget passes through it is not known here.
    assert_eq!(severity(&changed("supply-current 100mA", "supply-current 400mA")), ["C025?"]);
    assert_eq!(severity(&changed("supply-current 100mA", "supply-current 700mA")), ["C024?", "C025?"]);
    assert_eq!(severity(&changed("VIN 5V", "VIN 3.32V")), ["C024?"]);
    // The gate does not say what it draws, so that is no more than something to look at.
    let found = check(&changed("supply-current 100mA", "supply-current 400mA"));
    assert_eq!(found.0[0].severity, nihilo_ir::Severity::Note);
    assert!(found.0[0].help.as_ref().is_some_and(|h| h.starts_with("g may take")), "{:?}", found.0[0].help);
    let low = check(&changed("VIN 5V", "VIN 3.2V"));
    assert_eq!(low.0.len(), 1);
    assert!(low.0[0].message.ends_with("cannot make 3.3V from 3.2V: it needs more than it makes"), "{}", low.0[0].message);
    assert!(severity(&changed("V3 3.3V", "V3 3V")).contains(&"C024".to_string()));
}

/// A board with parts on both sides goes through the oven twice, and only one side can be the last.
#[test]
fn only_one_side_is_the_last_in_the_oven() {
    let of = |a: &str, b: &str, below: &str| {
        let wired = |n: &str, part: &str| format!("{n}: {part}\n{n}.VCC -- V3\n{n}.GND -- GND");
        let extra = format!("{}\n{}\nboard {{ {below} }}", wired("x", a), wired("y", b));
        severity(&format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\n{extra}\n}}"))
    };
    assert_eq!(of("Baked", "Baked", ""), [""; 0]);
    assert_eq!(of("Baked", "Baked", "place x bottom; place y bottom"), [""; 0]);
    assert_eq!(of("Baked", "Baked", "place y bottom"), ["C046"]);
    assert_eq!(of("Baked", "Late", "place y bottom"), ["C046?"]);
    assert_eq!(of("Late", "Late", "place x bottom"), ["C046?"]);
    assert_eq!(of("Late", "Handed", "place y bottom").iter().filter(|c| c.starts_with("C046")).count(), 0);
}

#[test]
fn commerce_and_space() {
    assert_eq!(with("x: Relic\nx.A -- V3\nx.B -- GND"), ["C040"]);
    assert_eq!(with("x: Advised\nx.VCC -- V3\nx.GND -- GND"), ["C044"]);
    assert_eq!(with("x: Handed\nx.VCC -- V3\nx.GND -- GND"), [""; 0]);
    assert!(codes(&changed("supply-current", "cost 0.2USD; supply-current")).contains(&"C043".to_string()));
    assert_eq!(codes(&changed("0C..50C", "-60C..50C")), ["C042"]);
    assert!(codes(&changed("40mm x 40mm", "13mm x 13mm")).contains(&"C031".to_string()));
    assert_eq!(codes(&changed("; place j edge left", "")), ["C033"]);
    let rules = |r: &str| with(&format!("board {{ rules {{ {r} }} }}"));
    assert_eq!(rules("track 0.1mm; clearance 0.1mm; via 0.26mm drill 0.16mm; edge 0.2mm"), [""; 0]);
    assert_eq!(rules("track 0.09mm"), ["C037"]);
    assert_eq!(rules("part-gap 0.15mm"), [""; 0]);
    assert_eq!(rules("part-gap 0.1mm"), ["C037"]);
    assert_eq!(rules("via 0.4mm drill 0.1mm"), ["C037"]);
    // Thick copper is etched less finely, and deep holes are wide.
    let of = |board: &str| check(&format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\nboard {{ {board} }}\n}}"));
    assert_eq!(of("copper 70um").0.len(), 0);
    let thick = of("copper 122.5um");
    let said: Vec<&str> = thick.0.iter().map(|d| &d.message[..]).collect();
    assert_eq!(
        said,
        [
            "`track 0.2mm` is finer than a factory can make it in copper of 122.5 um, 0.25 mm at best",
            "`clearance 0.2mm` is finer than a factory can make it in copper of 122.5 um, 0.25 mm at best",
        ]
    );
    assert_eq!(thick.0[0].help.as_deref(), Some("write `rules { track 0.25mm }` in `board`"));
    assert_eq!(of("copper 122.5um; rules { track 0.25mm; clearance 0.25mm }").0.len(), 0);
    assert_eq!(of("thickness 1.2mm; rules { via 0.25mm drill 0.15mm }").0.len(), 0);
    let deep = of("thickness 2mm; rules { via 0.3mm drill 0.18mm }");
    assert_eq!(deep.0.len(), 1);
    assert_eq!(deep.0[0].message, "`drill 0.18mm` is finer than a factory can make it in a board of 2 mm, 0.2 mm at best");
    assert_eq!(deep.0[0].help.as_deref(), Some("write `rules { via 0.3mm drill 0.2mm }` in `board`"));
}

/// The font is small. What it lacks must not come back from the factory as an empty box.
#[test]
fn texts_can_be_printed() {
    let of = |text: &str| check(&format!("use checked\ndevice T {{ {BASE}\nboard {{ text \"{text}\" at 20mm 20mm }}\n}}"));
    assert_eq!(of("I2C: 4.7k\u{3a9} \u{b1}5% 10\u{b5}F 85\u{b0}C {~}").0.len(), 0);
    // The other micro and the other ohm look the same.
    assert_eq!(of("10\u{3bc}F 1k\u{2126}").0.len(), 0);
    let found = of("\u{4f60}\u{597d} Gr\u{fc}\u{df}e \u{4f60}");
    let said: Vec<(&str, &str)> = found.0.iter().map(|d| (&d.code[..], &d.message[..])).collect();
    let message = "the text `\u{4f60}\u{597d} Gr\u{fc}\u{df}e \u{4f60}` cannot be printed: the font lacks \u{4f60} \u{597d} \u{fc} \u{df}";
    assert_eq!(said, [("C038", message)]);
}

#[test]
fn complaints_about_the_whole_have_a_place() {
    let line = |code: &str, extra: &str| {
        // A size is given once.
        let base = if extra.contains("size") { BASE.replace("size 40mm x 40mm; ", "") } else { BASE.into() };
        let source = format!("use checked\nuse chip/tiny\ndevice T {{ {base}\n{extra}\n}}");
        let own = source[..source.find(extra).unwrap()].lines().count();
        let found = check(&source).0.into_iter().find(|d| d.code == code).unwrap_or_else(|| panic!("no {code}"));
        found.span.unwrap_or_else(|| panic!("{code} without a place")).line as usize - own
    };
    assert_eq!(line("C031", "board {\ncorner 1mm\nsize 12mm x 12mm\n}"), 3);
    assert_eq!(line("C037", "board {\nrules {\ntrack 0.2mm\nclearance 0.01mm\n}\n}"), 4);
    assert_eq!(line("C037", "board {\nsize 40mm x 40mm\ncopper 157.5um\n}"), 3);
    assert_eq!(line("C043", "limits {\nquantity 5\ncost 0.01USD\n}"), 3);
}

#[test]
fn pieces_that_cannot_be_cut_out() {
    let base = BASE.replace("size 40mm x 40mm; ", "");
    let said = |lines: &str| {
        let found = check(&format!("use checked\nuse chip/tiny\ndevice T {{ {base}\nboard {{ circle 60mm; {lines} }} }}"));
        found.0.into_iter().filter(|d| d.code == "C030").map(|d| d.message).collect::<Vec<_>>()
    };
    assert_eq!(said("cutout circle 20mm; cutout 10mm x 1mm at 30mm 10mm rot 20deg; screws \"M3\" circle 50mm count 3"), [""; 0]);
    for (lines, message) in [
        ("cutout 10mm x 0.8mm", "the cut-out at 30, 30 mm is 0.8 mm wide"),
        ("cutout 10mm x 5mm corner 0.2mm", "the cut-out at 30, 30 mm has corners of 0.2 mm"),
        ("cutout circle 59.5mm", "the cut-out at 30, 30 mm is 0.25 mm from the edge"),
        ("cutout circle 10mm at 3mm 30mm", "the cut-out at 3, 30 mm breaks through the edge of the board"),
        ("cutout circle 10mm; cutout circle 10mm at 40.4mm 30mm", "the cut-out at 40.4, 30 mm is too close to the cut-out at 30, 30 mm"),
        ("cutout circle 47mm; screws \"M3\" circle 50mm count 1", "the cut-out at 30, 30 mm is too close to the hole at 55, 30 mm"),
    ] {
        assert_eq!(said(lines), [message], "{lines}");
    }
}

#[test]
fn outlines_that_cannot_be_made() {
    let base = BASE.replace("size 40mm x 40mm; ", "");
    let said = |corners: &str, more: &str| {
        let found = check(&format!("use checked\nuse chip/tiny\ndevice T {{ {base}\nboard {{ outline {{ {corners} }}; {more} }} }}"));
        found.0.into_iter().filter(|d| ["C030", "C038"].contains(&d.code.as_str())).map(|d| d.message).collect::<Vec<_>>()
    };
    let angle = "at 0mm 0mm corner 3mm; at 60mm 0mm; at 60mm 60mm; at 30mm 60mm; at 30mm 30mm corner 0.5mm; at 0mm 30mm";
    assert_eq!(said(angle, "hole \"M3\" at 50mm 50mm; text \"up\" at 45mm 40mm"), [""; 0]);
    let sharp = angle.replace("corner 0.5mm", "");
    let square = "at 0mm 0mm; at 60mm 0mm; at 60mm 60mm; at 0mm 60mm";
    for (corners, more, message) in [
        (sharp.as_str(), "", "no cutter gets into the outline at its corner 30, 30 mm"),
        // A notch of 0.8 mm.
        (
            "at 0mm 0mm; at 60mm 0mm; at 60mm 60mm; at 30.8mm 60mm; at 30.8mm 40mm; at 30mm 40mm; at 30mm 60mm; at 0mm 60mm",
            "",
            "no cutter gets into the outline at its corner 30.8, 40 mm",
        ),
        (angle, "hole \"M3\" at 10mm 50mm", "the hole at 10, 50 mm is not on the board, or too close to its edge"),
        (angle, "cutout circle 5mm at 28mm 32mm", "the cut-out at 28, 32 mm is not on the board, or too close to its edge"),
        (angle, "text \"up\" at 10mm 40mm", "the text `up` is not on the board, or too close to its edge"),
        (
            "at 0mm 0mm; at 60mm 60mm; at 60mm 0mm; at 0mm 50mm",
            "",
            "the outline crosses itself: the side between (0, 50) and (60, 0) and the one between (60, 60) and (0, 0)",
        ),
        (
            "at 0mm 0mm; at 30mm 0mm; at 60mm 0mm; at 60mm 60mm; at 0mm 60mm",
            "",
            "the outline has no corner at 30, 0 mm: it goes straight on, or back",
        ),
        (&square.replace("0mm 0mm;", "0mm 0mm corner 61mm;"), "", "a corner of 61 mm at 0, 0 mm does not fit between its neighbours"),
        (
            "at 0mm 0mm; at 60mm 0mm; at 30mm 60mm corner 2mm",
            "",
            "the outline ends 2.47 mm inside of its outermost corner, which is rounded off",
        ),
    ] {
        assert_eq!(said(corners, more), [message], "{corners} {more}");
    }
}

#[test]
fn chips_that_nobody_listens_to() {
    let said = |wires: &str| {
        let found = check(&format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\nm: Meter\nm.VCC -- V3\nm.GND -- GND\n{wires}\n}}"));
        found.0.into_iter().filter(|d| d.code == "C002").map(|d| d.message).collect::<Vec<_>>()
    };
    // The clock floats as well, which is an error of its own.
    assert_eq!(said(""), ["m has power, but nothing is wired to its signals: SDA"]);
    assert_eq!(said("V3 -- r: Res(10k) -- m.SCL"), ["only a part of m.i2c is wired: SDA leads nowhere"]);
    assert_eq!(said("V3 -- r: Res(10k) -- m.SCL\nV3 -- s: Res(10k) -- m.SDA"), [""; 0]);
    // A socket and a module of which only a pair is used, and a chip of which only a corner is.
    let half = |class: &str, wires: &str| {
        let part = format!(
            "part Half {{\nclass {class}\nbrief \"Half\"\npin 1 GND ground\npin 2 READY output\npin 3 DP passive\n\
             source {{ mpn \"any\"; by-hand; price 0.1USD; as-of \"2026-12-24\" }}\nfootprint \"HALF\" {{ pad 1 rect 1mm x 1mm at 0mm 0mm\n\
             pad 2 rect 1mm x 1mm at 2mm 0mm\npad 3 rect 1mm x 1mm at 4mm 0mm }}\nbody 5mm x 1mm x 1mm\n}}"
        );
        let found = check(&format!("use checked\n{part}\ndevice T {{ {BASE}\nh: Half\nh.GND -- GND\n{wires}\n}}"));
        found.0.into_iter().filter(|d| d.code == "C002").map(|d| d.message).collect::<Vec<_>>()
    };
    let nothing = "h has power, but nothing is wired to its signals: READY";
    assert_eq!(half("connector", ""), [nothing]);
    assert_eq!(half("connector", "h.DP -- r: Res(1k) -- GND"), [""; 0]);
    assert_eq!(half("module", "h.DP -- r: Res(1k) -- GND"), [""; 0]);
    assert_eq!(half("logic", "h.DP -- r: Res(1k) -- GND"), [nothing]);
}

/// The bare chips can stand on a board with the rules that a source has if it says nothing.
#[test]
fn footprints_of_the_microcontrollers_keep_the_rules() {
    let chips = [("ch32v003", "Ch32v003"), ("stm32", "Stm32g031g8"), ("stm32", "Stm32g431cb"), ("stm32", "Stm32g474rb")];
    for (package, chip) in chips {
        let mut project = Project::detached();
        project.overlay.insert("hw/main.nhl".into(), format!("use mcu/{package}\ndevice T {{\nnet GND ground\nmcu: {chip}\n}}\n"));
        let c = compile(&project);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let wrong: Vec<_> = nihilo_check::check(&d).0.into_iter().filter(|d| d.code == "C037").collect();
        assert!(wrong.is_empty(), "{chip}: {wrong:?}");
    }
}

/// The same as the rule check of the finished board says, only earlier.
/// What a package draws finer than the factory makes it is known before there is a layout.
#[test]
fn pads_that_cannot_be_made() {
    let found = |pads: &str, board: &str| {
        let part = format!(
            "part Fine {{\nclass connector\nbrief \"Fine\"\npin 1 A passive\npin 2 B passive\npin 3 C passive\n\
             source {{ mpn \"any\"; by-hand; price 0.1USD; as-of \"2026-12-24\" }}\nfootprint \"FINE\" {{ {pads} }}\nbody 3mm x 3mm x 1mm leads 1mm\n}}"
        );
        let wires = "a: Fine\na.A -- GND\na.B -- GND\na.C -- GND\nb: Fine\nb.A -- GND\nb.B -- GND\nb.C -- GND";
        let found = check(&format!("use checked\n{part}\ndevice T {{ {BASE}\n{wires}\nboard {{ {board} }}\n}}"));
        found.0.into_iter().filter(|d| d.code == "C037").map(|d| d.message).collect::<Vec<_>>()
    };
    let row = |w: &str| {
        let pad = |n: usize| format!("pad {n} rect {w} x 0.6mm at {}mm 0mm\n", n as f64 * 0.5);
        [1, 2, 3].map(pad).concat()
    };
    assert_eq!(found(&row("0.2mm"), "corner 1mm"), [""; 0]);
    assert_eq!(found(&row("0.18mm"), "corner 1mm"), ["in a pad 1 is 0.18 mm wide, and 2 more like it; the factory needs 0.2 mm"]);
    let short = row("0.2mm").replace("0.6mm", "0.3mm");
    let said = "in a pad 1 is 0.3 mm long, too short for so narrow a pad, and 2 more like it; the factory needs 0.313 mm";
    assert_eq!(found(&short, "corner 1mm"), [said]);
    // Lands of balls may be smaller, but only below gold.
    let balls = |w: &str| [1, 2, 3].map(|n| format!("pad {n} circle {w} x {w} at {}mm 0mm\n", n as f64 * 0.5)).concat();
    assert_eq!(found(&balls("0.25mm"), "corner 1mm"), [""; 0]);
    let said = "in a pad 1 is a land of 0.23 mm for a ball, which takes `finish enig`, and 2 more like it; the factory needs 0.25 mm";
    assert_eq!(found(&balls("0.23mm"), "corner 1mm"), [said]);
    assert_eq!(found(&balls("0.2mm"), "finish enig"), [""; 0]);
    assert_eq!(found(&balls("0.19mm"), "finish enig"), ["in a pad 1 is 0.19 mm wide, and 2 more like it; the factory needs 0.2 mm"]);
    assert_eq!(found(&row("0.19mm"), "finish enig").len(), 1);
    // A ring that is wide enough for thin copper only.
    let ring = "pad 1 tht circle 1.4mm x 1.4mm at 0mm 0mm drill 1mm\npad 2 rect 1mm x 1mm at 4mm 0mm\npad 3 rect 1mm x 1mm at 8mm 0mm";
    assert_eq!(found(ring, "copper 35um"), [""; 0]);
    let said = "in a pad 1 has a ring of 0.2 mm around its hole; the factory needs 0.25 mm";
    assert_eq!(found(ring, "copper 70um"), [said]);
}

#[test]
fn footprints_that_break_the_rules() {
    let found = |board: &str| {
        let mut project = Project::detached();
        let source = format!(
            "use power/usb-c-3v3\ndevice T {{\nnet VBUS 5V\nnet V3 3.3V\nnet GND ground\nusb: UsbPower\nusb.vbus -- VBUS\nusb.v3v3 -- V3\n\
             usb.gnd -- GND\nboard {{ size 40mm x 40mm; place usb.j edge bottom; {board} }}\n}}"
        );
        project.overlay.insert("hw/main.nhl".into(), source);
        let c = compile(&project);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        nihilo_check::check(&d).0.into_iter().filter(|d| d.code == "C037").collect::<Vec<_>>()
    };
    assert!(found("copper 35um").is_empty());
    let holes = found("rules { hole-clearance 0.3mm }");
    assert_eq!(holes.len(), 1, "{holes:?}");
    assert!(holes[0].message.starts_with("in usb.j pad ") && holes[0].message.ends_with("`hole-clearance` asks for 0.3 mm"), "{holes:?}");
    // Its own advice is enough.
    let help = holes[0].help.as_ref().unwrap();
    let rule = help.strip_prefix("write `").unwrap().split('`').next().unwrap();
    assert!(found(&format!("rules {{ {rule} }}")).is_empty(), "{help}");
    for (copper, needs) in [("122.5um", 0.25), ("157.5um", 0.3)] {
        let thick = found(&format!("copper {copper}; rules {{ track {needs}mm; clearance {needs}mm }}"));
        assert!(!thick.is_empty() && thick.iter().any(|d| d.message.starts_with("in usb.j pad ")), "{thick:?}");
        for d in thick {
            assert!(d.help.as_ref().unwrap().contains("copper 87.5um") || d.help.as_ref().unwrap().contains("copper 70um"), "{d:?}");
        }
    }
}

#[test]
fn texts_stay_on_the_board() {
    let text = |place: &str| with(&format!("board {{ text \"Nihilo\" {place} }}"));
    assert_eq!(text("at 20mm 20mm"), [""; 0]);
    assert_eq!(text("at 60mm 20mm"), ["C038"]);
    assert_eq!(text("at 1mm 20mm"), ["C038"]);
    assert_eq!(text("at 1mm 20mm rot 90deg"), [""; 0]);
    assert_eq!(text("at 0.5mm 20mm rot 90deg"), ["C038"]);
}

#[test]
fn enclosure() {
    let shell = |board: &str, shell: &str| {
        codes(&format!("{} {shell} }}", changed("test-points none;", board).trim_end().strip_suffix('}').unwrap()))
    };
    let screws = "test-points none; screws \"M2.5\" inset 3.5mm;";
    assert_eq!(shell(screws, "enclosure { }"), [""; 0]);
    assert_eq!(shell(screws, "enclosure { }\nlimits { size 41mm x 60mm x 60mm }"), ["C032"]);
    // Without an enclosure the board has to keep to it, with the jack, which reaches 2 mm over an edge.
    let bare = |size: &str| codes(&changed("limits {", &format!("limits {{ size {size};")));
    assert_eq!(bare("42mm x 42mm x 60mm"), [""; 0]);
    assert_eq!(bare("41.9mm x 41.9mm x 60mm"), ["C032"]);
    assert_eq!(bare("39.99mm x 40mm x 60mm"), ["C032"]);
    assert_eq!(bare("42mm x 42mm x 1.6mm"), ["C032"]);
    let turned = |size: &str| {
        let d = check(&changed("size 40mm x 40mm;", "size 40mm x 50mm;").replace("limits {", &format!("limits {{ size {size};")));
        d.0.iter().find(|d| d.code == "C032").unwrap().help.clone().unwrap_or_default().contains("turned by 90 degrees")
    };
    assert!(turned("50mm x 42mm x 60mm") && !turned("49mm x 42mm x 60mm"));
    // Exactly as high as allowed, however the sum is rounded.
    let source = |wall: u32, limit: &str| {
        let device = changed("test-points none;", screws);
        let device = device.replace("size 40mm x 40mm;", "size 40mm x 40mm; thickness 0.8mm;");
        let shell = format!("enclosure {{ below 3mm; wall {}mm }}\n{limit} }}", f64::from(wall) / 10.0);
        format!("{} {shell}", device.trim_end().strip_suffix('}').unwrap())
    };
    let mut above = 0;
    for wall in 10..30 {
        let (x, y, z) = design(&source(wall, "")).size_mm();
        let limit = format!("{z:.2}");
        above += u32::from(z > limit.parse().unwrap());
        assert_eq!(codes(&source(wall, &format!("limits {{ size {x:.2}mm x {y:.2}mm x {limit}mm }}"))), [""; 0], "{wall}");
    }
    assert!(above > 0, "nothing was rounded up");
    // The leads of the jack reach 3 mm down, 1.6 mm of that inside the board.
    assert_eq!(shell(screws, "enclosure { below 1.6mm }"), [""; 0]);
    assert_eq!(shell(screws, "enclosure { below 1.5mm }"), ["C034"], "a case needs 0.2 mm of air");
    // What no printer makes and no screw holds is known before the board is laid out.
    for wrong in ["wall 0.01mm", "gap 0mm", "above 0mm", "corner 30mm"] {
        assert_eq!(shell(screws, &format!("enclosure {{ {wrong} }}")), ["M001"], "{wrong}");
    }
    assert_eq!(shell("test-points none; hole \"M2.5\" at 5mm 5mm; hole \"M2.5\" at 9mm 5mm;", "enclosure { }"), ["M001"]);
    // What is too high is the shaft of a knob, which ends 24.5 mm above the board, and not the part under the lid.
    let knob = |shell: &str| {
        let part = "part Knob { class switch; pin 1 A passive; pin 2 B passive; source { by-hand }
            footprint \"K\" { dual 2 pitch 1mm span 10mm pad 1mm x 1mm }
            body 12mm x 13mm x 4.5mm; opening shaft 7.5mm x 7.5mm at 0mm 0mm 24.5mm }\ndevice";
        let device = changed("test-points none;", screws).replacen("device", part, 1);
        let found =
            check(&format!("{} k: Knob\n{shell}\nlimits {{ size 90mm x 90mm x 20mm }} }}", device.trim_end().strip_suffix('}').unwrap()));
        let it = found.0.iter().find(|d| d.code == "C032").unwrap_or_else(|| panic!("{found:?}")).clone();
        (it.message, it.help.unwrap())
    };
    let (said, help) = knob("enclosure { below 4mm; wall 2mm }");
    assert!(said.contains(" x 32.1 mm, the limit is"), "{said}");
    assert!(help.starts_with("the shaft of k ends ") && help.contains("outside of the case"), "{help}");
    assert!(knob("").1.starts_with("the shaft of k ends 24.5 mm above the board"));
    // However thick, an answer comes at once.
    shell(screws, "enclosure { wall 1000000m }");
    assert_eq!(shell("test-points none;", "enclosure { }"), ["C036"]);
}

/// A part of unknown height would count as flat, and a lid could stand on it.
#[test]
fn an_enclosure_needs_the_height_of_every_part() {
    let glow =
        |rest: &str| check(&format!("use checked\ndevice T {{ {BASE}\nV3 -- r: Res(1k) -- d: Glow -- GND\nV3 -- t: TestPoint\n{rest}\n}}"));
    assert_eq!(glow("").0.len(), 0);
    let found = glow("V3 -- r2: Res(1k) -- d2: Glow -- GND\nboard { screws \"M2.5\" inset 3.5mm }\nenclosure { }");
    let said: Vec<(&str, &str)> = found.0.iter().map(|d| (&d.code[..], &d.message[..])).collect();
    assert_eq!(said, [("C039", "the height of d, d2 is not known, so the enclosure may be too low")]);
    assert_eq!(found.0[0].severity, nihilo_ir::Severity::Warning);
}

/// A body in the air that no lead goes to is a mistake of the package; a resistor held a little off the
/// board is none, and neither is a body whose holes lie below it.
#[test]
fn a_body_hangs_on_its_leads() {
    let said = |apart: f64, body: &str| {
        let pad = |n: u32, x: f64| format!("pad {n} tht oval 3mm x 12mm at {x}mm 0mm drill 2mm x 11mm; ");
        let part = format!(
            "part Band {{ class other; pin 1 A passive; pin 2 B passive; through A B; footprint \"F\" {{ {} {} }}\nbody {body} leads 3mm }}\n",
            pad(1, -apart / 2.0),
            pad(2, apart / 2.0)
        );
        let found = check(&format!("use checked\n{part}device T {{ {BASE}\nV3 -- a: Band -- GND\nV3 -- b: Band -- GND\n}}"));
        found.0.iter().filter(|d| d.code == "C075").map(|d| d.message.clone()).collect::<Vec<_>>()
    };
    let told = "the body of a hangs 22 mm above the board, and a lead that goes straight up passes 2.0 mm beside it";
    assert_eq!(said(25.0, "19mm x 10mm x 1.5mm at 0mm 0mm 22mm"), [told]);
    assert_eq!(said(25.0, "25mm x 10mm x 1.5mm at 0mm 0mm 22mm"), [""; 0], "above its holes");
    assert_eq!(said(25.0, "19mm x 10mm x 1.5mm"), [""; 0], "on the board");
    assert_eq!(said(25.0, "19mm x 10mm x 1.5mm at 0mm 0mm 1.5mm"), [""; 0], "held a little off it");
}

#[test]
fn fixed_places() {
    let at = |place: &str| with(&format!("board {{ screws \"M2.5\" inset 3.5mm; {place} }}"));
    assert_eq!(at("place g at 20mm 20mm; place reg at 30mm 20mm rot 90deg"), [""; 0]);
    assert_eq!(at("place g at 20mm 20mm; place reg at 19mm 20mm"), ["C035"]);
    assert_eq!(at("place g at 20mm 20mm; place reg at 19mm 20mm; place reg bottom"), [""; 0]);
    assert_eq!(at("place g at 4mm 36mm"), ["C035"]);
    assert_eq!(at("place g at 39mm 20mm"), ["C035"]);
    // A socket that stands inside the board, or looks away from its edge: no plug goes in, whatever stands before it.
    let jack = |place: &str| {
        let found = check(&format!("use checked\ndevice T {{ {BASE}\nk: Jack\nk.P -- VIN\nk.N -- GND\nboard {{ {place} }} }}")).0;
        found.into_iter().filter(|d| d.code == "C035").map(|d| (d.message, d.help.unwrap())).collect::<Vec<_>>()
    };
    let help = "write `place k edge` and the side, `edge left at 20mm`, or leave the place to the compiler".to_string();
    assert_eq!(jack("place k at 3mm 20mm"), []);
    assert_eq!(jack("place k edge left at 20mm"), []);
    let inside = "k stands where the source puts it and has to reach through an edge of the board but ends 7 mm inside".to_string();
    assert_eq!(jack("place k at 10mm 20mm"), [(inside, help.clone())]);
    let away = "k stands where the source puts it and has to reach through an edge of the board but faces none".to_string();
    assert_eq!(jack("place k at 20mm 20mm rot 45deg"), [(away, help)]);
    // Between the edges there is room, in the rounded corner there is not.
    let corner = |radius: &str| {
        check(&format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\nboard {{ corner {radius}; place g at 3.2mm 3.2mm }} }}")).0
    };
    let told = corner("6mm");
    let d = told.iter().find(|d| d.code == "C035").unwrap_or_else(|| panic!("{told:?}"));
    let fits = d.data["fits_mm"].as_f64().unwrap();
    assert!(d.message.contains("rounded corner of 6 mm") && fits > 0.0 && fits < 6.0, "{d:?}");
    assert!(!corner(&format!("{fits}mm")).iter().any(|d| d.code == "C035"));
    assert!(corner(&format!("{}mm", fits + 0.1)).iter().any(|d| d.code == "C035"));
    let found =
        check(&format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\nboard {{ place g at 20mm 20mm; place reg at 19mm 20mm }} }}"));
    let d = &found.0[0];
    assert_eq!(d.message, "g and reg need the same place on the board");
    // On two sides of the board it is the holes, and they are named.
    let both = "place k edge left at 20mm; place reg at 4mm 20mm; place reg bottom";
    let found = check(&format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\nk: Jack\nk.P -- VIN\nk.N -- GND\nboard {{ {both} }} }}")).0;
    let through = found.iter().find(|d| d.code == "C035").unwrap_or_else(|| panic!("{found:?}"));
    assert!(through.message.contains("stand on two sides of the board"), "{through:?}");
    assert!(through.help.as_deref().unwrap().contains("; k has holes there at ("), "{through:?}");
    assert_eq!(d.data["reg"]["x0"], 18.25);
    let help = d.help.as_deref().unwrap();
    assert!(help.contains("reg takes x 18.25..") && help.contains("g takes x "), "{help}");
    let found =
        check(&format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\nboard {{ screws \"M2.5\" inset 3.5mm; place g at 4mm 36mm }} }}"));
    let help = found.0[0].help.as_deref().unwrap();
    assert!(help.contains("each screw a circle of ") && help.contains("(3.5, 3.5)"), "{help}");
    assert_eq!(found.0[0].data["screws"][0][0], 3.5);
}

/// Whoever wires by a wrong label destroys the device. A name that says nothing of a voltage,
/// or a voltage that nobody has declared, is left alone.
#[test]
fn texts_tell_the_net_beside_them() {
    let of = |text: &str, pin: &str| with(&format!("board {{ text \"{text}\" near j.{pin} }}"));
    // j.P is on 5 V, j.N on ground.
    for right in ["GND", "gnd", "0V", "-", "V-", "BAT-", "VSS", "TX", "-12V", "NOT 5V"] {
        assert_eq!(of(right, "N"), if right == "-12V" { vec!["C017"] } else { vec![] }, "{right} at ground");
    }
    for right in ["5V", "+5V", "5.0V", "5V0", "+", "V+", "BAT+", "VIN", "VCC", "VBUS", "TX", "D+", "5", "4.5V", "9-24V", "V"] {
        assert_eq!(of(right, "P"), [""; 0], "{right} at 5 V");
    }
    for wrong in ["GND", "gnd", "0V", "-", "V-", "BAT-", "VSS", "3V3", "3.3V", "12V", "-5V", "24 V"] {
        assert_eq!(of(wrong, "P"), ["C017"], "{wrong} at 5 V");
    }
    for wrong in ["5V", "+", "V+", "BAT+", "VIN", "VCC", "VDD", "VBUS", "3V3", "24V"] {
        assert_eq!(of(wrong, "N"), ["C017"], "{wrong} at ground");
    }
    // The low side of a switched load, and a signal, are neither.
    let switched = "q: Low\nq.S -- GND\nq.D -- r: Watt(1k) -- VIN\nq.G -- V3\n";
    for text in ["-", "GND", "5V", "+"] {
        assert_eq!(with(&format!("{switched}board {{ text \"{text}\" near q.D }}")), [""; 0], "{text} at an output");
    }
    // Of a whole part nobody knows which contact is meant.
    assert_eq!(with("board { text \"GND\" near j }"), [""; 0]);
    let d = check(&format!("use checked\ndevice T {{ {BASE}\nboard {{ text \"GND\" near j.P }}\n}}"));
    assert!(d.0[0].is_error());
    assert_eq!(d.0[0].message, "the text `GND` stands beside j.P, which is on VIN of 5V");
}

/// The findings of one kind in a design with these lines.
fn of(code: &str, lines: &str) -> Vec<String> {
    let found = check(&format!("use checked\ndevice T {{\nnet GND ground\n{lines}\nboard {{ size 60mm x 60mm; test-points none }}\n}}"));
    found.0.into_iter().filter(|d| d.code == code).map(|d| d.message).collect()
}

/// Two transistors in series between a supply and a load, as in a switch that blocks both ways.
#[test]
fn a_large_current_without_a_name() {
    let pair = |net: &str, kind: &str| {
        of("C062", &format!("net V12 12V\nnet OUT 12V\n{net}\na: {kind}\nb: {kind}\na.D -- V12\na.S -- MID\nb.S -- MID\nb.D -- OUT"))
    };
    let said = pair("net MID", "Strong");
    assert_eq!(said.len(), 1);
    assert!(said[0].starts_with("MID lies between a and b") && said[0].contains("0.2 mm"), "{said:?}");
    // One word silences it: a current, or a voltage.
    assert_eq!(pair("net MID amps 20A", "Strong"), [""; 0]);
    assert_eq!(pair("net MID 12V", "Strong"), [""; 0]);
    // Two small ones.
    assert_eq!(pair("net MID", "Low"), [""; 0]);
    // One end only: whatever hangs there says itself how much it takes.
    assert_eq!(of("C062", "net V12 12V\nnet MID\nq: Strong\nV12 -- r: Res(1k) -- MID\nq.D -- MID\nq.S -- GND"), [""; 0]);
    // The gates of two are no way for it.
    assert_eq!(
        of("C062", "net V12 12V\nnet G\na: Strong\nb: Strong\na.G -- G\nb.G -- G\na.D -- V12\nb.D -- V12\na.S -- GND\nb.S -- GND"),
        [""; 0]
    );
    // A shunt, and a contact.
    let shunt =
        |ohms: &str| of("C062", &format!("net V12 12V\nnet MID\nq: Strong\nq.D -- V12\nq.S -- MID\nMID -- r: Sense({ohms}) -- GND"));
    assert_eq!(shunt("2mohm").len(), 1);
    assert_eq!(shunt("1ohm"), [""; 0]);
    let contact =
        |part: &str| of("C062", &format!("net V12 12V\nnet MID\nq: Strong\nj: {part}\nq.D -- V12\nq.S -- MID\nj.P -- MID\nj.N -- GND"));
    assert_eq!(contact("Screwed").len(), 1);
    assert_eq!(contact("Jack"), [""; 0]);
}

#[test]
fn nothing_melts() {
    let behind = |plug: &str, between: &str, supply: &str| {
        let lines = format!(
            "net VIN 12V\nnet V12 12V\nj: {plug}\nj.P -- VIN\nj.N -- GND\n{between}\nq: Strong\nq.D -- V12\nq.S -- GND
            harness {{ s: {supply}\ns.P -- VIN\ns.N -- GND }}"
        );
        of("C063", &lines)
    };
    let direct = "a: Strong\na.D -- VIN\na.S -- V12";
    let said = behind("Screwed", direct, "Mains");
    assert_eq!(said, ["nothing melts between j and a: a short behind it gets all that the supply has"]);
    assert_eq!(behind("Screwed", "VIN -- f: Thick -- V12", "Mains"), [""; 0]);
    // A plug for small currents, and a supply that gives no more.
    assert_eq!(behind("Jack", direct, "Mains"), [""; 0]);
    assert_eq!(behind("Screwed", direct, "Small3A"), [""; 0]);
    // The supply comes in at `j`, behind which there is a fuse; at `k` the wires of a red button go out and come back.
    let button = |fed: &str| {
        of(
            "C063",
            &format!(
                "net VIN 12V\nnet V12 12V\nnet BACK\nj: Screwed\nj.P -- VIN\nj.N -- GND\nk: Screwed\nk.P -- VIN\nk.N -- BACK\n\
                 VIN -- f: Thick -- V12\nq: Strong\nq.D -- V12\nq.S -- GND\na: Strong\na.D -- VIN\na.S -- V12\nharness {{ s: Mains\ns.P -- {fed}.P\ns.N -- GND }}"
            ),
        )
    };
    let said = |name: &str| format!("nothing melts between {name} and a: a short behind it gets all that the supply has");
    assert_eq!(button("j"), [said("j")]);
    assert_eq!(button("k"), [said("k")]);
    // A large plug that nothing feeds is an output.
    let output = "net V12 12V\nq: Strong\nq.D -- V12\nq.S -- GND\nj: Screwed\nj.P -- V12\nj.N -- GND";
    assert_eq!(of("C063", output), [""; 0]);
}

/// The cell of a device that is carried about, its charger, and a regulator behind them.
#[test]
fn a_cell_and_its_charger() {
    let wired = |lead: &str, cell: &str, charger: &str, more: &str| {
        let d = check(&format!(
            "use checked\ndevice T {{ {BASE}\nnet BAT 3.7V\nnet OUT 3.3V\ncell: {cell}\n{lead}\ncell.N -- GND
            fill: {charger}\nfill.IN -- VIN\nfill.OUT -- BAT\nfill.GND -- GND
            r2: Reg33\nr2.IN -- BAT\nr2.OUT -- OUT\nr2.GND -- GND\n{more}\n}}"
        ));
        let one = |x: &nihilo_ir::Diag| ["C003", "C016", "C024", "C063"].contains(&x.code.as_str()) && !x.message.starts_with("r2 ");
        d.0.iter().filter(|x| one(x)).map(|x| format!("{} {}", x.code, x.message)).collect::<Vec<_>>()
    };
    let found = |cell: &str, charger: &str, more: &str| wired("cell.P -- BAT", cell, charger, more);
    // What a cell is charged with is measured by the cell and not by its nominal voltage, and it is there to be fed.
    assert_eq!(found("Guarded", "Fills", ""), [""; 0]);
    assert_eq!(found("Guarded", "Fills(4.5V)", ""), ["C024 fill delivers 4.5V, but a full cell has 4.2V"]);
    assert_eq!(found("Guarded", "Fills(3.3V)", ""), ["C024 fill delivers 3.3V, but BAT is declared as 3.7V"]);
    // Two cells beside each other, and two chargers.
    let second = "other: Guarded\nother.P -- BAT\nother.N -- GND";
    assert_eq!(found("Guarded", "Fills", second), ["C016 cell, fill and other both feed BAT"]);
    let second = "f2: Fills\nf2.IN -- VIN\nf2.OUT -- BAT\nf2.GND -- GND";
    assert_eq!(found("Guarded", "Fills", second), ["C016 f2 and fill both feed BAT"]);
    // A holder is no cell, but it stands for one that nobody names.
    let holder = "h: Holder3A\nh.PLUS -- BAT\nh.MINUS -- GND";
    assert_eq!(found("Guarded", "Fills", holder), [""; 0]);
    // Nothing limits what comes out of this one.
    let said = "C063 nothing melts between cell and r2: a short behind it gets all that the supply has";
    assert_eq!(found("Bare", "Fills", ""), [said]);
    // Behind a fuse, and behind a transistor that keeps out one that was turned round.
    let fused = "net LEAD 3.7V\ncell.P -- LEAD\nLEAD -- melts: Thick -- BAT";
    let guarded = "net LEAD 3.7V\ncell.P -- LEAD\nguard: Strong\nguard.D -- LEAD\nguard.S -- BAT\nguard.G -- GND";
    for lead in [fused, guarded] {
        assert_eq!(wired(lead, "Guarded", "Fills", ""), [""; 0], "{lead}");
        assert_eq!(wired(lead, "Guarded", "Fills(4.5V)", ""), ["C024 fill delivers 4.5V, but a full cell has 4.2V"], "{lead}");
    }
}

/// A thermistor that a resistor or ground stands for tells the charger nothing of the cold.
#[test]
fn a_cell_that_is_charged_in_the_cold() {
    let found = |ambient: &str, cell: &str, charger: &str, more: &str| {
        let d = check(&format!(
            "use checked\ndevice T {{ {}\nnet BAT 3.7V\ncell: {cell}\ncell.P -- BAT\ncell.N -- GND
            fill: {charger}\nfill.IN -- VIN\nfill.OUT -- BAT\nfill.GND -- GND\n{more}\n}}",
            BASE.replace("ambient 0C..50C", &format!("ambient {ambient}"))
        ));
        d.0.iter().filter(|x| x.code == "C070").map(|x| x.message.clone()).collect::<Vec<_>>()
    };
    let said =
        |does: &str, lacks: &str| format!("fill charges cell, which may be charged at 0C..45C, and the device works at {does}: {lacks}");
    let without = "fill.TS has no thermistor: on ground it charges at any temperature";
    let feeling = |ambient: &str, more: &str| found(ambient, "Guarded", "FeelingCharger", more);
    assert_eq!(feeling("0C..40C", "fill.TS -- GND"), [""; 0]);
    assert_eq!(feeling("-10C..40C", "fill.TS -- GND"), [said("-10C..40C", without)]);
    assert_eq!(feeling("0C..50C", "fill.TS -- GND"), [said("0C..50C", without)]);
    // Neither does a resistor feel anything, and a thermistor behind a divider does.
    assert_eq!(feeling("-10C..40C", "net TS\nfill.TS -- TS -- r: Res(10k) -- GND"), [said("-10C..40C", without)]);
    assert_eq!(feeling("-10C..40C", "net TS\nfill.TS -- TS\nt: Feels\nt.A -- TS\nt.B -- GND"), [""; 0]);
    let behind = "net TS\nnet FAR\nfill.TS -- TS -- r: Res(1k) -- FAR\nt: Feels\nt.A -- FAR\nt.B -- GND";
    assert_eq!(feeling("-10C..40C", behind), [""; 0]);
    // A charger without such an input, and a cell that says nothing.
    let lacks = "it has no input for a thermistor";
    assert_eq!(found("-10C..40C", "Guarded", "Fills", ""), [said("-10C..40C", lacks)]);
    assert_eq!(found("-10C..40C", "Bare", "Fills", ""), [""; 0]);
}

#[test]
fn a_board_that_nothing_holds() {
    let board = |plugs: &str, board: &str| {
        let source = format!(
            "use checked\ndevice T {{\nnet GND ground\nnet V 5V\n{plugs}\nboard {{ size 60mm x 60mm; test-points none; {board} }}\n}}"
        );
        check(&source).0.into_iter().filter(|d| d.code == "C064").map(|d| d.severity).collect::<Vec<_>>()
    };
    let two = "a: Jack\na.P -- V\na.N -- GND\nb: Jack\nb.P -- V\nb.N -- GND";
    assert_eq!(board(two, ""), [nihilo_ir::Severity::Note]);
    assert!(board(two, "screws \"M3\" inset 4mm").is_empty());
    assert!(board("a: Jack\na.P -- V\na.N -- GND", "").is_empty());
}

/// What moves something and says nothing about the day on which a part of it breaks.
#[test]
fn nobody_said_what_must_hold() {
    let motor = "use checked\nuse chip/tiny\ndevice T { BASE\n m: Spins\n m.P -- V3\n m.N -- GND\n SAFETY }".replace("BASE", BASE);
    let found = check(&motor.replace("SAFETY", ""));
    let note = found.0.iter().find(|d| d.code == "H013").unwrap();
    assert_eq!((note.severity, &note.subject[..]), (nihilo_ir::Severity::Note, &["m".to_string()][..]));
    let said = codes(&motor.replace("SAFETY", "safety { volts V3 ..4V }"));
    // And that a sentence in the source is no proof.
    assert!(!said.contains(&"H013".into()) && said.contains(&"H014".into()), "{said:?}");
    // A motor of the harness hangs on the board as well.
    let outside = format!(
        "use checked\nuse chip/tiny\npart Fan {{ class harness; brief \"f\"; pin 1 P passive; pin 2 N passive\nmodel {{ dcmotor m P N ohms 6ohm henries 1mH kt 0.01 }} }}\n\
         device T {{ {BASE}\n harness {{ fan: Fan\n fan.P -- V3\n fan.N -- GND }} }}"
    );
    assert!(codes(&outside).contains(&"H013".into()), "{:?}", codes(&outside));
    // A board that is sold without its motor.
    let beside = "m: HarnessMotor\nm.P -- VIN\nm.N -- GND";
    assert!(with(&format!("harness {{\n{beside}\n}}")).contains(&"H013".into()));
    let without = with("");
    assert!(!without.contains(&"H013".into()) && !without.contains(&"H014".into()));
}

/// A button that is there to stop a device, and what is said of it.
#[test]
fn a_stop_and_no_promise() {
    let button = |param: &str, safety: &str| {
        let part = format!(
            "part Halt {{ class switch; {param}; pin 1 A passive; pin 2 B passive; through A B; stimulus pressed 0 0..1 \"a hand\"\nstimulus other 0 0..1 \"a hand\""
        );
        let text = format!(
            "use checked\nuse chip/tiny\n{part}\nmodel {{ switch s A B closed 1 }}\n\
             footprint \"K\" {{ pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 3mm 0mm }} }}\ndevice T {{ {BASE}\n net HELD\n halt: Halt\n halt.A -- V3\n halt.B -- HELD\n\n {safety} }}"
        );
        check(&text).0.into_iter().find(|d| d.code == "J039").map(|d| (d.severity, d.subject, d.message))
    };
    let stops = "param stops text \"pressed\"";
    let (severity, subject, said) = button(stops, "").unwrap();
    assert_eq!((severity, &subject[..]), (nihilo_ir::Severity::Note, &["halt".to_string()][..]));
    assert_eq!(said, "halt is there to stop this device, and nothing says what is dead once it is pressed");
    // Another promise is none for this button, and neither is one of what else it can do.
    assert!(button(stops, "safety { volts V3 ..4V }").is_some());
    assert!(button(stops, "safety { when set halt.other 1 { volts HELD ..1V within 10ms } }").is_some());
    assert!(button(stops, "safety { when set halt.pressed 1 { volts HELD ..1V within 10ms } }").is_none());
    // A button of which its package says nothing.
    assert!(button("param size length 6mm", "").is_none());
}

/// Only what hangs on its output goes through a regulator, whatever a motor takes in front of it.
#[test]
fn what_is_behind_a_regulator() {
    let taker = |part: &str| format!("x: {part}\nx.VCC -- V3\nx.GND -- GND");
    let device = |extra: &str| {
        let base = BASE.replace("supply-current 100mA", "supply-current 1.5A");
        let base = base.replace("g: Gate\n", "").lines().filter(|l| !l.trim_start().starts_with("g.")).collect::<Vec<_>>().join("\n");
        check(&format!("use checked\ndevice T {{ {base}\n{extra}\n}}")).0
    };
    assert_eq!(device(&taker("Thrifty")), []);
    let hungry = device(&taker("Hungry"));
    let told: Vec<_> = hungry.iter().map(|d| (d.code.as_str(), d.severity)).collect();
    assert_eq!(told, [("C025", nihilo_ir::Severity::Warning)], "{hungry:?}");
    assert!(hungry[0].message.contains("400mA"), "{}", hungry[0].message);
    // 20 mA of a resistor and those of a part behind a small resistor count, too.
    let sum = device(&format!("{}\nnet VX 3.3V\nV3 -- s: Watt(10ohm) -- VX\ny: Hungry\ny.VCC -- VX\ny.GND -- GND", taker("Hungry")));
    assert!(sum.iter().any(|d| d.code == "C024" && d.message.contains("800mA")), "{sum:?}");
    // A resistor with a capacitor behind it, which damps, takes nothing for long: what is said of its net is for the copper.
    let damped = "net FAR amps 0.9A\nnet DAMP amps 0.9A\nV3 -- s: Watt(1ohm) -- FAR -- t: Watt(1ohm) -- DAMP\nDAMP -- c: Bulk(10uF) -- GND";
    let regulators =
        |found: Vec<nihilo_ir::Diag>| found.into_iter().map(|d| d.code).filter(|c| c == "C024" || c == "C025").collect::<Vec<_>>();
    assert_eq!(regulators(device(&format!("{}\n{damped}", taker("Thrifty")))), [""; 0]);
    assert_eq!(regulators(device(&format!("{damped}\nx: Hungry\nx.VCC -- DAMP\nx.GND -- GND"))), ["C024", "C025"]);
}

/// The first Raspberry Pi 4 had one resistor for both contacts, and no power from a cable with a chip in it.
#[test]
fn a_usb_inlet() {
    let base = BASE.replace("j: Jack\n", "").lines().filter(|l| !l.trim_start().starts_with("j.")).collect::<Vec<_>>().join("\n");
    let base = base.replace("place j edge left", "place s edge top");
    let found = |wires: &str| {
        let source = format!("use checked\ndevice T {{ {base}\ns: Socket\ns.VBUS -- VIN\ns.GND -- GND\n{wires}\n}}");
        check(&source).0.into_iter().filter(|d| d.code == "C067").map(|d| d.message).collect::<Vec<_>>()
    };
    let cc = "s.CC1 -- r1: Watt(5.1k) -- GND\ns.CC2 -- r2: Watt(5.1k) -- GND";
    assert_eq!(found(cc), [""; 0]);
    assert!(found("s.CC1 -- r1: Watt(5.1k) -- GND\ns.CC2 -- s.CC1")[0].starts_with("s.CC1 and s.CC2 share one net"));
    assert!(found("s.CC1 -- r1: Watt(5.1k) -- GND")[0].starts_with("s.CC2 has no resistor to ground"));
    assert!(found("")[0].starts_with("s.CC1 and s.CC2 have no resistor"));
    assert!(found(&cc.replace("r2: Watt(5.1k)", "r2: Watt(10k)"))[0].starts_with("s.CC2 has 10kΩ to ground"));
    // 10 uF are what a device may have, on both sides of what lets the current through.
    assert_eq!(found(&format!("{cc}\nVIN -- c: Bulk(10uF) -- GND")), [""; 0]);
    let behind = found(&format!("{cc}\nnet VX 5V\nVIN -- c: Bulk(4.7uF) -- GND\nVIN -- d: Rectifier -- VX\nVX -- e: Bulk(22uF) -- GND"));
    assert!(behind[0].starts_with("c, e take the charge of 26.7uF when s is plugged in"), "{behind:?}");
    // The regulator starts slowly.
    assert_eq!(found(&format!("{cc}\nV3 -- c: Bulk(100uF) -- GND")), [""; 0]);
}

/// It has no footprint that could lie turned round.
#[test]
fn a_motor_beside_the_board() {
    assert_eq!(with("m: Servo\nm.VM -- VIN\nm.GND -- GND"), ["H013"]);
}

/// Two regulators and nobody who says what he draws: how they share the current of the device is not known, and with a motor
/// most of it goes past them. One line for all, and no temperature that nobody has reckoned.
#[test]
fn several_regulators_are_not_heated_by_a_guess() {
    let source =
        |extra: &str| format!("use checked\ndevice T {{ {}\n{extra}\n}}", BASE.replace("supply-current 100mA", "supply-current 1A"));
    let regulators = |source: &str| {
        let of = |d: &nihilo_ir::Diag| d.code == "C024" || d.code == "C025";
        check(source).0.into_iter().filter(of).map(|d| (d.code, d.severity, d.message)).collect::<Vec<_>>()
    };
    let second = "net REF 3.3V\nu: Ref33\nu.IN -- VIN\nu.OUT -- REF\nu.GND -- GND\nx: Fussy\nx.VCC -- REF\nx.GND -- GND";
    let text = "nobody says what g, x take, so whether reg, u can carry that is not looked at here";
    assert_eq!(regulators(&source(second)), [("C024".to_string(), nihilo_ir::Severity::Note, text.to_string())]);
    let motor = regulators(&source("m: Servo\nm.VM -- VIN\nm.GND -- GND"));
    assert_eq!(motor.len(), 1, "{motor:?}");
    assert!(motor[0].2.starts_with("nobody says what g take"), "{motor:?}");
    // What is said is counted, motor or not.
    let said = source("m: Servo\nm.VM -- VIN\nm.GND -- GND").replace("net V3 3.3V", "net V3 3.3V amps 500mA");
    assert_eq!(regulators(&said).iter().map(|d| (d.0.as_str(), d.1)).collect::<Vec<_>>(), [("C025", nihilo_ir::Severity::Warning)]);
    assert_eq!(regulators(&said.replace("500mA", "20mA")), []);
    // Of a net behind a small resistor, too.
    let behind = BASE
        .replace("supply-current 100mA", "supply-current 1A")
        .replace("g.VCC -- V3", "net VG 3.3V amps 500mA\ng.VCC -- VG\nV3 -- small: Sense(0.1ohm) -- VG");
    let behind = regulators(&format!("use checked\ndevice T {{ {behind}\n}}"));
    assert!(behind.iter().any(|d| d.0 == "C025" && d.1 == nihilo_ir::Severity::Warning), "{behind:?}");
}

#[test]
fn switches_and_chargers_are_no_regulators() {
    let found = |extra: &str| severity(&format!("use checked\ndevice T {{ {BASE}\n{extra}\n}}"));
    let wired = |part: &str, out: &str, net: &str| {
        format!("net VO {net}\np: {part}\np.IN -- VIN\np.GND -- GND\np.{out} -- VO\nx: Thrifty\nx.VCC -- VO\nx.GND -- GND")
    };
    assert_eq!(found(&wired("Pass", "OUT", "5V")), [""; 0]);
    assert_eq!(found(&wired("Charger", "BAT", "3.7V")), [""; 0]);
    // A cell of lithium iron phosphate would be charged to 4.2 V: that it is lower than what the
    // charger makes in the end is all that the netlist says.
    assert_eq!(found(&wired("Charger", "BAT", "4.8V")), ["C024"]);
}

#[test]
fn a_bridged_regulator_feeds_nobody() {
    let found = |wires: &str| with(&format!("b: Bridged\nb.GND -- GND\n{wires}"));
    assert_eq!(found("b.VDD -- V3\nb.V3 -- V3"), [""; 0]);
    assert_eq!(found("b.VDD -- VIN\nb.V3 -- V3"), ["C016"]);
    // A small resistor in front of both, or of one.
    let filtered = |wires: &str| found(&format!("net VB 3.3V\nV3 -- r: Sense(1ohm) -- VB\n{wires}"));
    assert_eq!(filtered("b.VDD -- VB\nb.V3 -- VB"), [""; 0]);
    assert_eq!(filtered("b.VDD -- VB\nb.V3 -- V3"), [""; 0]);
}

/// A reference for its levels on what it makes does not bridge it.
#[test]
fn a_regulator_feeds_beside_a_reference() {
    let found = |vin: &str, vref: &str| {
        with(&format!(
            "net VC 3.3V\nnet VD 3.3V\nVD -- jd: Watt(1ohm) -- V3\nc: Computer\nc.GND -- GND\nc.VIN -- {vin}\nc.OUT -- VC\nc.VREF -- {vref}\nx: Exact33\nx.VDD -- VC\nx.GND -- GND"
        ))
    };
    assert_eq!(found("VIN", "VD"), ["C003"]);
    assert_eq!(found("VIN", "VC"), ["C003"]);
    // Here it really makes nothing.
    assert_eq!(with("c: Computer\nc.GND -- GND\nc.VIN -- V3\nc.OUT -- V3\nc.VREF -- V3"), [""; 0]);
}

/// How far a level rises is not told by a contact as it lies at rest.
#[test]
fn a_contact_that_opens() {
    let found = |contact: &str| {
        with(&format!(
            "net LOOP\ng2: Gate\ng2.VCC -- V3\ng2.GND -- GND\ng2.EN -- V3\nV3 -- up: Watt(10k) -- LOOP\nLOOP -- end: Watt(10k) -- g2.A\n\
             p: Plug\np.P -- LOOP\np.N -- GND\nharness {{ far: {contact}\nfar.A -- LOOP\nfar.B -- GND }}"
        ))
    };
    assert_eq!(found("EndSwitch"), [""; 0]);
    assert_eq!(found("Leaky"), ["C009"]);
}

/// While its switch is open the current of the coil goes through a diode outside, or nowhere.
#[test]
fn a_converter_and_its_diode() {
    let device = |supply: &str, out: &str, diode: &str| {
        severity(&format!(
            "use checked\ndevice T {{ {BASE}\nnet VB {supply}\nnet VO {out}\nnet SW\nu: Steps\nu.VIN -- VB\nu.GND -- GND\nu.SW -- SW\n\
             l: Choke\nl.A -- SW\nl.B -- VO\n{diode}\n}}"
        ))
        .into_iter()
        .filter(|c| c.starts_with("C074") || c.starts_with("C020"))
        .collect::<Vec<_>>()
    };
    let wheel = "d: Freewheel\nd.A -- GND\nd.K -- SW";
    assert_eq!(device("24V", "5V amps 2A", wheel), [""; 0]);
    assert_eq!(device("24V", "5V amps 2A", ""), ["C074"]);
    assert_eq!(device("24V", "5V amps 2A", "d: Freewheel\nd.K -- GND\nd.A -- SW").len(), 1);
    // Behind a shunt it is one as well, and between other nets it is none.
    assert_eq!(device("24V", "5V amps 2A", "net S\nd: Freewheel\nd.A -- S\nd.K -- SW\nS -- r: Sense(100mohm) -- GND"), [""; 0]);
    assert_eq!(device("24V", "5V amps 2A", "d: Freewheel\nd.A -- GND\nd.K -- VO"), ["C074"]);
    // 2 A and 60 V are what it is made for. At 24 V it carries 19/24 of the current.
    assert_eq!(device("24V", "5V amps 2.5A", wheel), [""; 0]);
    assert_eq!(device("24V", "5V amps 2.6A", wheel), ["C074?"]);
    assert_eq!(device("24V", "5V amps 2.6A", &format!("{wheel}\nd2: Freewheel\nd2.A -- GND\nd2.K -- SW")), [""; 0]);
    assert_eq!(device("61V", "5V amps 1A", wheel), ["C074"]);
    let varies = device("9V..61V", "5V amps 1A", wheel);
    assert_eq!(varies, ["C074"]);

    let up = |out: &str, diode: &str| {
        severity(&format!(
            "use checked\ndevice T {{ {BASE}\nnet VO {out}\nnet SW\nu: Lifts\nu.VIN -- VIN\nu.GND -- GND\nu.SW -- SW\nl: Choke\nl.A -- VIN\nl.B -- SW\n{diode}\n}}"
        ))
        .into_iter()
        .filter(|c| c.starts_with("C074") || c.starts_with("C020"))
        .collect::<Vec<_>>()
    };
    let to_out = "d: Freewheel\nd.A -- SW\nd.K -- VO";
    assert_eq!(up("24V amps 1A", to_out), [""; 0]);
    assert_eq!(up("24V amps 1A", ""), ["C074"]);
    // From 24 V to 5 V it conducts for good, and that says enough.
    assert_eq!(up("24V amps 1A", "d: Freewheel\nd.K -- SW\nd.A -- VO"), ["C020"]);
    // A clamp at the switch is not the way out.
    assert_eq!(up("24V amps 1A", "d: Freewheel\nd.K -- SW\nd.A -- GND"), ["C074"]);
    assert_eq!(up("80V amps 1A", to_out), ["C074"]);
    assert_eq!(up("24V amps 3A", to_out), ["C074?"]);
}

/// The gate of a P-channel transistor in a supply, and everything that keeps it from getting too far from its source.
#[test]
fn a_gate_too_far_from_its_source() {
    let found = |supply: &str, gate: &str| {
        severity(&format!(
            "use checked\ndevice T {{ {BASE}\nnet VB {supply}\nnet VL {supply}\nnet G\nq: ShyHigh\nq.S -- VB\nq.D -- VL\nq.G -- G\n{gate}\n}}"
        ))
        .into_iter()
        .filter(|c| c.starts_with("C073"))
        .count()
    };
    let pulled = "VB -- up: Res(10k) -- G\nn: Low\nn.D -- G\nn.S -- GND\nn.G -- g.Y";
    assert_eq!(found("15V", pulled), 1);
    assert_eq!(found("7.9V", pulled), 0);
    // At its upper end.
    assert_eq!(found("7V..9V", pulled), 1);
    // Two of 10k share it: 7.5 V. With 4.7k below, 10.2 V.
    let shared =
        |below: &str| format!("net N\nVB -- up: Res(10k) -- G\nG -- down: Watt({below}) -- N\nn: Low\nn.D -- N\nn.S -- GND\nn.G -- g.Y");
    assert_eq!(found("15V", &shared("10k")), 0);
    assert_eq!(found("15V", &shared("4.7k")), 1);
    // Protection against a supply the wrong way round, with a Zener diode of 3.2 V and without.
    let protects = "G -- down: Watt(10k) -- GND";
    assert_eq!(found("15V", protects), 1);
    assert_eq!(found("15V", &format!("{protects}\nz: Zener\nz.K -- VB\nz.A -- G")), 0);
    // Turned round it is a diode from the supply to nobody's gate.
    assert_eq!(found("15V", &format!("{protects}\nz: Zener\nz.K -- GND\nz.A -- G")), 1);

    let low = |gate: &str| {
        let more = format!("net VB 12V\nnet G\nq: ShyLow\nq.S -- GND\nq.D -- VB\nq.G -- G\n{gate}");
        with(&more).into_iter().filter(|c| c == "C073").count()
    };
    assert_eq!(low("G -- up: Watt(10k) -- VB"), 1);
    assert_eq!(low("G -- up: Watt(10k) -- VB\nG -- down: Watt(10k) -- GND"), 0);
    assert_eq!(low("G -- r: Watt(1k) -- g.Y"), 0);
}

/// A signal above what its document allows, where no absolute maximum is known.
#[test]
fn a_line_above_its_range() {
    let found = |wiring: &str| {
        let more = format!("net VM 12V\nnet VL 5V\nnet LINE\ns: Line5\ns.VDD -- VM\ns.GND -- GND\n{wiring}");
        with(&more).into_iter().filter(|c| c == "C003").count()
    };
    assert_eq!(found("s.SIG -- LINE\nVM -- r: Watt(1k) -- LINE"), 1);
    assert_eq!(found("s.SIG -- VM"), 1);
    assert_eq!(found("s.SIG -- LINE\nVL -- r: Watt(1k) -- LINE"), 0);
    assert_eq!(found("s.SIG -- LINE\nVM -- r: Watt(10k) -- LINE\nLINE -- d: Watt(5.6k) -- GND"), 0);
}

/// A shunt reference behind a resistor makes a supply of the voltage that its divider says, for less than the resistor passes.
#[test]
fn a_shunt_reference_feeds() {
    let found = |volts: &str, ohms: &str, wiring: &str| {
        let more = format!("net own {volts}\nVIN -- r: Watt({ohms}) -- own\nu: Shunts\n{wiring}\nown -- load: Watt(10k) -- GND");
        with(&more).into_iter().filter(|c| c == "C006").count()
    };
    let plain = "u.CATHODE -- own\nu.REF -- own\nu.ANODE -- GND";
    assert_eq!(found("2.5V", "470ohm", plain), 0);
    assert_eq!(found("3.3V", "470ohm", plain), 1);
    // 2.5 V * (1 + 1k / 5.1k) = 2.99 V.
    let divided = "net MID\nu.CATHODE -- own\nown -- up: Watt(1k) -- MID -- low: Watt(5.1k) -- GND\nu.REF -- MID\nu.ANODE -- GND";
    assert_eq!(found("3V", "470ohm", divided), 0);
    assert_eq!(found("2.5V", "470ohm", divided), 1);
    // Without its ground it takes nothing.
    assert_eq!(found("2.5V", "470ohm", "net AIR\nu.CATHODE -- own\nu.REF -- own\nu.ANODE -- AIR"), 1);
    // The chip behind it takes 1 mA, of which 10 kohm leave a quarter.
    let chip = format!("{plain}\np: Picky3\np.VCC -- own\np.GND -- GND");
    assert_eq!(found("2.5V", "470ohm", &chip), 0);
    assert_eq!(found("2.5V", "10k", &chip), 1);
}

/// The two ends of the capacitor of a bootstrap or a charge pump on one net: there is no capacitor, whatever stands there.
#[test]
fn a_capacitor_with_its_ends_together() {
    let picky = "p: Picky\np.VCC -- V3\np.GND -- GND\n";
    let said = |more: &str| {
        let d = design(&format!("use checked\ndevice T {{ {BASE}\n{picky}{more} }}"));
        assert!(d.parts.iter().filter(|p| p.path.starts_with("p.c_c")).all(|c| c.pins[0] != c.pins[1]), "a shorted one was added");
        nihilo_check::check(&d).0.into_iter().filter(|x| x.code == "C015").map(|x| x.message).collect::<Vec<_>>()
    };
    let told = ["p.CP and p.CN are one net, but p.CP asks for 100nF between them"];
    assert_eq!(said("p.CP -- p.CN"), told);
    assert_eq!(said("net PUMP\np.CP -- PUMP\np.CN -- PUMP\nPUMP -- c: Cap(100nF) -- PUMP"), told);
    let bridged = ["p.CP and p.CN are joined by r, but p.CP asks for 100nF between them"];
    assert_eq!(said("p.CP -- r: Watt(0.1ohm) -- p.CN"), bridged);
    assert_eq!(said(""), [""; 0]);
}

#[test]
fn a_sensor_behind_a_filter() {
    let found = |part: &str, ohms: &str| with(&format!("net VT 3.3V\nV3 -- r: Watt({ohms}) -- VT\nx: {part}\nx.VCC -- VT\nx.GND -- GND"));
    assert_eq!(found("Thrifty", "330ohm"), [""; 0]);
    assert_eq!(found("Thrifty", "10k"), ["C006"]);
    assert_eq!(found("Frail", "330ohm"), ["C006"]);
    let told = check(&format!(
        "use checked\ndevice T {{ {BASE}\nnet VT 3.3V\nV3 -- r: Watt(330ohm) -- VT\nx: Frail\nx.VCC -- VT\nx.GND -- GND\n}}"
    ));
    let help = told.0.iter().find(|d| d.code == "C006").and_then(|d| d.help.clone()).unwrap();
    assert!(help.starts_with("a tenth of the voltage is lost at 1mA: say `draws`"), "{help}");
    let told =
        check(&format!("use checked\ndevice T {{ {BASE}\nnet VT 3.3V\nV3 -- r: Watt(1k) -- VT\nx: Frail\nx.VCC -- VT\nx.GND -- GND\n}}"));
    let help = told.0.iter().find(|d| d.code == "C006").and_then(|d| d.help.clone()).unwrap();
    assert!(help.starts_with("r with 1kΩ counts as a signal path: up to 100Ω"), "{help}");
}

#[test]
fn what_carries_a_supply() {
    let codes = |extra: &str| {
        let mut all = with(extra);
        all.retain(|c| c == "C006");
        all
    };
    let regulator = "net IN 5V\nnet OUT 3.3V\np: Pass\np.IN -- IN\np.GND -- GND\np.OUT -- OUT\nx: Thrifty\nx.VCC -- OUT\nx.GND -- GND";
    assert_eq!(codes(&format!("{regulator}\nVIN -- s: Watt(1ohm) -- IN")), [""; 0]);
    assert_eq!(codes(regulator), ["C006"]);
    // The diode that protects a regulator feeds it from its own output.
    assert_eq!(codes(&format!("{regulator}\nOUT -- d: Rectifier -- IN")), ["C006"]);
    // A Zener takes its voltage away; one that never breaks down lets nothing through.
    let zener = |low: &str| codes(&format!("net LOW {low}\nz: Zener\nz.K -- VIN\nz.A -- LOW\nx: Thrifty\nx.VCC -- LOW\nx.GND -- GND"));
    assert_eq!(zener("1.8V"), [""; 0]);
    assert_eq!(zener("4.5V"), ["C006"]);
}

#[test]
fn a_ground_pin_on_a_supply() {
    assert_eq!(with("x: Thrifty\nx.VCC -- V3\nx.GND -- V3"), ["C001"]);
    // On the lower of two cells it stands right; with its supply at the same height or below it does not.
    // What it gets is counted from there: it bears 5.5 V.
    let on_a_cell = |high: &str| {
        let mut codes = with(&format!("net LOW 3V\nnet HIGH {high}\nx: Thrifty\nx.VCC -- HIGH\nx.GND -- LOW"));
        codes.retain(|c| ["C001", "C003", "C004"].contains(&c.as_str()));
        codes
    };
    assert_eq!(on_a_cell("6V"), [""; 0]);
    assert_eq!(on_a_cell("8.8V"), ["C003"]);
    assert_eq!(on_a_cell("9.2V"), ["C004"]);
    assert!(with("net LOW 3V\nnet HIGH 6V\nx: Thrifty\nx.VCC -- LOW\nx.GND -- HIGH").contains(&"C001".to_string()));
}

/// The simulated cable is no part of the board.
#[test]
fn a_cable_to_an_empty_contact() {
    let more = "j2: Jack\nj2.N -- GND\nboard { place j2 edge right }\n";
    let cable = |wires: &str| with(&format!("{HELD}\n{more}{wires}\nharness {{ m: Mains; m.P -- j2.P; m.N -- j2.N }}"));
    assert_eq!(cable(""), ["C002"]);
    assert!(!cable("net V12 12V\nj2.P -- V12\nV12 -- r: Res(10k) -- GND").contains(&"C002".to_string()));
}

#[test]
fn a_pin_that_may_stay_open() {
    assert_eq!(with("x: Easy\nx.VCC -- V3\nx.GND -- GND"), [""; 0]);
    // The others are asked for as ever.
    assert_eq!(with("x: Easy\nx.GND -- GND"), ["C001"]);
}

/// A diode keeps nothing from the computer when it stands on the other way.
#[test]
fn a_battery_beside_a_socket() {
    let found = |wires: &str| {
        let base = BASE.replace("j: Jack\n", "").lines().filter(|l| !l.trim_start().starts_with("j.")).collect::<Vec<_>>().join("\n");
        let base = base.replace("place j edge left", "place s edge top");
        let parts = "s: Socket\ns.GND -- GND\nnet VB 5V\nboost: Charger\nboost.IN -- VX\nboost.GND -- GND\nboost.BAT -- VB\nnet VX 5V\nj: Jack\nj.P -- VX\nj.N -- GND\nboard { place j edge left }";
        let source = format!("use checked\ndevice T {{ {base}\n{parts}\n{wires}\n}}").replace("4.242V", "6V");
        check(&source).0.into_iter().filter(|d| d.code == "C016").map(|d| d.message).collect::<Vec<_>>()
    };
    let told = found("s.VBUS -- VIN\nVB -- d: Rectifier -- VIN");
    assert_eq!(told, ["boost feeds VIN through d, and with it the computer at s"]);
    // It lies on the net itself, and the socket comes through the diode: then it is the converter that gets fed.
    assert_eq!(found("s.VBUS -- VIN\nVIN -- e: Rectifier -- V3"), ["s feeds V3 through e, and with it reg"]);
    // One for each of them.
    assert_eq!(found("net VU 5V\ns.VBUS -- VU\nVU -- e: Rectifier -- VIN\nVB -- d: Rectifier -- VIN"), [""; 0]);
}

/// A supply between two voltages is wrong if it is so at one of them.
#[test]
fn a_supply_that_varies() {
    let found = |volts: &str, extra: &str| {
        let base = BASE.replace("net VIN 5V", &format!("net VIN {volts}"));
        let all = check(&format!("use checked\ndevice T {{ {base}\n{extra}\n}}")).0;
        all.into_iter().filter(|d| d.severity > nihilo_ir::Severity::Note).map(|d| (d.code, d.message)).collect::<Vec<_>>()
    };
    let clean = found("5V", "");
    assert_eq!(found("4.5V..5.5V", ""), clean);
    // Reg33 needs a third of a volt above its output, which it does not have at the lower end.
    let low = found("3.2V..5V", "");
    assert_eq!(low.len(), clean.len() + 1, "{low:?}");
    assert!(low.iter().any(|(code, text)| code == "C024" && text.ends_with("(with VIN at the lower end)")), "{low:?}");
    // 10 V across 400 ohm are 250 mW, 5 V are 62.5 mW, and 100 mW are allowed.
    let watt = "VIN -- hot: Watt(400ohm) -- GND";
    let quiet = found("5V", watt);
    assert!(quiet.iter().all(|(code, _)| code != "C022"), "{quiet:?}");
    let high = found("5V..10V", watt);
    assert!(
        high.iter().any(|(code, text)| code == "C022" && text.contains("250mW") && text.ends_with("(with VIN at the upper end)")),
        "{high:?}"
    );
    // Wrong at both ends it is told once, with the numbers of the worse one.
    let both = found("5V..5.5V", "VIN -- hot: Watt(150ohm) -- GND");
    let told: Vec<_> = both.iter().filter(|(code, _)| code == "C022").collect();
    assert!(told.len() == 1 && told[0].1.contains("201.7mW") && !told[0].1.contains("end)"), "{both:?}");
}

/// The wires of a CAN bus are joined by 120 ohm at both ends, and nowhere else.
#[test]
fn the_ends_of_a_can_bus() {
    let found = |more: &str| {
        let nodes =
            "a: CanChip\nb: CanChip\na.VCC -- V3\nb.VCC -- V3\na.GND -- GND\nb.GND -- GND\na.H -- CH\nb.H -- CH\na.L -- CL\nb.L -- CL";
        let all = check(&format!("use checked\ndevice T {{ {BASE}\nnet CH\nnet CL\n{nodes}\n{more}\n}}"));
        all.0.into_iter().filter(|d| d.code == "C071").map(|d| (d.severity, d.message)).collect::<Vec<_>>()
    };
    let end = |n: usize| format!("CH -- r{n}: Sense(120ohm) -- CL\n");
    let open = "nothing ends the CAN bus between a, b: no 120 ohm from one wire to the other";
    assert_eq!(found(""), [(nihilo_ir::Severity::Warning, open.to_string())]);
    // Where it leaves the board, the ends may be elsewhere.
    assert_eq!(found("p: Plug\np.P -- CH\np.N -- CL"), [(nihilo_ir::Severity::Note, open.to_string())]);
    assert_eq!(found(&(end(1) + &end(2))), []);
    assert_eq!(found(&end(1)), []);
    // Split in two, with a capacitor in the middle.
    let split = "net M\nCH -- s1: Sense(60ohm) -- M\nM -- s2: Sense(60ohm) -- CL\nM -- c: Bulk(4.7uF) -- GND\n";
    assert_eq!(found(&(end(1) + split)), []);
    let three = found(&(end(1) + &end(2) + split));
    let text = "r1, r2, s1 with s2 make 40Ω between the wires of the CAN bus of a, and its drivers are made for 45Ω and more";
    assert_eq!(three, [(nihilo_ir::Severity::Warning, text.to_string())]);
}

/// A Schottky diode lets a hundred times as much through when it is hot.
#[test]
fn a_warm_diode_against_a_resistor() {
    let found = |ohms: &str, more: &str| {
        let base = BASE.replace("0C..50C", "0C..37.5C");
        let parts = format!("net S\nV3 -- r: Sense({ohms}) -- S\nd: Leaks\nd.K -- S\n{more}");
        let all = check(&format!("use checked\ndevice T {{ {base}\n{parts}\n}}"));
        all.0.into_iter().filter(|d| d.code == "C072").map(|d| d.message).collect::<Vec<_>>()
    };
    // 0.2 uA at 25 °C and 20 uA at 100 °C: ten times as much for 37.5 K, and it is reckoned with 25 K more than outside.
    let text = "at 62 °C some 2uA leak through d: that is 600mV at the 300kΩ of r, and S no longer gets as high as it should";
    assert_eq!(found("300kohm", "d.A -- GND"), [text]);
    assert_eq!(found("100kohm", "d.A -- GND"), [""; 0]);
    // What lies above the signal cannot pull it down.
    assert_eq!(found("300kohm", "d.A -- V3"), [""; 0]);
}

/// One word for a net, with the way to where its voltage comes from.
#[test]
fn a_supply_without_a_voltage_is_named_once() {
    let parts = "net FAR\nnet NEAR\nd: Freewheel\nd.A -- VIN\nd.K -- NEAR\nNEAR -- r: Sense(1ohm) -- FAR\nx: Sips\nx.VCC -- FAR\nx.GND -- GND\ny: Sips\ny.VCC -- FAR\ny.GND -- GND";
    let all = check(&format!("use checked\ndevice T {{ {BASE}\n{parts}\n}}"));
    let found: Vec<_> = all.0.into_iter().filter(|d| d.code == "C005").map(|d| (d.message, d.help.unwrap())).collect();
    let help = "declare it, for example `net FAR 5V`; it comes from VIN through d, r";
    assert_eq!(found, [("x.VCC, y.VCC are powered by FAR, whose voltage is unknown".to_string(), help.to_string())]);
}

/// Firmware switches a small sensor off by the pin that feeds it.
#[test]
fn a_pin_feeds_a_small_part() {
    let device = |more: &str| {
        let text = format!("use checked\ndevice T {{ {BASE}\nmcu: Talker\nmcu.VDD -- V3\nmcu.VSS -- GND\n{more}\n}}");
        check(&text).0.into_iter().filter(|d| d.code != "C050").map(|d| (d.code, d.help.unwrap_or_default())).collect::<Vec<_>>()
    };
    let feeds = |part: &str, volts: &str| device(&format!("net SW {volts}\nx: {part}\nx.VCC -- SW\nx.GND -- GND\nmcu.out(on) -- SW"));
    assert_eq!(feeds("Sips", "3.3V"), []);
    // A resistor keeps the charge of its capacitor within the limit of the pin.
    let through = |value: &str| device(&format!("net SW 3.3V\nx: Sips\nx.VCC -- SW\nx.GND -- GND\nmcu.out(on) -- r: Sense({value}) -- SW"));
    assert_eq!(through("150ohm"), []);
    assert_eq!(through("1kohm").iter().map(|(code, _)| code.as_str()).collect::<Vec<_>>(), ["C006"]);
    let too_much = "what hangs there takes 30mA, and mcu.P4 gives 8.25mA before it breaks or loses a tenth of its voltage";
    assert_eq!(feeds("Gulps", "3.3V"), [("C006".to_string(), too_much.to_string())]);
    assert_eq!(feeds("Sips", "3V"), [("C006".to_string(), "mcu.P4 gives 3.3V".to_string())]);
    // Beside another source it is a short.
    assert!(device("x: Sips\nx.VCC -- V3\nx.GND -- GND\nmcu.out(on) -- V3").iter().any(|(code, _)| code == "C008"));
}

/// A converter compares with its supply: what moves along with that has always the same number.
#[test]
fn a_converter_does_not_see_its_own_supply_fall() {
    let found = |volts: &str, more: &str| {
        let base = BASE.replace("net VIN 5V", &format!("net VIN {volts}"));
        let slide = "part Slide { class switch; pin 1 A passive; pin 2 B passive\nmodel { switch s A B closed 1 }\n\
                     footprint \"K\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 3mm 0mm } }";
        let all = check(&format!("use checked\n{slide}\ndevice T {{ {base}\nmcu: Talker\nmcu.VDD -- V3\nmcu.VSS -- GND\n{more}\n}}"));
        all.0.into_iter().filter(|d| d.code == "C069").map(|d| (d.severity, d.message)).collect::<Vec<_>>()
    };
    let divider = |top: &str| format!("{top} -- up: Res(10k) -- mcu.adc(level) -- down: Res(10k) -- GND");
    assert_eq!(
        found("3.7V", &divider("V3")),
        [(nihilo_ir::Severity::Warning, "mcu.P5 always reads the same number, whatever V3 has: it is measured against itself".to_string())]
    );
    let sinks = "mcu.P5 no longer sees VIN fall below some 3.3V: reg makes V3 of it, which it is compared with and which falls along";
    assert_eq!(found("3.7V", &divider("VIN")), [(nihilo_ir::Severity::Note, sinks.to_string())]);
    // Behind the contact that switches the device on it is the same supply.
    let switched = |supply: &str| format!("slide: Slide\n{supply} -- slide.A\n{}", divider("slide.B"));
    assert_eq!(found("3.7V", &switched("VIN")), [(nihilo_ir::Severity::Note, sinks.to_string())]);
    // Far above, and what somebody turns or warms.
    assert_eq!(found("12V", &divider("VIN")), []);
    assert_eq!(found("12V", &switched("VIN")), []);
    assert_eq!(found("3.7V", "V3 -- up: Res(10k) -- mcu.adc(level) -- lamp: Glow -- GND\nmcu.adc(level) -- down: Res(10k) -- GND"), []);
}

/// A pack with a plug of 2.0 mm goes into no socket of 2.5 mm.
#[test]
fn a_plug_goes_into_its_socket() {
    let found = |more: &str| {
        let all =
            check(&format!("use checked\ndevice T {{ {BASE}\nnet VB 4.2V\ncell: Leads\ncell.PLUS -- VB\ncell.MINUS -- GND\n{more}\n}}"));
        all.0.into_iter().filter(|d| d.code == "C068").map(|d| d.message).collect::<Vec<_>>()
    };
    let wide = "w: Wide\nw.P1 -- VB\nw.P2 -- GND\n";
    assert_eq!(found(wide), ["cell has the plug PHR-2, and w takes XHP-2"]);
    assert_eq!(found(&format!("{wide}n: Narrow\nn.P1 -- VB\nn.P2 -- GND")), [""; 0]);
    // Another socket, for something else.
    assert_eq!(found("w: Wide\nw.P1 -- VIN\nw.P2 -- GND"), [""; 0]);
}

/// The same nets at both, and at other contacts: what is plugged in gets its supply the wrong way round.
#[test]
fn a_plug_meets_its_socket_contact_by_contact() {
    let found = |more: &str| {
        let all = check(&format!("use checked\ndevice T {{ {BASE}\nnet VB 4.2V\n{more}\n}}"));
        all.0.into_iter().filter(|d| d.code == "C082").map(|d| (d.severity, d.message)).collect::<Vec<_>>()
    };
    let error = |text: &str| vec![(nihilo_ir::Severity::Error, text.to_string())];
    let fitted = "cell: Fitted\ncell.PLUS -- VB\ncell.MINUS -- GND\n";
    let (right, wrong) = ("s: Narrow\ns.P1 -- GND\ns.P2 -- VB\n", "s: Narrow\ns.P1 -- VB\ns.P2 -- GND\n");
    assert_eq!(found(&format!("{fitted}{right}")), []);
    let text =
        "s and the plug PHR-2 of cell differ: contact 1 of the socket is VB, of the plug MINUS (GND); contact 2 GND, of the plug PLUS (VB)";
    assert_eq!(found(&format!("{fitted}{wrong}")), error(text));
    // Once for each socket, however many hang on it; and each socket for itself.
    let second = "other: Fitted\nother.PLUS -- VB\nother.MINUS -- GND\n";
    assert_eq!(found(&format!("{fitted}{second}{wrong}")), error(text));
    assert_eq!(found(&format!("{fitted}{wrong}t: Narrow\nt.P1 -- GND\nt.P2 -- VB\n")), error(text));
    // Through a cable of the bench.
    let cable = "net FAR\ncell: Fitted\ncell.PLUS -- FAR\ncell.MINUS -- GND\nharness { c: Cable2\n c.PLUS_A -- VB\n c.PLUS_B -- FAR }\n";
    assert_eq!(found(&format!("{cable}{right}")), []);
    assert_eq!(found(&format!("{cable}{wrong}")), error(&text.replace("PLUS (VB)", "PLUS (FAR)")));
    let two =
        "net AWAY\nharness { d: Cable2\n d.PLUS_A -- VB\n d.PLUS_B -- AWAY }\nother: Fitted\nother.PLUS -- AWAY\nother.MINUS -- GND\n";
    assert_eq!(found(&format!("{cable}{two}{wrong}")).len(), 1);
    // An open switch joins nothing: the other supply is no way to this socket.
    let pinched = format!("net VC 4.2V\nharness {{ p: Pinch\n p.A -- VB\n p.B -- VC }}\n{fitted}s: Narrow\ns.P1 -- VC\ns.P2 -- GND");
    assert_eq!(found(&pinched), []);
    // Nobody knows how that one comes.
    let either = "cell: EitherWay\ncell.PLUS -- VB\ncell.MINUS -- GND\n";
    for socket in [right, wrong] {
        let note = "nobody can say how the plug PHR-2 of cell is wired: shops fit it either way";
        assert_eq!(found(&format!("{either}{socket}")), [(nihilo_ir::Severity::Note, note.to_string())]);
    }
    // A package that says nothing is not judged.
    assert_eq!(found(&format!("cell: Leads\ncell.PLUS -- VB\ncell.MINUS -- GND\n{wrong}")), []);
}

/// A charger for 0.5 A in a device that takes 2 A: the cell beside it gives the rest.
#[test]
fn a_charger_carries_no_more_than_it_has() {
    let base = BASE.replace("supply-current 100mA", "supply-current 3A");
    let found = |more: &str| {
        let charger = "net VB 4.2V amps 2A\nc: Charger\nc.IN -- VIN\nc.GND -- GND\nc.BAT -- VB\nVB -- r: Watt(1k) -- GND";
        let all = check(&format!("use checked\ndevice T {{ {base}\n{charger}\n{more}\n}}")).0;
        all.into_iter().filter(|d| d.code == "C024" && d.message.starts_with("c ")).map(|d| d.message).collect::<Vec<_>>()
    };
    assert_eq!(found(""), ["c limits at 500mA, what is behind it may draw 2A"]);
    assert_eq!(found("h: Holder\nh.PLUS -- VB\nh.MINUS -- GND"), [""; 0]);
    // Behind the transistor that guards it against the wrong polarity as well.
    let guarded = "net CELL 4.2V\nh: Guarded\nh.P -- CELL\nh.N -- GND\nq1: High\nq1.D -- CELL\nq1.S -- VB\nq1.G -- GND";
    assert_eq!(found(guarded), [""; 0]);
}

/// The two transistors of a half bridge are never on at once.
#[test]
fn a_shunt_under_a_half_bridge() {
    let found = |phase: &str, rest: &str| {
        let bridge = format!(
            "{phase}\nhi: Low\nlo: Low\nhi.D -- VIN\nhi.S -- PH\nlo.D -- PH\nlo.S -- r: Watt(1ohm) -- GND\nhi.G -- g.Y\nlo.G -- g.Y\n{rest}"
        );
        let all = severity(&format!("use checked\ndevice T {{ {BASE}\n{bridge}\n}}"));
        all.into_iter().filter(|c| c.starts_with("C022")).collect::<Vec<_>>()
    };
    assert_eq!(found("net PH", ""), [""; 0]);
    let said = check(&format!(
        "use checked\ndevice T {{ {BASE}\nnet SH amps 1A\nlo: Low\nVIN -- w: Watt(10k) -- lo.D\nlo.G -- g.Y\nlo.S -- SH -- r: Watt(1ohm) -- GND\n}}"
    ));
    assert!(said.0.iter().any(|d| d.code == "C022" && d.message.contains("with the 1A of its net")), "{said:?}");
    // What only measures the voltage of such a net does not carry its current.
    assert_eq!(found("net PH amps 11A\nPH -- far: Watt(100k) -- MID\nnet MID\nMID -- near: Watt(10k) -- GND", ""), [""; 0]);
}

/// Behind them lies a capacitor alone: they carry the current of its net for moments, one resistor or two side by side. A third
/// that leads on from there makes it lasting.
#[test]
fn resistors_side_by_side_that_only_charge() {
    let found = |more: &str| {
        let text = format!(
            "use checked\ndevice T {{ {BASE}\nnet UP amps 500mA\nnet CHS\nUP -- r1: Watt(4.7ohm) -- CHS\nCHS -- c: Cap(100nF) -- GND\n{more}\n}}"
        );
        check(&text)
            .0
            .into_iter()
            .filter(|d| d.code == "C022" && (d.message.contains("of its net") || d.message.contains("of the")))
            .count()
    };
    assert_eq!(found(""), 0);
    assert_eq!(found("UP -- r2: Watt(4.7ohm) -- CHS"), 0);
    assert_eq!(found("UP -- r2: Watt(4.7ohm) -- CHS\nCHS -- r3: Watt(4.7ohm) -- GND"), 2);
}

/// Two equal resistors side by side carry half of what their net says each: 1 A through 100 mohm are 100 mW, a quarter of that in each of two.
#[test]
fn resistors_side_by_side_share_the_current() {
    let found = |second: &str| {
        let more =
            format!("net SH amps 1.4A\nlo: Low\nVIN -- w: Watt(10k) -- lo.D\nlo.G -- g.Y\nlo.S -- SH -- r: Watt(100mohm) -- GND\n{second}");
        let all = check(&format!("use checked\ndevice T {{ {BASE}\n{more}\n}}"));
        all.0.into_iter().filter(|d| d.code == "C022").map(|d| d.message).collect::<Vec<_>>()
    };
    assert_eq!(found(""), ["r dissipates 196mW with the 1.4A of its net, its rating is 100mW"]);
    assert_eq!(found("SH -- r2: Watt(100mohm) -- GND"), [""; 0]);
    // The smaller one of two that differ takes the most: 7/8 of 1.4 A.
    assert_eq!(found("SH -- r2: Watt(700mohm) -- GND"), ["r dissipates 150.1mW with 1.225A of the 1.4A of its net, its rating is 100mW"]);
}

/// A plug can be out: what holds a level in the harness holds nothing then.
#[test]
fn a_level_that_only_the_harness_holds() {
    let found = |outside: &str| {
        let wires = "net DATA\nnet V12 12V\nh: Jack\nh.P -- V12\nh.N -- GND\nV12 -- up: Watt(10k) -- DATA\nnet BENCH\nBENCH -- through: Watt(100ohm) -- DATA\ns: Handler\ns.DATA -- DATA\ns.GND -- GND";
        let all = check(&format!("use checked\ndevice T {{ {BASE}\n{wires}\nharness {{ {outside} }}\n}}"));
        all.0.into_iter().filter(|d| ["C003", "C010"].contains(&d.code.as_str())).map(|d| d.message).collect::<Vec<_>>()
    };
    let alone = found("");
    assert_eq!(alone, ["up puts 12V on s.DATA, which is made for 0V..5V"]);
    // It holds the wire at 3.4 V as long as it is there.
    let held = found("pc: Host\npc.TX -- BENCH\npc.GND -- GND");
    assert_eq!(held, ["up puts 12V on s.DATA, which is made for 0V..5V, when what holds it lower is unplugged"]);
}

/// With its gate at 3.3 V the source of an N channel gets no higher than 1.9 V, whatever its drain has.
#[test]
fn a_transistor_that_follows_its_gate() {
    let found = |gate: &str| {
        let lamp =
            format!("net V12 12V\nh: Jack\nh.P -- V12\nh.N -- GND\nq: Low\nq.D -- V12\nq.G -- {gate}\nq.S -- r: Watt(330ohm) -- GND");
        let all = check(&format!("use checked\ndevice T {{ {BASE}\n{lamp}\n}}"));
        all.0.into_iter().filter(|d| d.code == "C022").map(|d| d.message).collect::<Vec<_>>()
    };
    assert_eq!(found("V3"), [""; 0]);
    assert_eq!(found("g.Y"), [""; 0]);
    // 12 V across it, 436 mW: this gate is lifted well above the drain.
    let high = found("V24\nnet V24 24V\nk: Jack\nk.P -- V24\nk.N -- GND");
    assert!(high.len() == 1 && high[0].contains("436.4mW"), "{high:?}");
}

/// Two ranges for one supply in front of its fuse and behind it: a tenth of a volt between their lower ends is what the fuse and its wires may
/// lose, not what drives a current through it.
#[test]
fn a_fuse_between_two_ranges() {
    let found = |before: &str, behind: &str| {
        let base = BASE.replace("net VIN 5V", &format!("net VIN {before}"));
        let all = check(&format!("use checked\ndevice T {{ {base}\nnet VF {behind}\nVIN -- f: Fuse -- VF\n}}"));
        all.0.into_iter().filter(|d| d.code == "C022").map(|d| d.message).collect::<Vec<_>>()
    };
    assert_eq!(found("4.6V..5.5V", "4.5V..5.5V"), [""; 0]);
    assert_eq!(found("5V", "4.9V"), [""; 0]);
    // Two supplies that have nothing to do with each other.
    assert_eq!(found("5V", "3.3V").len(), 1);
    assert_eq!(found("4.6V..5.5V", "3V..3.6V").len(), 1);
}

/// An electronic fuse passes on what it gets, and not all that it could bear.
#[test]
fn a_clamp_behind_an_electronic_fuse() {
    let found = |volts: &str| {
        let wires = format!(
            "net VB {volts}\nnet VS {volts}\nj2: Jack\nj2.P -- VB\nj2.N -- GND\ne: Passer\ne.IN -- VB\ne.GND -- GND\ne.OUT -- VS\nVS -- c: Clamp14 -- GND"
        );
        let all = check(&format!("use checked\ndevice T {{ {BASE}\n{wires}\n}}"));
        all.0.into_iter().filter(|d| d.code == "C020").map(|d| d.message).collect::<Vec<_>>()
    };
    assert_eq!(found("8.3V..12.6V"), [""; 0]);
    assert_eq!(found("8.3V..15V").len(), 1);
}

/// It lets a charger's supply through to a cell. The cell gives what it does not, and nothing flows back.
#[test]
fn an_electronic_fuse_in_front_of_a_cell() {
    let found = |cell: &str| {
        let wires = format!(
            "net VB 4.2V\ne: Limited\ne.IN -- VIN\ne.GND -- GND\ne.OUT -- VB\ne.SET -- s: Watt(100k) -- GND\nx: Greedy\nx.VDD -- VB\nx.VSS -- GND\n{cell}"
        );
        let all = check(&format!("use checked\ndevice T {{ {BASE}\n{wires}\n}}"));
        let told = |d: &nihilo_ir::Diag| ["C016", "C024"].contains(&d.code.as_str()) && d.subject.iter().any(|s| s == "e");
        all.0.into_iter().filter(told).map(|d| d.code).collect::<Vec<_>>()
    };
    assert_eq!(found(""), ["C024"]);
    assert_eq!(found("c: Holder\nc.PLUS -- VB\nc.MINUS -- GND"), [""; 0]);
}

/// A sum of largest currents names what it consists of: who reads it has to know which of them never come together.
#[test]
fn a_sum_of_currents_names_its_parts() {
    let small = "net VR 3.3V\nf: Ref33\nf.IN -- VIN\nf.GND -- GND\nf.OUT -- VR";
    let load = "VR -- a: Watt(330ohm) -- GND\nVR -- b: Watt(660ohm) -- GND\nx: Greedy\nx.VDD -- VR\nx.VSS -- GND";
    let all = check(&format!("use checked\ndevice T {{ {BASE}\n{small}\n{load}\n}}"));
    let told = all.0.iter().find(|d| d.message.starts_with("f limits at 45mA")).unwrap_or_else(|| panic!("{all:?}"));
    let help = told.help.as_deref().unwrap_or_default();
    assert_eq!(help, "counted with the most that each takes: x 36mA, a 10mA, b 5mA");
}

/// 8 kV at a contact, and a chip behind it that bears 2 kV as a person carries it: 1.3 A.
#[test]
fn a_spark_into_a_chip() {
    let found = |way: &str| {
        let wires =
            "net X\nnet Y\nj2: Jack\nj2.N -- GND\nj2.P -- X\nh: Gate\nh.VCC -- V3\nh.GND -- GND\nh.EN -- V3\nboard { place j2 edge right }";
        let all = check(&format!("use checked\ndevice T {{ {BASE}\n{wires}\n{way}\n}}"));
        all.0.into_iter().filter(|d| d.code == "C078").map(|d| d.message).collect::<Vec<_>>()
    };
    let told = ["a spark at j2.P goes into a chip, here h.A, and nothing takes it"];
    assert_eq!(found("X -- h.A"), told);
    assert_eq!(found("X -- r: Watt(1k) -- Y -- h.A"), told);
    // 8 kV across 10.33 kohm are 0.77 A.
    assert_eq!(found("X -- r: Watt(10k) -- Y -- h.A"), [""; 0]);
    assert_eq!(found("X -- h.A\nX -- c: Clamp14 -- GND"), [""; 0]);
    // What hangs behind the resistor protects the chip and not the contact, and the chip is what is asked for.
    assert_eq!(found("X -- r: Watt(1k) -- Y -- h.A\nY -- c: Clamp14 -- GND"), [""; 0]);
    assert_eq!(found("X -- r: Watt(1k) -- Y -- h.A\nY -- c: Cap(100nF) -- GND"), [""; 0]);
    assert_eq!(found("X -- r: Watt(1k) -- Y -- h.A\nY -- c: Small(1nF) -- GND"), told);
}

/// The wires of a harness are ideal. A judge found with a cable of 0.5 uH that the output of a breaker went to -2 V where -0.3 V are allowed.
#[test]
fn a_breaker_in_front_of_a_cable() {
    let found = |way: &str| {
        let parts = "net X\nnet Y\no: Opener\no.IN -- VIN\no.GND -- GND\no.EN -- V3\no.OUT -- X\nj2: Jack\nj2.N -- GND\nboard { place j2 edge right }";
        let all = check(&format!("use checked\ndevice T {{ {BASE}\n{parts}\n{way}\n}}"));
        all.0.into_iter().filter(|d| d.code == "C080").map(|d| (d.message, d.help.unwrap_or_default())).collect::<Vec<_>>()
    };
    let near = found("j2.P -- X");
    assert!(near.len() == 1 && near[0].0.starts_with("o cuts the current of a cable at j2.P,"), "{near:?}");
    assert!(near[0].0.contains("pulls o.OUT below ground, and its maker allows -300mV"), "{near:?}");
    assert!(near[0].1.contains("`wires.P -- X`") && near[0].1.contains("`expect volts X -300mV..`"), "{near:?}");
    // Behind a transistor or a fuse the cable is the same, and what counts is still the output.
    let behind = found("q: High\nq.S -- X\nq.D -- Y\nq.G -- GND\nj2.P -- Y");
    assert!(behind.len() == 1 && behind[0].1.contains("`wires.P -- Y`") && behind[0].1.contains("`expect volts X -300mV..`"), "{behind:?}");
    assert_eq!(found("X -- f: Fuse -- Y\nj2.P -- Y").len(), 1);
    // A load on ideal wires shows nothing; a cable does.
    assert_eq!(found("j2.P -- X\nharness { w: Wires; w.P -- X }"), []);
    // Some chips are made for it.
    assert_eq!(found("j2.P -- X\nt: Tough\nt.IN -- VIN\nt.GND -- GND\nt.EN -- V3\nt.OUT -- Y\nj3: Jack\nj3.P -- Y\nj3.N -- GND").len(), 1);
    // What leaves no board, or comes from outside.
    assert_eq!(found("X -- r: Watt(1k) -- Y\nj2.P -- Y"), []);
    assert_eq!(found("j2.P -- X\nharness { s: Mains; s.P -- X; s.N -- GND }"), []);
}

/// A net may carry 10 A and a resistor of 100 kohm on it still sees no more than its supply drives
/// through it. One in series with a capacitor carries that current for moments only.
#[test]
fn a_resistor_on_a_net_for_many_amperes() {
    let found = |more: &str| {
        let all = severity(&format!("use checked\ndevice T {{ {BASE}\nnet VBUS 5V amps 10A\nnet X\nnet OUT\n{more}\n}}"));
        all.into_iter().filter(|c| c.starts_with("C022")).collect::<Vec<_>>()
    };
    assert_eq!(found("VBUS -- a: Watt(100k) -- X -- b: Watt(6.8k) -- GND"), [""; 0]);
    assert_eq!(found("VBUS -- a: Watt(10ohm) -- X -- c: Cap(100nF) -- GND"), [""; 0]);
    // The filter in front of an amplifier that measures: nothing to speak of flows into it.
    assert_eq!(found("VBUS -- a: Watt(10ohm) -- X -- c: Cap(100nF) -- GND\nl: Limiter\nX -- l.SET"), [""; 0]);
    assert_eq!(found("VBUS -- a: Watt(100mohm) -- OUT"), ["C022?"]);
    // What feeds a small regulator beside the large load: 10 A through 4.7 ohm are more than there is.
    assert_eq!(found("VBUS -- a: Watt(4.7ohm) -- X -- d: Rectifier -- OUT"), [""; 0]);
}

/// 3.3 V into the input of a gate driver on 12 V: one maker calls that enough, the other asks for 9 V.
/// No shifter for 5 V may be put between them; the message says what to do instead.
#[test]
fn three_volts_into_a_driver_on_twelve() {
    let found = |ty: &str, more: &str| {
        let d = design(&format!(
            "use checked\ndevice T {{ {BASE}\nnet V12 12V\nh: Jack\nh.P -- V12\nh.N -- GND\nc: {ty}\nc.VCC -- V12\nc.GND -- GND\ng.Y -- c.IN\n{more}\n}}"
        ));
        assert!(d.parts.iter().all(|p| p.inferred.as_deref() != Some("I004")));
        nihilo_check::check(&d).0.into_iter().filter(|x| ["C004", "C009", "C010"].contains(&x.code.as_str())).collect::<Vec<_>>()
    };
    assert!(found("Compatible", "").is_empty());
    // 33 mA out of 40 ohm.
    assert_eq!(found("Compatible", "c.IN -- r: Watt(100ohm) -- GND")[0].code, "C009");
    let told = found("Demanding", "");
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].message.contains("needs 9V") && told[0].help.as_deref().is_some_and(|h| h.contains("a driver that reads 3.3V")),
        "{told:?}"
    );
}

#[test]
fn a_part_without_a_mark() {
    let found = |part: &str| {
        let all = severity(&format!("use checked\ndevice T {{ {BASE}\n{part}\n}}"));
        all.into_iter().filter(|c| c.starts_with("C045")).collect::<Vec<_>>()
    };
    assert_eq!(found("u: Unmarked\nu.A -- VIN\nu.B -- GND"), ["C045?"]);
    // Turned it lies beside its pads.
    assert_eq!(found("u: Lopsided\nu.A -- VIN\nu.B -- GND"), [""; 0]);
    // It is the same turned round, or there is a dot.
    assert_eq!(found("u: Unmarked\nu.A -- GND\nu.B -- GND\nu.C -- GND\nu.D -- GND"), [""; 0]);
    assert_eq!(found("r: Watt(1k)\nr.A -- VIN\nr.B -- GND\nc: Compatible\nc.VCC -- VIN\nc.GND -- GND\nc.IN -- GND"), [""; 0]);
}

/// 5 V through 10 kohm onto an input that bears 3.6 V, with a lower half of two resistors in a row.
#[test]
fn a_divider_of_three() {
    let found = |low: &str| {
        with(&format!("net MID\nnet LOW\nVIN -- a: Watt(10k) -- MID\nh: Gate\nh.VCC -- V3\nh.GND -- GND\nh.EN -- V3\nh.A -- MID\n{low}"))
    };
    assert_eq!(found("MID -- b: Watt(10k) -- LOW -- c: Watt(5.6k) -- GND"), [""; 0]);
    // Behind this one there is nothing, or another way to the 5 V.
    assert_eq!(found("MID -- b: Watt(10k) -- LOW\nLOW -- c: Cap(100nF) -- GND"), ["C010"]);
    assert_eq!(found("MID -- b: Watt(10k) -- LOW -- c: Watt(5.6k) -- VIN"), ["C010"]);
}

/// Four cells are 14.8 V by name and 16.8 V when they are full, too much for a clamp that is quiet up to 14 V.
#[test]
fn a_clamp_below_a_full_battery() {
    let found = |net: &str, pack: &str| {
        let all = severity(&format!(
            "use checked\ndevice T {{ {BASE}\nnet {net}\nj2: Jack\nj2.P -- VBAT\nj2.N -- GND\nboard {{ place j2 edge right }}\n\
             VBAT -- c: Clamp14 -- GND\nharness {{ {pack} }}\n}}"
        ));
        all.into_iter().filter(|c| c.starts_with("C020")).collect::<Vec<_>>()
    };
    let pack = |cells: usize| format!("p: Pack({cells})\np.P -- j2.P\np.N -- j2.N");
    assert_eq!(found("VBAT 13V", &pack(4)), ["C020"]);
    assert_eq!(found("VBAT 11.1V", &pack(3)), [""; 0]);
    assert_eq!(found("VBAT 12V", ""), [""; 0]);
    assert_eq!(found("VBAT 14.8V", ""), ["C020"]);
}

/// The class says that it is a battery, whatever its package calls the contact.
#[test]
fn a_cell_with_silent_contacts() {
    let cell = |part: &str, more: &str| {
        let d = check(&format!("use checked\ndevice T {{ {BASE}\nnet VB 3.7V\nc: {part}\nc.PLUS -- VB\nc.MINUS -- GND\n{more}\n}}"));
        d.0.into_iter().filter(|d| ["C016", "C063"].contains(&d.code.as_str())).map(|d| d.message).collect::<Vec<_>>()
    };
    let strong = "q: Strong\nq.D -- VB\nq.S -- GND";
    assert_eq!(cell("Holder", strong), ["nothing melts between c and q: a short behind it gets all that the supply has"]);
    assert_eq!(cell("Holder3A", strong), [""; 0]);
    assert_eq!(cell("Holder", "d: Holder\nd.PLUS -- VB\nd.MINUS -- GND"), ["c and d both feed VB"]);
    // A holder and the cell in it, and one cell too many.
    assert_eq!(cell("Holder", "d: Guarded\nd.P -- VB\nd.N -- GND"), [""; 0]);
    let two = "d: Guarded\nd.P -- VB\nd.N -- GND\ne: Guarded\ne.P -- VB\ne.N -- GND";
    assert_eq!(cell("Holder", two), ["d and e both feed VB"]);
    // A charger starts at nothing: it follows the cell.
    let charged = cell("Holder", "u: Charger\nu.IN -- VIN\nu.GND -- GND\nu.BAT -- VB");
    assert!(charged.iter().all(|m| !m.contains("both feed")), "{charged:?}");
}

#[test]
fn a_diode_across_the_supply() {
    let d = check(&format!("use checked\ndevice T {{ {BASE}\nVIN -- d: Rectifier -- GND\n}}"));
    let told: Vec<_> = d.0.iter().map(|d| (d.code.as_str(), d.help.clone().unwrap_or_default())).collect();
    assert_eq!(told, [("C020", "turn it around: its anode is on VIN, its cathode on GND".to_string())]);
}

/// The cell of a toy car on 3 mm of foam: below it there is room for what is low.
#[test]
fn what_lies_over_the_board_has_room() {
    let all = |board: &str, more: &str| {
        let text = format!("use checked\nuse chip/tiny\ndevice T {{ {BASE}\nboard {{ {board} }}\n{more} }}");
        check(&text).0.into_iter().filter(|d| ["C035", "C077", "M001", "C034", "C032"].contains(&d.code.as_str())).collect::<Vec<_>>()
    };
    let said = |board: &str, more: &str| all(board, more).into_iter().map(|d| d.message).collect::<Vec<_>>();
    // `reg` is 1 mm high, and 0.3 mm of air belong between.
    let cell = |above: &str, side: &str| format!("place reg at 20mm 20mm; body \"cell\" 20mm x 18mm x 18mm at 20mm 20mm {side} {above}");
    assert_eq!(said(&cell("1.3mm", "above"), ""), [""; 0]);
    let found = all(&cell("1.2mm", "above"), "");
    assert_eq!((found.len(), &found[0].message[..]), (1, "reg needs room where something lies over the board"));
    assert!(found[0].help.as_ref().unwrap().contains("cell lies at 20, 20 mm from 1.2 to 19.2 mm above the board"), "{found:?}");
    assert_eq!(said(&cell("1.2mm", "below"), ""), [""; 0]);
    // Screws have heads.
    let near = |above: &str| format!("hole \"M3\" at 20mm 20mm; body \"cell\" 20mm x 18mm x 18mm at 20mm 20mm above {above}");
    assert_eq!(said(&near("3mm"), ""), [""; 0]);
    assert_eq!(
        said(&near("2mm"), ""),
        ["cell lies 2 mm from the board, and the head of an M3 screw in the hole at 20, 20 mm is 3 mm high"]
    );
    // Two of them, side by side and one above the other.
    let two = |x: f64, above: f64| {
        format!("body \"a\" 10mm x 10mm x 5mm at 10mm 20mm above 2mm; body \"b\" 10mm x 10mm x 5mm at {x}mm 20mm above {above}mm")
    };
    assert_eq!(said(&two(20.0, 2.0), ""), [""; 0]);
    assert_eq!(said(&two(10.0, 7.0), ""), [""; 0]);
    assert_eq!(said(&two(19.0, 6.0), ""), ["a and b lie in the same place"]);
    // In an enclosure: neither in its walls nor where it is screwed together, and it becomes as high.
    let house = "enclosure { wall 2mm; gap 0.5mm }";
    let within = |x: f64, y: f64| format!("screws \"M2.5\" inset 3.5mm; body \"cell\" 20mm x 18mm x 18mm at {x}mm {y}mm above 3mm");
    assert_eq!(said(&within(20.0, 20.0), house), [""; 0]);
    assert_eq!(said(&within(9.4, 20.0), house), ["cell reaches 0.1 mm into the wall of the enclosure"]);
    assert_eq!(said(&within(12.0, 11.0), house), ["cell lies over the hole at 3.5, 3.5 mm, where the enclosure is screwed together"]);
    let limited = all(&within(20.0, 20.0), &format!("{house}\nlimits {{ size 100mm x 100mm x 20mm }}"));
    assert!(limited.len() == 1 && limited[0].help.as_deref() == Some("nothing stands higher than cell"), "{limited:?}");
    // And without one, with what stands over the edge and the leads of 1.4 mm on the other side.
    let bare = |z: f64| said("body \"cell\" 50mm x 18mm x 18mm at 20mm 20mm above 3mm", &format!("limits {{ size 50mm x 40mm x {z}mm }}"));
    assert_eq!((bare(24.0), bare(23.9).len()), (vec![], 1));
}

/// A magnet of 10 x 5 mm outside a lid that lies 5.3 to 6.3 mm above the die gave 10 to 15 mT in the reckoning of a designer who
/// built with an AS5600; its datasheet asks for 30 to 90 and says 0.5 to 3 mm for one of 6 mm.
#[test]
fn a_magnet_that_its_chip_feels() {
    let said = |magnet: &str, more: &str| -> Vec<(String, String)> {
        let base = BASE.replace("place j edge left", &format!("place j edge left; {magnet}"));
        let all = check(&format!("use checked\ndevice T {{ {base}\n angle: Angle\n angle.A -- VIN\n angle.B -- GND\n {more} }}"));
        all.0.into_iter().filter(|d| d.code == "C076").map(|d| (d.message, d.help.unwrap_or_default())).collect()
    };
    assert_eq!(said("magnet 6mm x 2.5mm N35 over angle gap 0.5mm..1.5mm", ""), []);
    let far = said("magnet 10mm x 5mm N35 over angle gap 4.84mm..5.84mm", "");
    let read = |text: &str| -> Vec<f64> { text.split(' ').filter_map(|w| w.parse().ok()).collect() };
    let [_, _, low, high, ..] = read(&far[0].0)[..] else { panic!("{far:?}") };
    assert!((9.0..11.0).contains(&low) && (14.0..16.0).contains(&high), "{far:?}");
    assert!(far[0].1.contains("does with `gap 0"), "{far:?}");
    // A block has more in its corners.
    let block = said("magnet 10mm x 10mm x 5mm N35 over angle gap 4.84mm..5.84mm", "");
    let stronger = read(&block[0].0);
    assert!(stronger[2] > low && stronger[3] > high && stronger[3] < 1.35 * high, "{block:?}");
    // With what the hint says it does.
    let gap = far[0].1.split('`').nth(1).unwrap();
    assert_eq!(said(&format!("magnet 10mm x 5mm N35 over angle {gap}"), ""), []);
    // The lid counts: 2 mm of it, and the air below.
    let case = "enclosure { wall 2mm; above 6mm }";
    assert_eq!(said("magnet 10mm x 5mm N35 over angle gap 0.5mm..1mm", case), []);
    let behind = said("magnet 10mm x 5mm N35 over angle gap 0.5mm..1mm outside", case);
    assert!(behind.len() == 1 && behind[0].1.contains("the case takes"), "{behind:?}");
    // Nobody says which magnet.
    assert!(said("", "")[0].0.contains("nobody says which"));
    // And what a chip says nothing of cannot be judged.
    let base = BASE.replace("place j edge left", "place j edge left; magnet 6mm x 2mm N35 over reg gap 1mm");
    let found = compile_errors(&format!("use checked\ndevice T {{ {base} }}"));
    assert!(found.contains("does not say which field it needs"), "{found}");
}

fn compile_errors(source: &str) -> String {
    let mut project = Project::detached();
    project.registry = Registry::default();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    project.registry.add_dir(&here.join("../nihilo-lang/tests/registry"));
    project.registry.add_dir(&here.join("tests/registry"));
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let c = compile(&project);
    c.diags.render(&c.sources)
}

#[test]
fn a_case_leaves_a_camera_its_picture() {
    let eye = |part: &str, shell: &str| {
        let board = "test-points none; screws \"M2.5\" inset 3.5mm;";
        let device = changed("test-points none;", board);
        codes(&format!("{} e: {part}; e.GND -- GND; {shell} }}", device.trim_end().strip_suffix('}').unwrap()))
    };
    // The jack is 5 mm high, so the lid ends 8 mm above the board and 4 mm in front of the glass, where 8 mm are seen.
    let shell = "enclosure { above 1mm; wall 2mm }";
    assert_eq!(eye("Eye", shell), [""; 0]);
    assert_eq!(eye("Eye", "enclosure { above 1.1mm; wall 2mm }"), ["C083"]);
    assert_eq!(eye("NarrowEye", shell), ["C083"], "a tenth of a millimetre beside the middle");
    assert_eq!(eye("BlindEye", shell), ["C083"]);
    assert_eq!(eye("SideEye", shell), ["C083"]);
    assert_eq!(eye("BlindEye", ""), [""; 0], "without a case nothing is in the way");
    // Of the third one its document says what it shows.
    let found = check(&format!("use checked\ndevice T {{ {BASE} e: CutEye; e.GND -- GND }}"));
    assert!(found.0.len() == 1 && found.0[0].code == "C084" && found.0[0].message.starts_with("pictures of 640 x 480 have"), "{found:#?}");
}
