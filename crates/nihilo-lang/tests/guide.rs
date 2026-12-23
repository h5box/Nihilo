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
    let supply = format!("package \"1.0.0\"\nuse passive\nuse connector/usb-c\n{}", example("module UsbPower {"));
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
        "use my/sensor\nuse my/supply\nuse my/parts\ndevice T {\nnet GND ground\nnet V 3.3V\nusb: UsbPower(limit: 1A)
         usb.gnd -- GND\nenv: Sht40\nenv.VDD -- V\nenv.VSS -- GND\nenv.SDA -- V\nenv.SCL -- V
         coil: Coil\ncoil.P -- V\ncoil.N -- GND\nsocket: Socket\nsocket.VBUS -- V\nsocket.SHELL -- GND
         chip: Chip\nchip.pwm(tone) -- r: Res(1k) -- GND\n}",
    );
}
