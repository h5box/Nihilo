//! The bus servo of `registry/servo/sts3215` against its datasheets, the manual of its protocol,
//! what others measured on it, and the program that most people drive it with. The programs are in
//! `servo/`.
//!
//! `NIHILO_LEROBOT` names an interpreter that has what `tools/lerobot.txt` lists.

use nihilo_lang::Project;
use nihilo_native::HEADERS;
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use nihilo_native::names::model_header;
use std::path::{Path, PathBuf};
use std::process::Command;

const PACKAGE: &str = "servo/sts3215";
const DEVICE: &str = "
use servo/sts3215
device Two {
    net V12 12V
    net GND ground
    a: Sts3215C018(id: 3)
    a.VCC -- V12
    a.GND -- GND
    b: Sts3215C001
    b.GND -- GND
}
";

/// The numbers of the motor in the order of `motor_kind`.
const MOTOR: &str = "kt ohms inertia viscous friction by_motor by_load still still_by_motor still_by_load still_by_motor2 \
                     still_by_load2 slow steep gear";

struct Shop {
    project: Project,
    design: nihilo_ir::Design,
    cc: Cc,
}

impl Shop {
    fn new() -> Shop {
        let mut project = Project::detached();
        project.overlay.insert(project.manifest.device.hardware.clone(), DEVICE.into());
        let compiled = nihilo_lang::compile(&project);
        let design = compiled.design.unwrap_or_else(|| panic!("{:?}", compiled.diags));
        Shop { project, design, cc: Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("servo")).unwrap() }
    }

    fn number(&self, servo: &str, param: &str) -> f64 {
        let part = &self.design.parts[self.design.part_by_path(servo).unwrap()];
        part.params.get(param).unwrap_or_else(|| panic!("the package has no `{param}`")).value
    }

    /// Both servos of the package, for programs that use the servo without the simulator.
    fn kinds(&self) -> String {
        let row = |servo| {
            let n = |names: &str| names.split(' ').map(|p| format!("{:?}", self.number(servo, p))).collect::<Vec<_>>().join(", ");
            format!("{{{{{}}}, {}}},\n", n(MOTOR), n("gain speed volts_max idle"))
        };
        format!("static const sts_kind KINDS[] = {{\n{}{}}};\n", row("a"), row("b"))
    }

    fn own(&self, names: &[&str]) -> Vec<(String, String)> {
        let package = self.project.registry.get(PACKAGE).unwrap();
        let mut files: Vec<_> = names.iter().map(|n| (n.to_string(), package.text(n).unwrap().to_string())).collect();
        files.push(("kinds.h".into(), self.kinds()));
        let math = [("nh_math.h", include_str!("../rt/nh_math.h")), ("nh_math.c", include_str!("../rt/nh_math.c"))];
        files.extend(math.map(|(name, text)| (name.into(), text.into())));
        files
    }

    fn build(&self, files: &[(String, String)], flags: &[&str]) -> PathBuf {
        let dir = self.cc.directory(files.iter().map(|(n, t)| (n, t))).unwrap();
        let mut all: Vec<String> = HOST_FLAGS.iter().chain(flags).map(|s| s.to_string()).collect();
        all.push(format!("-I{}", dir.display()));
        let sources = files.iter().filter(|(n, _)| n.ends_with(".c"));
        let units: Vec<_> = sources.map(|(n, _)| (dir.join(n), all.clone())).collect();
        let objects: Vec<PathBuf> = self.cc.objects(&units, Key::Path).unwrap().into_iter().map(|b| b.path).collect();
        self.cc.link(&objects, &["-lm"], "exe").unwrap()
    }

    fn program(&self, name: &str, text: &str) -> PathBuf {
        let mut files = self.own(&["sts.h", "motor.h"]);
        files.push((name.into(), text.into()));
        self.build(&files, &["-Wno-unused-function"])
    }

    /// `text` with the firmware of `examples/arm-driver` that needs no board.
    fn guarded(&self, text: &str) -> PathBuf {
        let mut files = self.own(&["sts.h", "motor.h"]);
        let library = self.project.registry.get("firmware/sts-servo").unwrap();
        files.extend(["sts_servo.h", "sts_servo.c"].map(|n| (n.to_string(), library.text(n).unwrap().to_string())));
        files.push(("guard.h".into(), include_str!("../../../examples/arm-driver/fw/guard.h").into()));
        files.push(("guard.c".into(), include_str!("../../../examples/arm-driver/fw/guard.c").into()));
        files.push(("main.c".into(), text.into()));
        self.build(&files, &["-Wno-unused-function", "-DGUARDED"])
    }
}

fn run(program: &mut Command) -> String {
    let out = program.output().unwrap();
    let said = [out.stdout.as_slice(), out.stderr.as_slice()].concat();
    let said = String::from_utf8_lossy(&said).into_owned();
    assert!(out.status.success(), "{}: {said}", out.status);
    said
}

/// Runs a Python program of `servo/` if the interpreter has the module.
fn referee(script: &str, module: &str, args: &[&Path]) {
    let python = std::env::var("NIHILO_LEROBOT").unwrap_or_else(|_| "python3".into());
    let there = Command::new(&python).args(["-c", &format!("import {module}")]).output();
    if !there.is_ok_and(|o| o.status.success()) {
        println!("skipped: no Python with {module} (set NIHILO_LEROBOT, see tools/lerobot.txt)");
        return;
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/servo").join(script);
    println!("{}", run(Command::new(python).arg(script).args(args)));
}

#[test]
fn datasheet_and_manual() {
    let shop = Shop::new();
    println!("{}", run(&mut Command::new(shop.program("datasheet.c", include_str!("servo/datasheet.c")))));
}

#[test]
fn wire() {
    let shop = Shop::new();
    let servo = shop.design.part_by_path("a").unwrap();
    let mut names = model_header(&shop.design, servo);
    for (name, value) in &shop.design.parts[servo].params {
        names += &format!("#define START_{} {:?}\n", name.to_uppercase(), value.value);
    }
    let mut files = shop.own(&["sts3215.c", "sts.h", "motor.h"]);
    files.extend(HEADERS.iter().map(|(n, t)| (n.to_string(), t.to_string())));
    let bench = [("bench.h", include_str!("bench/bench.h")), ("bench.c", include_str!("bench/bench.c"))];
    files.extend(bench.map(|(n, t)| (n.to_string(), t.to_string())));
    files.push(("names.h".into(), names));
    files.push(("wire.c".into(), include_str!("servo/wire.c").into()));
    let dir = shop.cc.directory(files.iter().map(|(n, t)| (n, t))).unwrap();
    let exe = shop.build(&files, &["-include", &format!("{}/names.h", dir.display())]);
    run(&mut Command::new(exe));
}

/// The firmware of `examples/arm-driver` between a computer and simulated servos, without its board.
#[test]
fn guard_of_the_arm() {
    let shop = Shop::new();
    println!("{}", run(&mut Command::new(shop.guarded(include_str!("servo/guard.c")))));
}

/// The same pendulum in both simulations.
#[test]
fn moves_like_the_servos_that_were_measured() {
    let shop = Shop::new();
    let numbers = |servo: &str| shop.design.parts[shop.design.part_by_path(servo).unwrap()].params.iter();
    let numbers = |servo| numbers(servo).map(|(name, q)| format!("{name:?}: {:?}", q.value)).collect::<Vec<_>>().join(", ");
    let kinds = format!("{{\"12V\": {{{}}}, \"7.4V\": {{{}}}}}", numbers("a"), numbers("b"));
    let program = shop.program("track.c", include_str!("servo/track.c"));
    let table = program.with_file_name("kinds.json");
    std::fs::write(&table, kinds).unwrap();
    referee("bam_referee.py", "bam", &[&program, &table]);
}

#[test]
fn lerobot_cannot_tell_it_from_a_real_arm() {
    let shop = Shop::new();
    let server = include_str!("servo/bus_server.c");
    // Both at once: they wait most of the time.
    std::thread::scope(|s| {
        let (bare, guarded) = (shop.program("bus_server.c", server), shop.guarded(server));
        s.spawn(move || referee("lerobot_referee.py", "lerobot", &[&bare]));
        let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/arm-driver/computer");
        s.spawn(move || referee("lerobot_referee.py", "lerobot", &[&guarded, &tools]));
    });
}
