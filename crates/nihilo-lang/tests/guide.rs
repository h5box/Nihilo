//! `docs/LANGUAGE.md` is what an agent learns the language from. Its examples
//! are put together and compiled here.

use nihilo_lang::{Package, Project, compile, describe};

const GUIDE: &str = include_str!("../../../docs/LANGUAGE.md");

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

fn package(path: &str, text: &str, files: &[&str]) -> Package {
    let extra = files.iter().map(|f| (f.to_string(), Vec::new().into()));
    let files = extra.chain([("package.nhl".to_string(), text.as_bytes().to_vec().into())]).collect();
    Package { path: path.into(), files }
}

#[test]
fn the_device_compiles() {
    let source = format!(
        "{}\n{}\n{}\n{}\n}}\n{}\n{}",
        example("device Sentinel {").trim_end().strip_suffix('}').unwrap(),
        example("board {"),
        example("enclosure {"),
        example("harness {"),
        example("scenario too-hot"),
        example("scenario relay"),
    );
    compiles(&mut Project::detached(), &source);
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
    let (file, wanted) = ("packages/sensor/bh1750/package.nhl", "use sensor/bh1750");
    for text in [GUIDE, AGENTS] {
        assert!(text.contains(file) && text.contains(wanted));
    }
    let root = std::env::temp_dir().join(format!("nihilo-guide-{}", std::process::id()));
    let write = |name: &str, text: &str| {
        std::fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
        std::fs::write(root.join(name), text).unwrap();
    };
    write("nihilo.toml", "[device]\nname = \"x\"\nversion = \"0.1.0\"\n");
    write("hw/main.nhl", &format!("{wanted}\ndevice T {{\nnet GND ground\nnet V 3.3V\nV -- s: Bh1750 -- GND\n}}"));
    let load = || compile(&Project::load(&root).unwrap());

    let missing = load().diags.0;
    let help = missing.iter().find(|d| d.code == "E010").and_then(|d| d.help.clone()).unwrap();
    assert!(help.contains(file), "{help}");
    write(file, "package \"1.0.0\"\nmodule Bh1750 {\nport a\n}\n");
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
