//! `docs/LANGUAGE.md` and `docs/PACKAGES.md` are what an agent learns the language from. Their
//! examples are put together and compiled here.

use nihilo_lang::{Package, Project, compile, describe};

/// The page of whoever writes a device, and then that of whoever writes a part.
const GUIDE: &str = concat!(include_str!("../../../docs/LANGUAGE.md"), "\n", include_str!("../../../docs/PACKAGES.md"));

/// The first example that contains `mark`.
fn example(mark: &str) -> &'static str {
    let mut blocks = GUIDE.split("\n```").skip(1).step_by(2).filter_map(|b| b.split_once('\n'));
    blocks.find(|(_, b)| b.contains(mark)).unwrap_or_else(|| panic!("no example with {mark:?}")).1
}

fn compiles(project: &mut Project, source: &str) {
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let compiled = compile(project);
    let sources = [("hw/main.nhl".to_string(), source.to_string())].into();
    assert!(compiled.design.is_some(), "\n{}", compiled.diags.render(&sources));
}

/// The code of the guide between backticks, without the examples that have lines of their own.
fn code_in_lines() -> Vec<&'static str> {
    let text = GUIDE.split("\n```").step_by(2);
    text.flat_map(|t| t.split('`').skip(1).step_by(2)).collect()
}

#[test]
fn a_part_in_a_line_of_the_guide_can_be_bought() {
    let parts: Vec<&str> = code_in_lines().into_iter().filter(|c| c.starts_with("Res(") || c.starts_with("Cap(")).collect();
    assert!(parts.len() >= 4, "{parts:?}");
    for part in parts {
        let source = format!("use passive\ndevice T {{\nnet GND ground\nnet V 3.3V\nV -- x: {part} -- GND\n}}");
        compiles(&mut Project::detached(), &source);
    }
}

/// Where the compiler does not know a word, it lists those that it knows. The guide has to have
/// each of them, or nobody learns what is possible.
#[test]
fn the_guide_has_every_word_that_the_compiler_offers() {
    let device = |body: &str| format!("use passive\ndevice T {{\nnet GND ground\nt: TestPoint\n{body}\n}}\n");
    let part = |body: &str| {
        let pins = "pin 1 A passive\npin 2 B passive\npin 3 C passive\npin 4 D passive";
        format!("part P {{\nclass logic\n{pins}\n{body}\n}}\ndevice T {{\nnet GND ground\n}}\n")
    };
    let solid = |body: &str| format!("{}solid S {{\n{body}\n}}\n", device(""));
    let story = |body: &str| format!("{}scenario s for 1s {{\n{body}\n}}\n", device(""));
    let elements = ["resistor", "capacitor", "inductor", "diode", "nmos", "pmos", "ldo", "switch", "supply", "load"];
    let terminals = |element: &str| match element {
        "nmos" | "pmos" => "A B C",
        "ldo" => "A B C D",
        _ => "A B",
    };
    // The unknown word is far from any other, or the compiler would name only that one.
    let mut sources = vec![
        "qqqqqqqq".to_string(),
        device("qqqqqqqq 1"),
        device("m: M").replace("device T", "module M { qqqqqqqq 1 }\ndevice T"),
        device("board { qqqqqqqq 1 }"),
        device("board { color qqqqqqqq }"),
        device("board { finish qqqqqqqq }"),
        device("board { rules { qqqqqqqq 1mm } }"),
        device("board { place t edge qqqqqqqq }"),
        device("enclosure { qqqqqqqq 1mm }"),
        device("limits { qqqqqqqq 1 }"),
        device("evolve { qqqqqqqq 1 }"),
        solid("qqqqqqqq 1"),
        solid("made qqqqqqqq"),
        solid("cut qqqqqqqq a"),
        solid("plate a 1mm { qqqqqqqq 1mm }"),
        solid("box a 1mm x 1mm x 1mm along qqqqqqqq"),
        solid("gear a qqqqqqqq"),
        solid("qqqqqqqq 1").replace("solid S", "gear S"),
        part("mount { qqqqqqqq 1 }"),
        story("qqqqqqqq 1"),
        story("at 0s qqqqqqqq 1"),
        part("qqqqqqqq 1"),
        part("class qqqqqqqq"),
        part("param p qqqqqqqq"),
        part("pin 5 E qqqqqqqq"),
        part("pin 5 E passive qqqqqqqq"),
        part("cell c { qqqqqqqq 1 }"),
        part("port p qqqqqqqq { a A }"),
        part("function pwm out { qqqqqqqq A }"),
        part("function pwm out { map A { qqqqqqqq a 1 } }"),
        part("rating { qqqqqqqq 1 }"),
        part("source { qqqqqqqq 1 }"),
        part("source { lifecycle qqqqqqqq }"),
        part("mcu { qqqqqqqq 1 }"),
        part("model { qqqqqqqq a A B }"),
        part("opening qqqqqqqq 1mm x 1mm"),
        part("footprint \"f\" { qqqqqqqq 1 }"),
        part("footprint \"f\" { pad 1 qqqqqqqq 1mm x 1mm at 0mm 0mm }"),
    ];
    sources.extend(elements.map(|e| part(&format!("model {{ {e} x {} qqqqqqqq 1 }}", terminals(e)))));

    let code: Vec<&str> = GUIDE.split("\n```").skip(1).step_by(2).chain(code_in_lines()).collect();
    let words: std::collections::BTreeSet<&str> =
        code.iter().flat_map(|c| c.split(|c: char| !(c.is_alphanumeric() || "_-".contains(c)))).collect();
    let mut missing = Vec::new();
    for source in sources {
        let mut project = Project::detached();
        project.overlay.insert("hw/main.nhl".into(), source.clone());
        let found = compile(&project).diags;
        let lists = found.0.iter().filter_map(|d| d.help.as_deref());
        let offered: Vec<&str> =
            lists.filter_map(|h| h.strip_prefix("known here: ").or(h.strip_prefix("one of "))).flat_map(|l| l.split(", ")).collect();
        assert!(!offered.is_empty(), "nothing is offered for\n{source}");
        missing.extend(offered.into_iter().filter(|w| !words.contains(w)).map(str::to_string));
    }
    assert_eq!(missing, [""; 0]);
}

/// And the other way round: whoever mistypes an attribute of a pin looks for it in that list.
#[test]
fn every_attribute_of_a_pin_in_the_guide_is_offered() {
    let pins = GUIDE.split("\n## ").find(|chapter| chapter.starts_with("Pins\n")).unwrap();
    // `- `drive 40ohm`, `pull 45k`: what they say`
    let named = pins.lines().filter_map(|l| l.strip_prefix("- ")?.split_once("`:")).flat_map(|(all, _)| all.split('`').skip(1).step_by(2));
    let named: std::collections::BTreeSet<&str> = named.filter_map(|code| code.split(' ').next()).collect();
    assert!(named.len() > 15, "{named:?}");
    let mut project = Project::detached();
    let source = "part P {\nclass logic\npin 1 A passive qqqqqqqq\n}\ndevice T {\nnet GND ground\n}\n";
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let found = compile(&project).diags;
    let list = found.0.iter().find_map(|d| d.help.as_deref()?.strip_prefix("known here: ")).unwrap_or_else(|| panic!("{found:?}"));
    let offered: Vec<&str> = list.split(", ").collect();
    let missing: Vec<&&str> = named.iter().filter(|w| !offered.contains(w)).collect();
    assert!(missing.is_empty(), "{missing:?} of {list}");
}

fn package(path: &str, text: &str, files: &[&str]) -> Package {
    let extra = files.iter().map(|f| (f.to_string(), Vec::new().into()));
    let files = extra.chain([("package.nhl".to_string(), text.as_bytes().to_vec().into())]).collect();
    Package { path: path.into(), files }
}

#[test]
fn the_device_compiles() {
    let source = format!(
        "{}\n{}\n{}\n{}\n}}\n{}\n{}\n{}",
        example("device Sentinel {").trim_end().strip_suffix('}').unwrap(),
        example("board {"),
        example("enclosure {"),
        example("harness {"),
        example("scenario too-hot"),
        example("scenario loose-joint"),
        example("scenario relay"),
    );
    compiles(&mut Project::detached(), &source);
}

#[test]
fn the_solid_compiles() {
    let source = format!("device T {{\nnet GND ground\nt: TestPoint\nt.P -- GND\n}}\n{}", example("solid Shoulder {"));
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source);
    let compiled = compile(&project);
    assert_eq!((compiled.solids.len(), compiled.diags.has_errors()), (1, false), "{:#?}", compiled.diags.0);
    assert_eq!(compiled.solids[0].features.len(), 10);
}

#[test]
fn the_packages_compile() {
    let mut project = Project::detached();
    let sensor = example("part Sht40 {");
    project.registry.insert(package("my/sensor", sensor, &["sht40.c", "sht40_drv.c", "sht40_drv.h"]));
    let supply = format!("package \"1.0.0\"\nuse passive\nuse connector/usb-c\n{}", example("module UsbInput {"));
    project.registry.insert(package("my/supply", &supply, &[]));
    // Everything a part definition may contain, each example in its place.
    let part = |name: &str, pins: &str, body: &str| {
        format!("part {name} {{\n class logic\n{pins}\n{body}\n source {{ maker \"x\"; mpn \"{name}\" }}\n}}\n")
    };
    let footprints = example("footprint \"0603\" {");
    let (small, socket) = footprints.split_at(footprints.find("footprint \"USB-C\"").unwrap());
    let two = "pin 1 P passive\npin 2 N passive";
    let parts = [
        part("Coil", two, &format!("{}\n{small}", example("resistor coil P m"))),
        part("Socket", "pin A4 VBUS passive\npin S1 SHELL passive", socket),
        part(
            "Chip",
            "cell io { vih 2V; vil 0.8V }\npin 1 PD2 bidir cell io\npin 2 PC6 bidir cell io",
            &format!("{}\n{small}", example("function pwm out")),
        ),
    ];
    project.registry.insert(package("my/parts", &format!("package \"1.0.0\"\n{}", parts.concat()), &[]));
    for path in ["my/sensor", "my/supply", "my/parts"] {
        if let Err(d) = describe(&project, path) {
            panic!("{path}\n{}", d.render(&Default::default()));
        }
    }

    compiles(
        &mut project,
        "use my/sensor\nuse my/supply\nuse my/parts\ndevice T {\nnet GND ground\nnet V 3.3V\nusb: UsbInput(limit: 1A)
         usb.gnd -- GND\nenv: Sht40\nenv.VDD -- V\nenv.VSS -- GND\nenv.SDA -- V\nenv.SCL -- V
         coil: Coil\ncoil.P -- V\ncoil.N -- GND\nsocket: Socket\nsocket.VBUS -- V\nsocket.SHELL -- GND
         chip: Chip\nchip.pwm(tone) -- r: Res(1k) -- GND\n}",
    );
}

/// The file that both texts name is where the statement they show finds it.
#[test]
fn a_package_of_the_project_lies_where_the_guide_says() {
    const AGENTS: &str = include_str!("../../nihilo/templates/blank/AGENTS.md");
    let (file, wanted) = ("packages/my/level/package.nhl", "use my/level");
    for text in [GUIDE, AGENTS] {
        assert!(text.contains(file) && text.contains(wanted));
    }
    let root = std::env::temp_dir().join(format!("nihilo-guide-{}", std::process::id()));
    let write = |name: &str, text: &str| {
        std::fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
        std::fs::write(root.join(name), text).unwrap();
    };
    write("nihilo.toml", "[device]\nname = \"x\"\nversion = \"0.1.0\"\n");
    write("hw/main.nhl", &format!("{wanted}\ndevice T {{\nnet GND ground\nnet V 3.3V\nV -- s: Level -- GND\n}}"));
    let load = || compile(&Project::load(&root).unwrap());

    let missing = load().diags.0;
    let help = missing.iter().find(|d| d.code == "E010").and_then(|d| d.help.clone()).unwrap();
    assert!(help.contains(file), "{help}");
    write(file, "package \"1.0.0\"\nmodule Level {\nport a\n}\n");
    let found = load().diags.0;
    assert!(found.iter().all(|d| d.code != "E010"), "{found:?}");
    std::fs::remove_dir_all(root).unwrap();
}

/// Whoever copies an example gets the module it shows, not one of the registry.
#[test]
fn examples_do_not_take_names_of_the_registry() {
    let project = Project::detached();
    let taken: Vec<String> = project
        .registry
        .paths()
        .filter_map(|path| describe(&project, path).ok())
        .flat_map(|p| p.parts.into_iter().map(|part| part.def.name).chain(p.modules.into_iter().map(|m| m.name)))
        .collect();
    assert!(taken.iter().any(|name| name == "UsbPower"));
    let defined = GUIDE.lines().filter_map(|l| l.strip_prefix("module ")?.split(' ').next());
    let twice: Vec<&str> = defined.filter(|name| taken.iter().any(|t| t == name)).collect();
    assert!(twice.is_empty(), "{twice:?}");
}
