//! Every part of the registry that answers on SPI knows the mode it is asked in. A program with the wrong one reads
//! shifted bits on the bench; here its words would arrive whole, if the part did not say which mode it takes.

mod cpu;

use cpu::directory;
use nihilo_ir::{Fidelity, Interface, PartDef, PinKind};
use nihilo_lang::{Project, compile};
use nihilo_native::{RunOptions, Session, SessionOptions, build, run_scenario};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// Parts of another board, at the other end of a cable.
const ON_THE_BENCH: [&str; 1] = ["Mt6701Board"];
/// The modes of the datasheets. Two where a part takes its bits at one kind of edge, however the clock rests.
const MODES: [(&str, &[u8]); 43] = [
    ("Tft096", &[0, 3]),
    ("Tft114", &[0, 3]),
    ("Epaper213", &[0]),
    ("W5500", &[0, 3]),
    ("Ra01sh", &[0]),
    ("Ra02", &[0]),
    ("Drv8323rs", &[1]),
    ("Ads1220", &[1]),
    ("Ads1256", &[1]),
    ("Ads131m04", &[1]),
    ("Dac8552", &[1, 2]),
    ("Mcp2515", &[0, 3]),
    ("Mcp2518fd", &[0, 3]),
    ("Tsc2046", &[0]),
    ("As5047p", &[1]),
    ("Mt6701", &[1]),
    ("Mt6701qt", &[1]),
    ("Mt6701Board", &[1]),
    ("Mt6816", &[3]),
    ("Mt6835", &[3]),
    ("Kth7812", &[3]),
    ("Drv8301", &[1]),
    ("Drv8323s", &[1]),
    ("Drv8353s", &[1]),
    ("Bmi270", &[0, 3]),
    ("Icm20948", &[0, 3]),
    ("Icm45686", &[0, 3]),
    ("Lsm6dsv16x", &[0, 3]),
    ("Bmi088", &[0, 3]),
    ("Icm42688p", &[0, 3]),
    ("Lsm6ds3trc", &[0, 3]),
    ("Qmi8658a", &[0, 3]),
    ("Lis2dw12", &[0, 3]),
    ("Max7219", &[0, 3]),
    ("W25q16", &[0, 3]),
    ("W25q32", &[0, 3]),
    ("W25q64", &[0, 3]),
    ("W25q128", &[0, 3]),
    ("Drv8316c", &[1]),
    ("Tmc2240", &[3]),
    ("Tmc5160a", &[3]),
    ("Max31855K", &[0]),
    ("Max31865", &[1, 3]),
];

fn packages(dir: &Path, into: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for e in entries {
        let name = e.file_name().unwrap().to_str().unwrap();
        if name == "package.nhl" {
            into.push(e);
        } else if e.is_dir() && name != "test" && name != "world" {
            packages(&e, into);
        }
    }
}

/// The parts with a port for SPI, by package.
fn answering() -> Vec<(String, Vec<String>)> {
    let registry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry");
    let mut files = Vec::new();
    packages(&registry, &mut files);
    let mut all = Vec::new();
    for f in files {
        let (text, mut part, mut found) = (std::fs::read_to_string(&f).unwrap(), "", Vec::new());
        for line in text.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words[..] {
                ["part", name, ..] if line.starts_with("part") => part = name,
                ["port", _, interface, ..] if interface.eq_ignore_ascii_case("spi") && !found.iter().any(|x| x == part) => {
                    found.push(part.to_string())
                }
                _ => {}
            }
        }
        if !found.is_empty() {
            all.push((f.parent().unwrap().strip_prefix(&registry).unwrap().to_str().unwrap().replace('\\', "/"), found));
        }
    }
    all
}

fn design(dir: &Path, name: &str, source: &str) -> (Project, nihilo_ir::Design) {
    std::fs::write(dir.join("main.nhl"), source).unwrap();
    std::fs::write(dir.join("nihilo.toml"), format!("[device]\nname = \"{name}\"\nhardware = \"main.nhl\"\nfirmware = []\n")).unwrap();
    let p = Project::load(dir).unwrap_or_else(|e| panic!("{name}: {:#?}", e.0));
    let compiled = compile(&p);
    let d = compiled.design.unwrap_or_else(|| panic!("{name}: {:#?}\n{source}", compiled.diags.0));
    (p, d)
}

/// What the maker recommends, and of that what is usual.
fn supply(part: &PartDef, pin: usize) -> f64 {
    let p = &part.pins[pin];
    let r = p.operating.or(p.absolute).unwrap();
    [3.3, 5.0, 24.0].into_iter().find(|v| r.min <= *v && *v <= r.max).unwrap_or((r.min + r.max) / 2.0)
}

/// Four of this part at each of its ports, asked in one mode each: the modes that it takes.
fn takes(package: &str, name: &str) -> BTreeMap<String, Vec<u8>> {
    let dir = directory(&format!("spi-mode-{}", name.to_lowercase()));
    // What stands on the bench is no part of a device.
    let of_bench = ON_THE_BENCH.contains(&name);
    let place = |body: &str| if of_bench { format!("harness {{\n{body}}}\n") } else { body.to_string() };
    let (_, plain) =
        design(&dir, "plain", &format!("use {package}\ndevice Plain {{ net GND ground\n{} }}\n", place(&format!("x: {name}\n"))));
    let part = plain.def(plain.part_by_path("x").unwrap());
    let ports: Vec<_> = part.ports.iter().filter(|p| p.interface == Interface::Spi).collect();
    let mut result = BTreeMap::new();
    for port in ports {
        let role = |r: &str| port.roles.iter().find(|(x, _)| x == r).map(|(_, p)| *p);
        let sck = &part.pins[role("sck").unwrap()];
        let logic = sck.supply.as_ref().and_then(|s| part.pins.iter().position(|p| p.name == *s && p.kind == PinKind::PowerIn));
        let logic = logic.map_or(3.3, |p| supply(part, p));
        let (mut body, mut held, mut harness, mut start) = (String::new(), String::new(), String::new(), String::new());
        let mut volts: Vec<f64> = vec![logic];
        for m in 0..4 {
            writeln!(body, "x{m}: {name}").unwrap();
            for (i, pin) in part.pins.iter().enumerate() {
                let at = format!("x{m}.\"{}\"", pin.name);
                if port.roles.iter().any(|(_, p)| *p == i) {
                    continue;
                }
                match pin.kind {
                    PinKind::Ground => writeln!(body, "{at} -- GND").unwrap(),
                    PinKind::PowerIn => {
                        let v = supply(part, i);
                        let n = volts.iter().position(|x| *x == v).unwrap_or_else(|| {
                            volts.push(v);
                            volts.len() - 1
                        });
                        writeln!(body, "{at} -- V{n}").unwrap();
                    }
                    // High, it would speak I2C.
                    PinKind::Input if pin.name == "PS" => writeln!(body, "{at} -- GND").unwrap(),
                    // Out of reset, awake, not selected at its other port.
                    PinKind::Input => {
                        writeln!(body, "{at} -- HELD{m}_{i}").unwrap();
                        writeln!(held, "net HELD{m}_{i}\nHELD{m}_{i} -- r{m}_{i}: Res(10k) -- V0").unwrap();
                    }
                    _ => {}
                }
            }
            writeln!(harness, "n{m}: SpiNode(hertz: 100kHz, mode: {m}, volts: {logic}V)\nn{m}.GND -- GND").unwrap();
            for (r, pin) in [("sck", "SCK"), ("mosi", "MOSI"), ("miso", "MISO"), ("cs", "CS")] {
                if let Some(p) = role(r) {
                    writeln!(harness, "n{m}.{pin} -- x{m}.\"{}\"", part.pins[p].name).unwrap();
                }
            }
            // The first transfer tells some that this is SPI and not I2C.
            writeln!(start, "at 100ms send n{m} \"00 00\\n00 00\\n\"").unwrap();
        }
        let mut nets = String::from("net GND ground\n");
        for (n, v) in volts.iter().enumerate() {
            writeln!(nets, "net V{n} {v}V").unwrap();
            writeln!(harness, "s{n}: BenchSupply\ns{n}.P -- V{n}\ns{n}.N -- GND").unwrap();
            writeln!(start, "at 0s set s{n}.volts {v}V").unwrap();
        }
        let source = format!(
            "use {package}, passive, world/spi-node, world/bench-supply\ndevice Asked {{\n{nets}{held}{}}}\n\
             scenario asked for 101ms {{\n{start}}}\n",
            if of_bench { place(&(body + &harness)) } else { format!("{body}harness {{\n{harness}}}\n") }
        );
        let (p, d) = design(&dir, "asked", &source);
        let image = build(&p, &d).unwrap_or_else(|e| panic!("{name}: {:#?}", e.0));
        let options = SessionOptions { fidelity: Fidelity::Fast, nodes: 1, chain: None };
        let mut s = Session::start(&image, &d, &options).unwrap();
        let report = run_scenario(&mut s, &d, &d.scenarios[0], &RunOptions::default()).unwrap_or_else(|e| panic!("{name}: {e:#?}"));
        let refused = |m: &u8| {
            let begins = format!("the controller uses SPI mode {m};");
            report.nodes[0].log.iter().any(|l| l.fault && l.part == format!("x{m}") && l.text.starts_with(&begins))
        };
        result.insert(port.name.clone(), (0..4).filter(|m| !refused(m)).collect());
    }
    result
}

#[test]
fn every_part_on_spi_knows_its_mode() {
    let parts: Vec<(String, String)> =
        answering().into_iter().flat_map(|(package, names)| names.into_iter().map(move |n| (package.clone(), n))).collect();
    assert!(parts.len() > 30, "{parts:?}");
    let wrong: Vec<String> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..4)
            .map(|w| {
                let mine: Vec<_> = parts.iter().skip(w).step_by(4).collect();
                s.spawn(move || {
                    let mut wrong = Vec::new();
                    for (package, name) in mine {
                        let modes = MODES.iter().find(|(n, _)| n == name).map(|(_, m)| m.to_vec());
                        for (port, taken) in takes(package, name) {
                            if modes.as_ref() != Some(&taken) {
                                wrong.push(format!("{name}.{port} takes the modes {taken:?}, its datasheet names {modes:?}"));
                            }
                        }
                    }
                    wrong
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().unwrap()).collect()
    });
    assert!(wrong.is_empty(), "{wrong:#?}");
}
