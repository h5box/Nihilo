//! Results must not depend on how a run is cut into pieces, nor on what was
//! translated: the same accesses and events at the same times, the same
//! registers and memory at the end.

mod cpu;

use cpu::{INTERPRETED, MIXED, directory, firmware, random, simulator};
use nihilo_native::Firmware;
use std::path::Path;
use std::process::Command;

/// Everything that can be seen of a run.
#[derive(PartialEq)]
struct Seen {
    output: Vec<u8>,
    trace: Vec<String>,
    /// Registers and RAM.
    memory: Vec<u8>,
    numbers: String,
    faults: Vec<String>,
}

fn watch(exe: &Path, dir: &Path, args: &[&str]) -> Seen {
    let (trace, ram) = (dir.join("trace"), dir.join("ram"));
    let out = Command::new(exe).args(args).arg("--trace").arg(&trace).arg("--ram").arg(&ram).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "{args:?}: {said}");
    let last = said.lines().last().unwrap_or_default();
    let (numbers, rest) = last.split_once(" ahead ").unwrap_or_else(|| panic!("{args:?}: {said}"));
    let ahead: u32 = rest.split(' ').next().unwrap().parse().unwrap();
    assert!(ahead <= 64, "{args:?}: {ahead} cycles ahead");
    Seen {
        output: out.stdout,
        trace: std::fs::read_to_string(trace).unwrap().lines().map(String::from).collect(),
        memory: std::fs::read(ram).unwrap(),
        numbers: numbers.into(),
        faults: said.lines().filter(|l| l.starts_with("fault")).map(String::from).collect(),
    }
}

/// Where two runs part.
fn same(a: &Seen, b: &Seen, what: &str) {
    let n = a.trace.iter().zip(&b.trace).take_while(|(a, b)| a == b).count();
    let around = |s: &Seen| s.trace[n.saturating_sub(3).min(s.trace.len())..(n + 3).min(s.trace.len())].join("\n");
    assert!(a.trace == b.trace, "{what}: event {n} differs\n{}\ninstead of\n{}", around(a), around(b));
    assert_eq!(a.numbers, b.numbers, "{what}");
    assert_eq!(a.faults, b.faults, "{what}");
    assert!(a.output == b.output, "{what}: output differs");
    let differs = a.memory.iter().zip(&b.memory).position(|(a, b)| a != b);
    assert_eq!(differs, None, "{what}: memory differs");
}

/// The same image in all ways, with and without interruptions from outside.
/// Gives what the runs without have in common.
fn cut(isa: &str, f: &Firmware, dir: &Path, name: &str) -> Seen {
    let usual = simulator(isa, f, &[]);
    let quiet = watch(&usual, dir, &[]);
    for lines in ["1", "2"] {
        let whole = watch(&usual, dir, &["--lines", lines]);
        for (how, define) in [("translated", None), ("interpreted", Some(INTERPRETED)), ("mixed", Some(MIXED))] {
            let exe = simulator(isa, f, define.as_slice());
            for pieces in ["whole", "one", "1", "2", "3"] {
                let args: Vec<&str> = if pieces == "whole" { vec![] } else { vec!["--cut", pieces] };
                let what = format!("{name} {how}, pieces {pieces}");
                same(&watch(&exe, dir, &args), &quiet, &what);
                same(&watch(&exe, dir, &[&args[..], &["--lines", lines]].concat()), &whole, &format!("{what}, lines {lines}"));
            }
        }
    }
    quiet
}

fn random_firmware(seed: u64, isa: &str) -> Firmware {
    let sources = [("random.s", random::program(seed, isa, 10, true)), ("traps.c", include_str!("cpu/traps.c").to_string())];
    firmware(isa, "-Os", &sources.each_ref().map(|(n, t)| (*n, t.as_str())))
}

#[test]
fn random_programs() {
    let dir = directory("cutting-random");
    for (seed, isa) in [(1, "rv32ec"), (2, "rv32imc")] {
        let seen = cut(isa, &random_firmware(seed, isa), &dir, &format!("{isa}-{seed}"));
        println!("{isa}-{seed}: {}, {} events", seen.numbers, seen.trace.len());
        assert!(seen.numbers.starts_with("code 42 "), "{}", seen.numbers);
        assert!(seen.trace.iter().filter(|l| l.contains(" trap 80000007 ")).count() > 5);
    }
}

/// `SEEDS=100..200 cargo test --test aot_cutting campaign -- --ignored --nocapture`
#[test]
#[ignore = "takes a long time"]
fn campaign() {
    let dir = directory("cutting-campaign");
    let seeds = std::env::var("SEEDS").unwrap_or("0..20".into());
    let (from, to) = seeds.split_once("..").unwrap();
    for seed in from.parse().unwrap()..to.parse().unwrap() {
        let isa = ["rv32ec", "rv32imc", "rv32emc", "rv32i", "rv32im", "rv32e"][seed as usize % 6];
        let seen = cut(isa, &random_firmware(seed, isa), &dir, &format!("{isa}-{seed}"));
        println!("{isa}-{seed}: {}, {} events", seen.numbers, seen.trace.len());
        assert!(seen.numbers.starts_with("code 42 "), "{}", seen.numbers);
    }
}
