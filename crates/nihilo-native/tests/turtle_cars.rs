//! `nihilo sim` plays one toy car for a minute; that one in sixty squares ends for no reason it does not see. So the program of the car walks here
//! with hundreds of cars, through the models of its own packages: examples/blind/turtle-car/many/many.c says what that leaves out.
//!
//! By hand, with other cars and steps: `NIHILO_CARS=15000 cargo test --release -p nihilo-native --test turtle_cars`.

mod cpu;

use cpu::{clang, directory, run};
use std::fmt::Write;
use std::path::Path;
use std::process::Command;

/// The numbers by which a model asks for the pins, stimuli and parameters of its part, as `package.nhl` lists them.
fn numbers(package: &str) -> String {
    let mut text = String::from("#pragma once\n#define ELEMENT_M 0\n#define ELEM_M_KT 0\n#define ELEMENT_LED 0\n#define ELEM_PT_AMPS 0\n");
    for (word, prefix, name) in [("pin", "PIN", 1), ("stimulus", "STIM", 0), ("param", "PARAM", 0)] {
        let of_word = package.lines().filter_map(|line| line.strip_prefix("    ")?.strip_prefix(word)?.strip_prefix(' '));
        for (n, line) in of_word.enumerate() {
            let name = line.split_whitespace().nth(name).unwrap().to_uppercase();
            writeln!(text, "#define {prefix}_{name} {n}").unwrap();
        }
    }
    text
}

#[test]
fn no_car_stops_on_a_table_where_nothing_is_in_its_way() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let car = here.join("../../examples/blind/turtle-car");
    let registry = here.join("../../registry");
    let dir = directory("turtle-cars");
    let mut flags: Vec<String> = ["-O2", "-D_GNU_SOURCE", "-ffp-contract=off", "-fno-strict-aliasing"].map(String::from).into();
    for include in
        [&dir, &car.join("many"), &here.join("fw"), &here.join("rt"), &registry.join("switch/ts1187a"), &registry.join("sounder/mlt8530")]
    {
        flags.push(format!("-I{}", include.display()));
    }
    let object = |source: &Path, name: &str, more: &[&str]| {
        let out = dir.join(format!("{name}.o")).display().to_string();
        let source = source.display().to_string();
        let args: Vec<&str> = flags.iter().map(String::as_str).chain(more.iter().copied()).chain(["-c", &source, "-o", &out]).collect();
        run(&clang(), &args);
        out
    };
    let mut objects = vec![];
    for (package, source, header) in [
        ("desk", "desk.c", "desk.h"),
        ("tt-motor", "tt_motor.c", "motor.h"),
        ("disc", "disc.c", "disc.h"),
        ("interrupter", "itr9608.c", "fork.h"),
    ] {
        let at = car.join("car/packages/my").join(package);
        let header = dir.join(header);
        std::fs::write(&header, numbers(&std::fs::read_to_string(at.join("package.nhl")).unwrap())).unwrap();
        objects.push(object(&at.join(source), package, &["-include", &header.display().to_string()]));
    }
    objects.push(object(
        &car.join("car/fw/main.c"),
        "main",
        &["-Dmain=car_main", "-fno-builtin", "-Wno-incompatible-library-redeclaration"],
    ));
    objects.push(object(&registry.join("switch/ts1187a/button.c"), "button", &[]));
    objects.push(object(&registry.join("sounder/mlt8530/buzzer.c"), "buzzer", &[]));
    objects.push(object(&car.join("many/many.c"), "many", &["-Wall", "-Wextra"]));
    let many = dir.join("many").display().to_string();
    let all: Vec<&str> = objects.iter().map(String::as_str).chain(["-lm", "-o", &many]).collect();
    run(&clang(), &all);

    let cars = std::env::var("NIHILO_CARS").unwrap_or("200".into());
    let programs =
        [("slippery", "FLFLFLFL"), ("small", "FLFLFLFL"), ("twenty", "FRFRFRFRFLFLFLFLFBFB"), ("any", "FLFLFLFL"), ("any", "BBFLLRFR")];
    std::thread::scope(|all| {
        for (kind, steps) in programs {
            let (many, cars) = (&many, &cars);
            all.spawn(move || walk(many, kind, steps, cars));
        }
    });
}

fn walk(many: &str, kind: &str, steps: &str, cars: &str) {
    let out = Command::new(many).args([kind, steps, "0", cars]).output().unwrap();
    assert!(out.status.success(), "{kind} {steps}: {}", String::from_utf8_lossy(&out.stderr));
    let said = String::from_utf8(out.stdout).unwrap();
    assert_eq!(said.lines().count().to_string(), cars);
    let done = format!("done {} |", steps.len());
    let wrong: Vec<&str> = said.lines().filter(|line| !line.starts_with(&done)).collect();
    assert!(wrong.is_empty(), "{kind} {steps}: {} of {cars} cars:\n{}", wrong.len(), wrong.join("\n"));
    // How far from where it should be: 2 cm was asked for where a program ends at its beginning.
    let off = |line: &str| -> f64 { line.split(" | ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap() };
    let worst = said.lines().map(off).fold(0.0, f64::max);
    println!("{kind} {steps}: {worst} mm off at most");
    assert!(worst <= 20.0, "{kind} {steps}: {worst} mm");
}
