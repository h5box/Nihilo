//! Front end from project directory to design, against a small made-up registry.

use nihilo_ir::*;
use nihilo_lang::{Compiled, Lock, Package, Project, Registry, compile};
use std::path::Path;

fn run_locked(source: &str, lock: Lock) -> Compiled {
    let mut project = Project::detached();
    project.registry = Registry::default();
    project.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
    project.overlay.insert("hw/main.nhl".into(), source.into());
    project.lock = lock;
    compile(&project)
}

fn run(source: &str) -> Compiled {
    run_locked(source, Lock::default())
}

/// A device that brings packages of its own, `(path, text of package.nhl)`.
fn run_with(packages: &[(&str, String)], source: &str) -> Compiled {
    run_with_lock(packages, source, Lock::default())
}

fn run_with_lock(packages: &[(&str, String)], source: &str, lock: Lock) -> Compiled {
    let mut project = Project::detached();
    project.registry = Registry::default();
    project.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
    for (path, text) in packages {
        // A chip may name these two.
        let files = [("package.nhl", text.as_str()), ("chip.c", ""), ("chip.ld", "")];
        let files = files.into_iter().map(|(name, text)| (name.to_string(), text.as_bytes().to_vec().into())).collect();
        project.registry.insert(Package { path: path.to_string(), files });
    }
    project.overlay.insert("hw/main.nhl".into(), source.into());
    project.lock = lock;
    compile(&project)
}

fn design(source: &str) -> Design {
    let c = run(source);
    c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0))
}

fn codes(source: &str) -> Vec<String> {
    let c = run(source);
    assert!(c.design.is_none(), "expected errors");
    c.diags.0.iter().filter(|d| d.is_error()).map(|d| d.code.clone()).collect()
}

/// The only error, which must have this code, with its advice.
fn error(source: &str, code: &str) -> String {
    let c = run(source);
    let all: Vec<&Diag> = c.diags.0.iter().filter(|d| d.is_error()).collect();
    assert!(all.len() == 1 && all[0].code == code, "{all:#?}");
    format!("{}; {}", all[0].message, all[0].help.as_deref().unwrap_or(""))
}

fn warnings(c: &Compiled) -> Vec<String> {
    c.diags.0.iter().filter(|d| d.severity == Severity::Warning).map(|d| format!("{} {}", d.code, d.message)).collect()
}

fn paths(d: &Design) -> Vec<&str> {
    d.parts.iter().map(|p| p.path.as_str()).collect()
}

const HEAD: &str = "use chip/tiny\nuse chip/probe\nuse world/bench\n";

fn device(body: &str) -> String {
    format!("{HEAD}device T {{\nnet V3 3.3V\nnet V5 5V\nnet GND ground\n{body}\n}}\n")
}

const MCU: &str = "mcu: Tiny\nV3 -- mcu.VDD\nGND -- mcu.VSS\n";

#[test]
fn a_part_with_one_pin_is_a_link_like_a_net() {
    let d = design(&device("V5 -- p5: TestPoint\npm: TestPoint -- r: Res(1k)\nr -- GND\nV3 -- p3: TestPoint -- s: Res(1k) -- GND"));
    let nets = |path: &str| &d.parts[d.part_by_path(path).unwrap()].pins;
    let [v3, v5] = ["V3", "V5"].map(|name| d.net_by_name(name));
    assert_eq!((nets("p5"), nets("p3"), nets("s")), (&vec![v5], &vec![v3], &vec![v3, Some(d.ground)]));
    assert_eq!((nets("pm")[0], nets("r")[1]), (nets("r")[0], Some(d.ground)));
    assert!(nets("pm")[0].is_some_and(|n| d.nets[n].kind == NetKind::Signal));
}

#[test]
fn chain_wires_through_a_resistor() {
    let d = design(&device(&format!("{MCU} mcu.out(led) -- r: Res(1k) -- GND")));
    let r = d.part_by_path("r").unwrap();
    let led = d.net_by_name("LED").unwrap();
    assert_eq!(d.parts[r].pins, [Some(led), Some(d.ground)]);
    assert_eq!(d.parts[r].source.mpn, "R-1K");
    assert_eq!(d.nets[d.ground].kind, NetKind::Ground);
}

#[test]
fn every_datasheet_need_is_met_once() {
    let d = design(&device(&format!("{MCU} env: Probe\nV3 -- env.VDD\nGND -- env.VSS\nmcu.i2c(bus) -- env.i2c")));
    assert_eq!(paths(&d), ["bus.r_scl", "bus.r_sda", "env", "env.c_vdd", "mcu", "mcu.c_vdd", "tp.gnd", "tp.p3", "tp.v3"]);
    // Capacitors on a 3.3 V rail get at least 6.6 V parts.
    assert_eq!(d.parts[d.part_by_path("env.c_vdd").unwrap()].source.mpn, "C-100N-16");
    // Two pins of 5 pF and four pads of 2 pF at 400 kHz allow up to 19.7 k;
    // 70 % of that is 13.8 k.
    let pull = &d.parts[d.part_by_path("bus.r_sda").unwrap()];
    assert_eq!(pull.value.unwrap().value, 10_000.0);
    assert_eq!(pull.inferred.as_deref(), Some("I002"));
    assert_eq!(d.buses.len(), 1);
    assert_eq!(d.buses[0].members.len(), 1);
    // The IR survives a round trip through JSON.
    let text = serde_json::to_string(&d).unwrap();
    assert_eq!(serde_json::from_str::<Design>(&text).unwrap(), d);
}

/// Memory that a processor sees at more than one address, in the order in which it is said.
#[test]
fn windows_to_memory() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry/chip/tiny");
    let mut project = Project::detached();
    let mut files = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let mut bytes = std::fs::read(&path).unwrap();
        if path.ends_with("package.nhl") {
            let text = String::from_utf8(bytes).unwrap();
            let ram = "ram 2KiB at 0x20000000;";
            let more = "data-ram 4KiB at 0x18000000; window 1KiB at 0x10000000 of 0x20000400; window 16KiB at 0x8000000 of 0 no-lookup no-allocate; cache 1KiB line 32 ways 4 oldest-first; data-cache 64B line 16 ways 2; rewritable 4KiB; cycles divide 3 divisor-zeros 1 unaligned 2 load 1 load-use 1 across 4; bus 1024KiB at 0x40000000 load 4 store 5; bus 4KiB at 0xd0000000 load 1 store 1;";
            assert!(text.contains(ram));
            bytes = text.replace(ram, &format!("{ram} {more}")).into_bytes();
        }
        files.insert(path.file_name().unwrap().to_str().unwrap().to_string(), bytes.into());
    }
    project.registry.insert(Package { path: "chip/tiny".into(), files });
    project.overlay.insert("hw/main.nhl".into(), "use chip/tiny\ndevice T { net GND ground; mcu: Tiny }".into());
    let c = compile(&project);
    let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    let BehaviorKind::Mcu(mcu) = &d.def(d.mcus().next().unwrap()).behavior.as_ref().unwrap().kind else { panic!("it is a processor") };
    let window = |base, bytes, of| MemoryWindow { base, bytes, of, no_lookup: base == 0x800_0000, no_allocate: base == 0x800_0000 };
    assert_eq!(mcu.cache, Some(MemoryCache { bytes: 1024, line: 32, ways: 4, oldest: true }));
    assert_eq!(mcu.data_cache, Some(MemoryCache { bytes: 64, line: 16, ways: 2, oldest: false }));
    assert_eq!(mcu.data_ram, Some(MemoryRange { base: 0x1800_0000, bytes: 4096 }));
    assert_eq!(mcu.rewritable, 4096);
    assert_eq!(
        mcu.cycles,
        Some(CoreCycles { divide: 3, divisor_zeros: 1, unaligned: 2, load: 1, load_use: 1, across: 4, ..Default::default() })
    );
    let bus = |base, bytes, load, store| UnitBus { base, bytes, load, store };
    assert_eq!(mcu.buses, [bus(0x4000_0000, 1 << 20, 4, 5), bus(0xd000_0000, 4096, 1, 1)]);
    assert_eq!(mcu.windows, [window(0x1000_0000, 0x400, 0x2000_0400), window(0x800_0000, 0x4000, 0)]);
}

/// Compiles a package with this part, and the file it names.
fn package(text: &str, file: (&str, &str)) -> Vec<Diag> {
    let mut project = Project::detached();
    let files = [("package.nhl", text), file].map(|(name, text)| (name.to_string(), text.as_bytes().to_vec().into())).into();
    project.registry.insert(Package { path: "a/b".into(), files });
    project.overlay.insert("hw/main.nhl".into(), "use a/b\ndevice T { net GND ground }".into());
    compile(&project).diags.0.into_iter().filter(Diag::is_error).collect()
}

/// Of its own package, and of another one that keeps its model beside the driver.
#[test]
fn a_driver_is_no_model() {
    let of = |path: &str, uses: &str, file: &str| {
        let mut project = Project::detached();
        let part = format!(
            "package \"1.0.0\"\n{uses}\npart Chip {{ class other; brief \"x\"; pin 1 P passive; behavior \"{file}\" {{ symbol chip }}; footprint \"X\" {{ pad 1 rect 1mm x 1mm at 0mm 0mm }} }}\n"
        );
        let own = [
            ("package.nhl", part.as_str()),
            ("fw.c", "#include \"fw.h\"\n"),
            ("fw.h", "#include \"hal.h\"\n"),
            ("chip.c", "#include \"nh_model.h\"\nconst nh_model chip = {0};\n"),
        ];
        let own = own.into_iter().map(|(name, text)| (name.to_string(), text.as_bytes().to_vec().into())).collect();
        project.registry.insert(Package { path: path.into(), files: own });
        project.overlay.insert("hw/main.nhl".into(), format!("use {path}\ndevice T {{ net GND ground }}"));
        let all = compile(&project).diags.0.into_iter().filter(Diag::is_error);
        all.map(|d| format!("{} {} [{}]", d.code, d.message, d.help.unwrap_or_default())).collect::<Vec<_>>()
    };
    assert_eq!(of("a/chip", "", "chip.c"), Vec::<String>::new());
    let why = "is a driver for firmware and no model of a part: it includes `hal.h` [what firmware calls belongs behind `driver`; beside it lies the model";
    assert_eq!(of("a/chip", "", "fw.c"), [format!("E023 `fw.c` {why} `chip.c`]")]);
    let lent = "led/ws2812b/ws2812b.c";
    assert_eq!(of("a/chip", "use led/ws2812b", lent), [format!("E023 `{lent}` {why} `led/ws2812b/pixel.c`]")]);
}

#[test]
fn a_library_that_cannot_be_meant() {
    let said = |line: &str| {
        let all = package(&format!("package \"1.0.0\"\n{line}\n"), ("a.c", ""));
        all.iter().map(|d| format!("{} {}", d.code, d.message)).collect::<Vec<_>>()
    };
    assert!(said("driver \"a.c\"").is_empty());
    assert_eq!(said("driver \"b.c\""), ["E023 package a/b has no file `b.c`"]);
    assert_eq!(said("driver a.c"), ["E021 expected a file name in quotes, found `a.c`"]);
    assert_eq!(said("driver"), ["E021 `driver` needs a file name in quotes"]);
}

/// Two chips of a family share drivers; the lock file has to know the package they come from.
#[test]
fn a_chip_starts_with_files_of_another_package() {
    let said = |used: &str, startup: &str| {
        let chip = format!(
            "package \"1.0.0\"\n{used}\npart Chip {{\nclass mcu\npin 1 VDD power-in operating 2V..5V\npin 2 GND ground\n\
             behavior \"chip.c\" {{ symbol chip; supply VDD on 2V off 1V }}\n\
             mcu {{ isa rv32ec; flash 16KiB at 0x0; ram 2KiB at 0x20000000; startup {startup}; linker-script \"chip.c\"; include \".\" }}\n\
             footprint \"F\" {{ dual 2 pitch 1mm span 2mm pad 1mm x 1mm }}\n}}\n"
        );
        let mut project = Project::detached();
        for (path, name, text) in [("a/chip", "package.nhl", &chip[..]), ("a/other", "package.nhl", "package \"1.0.0\"\n")] {
            let files = [(name, text), ("chip.c", ""), ("fw.c", "")];
            let files = files.into_iter().filter(|(n, _)| *n != "fw.c" || path == "a/other");
            let files = files.map(|(name, text)| (name.to_string(), text.as_bytes().to_vec().into())).collect();
            project.registry.insert(Package { path: path.into(), files });
        }
        project.overlay.insert("hw/main.nhl".into(), "use a/chip\ndevice T { net GND ground }".into());
        let all = compile(&project).diags.0.into_iter().filter(Diag::is_error);
        all.map(|d| format!("{} {} [{}]", d.code, d.message, d.help.unwrap_or_default())).collect::<Vec<_>>()
    };
    assert_eq!(said("use a/other", "\"chip.c\" \"a/other/fw.c\""), [""; 0]);
    let wanted = "E023 package a/chip has no file `a/other/fw.c` [to take it from there, write `use a/other` above the part]";
    assert_eq!(said("", "\"a/other/fw.c\""), [wanted]);
    assert_eq!(said("use a/other", "\"a/other/no.c\""), ["E023 package a/chip has no file `a/other/no.c` []"]);
}

#[test]
fn a_part_that_cannot_be_meant() {
    const PART: &str = "package \"1.0.0\"\npart Eye {\nclass sensor\nparam value resistance\npin 1 VCC power-in operating 2V..5V\n\
         pin 2 GND ground\npin 3 IN input supply VCC vih 0.7 vil 0.3\nstimulus light 1 0..10 \"light on it\"\ncatalog \"eye.csv\"\n\
         source { maker \"M\"; mpn \"A\"; price 1USD; cpl 0deg }\nmodel { resistor r VCC GND ohms value tc drift }\n\
         footprint \"F\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 rect 1mm x 1mm at 2mm 0mm; pad 3 rect 1mm x 1mm at 4mm 0mm }\n\
         body 1mm x 1mm x 1mm\n}\n";
    const ROWS: &str = "value,drift,maker,usd\n1k,0,M,0.1\n";
    let said = |old: &str, new: &str, rows: &str| {
        assert!(PART.contains(old), "{old}");
        package(&PART.replace(old, new), ("eye.csv", rows))
    };
    assert!(said("class", "class", ROWS).is_empty(), "{:#?}", said("class", "class", ROWS));
    // A flag that only pulls down needs no levels; what is read through it does.
    let flag = "open-drain drive 100ohm";
    assert!(said("input supply VCC vih 0.7 vil 0.3", flag, ROWS).is_empty());
    let read = format!("{flag}\nport bus I2C {{ sda IN; scl IN; address 0x40 }}");
    let told = said("input supply VCC vih 0.7 vil 0.3", &read, ROWS);
    assert!(told.iter().any(|d| d.message == "pin IN needs a `supply`, or `vih` and `vil` in volts"), "{told:#?}");
    for (old, new, code, line, says) in [
        (
            "vih 0.7 vil 0.3",
            "vih 0.3 vil 0.7",
            "E021",
            7,
            "pin IN takes 600mV for high and 1.4V for low with 2V at VCC, the wrong way round",
        ),
        // Fine at 5 V, not at 2 V.
        (
            "vih 0.7 vil 0.3",
            "vih 0.7 vil 1.5V",
            "E021",
            7,
            "pin IN takes 1.4V for high and 1.5V for low with 2V at VCC, the wrong way round",
        ),
        ("vih 0.7 vil 0.3", "vih 0.5V", "E021", 7, "pin IN takes 500mV for high and 600mV for low with 2V at VCC, the wrong way round"),
        (
            "operating 2V..5V",
            "operating 2V..5V per cells",
            "E022",
            5,
            "pin VCC works at so much `per cells`, and the part has no parameter cells that is a number",
        ),
        ("pin 2 GND ground", "pin 2 GND ground optional", "E021", 6, "`optional` does not go with a ground or a `no-connect` pin"),
        ("pin 2 GND ground", "pin 2 GND ground rests low", "E021", 6, "expected `rests` at an `input` pin only, found `low`"),
        ("vil 0.3", "vil 0.3 rests up", "E021", 7, "expected `low` or `high`, found `up`"),
        ("vil 0.3", "vil 0.3 optional required", "E021", 7, "`optional` does not go with `required`"),
        ("class sensor\n", "", "E022", 2, "part Eye has no class"),
        ("GND ground", "GND ground inside", "E022", 2, "pin GND is said to end inside a connector, and Eye is none"),
        ("package \"1.0.0\"\n", "", "E022", 1, "the package a/b has no version"),
        ("circle 1mm x 1mm", "circle 1mm x 2mm", "E021", 12, "a circle of 1 x 2 mm is none"),
        (" \"light on it\"", "", "E022", 8, "stimulus light needs words that say what it means"),
        ("0..10 \"light on it\"", "\"light on it\"", "E022", 8, "stimulus light needs the range it may have"),
    ] {
        let d = said(old, new, ROWS);
        assert!(d.len() == 1 && d[0].help.is_some(), "{new}: {d:#?}");
        let at = d[0].span.as_ref().unwrap();
        assert_eq!((d[0].code.as_str(), at.line, d[0].message.as_str()), (code, line, says), "{new}");
    }
    let wrong = |rows: &str| said("class", "class", rows).into_iter().map(|d| (d.message, d.help.unwrap_or_default())).collect::<Vec<_>>();
    let typo = wrong(&ROWS.replace("maker", "makers"));
    assert_eq!(typo, [("eye.csv: nothing uses the column `makers`".to_string(), "did you mean `maker`?".to_string())]);
    let other = wrong(&ROWS.replace("maker", "manufacturer"));
    assert!(other.len() == 1 && other[0].1.contains("mpn, maker, lcsc"), "{other:?}");
    let empty = wrong("value,drift,maker,usd\n");
    assert!(empty.len() == 1 && empty[0].0.starts_with("eye.csv: it has a header and no line below"), "{empty:?}");
}

/// What a C file of the package reads is of use.
#[test]
fn a_column_for_the_behavior() {
    let mut project = Project::detached();
    let text = "package \"1.0.0\"\npart Box {\nclass harness\nparam kind text\npin 1 A passive\ncatalog \"b.csv\"\n\
                behavior \"box.c\" { symbol box }\n}\n";
    let mut found = |program: &str| {
        let files = [("package.nhl", text), ("b.csv", "kind,cc_least\nx,1V\n"), ("box.c", program)];
        let files = files.map(|(name, text)| (name.to_string(), text.as_bytes().to_vec().into())).into();
        project.registry.insert(Package { path: "a/b".into(), files });
        project.overlay.insert("hw/main.nhl".into(), "use a/b\ndevice T { net GND ground }".into());
        compile(&project).diags.0.into_iter().filter(Diag::is_error).map(|d| d.message).collect::<Vec<_>>()
    };
    assert_eq!(found("nh_param(p, PARAM_CC_LEAST);"), [""; 0]);
    assert_eq!(found("nh_param(p, PARAM_CC_LEASTS);"), ["b.csv: nothing uses the column `cc_least`"]);
}

/// What is in the air of the simulation touches no wire; everything that is soldered does.
#[test]
fn a_part_without_pins() {
    let found = |class: &str| {
        let mut project = Project::detached();
        // The capacitor makes the compiler look for others at every part.
        let text = format!(
            "package \"1.0.0\"\npart Net {{\nclass {class}\nbehavior \"net.c\" {{ symbol net }}\n}}\n\
             part Eats {{\nclass sensor\npin 1 VDD power-in\npin 2 VSS ground\nneed decoupling VDD 100nF within 3mm\n\
             footprint \"f\" {{ pad 1 rect 1mm x 1mm at -1mm 0mm; pad 2 rect 1mm x 1mm at 1mm 0mm }}\n}}\n"
        );
        let files = [("package.nhl", text), ("net.c", String::new())];
        let files = files.map(|(name, text)| (name.to_string(), text.into_bytes().into())).into();
        project.registry.insert(Package { path: "a/b".into(), files });
        let device = "use a/b\ndevice T { net V3 3.3V\nnet GND ground\neats: Eats\neats.VDD -- V3\neats.VSS -- GND\nharness { air: Net } }";
        project.overlay.insert("hw/main.nhl".into(), device.into());
        compile(&project).diags.0.into_iter().filter(Diag::is_error).map(|d| d.message).collect::<Vec<_>>()
    };
    assert_eq!(found("harness"), [""; 0]);
    assert!(found("module").contains(&"part Net has no pins".to_string()));
}

#[test]
fn a_device_that_cannot_be_meant() {
    let e = error("device Thing(1) { net GND ground }", "E021");
    assert!(e.contains("a device takes no parameters"), "{e}");
    let wired = format!("{MCU} harness {{ term: Terminal }}");
    for board in ["place term at 5mm 5mm", "place mcu near term", "text \"PC\" near term"] {
        let e = error(&device(&format!("{wired}\nboard {{ {board} }}")), "E044");
        assert!(e.starts_with("term stands in `harness`, it is not on the board"), "{board}: {e}");
    }
    let pulses = |many: &str| {
        let source = device(&format!("{MCU} mcu.in(key) -- r: Res(1k) -- GND"));
        run(&format!("{source}scenario s for 1s {{ expect pulses key {many} }}"))
    };
    for good in ["4", "3..5", "3..", "..5", "0"] {
        assert!(!pulses(good).diags.has_errors(), "{good}: {:#?}", pulses(good).diags);
    }
    for bad in ["1.5", "1..2.5", "-1"] {
        let d = pulses(bad).diags;
        let first = d.0.iter().find(|d| d.is_error()).unwrap_or_else(|| panic!("{bad}"));
        assert!(first.code == "E021" && first.message.contains("a whole number of pulses") && first.span.is_some(), "{first:?}");
    }
}

/// Names of the source may look like those that inference gives.
#[test]
fn what_is_added_finds_a_free_name() {
    const HOLDER: &str = "module Holder {\nport a\nport gnd ground\na -- NAME: Res(1k) -- gnd\n}\n";
    let added = |module: &str, part: &str, body: &str| {
        let holder = HOLDER.replace("NAME", part);
        let wired = format!("{MCU} {module}: Holder\nmcu.P0 -- {module}.a\n{module}.gnd -- GND\n{body}");
        design(&(holder + &device(&wired)))
    };
    let taken = |d: &Design, path: &str| d.def(d.part_by_path(path).unwrap_or_else(|| panic!("{path}: {:?}", paths(d)))).name.clone();
    let d = added("tp", "v3", "");
    assert_eq!((taken(&d, "tp.v3").as_str(), taken(&d, "tp.v32").as_str()), ("Res", "TestPoint"));
    let points = |d: &Design| d.parts.iter().filter(|p| d.defs[p.def].class == PartClass::TestPoint).count();
    assert_eq!(points(&d), points(&added("x", "v3", "")));
    let sensor = "env: Probe\nV3 -- env.VDD\nGND -- env.VSS\nmcu.i2c(bus) -- env.i2c";
    let d = added("bus", "r_sda", sensor);
    assert_eq!((taken(&d, "bus.r_sda").as_str(), taken(&d, "bus.r_sda2").as_str()), ("Res", "Res"));
}

/// A bus with ten eyes of the test bench on its data line gets the same resistor as without them.
#[test]
fn the_harness_has_no_say_in_what_a_board_gets() {
    let sensor = "env: Probe\nV3 -- env.VDD\nGND -- env.VSS\nmcu.i2c(bus) -- env.i2c";
    let ohms = |bench: &str| {
        let d = design(&device(&format!("{MCU} {sensor}\nharness {{ {bench} }}")));
        d.parts[d.part_by_path("bus.r_sda").unwrap()].value.unwrap().value
    };
    let eyes: String = (0..10).map(|i| format!("e{i}: Eye\ne{i}.D -- env.SDA\n")).collect();
    assert_eq!(ohms(&eyes), ohms(""));
}

/// Whoever looks at something in a part that has no net of that name is told which nets end there.
#[test]
fn a_net_that_is_not_there_names_those_at_the_part() {
    let source = |net: &str| {
        let wires = format!("{MCU} l: Stage\nmcu.out(led) -- l.on\nl.gnd -- GND");
        let lamp = "module Stage {\nport on\nport gnd ground\nnet mid\nr: Res(1k)\non -- r -- mid\nq: Res(1k)\nmid -- q -- gnd\n}\n";
        format!("{lamp}{}\nscenario s for 1ms {{ expect frequency {net} 1Hz..2Hz }}", device(&wires))
    };
    let help = error(&source("l.nothing"), "E040");
    assert!(help.contains("`l.mid`") && help.contains("`LED`"), "{help}");
}

#[test]
fn explicit_parts_suppress_inference() {
    let d = design(&device(&format!(
        "{MCU} V3 -- c: Cap(100nF) {{ near mcu.VDD within 2mm }} -- GND
         env: Probe\nV3 -- env.VDD -- ce: Cap(100nF) {{ near env.VDD }} -- GND -- env.VSS
         mcu.i2c(bus) -- env.i2c
         V3 -- r1: Res(2.2k) -- mcu.i2c(bus).sda\nV3 -- r2: Res(2.2k) -- mcu.i2c(bus).scl
         board {{ test-points none }}"
    )));
    assert!(d.parts.iter().all(|p| p.inferred.is_none()), "{:?}", d.notes);
}

/// The test points that are added to a plug whose leads, `pitch` mm apart, are on these nets.
fn points_beside_a_plug(pitch: f64, nets: &[&str], more: &str) -> Vec<Part> {
    let (mut pins, mut pads, mut wires) = (String::new(), String::new(), String::new());
    for (i, net) in nets.iter().enumerate() {
        let n = i + 1;
        pins += &format!("pin {n} P{n} passive\n");
        pads += &format!("pad {n} tht circle 1.4mm x 1.4mm at {}mm 0mm drill 0.8mm\n", i as f64 * pitch);
        wires += &format!("in.P{n} -- {net}\n");
    }
    let plug = format!(
        "package \"1.0.0\"\npart Plug {{\nclass connector\n{pins}footprint \"p\" {{\n{pads}}}\nbody 9mm x 4mm x 4mm leads 3mm\n}}\n"
    );
    let source = format!(
        "use my/plug\nuse passive\ndevice T {{\nnet V 5V\nnet GND ground\nnet A\nin: Plug\n{wires}V -- r: Res(1k) -- A -- r2: Res(1k) -- GND\n{more}\n}}"
    );
    let c = run_with(&[("my/plug", plug)], &source);
    let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    d.parts.into_iter().filter(|p| p.inferred.as_deref() == Some("I005")).collect()
}

/// From above a plug covers its own leads, unless it sits below.
#[test]
fn test_points_go_to_the_side_that_the_source_says() {
    let of = |board: &str| {
        let points = points_beside_a_plug(2.5, &["V", "GND"], &format!("board {{ {board} }}"));
        points.iter().map(|p| p.hints.contains(&PlacementHint::Bottom)).collect::<Vec<bool>>()
    };
    assert_eq!(of("test-points auto"), [false; 0]);
    assert_eq!(of("test-points top"), [false, false], "two points, and none of them below");
    assert_eq!(of("test-points top; place in bottom"), [false; 0]);
    assert_eq!(of("test-points none"), [false; 0]);
}

/// Of two leads 2 mm apart the contacts of a jig touch one, and with 2.5 mm between them both. With a
/// net that nobody asks for in the middle, or the same one twice, 2 mm are enough.
#[test]
fn leads_too_close_for_two_contacts_leave_a_test_point() {
    let points = |pitch: f64, nets: &[&str]| points_beside_a_plug(pitch, nets, "").len();
    assert_eq!(points(2.0, &["V", "GND"]), 1);
    assert_eq!(points(2.5, &["V", "GND"]), 0);
    assert_eq!(points(2.0, &["V", "A", "GND"]), 0);
    // The nearer of the two is not the one to take.
    assert_eq!(points(2.0, &["GND", "V", "GND", "GND"]), 0);
    assert_eq!(points(2.0, &["V", "GND", "GND"]), 0);
}

#[test]
fn a_pin_whose_level_is_decided_gets_no_resistor() {
    let chip = |need: &str| {
        format!(
            "package \"1.0.0\"\npart Chip {{\nclass logic\npin 1 VCC power-in operating 1.8V..5.5V\npin 2 GND ground
             pin 3 EN input supply VCC\nneed {need} EN 10k\nfootprint \"c\" {{ pad 1 rect 1mm x 1mm at 0mm 0mm; pad 2 rect 1mm x 1mm at 2mm 0mm; pad 3 rect 1mm x 1mm at 4mm 0mm }}\n}}\n"
        )
    };
    let added = |need: &str, wire: &str| {
        let source = format!(
            "use my/chip\ndevice T {{\nnet V3 3.3V\nnet GND ground\na: Chip\na.VCC -- V3\na.GND -- GND\n{wire}\nboard {{ test-points none }}\n}}"
        );
        let c = run_with(&[("my/chip", chip(need))], &source);
        let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
        d.parts.iter().filter(|p| p.inferred.is_some()).map(|p| p.path.clone()).collect::<Vec<_>>()
    };
    assert_eq!(added("pull-up", ""), ["a.r_en"]);
    assert_eq!(added("pull-up", "a.EN -- r: Res(1k) -- V3"), [""; 0]);
    // Switched off on purpose. A resistor to the supply would only cost current.
    assert_eq!(added("pull-up", "a.EN -- GND"), [""; 0]);
    assert_eq!(added("pull-down", "a.EN -- r: Res(1k) -- V3"), [""; 0]);
}

#[test]
fn level_shifter_appears_between_domains() {
    let d = design(&device(&format!("{MCU} s: Strip\nV5 -- s.VDD\nGND -- s.VSS\nmcu.out(data) -- r: Res(1k) -- s.DIN")));
    let u = d.part_by_path("s.shift_din").expect("shifter");
    let s = d.part_by_path("s").unwrap();
    let r = d.part_by_path("r").unwrap();
    assert_eq!(d.net_of(u, "A"), d.parts[r].pins[1]);
    assert_eq!(d.net_of(u, "Y"), d.net_of(s, "DIN"));
    assert_ne!(d.net_of(u, "A"), d.net_of(u, "Y"));
    assert_eq!(d.net_of(u, "VCC"), d.net_by_name("V5"));
    // At 3.3 V the strip would not need one.
    let d = design(&device(&format!("{MCU} s: Strip\nV3 -- s.VDD\nGND -- s.VSS\nmcu.out(data) -- s.DIN")));
    assert!(d.part_by_path("s.shift_din").is_none());
    // One that dies of the 12 V is no help: `check` says that the level is too low.
    let d = design(&device(&format!("{MCU} net V12 12V\ns: Driver\nV12 -- s.VDD\nGND -- s.VSS\nmcu.out(data) -- s.IN")));
    assert!(d.part_by_path("s.shift_in").is_none());
}

/// An output sags by what the net takes: 3.3 V is enough for an input that asks for 3 V, unless
/// something else on the wire takes a current that nobody knows, or one of many milliamperes.
#[test]
fn an_output_that_carries_nothing_reaches_its_supply() {
    let shifted = |more: &str| {
        let d = design(&device(&format!("{MCU} s: Easy\nV5 -- s.VDD\nGND -- s.VSS\nmcu.out(data) -- s.IN\n{more}")));
        d.part_by_path("s.shift_in").is_some()
    };
    assert!(!shifted(""));
    assert!(!shifted("mcu.out(data) -- r: Res(10k) -- GND"));
    // 13 mA out of 40 ohm.
    let four: Vec<String> = (0..4).map(|i| format!("mcu.out(data) -- r{i}: Res(1k) -- GND")).collect();
    assert!(shifted(&four.join("\n")));
}

#[test]
fn a_capacitor_with_the_rating_of_the_datasheet() {
    let d = design(&device("net V24 24V\np: Pump\nV24 -- p.VM\nGND -- p.VSS"));
    let c = &d.parts[d.part_by_path("p.c_vcp").expect("added")];
    assert_eq!(c.params["volts"].value, 16.0);
}

#[test]
fn modules_nest_and_take_parameters() {
    let d = design(&device("f: Filter(10uF)\nV5 -- f.in\nGND -- f.gnd\nnet OUT\nOUT -- f.out"));
    let c = d.part_by_path("f.c1").unwrap();
    assert_eq!(d.parts[c].value.unwrap().value, 10e-6);
    assert_eq!(d.net_of(c, "A"), d.net_by_name("OUT"));
    let r = d.part_by_path("f.r1").unwrap();
    assert_eq!(d.parts[c].hints, [PlacementHint::Near { part: r, pin: None, within_mm: 2.0 }]);
}

#[test]
fn pins_follow_the_lock_file() {
    let src = device(&format!("{MCU} mcu.out(led) -- r: Res(1k) -- GND"));
    let first = run(&src);
    assert_eq!(first.lock.pins["mcu.led"], ["P0"]);
    let mut lock = first.lock.clone();
    lock.pins.insert("mcu.led".into(), vec!["P2".into()]);
    let second = run_locked(&src, lock.clone());
    assert_eq!(second.lock.pins["mcu.led"], ["P2"]);
    assert_eq!(second.lock, lock);
}

#[test]
fn scenario_and_search_resolve_against_the_netlist() {
    let c = run(&format!(
        "{}scenario warm for 2s {{\n ambient 60C\n at 1s set env.temperature 80C over 500ms\n nodes 3 chain term\n
          at 1500ms node 2 send term \"hi\\n\"\n expect node 1 term \"T=80\" by 2s\n expect volts V3 3.2V..3.4V from 10ms\n
          expect frequency led 1Hz..2Hz\n}}\n",
        device(&format!(
            "{MCU} env: Probe\nV3 -- env.VDD\nGND -- env.VSS\nmcu.i2c(bus) -- env.i2c
             mcu.out(led) -- r: Res(1k) -- GND
             harness {{ b: Bench\nV5 -- b.P\nGND -- b.N\nterm: Terminal }}
             evolve {{ vary r in 1k..5k; minimize supply-current; require current r 0.5mA..3mA }}
             limits {{ quantity 100; cost 4USD; ambient -20C..60C }}"
        ))
    ));
    let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    let s = &d.scenarios[0];
    assert_eq!((s.nodes, s.steps.len(), s.expects.len()), (3, 2, 3));
    assert_eq!(s.steps[1].node, Some(2));
    assert_eq!(s.expects[0].text, "expect node 1 term \"T=80\" by 2s");
    assert_eq!(d.search.vars[0].choices.iter().map(|c| c.value.value).collect::<Vec<_>>(), [1e3, 2.2e3, 4.7e3]);
    assert_eq!((d.limits.quantity, d.limits.judged_pieces()), (100, 100));
    // Harness parts are simulated, never built.
    assert!(d.real_parts().all(|(_, p)| p.path != "b" && p.path != "term"));
}

/// A price for a series says for how many it is meant, whatever is ordered now.
#[test]
fn a_limit_of_the_cost_names_its_quantity() {
    let limits = |body: &str| run(&device(&format!("limits {{ {body} }}"))).design.unwrap().limits;
    let l = limits("quantity 5; cost 8USD from 100");
    assert_eq!((l.quantity, l.cost_usd, l.judged_pieces()), (5, Some(8.0), 100));
    assert_eq!(limits("quantity 5; cost 8USD").judged_pieces(), 5);
}

/// Such a port takes a wire like a pin, and still knows what has to drive it.
#[test]
fn an_interface_of_one_wire() {
    let lamp = "package \"1.0.0\"\nbrief \"x\"\npart Pixel {\n    class led\n    pin 1 DIN input vih 2V vil 0.8V\n    pin 2 VSS ground\n    \
                port data PWM { out DIN }\n    footprint \"x\" { dual 2 pitch 1mm span 1mm pad 0.5mm x 0.3mm }\n}\n";
    let with = |wire: &str| {
        let source = device(&format!("{MCU} lamp: Pixel\nGND -- lamp.VSS\n{wire}")).replace(HEAD, &format!("{HEAD}use test/pixel\n"));
        run_with(&[("test/pixel", lamp.to_string())], &source)
    };
    for good in ["mcu.pwm(strip) -- lamp.data", "mcu.pwm(strip) -- r: Res(1k) -- lamp.data", "mcu.out(strip) -- lamp.DIN"] {
        let c = with(good);
        let d = c.design.unwrap_or_else(|| panic!("{good}: {:#?}", c.diags.0));
        let din = d.parts[d.part_by_path("lamp").unwrap()].pins[0].unwrap();
        assert!(d.nets[din].pins.len() > 1, "{good}");
    }
    let c = with("mcu.out(strip) -- lamp.data");
    let wrong: Vec<&Diag> = c.diags.0.iter().filter(|d| d.is_error()).collect();
    assert!(wrong.len() == 1 && wrong[0].code == "E042" && wrong[0].message == "cannot connect out to pwm", "{wrong:#?}");
}

/// A chip that speaks more than I2C, and what hangs on it.
const BUSES: &str = "package \"1.0.0\"
part Brain {
    class mcu
    pin 1 VDD power-in operating 3V..3.6V
    pin 2 VSS ground
    pin 3 P3 bidir supply VDD
    pin 4 P4 bidir supply VDD
    pin 5 P5 bidir supply VDD
    pin 6 P6 bidir supply VDD
    pin 7 P7 bidir supply VDD
    pin 8 P8 bidir supply VDD
    function spi sck miso mosi { map P3 P4 P5 SPI1 }
    function can rx tx { map P6 P7 CAN1 }
    function half data { map P8 UART1 }
    function out pin { map P6; map P7; map P8 }
    footprint \"f\" { dual 8 pitch 1mm span 5mm pad 1mm x 0.5mm }
}
part Flash {
    class logic
    pin 1 CS input supply VCC
    pin 2 SO output supply VCC
    pin 3 SI input supply VCC
    pin 4 CK input supply VCC
    pin 5 VCC power-in operating 2.7V..3.6V
    pin 6 VSS ground
    port spi SPI { sck CK; mosi SI; miso SO; cs CS; max 50MHz }
    footprint \"f\" { dual 6 pitch 1mm span 5mm pad 1mm x 0.5mm }
}
part Bridge {
    class logic
    pin 1 TXD input supply VCC
    pin 2 RXD output supply VCC
    pin 3 VCC power-in operating 3V..3.6V
    pin 4 VSS ground
    pin 5 H passive
    pin 6 L passive
    port can CAN { tx TXD; rx RXD }
    port bus CANBUS { h H; l L }
    footprint \"f\" { dual 6 pitch 1mm span 5mm pad 1mm x 0.5mm }
}
";

#[test]
fn more_than_one_kind_of_bus() {
    let with = |part: String, body: &str| {
        let head = format!("{HEAD}use test/buses\n");
        run_with(&[("test/buses", part)], &device(&format!("mcu: Brain\nV3 -- mcu.VDD\nGND -- mcu.VSS\n{body}")).replace(HEAD, &head))
    };
    let parts = BUSES.to_string();
    let powered = |x: &str| format!("V3 -- {x}.VCC\nGND -- {x}.VSS\n");
    let body = format!(
        "f: Flash\ng: Flash\na: Bridge\nb: Bridge\n{}{}{}{}
         mcu.spi(bus) -- f.spi\nmcu.spi(bus) -- g.spi\nmcu.out(first) -- f.CS\nmcu.out(second) -- g.CS
         a.bus -- b.bus",
        powered("f"),
        powered("g"),
        powered("a"),
        powered("b")
    );
    let c = with(parts.clone(), &body);
    let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    let net = |pin: &str| {
        let (part, pin) = pin.split_once('.').unwrap();
        let part = d.part_by_path(part).unwrap();
        d.parts[part].pins[d.def(part).pin(pin).unwrap()].unwrap()
    };
    for (a, b) in [("mcu.P3", "f.CK"), ("mcu.P3", "g.CK"), ("mcu.P4", "f.SO"), ("mcu.P5", "g.SI"), ("a.H", "b.H"), ("a.L", "b.L")] {
        assert_eq!(net(a), net(b), "{a} {b}");
    }
    assert_ne!(net("f.CS"), net("g.CS"));
    let spi = d.buses.iter().find(|b| b.interface == Interface::Spi).unwrap();
    // The select lines are not of the bus, its two members are.
    assert_eq!((spi.nets.len(), spi.members.len()), (3, 2));
    let told = d.defines(d.part_by_path("mcu").unwrap());
    assert!(told.iter().any(|x| x.name == "BUS" && x.value == "HAL_SPI(P3, P4, P5, SPI1)"), "{told:#?}");

    // A chip that chooses the select line too: it is a pin of its own, and there only if it is used.
    let chooses =
        parts.replace("function spi sck miso mosi { map P3 P4 P5 SPI1 }", "function spi sck miso mosi cs { map P3 P4 P5 P7 SPI1 }");
    for (body, select) in [("mcu.spi(bus) -- f.spi", Some("HAL_PIN(P7)")), ("mcu.spi(bus) -- f.spi\nf.CS -- GND", None)] {
        let port = if select.is_some() { chooses.clone() } else { chooses.replace("; cs CS; max", "; max") };
        let c = with(port, &format!("f: Flash\n{}{body}", powered("f")));
        let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
        let mcu = d.part_by_path("mcu").unwrap();
        let of = |name: &str| d.defines(mcu).into_iter().find(|x| x.name == name).map(|x| x.value);
        assert_eq!((of("BUS").as_deref(), of("BUS_CS").as_deref()), (Some("HAL_SPI(P3, P4, P5, SPI1)"), select));
    }

    // It selects the part that comes first; two with one line would answer at once.
    let two = body.replace("mcu.out(first) -- f.CS\n", "").replace("a.bus -- b.bus", "");
    let c = with(chooses.clone(), &two);
    let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    let on = |part: &str, pin: &str| {
        let part = d.part_by_path(part).unwrap();
        d.parts[part].pins[d.def(part).pin(pin).unwrap()].unwrap()
    };
    assert_eq!(on("mcu", "P7"), on("f", "CS"));
    assert_ne!(on("g", "CS"), on("f", "CS"));
    assert_eq!((on("f", "CK"), on("f", "SO")), (on("g", "CK"), on("g", "SO")));

    let wrong = |part: String, body: &str| {
        let c = with(part, body);
        let all: Vec<&Diag> = c.diags.0.iter().filter(|d| d.is_error()).collect();
        assert_eq!(all.len(), 1, "{all:#?}");
        format!("{} {}; {}", all[0].code, all[0].message, all[0].help.as_deref().unwrap_or(""))
    };
    let told = wrong(parts.replace("mosi SI;", "mosy SI;"), "f: Flash");
    assert!(told.starts_with("E040 spi has no role `mosy`; did you mean"), "{told}");
    let told = wrong(parts.replace("spi sck miso mosi", "spi sck miso mossi"), "");
    assert_eq!(told, "E040 spi has no role `mossi`; did you mean `mosi`?");
    let told = wrong(parts.replace("sck CK;", "sck CK; sck CS;"), "f: Flash");
    assert_eq!(told, "E041 `sck` is given twice; ");
    let told = wrong(parts.clone(), &format!("a: Bridge\n{}mcu.can(car) -- a.bus", powered("a")));
    assert_eq!(told, "E042 cannot connect can to canbus; ");
    let told = wrong(parts.replace("tx TXD; ", ""), &format!("a: Bridge\n{}mcu.can(car) -- a.can", powered("a")));
    assert_eq!(told, "E042 the right side has no `tx`; ");
}

/// A display says nothing and a converter is told nothing: the line that leads nowhere takes no pin.
#[test]
fn a_line_of_spi_that_leads_nowhere_takes_no_pin() {
    const OUT: &str = "function out pin { map P6; map P7; map P8 }";
    let chip = BUSES.replace(OUT, "function out pin { map P4; map P5; map P6; map P7; map P8 }");
    let with = |lock: &[(&str, &[&str])], body: &str| {
        let head = format!("{HEAD}use test/buses\n");
        let text = device(&format!("mcu: Brain\nV3 -- mcu.VDD\nGND -- mcu.VSS\nf: Flash\nV3 -- f.VCC\nGND -- f.VSS\n{body}"));
        let pins = lock.iter().map(|(k, v)| (k.to_string(), v.iter().map(|n| n.to_string()).collect())).collect();
        run_with_lock(&[("test/buses", chip.clone())], &text.replace(HEAD, &head), Lock { pins, ..Lock::default() })
    };
    let pins = |c: &Compiled, label: &str| c.lock.pins[&format!("mcu.{label}")].join(" ");
    let bus = |c: &Compiled| {
        let d = c.design.as_ref().unwrap_or_else(|| panic!("{:#?}", c.diags.0));
        d.defines(d.part_by_path("mcu").unwrap()).into_iter().find(|x| x.name == "BUS").unwrap().value
    };
    const SHOWS: &str = "mcu.spi(bus).sck -- f.CK\nmcu.spi(bus).mosi -- f.SI\nmcu.out(cs) -- f.CS\n";

    // Its pin is there for others, and no net is left behind.
    let c = with(&[], SHOWS);
    assert_eq!((bus(&c).as_str(), pins(&c, "bus").as_str()), ("HAL_SPI(P3, NO_PIN, P5, SPI1)", "P3 - P5"));
    assert_eq!(pins(&c, "cs"), "P4");
    let d = c.design.as_ref().unwrap();
    assert!(d.nets.iter().all(|n| n.pins.len() > 1 || !n.name.contains("miso")), "{:#?}", d.nets);
    assert_eq!(d.functions.iter().find(|f| f.label == "bus").unwrap().pins.len(), 2);
    let c = with(&[], "mcu.spi(bus).sck -- f.CK\nmcu.spi(bus).miso -- f.SO\nmcu.out(cs) -- f.CS\n");
    assert_eq!((bus(&c).as_str(), pins(&c, "bus").as_str()), ("HAL_SPI(P3, P4, NO_PIN, SPI1)", "P3 P4 -"));
    assert_eq!(pins(&c, "cs"), "P5");

    // A pin that the source names is meant, and so is a wire in another place of the device.
    let c = with(&[], &SHOWS.replacen("spi(bus)", "spi(bus, miso: P4)", 1));
    assert_eq!((pins(&c, "bus").as_str(), pins(&c, "cs").as_str()), ("P3 P4 P5", "P6"));
    let c = with(&[], &format!("{SHOWS}mcu.spi(bus).miso -- f.SO\n"));
    assert_eq!(bus(&c), "HAL_SPI(P3, P4, P5, SPI1)");

    // A lock file from when it still had a pin moves nothing, and neither does one without.
    let moved = |c: &Compiled| c.diags.0.iter().any(|d| d.code == "E062");
    let c = with(&[("mcu.bus", &["P3", "P4", "P5"]), ("mcu.cs", &["P7"])], SHOWS);
    assert_eq!((pins(&c, "bus").as_str(), pins(&c, "cs").as_str(), moved(&c)), ("P3 - P5", "P7", false));
    let c = with(&[("mcu.bus", &["P3", "-", "P5"]), ("mcu.cs", &["P7"])], &format!("{SHOWS}mcu.spi(bus).miso -- f.SO\n"));
    assert_eq!((pins(&c, "bus").as_str(), pins(&c, "cs").as_str(), moved(&c)), ("P3 P4 P5", "P7", false));

    let c = with(&[], "mcu.spi(bus).sck -- f.CK\nmcu.out(cs) -- f.CS\n");
    let wrong: Vec<&Diag> = c.diags.0.iter().filter(|d| d.is_error()).collect();
    assert_eq!(wrong.len(), 1, "{wrong:#?}");
    assert!(wrong[0].code == "E042" && wrong[0].message.contains("neither `miso` nor `mosi`"), "{wrong:#?}");
}

#[test]
fn mistakes_are_named() {
    assert_eq!(codes(&device("V3 -- V5")), ["E050"]);
    assert_eq!(codes(&device("V3 -- GND")), ["E050"]);
    assert_eq!(codes(&device("a: Ress(1k)")), ["E030"]);
    assert_eq!(codes(&device("a: Res(3k)\nV3 -- a -- GND")), ["E032"]);
    assert_eq!(codes(&device("V3 -- nothere")), ["E040"]);
    assert_eq!(codes(&device("a: Res(1k)\na: Res(1k)")), ["E041"]);
    assert_eq!(codes(&device(&format!("{MCU} mcu.i2c(bus) -- V3"))), ["E042"]);
    assert_eq!(codes(&device("mcu: Tiny\nV3 -- mcu -- GND")), ["E043"]);
    assert_eq!(codes(&device("b: Bench\nV5 -- b.P\nGND -- b.N")), ["E044"]);
    assert_eq!(codes(&device(&format!("{MCU} mcu.i2c(bus).sda -- V3\nmcu.uart(u).tx -- V3\nmcu.out(x) -- V3"))), ["E060"]);
    assert_eq!(codes("use chip/tinny\ndevice T { net GND ground }"), ["E010"]);
    assert_eq!(codes("device T { net A 3V }"), ["E022"]);
    let zero = run(&device("").replace("net GND ground", "net GND 0V")).diags.0;
    assert_eq!((zero.len(), &*zero[0].code, zero[0].help.as_deref()), (1, "E021", Some("write `net GND ground`")));
    assert_eq!(codes(&device("e: Endless\ne.gnd -- GND")), ["E041"]);
}

/// A battery, or a socket for several adapters.
#[test]
fn a_supply_between_two_voltages() {
    let vary = |range: &str, body: &str| device(body).replace("net V5 5V", &format!("net V5 {range}"));
    let d = design(&vary("8V..25V", "V5 -- r: Res(1k) -- GND"));
    let net = &d.nets[d.net_by_name("V5").unwrap()];
    assert_eq!((net.volts, net.most_volts(), net.reaches_volts()), (Some(8.0), Some(25.0), Some(25.0)));
    // The end nearer to ground comes first, whatever its sign.
    let d = design(&vary("-15V..-12V", "V5 -- r: Res(1k) -- GND"));
    let net = &d.nets[d.net_by_name("V5").unwrap()];
    assert_eq!((net.volts, net.most_volts()), (Some(-12.0), Some(-15.0)));
    for wrong in ["-5V..5V", "0V..5V", "5V..5V", "8V.."] {
        assert_eq!(codes(&vary(wrong, "")), ["E021"], "{wrong}");
    }
    assert!(error(&vary("8V..25V volts 20V", ""), "E021").contains("of 25V or beyond"));
    // At the port of a module it says what the module can do with.
    let joined = |port: &str, net: &str| {
        let module = format!("module Takes {{\nport v {port}\nport g ground\nv -- r: Res(1k) -- g\n}}\n");
        run(&(module + &vary(net, "t: Takes\nt.v -- V5\nt.g -- GND")))
    };
    let net = |c: &Compiled| {
        let d = c.design.as_ref().expect("fits");
        let n = &d.nets[d.net_by_name("V5").unwrap()];
        (n.volts, n.class.varies_to_volts, n.class.peak_volts)
    };
    assert_eq!(net(&joined("8V..30V", "24V")), (Some(24.0), None, None));
    assert_eq!(net(&joined("8V..30V", "12V..25V")), (Some(12.0), Some(25.0), Some(25.0)));
    for (port, is) in [("8V..30V", "12V..36V"), ("8V..30V", "5V"), ("12V", "8V..25V")] {
        let told = joined(port, is).diags;
        assert!(told.0.iter().any(|d| d.code == "E050"), "{port} on {is}: {told:?}");
    }
}

/// Inside of a module a range is what it can do with, and what is there comes from outside.
#[test]
fn a_range_in_a_module_follows_its_supply() {
    let module = "part Link {\nclass resistor\npin 1 A passive\npin 2 B passive\nthrough A B\nmodel { resistor r A B ohms 10ohm }\n\
                  source { mpn \"LINK\"; price 0.01USD }\nfootprint \"0603\" { pad 1 rect 1mm x 1mm at -1mm 0mm; pad 2 rect 1mm x 1mm at 1mm 0mm }\n}\n\
                  module Passes {\nport v 8V..30V\nport w 8V..30V\nport g ground\nnet mid 8V..30V volts 60V\n\
                  v -- a: Link -- mid -- b: Link -- w\nmid -- c: Res(1k) -- g\n}\n";
    let inside = |net: &str, more: &str| {
        let d = design(
            &(module.to_string()
                + &device(&format!("t: Passes\nt.v -- V5\nt.g -- GND\n{more}")).replace("net V5 5V", &format!("net V5 {net}"))),
        );
        ["t.mid", "t.w"].map(|name| {
            let n = &d.nets[d.net_by_name(name).unwrap_or_else(|| panic!("{:?}", d.nets.iter().map(|n| &n.name).collect::<Vec<_>>()))];
            (n.volts, n.class.varies_to_volts, n.class.peak_volts)
        })
    };
    assert_eq!(inside("24V", ""), [(Some(24.0), None, Some(60.0)), (Some(24.0), None, None)]);
    assert_eq!(inside("12V..25V", ""), [(Some(12.0), Some(25.0), Some(60.0)), (Some(12.0), Some(25.0), Some(25.0))]);
    // Fed from two sides it may have either.
    let both = inside("24V", "net OTHER 9V\nOTHER -- d: Link -- t.w");
    assert_eq!(both, [(Some(9.0), Some(24.0), Some(60.0)), (Some(9.0), Some(24.0), Some(24.0))]);
}

/// A capacitor on a net without a voltage has to bear twice the highest supply there is, not the highest that a module could bear.
#[test]
fn what_a_module_could_bear_asks_nothing_of_a_capacitor() {
    let module = "module Takes {\nport v 8V..30V\nport g ground\nnet mid 8V..30V\nv -- a: Res(1k) -- mid -- c: Res(1k) -- g\n}\n";
    let asked = |net: &str| {
        let body = "t: Takes\nt.v -- V5\nt.g -- GND\nV3 -- r: Res(1k) -- free: Cap(100nF) -- GND";
        let source = module.to_string() + &device(body).replace("net V5 5V", &format!("net V5 {net}"));
        error(&source, "E032").split("volts at least ").nth(1).unwrap().split(';').next().unwrap().to_string()
    };
    assert_eq!(asked("24V"), "48V");
    assert_eq!(asked("12V..28V"), "56V");
    // The supply that the module has nobody names, so it may be any that the module takes.
    let unnamed = module.to_string() + &device("p: TestPoint -- t.v\nt: Takes\nt.g -- GND\nV3 -- r: Res(1k) -- free: Cap(100nF) -- GND");
    assert!(error(&unnamed, "E032").contains("volts at least 60V"));
}

/// What stands in the source is shown the way it stands there, so that it can be found.
#[test]
fn a_wrong_value_is_shown_as_it_was_written() {
    let said = |body: &str| error(&device(body), "E021").split("; ").next().unwrap().to_string();
    assert_eq!(said("board { size \"50mm\" x 40mm }"), "expected a length, found the text \"50mm\"");
    assert_eq!(said("limits { cost 8USD from }"), "`cost` needs a number of pieces");
    assert_eq!(said("limits { cost 8USD from 0 }"), "expected a number of pieces, at least 1, found the bare number 0");
    assert_eq!(said("limits { cost 0.1 }"), "expected a price, found the bare number 0.1");
    assert_eq!(said("limits { cost 100000 }"), "expected a price, found the bare number 100000");
    assert_eq!(said("limits { cost 5V }"), "expected a price, found 5V, a voltage");
    // Of the right kind, so there is no need to say which kind it is.
    assert_eq!(said("board { size 50mm x -2mm }"), "expected a length greater than zero, found -2mm");
    assert_eq!(said("enclosure { gap -1mm }"), "expected a length that is not negative, found -1mm");
}

#[test]
fn one_mistake_gives_one_message() {
    // Whatever hangs on a part that could not be built stays silent.
    let broken = "a: Ress(1k)\nV3 -- a -- GND\na.A -- V5\nboard { place a near mcu.VDD }";
    assert!(error(&device(&format!("{MCU}{broken}")), "E030").starts_with("unknown part or module `Ress`; did you mean `Res`?"));
    // What others call it.
    let long = broken.replace("Ress(1k)", "Resistor(1k)");
    assert!(error(&device(&format!("{MCU}{long}")), "E030").ends_with("the nearest are `Res` of passive"));
    // A part by what it is, not by the name that the source gives it.
    let pressed = format!("{}scenario s for 1s {{ at 0s press button }}\n", device(&format!("{MCU}r: Res(1k)\nV3 -- r -- GND")));
    assert_eq!(error(&pressed, "E040"), "there is no part `button`; a part is called by the name before its `:`; here are mcu, r");
    // The beginning of a longer name, as of an order number without the letters of its case.
    let short = broken.replace("Ress(1k)", "TestPo");
    assert!(error(&device(&format!("{MCU}{short}")), "E030").ends_with("did you mean `TestPoint`?"));
    let e = error(&device("V3 -- r: Res(1k) -- GND\nr.A -- V5\nr.A -- V5"), "E050");
    assert!(e.starts_with("V3 (3.3V) and V5 (5V) are wired together"), "{e}");
}

#[test]
fn supplies_of_the_device_stay_apart() {
    // Two rails are two rails, even with the same voltage..
    assert!(error(&device("net VA 3.3V\nV3 -- r: Res(1k) -- GND\nr.A -- VA"), "E050").contains("VA (3.3V)"));
    // ..but a module's port joins the net it is wired to.
    let d = design(&device("f: Filter\nV5 -- f.in\nGND -- f.gnd\nf.out -- r: Res(1k) -- GND"));
    assert_eq!(d.nets.iter().filter(|n| n.kind == NetKind::Ground).count(), 1);
    assert!(error(&device("net AGND ground\nAGND -- r: Res(1k) -- V3\nGND -- r2: Res(1k) -- V3"), "E022").contains("write `GND -- AGND`"));
}

#[test]
fn types_belong_to_their_packages() {
    let lost = "use chip/tiny\ndevice T {\nnet GND ground\ns: Strip\n}";
    assert!(error(lost, "E030").ends_with("it is in the package chip/probe: add `use chip/probe`"));
    // Inside a package only its own `use` lines count, so a device may give a
    // part of its own a name that some package uses, too.
    let own = "part Strip { class connector; pin 1 P passive; footprint \"p\" { pad 1 rect 1mm x 1mm at 0mm 0mm } }\n";
    assert!(error(&format!("{own}{}", device("s: Strip\ns.P -- GND")), "E041").contains("Strip is defined in this file and in chip/probe"));
    let c = run(&format!("{own}device T {{\nnet GND ground\ns: Strip\ns.P -- GND\n}}"));
    assert_eq!(c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0)).parts.len(), 2);
}

#[test]
fn equal_names_in_two_packages_are_two_types() {
    // The same pins the other way round, on a land pattern of its own.
    let chip = |first: &str, second: &str, name: &str| {
        format!(
            "package \"1.0.0\"\npart Chip {{\nclass logic\npin 1 {first}\npin 2 {second}\nsource {{ mpn \"{name}\" }}
             footprint \"{name}\" {{ pad 1 rect 1mm x 1mm at 0mm 0mm; pad 2 rect 1mm x 1mm at 2mm 0mm }}\n}}\n"
        )
    };
    let (vcc, gnd) = ("VCC power-in operating 1.8V..5.5V", "GND ground");
    let around = "package \"1.0.0\"\nuse my/two\nmodule Around {\nport vcc 3.3V\nport gnd ground
        chip: Chip\nchip.VCC -- vcc\nchip.GND -- gnd\n}\n";
    let packages = [("my/one", chip(vcc, gnd, "ONE")), ("my/two", chip(gnd, vcc, "TWO")), ("my/around", around.to_string())];
    let source = "use my/one\nuse my/around\ndevice T {\nnet V3 3.3V\nnet GND ground\na: Chip\na.VCC -- V3\na.GND -- GND
        b: Around\nb.vcc -- V3\nb.gnd -- GND\n}";
    let c = run_with(&packages, source);
    let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    for (path, name) in [("a", "ONE"), ("b.chip", "TWO")] {
        let part = d.part_by_path(path).unwrap();
        assert_eq!((d.parts[part].source.mpn.as_str(), d.footprint(part).name.as_str()), (name, name));
        assert_eq!((d.net_of(part, "VCC"), d.net_of(part, "GND")), (d.net_by_name("V3"), Some(d.ground)), "{path}");
    }
}

#[test]
fn a_port_may_be_used_before_it_is_declared() {
    let module =
        "module Pair {\nport v 3.3V\nport g ground\na: Probe\nb: Memory\nwire -- b.i2c\nport wire I2C { sda a.SDA; scl a.SCL }\n}\n";
    let d = design(&format!("{HEAD}{module}device T {{\nnet V3 3.3V\nnet GND ground\np: Pair\np.v -- V3\np.g -- GND\n}}"));
    let (a, b) = (d.part_by_path("p.a").unwrap(), d.part_by_path("p.b").unwrap());
    assert!(d.net_of(a, "SDA").is_some() && d.net_of(a, "SDA") == d.net_of(b, "SDA"));
}

#[test]
fn an_argument_is_given_once() {
    assert!(error(&device("f: Filter(10uF, cut: 4.7uF)\nGND -- f.gnd"), "E031").starts_with("`cut` is given twice"));
    assert!(error(&device("V3 -- r: Res(1k, value: 2.2k) -- GND"), "E031").starts_with("`value` is given twice"));
}

#[test]
fn a_type_without_parameters_says_so() {
    let module = "module Plain {\nport a\nport b\na -- r: Res(1k) -- b\n}\n";
    for given in ["limit: 1A", "1A"] {
        let source = format!("{module}{}", device(&format!("m: Plain({given})\nm.a -- V3\nm.b -- GND")));
        assert_eq!(error(&source, "E031"), "module Plain takes no arguments; write `Plain` alone");
        assert_eq!(
            error(&device(&format!("mcu: Tiny({given})\nV3 -- mcu.VDD\nGND -- mcu.VSS")), "E031"),
            "Tiny takes no arguments; write `Tiny` alone"
        );
    }
}

/// Names of pins come from datasheets and look as they like, even like numbers.
#[test]
fn a_name_is_a_name() {
    let part = |pin: &str| {
        format!(
            "part Buffer {{\nclass logic\n\
             pin 01 {pin} input supply 3V3 vih 0.7 vil 0.3\npin 1B 4A output supply 3V3\npin 1k 3V3 power-in\npin 0x4 2G2 ground\n\
             pin 5 \"D+\" bidir supply 3V3 vih 0.7 vil 0.3\n\
             port i2c I2C {{ sda {pin}; scl 4A }}\nthrough {pin} 4A\nneed pull-up {pin} 10k\n\
             model {{ resistor r {pin} 4A ohms 1k; resistor s \"D+\" 2G2 ohms 1k }}\n\
             footprint \"F\" {{ pad 01 rect 1mm x 1mm at 0mm 0mm; pad 1B rect 1mm x 1mm at 2mm 0mm; pad 1k rect 1mm x 1mm at 4mm 0mm\n\
             pad 0x4 rect 1mm x 1mm at 6mm 0mm; pad 5 rect 1mm x 1mm at 8mm 0mm }}\n}}\n"
        )
    };
    let uses = |pin: &str| {
        device(&format!("b: Buffer\nV3 -- b.3V3\nb.2G2 -- GND\nb.{pin} -- r: Res(1k) -- V3\nb.4A -- V3\nb.\"D+\" -- q: Res(1k) -- GND"))
    };
    for pin in ["1B", "2k", "3V", "4Y", "1kk", "1e", "5"] {
        let d = design(&format!("{}{}", part(pin), uses(pin)));
        let b = &d.parts[d.part_by_path("b").unwrap()];
        let def = &d.defs[b.def];
        let names: Vec<(&str, &str)> = def.pins.iter().map(|p| (p.pads[0].as_str(), p.name.as_str())).collect();
        assert_eq!(names, [("01", pin), ("1B", "4A"), ("1k", "3V3"), ("0x4", "2G2"), ("5", "D+")]);
        assert!(b.pins.iter().all(Option::is_some), "{pin}");
        assert_eq!((def.through, def.ports[0].roles.len()), (Some((0, 1)), 2));
    }
    let fixed = "part Chip {\nclass mcu\npin 1 1B bidir vih 2V vil 1V\npin 2 3V3 bidir vih 2V vil 1V\n\
                 function in pin { map 1B; map 3V3 }\nfootprint \"F\" { dual 2 pitch 1mm span 2mm pad 1mm x 1mm }\n}\n";
    for pin in ["1B", "3V3"] {
        let d = design(&format!("{fixed}{}", device(&format!("u: Chip\nu.in(key, pin: {pin}) -- r: Res(1k) -- V3"))));
        assert_eq!(d.pin_path(PinRef { part: d.functions[0].part, pin: d.functions[0].pins[0].1 }), format!("u.{pin}"));
    }
    // Elsewhere it is a number, and a wrong one is a mistake.
    let e = error(&device("V3 -- r: Res(1kk) -- GND"), "L003");
    assert!(e.starts_with("`kk` is not a unit"), "{e}");
}

/// Everything that names a pin would complain about one that could not be read.
#[test]
fn a_mistake_in_a_pin_is_told_once() {
    let part = "part Two {\nclass logic\npin 1 A sideways\npin 2 B ground\nport i2c I2C { sda A; scl B }\nthrough A B\n\
                model { resistor r A B ohms 1k }\nneed access A\nfootprint \"F\" { dual 2 pitch 1mm span 2mm pad 1mm x 1mm }\n}\n";
    let e = error(&format!("{part}{}", device("t: Two\nV3 -- t.A\nt.i2c.scl -- GND\nboard { place t.A near t }")), "E021");
    assert!(e.starts_with("a pin needs a kind"), "{e}");
    let dotted = "part Dot {\nclass logic\npin 1 \"A.B\" ground\nfootprint \"F\" { pad 1 rect 1mm x 1mm at 0mm 0mm }\n}\n";
    assert!(error(&format!("{dotted}{}", device("t: Dot")), "E021").contains("cannot be called"));
}

#[test]
fn module_parameters_reach_everywhere() {
    let d = design(&device("f: Lamp(\"glow\", reach: 7mm)\nGND -- f.gnd\nf.chip.VDD -- V3"));
    let (chip, r) = (d.part_by_path("f.chip").unwrap(), d.part_by_path("f.r").unwrap());
    assert_eq!(d.functions[0].label, "glow");
    assert!(d.parts[r].hints.contains(&PlacementHint::Near { part: chip, pin: None, within_mm: 7.0 }));
    let same = "module M {\nparam r resistance 1k\nport a\nport b\na -- r: Res(r) -- b\n}\n";
    assert!(error(&format!("{same}{}", device("m: M\nm.a -- V3\nm.b -- GND")), "E041").starts_with("`r` is a parameter of M"));
}

#[test]
fn places_and_texts_may_name_what_inference_adds() {
    let d = design(&device(&format!(
        "{MCU} board {{ place mcu.c_vdd near mcu.VDD within 1mm; place tp.v3 at 3mm 4mm
         text \"3V3\" near tp.v3; text \"rev A\" at 10mm 2mm rot 90deg; test-points auto }}"
    )));
    let (mcu, tp) = (d.part_by_path("mcu").unwrap(), d.part_by_path("tp.v3").unwrap());
    let c = &d.parts[d.part_by_path("mcu.c_vdd").unwrap()];
    assert!(c.hints.contains(&PlacementHint::Near { part: mcu, pin: Some(0), within_mm: 1.0 }), "{:?}", c.hints);
    assert!(d.parts[tp].hints.contains(&PlacementHint::At { x_mm: 3.0, y_mm: 4.0, rot_deg: 0.0 }));
    let texts: Vec<(&str, &TextPlace)> = d.board.texts.iter().map(|t| (t.text.as_str(), &t.place)).collect();
    assert_eq!(
        texts,
        [("3V3", &TextPlace::Near { part: tp, pin: None }), ("rev A", &TextPlace::At { x_mm: 10.0, y_mm: 2.0, rot_deg: 90.0 })]
    );
    let e = error(&device(&format!("{MCU} board {{ place mcu.c_vd bottom }}")), "E040");
    assert!(e.contains("did you mean `mcu.c_vdd`?"), "{e}");
    let twice = "board { place r at 1mm 2mm; place r edge left }";
    assert!(error(&device(&format!("V3 -- r: Res(1k) -- GND\n{twice}")), "E041").starts_with("r already has its place"));
}

/// A connector that belongs a fixed way from another one, whatever is said first, also inside a
/// module that is turned as a whole.
/// What somebody tried first who had only the documents.
#[test]
fn messages_that_say_how_to_write_it() {
    let said = |body: &str| {
        let c = run(&device(body));
        let d = c.diags.0.iter().find(|d| d.is_error()).unwrap();
        format!("{} {}; {}", d.code, d.message, d.help.as_deref().unwrap_or(""))
    };
    let two = "V3 -- r: Res(1k) -- GND\nboard { place r at 1mm 2mm bottom }";
    assert_eq!(
        said(two),
        "E021 `at` and `bottom` do not go into one statement; each of them is a `place` of its own: `place x at ..; place x bottom`"
    );
    let apart = design(&device("V3 -- r: Res(1k) -- GND\nboard { place r at 1mm 2mm; place r bottom }"));
    assert_eq!(apart.parts[apart.part_by_path("r").unwrap()].hints.len(), 2);
    let named = said(&format!("{MCU}net LAMP\nV3 -- r: Res(1k) -- LAMP\nmcu.out(lamp) -- s: Res(1k) -- GND"));
    assert!(named.starts_with("E041 ") && named.contains("small and capital letters count as the same"), "{named}");
}

/// `fill` puts a file of the project into a memory. Whether the memory then holds it, the tests of the packages ask.
#[test]
fn a_memory_that_is_filled() {
    use nihilo_ir::Action;
    let part = "package \"1.0.0\"\npart Holds { class other; pin 1 A passive; pin 2 B passive; through A B; behavior \"holds.c\" { symbol holds }\n\
                footprint \"H\" { pad 1 circle 1mm x 1mm at 0mm 0mm; pad 2 circle 1mm x 1mm at 2mm 0mm } }\n";
    let source = format!("use test/holds\n{}", device("V3 -- r: Res(1k) -- GND\nV3 -- mem: Holds -- GND"));
    let with = |step: &str| {
        let mut p = Project::detached();
        p.registry = Registry::default();
        p.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
        let files = [("package.nhl", part), ("holds.c", "const nh_model holds = { .console = fill };")];
        let files = files.into_iter().map(|(name, text)| (name.to_string(), text.as_bytes().to_vec().into())).collect();
        p.registry.insert(Package { path: "test/holds".into(), files });
        p.overlay.insert("hw/main.nhl".into(), format!("{source}\nscenario s for 1s {{ {step} }}"));
        p.overlay.insert("test/holds.bin".into(), "\u{1}yeast".into());
        compile(&p)
    };
    let error = |step: &str| {
        let c = with(step);
        let all: Vec<String> = c.diags.0.iter().filter(|d| d.is_error()).map(|d| format!("{} {}", d.code, d.message)).collect();
        all.join("; ")
    };
    assert_eq!(error("at 0s fill mem \"test/holds.bin\""), "");
    let good = with("at 0s fill mem \"test/holds.bin\"").design.unwrap();
    assert!(matches!(&good.scenarios[0].steps[0].action, Action::Send { bytes, .. } if bytes == b"\x01yeast"));
    assert!(error("fill r \"test/holds.bin\"").starts_with("E021 "));
    assert!(error("at 0s { fill mem \"other.bin\" }").starts_with("T001 cannot read other.bin"));
    assert_eq!(error("fill mem \"../other.bin\""), "T001 ../other.bin is not in the project");
    assert!(error("fill mem 5").starts_with("E021 "));
}

/// A picture that a display is compared with is read once, and travels with the promise.
#[test]
fn a_picture_that_a_display_shows() {
    let dir = std::env::temp_dir().join(format!("nihilo-pictures-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("test")).unwrap();
    let write = |name: &str, color: png::ColorType, depth: png::BitDepth, palette: Option<Vec<u8>>, data: &[u8]| {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, 2, 2);
        e.set_color(color);
        e.set_depth(depth);
        palette.into_iter().for_each(|p| e.set_palette(p));
        e.write_header().unwrap().write_image_data(data).unwrap();
        std::fs::write(dir.join("test").join(name), out).unwrap();
    };
    use png::{BitDepth::*, ColorType::*};
    write("grey.png", Grayscale, Eight, None, &[255, 0, 127, 128]);
    // As the program for this writes them that knows that two colours are enough: a bit for each point, rows begin anew.
    write("bits.png", Indexed, One, Some(vec![0, 0, 0, 255, 255, 255]), &[0b1000_0000, 0b0100_0000]);
    write("red.png", Rgb, Eight, None, &[255, 0, 0, 0, 255, 0, 0, 0, 255, 9, 9, 9]);
    write("solid.png", Rgba, Eight, None, &[255; 16]);
    write("glass.png", Rgba, Eight, None, &[[255; 15].as_slice(), &[254]].concat());
    std::fs::write(dir.join("test/text.png"), "no picture").unwrap();
    let good = std::fs::read(dir.join("test/red.png")).unwrap();
    std::fs::write(dir.join("test/half.png"), &good[..good.len() / 2]).unwrap();

    // Three times as large, a point that is off in the second, and one row too many.
    let enlarged = |name: &str, height: u32, spot: Option<usize>| {
        let mut all: Vec<u8> = (0..height as usize * 6).map(|i| if i / 6 / 3 % 2 == i % 6 / 3 { 255 } else { 0 }).collect();
        spot.into_iter().for_each(|i| all[i] = 9);
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, 6, height);
        e.set_color(Grayscale);
        e.write_header().unwrap().write_image_data(&all).unwrap();
        std::fs::write(dir.join("test").join(name), out).unwrap();
    };
    enlarged("large.png", 6, None);
    enlarged("spot.png", 6, Some(7));
    enlarged("high.png", 9, None);

    let source =
        device("oled: Panel\nV3 -- oled.VDD\nGND -- oled.VSS\nsign: Sign\nV3 -- sign.VDD\nGND -- sign.VSS\nV3 -- r: Res(1k) -- GND");
    let with = |line: &str| {
        let mut p = Project::detached();
        p.registry = Registry::default();
        p.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
        p.root = dir.clone();
        p.overlay.insert("hw/main.nhl".into(), format!("{source}\nscenario s for 5s {{ {line} }}"));
        compile(&p)
    };
    let check = |line: &str| {
        let c = with(line);
        assert!(!c.diags.has_errors(), "{line}: {:?}", c.diags);
        c.design.unwrap().scenarios[0].expects[0].clone()
    };
    let e = check("expect oled shows \"test/grey.png\" by 3s");
    assert_eq!(e.text, "expect oled shows \"test/grey.png\" by 3s");
    let Expectation::Shows { picture, differ, from: 0.0, by: Some(3.0), .. } = e.check else { panic!("{e:?}") };
    assert_eq!((picture.file.as_str(), picture.width, picture.height, picture.lit()), ("test/grey.png", 2, 2, 2));
    assert!(differ.contains(0.0) && !differ.contains(1.0));
    let of = |file: &str| match check(&format!("expect oled shows \"test/{file}\" from 1s")).check {
        Expectation::ShowsThroughout { picture, from: 1.0, to: 5.0, .. } => picture,
        other => panic!("{other:?}"),
    };
    assert_eq!(nihilo_ir::base64::decode(&of("red.png").pixels).unwrap(), [255, 0, 0, 0, 255, 0, 0, 0, 255, 9, 9, 9]);
    assert_eq!((of("bits.png").lit(), of("solid.png").lit()), (2, 4));
    // Where the package says how many points there are a picture may be an enlargement, as `nihilo sim` writes them, and nothing else.
    let Expectation::Shows { picture, .. } = check("expect sign shows \"test/large.png\" by 3s").check else { panic!() };
    assert_eq!((picture.width, picture.height, picture.lit()), (2, 2, 2));
    assert_eq!(nihilo_ir::base64::decode(&picture.pixels).unwrap(), [[255; 3], [0; 3], [0; 3], [255; 3]].concat());
    assert_eq!(of("large.png").width, 6);
    // Each of the three colours is as bright as any.
    assert_eq!(of("red.png").lit(), 3);
    assert!(
        matches!(check("expect oled shows \"test/red.png\" ..20").check, Expectation::Shows { differ, by: None, .. } if differ.max == 20.0)
    );

    let error = |line: &str| {
        let c = with(line);
        let all: Vec<String> = c.diags.0.iter().filter(|d| d.is_error()).map(|d| format!("{} {}", d.code, d.message)).collect();
        all.join("; ")
    };
    assert_eq!(
        error("expect oled shows \"test/no.png\""),
        format!("T001 {}", "cannot read test/no.png: No such file or directory (os error 2)")
    );
    assert!(error("expect oled shows \"test/text.png\"").starts_with("E072 test/text.png is no picture"));
    assert!(error("expect oled shows \"test/half.png\"").ends_with("it is damaged"));
    assert!(error("expect sign shows \"test/spot.png\"").ends_with("it is 3 times as large as the display, and no plain enlargement"));
    assert!(error("expect sign shows \"test/high.png\"").ends_with("it has 6 x 9 points, and the display 2 x 2"));
    assert!(error("expect oled shows \"test/glass.png\"").ends_with("transparent"));
    assert!(error("expect r shows \"test/red.png\"").starts_with("E021 "));
    assert!(error("expect oled shows red").starts_with("E021 "));
    assert!(error("expect oled shows \"test/red.png\" 5..").starts_with("E070 a display that shows just this picture"));
    // So many may differ that one that is dark will do.
    assert!(error("expect oled shows \"test/red.png\" ..3 by 3s").starts_with("E070 everything is dark at the start"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn places_from_another_part() {
    let parts = "V3 -- a: Res(1k) -- GND\nV3 -- b: Res(1k) -- GND\nV3 -- c: Res(1k) -- GND\n";
    let at = |d: &Design, path: &str| {
        let at = |h: &PlacementHint| if let PlacementHint::At { x_mm, y_mm, rot_deg } = h { Some([*x_mm, *y_mm, *rot_deg]) } else { None };
        d.parts[d.part_by_path(path).unwrap()].hints.iter().find_map(at).unwrap()
    };
    let near = |is: [f64; 3], wanted: [f64; 3]| assert!(is.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-9), "{is:?} {wanted:?}");
    let d = design(&device(&format!(
        "{parts} board {{ place c at 1mm 0mm rot 300deg from b; place b at 0mm -5mm rot 45deg from a; place a at 20mm 20mm rot 90deg }}"
    )));
    near(at(&d, "b"), [25.0, 20.0, 135.0]);
    near(at(&d, "c"), [25.0 - 0.5f64.sqrt(), 20.0 + 0.5f64.sqrt(), 75.0]);

    let module = "module Two {\nport a\nport b\na -- x: Res(1k) -- b\na -- y: Res(1k) -- b\nlayout { place y at 0mm -5mm from x }\n}\n";
    let two = |place: &str| format!("{module}{}", device(&format!("t: Two\nt.a -- V3\nt.b -- GND\nboard {{ {place} }}")));
    near(at(&design(&two("place t.x at 10mm 20mm")), "t.y"), [10.0, 15.0, 0.0]);

    for (place, about) in
        [("place t.x edge left", "t.x has no place yet"), ("place t.x bottom; place t.x at 10mm 20mm", "t.x is on the solder side")]
    {
        assert!(error(&two(place), "E021").starts_with(about), "{place}");
    }
}

/// Parts inside modules and those that inference adds.
#[test]
fn other_values_for_parts_that_are_declared_elsewhere() {
    let modules = "module Half {\nport a\nport b\na -- r: Res(1k) -- b\n}\nmodule Whole {\nport a\nport b\nx: Half\ny: Half\n\
                   a -- x.a\nx.b -- y.a\ny.b -- b\nvalue y.r 2.2k\n}\n";
    let two = "m: Whole\nn: Whole\nm.a -- V3\nm.b -- GND\nn.a -- V3\nn.b -- GND\n";
    let with = |more: &str| format!("{modules}{}", device(&format!("{two}{MCU}{more}")));
    // The device has the last word, and only about the part that it names.
    let d = design(&with("value m.x.r 4.7k\nvalue n.y.r 10k\nvalue mcu.c_vdd 10uF"));
    let value = |path: &str| d.parts[d.part_by_path(path).unwrap()].value.unwrap().value;
    assert_eq!(["m.x.r", "m.y.r", "n.x.r", "n.y.r", "mcu.c_vdd"].map(value), [4.7e3, 2.2e3, 1e3, 10e3, 1e-5]);
    assert_eq!(d.parts[d.part_by_path("n.y.r").unwrap()].source.mpn, "R-10K");
    let note = d.notes.iter().find(|n| n.subject == ["mcu.c_vdd"]).unwrap();
    assert_eq!(note.message, "added 100nF from mcu.VDD to ground; the source makes it 10uF");

    for (more, code, about) in [
        ("value m.x.r 1.5k", "E032", "the nearest stocked values are 1kΩ and 2.2kΩ"),
        ("value m.x.r 1uF", "E021", "resistance"),
        ("value m.x.q 1k", "E040", "did you mean `m.x.r`?"),
        ("value m.x 1k", "E040", "is a module, not a part"),
        ("value mcu.VDD 1k", "E021", "a part, not a pin"),
        ("V3 -- own: Res(1k) -- GND\nvalue own 2.2k", "E041", "where it is declared"),
        ("value m.x.r 2.2k\nvalue m.x.r 4.7k", "E041", "the value of m.x.r is given twice"),
        ("value mcu.c_vd 10uF", "E040", "did you mean `mcu.c_vdd`?"),
    ] {
        let e = error(&with(more), code);
        assert!(e.contains(about), "{more}: {e}");
    }
    // Said where the new value stands, not in the module.
    let c = run(&with("value m.x.r 1.5k"));
    assert_eq!(c.diags.0.iter().find(|d| d.is_error()).unwrap().span.as_ref().unwrap().line as usize, with("").lines().count() - 1);
}

#[test]
fn an_unplaced_capacitor_is_offered() {
    let c = run(&device(&format!("{MCU} V3 -- bulk: Cap(100nF) -- GND")));
    let note = c.diags.0.iter().find(|d| d.code == "I001").unwrap();
    assert!(note.help.as_deref().unwrap().ends_with("to use bulk for this, write `place bulk near mcu.VDD` in `board`"));
    // Placed without a distance it gets the one the pin demands.
    let d = design(&device(&format!("{MCU} V3 -- c: Cap(100nF) {{ near mcu.VDD }} -- GND")));
    let c = &d.parts[d.part_by_path("c").unwrap()];
    assert!(matches!(c.hints[..], [PlacementHint::Near { within_mm: 2.0, .. }]), "{:?}", c.hints);
    assert!(d.part_by_path("mcu.c_vdd").is_none());
}

/// An amplifier with one supply has its lower pin on ground: a capacitor from there to ground would be one of a net to itself.
#[test]
fn a_supply_pin_on_ground_gets_no_capacitor() {
    let package = "package \"1.0.0\"\nbrief \"t\"\npart Amp {\nclass logic\nbrief \"t\"\npin 1 VEE power-in operating -18V..0V\n\
         pin 2 VCC power-in operating 3V..18V\nneed decoupling VCC 100nF within 5mm\nneed decoupling VEE 100nF within 5mm\n\
         source { mpn \"A-1\"; cpl 0deg; maker \"t\"; lcsc \"C1\"; price 0.01USD; as-of \"2026-07-28\" }\n\
         footprint \"d\" { dual 2 pitch 0.8mm span 1.4mm pad 0.5mm x 0.3mm }\n}\n";
    let made = |vee: &str| {
        let source =
            device("V5 -- a.VCC\nnet VN -5V\na: Amp\nN -- a.VEE").replace("N -- a.VEE", vee).replace(HEAD, &format!("{HEAD}use a/amp\n"));
        let c = run_with(&[("a/amp", package.into())], &source);
        let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
        (d.part_by_path("a.c_vcc").is_some(), d.part_by_path("a.c_vee").is_some())
    };
    assert_eq!(made("GND -- a.VEE"), (true, false));
    assert_eq!(made("VN -- a.VEE"), (true, true));
}

/// 10 nF are not on the line of the assembler, 100 nF are: where both are wanted, one kind is bought. With the real catalog.
#[test]
fn a_capacitor_is_like_the_others() {
    let made = |vdd: &str, avdd: &str, more: &str| {
        let mut project = Project::detached();
        let source = format!(
            "part Chip {{\nclass logic\npin 1 VDD power-in operating 3V..3.6V\npin 2 AVDD power-in operating 3V..3.6V\npin 3 4 VSS ground\n\
             need decoupling VDD {vdd} within 3mm\nneed decoupling AVDD {avdd} within 3mm\n\
             footprint \"dfn4\" {{ dual 4 pitch 0.8mm span 1.4mm pad 0.5mm x 0.3mm }}\n}}\n\
             device T {{\nnet V3 3.3V\nnet GND ground\nu: Chip\nV3 -- u.VDD\nV3 -- u.AVDD\nGND -- u.VSS\n{more}\n}}\n"
        );
        project.overlay.insert("hw/main.nhl".into(), source);
        let c = compile(&project);
        let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
        let of = |path: &str| d.parts[d.part_by_path(path).unwrap()].source.mpn.clone();
        let note = c
            .diags
            .0
            .iter()
            .filter(|x| x.code == "I001")
            .map(|x| format!("{}; {}", x.message, x.help.as_deref().unwrap_or("")))
            .collect::<Vec<_>>();
        (of("u.c_vdd"), of("u.c_avdd"), note.join("\n"))
    };
    let (small, usual) = ("CL10B103KB8NNNC", "CC0603KRX7R9BB104");
    let (vdd, avdd, note) = made("100nF", "10nF", "");
    assert_eq!((vdd.as_str(), avdd.as_str()), (usual, usual));
    assert!(
        note.contains("added 100nF from u.AVDD") && note.contains("10nF would do") && note.contains("u.c_vdd is on the board already"),
        "{note}"
    );
    // Nothing is gained where the board has it anyway, and nothing is there to be like where all others are much larger.
    let (_, avdd, note) = made("100nF", "10nF", "net S\nV3 -- r: Res(1k) -- S -- c: Cap(10nF) -- GND");
    assert!(avdd == small && !note.contains("would do"), "{avdd} {note}");
    assert_eq!(made("1uF", "10nF", "").1, small);
    // Too much would be worse than a feeder.
    assert_eq!(made("100nF", "10nF at-most 22nF", "").1, small);
}

/// What stands on a hot board has to bear it, so what `limits` allows the board decides which row of a catalog is taken.
#[test]
fn a_hot_board_gets_parts_that_bear_it() {
    let package = "package \"1.0.0\"\nbrief \"t\"\npart Pot {\nclass capacitor\nbrief \"t\"\nparam value capacitance\ncatalog \"pots.csv\"\n\
        pin 1 A passive\npin 2 B passive\nthrough A B\nrating { ambient ambient }\nsource { cpl 0deg }\n\
        footprint \"P\" { pad 1 rect 1mm x 1mm at -1mm 0mm; pad 2 rect 1mm x 1mm at 1mm 0mm }\nbody 2mm x 1mm x 1mm\n}\n";
    let rows = "value,ambient,maker,mpn,usd,basic\n1uF,-55C..85C,M,COOL,0.01,1\n1uF,-55C..125C,M,WARM,0.05,0\n";
    let made = |limits: &str| {
        let mut project = Project::detached();
        project.registry = Registry::default();
        project.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
        let files = [("package.nhl", package), ("pots.csv", rows)];
        let files = files.into_iter().map(|(name, text)| (name.to_string(), text.as_bytes().to_vec().into())).collect();
        project.registry.insert(Package { path: "hot/pot".into(), files });
        let source = format!("use hot/pot\n{}", device(&format!("{MCU}V3 -- c: Pot(1uF) -- GND\n{limits}")));
        project.overlay.insert("hw/main.nhl".into(), source);
        let c = compile(&project);
        let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
        d.parts[d.part_by_path("c").unwrap()].source.mpn.clone()
    };
    assert_eq!(made(""), "COOL");
    assert_eq!(made("limits { ambient 0C..70C }"), "WARM");
    assert_eq!(made("limits { board-temperature 120C }"), "WARM");
    // Who wants the board cooler than the air warms it does not get less for it.
    assert_eq!(made("limits { ambient 0C..70C; board-temperature 60C }"), "WARM");
    assert_eq!(made("limits { ambient 0C..40C; board-temperature 80C }"), "COOL");
}

/// The protector of a cell has the minus of the cell for its ground, a chip behind a shunt the far side of that.
#[test]
fn a_capacitor_goes_to_the_ground_of_its_chip() {
    let mcu = "net low\nmcu: Tiny\nmcu.VDD -- V3\nmcu.VSS -- low\nlow -- shunt: Res(1k) -- GND\n";
    let d = design(&device(mcu));
    let c = &d.parts[d.part_by_path("mcu.c_vdd").unwrap()];
    let ends: Vec<&str> = c.pins.iter().map(|n| d.nets[n.unwrap()].name.as_str()).collect();
    assert_eq!(ends, ["V3", "low"]);
    // One that goes there counts, one to the ground of the device does not.
    let own = |end: &str| design(&device(&format!("{mcu}V3 -- c: Cap(100nF) {{ near mcu.VDD }} -- {end}")));
    assert!(own("low").part_by_path("mcu.c_vdd").is_none());
    assert!(own("GND").part_by_path("mcu.c_vdd").is_some());
}

#[test]
fn moved_and_shared_pins_are_mentioned() {
    let source = |wires: &str| device(&format!("{MCU} {wires}"));
    let first = run(&source("mcu.out(led) -- r: Res(1k) -- GND"));
    // P0 is taken by hand now, so the lamp has to go elsewhere.
    let second = run_locked(&source("mcu.out(led) -- r: Res(1k) -- GND\nmcu.P0 -- r2: Res(1k) -- GND"), first.lock.clone());
    assert_eq!(warnings(&second), ["E062 out(led) moves from P0 to P1"]);
    // Two sounds get two timers while there are two.
    let two = "mcu.pwm(a) -- r1: Res(1k) -- GND\nmcu.pwm(b) -- r2: Res(1k) -- GND\n";
    assert_eq!(warnings(&run(&source(two))), [""; 0]);
    let three = run(&source(&format!("{two}mcu.pwm(c) -- r3: Res(1k) -- GND")));
    assert_eq!(warnings(&three), [""; 0]);
    let shared: Vec<&Diag> = three.diags.0.iter().filter(|d| d.code == "E063").collect();
    assert_eq!(shared.len(), 1, "{:?}", three.diags.0);
    assert!(shared[0].message.contains("share TIM1, so they have the same frequency"));
    let e = error(&source(&format!("{two}mcu.i2c(bus).sda -- V3\nmcu.out(x) -- r4: Res(1k) -- GND")), "E060");
    assert!(e.starts_with("Tiny is too small: 5 pins needed, 4 are free"), "{e}");
}

#[test]
fn a_bus_is_pulled_to_a_level_everyone_bears() {
    let members = "e: Probe\ne.VDD -- V3\ne.VSS -- GND\nm: Memory\nm.VDD -- V5\nm.VSS -- GND\nmcu.i2c(bus) -- e.i2c\nmcu.i2c(bus) -- m.i2c";
    let e = error(&device(&format!("{MCU} {members}")), "C009");
    assert!(e.contains("m.SDA needs 3.5V for a high level") && e.contains("survives 3.6V"), "{e}");
}

/// An open drain gets its resistor at its own supply, or at that of the one who listens if that one does not bear so much or reads so little.
#[test]
fn a_pull_up_goes_where_all_bear_it() {
    let chip = "package \"1.0.0\"\npart Tells {\nclass logic\npin 1 VDD power-in operating 2.7V..5.5V\npin 2 VSS ground\n\
        pin 4 NC no-connect\npin 3 TELL open-drain supply VDD absolute -0.3V..5.75V max 5mA\nneed pull-up TELL 1k\n\
        footprint \"three\" { dual 4 pitch 1.27mm span 5mm pad 1mm x 0.5mm }\n}";
    let end = |own: &str, listens: &str| {
        let body =
            format!("mcu: Tiny\nmcu.VDD -- {listens}\nmcu.VSS -- GND\nt: Tells\nt.VDD -- {own}\nt.VSS -- GND\nmcu.in(heard) -- t.TELL");
        let c = run_with(&[("chip/tells", chip.into())], &format!("use chip/tells\n{}", device(&body)));
        let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
        let r = &d.parts[d.part_by_path("t.r_tell").unwrap()];
        let ends = r.pins.iter().map(|n| d.nets[n.unwrap()].name.clone());
        ends.filter(|n| n.starts_with('V')).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(end("V5", "V5"), "V5");
    assert_eq!(end("V5", "V3"), "V3");
    // 3.3 V are less than the 3.5 V that the listener asks for.
    assert_eq!(end("V3", "V5"), "V5");
}

#[test]
fn a_divider_counts_as_a_weaker_driver() {
    let source = |top: &str, bottom: &str| {
        device(&format!(
            "mcu: Tiny\nV5 -- mcu.VDD\nGND -- mcu.VSS\nother: Tiny\nV3 -- other.VDD\nGND -- other.VSS
             mcu.out(tell) -- a: Res({top}) -- HALF -- b: Res({bottom}) -- GND\nnet HALF\nother.in(hear) -- HALF"
        ))
    };
    // 5 V * 4.7 / 6.9 = 3.41 V suits an input that reads 2.31 V and bears 3.6 V.
    assert!(design(&source("2.2k", "4.7k")).parts.iter().all(|p| p.inferred.as_deref() != Some("I004")));
    // 5 V * 4.7 / 5.7 = 4.12 V does not.
    let d = design(&source("1k", "4.7k"));
    assert!(d.part_by_path("other.shift_p0").is_some(), "{:?}", paths(&d));
}

#[test]
fn a_function_gets_a_pin_that_bears_what_it_hears() {
    let chip = "package \"1.0.0\"\npart Duo {\nclass mcu\ncell weak { supply VDD; over-supply 0.3V }\ncell strong { supply VDD; absolute -0.3V..5.5V }
        pin 1 VDD power-in operating 2.7V..5.5V\npin 2 VSS ground\npin 3 P0 bidir cell weak\npin 4 P1 bidir cell strong
        function in pin { map P0; map P1 }\nfunction adc in { map P0 ADC1 channel 0; map P1 ADC1 channel 1 }
        footprint \"so4\" { dual 4 pitch 1.27mm span 5mm pad 1.5mm x 0.6mm }\n}\n";
    let pin = |wires: &str| {
        let source = format!(
            "{HEAD}use my/chip\ndevice T {{\nnet V3 3.3V\nnet V5 5V\nnet GND ground\nnet X\nu: Duo\nV3 -- u.VDD\nGND -- u.VSS\n{wires}\nboard {{ test-points none }}\n}}"
        );
        let c = run_with(&[("my/chip", chip.into())], &source);
        let d = c.design.unwrap_or_else(|| panic!("{wires}: {:#?}", c.diags.0));
        let u = d.part_by_path("u").unwrap();
        (2..4).filter(|p| d.parts[u].pins[*p].is_some()).map(|p| d.def(u).pins[p].name.clone()).collect::<Vec<_>>().join(" ")
    };
    assert_eq!(pin("u.in(hear) -- V3"), "P0");
    assert_eq!(pin("u.in(hear) -- V5"), "P1");
    assert_eq!(pin("u.adc(hear) -- V5"), "P1");
    assert_eq!(pin("V5 -- r: Res(10k) -- X -- u.in(hear)"), "P1");
    // 4.1 V and 2.5 V.
    assert_eq!(pin("V5 -- r: Res(2.2k) -- X -- s: Res(10k) -- GND\nX -- u.adc(hear)"), "P1");
    assert_eq!(pin("V5 -- r: Res(10k) -- X -- s: Res(10k) -- GND\nX -- u.adc(hear)"), "P0");
}

#[test]
fn a_label_and_a_net_of_one_name_are_one_wire() {
    let source = |wires: &str| device(&format!("{MCU} mcu.out(led) -- r: Res(1k) -- GND\n{wires}"));
    for name in ["LED", "led"] {
        let e = error(&source(&format!("net {name}\n{name} -- r2: Res(1k) -- GND")), "E041");
        assert!(e.contains(&format!("the function `led` and the net {name} have one name")), "{e}");
        design(&source(&format!("net {name}\n{name} -- mcu.out(led)")));
    }
}

/// What a charger offers is what it says on CC, and nobody offers anything in between.
#[test]
fn a_usb_source_offers_what_the_standard_knows() {
    let source = |args: &str| {
        let body =
            format!("net V 5V\nnet G ground\nV -- r: Res(1k) -- G\nharness {{ h: UsbHost{args}\nh.cable.vbus -- V\nh.cable.gnd -- G }}");
        format!("use world/usb-host\ndevice D {{\n{body}\n}}\n")
    };
    let shipped = |text: String| {
        let mut p = Project::detached();
        p.overlay.insert("hw/main.nhl".into(), text);
        compile(&p)
    };
    for (args, ohms) in [("", 22e3), ("(500mA)", 56e3), ("(1.5A)", 22e3), ("(offers: 3A)", 10e3)] {
        let c = shipped(source(args));
        assert!(!c.diags.has_errors(), "{:#?}", c.diags.0);
        let d = c.design.unwrap();
        let host = &d.parts[d.part_by_path("h").unwrap()];
        let pulls = host.elements.iter().filter(|e| e.name.starts_with("rp")).map(|e| e.params["ohms"]).collect::<Vec<_>>();
        assert_eq!(pulls, [ohms; 2], "{args}");
    }
    let c = shipped(source("(2A)"));
    let wrong = c.diags.0.iter().find(|d| d.is_error()).unwrap();
    assert_eq!((wrong.code.as_str(), wrong.message.as_str()), ("E032", "no UsbHost in the catalog with offers 2A"));
    assert!(wrong.help.as_ref().is_some_and(|h| h.contains("1.5A") && h.contains("3A")), "{wrong:?}");
}

/// Two cables for one socket: the one that the source names first is in, whatever it is called, and one that has a socket of its own is in too.
#[test]
fn a_socket_takes_one_cable() {
    let source = "use connector/usb-c, world/usb-host
device D {
    net G ground
    j: UsbC
    k: UsbC
    harness {
        host: UsbHost
        host.cable.vbus -- j.VBUS
        host.cable.gnd -- G
        fair: UsbHost
        fair.cable.vbus -- j.VBUS
        fair.cable.gnd -- G
        other: UsbHost
        other.cable.vbus -- k.VBUS
        other.cable.gnd -- G
    }
}
";
    let mut p = Project::detached();
    p.overlay.insert("hw/main.nhl".into(), source.into());
    let c = compile(&p);
    let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    let is_in = |part: &str| d.def(d.part_by_path(part).unwrap()).stimuli.iter().find(|s| s.name == "connected").unwrap().default.value;
    assert_eq!(["host", "fair", "other"].map(is_in), [1.0, 0.0, 1.0]);
}

/// Start-up code is written before anybody has named the chip.
#[test]
fn a_chip_finds_its_own_parameters() {
    let chip = "    param crystal frequency 0Hz
    behavior \"chip.c\" { symbol chip; supply VDD on 2V off 1V }
    mcu { isa rv32ec; flash 16KiB at 0x0; ram 2KiB at 0x20000000; startup \"chip.c\"; linker-script \"chip.ld\"; include \".\" }
";
    let brain = BUSES.replace("    pin 1 VDD", &format!("{chip}    pin 1 VDD"));
    for name in ["brain", "chip"] {
        let head = format!("{HEAD}use test/buses\n");
        let body = format!("{name}: Brain(8MHz)\nV3 -- {name}.VDD\nGND -- {name}.VSS");
        let c = run_with(&[("test/buses", brain.clone())], &device(&body).replace(HEAD, &head));
        let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
        let chip = d.part_by_path(name).unwrap();
        let told: Vec<_> = d.defines(chip).into_iter().filter(|m| m.name.ends_with("CRYSTAL_HERTZ")).map(|m| (m.name, m.value)).collect();
        let macros = d.value_macros(chip);
        let mut wanted = vec![(format!("{}_CRYSTAL_HERTZ", name.to_uppercase()), "8000000".to_string())];
        if name != "chip" {
            wanted.push(("CHIP_CRYSTAL_HERTZ".into(), "8000000".into()));
        }
        assert_eq!(told, wanted);
        assert!(told.iter().all(|(name, _)| macros.contains(name)), "{macros:?}");
    }
    // Of two, each finds itself under this name and both under their own.
    let one = |name: &str, hertz: &str| format!("{name}: Brain({hertz})\nV3 -- {name}.VDD\nGND -- {name}.VSS\n");
    let two = device(&(one("near", "8MHz") + &one("far", "16MHz"))).replace(HEAD, &format!("{HEAD}use test/buses\n"));
    let c = run_with(&[("test/buses", brain)], &two);
    let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    for (name, hertz) in [("near", "8000000"), ("far", "16000000")] {
        let mut told: Vec<_> = d.defines(d.part_by_path(name).unwrap()).into_iter().map(|m| (m.name, m.value)).collect();
        told.retain(|(name, _)| name.ends_with("CRYSTAL_HERTZ"));
        told.sort();
        let wanted = [("CHIP", hertz), ("FAR", "16000000"), ("NEAR", "8000000")];
        assert_eq!(told, wanted.map(|(who, v)| (format!("{who}_CRYSTAL_HERTZ"), v.to_string())));
    }
}

/// What the source says about a part of the device need not be said again in C.
#[test]
fn firmware_is_told_the_parameters() {
    let part = |params: &str| {
        format!(
            "part Lens {{\nclass sensor\n{params}\npin 1 A passive\npin 2 B passive\nfootprint \"F\" {{ dual 2 pitch 1mm span 2mm pad 1mm x 1mm }}\n}}\n"
        )
    };
    let told = |params: &str, args: &str| -> Vec<(String, String)> {
        let d = design(&format!("{}{}", part(params), device(&format!("eye: Lens{args}\nV3 -- eye.A\neye.B -- r: Res(1k) -- GND"))));
        // Whoever asks: no controller has functions here.
        let all: Vec<_> = d.defines(0).into_iter().filter(|m| m.name.starts_with("EYE") || m.name.starts_with("R_")).collect();
        let id = d.part_by_path("eye").unwrap();
        for m in all.iter().filter(|m| m.name.starts_with("EYE")) {
            assert!(d.value_macros(id).contains(&m.name), "{}", m.name);
        }
        all.into_iter().map(|m| (m.name, m.value)).collect()
    };
    for (param, macros, value) in [
        ("window ratio 100%", "WINDOW_PPM", "1000000"),
        ("window ratio 0.1%", "WINDOW_PPM", "1000"),
        ("sense resistance 100mohm", "SENSE_MILLIOHMS", "100"),
        ("sense resistance 10k", "SENSE_OHMS", "10000"),
        ("load capacitance 4.7nF", "LOAD_PICOFARADS", "4700"),
        ("coil inductance 4.7uH", "COIL_NANOHENRIES", "4700"),
        ("full-scale voltage 2.048V", "FULL_SCALE_MILLIVOLTS", "2048"),
        ("limit current 500mA", "LIMIT_MICROAMPS", "500000"),
        ("heat power 250mW", "HEAT_MILLIWATTS", "250"),
        ("clock frequency 32.768kHz", "CLOCK_HERTZ", "32768"),
        ("settle time 1.5ms", "SETTLE_MICROSECONDS", "1500"),
        ("height length 2mm", "HEIGHT_MICROMETRES", "2000"),
        ("trip temperature -40C", "TRIP_MILLICELSIUS", "-40000"),
        ("speed baud 9600baud", "SPEED_BAUD", "9600"),
        ("lamps number 12", "LAMPS", "12"),
        ("gain number 2.5", "GAIN_MILLI", "2500"),
        ("gain number -0", "GAIN", "0"),
    ] {
        let expected = [(format!("EYE_{macros}"), value.to_string()), ("R_OHMS".into(), "1000".into())];
        assert_eq!(told(&format!("param {param}"), ""), expected, "{param}");
    }
    let two = "param window ratio 100%\nparam color text red\nparam lamps number";
    let names = |args: &str| told(two, args).into_iter().map(|(n, v)| format!("{n} {v}")).collect::<Vec<_>>();
    assert_eq!(names("(50%, lamps: 3)"), ["EYE_WINDOW_PPM 500000", "EYE_LAMPS 3", "R_OHMS 1000"]);
    let clash = format!("{}{}", part("param a-b number 1\nparam a_b number 2"), device("eye: Lens\nV3 -- eye.A\neye.B -- GND"));
    assert!(error(&clash, "E041").contains("eye a-b 1 and eye a_b 2 would both be BOARD_EYE_A_B"));
    let twice = format!("{}{}", part("param a number 1\nparam a time 2s"), device("V3 -- r: Res(1k) -- GND"));
    assert!(error(&twice, "E041").contains("`param a` is given twice"));
}

#[test]
fn a_hole_stays_clear_of_a_round_corner() {
    let holes = |corner: &str| {
        let c = run(&device(&format!("board {{ size 40mm x 30mm; corner {corner}; screws \"M2.5\" inset 3.5mm }}")));
        c.diags.0.iter().filter(|d| d.code == "C030").map(|d| d.message.clone()).collect::<Vec<_>>()
    };
    // Along the diagonal the edge is 10 - 6.5 * sqrt(2) = 0.81 mm from the middle of the hole.
    assert_eq!(holes("10mm").len(), 4, "{:?}", holes("10mm"));
    // 5 - 1.5 * sqrt(2) = 2.88 mm, the hole takes 1.35 mm.
    assert_eq!(holes("5mm"), [""; 0]);
    assert_eq!(holes("20mm"), ["corners of 20 mm do not fit on a board of 40 x 30 mm"]);
}

#[test]
fn holes_keep_their_distance() {
    let holes = |board: &str| {
        let c = run(&device(&format!("board {{ size 40mm x 30mm; {board} }}")));
        c.diags.0.iter().filter(|d| d.code == "C030").map(|d| d.message.clone()).collect::<Vec<_>>()
    };
    // 2.7 mm wide for M2.5.
    assert_eq!(holes("hole \"M2.5\" at 5mm 5mm; hole \"M2.5\" at 9mm 5mm"), [""; 0]);
    assert_eq!(holes("hole \"M2.5\" at 5mm 5mm; hole \"M2.5\" at 7mm 5mm"), ["the holes at 5, 5 mm and 7, 5 mm run into each other"]);
    assert_eq!(holes("hole \"M2.5\" at 5mm 5mm; hole \"M2.5\" at 7.8mm 5mm"), ["the holes at 5, 5 mm and 7.8, 5 mm are 0.1 mm apart"]);
    assert_eq!(holes("hole \"M2.5\" at 1.85mm 5mm"), [""; 0]);
    assert_eq!(holes("hole \"M2.5\" at 1.6mm 5mm; rules { edge 0.2mm }"), ["the hole at 1.6, 5 mm is 0.25 mm from the edge"]);
    assert_eq!(holes("hole \"M2.5\" at 60mm 5mm"), ["the hole at 60, 5 mm breaks through the edge of the board"]);
}

#[test]
fn heat_sinks_touch_the_board_and_not_each_other() {
    let sinks = |board: &str| {
        let c = run(&device(&format!("board {{ size 40mm x 30mm; {board} }}")));
        let wrong: Vec<String> = c.diags.0.iter().filter(|d| d.severity == Severity::Error).map(|d| d.message.clone()).collect();
        (wrong, c.design.map(|d| d.board.heatsinks))
    };
    let (wrong, found) = sinks("heatsink bottom 20mm x 10mm at 10mm 15mm 4C/W through 0.5C/W with 8W weighs 100g of aluminium");
    let expected = HeatSink {
        side: Face::Bottom,
        x_mm: 10.0,
        y_mm: 15.0,
        width_mm: 20.0,
        height_mm: 10.0,
        to_air: 4.0,
        through: 0.5,
        gap: None,
        watts: 8.0,
        stores: 89.7,
    };
    assert_eq!((wrong, found), (vec![], Some(vec![expected])));
    let gap = |text: &str| sinks(&format!("heatsink bottom 20mm x 10mm at 10mm 15mm 4C/W {text}")).1.map(|s| (s[0].through, s[0].gap));
    let spacers = Some(Spacers { across_mm: 5.5, conductivity: 120.0 });
    assert_eq!(gap("gap 3mm"), Some((0.0, Some(Gap { mm: 3.0, spacers: None }))));
    assert_eq!(gap("gap 3mm on brass spacers 5.5mm with 7W"), Some((0.0, Some(Gap { mm: 3.0, spacers }))));
    let two = |side: &str, x: u32| {
        format!("heatsink bottom 10mm x 10mm at 10mm 15mm 4C/W through 1C/W; heatsink {side} 10mm x 10mm at {x}mm 15mm 4C/W through 1C/W")
    };
    assert_eq!(sinks(&two("bottom", 20)).0, [""; 0]);
    assert_eq!(sinks(&two("top", 10)).0, [""; 0]);
    assert_eq!(sinks(&two("bottom", 19)).0, ["the heat sinks at 10, 15 mm and 19, 15 mm overlap"]);
    assert_eq!(
        sinks("heatsink top 20mm x 10mm at 9mm 15mm 4C/W through 1C/W").0,
        ["the area of the heat sink at 9, 15 mm goes beyond the board"]
    );
    assert_eq!(sinks("heatsink top 20mm x 10mm at 10mm 15mm 4C/W").0, ["a heat sink says what lies between it and the board"]);
    assert_eq!(
        sinks("heatsink top 20mm x 10mm at 10mm 15mm 4C/W through 1C/W weighs 40g").0,
        ["a heat sink that weighs something says what it is made of"]
    );
}

#[test]
fn what_lies_over_the_board() {
    let bodies = |board: &str| {
        let c = run(&device(&format!("board {{ size 60mm x 30mm; {board} }}")));
        let wrong: Vec<String> = c.diags.0.iter().filter(|d| d.severity == Severity::Error).map(|d| d.message.clone()).collect();
        (wrong, c.design.map(|d| d.board.bodies))
    };
    let (wrong, found) = bodies(
        "body \"18650 cell\" 65mm x 18mm x 18mm at 30mm 15mm above 3mm weighs 47g; body \"foam\" 5mm x 6mm x 2mm at 9mm 8mm rot 90deg below 0mm",
    );
    let cell = LooseBody {
        name: "18650 cell".into(),
        side: Face::Top,
        size_mm: (65.0, 18.0, 18.0),
        x_mm: 30.0,
        y_mm: 15.0,
        rot_deg: 0.0,
        above_mm: 3.0,
        mass_g: Some(47.0),
    };
    let foam = LooseBody {
        name: "foam".into(),
        side: Face::Bottom,
        size_mm: (5.0, 6.0, 2.0),
        x_mm: 9.0,
        y_mm: 8.0,
        rot_deg: 90.0,
        above_mm: 0.0,
        mass_g: None,
    };
    assert_eq!((wrong, found), (vec![], Some(vec![cell, foam])));
    assert_eq!(bodies("body \"cell\" 65mm x 18mm x 18mm above 3mm").0.len(), 1);
    assert_eq!(bodies("body \"cell\" 65mm x 18mm x 18mm at 30mm 15mm above 3mm weighs 47mm").0.len(), 1);
}

#[test]
fn what_is_wrong_with_a_board_has_a_place() {
    let line = |board: &str| {
        let c = run(&device(&format!("board {{\nthickness 1.6mm\n{board}\n}}")));
        c.diags.0.iter().filter(|d| d.code == "C030").map(|d| d.span.as_ref().map(|s| s.line)).collect::<Vec<_>>()
    };
    // Eight lines stand above: the names of the packages, the device and its nets, and the board.
    assert_eq!(line("size 3mm x 30mm"), [Some(10)]);
    assert_eq!(line("size 40mm x 30mm\ncorner 20mm"), [Some(11)]);
    assert_eq!(line("size 40mm x 30mm\nhole \"M3\" at 9mm 9mm\nhole \"M3\" at 1mm 15mm"), [Some(12)]);
    assert_eq!(line("size 40mm x 30mm\nhole \"M3\" at 9mm 9mm\nhole \"M3\" at 9mm 10mm"), [Some(12)]);
    assert_eq!(line("size 40mm x 30mm\nscrews \"M3\" inset 1mm"), [Some(11); 4]);
}

#[test]
fn a_board_is_no_larger_than_the_machines() {
    let outline = |size: &str| {
        let c = run(&device(&format!("board {{ size {size} }}")));
        c.diags.0.iter().filter(|d| d.code == "C030").count()
    };
    assert_eq!(["44mm x 30mm", "470mm x 500mm", "500mm x 470mm"].map(outline), [0; 3]);
    assert_eq!(["44m x 30mm", "480mm x 490mm", "30mm x 501mm", "4mm x 30mm"].map(outline), [1; 4]);
}

#[test]
fn boards_are_cut_from_what_is_sold() {
    let said = |line: &str| {
        let c = run(&device(&format!("board {{ size 44mm x 30mm; {line} }}")));
        c.diags
            .0
            .iter()
            .filter(|d| d.code == "E021")
            .map(|d| format!("{}; {}", d.message, d.help.as_deref().unwrap_or("")))
            .collect::<Vec<_>>()
    };
    for fine in ["thickness 0.8mm", "thickness 2mm", "copper 70um", "copper 0.0875mm"] {
        assert_eq!(said(fine), [""; 0], "{fine}");
    }
    assert_eq!(
        said("thickness 1.5mm"),
        ["no factory sells boards of `thickness 1.5mm`; the nearest is `thickness 1.6mm`; there are 0.4, 0.6, 0.8, 1, 1.2, 1.6, 2 mm"]
    );
    assert_eq!(
        said("copper 105um"),
        ["no factory sells boards of `copper 105um`; the nearest is `copper 87.5um`; there are 35, 70, 87.5, 122.5, 157.5 um"]
    );
}

/// An outline of its own: which way round is up to the source, the corner is not.
#[test]
fn boards_with_an_outline() {
    let of = |lines: &str| run(&device(&format!("board {{ {lines} }}")));
    let three = "at 0mm 0mm; at 0mm 30mm; at 40mm 0mm corner 2mm";
    let b = of(&format!("outline {{ {three} }}")).design.unwrap().board;
    let corners: Vec<_> = b.outline.iter().map(|c| (c.x_mm, c.y_mm, c.r_mm)).collect();
    assert_eq!(corners, [(40.0, 0.0, 2.0), (0.0, 30.0, 0.0), (0.0, 0.0, 0.0)]);
    assert_eq!((b.width_mm, b.height_mm, b.corner_mm), (40.0, 30.0, 0.0));
    for (board, said) in [
        ("outline { at 0mm 0mm; at 9mm 9mm }", "three corners at least"),
        ("outline { at 1mm 0mm; at 9mm 9mm; at 1mm 9mm }", "begins at 1 mm from the left"),
        ("outline { at 0mm 0mm; at 0mm 30mm; at 40mm 0mm }; size 40mm x 30mm", "or it has an `outline`"),
        ("outline { at 0mm 0mm; at 0mm 30mm; at 40mm 0mm }; corner 2mm", "a radius for each corner"),
        ("outline { to 0mm 0mm }", "`to`"),
    ] {
        let found = of(board).diags;
        assert!(found.0.iter().any(|x| x.message.contains(said)), "{board}: {found:?}");
    }
}

#[test]
fn round_boards_with_holes() {
    let board = |lines: &str| run(&device(&format!("board {{ {lines} }}")));
    // The size counts wherever it stands.
    let c = board(
        "screws \"M3\" circle 70mm count 4 from 45deg; cutout circle 20mm; cutout 12mm x 3mm at 40mm 60mm corner 1.5mm rot 30deg; circle 80mm",
    );
    let b = c.design.unwrap_or_else(|| panic!("{:?}", c.diags)).board;
    assert_eq!((b.width_mm, b.height_mm, b.corner_mm), (80.0, 80.0, 40.0));
    let at: Vec<(f64, f64)> = b.holes.iter().map(|h| (h.x_mm, h.y_mm)).collect();
    // 40 + 35 / sqrt(2) = 64.749
    assert_eq!(at, [(64.749, 64.749), (15.251, 64.749), (15.251, 15.251), (64.749, 15.251)]);
    assert!(b.cutouts[0].is_round() && (b.cutouts[0].x_mm, b.cutouts[0].w_mm) == (40.0, 20.0));
    assert_eq!((b.cutouts[1].corner_mm, b.cutouts[1].rot_deg, b.cutouts[1].y_mm), (1.5, 30.0, 60.0));
    for (line, code) in [
        ("circle 80mm; size 80mm x 80mm", "E021"),
        ("circle 80mm; corner 2mm", "E021"),
        ("circle 80mm; screws \"M3\" circle 79mm count 4", "C030"),
        ("circle 80mm; screws \"M3\" circle 60mm count 0", "E021"),
        ("circle 80mm; screws \"M3\" circle 60mm count 4000", "C030"),
        ("cutout 10mm", "E021"),
        ("circle 80mm; circle 70mm", "E041"),
    ] {
        let c = board(line);
        assert!(c.diags.0.iter().any(|d| d.code == code), "{line}: {:?}", c.diags);
    }
}

/// Current, voltage and pairs reach the design; what makes no sense is refused.
#[test]
fn classes_of_nets() {
    let of = |lines: &str| run(&device(lines));
    let c = of(
        "net MOTOR 24V amps 10A; net PHASE amps 20A volts 30V; net A; net B; r: Res(1k); MOTOR -- r -- PHASE; s: Res(1k); A -- s -- B; pair A B 90ohm",
    );
    let d = c.design.unwrap_or_else(|| panic!("{:?}", c.diags));
    let net = |n: &str| &d.nets[d.net_by_name(n).unwrap()];
    assert_eq!((net("MOTOR").class.amps, net("MOTOR").reaches_volts()), (Some(10.0), Some(24.0)));
    assert_eq!((net("PHASE").class.amps, net("PHASE").reaches_volts(), net("PHASE").kind), (Some(20.0), Some(30.0), NetKind::Signal));
    assert_eq!((d.pairs.len(), d.pairs[0].ohms, d.pairs[0].skew_mm), (1, 90.0, 1.27));
    let d = of("net A; net B; s: Res(1k); A -- s -- B; pair A B 85ohm within 0.127mm").design.unwrap();
    assert_eq!((d.pairs[0].ohms, d.pairs[0].skew_mm), (85.0, 0.127));
    assert_eq!(d.pairs[0].nets.map(|n| d.nets[n].name.as_str()), ["A", "B"]);
    for (line, code) in [
        ("net A 24V volts 12V", "E021"),
        ("net A; net B; pair A B 90ohm within 0mm", "E021"),
        ("net A; net B; pair A B 90ohm 1mm", "E021"),
        ("net A 24V volts -30V", "E021"),
        ("net A volts 0V", "E021"),
        ("net A amps 0A", "E021"),
        ("net A; r: Res(1k); A -- r -- GND; pair A A 90ohm", "E051"),
        ("net A; r: Res(1k); A -- r -- GND; pair A GND 90ohm", "E051"),
        ("net A; net B; r: Res(1k); A -- r -- B; pair A B 90ohm; pair B A 90ohm", "E051"),
        ("net A; pair A B 90ohm", "E040"),
        ("net A; net B; pair A B", "E021"),
    ] {
        let c = of(line);
        assert!(c.diags.0.iter().any(|d| d.code == code), "{line}: {:?}", c.diags);
    }
}

/// Where a pin takes its voltage reaches the design; what makes no sense is refused.
#[test]
fn pins_that_sense() {
    let shunt =
        "net A; net B; sh: Res(1k); A -- sh -- B; m: Res(1k); m.A -- A; m.B -- B; l: Res(1k); A -- l -- GND; h: Res(1k); B -- h -- GND";
    let of = |line: &str| run(&device(&format!("{shunt}; {line}")));
    let c = of("sense m.A at sh.A; sense m.B at sh.B");
    let d = c.design.unwrap_or_else(|| panic!("{:?}", c.diags));
    let said: Vec<_> = d.taps.iter().map(|t| [d.pin_path(t.pin), d.pin_path(t.at)]).collect();
    assert_eq!(said, [["m.A", "sh.A"], ["m.B", "sh.B"]]);
    for (line, code, text) in [
        ("sense m.A at sh.B", "E052", "m.A and sh.B are not connected"),
        ("sense m.A at m.A", "E052", "m.A and m.A belong to the same part"),
        ("sense m.A at sh.A; sense m.A at l.A", "E052", "m.A takes its voltage at two places"),
        ("sense m.A at bench.X; harness { bench: Res(1k); bench.A -- A; bench.B -- B }", "E040", ""),
        ("sense A at sh.A", "E021", ""),
        ("sense m at sh.A", "E021", ""),
        ("sense m.A sh.A", "E021", ""),
    ] {
        let c = of(line);
        assert!(c.diags.0.iter().any(|d| d.code == code && d.message.contains(text)), "{line}: {:?}", c.diags);
    }
}

/// Layers, thickness, copper and finish are read in any order and judged together.
#[test]
fn builds_are_what_is_pressed() {
    let board = |line: &str| {
        let c = run(&device(&format!("board {{ size 44mm x 30mm; {line} }}")));
        let said: Vec<String> = c.diags.0.iter().filter(|d| d.code == "C060").map(|d| format!("{}: {}", d.code, d.message)).collect();
        (said, c.design.map(|d| d.board))
    };
    for (fine, layers, name) in [
        ("layers 2; thickness 0.8mm; copper 122.5um", 2, None),
        ("layers 4", 4, Some("JLC04161H-7628")),
        ("stackup \"JLC04161H-3313\"; copper 70um; layers 4", 4, Some("JLC04161H-3313")),
        ("finish enig; layers 6", 6, Some("JLC06161H-3313")),
    ] {
        let (said, b) = board(fine);
        let b = b.unwrap_or_else(|| panic!("{fine}: {said:?}"));
        assert_eq!((said, b.layers, b.pressed().map(|s| s.name)), (vec![], layers, name), "{fine}");
    }
    for (wrong, text) in [
        ("thickness 1mm; layers 4", "of a board with 4 layers and 1 mm nobody here knows how far its layers are apart"),
        ("layers 4; copper 87.5um", "boards with 4 layers are not sold with 87.5 um of copper outside"),
        ("layers 6", "no factory puts tin on boards with 6 layers"),
        ("layers 4; stackup \"JLC06161H-3313\"", "JLC06161H-3313 is no build of 4 layers"),
        ("stackup \"JLC04161H-3313\"", "JLC04161H-3313 is no build of 2 layers"),
    ] {
        assert_eq!(board(wrong).0, [format!("C060: {text}")], "{wrong}");
    }
    assert!(error(&device("board { layers 3 }"), "E021").contains("2, 4 or 6"));
    assert!(error(&device("board { layers 4; stackup \"JLC\" }"), "E021").contains("JLC04161H-7628"));
}

/// Where people look for it first.
#[test]
fn a_scenario_stands_beside_the_device() {
    let said = error(&device("scenario boot for 1s { }"), "E020");
    assert!(said.contains("stands on its own, beside the `device`"), "{said}");
}

#[test]
fn a_setting_is_given_once() {
    let twice = "board { size 50mm x 38mm; screws \"M2.5\" inset 3.5mm; hole \"M3\" at 25mm 19mm; size 80mm x 60mm }";
    assert_eq!(error(&device(twice), "E041"), "`size` is given twice in `board`; keep one of them");
    let apart = "limits { cost 1USD; quantity 50 }\nlimits { ambient 0C..40C; cost 9USD }";
    assert_eq!(error(&device(apart), "E041"), "`cost` is given twice in `limits`; keep one of them");
    design(&device(
        "board { size 50mm x 38mm; corner 2mm; color black }\nenclosure { corner 3mm; color \"#000000\" }\nlimits { size 60mm x 50mm x 25mm }",
    ));
    // None of these has a size.
    assert!(error("device T 50mm x 38mm { net GND ground }", "E021").starts_with("`device` takes a name and nothing else"));
    assert!(error("module M 10k { net A }\ndevice T { net GND ground\nm: M }", "E021").starts_with("`module` takes a name"));
}

#[test]
fn modules_do_not_fill_the_memory() {
    let doubling: String = (0..40).map(|i| format!("module M{} {{\na: M{i}\nb: M{i}\n}}\n", i + 1)).collect();
    let source = format!("module M0 {{ net A }}\n{doubling}device T {{\nnet GND ground\nm: M40\n}}");
    assert!(error(&source, "E045").starts_with("the device has more than 10000 parts and modules"));
}

/// As with `board` and `limits`: what the second block does not name, the first decides.
#[test]
fn a_second_enclosure_adds_to_the_first() {
    let e = design(&device("enclosure { wall 3mm }\nenclosure { gap 1mm }")).enclosure.unwrap();
    assert_eq!((e.wall_mm, e.gap_mm), (3.0, 1.0));
}

#[test]
fn ears_are_left_and_right_unless_said() {
    let ears = |text: &str| design(&device(&format!("enclosure {{ ears {text} }}"))).enclosure.unwrap().ears.unwrap();
    assert_eq!((ears("4.5mm").hole_mm, ears("4.5mm").sides), (4.5, vec![Side::Left, Side::Right]));
    assert_eq!(ears("4.5mm top").sides, [Side::Top]);
    assert!(error(&device("enclosure { ears 4.5mm front }"), "E021").contains("bottom"));
    let case = |text: &str| design(&device(&format!("enclosure {{ {text} }}"))).enclosure.unwrap();
    assert_eq!(case("stands on left").stands_on, Some(Side::Left));
    assert_eq!(case("feet 8mm x 2mm").feet, Some(Feet { across_mm: 8.0, thick_mm: 2.0 }));
    assert!(error(&device("enclosure { stands on lid }"), "E021").contains("bottom"));
    error(&device("enclosure { text \"ON\" beside nobody }"), "E040");
}

/// Its price, and the heat it stands, have to be known.
#[test]
fn an_enclosure_is_of_a_known_plastic() {
    assert_eq!(design(&device("enclosure { material \"petg\" }")).enclosure.unwrap().material, "PETG");
    let text = error(&device("enclosure { material \"oak\" }"), "E021");
    assert!(text.contains("\"PLA\", \"PETG\", \"ABS\", \"ASA\""), "{text}");
}

#[test]
fn a_byte_order_mark_is_no_character() {
    assert!(run(&format!("\u{feff}{}", device("V3 -- r: Res(1k) -- GND"))).design.is_some());
}

/// A fault that is expected has a part, may have a text and a window, and is not asked of a resistor.
#[test]
fn a_scenario_expects_a_fault() {
    let source = |line: &str| {
        let wires = format!("{MCU} mcu.out(led) -- r: Res(1k) -- GND\nharness {{ term: Terminal }}");
        format!("{}scenario s for 2s {{\n{line}\n}}\n", device(&wires))
    };
    for (line, text, from, by) in [
        ("expect fault term \"typed faster\" from 500ms by 1s", "typed faster", 0.5, 1.0),
        ("expect fault term \"typed faster\" to 1s", "typed faster", 0.0, 1.0),
        ("expect fault term by 1s", "", 0.0, 1.0),
        ("expect fault term", "", 0.0, 2.0),
    ] {
        let d = design(&source(line));
        let part = d.part_by_path("term").unwrap();
        assert_eq!(d.scenarios[0].expects[0].check, Expectation::Fault { part, text: text.into(), from, by }, "{line}");
    }
    assert!(error(&source("expect fault r"), "E070").starts_with("nothing in r reports a fault"));
}

/// What scenarios share is written once, stands in each that names it, and is wrong once.
#[test]
fn scenarios_share_a_beginning() {
    let source = |shared: &str, first: &str| {
        let wires = format!("{MCU} e: Probe\ne.VDD -- V3\ne.VSS -- GND\nmcu.i2c(bus) -- e.i2c");
        format!(
            "{}{shared}\nscenario a for 2s {{\n{first}\nat 1s set e.temperature 20C\n}}\nscenario b for 1s {{ before warm }}\n",
            device(&wires)
        )
    };
    let warm = "before warm { ambient 30C\nat 100ms set e.temperature 80C\nexpect volts V3 3V..4V from 200ms }";
    let d = design(&source(warm, "before warm"));
    let [a, b] = &d.scenarios[..] else { panic!("{:#?}", d.scenarios) };
    assert_eq!((a.ambient_c, a.steps.len(), a.expects.len()), (30.0, 2, 1));
    assert_eq!((b.ambient_c, b.steps.len(), b.expects.len()), (30.0, 1, 1));
    // The same steps as if they stood there.
    let whole = "ambient 30C\nat 100ms set e.temperature 80C\nexpect volts V3 3V..4V from 200ms";
    let written = design(&source(warm, whole));
    assert_eq!((&written.scenarios[0].steps, &written.scenarios[0].expects[0].check), (&a.steps, &a.expects[0].check));

    let same = "before warm";
    for (shared, first, code, text) in [
        ("before warm { at 100ms set e.warmth 80C }", same, "E040", "e has no stimulus `warmth`"),
        ("before warm { at 3s set e.temperature 80C }", "", "E070", "the scenario lasts 1s"),
        (warm, "before wram", "E040", "there is no `before wram`; did you mean `warm`?"),
        (warm, "before warm\nambient 20C", "E041", "`ambient` is given twice"),
        (warm, "before warm { at 1s set e.temperature 20C }", "E020", "`before` with a block stands beside the scenarios"),
        ("before warm { before warm }", "", "E020", "one beginning cannot begin with another"),
        ("before warm { ambient 20C }\nbefore warm { ambient 30C }", same, "E041", "`before warm` is defined twice"),
        ("before { ambient 20C }\nbefore warm { ambient 30C }", same, "E021", ""),
        ("before cold\nbefore warm { ambient 30C }", same, "E021", "nothing says what comes `before cold`"),
    ] {
        let said = error(&source(shared, first), code);
        assert!(said.starts_with(text), "{shared} {first}: {said}");
    }
}

#[test]
fn scenarios_stay_within_their_limits() {
    let source = |line: &str| {
        let wires = format!(
            "{MCU} e: Probe\ne.VDD -- V3\ne.VSS -- GND\nmcu.i2c(bus) -- e.i2c\nmcu.out(led) -- r: Res(1k) -- GND\nharness {{ term: Terminal; plug: Socket; eye: Eye; lid: Lid }}"
        );
        format!("{}scenario s for 2s {{\n{line}\n}}\n", device(&wires))
    };
    assert!(design(&source("at 1s set e.temperature 80C")).scenarios[0].steps.len() == 1);
    for (line, code) in [
        ("at 3s set e.temperature 80C", "E070"),
        ("expect volts V3 3V..4V from 2s to 1s", "E070"),
        ("at 1s set e.temperature 200C", "E021"),
        ("ambient -300C", "E021"),
        ("at 1s ambient -274C over 1s", "E021"),
        ("at 1s set e.warmth 20C", "E040"),
        ("at 1s node 1 set e.temperature 20C", "E070"),
        ("expect frequency V3 1Hz..", "E070"),
        // A socket has the wires of a terminal, but nobody sits behind them.
        ("at 1s send plug \"x\"", "E021"),
        ("expect plug \"x\"", "E021"),
        ("expect fault mcu.VDD \"x\"", "E040"),
        ("expect fault term \"x\" from 1s by 1s", "E070"),
        ("expect fault term \"x\" by 3s", "E070"),
        ("expect fault term \"x\" never", "E021"),
        ("nodes 2 chain plug", "E021"),
        ("nodes 2 chain eye", "E021"),
        ("expect term \"x\" from 1s to 1s", "E070"),
        ("expect term never \"x\" from 2s", "E070"),
        ("expect term \"x\" by 1s to 2s", "E021"),
        // Every terminal has received nothing.
        ("expect term \"\" by 1s", "E070"),
        ("expect term never \"\"", "E070"),
    ] {
        error(&source(line), code);
    }
}

#[test]
fn air_along_the_board() {
    let source = |line: &str, more: &str| format!("{}scenario s for 2s {{\n{line}\n}}\n", device(more));
    let of = |line: &str| design(&source(line, "")).scenarios[0].airs();
    assert_eq!(of(""), []);
    assert_eq!(of("air 5m/s"), [(0.0, 2.0, 5.0)]);
    assert_eq!(of("at 1s { ambient 30C; air 0m/s }\nair 500mm/s"), [(0.0, 1.0, 0.5), (1.0, 2.0, 0.0)]);
    assert_eq!(design(&source("at 1s air 5m/s", "")).scenarios[0].air, [nihilo_ir::Air { at: 1.0, speed: 5.0 }]);
    for (line, code) in
        [("air 5V", "E021"), ("air", "E021"), ("air 1m/s over 1s", "E021"), ("air 101m/s", "E070"), ("at 3s air 1m/s", "E070")]
    {
        error(&source(line, ""), code);
    }
    let closed = "enclosure { gap 2mm; wall 2mm; above 10mm; below 3mm; material \"PETG\" }";
    assert!(error(&source("air 5m/s", closed), "E070").starts_with("this board lies in an enclosure"));
    assert_eq!(design(&source("air 0m/s", closed)).scenarios[0].airs(), []);
}

/// `once in` says how seldom a scenario happens, and why.
#[test]
fn a_scenario_that_happens_once_in_a_while() {
    let source = |line: &str| format!("{}scenario s for 2s {{\n{line}\n}}\n", device(""));
    let d = design(&source("once in 10min \"somebody has to lift it\""));
    let said = d.scenarios[0].seldom.as_ref().unwrap();
    assert_eq!((said.every, said.reason.as_str()), (600.0, "somebody has to lift it"));
    assert_eq!(design(&source("")).scenarios[0].seldom, None);
    for (line, code) in [
        ("once in 10min", "E022"),
        ("once in 10min \" \"", "E022"),
        ("once 10min \"why\"", "E021"),
        ("once in 10V \"why\"", "E021"),
        ("once in 10min \"why\" twice", "E021"),
        ("once in 1s \"faster than it lasts\"", "E070"),
        ("once in 10min \"one\"\nonce in 20min \"two\"", "E041"),
    ] {
        let found = run(&source(line)).diags.0;
        assert!(found.iter().any(|x| x.code == code), "{line}: {found:?}");
    }
}

/// A flag that only pulls down has no levels, so with it alone on a net all edges would be missed.
#[test]
fn a_flag_counts_no_edges() {
    let told = |levels: &str, line: &str| {
        let part = format!(
            "package \"1.0.0\"\npart Flag {{\nclass harness\npin 1 VCC power-in operating 2V..15V\npin 2 GND ground\n\
             pin 3 OUT open-drain drive 50ohm {levels}\n}}\n"
        );
        let main = format!(
            "use a/b\ndevice T {{\nnet GND ground\nnet V12 12V\nnet OUT\nharness {{ f: Flag; f.VCC -- V12; f.GND -- GND; f.OUT -- OUT }}\n}}\n\
             scenario s for 1s {{ expect {line} }}\n"
        );
        let mut project = Project::detached();
        project.registry.insert(Package { path: "a/b".into(), files: [("package.nhl".into(), part.into_bytes().into())].into() });
        project.overlay.insert("hw/main.nhl".into(), main);
        compile(&project).diags.0.into_iter().filter(Diag::is_error).map(|d| format!("{} {}", d.code, d.message)).collect::<Vec<_>>()
    };
    for line in ["frequency OUT 1Hz..", "pulses OUT 0"] {
        assert_eq!(told("", line), ["E070 no input is on OUT, so nobody counts its edges"], "{line}");
        assert!(told("vih 2V vil 0.8V", line).is_empty(), "{:?}", told("vih 2V vil 0.8V", line));
    }
}

/// What the model of a part does with text decides, not its wires.
#[test]
fn who_shows_text_and_who_takes_it() {
    let source = |line: &str| {
        let parts = "harness { term: Terminal; plug: Socket; eye: Eye; lid: Lid }\n\
                     sign: Sign\nsign.VDD -- V3\nsign.VSS -- GND\nblind: Panel\nblind.VDD -- V3\nblind.VSS -- GND";
        format!("{}scenario s for 2s {{\n{line}\n}}\n", device(parts))
    };
    let help = |line: &str| {
        let c = run(&source(line));
        let e = c.diags.0.iter().find(|d| d.code == "E021").unwrap_or_else(|| panic!("{line}: {:?}", c.diags.0));
        format!("{}; {}", e.message, e.help.as_deref().unwrap_or(""))
    };
    for fine in ["expect term \"x\"", "at 1s send term \"x\"", "nodes 2 chain term", "expect eye \"x\"", "expect eye never \"x\""] {
        design(&source(fine));
    }
    let wanted = "expected a terminal from a `harness` block, found";
    assert_eq!(help("at 1s send eye \"x\""), format!("{wanted} `eye`; `eye` takes no text: its model in eye.c has no `.console`"));
    assert_eq!(help("nodes 2 chain eye"), format!("{wanted} `eye`; `eye` takes no text: its model in eye.c has no `.console`"));
    assert_eq!(help("expect lid \"x\""), format!("{wanted} `lid`; `lid` shows no text: its model in lid.c never calls `nh_console`"));
    // On the board a display is read if somebody has told what its letters look like.
    design(&source("expect sign \"x\""));
    design(&source("expect sign never \"x\" from 1s"));
    let wanted = "expected a display with letters, found `blind`; nobody has told how its letters look: ";
    assert!(help("expect blind \"x\"").starts_with(wanted), "{}", help("expect blind \"x\""));
    let wanted = "expected a terminal from a `harness` block, found";
    assert!(help("expect plug \"x\"").starts_with(&format!("{wanted} `plug`; besides text")), "{}", help("expect plug \"x\""));
}

#[test]
fn a_pin_without_a_net_has_no_voltage() {
    let parts = "harness { lid: Lid; eye: Eye; eye.D -- V3 }";
    let source = |net: &str| format!("{}scenario s for 2s {{\nexpect volts {net} 1V..\n}}\n", device(parts));
    design(&source("eye.D"));
    let open = "`lid.D` is wired to nothing, so there is no net to look at; give it one: `net X` and `X -- lid.D`";
    assert_eq!(error(&source("lid.D"), "E040"), open);
    assert!(error(&source("lid.E"), "E040").starts_with("there is no net `lid.E`; "));
}

#[test]
fn windows_of_texts() {
    let term = "harness { term: Terminal }";
    let check = |line: &str| {
        let d = design(&format!("{}scenario s for 2s {{\nexpect term {line}\n}}\n", device(term)));
        match &d.scenarios[0].expects[0].check {
            Expectation::Received { text, from, by, .. } => (text.clone(), true, *from, *by),
            Expectation::NotReceived { text, from, to, .. } => (text.clone(), false, *from, *to),
            other => panic!("{other:?}"),
        }
    };
    for (line, wanted) in [
        ("\"x\"", (true, 0.0, 2.0)),
        ("\"x\" by 1s", (true, 0.0, 1.0)),
        ("\"x\" from 1s", (true, 1.0, 2.0)),
        ("\"x\" from 500ms to 1s", (true, 0.5, 1.0)),
        ("never \"x\"", (false, 0.0, 2.0)),
        ("never \"x\" to 1s", (false, 0.0, 1.0)),
        ("never \"x\" from 1s to 1.5s", (false, 1.0, 1.5)),
    ] {
        assert_eq!(check(line), ("x".to_string(), wanted.0, wanted.1, wanted.2), "{line}");
    }
}

#[test]
fn a_text_that_stays() {
    let term = "harness { term: Terminal }";
    let source = format!("{}scenario s for 2s {{\nexpect term always \"x\"\n}}\n", device(term));
    assert!(error(&source, "E070").starts_with("what comes to a terminal comes once and does not stay; "));
}

/// `opens` changes the opening of one part, not that of others of its kind.
#[test]
fn a_larger_opening() {
    let source = |line: &str| {
        let lamp = "part Shiner {\nclass led\npin 1 A passive\npin 2 K passive\nthrough A K\nmodel { resistor r A K ohms 1000 }\n\
                    footprint \"L\" {\npad 1 rect 0.7mm x 0.7mm at -0.7mm 0mm\npad 2 rect 0.7mm x 0.7mm at 0.7mm 0mm\n}\n\
                    body 1.6mm x 0.8mm x 0.6mm\nopening light 2mm x 2mm at 0mm 0mm 0.6mm\nsource { maker \"x\"; mpn \"L\" }\n}\n";
        let parts = "V3 -- r: Res(1k) -- a: Shiner -- GND\nV3 -- s: Res(1k) -- b: Shiner -- GND";
        device(&format!("{parts}\nenclosure {{ {line} }}")).replacen("device ", &format!("{lamp}device "), 1)
    };
    let size = |d: &Design, name: &str| d.body(d.part_by_path(name).unwrap()).openings[0].size_mm;
    let d = design(&source("opens a 8mm"));
    assert_eq!((size(&d, "a"), size(&d, "b")), ((8.0, 8.0), (2.0, 2.0)));
    let says = |line: &str| error(&source(line), "M022");
    assert!(says("opens a 1mm").starts_with("a needs an opening of 2mm; "));
    assert!(says("opens a 4mm x 3mm").starts_with("the opening for a is round; "));
    assert!(says("opens r 4mm").starts_with("nothing opens the case for r; "));
    assert!(says("opens a 4mm; opens a 5mm").starts_with("the opening for a has a size already"));
}

/// `lasts` asks for the charge of a day on which no joint breaks.
#[test]
fn a_day_without_accidents() {
    let source = |act: &str| {
        let wires = format!("{MCU} limits {{ lasts 10h in day }}\nmcu.out(led) -- r: Res(1k) -- GND");
        format!("{}scenario day for 2s {{\n{act}\n}}\n", device(&wires))
    };
    assert_eq!(design(&source("at 1s hang mcu")).scenarios.len(), 1);
    assert!(error(&source("at 1s cut mcu.VDD for 5ms"), "E040").starts_with("`day` is no ordinary day: a pin comes off in it; "));
}

/// Times in the block of a moment count from there.
#[test]
fn promises_after_something() {
    let source = |line: &str| {
        let wires = format!("{MCU} oled: Panel\nV3 -- oled.VDD\nGND -- oled.VSS\nmcu.out(led) -- r: Res(1k) -- GND");
        format!("{}scenario s for 5s {{\n{line}\n}}\n", device(&wires))
    };
    let check = |line: &str| {
        let d = design(&source(&format!("at 3s {{ hang mcu; {line} }}")));
        assert_eq!((d.scenarios[0].steps.len(), d.scenarios[0].steps[0].at), (1, 3.0));
        d.scenarios[0].expects[0].clone()
    };
    let e = check("expect lit oled 5.. by 1.5s");
    assert!(matches!(e.check, Expectation::Lit { from: 3.0, by: Some(4.5), .. }), "{e:?}");
    assert_eq!(e.text, "expect lit oled 5.. by 1.5s after 3s");
    // It was lit before: that it goes out until then says something.
    assert!(matches!(check("expect lit oled 0 by 1s").check, Expectation::Lit { from: 3.0, by: Some(4.0), .. }));
    assert!(matches!(check("expect color oled \"#ffffff\" by 1s").check, Expectation::Color { from: 3.0, by: Some(4.0), .. }));
    for (line, window) in [
        ("expect volts V3 3V..4V", (3.0, 5.0)),
        ("expect volts V3 3V..4V to 1s", (3.0, 4.0)),
        ("expect pulses led 2 from 500ms to 1s", (3.5, 4.0)),
        ("expect lit oled 5.. from 1s", (4.0, 5.0)),
        ("expect current mcu ..1mA from 1s to 2s", (4.0, 5.0)),
    ] {
        assert_eq!(check(line).check.window(), Some(window), "{line}");
    }
    // Whether it blinks is asked of the light, where a pin that listens is on the net, of that.
    assert!(matches!(check("expect pulses oled 3..5 to 1s").check, Expectation::Blinks { from: 3.0, to: 4.0, .. }));
    assert!(matches!(check("expect pulses led 3..5 to 1s").check, Expectation::Pulses { .. }));
    // The same words at two moments are two promises.
    let d = design(&source("at 1s { hang mcu; expect volts V3 3V..4V to 1s }\nat 3s { hang mcu; expect volts V3 3V..4V to 1s }"));
    let texts: Vec<&str> = d.scenarios[0].expects.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(texts, ["expect volts V3 3V..4V to 1s after 1s", "expect volts V3 3V..4V to 1s after 3s"]);

    assert!(error(&source("at 3s { hang mcu; expect volts V3 3V..4V to 3s }"), "E070").starts_with("the scenario ends 2s after this; "));
    assert!(error(&source("at 3s { hang mcu; expect lit oled 5.. }"), "E070").starts_with("without a time this means the end"));
    assert!(error(&source("at 3s expect lit oled 5.. by 4s"), "E070").starts_with("`expect` has times of its own; "));
}

#[test]
fn numbers_of_pulses_and_pixels() {
    let source = |line: &str| {
        let wires = format!("{MCU} oled: Panel\nV3 -- oled.VDD\nGND -- oled.VSS\nmcu.out(led) -- r: Res(1k) -- GND");
        format!("{}scenario s for 2s {{\n{line}\n}}\n", device(&wires))
    };
    let many = f64::INFINITY;
    for (line, low, high, when) in [
        ("pulses led 3", 3.0, 3.0, (Some(0.0), Some(2.0))),
        ("busy ..2ms", f64::NEG_INFINITY, 2e-3, (Some(0.0), Some(2.0))),
        ("busy mcu ..2ms from 1s", f64::NEG_INFINITY, 2e-3, (Some(1.0), Some(2.0))),
        ("pulses led 3..5 from 1s", 3.0, 5.0, (Some(1.0), Some(2.0))),
        ("lit oled 200..", 200.0, many, (None, None)),
        ("lit oled 1 by 1s", 1.0, 1.0, (None, Some(1.0))),
        ("lit oled 0 from 0s to 900ms", 0.0, 0.0, (Some(0.0), Some(0.9))),
        ("lit oled 1..9 from 1s", 1.0, 9.0, (Some(1.0), Some(2.0))),
        ("lit oled 1..9 to 1s", 1.0, 9.0, (Some(0.0), Some(1.0))),
    ] {
        let d = design(&source(&format!("expect {line}")));
        let (range, times) = match d.scenarios[0].expects[0].check {
            Expectation::Pulses { range, from, to, .. }
            | Expectation::Busy { range, from, to, .. }
            | Expectation::LitThroughout { range, from, to, .. } => (range, (Some(from), Some(to))),
            Expectation::Lit { range, by, .. } => (range, (None, by)),
            ref other => panic!("{line}: {other:?}"),
        };
        assert_eq!((range, times), (Range::new(low, high), when), "{line}");
    }
    for (line, code) in [
        ("busy oled ..2ms", "E070"),
        ("busy nobody ..2ms", "E040"),
        ("busy", "E021"),
        ("lit oled 5 from 1s to 1s", "E070"),
        ("lit oled 5 from 1s by 2s", "E021"),
        ("lit oled 5V", "E021"),
        ("lit oled", "E021"),
        ("lit mcu 5", "E021"),
        // Before anything happens nothing is lit.
        ("lit oled 0 by 1s", "E070"),
        ("lit oled ..9 by 1s", "E070"),
    ] {
        error(&source(&format!("expect {line}")), code);
    }
}

#[test]
fn colours() {
    let source = |line: &str| {
        let lamp = "lamp: Glow\nV3 -- lamp.VDD\nGND -- lamp.VSS";
        let plain = "plain: Strip\nV5 -- plain.VDD\nGND -- plain.VSS";
        let wires = format!("{MCU}{lamp}\n{plain}\nmcu.out(led) -- plain.DIN");
        format!("{}scenario s for 2s {{\n{line}\n}}\n", device(&wires))
    };
    for (line, range, when) in [
        ("color lamp \"#ff8000\"", "#ff8000", (None, None)),
        ("color lamp \"#FF8000\" by 1s", "#ff8000", (None, Some(1.0))),
        ("color lamp \"#200000\"..\"#ff1010\" by 1s", "#200000..#ff1010", (None, Some(1.0))),
        ("color lamp \"#000000\" from 1s", "#000000", (Some(1.0), Some(2.0))),
    ] {
        let d = design(&source(&format!("expect {line}")));
        let (seen, times) = match d.scenarios[0].expects[0].check {
            Expectation::Color { range, by, .. } => (range, (None, by)),
            Expectation::ColorThroughout { range, from, to, .. } => (range, (Some(from), Some(to))),
            ref other => panic!("{line}: {other:?}"),
        };
        assert_eq!((seen.to_string().as_str(), times), (range, when), "{line}");
    }
    design(&source("expect lit lamp 1 by 1s"));
    for (line, code) in [
        ("color lamp", "E021"),
        ("color lamp red", "E021"),
        ("color lamp \"red\"", "E021"),
        ("color lamp \"#ff8000\"..", "L010"),
        ("color lamp \"#200000\"..\"#1f1010\"", "E021"),
        ("color lamp \"#000000\" by 1s", "E070"),
        ("color lamp \"#000000\"..\"#ffffff\" by 1s", "E070"),
        // It has one colour, and shines while current flows.
        ("color plain \"#ff0000\"", "E021"),
        ("color mcu \"#ff0000\"", "E021"),
    ] {
        error(&source(&format!("expect {line}")), code);
    }
}

#[test]
fn suggestions_point_at_the_fix() {
    let c = run("use chip/tinny\ndevice T { net GND ground }");
    assert_eq!(c.diags.0[0].help.as_deref(), Some("did you mean `chip/tiny`?"));
    let c = run(&device("mcu: Tiny\nV3 -- mcu.VDDD"));
    assert_eq!(c.diags.0[0].help.as_deref(), Some("did you mean `VDD`?"));
}

/// `feels` names a thermometer and what it watches, and nothing else.
#[test]
fn a_thermometer_for_a_part() {
    const NTC: &str = "part Ntc {\nclass sensor\npin 1 A passive\npin 2 B passive\nstimulus temperature 25C -40C..125C \"heat\"\n\
         source { mpn \"A\"; price 1USD }\nmodel { resistor r A B ohms 10k }\n\
         footprint \"F\" { dual 2 pitch 1mm span 2mm pad 1mm x 1mm }\nbody 1mm x 1mm x 1mm color \"#102030\"\n}\n";
    let with =
        |place: &str| format!("{NTC}{}", device(&format!("t: Ntc\nV3 -- t.A\nt.B -- GND\nV3 -- r: Res(1k) -- GND\nboard {{ {place} }}")));
    let d = design(&with("place t feels r"));
    let (t, r) = (d.part_by_path("t").unwrap(), d.part_by_path("r").unwrap());
    assert_eq!(d.parts[t].hints, [PlacementHint::Feels { part: r }]);
    for (place, says) in
        [("place r feels t", "r does not measure a temperature"), ("place t feels t", "t cannot be there for its own heat")]
    {
        let c = run(&with(place));
        assert!(c.diags.0.iter().any(|d| d.code == "E021" && d.message == says), "{:?}", c.diags);
    }
}

/// What nobody reads and what a later line replaces would leave a device other than its source says.
#[test]
fn nothing_is_dropped_without_a_word() {
    const LENS: &str = "part Lens {\nclass sensor\npin 1 VDD power-in operating 2V..5V\npin 2 GND ground\nstimulus light 1 0..10 \"light on it\"\n\
         source { mpn \"A\"; price 1USD; price 0.5USD from 100 }\nrating { amps 20mA }\nmodel { resistor r VDD GND ohms 5k }\n\
         footprint \"F\" { dual 2 pitch 1mm span 2mm pad 1mm x 1mm }\nbody 1mm x 1mm x 1mm color \"#102030\"\n}\n";
    let with = |old: &str, new: &str| {
        assert!(LENS.contains(old), "{old}");
        format!("{}{}", LENS.replace(old, new), device("l: Lens\nl.VDD -- V3\nl.GND -- GND"))
    };
    design(&with("class sensor", "class sensor"));
    for (old, new, says) in [
        ("class sensor", "class sensor\nclass logic", "`class` is given twice"),
        ("rating { amps 20mA }", "rating { amps 20mA }\nrating { amps 2A }", "`rating` is given twice"),
        ("amps 20mA", "amps 20mA; amps 2A", "`amps` is given twice"),
        ("mpn \"A\"", "mpn \"A\"; mpn \"B\"", "`mpn` is given twice"),
        ("from 100", "from 100; price 0.4USD from 100", "the price from 100 pieces is given twice"),
        ("body 1mm", "body 1mm x 1mm x 2mm\nbody 1mm", "`body` is given twice"),
        ("0..10", "0..10 \"light on it\"\nstimulus light 2 0..10", "stimulus light is defined twice"),
        ("ohms 5k", "ohms 5k ohms 6k", "`ohms` of r is given twice"),
        ("ohms 5k", "ohms 5k; resistor r VDD GND ohms 6k", "the element r is defined twice"),
        ("footprint", "footprint \"F\" { dual 2 pitch 2mm span 2mm pad 1mm x 1mm }\nfootprint", "footprint F is defined twice"),
    ] {
        let e = error(&with(old, new), "E041");
        assert!(e.starts_with(says), "{e}");
    }
    for (old, new) in [("GND ground", "GND ground { max 2mA }"), ("color \"#102030\"", "{ leads 3mm }")] {
        assert!(error(&with(old, new), "E020").contains("takes no block"));
    }
    assert!(error(&with("#102030", "blue"), "E021").contains("a colour"));
    for ohms in ["0ohm", "-5k"] {
        assert!(error(&with("ohms 5k", &format!("ohms {ohms}")), "E021").contains("it has to be greater than zero"));
    }
    assert!(error(&device("f: Filter\nf.in(3V) -- V3"), "E040").starts_with("`in` takes no arguments"));
    assert!(error(&device("V3 -- r: Res(1k) -- GND\nboard { place r near r }"), "E021").contains("by itself"));
    assert!(error(&device("V3 -- r: Res(1k) -- GND\nboard { place r bottom { x } }"), "E020").starts_with("`place` takes no block"));
    assert!(error(&(device("") + "scenario s for 1s {\nambient 10C\nambient 20C\n}"), "E041").starts_with("`ambient` is given twice"));
    assert!(error(&device("board { size 40mm x 40mm { corner 2mm } }"), "E020").starts_with("`size` takes no block"));

    const MODEL: &str = "body 1mm x 1mm x 1mm color";
    for (volts, says) in [("on 1V off 2V", "it starts at 1V and stops at 2V"), ("on 0V off -1V", "it starts at 0V and stops at -1V")] {
        let model = format!("behavior \"lens.c\" {{ symbol lens; supply VDD {volts} }}\n{MODEL}");
        let mut project = Project::detached();
        let text = LENS.replace(MODEL, &model);
        assert_ne!(text, LENS);
        let files = [("package.nhl", format!("package \"1.0.0\"\nbrief \"x\"\n{text}")), ("lens.c", String::new())];
        let files = files.map(|(name, text)| (name.to_string(), text.into_bytes().into())).into();
        project.registry.insert(Package { path: "a/b".into(), files });
        project.overlay.insert("hw/main.nhl".into(), "use a/b\ndevice T { net GND ground }".into());
        let found = compile(&project).diags;
        assert!(found.0.iter().any(|d| d.code == "E021" && d.message == says), "{volts}: {found:#?}");
    }

    // A model may include what another package shares, if the lock file gets to know of it.
    let model = format!("behavior \"lens.c\" {{ symbol lens; supply VDD on 2V off 1V }}\n{MODEL}");
    for (used, right) in [("", false), ("use model/table\n", true)] {
        let mut project = Project::detached();
        let shared = [("package.nhl", "package \"1.0.0\"\nbrief \"x\""), ("table.h", "void nh_console(void);")];
        let own = format!("package \"1.0.0\"\nbrief \"x\"\n{used}{}", LENS.replace(MODEL, &model));
        let own = [("package.nhl", own.as_str()), ("lens.c", "#include \"model/table/table.h\"\n")];
        for (path, files) in [("model/table", shared), ("a/b", own)] {
            let files = files.map(|(name, text)| (name.to_string(), text.as_bytes().to_vec().into())).into();
            project.registry.insert(Package { path: path.into(), files });
        }
        project.overlay.insert("hw/main.nhl".into(), "use a/b\ndevice T { net GND ground }".into());
        let c = compile(&project);
        let found = c.diags.0.iter().find(|d| d.code == "E010");
        assert_eq!(found.is_none(), right, "{:#?}", c.diags);
        assert!(found.is_none_or(|d| d.help.as_deref() == Some("write `use model/table` above the part")));
        assert_eq!(c.lock.packages.contains_key("model/table"), right);
    }

    let package =
        |head: &str| run_with(&[("a/b", format!("{head}\n{LENS}"))], &format!("use a/b\n{}", device("l: Lens\nl.VDD -- V3\nl.GND -- GND")));
    for (head, code) in [
        ("package \"1.0.0\"", None),
        ("package", Some("E021")),
        ("package 1", Some("E021")),
        ("package \"1\"\npackage \"2\"", Some("E041")),
    ] {
        let c = package(head);
        let first = c.diags.0.iter().find(|d| d.is_error());
        assert_eq!(first.map(|d| d.code.as_str()), code, "{head}: {first:?}");
    }
}

#[test]
fn a_name_that_a_module_lacks() {
    let e = error(&device("f: Filter\nf.nowhere -- V3"), "E040");
    assert!(e.contains("in f; it has") && e.contains("out"), "{e}");
}

/// Two controllers that talk to each other, with this in `nihilo.toml`.
fn two_controllers(toml: &str, more: &str) -> Compiled {
    let mut project = Project::detached();
    project.registry = Registry::default();
    project.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
    project.manifest = toml::from_str(&format!("[device]\nname = \"pair\"\n{toml}")).unwrap();
    let body =
        "hub: Tiny\nV3 -- hub.VDD\nGND -- hub.VSS\nradio: Tiny\nV3 -- radio.VDD\nGND -- radio.VSS\nhub.uart(link) -- radio.uart(host)";
    project.overlay.insert("hw/main.nhl".into(), device(&format!("{body}\n{more}")));
    compile(&project)
}

const TWO_PROGRAMS: &str = "defines = { SHARED = \"1\", SPEED = \"1\" }\n[firmware.radio]\nsources = [\"fw/radio.c\"]\ndefines = { SPEED = \"2\" }\n\
     [firmware.hub]\nsources = [\"fw/hub.c\"]\n";

#[test]
fn every_controller_has_firmware_of_its_own() {
    let c = two_controllers(TWO_PROGRAMS, "hub.out(led) -- r: Res(1k) -- GND\nradio.out(led) -- s: Res(1k) -- GND");
    let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
    let [hub, radio] = ["hub", "radio"].map(|p| d.part_by_path(p).unwrap());
    assert_eq!(d.mcus().collect::<Vec<_>>(), [hub, radio]);
    let text = |chip| {
        let f = d.firmware_of(chip).unwrap();
        (f.sources.join(" "), f.defines.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" "))
    };
    assert_eq!(text(hub), ("fw/hub.c".into(), "SHARED=1 SPEED=1".into()));
    assert_eq!(text(radio), ("fw/radio.c".into(), "SHARED=1 SPEED=2".into()));

    // What one sends the other hears.
    let net = |name: &str| d.net_called(name).unwrap_or_else(|| panic!("no net {name}"));
    assert_eq!((net("hub.link.tx"), net("hub.link.rx")), (net("radio.host.rx"), net("radio.host.tx")));
    assert_ne!(net("hub.link.tx"), net("hub.link.rx"));
    // Both have a lamp of this name, which then belongs to neither.
    assert_eq!(d.net_called("led"), None);
    let behind = |r: &str| d.parts[d.part_by_path(r).unwrap()].pins[0].unwrap();
    assert_eq!((net("hub.led"), net("radio.led")), (behind("r"), behind("s")));

    // Each hears of its own functions, and of all parts.
    let told = |chip| d.defines(chip).into_iter().map(|m| m.name).collect::<Vec<_>>();
    let (of_hub, of_radio) = (told(hub), told(radio));
    let has = |all: &[String], what: &str| all.iter().any(|n| n == what || n.starts_with(&format!("{what}_")));
    assert_eq!(["LINK", "HOST", "LED", "R_OHMS", "S_OHMS"].map(|n| has(&of_hub, n)), [true, false, true, true, true], "{of_hub:?}");
    assert_eq!(["LINK", "HOST", "LED", "R_OHMS", "S_OHMS"].map(|n| has(&of_radio, n)), [false, true, true, true, true], "{of_radio:?}");
}

#[test]
fn firmware_that_does_not_say_whose_it_is() {
    let said = |toml: &str| {
        let c = two_controllers(toml, "r: Res(1k) -- GND\nV3 -- r");
        let all =
            c.diags.0.iter().filter(|d| d.is_error()).map(|d| format!("{} {}; {}", d.code, d.message, d.help.as_deref().unwrap_or("")));
        all.collect::<Vec<_>>()
    };
    assert_eq!(said("[firmware.hub]\nsources = [\"a.c\"]"), [""; 0]);
    assert_eq!(
        said("firmware = [\"a.c\"]"),
        [
            "C050 `firmware` in nihilo.toml does not say for which of 2 controllers it is; give each its own `sources = [..]` below [firmware.hub] and [firmware.radio]"
        ]
    );
    assert_eq!(
        said("[firmware.rado]\nsources = [\"a.c\"]"),
        ["C050 nihilo.toml has firmware for `rado`, which does not exist; did you mean `radio`?"]
    );
    assert_eq!(
        said("[firmware.r]\nsources = [\"a.c\"]"),
        ["C050 nihilo.toml has firmware for `r`, which is no microcontroller; it has [firmware.hub] and [firmware.radio]"]
    );
    assert_eq!(said("[firmware.hub]"), ["C050 [firmware.hub] in nihilo.toml names no `sources`; list the C files, or take it out"]);
}

/// A device with one controller may name it, and says so once.
#[test]
fn firmware_of_the_only_controller() {
    let of = |toml: &str, body: &str| {
        let mut project = Project::detached();
        project.registry = Registry::default();
        project.registry.add_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
        project.manifest = toml::from_str(&format!("[device]\nname = \"one\"\n{toml}")).unwrap();
        project.overlay.insert(
            "hw/main.nhl".into(),
            format!(
                "{HEAD}module Core {{\nport v 3.3V\nport g ground\nmcu: Tiny\nv -- mcu.VDD\ng -- mcu.VSS\n}}\n{}",
                &device(body)[HEAD.len()..]
            ),
        );
        compile(&project)
    };
    let errors =
        |c: Compiled| c.diags.0.into_iter().filter(Diag::is_error).map(|d| format!("{} {}", d.code, d.message)).collect::<Vec<_>>();
    let (short, long) = (of("firmware = [\"a.c\"]", MCU), of("[firmware.mcu]\nsources = [\"a.c\"]", MCU));
    assert!(short.design.is_some() && short.design == long.design);
    let nested = of("[firmware.\"hub.mcu\"]\nsources = [\"a.c\"]", "hub: Core\nV3 -- hub.v\nGND -- hub.g");
    assert_eq!(nested.design.map(|d| d.firmware.len()), Some(1), "{:#?}", nested.diags.0);
    assert_eq!(
        errors(of("firmware = [\"a.c\"]\n[firmware.mcu]\nsources = [\"a.c\"]", MCU)),
        ["C050 nihilo.toml has firmware for `mcu` twice"]
    );
    assert_eq!(errors(of("firmware = [\"a.c\"]", "V3 -- r: Res(1k) -- GND")), ["C050 there is firmware but no microcontroller to run it"]);
}

/// Signals that choose their pins one by one, and those for which any pin will do.
#[test]
fn a_map_may_leave_each_role_its_choice() {
    let chip = |functions: &str| {
        let pins: String = (1..=6).map(|i| format!("pin {i} P{i} bidir vih 2V vil 1V\n")).collect();
        format!("part Chip {{\nclass mcu\n{pins}{functions}\nfootprint \"F\" {{ dual 6 pitch 1mm span 2mm pad 1mm x 0.5mm }}\n}}\n")
    };
    let ports =
        "function i2c sda scl { map I2C1 { sda P1 P2; scl any; remap X 1; attr speed 3 } }\nfunction out pin { map { pin P3 P2 P1 } }";
    let d = design(&format!(
        "{}{}",
        chip(ports),
        device("u: Chip\nu.out(led, pin: P1) -- r: Res(1k) -- GND\nu.i2c(bus).sda -- s: Res(1k) -- V3")
    ));
    let bus = d.functions.iter().find(|f| f.label == "bus").unwrap();
    let names: Vec<&str> = bus.pins.iter().map(|(_, p)| d.def(bus.part).pins[*p].name.as_str()).collect();
    assert_eq!((names, bus.remap["X"], bus.attrs["speed"]), (vec!["P2", "P3"], 1, 3));

    let wrong = |functions: &str, code: &str| error(&format!("{}{}", chip(functions), device("u: Chip")), code);
    let none = "function i2c sda scl { map I2C1 { sda P1; scl any } }";
    assert!(wrong(none, "E022").starts_with("`any` means the pins that `function out` lists"));
    assert!(wrong("function uart tx rx { map U1 { tx P1 } }", "E022").starts_with("`map` names no pins for rx"));
    assert!(wrong("function uart tx rx { map U1 { tx P1; rx P2; tx P3 } }", "E041").starts_with("`tx` is given twice"));
    assert!(wrong("function uart tx rx { map U1 { tx P1; rx P2 P3 P2 } }", "E041").starts_with("P2 is given twice"));
    wrong("function uart tx rx { map U1 { tx P1; rx } }", "E021");
    wrong("function uart tx rx { map U1 { tx P1; rx P9 } }", "E040");
}

/// A load of the bench with a contact across it: its current is that of the resistor, however much the contact carries.
#[test]
fn the_current_of_one_way_of_two() {
    let source = |model: &str| {
        format!(
            "part Load {{
                class harness
                brief \"Load\"
                pin 1 P passive
                pin 2 N passive
                pin 3 X passive
                stimulus short 0 0..1 \"1 shorts it\"
                model {{ {model} }}
            }}
            device T {{
                net V 5V
                net GND ground
                harness {{ load: Load; load.P -- V; load.N -- GND }}
            }}
            scenario s for 1s {{ expect current load ..100mA; expect current load 0A..1A from 500ms }}"
        )
    };
    let told = |model: &str| {
        let mut p = Project::detached();
        p.overlay.insert(p.manifest.device.hardware.clone(), source(model));
        let found = compile(&p).diags.0;
        assert!(found.iter().all(|x| !x.is_error()), "{found:#?}");
        found.into_iter().filter(|x| x.code == "E071").map(|x| x.message).collect::<Vec<_>>()
    };
    let short = "switch s P N ron 1mohm roff 1Gohm closed short";
    let third = "resistor sense X N ohms 1k";
    // All that goes through a part with two ends counts.
    assert_eq!(told(&format!("resistor r P N ohms 1k; {short}")), [""; 0]);
    // Once, however often it is asked for.
    assert_eq!(
        told(&format!("resistor r P N ohms 1k; {short}; {third}")),
        ["the current of load is that of its `r` between V and GND; what flows through its `s` beside that is not counted"]
    );
    assert_eq!(told(&format!("{short}; {third}")), [""; 0]);
    assert_eq!(told(&format!("{short}; diode d N P is 1nA; {third}")), [""; 0]);
}
/// Two rows of pins, and what comes of the rules of the board.
#[test]
fn fine_pins_get_finer_rules() {
    let rules = |pitch: f64, board: &str| {
        let pads: String = (0..4).map(|k| format!("pad {} rect 0.2mm x 0.8mm at {}mm 0mm\n", k + 1, k as f64 * pitch)).collect();
        let pins: String = (1..=4).map(|k| format!("pin {k} P{k} passive\n")).collect();
        let part = format!(
            "part Fine {{\nclass other\nbrief \"Fine\"\n{pins}footprint \"Fine\" {{\n{pads}courtyard 4mm x 4mm\n}}\nbody 2mm x 2mm x 1mm leads 0.3mm\n}}\n"
        );
        let body = "V3 -- fine: Fine\nfine.P2 -- r: Res(1k) -- GND\nfine.P3 -- GND\nfine.P4 -- V5\nboard { size 30mm x 30mm\n";
        let wired = body.replace("V3 -- fine: Fine", "fine: Fine\nfine.P1 -- V3");
        let d = design(&device(&format!("{wired}{board} }}")).replace("device T", &format!("{part}device T")));
        let told: Vec<String> = d.notes.iter().filter(|n| n.code == "I006").map(|n| n.message.clone()).collect();
        let r = &d.board.rules;
        ([r.track_mm, r.clearance_mm, r.via_mm, r.via_drill_mm], told)
    };
    let usual = [0.2, 0.2, 0.6, 0.3];
    let text = "took `rules { track 0.15mm; clearance 0.15mm; via 0.5mm drill 0.3mm }`: the pins of fine are 0.4 mm apart";
    assert_eq!(rules(0.4, ""), ([0.15, 0.15, 0.5, 0.3], vec![text.to_string()]));
    assert_eq!(rules(0.45, ""), (usual, vec![]));
    // Whoever says one of them has thought of all.
    assert_eq!(rules(0.4, "rules { clearance 0.18mm }"), ([0.2, 0.18, 0.6, 0.3], vec![]));
    assert_eq!(rules(0.4, "rules { edge 0.4mm }").0, [0.15, 0.15, 0.5, 0.3]);
    // Copper of 70 um is not etched as finely.
    assert_eq!(rules(0.4, "copper 70um").0, [0.16, 0.16, 0.5, 0.3]);
}

/// Chips and resistors on two sides. `Bench` is a source beside the board.
const FAR: &str = "net FGND ground\nnet F3 3.3V over FGND\nnet LONE over FGND\nfar: Probe\nfar.VDD -- F3\nfar.VSS -- FGND\n\
                   far.SDA -- up: Res(1k) -- F3\nfar.SCL -- a: Res(1k) -- b: Res(1k) -- FGND\nmcu: Tiny\nV3 -- mcu.VDD\nGND -- mcu.VSS\n\
                   V5 -- c: Res(1k) -- d: Res(1k) -- GND\nLONE -- e: Res(1k) -- F3";

#[test]
fn every_net_counts_from_the_ground_of_its_side() {
    let d = design(&device(FAR));
    let net = |name: &str| d.net_called(name).unwrap_or_else(|| panic!("no net {name}"));
    let (ground, far) = (net("GND"), net("FGND"));
    assert_eq!((d.ground, d.further_grounds().collect::<Vec<_>>()), (ground, vec![far]));
    for (name, own) in [
        ("V3", ground),
        ("V5", ground),
        ("GND", ground),
        ("c.B", ground),
        ("FGND", far),
        ("F3", far),
        ("LONE", far),
        ("far.SDA", far),
        ("far.SCL", far),
        ("a.B", far),
    ] {
        assert_eq!(d.nets[d.ground_of(net(name))].name, d.nets[own].name, "{name}");
    }
    // What is added for a chip stands on its side.
    let cap = d.parts.iter().find(|p| p.path == "far.c_vdd").expect("a capacitor for the chip on the far side");
    assert_eq!(cap.pins, [Some(net("F3")), Some(far)]);
    assert!(d.is_zero(far) && d.is_zero(ground) && !d.is_zero(net("F3")));
    // With one ground nothing is different from before.
    let one = design(&device("V5 -- c: Res(1k) -- d: Res(1k) -- GND"));
    assert!(one.nets.iter().all(|n| n.over.is_none() && !n.apart) && one.further_grounds().next().is_none());
}

#[test]
fn the_first_ground_is_the_one_of_the_device() {
    let source = "module Side { port g ground; port v 3.3V; v -- r: Res(1k) -- g }\n";
    let body = "one: Side\none.g -- FGND\none.v -- F3\nnet GND ground\nnet FGND ground\nnet F3 3.3V over FGND\nnet V3 3.3V\nV3 -- r: Res(1k) -- GND";
    let d = design(&format!("{HEAD}{source}device T {{\n{body}\n}}\n"));
    assert_eq!(d.nets[d.ground].name, "GND");
    assert_eq!(d.nets[d.ground_of(d.net_called("F3").unwrap())].name, "FGND");
}

#[test]
fn a_second_ground_has_to_be_meant() {
    // Forgotten, as before.
    let text = error(&device("net AGND ground\nAGND -- r: Res(1k) -- V3\nGND -- r2: Res(1k) -- V3"), "E022");
    assert!(text.contains("write `GND -- AGND`") && text.contains("net F24 24V over AGND"), "{text}");
    // Two names of one ground stay that.
    let d = design(&device("net AGND ground\nnet A3 3.3V over AGND\nAGND -- GND\nA3 -- r: Res(1k) -- GND"));
    assert!(d.further_grounds().next().is_none() && d.nets.iter().all(|n| n.over.is_none()));
    assert!(error(&device("net F3 3.3V over FGND\nF3 -- r: Res(1k) -- GND"), "E021").contains("FGND is no net here"));
    assert!(error(&device("net F3 3.3V over V3\nF3 -- r: Res(1k) -- GND"), "E021").contains("V3 is no ground"));
    assert_eq!(codes(&device("net F3 3.3V over\nF3 -- r: Res(1k) -- GND"))[0], "E021");
    assert_eq!(codes(&device("net FGND ground over GND\nFGND -- GND"))[0], "E021");
}

#[test]
fn one_supply_counts_from_one_ground() {
    let source = "module Side { port g ground; port v 3.3V; v -- r: Res(1k) -- g }\n";
    let wired = |net: &str| {
        format!(
            "{HEAD}{source}device T {{\nnet GND ground\nnet FGND ground\n{net}\none: Side\none.g -- FGND\none.v -- F3\nnet V5 5V over FGND\nV5 -- r: Res(1k) -- FGND\n}}\n"
        )
    };
    assert!(design(&wired("net F3 3.3V over FGND")).further_grounds().count() == 1);
    let text = error(&wired("net F3 3.3V"), "E050");
    assert!(text.contains("F3 counts from GND") && text.contains("over FGND"), "{text}");
}

#[test]
fn a_voltage_between_the_grounds_is_refused_by_name() {
    let play =
        |joint: &str, what: &str| device(&format!("{FAR}\n{joint}")) + &format!("scenario s for 1ms {{ expect volts {what} 0V..5V }}\n");
    // A source, a switch or a way through a part of the other side holds them; a resistor or a capacitor over the gap does not.
    let held = "harness { lift: Bench\nlift.P -- FGND\nlift.N -- GND }";
    let text = error(&play(held, "F3"), "E085");
    assert!(text.contains("the voltage of F3 counts from FGND, which something holds against GND"), "{text}");
    assert!(run(&play(held, "V3")).design.is_some());
    assert!(!design(&device(&format!("{FAR}\n{held}"))).is_zero(design(&device(&format!("{FAR}\n{held}"))).net_called("FGND").unwrap()));
    for free in ["", "FGND -- gap: Cap(100nF) -- GND", "FGND -- bleeds: Res(10k) -- GND\nFGND -- gap: Cap(100nF) -- GND"] {
        assert!(run(&play(free, "F3")).design.is_some(), "{free}: {:#?}", run(&play(free, "F3")).diags.0);
    }
}

/// A capacitor from the supply of one side to the ground of the other would join them.
#[test]
fn what_is_added_stays_on_its_side() {
    let gap = "package \"1.0.0\"\npart Gap {\nclass logic\npin 1 VA power-in operating 3V..5.5V\npin 2 GA ground\npin 3 GB ground\n\
               pin 4 VB power-in against GB operating 3V..5.5V\npin 5 IA input supply VA vih 0.7 vil 0.3\npin 6 IB input against GB supply VB vih 0.7 vil 0.3\n\
               need decoupling VA 100nF\nneed decoupling VB 100nF\nneed pull-down IA 10k\nneed pull-down IB 10k\n\
               footprint \"g\" { dual 6 pitch 1.27mm span 5mm pad 1mm x 0.5mm }\n}\n";
    let body = |near: (&str, &str), far: (&str, &str)| {
        format!(
            "use chip/gap\n{}",
            device(&format!(
                "net FGND ground\nnet F3 3.3V over FGND\ng: Gap\ng.V{0} -- V3\ng.G{0} -- GND\ng.V{1} -- {2}\ng.G{1} -- {3}",
                near.0, near.1, far.0, far.1
            ))
        )
    };
    for (near, far_side) in [("A", "B"), ("B", "A")] {
        let c = run_with(&[("chip/gap", gap.into())], &body((near, far_side), ("F3", "FGND")));
        let d = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
        let pins = |path: &str| d.parts[d.part_by_path(path).unwrap_or_else(|| panic!("no {path}"))].pins.clone();
        let (far, side) = (d.net_called("FGND"), far_side.to_lowercase());
        assert_eq!((pins(&format!("g.c_v{side}"))[1], pins(&format!("g.r_i{side}"))[1]), (far, far));
        let side = near.to_lowercase();
        assert_eq!((pins(&format!("g.c_v{side}"))[1], pins(&format!("g.r_i{side}"))[1]), (Some(d.ground), Some(d.ground)));
        assert!(d.is_zero(far.unwrap()));
    }
}
