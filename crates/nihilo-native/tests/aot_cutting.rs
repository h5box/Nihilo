//! Results must not depend on how a run is cut into pieces, nor on what was
//! translated: the same accesses and events at the same times, the same
//! registers and memory at the end.

mod cpu;

use cpu::{ASKED, C3, INTERPRETED, MIXED, ODD, directory, firmware, firmware_for, mcu, noise, random, simulator_for, waits};
use nihilo_ir::{CoreCycles, McuInfo, MemoryCache, MemoryWindow, UnitBus};
use nihilo_native::Firmware;
use nihilo_native::elf::Elf;
use std::collections::BTreeSet;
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
    let out = Command::new(exe).args(args).args(["--registers", "--trace"]).arg(&trace).arg("--ram").arg(&ram).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    let last = said.lines().last().unwrap_or_default();
    assert!(out.status.success(), "{} {args:?}: {}, last heard: {last}", exe.display(), out.status);
    let (numbers, rest) = last.split_once(" ahead ").unwrap_or_else(|| panic!("{args:?}: {said}"));
    let ahead: u32 = rest.split(' ').next().unwrap().parse().unwrap();
    assert!(ahead <= 64, "{args:?}: {ahead} cycles ahead");
    let trace: Vec<String> = std::fs::read_to_string(trace).unwrap().lines().map(String::from).collect();
    // Whatever is due comes before the instruction that begins at the same time.
    let time = |l: &String| l.split(' ').next().unwrap().parse::<u64>().unwrap();
    let back = trace.windows(2).find(|w| time(&w[0]) > time(&w[1]));
    assert_eq!(back, None, "{args:?}: back in time");
    Seen {
        output: out.stdout,
        trace,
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

/// Without the reads of the registers of which the chip says what it knows.
fn without_known(mut seen: Seen) -> Seen {
    let known = [" 40000020 ", " 40000028 ", " 40000030 "];
    seen.trace.retain(|l| !(l.contains(" r") && known.iter().any(|k| l.contains(k))));
    seen
}

/// The same image in all ways, with and without interruptions from outside.
/// Gives what the runs without have in common.
fn cut(mcu: &McuInfo, f: &Firmware, dir: &Path, name: &str) -> Seen {
    let usual = simulator_for(mcu, f, &[]);
    let quiet = watch(&usual, dir, &[]);
    assert!(quiet.numbers.starts_with("code 42 "), "{name}: {}", quiet.numbers);
    for lines in ["1", "2"] {
        let whole = watch(&usual, dir, &["--lines", lines]);
        for (how, define) in [("translated", None), ("interpreted", Some(INTERPRETED)), ("mixed", Some(MIXED))] {
            let exe = simulator_for(mcu, f, define.as_slice());
            for pieces in ["whole", "one", "1", "2", "3"] {
                let args: Vec<&str> = if pieces == "whole" { vec![] } else { vec!["--cut", pieces] };
                let what = format!("{name} {how}, pieces {pieces}");
                same(&watch(&exe, dir, &args), &quiet, &what);
                same(&watch(&exe, dir, &[&args[..], &["--lines", lines]].concat()), &whole, &format!("{what}, lines {lines}"));
            }
        }
        let asked = watch(&simulator_for(mcu, f, &[ASKED, INTERPRETED]), dir, &["--lines", lines]);
        same(&without_known(asked), &without_known(whole), &format!("{name} interpreted, each read asked for, lines {lines}"));
    }
    quiet
}

/// Loops that only wait, while interrupts change what they look at. With every third seed
/// they are in RAM and change as well.
fn waiting_firmware(seed: u64, isa: &str, loops: u32, rounds: u32) -> Firmware {
    let sources = [
        ("waits.c", include_str!("cpu/waits.c").to_string()),
        ("loops.s", waits::program(seed, isa, loops, rounds, seed.is_multiple_of(3))),
    ];
    let flags = [["-Os", "-O2"][seed as usize % 2], "-DTURNS=4"];
    firmware_for(&mcu(isa), &flags, &sources.each_ref().map(|(n, t)| (*n, t.as_str())))
}

#[test]
fn loops_that_wait() {
    let dir = directory("cutting-waits");
    for (seed, isa, loops) in [(1, "rv32ec", 24), (2, "rv32im", 24), (3, "rv32imc", 12)] {
        let seen = cut(&mcu(isa), &waiting_firmware(seed, isa, loops, 60), &dir, &format!("{isa}-{seed}"));
        println!("{isa}-{seed}: {}, {} events", seen.numbers, seen.trace.len());
    }
}

/// The same through a cache: rounds are left out only when what they fetch is in there, and an
/// interrupt puts others into it.
#[test]
fn loops_that_wait_through_a_cache() {
    let dir = directory("cutting-cache");
    let cache = |bytes, line, ways| Some(MemoryCache { bytes, line, ways, oldest: false });
    for (seed, isa, all, data_cache) in [(1, "rv32ec", cache(96, 8, 3), None), (2, "rv32im", cache(256, 32, 8), cache(32, 8, 2))] {
        let mcu = McuInfo { cache: all, data_cache, ..mcu(isa) };
        let seen = cut(&mcu, &waiting_firmware(seed, isa, 16, 40), &dir, &format!("{isa}-{seed} through a cache"));
        println!("{isa}-{seed}: {}, {} events", seen.numbers, seen.trace.len());
    }
}

/// The same on cores where a register of the chip takes longer than a word of the RAM, and loops
/// look at either, or at both; and everything else that takes its own time there.
#[test]
fn cycles_of_the_package() {
    let dir = directory("cutting-cycles");
    let cache = Some(MemoryCache { bytes: 256, line: 32, ways: 8, oldest: false });
    for (seed, isa, cycles, cache) in [(1, "rv32ec", ODD, None), (2, "rv32imc", C3, cache), (3, "rv32imc", ODD, None)] {
        let mcu = McuInfo { cycles: Some(cycles), cache, ..mcu(isa) };
        let seen = cut(&mcu, &waiting_firmware(seed, isa, 16, 40), &dir, &format!("{isa}-{seed} waits"));
        println!("{isa}-{seed}: {}, {} events", seen.numbers, seen.trace.len());
        cut(&mcu, &random_firmware(seed, isa), &dir, &format!("{isa}-{seed} at random"));
    }
    // Two buses, one quicker than the RAM and one slower, and the rest as the core says.
    for (seed, isa, cycles) in [(1, "rv32ec", None), (2, "rv32imc", Some(ODD)), (3, "rv32imc", Some(C3))] {
        let mcu = McuInfo { cycles, buses: two_buses(), ..mcu(isa) };
        let seen = cut(&mcu, &waiting_firmware(seed, isa, 16, 40), &dir, &format!("{isa}-{seed} waits at buses"));
        println!("{isa}-{seed}: {}, {} events", seen.numbers, seen.trace.len());
        cut(&mcu, &random_firmware(seed, isa), &dir, &format!("{isa}-{seed} at random at buses"));
    }
    // Code that nobody has seen ahead of time takes what the same code takes that was translated.
    noisy(5, McuInfo { cycles: Some(ODD), ..mcu("rv32imc") }, &dir);
}

/// The page of the made-up chip, and half of its other registers: REG_COUNT to REG_BUSY.
fn two_buses() -> Vec<UnitBus> {
    vec![UnitBus { base: 0x4000_2000, bytes: 0x1000, load: 1, store: 1 }, UnitBus { base: 0x4000_0020, bytes: 0x20, load: 7, store: 5 }]
}

/// Code that a program puts together while it runs is decoded elsewhere, and takes what the same
/// code takes that was seen ahead of time.
#[test]
fn cycles_of_code_made_at_run_time() {
    const NAMES: [&str; 28] = [
        "nothing",
        "sums",
        "products",
        "high",
        "divisions",
        "by small",
        "crossing",
        "loads",
        "used first",
        "used second",
        "used long",
        "used later",
        "used as data",
        "used as address",
        "used by branch",
        "only written",
        "only looks like it",
        "into nothing",
        "stores",
        "units",
        "jumps",
        "branches",
        "across",
        "back",
        "registers",
        "kept",
        "fences",
        "leads",
    ];
    // Beyond the call and the return, by the numbers of the package.
    let expected = |c: &CoreCycles, compressed: bool| -> [u32; 28] {
        let all = [c.load, c.load_use, c.store, c.unit_load, c.unit_store, c.jump, c.branch, c.multiply_high, c.divide, c.csr];
        let [load, using, store, unit_load, unit_store, jump, branch, high, divide, csr] = all.map(u32::from);
        let used = load + using + 1;
        let (zeros, crossing) = (u32::from(c.divisor_zeros), u32::from(c.unaligned));
        let across = if compressed { u32::from(c.across) } else { 0 };
        let leads = u32::from(c.jump_use);
        let units = 2 * unit_load + using + 2 * unit_store + 2;
        [
            0,
            5,
            2,
            4 * high,
            4 * (divide + 31 * zeros) + 1,
            3 * divide + (29 + 29 + 32) * zeros + 2,
            3 * load + using + 2 * store + 4 * crossing,
            3 * load + 1,
            used,
            used,
            used,
            load + 2,
            load + using + store,
            store + 2 * load + using,
            load + using + branch,
            load + 1,
            2 * load + 1 + 2,
            load + 1,
            3 * store,
            units,
            // With C the first two lead into the middle of a word.
            3 * jump + 2 + 2 * across + leads,
            2 * branch + 2,
            branch + 2 + across,
            // With C: li at 0, nop at 4, jal at 6, lui at 10, where the return leads.
            1 + 100 * (3 + 2 * jump + across) + 99 * branch + 1 + jump,
            3 * csr,
            3,
            3 * u32::from(c.fence),
            7 + 3 * jump + store + load + using + 2 * leads,
        ]
    };
    for (isa, flags) in [("rv32imc", "-Os"), ("rv32im", "-O2")] {
        let f = firmware(isa, flags, &[("kernels.c", include_str!("cpu/kernels.c"))]);
        // The last time the package says it of the bus alone.
        let bus = CoreCycles { unit_load: 1, unit_store: 6, ..C3 };
        for (cycles, buses) in [
            (CoreCycles { unaligned: 3, ..CoreCycles::default() }, vec![]),
            (C3, vec![]),
            (ODD, vec![]),
            (bus, vec![UnitBus { base: 0x4000_0000, bytes: 0x1000, load: 1, store: 6 }]),
        ] {
            let of_core = if buses.is_empty() { cycles } else { C3 };
            for define in [&[][..], &[INTERPRETED]] {
                let exe = simulator_for(&McuInfo { cycles: Some(of_core), buses: buses.clone(), ..mcu(isa) }, &f, define);
                let out = Command::new(exe).args(["--wait", "0"]).output().unwrap();
                assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                let words: Vec<u32> = out.stdout.chunks(4).map(|w| u32::from_le_bytes(w.try_into().unwrap())).collect();
                assert_eq!(words.len(), 2 * NAMES.len());
                for (place, first) in [("flash", 0), ("RAM", 1)] {
                    let took: Vec<u32> = words[first..].iter().step_by(2).map(|w| w - words[0]).collect();
                    let wanted = expected(&cycles, isa.contains('c'));
                    for (i, name) in NAMES.iter().enumerate() {
                        assert_eq!(took[i], wanted[i], "{name} in {place}, {isa} {define:?}, {cycles:?}");
                    }
                }
            }
        }
    }
}

/// Firmware writes the flash behind itself: where its code stands decides when it waits, and
/// nothing else.
#[test]
fn flash_that_is_written() {
    let dir = directory("cutting-flash");
    for (isa, windows) in [("rv32ec", false), ("rv32imc", true), ("cortex-m4", false), ("cortex-m0plus", true)] {
        let mut mcu = McuInfo { rewritable: 4096, ..mcu(isa) };
        if isa == "cortex-m4" {
            let cache = |bytes, ways| Some(MemoryCache { bytes, line: 32, ways, oldest: false });
            (mcu.cache, mcu.data_cache) = (cache(1024, 32), cache(256, 8));
        }
        if windows {
            // Of no use for this program; what is no memory at first sight goes another way with it.
            mcu.windows = vec![MemoryWindow { base: 0x6000_0000, bytes: 0x100, of: mcu.ram_base, no_lookup: false, no_allocate: false }];
        }
        let made = |flags: &[&str]| {
            let plain = McuInfo { windows: Vec::new(), ..mcu.clone() };
            firmware_for(&plain, flags, &[("flashes.c", include_str!("cpu/flashes.c"))])
        };
        let seen = cut(&mcu, &made(&["-Os"]), &dir, &format!("flash, {isa}"));
        assert_eq!(seen.faults, [""; 0], "{isa}");
        println!("{isa}: {}, {} events", seen.numbers, seen.trace.len());

        // The same when a finished image goes on almost to the end of the flash and what it writes is erased there.
        let mut padded = made(&["-Os"]);
        padded.image.resize(mcu.flash_bytes as usize - 8, 0xff);
        let within = cut(&mcu, &padded, &dir, &format!("flash in the image, {isa}"));
        assert_eq!((within.faults, within.trace), (seen.faults, seen.trace), "{isa}");

        let f = made(&["-Os", "-DTOO_MUCH"]);
        let much = watch(&simulator_for(&mcu, &f, &[]), &dir, &[]);
        let said = |text: &str| much.faults.iter().filter(|l| l.contains(text)).count();
        // Eight pages, and four may change.
        assert_eq!((said("more than the `rewritable` flash"), said("replaces a part of itself")), (4, 1), "{isa}: {:?}", much.faults);
    }
}

/// `SEEDS=100..200 cargo test --test aot_cutting waits_campaign -- --ignored --nocapture`
#[test]
#[ignore = "takes a long time"]
fn waits_campaign() {
    let dir = directory("cutting-waits-campaign");
    let seeds = std::env::var("SEEDS").unwrap_or("0..20".into());
    let (from, to) = seeds.split_once("..").unwrap();
    for seed in from.parse().unwrap()..to.parse().unwrap() {
        let isa = ["rv32ec", "rv32imc", "rv32emc", "rv32i", "rv32im", "rv32e", "rv32imc"][seed as usize % 7];
        let seen = cut(&mcu(isa), &waiting_firmware(seed, isa, 120, 200), &dir, &format!("{isa}-{seed}"));
        println!("{isa}-{seed}: {}, {} events", seen.numbers, seen.trace.len());
    }
}

fn random_firmware(seed: u64, isa: &str) -> Firmware {
    let sources = [("random.s", random::program(seed, isa, 10, true)), ("traps.c", include_str!("cpu/traps.c").to_string())];
    firmware(isa, "-Os", &sources.each_ref().map(|(n, t)| (*n, t.as_str())))
}

#[test]
fn random_programs() {
    let dir = directory("cutting-random");
    for (seed, isa) in [(1, "rv32ec"), (2, "rv32imc")] {
        let seen = cut(&mcu(isa), &random_firmware(seed, isa), &dir, &format!("{isa}-{seed}"));
        println!("{isa}-{seed}: {}, {} events", seen.numbers, seen.trace.len());
        assert!(seen.trace.iter().filter(|l| l.contains(" trap 80000007 ")).count() > 5);
    }
}

/// An interrupt at each cycle of a sequence with every kind of instruction.
#[test]
fn at_every_moment() {
    let dir = directory("cutting-moments");
    let mcu = McuInfo { ram_bytes: 0x800, ..mcu("rv32ec") };
    let f = firmware_for(&mcu, &["-Os"], &[("moments.c", include_str!("cpu/moments.c"))]);
    let seen = cut(&mcu, &f, &dir, "moments");
    // The instructions of the sequence in front of which an interrupt was taken.
    let elf = Elf::parse(&std::fs::read(&f.elf).unwrap()).unwrap();
    let start = elf.symbols.iter().find(|s| s.name == "sequence").unwrap().address;
    let at = |l: &String| u32::from_str_radix(l.split_once(" trap 80000007 ")?.1.split(' ').next()?, 16).ok();
    let hit: BTreeSet<u32> = seen.trace.iter().filter_map(at).collect();
    // All that call the chip, targets of jumps into the middle of a block, and
    // what a trap has returned to.
    for n in [3, 4, 5, 6, 7, 14, 15, 18, 19, 24, 25, 26, 27, 28, 29, 32, 33] {
        assert!(hit.contains(&(start + 4 * n)), "no interrupt at instruction {n} of the sequence, only at {hit:x?}");
    }
    assert_eq!(hit.range(mcu.ram_base..).count(), 4, "each one in RAM: {hit:x?}");
}

/// Any bytes are translated, and to what the interpreter does with them.
#[test]
fn noise_for_a_program() {
    let dir = directory("cutting-noise");
    for (seed, isa) in [(0, "rv32ec"), (4, "rv32im")] {
        let seen = noisy(seed, mcu(isa), &dir);
        println!("{isa}-{seed}: {}, {} events", seen.numbers, seen.trace.len());
        assert!(seen.trace.iter().filter(|l| l.contains(" trap ")).count() > 1000 && seen.numbers.starts_with("code 42 "));
    }
}

fn noisy(seed: u64, mcu: McuInfo, dir: &Path) -> Seen {
    // Little RAM, because each piece of a run gets a copy of it.
    let mcu = McuInfo { ram_bytes: 0x2000, ..mcu };
    let isa = mcu.isa.as_str();
    let f = firmware_for(&mcu, &["-Os"], &[("noise.c", include_str!("cpu/noise.c")), ("bytes.s", &noise::noise(seed, isa, 400))]);
    let ways = [("translated", None), ("interpreted", Some(INTERPRETED)), ("mixed", Some(MIXED))];
    let ways = ways.map(|(how, define)| (format!("{isa}-{seed} {how}"), simulator_for(&mcu, &f, define.as_slice())));
    for (name, exe) in &ways {
        let whole = watch(exe, dir, &["--end", "2000", "--lines", "1"]);
        for pieces in ["one", "1"] {
            let cut = watch(exe, dir, &["--end", "2000", "--lines", "1", "--cut", pieces]);
            same(&cut, &whole, &format!("{name}, pieces {pieces}"));
        }
    }
    let all = ways.each_ref().map(|(name, exe)| (name, watch(exe, dir, &["--end", "200000"])));
    let [first, others @ ..] = all;
    for (name, seen) in others {
        if first.1.numbers.starts_with("code 42 ") {
            same(&seen, &first.1, name);
        } else {
            // The noise has broken its driver. How far a core is at a certain time
            // depends on the blocks, but not what others see of it until then.
            assert!(seen.trace == first.1.trace, "{name} never ends, and differs");
        }
    }
    first.1
}

/// Clock, sleep, code in RAM, reset. The numbers come from the table in `nh_cpu.h`.
#[test]
fn like_people_write_it() {
    let dir = directory("cutting-device");
    let sources = [("device.c", include_str!("cpu/device.c")), ("traps.c", include_str!("cpu/traps.c"))];
    for (isa, optimize) in [("rv32ec", "-Os"), ("rv32im", "-O2")] {
        let seen = cut(&mcu(isa), &firmware(isa, optimize, &sources), &dir, isa);
        let output = String::from_utf8(seen.output).unwrap();
        let mut lines = output.lines().map(|l| {
            let mut words = l.split(' ');
            (words.next().unwrap(), words.map(|n| n.parse().unwrap()).collect::<Vec<u32>>())
        });
        assert_eq!(lines.next().unwrap(), ("start", vec![1]));
        // A cycle at full speed takes 1000/48 ns; times are rounded down.
        let near = |ns: u32, cycles: u32| (f64::from(ns) - f64::from(cycles) * 20.833_333).abs() < 2.0;
        for (divide, wait) in (1..=3).flat_map(|d| (0..=3).map(move |w| (d, w))) {
            let (word, n) = lines.next().unwrap();
            assert_eq!((word, &n[..2]), ("clock", &[divide, wait][..]));
            // addi; bnez with its jump
            let cycles = 32 * ((1 + wait) + (1 + wait + 2 + wait)) * divide;
            assert!(near(n[2], cycles), "{isa}, clock / {divide}, {wait} wait states: {} ns, not {cycles} cycles", n[2]);
        }
        // No wait states in RAM; half as many rounds after the change.
        let (word, n) = lines.next().unwrap();
        assert!(word == "ram" && near(n[0], 32 * 4) && near(n[1], 16 * 4), "{isa}: {n:?}");

        // Reads of the flag follow each other evenly until 5 us are over.
        let event = |l: &String| {
            let mut words = l.split(' ').map(String::from);
            (words.next().unwrap().parse::<u64>().unwrap(), words.collect::<Vec<_>>().join(" "))
        };
        let events: Vec<(u64, String)> = seen.trace.iter().map(event).collect();
        let asked = events.iter().position(|(_, e)| e == "w4 4000000c 1388 0").unwrap();
        let reads: Vec<_> = events[asked + 1..].iter().take_while(|(_, e)| e.starts_with("r4 4000000c ")).collect();
        let (last, before) = reads.split_last().unwrap();
        let end = events[asked].0 + 5_000_000;
        assert!(last.1.ends_with(" 1 0") && last.0 >= end);
        assert!(before.iter().all(|(t, e)| e.ends_with(" 0 0") && *t < end) && before.len() > 10);
        let step = reads[1].0 - reads[0].0;
        assert!(reads.windows(2).all(|w| (w[1].0 - w[0].0).abs_diff(step) <= 1), "{isa}: polls evenly");
        assert_eq!(lines.next().unwrap(), ("polled", vec![before.len() as u32]));

        // The core sleeps when one of the first twelve ticks comes, 7.3 us apart. It
        // needs 3 ns to wake up; the instruction that lets interrupts in, the next
        // one, does so at its start. After those it is busy printing.
        let started = events.iter().find(|(_, e)| e == "w4 40000010 1c84 0").unwrap().0;
        let traps: Vec<u64> = events.iter().filter(|(_, e)| e.starts_with("trap 80000007 ")).map(|(t, _)| *t).collect();
        assert!(traps.len() > 12);
        for (t, k) in traps.iter().zip(1..) {
            let after = if k <= 12 { 3_000 } else { 0 };
            assert!((t - started - k * 7_300_000).abs_diff(after) <= 2, "{isa}: tick {k} at {t} ps");
        }
        let (word, n) = lines.next().unwrap();
        assert!(word == "slept" && (12 * 7300 - 1000..13 * 7300).contains(&n[0]), "{isa}: {n:?}");
        // RAM survives a reset, .bss is cleared.
        assert_eq!(lines.next().unwrap(), ("start", vec![2]));
        assert_eq!(lines.next().unwrap(), ("kept", vec![0x600d, 0]));
        assert_eq!(lines.next(), None);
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
        let seen = cut(&mcu(isa), &random_firmware(seed, isa), &dir, &format!("{isa}-{seed}"));
        println!("{isa}-{seed}: {}, {} events", seen.numbers, seen.trace.len());
    }
}

/// `SEEDS=100..200 cargo test --test aot_cutting noise_campaign -- --ignored --nocapture`
#[test]
#[ignore = "takes a long time"]
fn noise_campaign() {
    let dir = directory("cutting-noise-campaign");
    let seeds = std::env::var("SEEDS").unwrap_or("0..20".into());
    let (from, to) = seeds.split_once("..").unwrap();
    for seed in from.parse().unwrap()..to.parse().unwrap() {
        let isa = ["rv32ec", "rv32imc", "rv32emc", "rv32i", "rv32im", "rv32e"][seed as usize % 6];
        let seen = noisy(seed, mcu(isa), &dir);
        println!("{isa}-{seed}: {}, {} events", seen.numbers, seen.trace.len());
    }
}
