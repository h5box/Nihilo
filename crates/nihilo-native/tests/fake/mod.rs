//! What tests of the runtime stand on: the packages of `tests/registry`, a
//! circuit of ideal wires instead of the real one, and programs written by hand
//! instead of translated firmware.
#![allow(dead_code)]

use nihilo_ir::{Design, ElementKind, Node, PinRef, Threshold};
use nihilo_lang::Project;
use nihilo_native::build::{Code, Image, Pieces, assemble};
use nihilo_native::number::Numbers;
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::Mutex;

const CIRCUIT: &[(&str, &str)] = &[("fake.h", include_str!("fake.h")), ("circuit.c", include_str!("circuit.c"))];
const CHIP: &str = include_str!("../registry/test/chip/chip.h");
const PROGRAM: &str = include_str!("programs/program.h");

/// A project whose hardware is `source`, with the packages for tests beside the
/// standard ones.
pub fn project(source: &str) -> Project {
    let mut p = Project::detached();
    p.root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("runtime");
    p.registry.add_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/registry"));
    p.manifest.device.name = "bench".into();
    p.overlay.insert(p.manifest.device.hardware.clone(), source.into());
    p
}

pub fn compile(p: &Project) -> Design {
    let c = nihilo_lang::compile(p);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

/// `tests/fake/programs/<name>.c`, with macros in front.
pub fn program(name: &str, defines: &[(&str, u64)]) -> Code {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fake/programs/{name}.c"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let defines: String = defines.iter().map(|(n, v)| format!("#define {n} {v}\n")).collect();
    let files = [("chip.h", CHIP.to_string()), ("program.h", PROGRAM.to_string()), ("firmware.c", defines + &text)];
    Code { files: files.map(|(n, t)| (n.to_string(), t)).into(), flash_bytes: 1024 }
}

/// One build at a time: what one test has compiled the next finds in the cache.
pub fn build(p: &Project, d: &Design, code: Option<Code>) -> Image {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock();
    let built = assemble(p, d, &Pieces { circuit_files: CIRCUIT, circuit: circuit(d), code });
    built.unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())))
}

/// Design and image out of the text of a device.
pub fn bench(source: &str, code: Option<Code>) -> (Design, Image) {
    let p = project(source);
    let d = compile(&p);
    let image = build(&p, &d, code);
    (d, image)
}

/// The tables of `fake.h`.
pub fn circuit(d: &Design) -> String {
    let numbers = Numbers::of(d);
    let mut names: Vec<String> = d.nets.iter().map(|n| n.name.clone()).collect();
    names.resize(numbers.net_count(), "a loose pin".into());
    let nets = names.len();
    let mut node = |part: usize, n: &Node| match n {
        Node::Pin(pin) => numbers.net(PinRef { part, pin: *pin }),
        Node::Internal(name) => {
            let name = format!("{}.{name}", d.parts[part].path);
            names.iter().skip(nets).position(|n| *n == name).map_or_else(
                || {
                    names.push(name.clone());
                    names.len() - 1
                },
                |i| nets + i,
            )
        }
    };
    let (mut pins, mut parts, mut elements) = (Vec::new(), Vec::new(), Vec::new());
    for (id, part) in d.parts.iter().enumerate() {
        let def = d.def(id);
        let net_of = |pin: Option<usize>| pin.map_or(-1, |pin| numbers.net(PinRef { part: id, pin }) as i64);
        let ideal = part.params.get("volts").map_or(3.3, |q| q.value);
        for (pin, p) in def.pins.iter().enumerate() {
            let supply = net_of(p.supply.as_deref().and_then(|s| def.pin(s)));
            let digital = p.kind.is_digital();
            let ohms = |given: Option<f64>, usual: f64| if digital { given.unwrap_or(usual) } else { 0.0 };
            let level = |t: Option<Threshold>, ratio: f64| t.unwrap_or(Threshold { ratio, offset: 0.0 });
            let (vih, vil) = (level(p.vih, 0.7), level(p.vil, 0.3));
            pins.push(format!(
                "{id}, {}, {supply}, {ideal:?}, {:?}, {:?}, {}, {:?}, {:?}, {:?}, {:?}",
                net_of(Some(pin)),
                ohms(p.drive_ohms, 40.0),
                ohms(p.pull_ohms, 45e3),
                p.kind.has_input(),
                vih.ratio,
                vih.offset,
                vil.ratio,
                vil.offset
            ));
        }
        let mut param = numbers.first_param(id);
        let first = param;
        for e in &part.elements {
            let (kind, ends) = match e.kind {
                ElementKind::Resistor => ("FAKE_RESISTOR", 2),
                ElementKind::Switch => ("FAKE_SWITCH", 2),
                ElementKind::Supply => ("FAKE_SUPPLY", 1),
                ElementKind::Capacitor => ("", 0),
                other => panic!("the fake circuit has no {}", other.name()),
            };
            let ends: Vec<usize> = e.nodes.iter().take(ends).map(|n| node(id, n)).collect();
            if let Some(a) = ends.first() {
                elements.push(format!("{kind}, {a}, {}, {param}", ends.last().unwrap()));
            }
            param += e.kind.params().len();
        }
        let b = def.behavior.as_ref();
        let (on, off) = b.map_or((0.0, 0.0), |b| (b.supply_on, b.supply_off));
        parts.push(format!(
            "{}, {}, {first}, {}, {}, {on:?}, {off:?}, {}",
            numbers.first_pin(id),
            part.pins.len(),
            param - first,
            net_of(b.and_then(|b| b.supply)),
            b.is_some()
        ));
    }
    let mut out = String::from("#include \"fake.h\"\n");
    let mut table = |ty: &str, name: &str, rows: &[String]| {
        let rows: String = rows.iter().map(|r| format!("    {{{r}}},\n")).collect();
        let _ = write!(out, "\nconst {ty} {name}[] = {{\n{rows}    {{0}},\n}};\n");
    };
    table("fake_pin", "fake_pins", &pins);
    table("fake_part", "fake_parts", &parts);
    table("fake_element", "fake_elements", &elements);
    let quoted: String = names.iter().map(|n| format!("    {n:?},\n")).collect();
    let _ = write!(out, "\nconst char *const fake_net_names[] = {{\n{quoted}    0,\n}};\n\n");
    let counts = [("pin", pins.len()), ("part", parts.len()), ("element", elements.len()), ("param", numbers.param_count())];
    for (what, count) in counts.into_iter().chain([("net", nets), ("node", names.len())]) {
        let _ = writeln!(out, "const int fake_{what}_count = {count};");
    }
    let _ = writeln!(out, "const int fake_ground = {};", d.ground);
    out
}
