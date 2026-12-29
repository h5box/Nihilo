//! What tests of the runtime stand on: the packages of `tests/registry`, a
//! circuit of ideal wires instead of the real one, and programs written by hand
//! instead of translated firmware.
#![allow(dead_code)]

use nihilo_ir::{Design, ElementKind, Fidelity, Node, NodeReport, PinRef, Scenario, SimReport, Threshold};
use nihilo_lang::Project;
use nihilo_native::build::{Code, Image, Pieces, Unit, assemble, compiler, units};
use nihilo_native::number::Numbers;
use nihilo_native::session::Tweaks;
use nihilo_native::{RunOptions, Session, SessionOptions, run_scenario};
use std::fmt::Write;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

pub const CIRCUIT: &[(&str, &str)] = &[("fake.h", include_str!("fake.h")), ("circuit.c", include_str!("circuit.c"))];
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

/// What a script of tools/ has fetched, or whoever sets `variable` has elsewhere. None if it is in neither place.
pub fn fetched(variable: &str, usual: &str) -> Option<PathBuf> {
    std::env::var_os(variable).map(PathBuf::from).or_else(|| Some(PathBuf::from(usual)).filter(|p| p.exists()))
}

/// A place for a file that no other run of the tests uses. What runs have left that
/// are over goes.
pub fn own_file(name: &str) -> PathBuf {
    let runs = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("runs");
    let dir = runs.join(std::process::id().to_string());
    std::fs::create_dir_all(&dir).unwrap();
    for run in std::fs::read_dir(&runs).unwrap().map_while(Result::ok) {
        if !Path::new("/proc").join(run.file_name()).exists() {
            // Another run may be doing the same.
            let _ = std::fs::remove_dir_all(run.path());
        }
    }
    dir.join(name)
}

/// `examples/sentinel` with everything that is real about it. None as long as one of
/// the parts it takes has not been written.
pub fn example() -> Option<(Design, Image)> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock();
    let p = example_project();
    let d = compile(&p);
    match nihilo_native::build(&p, &d) {
        Ok(image) => Some((d, image)),
        Err(diags) => {
            let text = diags.render(&Default::default());
            assert!(text.contains("is not built yet"), "{text}");
            println!("{text}");
            None
        }
    }
}

/// A copy of it.
pub fn example_project() -> Project {
    copied("../../examples/sentinel")
}

/// A copy of a project, for building leaves files in it. `from` is relative to this
/// crate.
pub fn copied(from: &str) -> Project {
    // By its whole path: the test of each package is called `test`, and tests run side by side.
    let name = from.trim_start_matches("../").replace('/', "-");
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join(from);
    let to = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let mut dirs: Vec<PathBuf> = ["", "hw", "fw", "packages"].map(PathBuf::from).into();
    while let Some(dir) = dirs.pop() {
        let Ok(files) = std::fs::read_dir(from.join(&dir)) else { continue };
        std::fs::create_dir_all(to.join(&dir)).unwrap();
        for file in files.map(|f| f.unwrap().path()) {
            let name = dir.join(file.file_name().unwrap());
            if file.is_dir() {
                if name.starts_with("packages") {
                    dirs.push(name);
                }
                continue;
            }
            let copy = to.join(name);
            if std::fs::read(&copy).ok() != std::fs::read(&file).ok() {
                std::fs::copy(&file, &copy).unwrap();
            }
        }
    }
    Project::load(&to).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())))
}

/// `tests/fake/programs/<name>.c`, with macros in front.
pub fn program(name: &str, defines: &[(&str, u64)]) -> Code {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fake/programs/{name}.c"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let defines: String = defines.iter().map(|(n, v)| format!("#define {n} {v}\n")).collect();
    let files = [("chip.h", CHIP.to_string()), ("program.h", PROGRAM.to_string()), ("firmware.c", defines + &text)];
    Code { files: files.map(|(n, t)| (n.to_string(), t)).into(), flash_bytes: 1024, native: Vec::new() }
}

/// One build at a time: what one test has compiled the next finds in the cache.
pub fn build(p: &Project, d: &Design, code: Option<Code>) -> Image {
    build_all(p, d, vec![code])
}

/// With a program for each controller.
pub fn build_all(p: &Project, d: &Design, code: Vec<Option<Code>>) -> Image {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock();
    let built = assemble(p, d, &Pieces { circuit_files: CIRCUIT, circuit: circuit(d), code, bodies: None });
    built.unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())))
}

/// The same with gcc and its sanitizers, which end the process at the first
/// mistake. None: there is no gcc that has them.
pub fn build_sanitized(p: &Project, d: &Design, code: Option<Code>) -> Option<Image> {
    let pieces = Pieces { circuit_files: CIRCUIT, circuit: circuit(d), code: vec![code], bodies: None };
    let cc = compiler(p).unwrap();
    let units = units(p, d, &pieces, &cc).unwrap_or_else(|diags| panic!("{}", diags.render(&Default::default())));
    let dir = p.root.join("sanitized");
    std::fs::create_dir_all(&dir).unwrap();
    let compiled = std::thread::scope(|scope| {
        let threads: Vec<_> = units.iter().map(|unit| scope.spawn(|| sanitized_object(&dir, unit))).collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect::<Option<Vec<PathBuf>>>()
    });
    let exe = own_file("sanitized");
    let linked = Command::new("gcc").args(SANITIZE).args(compiled?).args(["-lm", "-o"]).arg(&exe).output().unwrap();
    assert!(linked.status.success(), "{}", String::from_utf8_lossy(&linked.stderr));
    Some(Image { exe, hash: "sanitized".into(), answers: None, programs: Vec::new() })
}

const SANITIZE: [&str; 4] = ["-fsanitize=address,undefined", "-fno-sanitize-recover=all", "-g", "-O1"];

/// Kept like the objects of clang: the paths change with the contents.
fn sanitized_object(dir: &Path, (file, flags): &Unit) -> Option<PathBuf> {
    let mut key = DefaultHasher::new();
    (file, flags, SANITIZE).hash(&mut key);
    let object = dir.join(format!("{:016x}.o", key.finish()));
    if !object.is_file() {
        let new = object.with_extension(format!("{}", std::process::id()));
        let out = Command::new("gcc").args(flags).args(SANITIZE).arg("-c").arg(file).arg("-o").arg(&new).output().ok()?;
        let said = String::from_utf8_lossy(&out.stderr);
        if said.contains("fsanitize") {
            return None;
        }
        assert!(out.status.success() && said.is_empty(), "{said}");
        std::fs::rename(&new, &object).unwrap();
    }
    Some(object)
}

/// Design and image out of the text of a device.
pub fn bench(source: &str, code: Option<Code>) -> (Design, Image) {
    let p = project(source);
    let d = compile(&p);
    let image = build(&p, &d, code);
    (d, image)
}

/// A device that uses everything the runtime has, with a program that does not
/// know what it wants, and a story in which something happens all the time.
pub const EVERYTHING: &str = include_str!("everything.nhl");

pub fn options(sc: &Scenario) -> SessionOptions {
    SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain }
}

pub fn start(image: &Image, d: &Design, sc: &Scenario) -> Session {
    Session::start(image, d, &options(sc)).unwrap()
}

/// One that records what happens.
pub fn witnessed(image: &Image, d: &Design, sc: &Scenario) -> Session {
    Session::start_with(image, d, &options(sc), &Tweaks { witness: true, ..Tweaks::default() }).unwrap()
}

pub fn run(image: &Image, d: &Design, name: &str) -> SimReport {
    let sc = scenario(d, name);
    run_scenario(&mut start(image, d, sc), d, sc, &RunOptions::default()).unwrap()
}

pub fn scenario<'d>(d: &'d Design, name: &str) -> &'d Scenario {
    d.scenarios.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("no scenario {name}"))
}

/// What a device logged, as `part: text`.
pub fn log(n: &NodeReport) -> Vec<String> {
    n.log.iter().map(|l| format!("{}: {}", l.part, l.text)).collect()
}

/// Its faults alone.
pub fn faults(n: &NodeReport) -> Vec<String> {
    n.log.iter().filter(|l| l.fault).map(|l| format!("{}: {}", l.part, l.text)).collect()
}

/// The bytes of a picture, out of its text.
pub fn pixels(f: &nihilo_ir::Frame) -> Vec<u8> {
    let mut out = Vec::new();
    for four in f.pixels.as_bytes().chunks(4) {
        let digit = |c: &u8| b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().position(|d| d == c);
        let bits = four.iter().fold(0, |bits, c| bits << 6 | digit(c).unwrap_or(0));
        let count = four.iter().filter(|c| **c != b'=').count() - 1;
        out.extend((0..count).map(|i| (bits >> (16 - 8 * i)) as u8));
    }
    out
}

/// xorshift64*: random enough, and the same everywhere.
pub struct Random(pub u64);

impl Random {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    pub fn pick<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.below(all.len() as u64) as usize]
    }
}

/// How often a campaign repeats: `usual`, or what NIHILO_ROUNDS says.
pub fn rounds(usual: u64) -> u64 {
    std::env::var("NIHILO_ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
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
    let _ = writeln!(out, "const int fake_ground = {};\nconst bool fake_labelled = false;", d.ground);
    out
}
