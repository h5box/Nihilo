//! `examples/wifi-lamp` and `examples/room-climate`: their scenarios on both fidelities, and what the driver of their
//! module has to notice.

use nihilo_ir::{Design, Diag, Fidelity, TestAction};
use nihilo_lab::plan::bench::{Bench, Reading, Room, Stand};
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build_firmware, build_with, findings, run_scenario};
use std::path::Path;

fn lamp() -> Project {
    example("wifi-lamp")
}

fn example(name: &str) -> Project {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let mut project = Project::load(&root.join("examples").join(name)).unwrap();
    project.registry.add_dir(&root.join("registry"));
    project
}

/// Something in a file of the project or of a package put in the place of something that stands there once.
fn replaced(text: &str, old: &str, new: &str) -> String {
    assert_eq!(text.matches(old).count(), 1, "{old}");
    text.replace(old, new)
}

/// The errors of a run.
fn errors(project: &Project, scenario: &str) -> Vec<String> {
    let compiled = compile(project);
    assert!(!compiled.diags.0.iter().any(Diag::is_error), "{:?}", compiled.diags);
    let d: Design = compiled.design.unwrap();
    let firmware = build_firmware(project, &d).unwrap();
    let image = build_with(project, &d, firmware.as_ref()).unwrap();
    let sc = d.scenarios.iter().find(|s| s.name == scenario).unwrap();
    let played: Vec<_> = [Fidelity::Fast, Fidelity::Exact]
        .map(|fidelity| {
            let mut s = Session::start(&image, &d, &SessionOptions { fidelity, nodes: 1, chain: None }).unwrap();
            run_scenario(&mut s, &d, sc, &RunOptions::default()).unwrap()
        })
        .into();
    findings(&d, &played).0.into_iter().filter(Diag::is_error).map(|d| d.message).collect()
}

#[test]
fn it_does_what_its_source_says() {
    assert_eq!(errors(&lamp(), "switched"), [""; 0]);
    assert_eq!(errors(&lamp(), "gone-and-back"), [""; 0]);
}

/// The same device around another kind of core with other units.
fn on_esp32c3(project: &mut Project) {
    let source = std::fs::read_to_string(project.root.join("hw/main.nhl")).unwrap();
    let source = replaced(&source, "use mcu/ch32v003", "use mcu/esp32c3");
    let source = replaced(&source, "mcu: Ch32v003\n", "mcu: Esp32c3Mini1\n");
    let source = replaced(&source, "mcu.VDD -- V3V3\n", "mcu.3V3 -- V3V3\n");
    let wires = "mcu.GND -- GND\nV3V3 -- ren2: Res(10k) -- mcu.EN\nV3V3 -- r82: Res(10k) -- mcu.IO8\nmcu.IO9 -- tboot2: TestPoint\n";
    let source = replaced(&source, "mcu.VSS -- GND\n", wires);
    project.overlay.insert("hw/main.nhl".into(), source);
}

/// The driver knows no controller.
#[test]
fn another_controller() {
    let mut project = lamp();
    on_esp32c3(&mut project);
    assert_eq!(errors(&project, "switched"), [""; 0]);
    assert_eq!(errors(&project, "gone-and-back"), [""; 0]);
}

#[test]
fn a_room_reports() {
    let mut project = example("room-climate");
    for _ in 0..2 {
        for scenario in ["reports", "nobody-there", "gone-and-back", "unplugged"] {
            assert_eq!(errors(&project, scenario), [""; 0], "{scenario}");
        }
        on_esp32c3(&mut project);
    }
}

/// Whoever tests a finished board has no network. The light tells whether the sensor answers.
#[test]
fn a_room_without_its_sensor() {
    let mut project = example("room-climate");
    let source = std::fs::read_to_string(project.root.join("fw/main.c")).unwrap();
    project.overlay.insert("fw/main.c".into(), replaced(&source, "BOARD_ENV_ADDRESS", "0x12"));
    let told = errors(&project, "nobody-there");
    assert!(told.len() == 2 && told.iter().all(|t| t.contains("current waiting")), "{told:?}");
}

/// The light is what a meter at the jig sees of the sensor: about half of the voltage while it flashes. The network of the
/// scenarios is not there, or the light would go out on good boards as well.
#[test]
fn the_jig_sees_a_room_without_its_sensor() {
    let good = example("room-climate");
    let mut bad = example("room-climate");
    let source = std::fs::read_to_string(bad.root.join("fw/main.c")).unwrap();
    bad.overlay.insert("fw/main.c".into(), replaced(&source, "BOARD_ENV_ADDRESS", "0x12"));
    let volts = |project: &Project| -> Vec<f64> {
        let d = compile(project).design.unwrap();
        let firmware = build_firmware(project, &d).unwrap();
        let net = |name: &str| d.net_by_name(name).unwrap();
        let stand = Stand::new(project, &d, None, &firmware).unwrap();
        let mut b = Bench::new(&stand, &stand.design, Room::USUAL).unwrap();
        assert_eq!(b.step(&TestAction::Power { net: net("VBUS"), volts: 5.0, limit_amps: 0.5 }), Reading::Done);
        let flash = TestAction::Flash { net: net("mcu.PD1"), clock: None, image: String::new(), sha256: String::new() };
        assert_eq!(b.step(&flash), Reading::Done);
        let look = TestAction::MeasureVolts { net: net("rlight.B"), min: 0.0, max: 9.0 };
        let mut read = || {
            b.go(4.0).unwrap();
            let Reading::Number(v) = b.step(&look) else { panic!("no volts") };
            v
        };
        vec![read(), read()]
    };
    assert!(volts(&good).iter().all(|v| *v > 2.0), "{:?}", volts(&good));
    assert!(volts(&bad).iter().all(|v| (0.7..1.5).contains(v)), "{:?}", volts(&bad));
}

/// With the 120 s of the module the broker does not tell the will before the scenario ends.
#[test]
fn a_broker_that_is_told_no_time() {
    let mut project = example("room-climate");
    let source = std::fs::read_to_string(project.root.join("fw/main.c")).unwrap();
    project.overlay.insert("fw/main.c".into(), replaced(&source, ".alive_s = 20", ".alive_s = 0"));
    assert!(!errors(&project, "unplugged").is_empty());
}

/// A driver that overhears that the connection has gone waits for the server for ever.
#[test]
fn a_driver_that_does_not_listen() {
    let mut project = lamp();
    // Its lock names the driver that listens.
    project.any_package = true;
    let mut package = project.registry.get("radio/esp-at").unwrap().clone();
    let file = package.files.get_mut("esp_at_drv.c").unwrap();
    *file = replaced(std::str::from_utf8(file).unwrap(), r#"begins(m, "CLOSED")"#, r#"begins(m, "nothing")"#).into_bytes().into();
    project.registry.insert(package);
    assert!(!errors(&project, "gone-and-back").is_empty());
}
