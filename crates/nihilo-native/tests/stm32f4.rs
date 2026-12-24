//! The STM32F4 model against its reference manual. The tests are C programs in stm32f4/ that
//! play the firmware; rig.h there says how they work. They need no translator. Those that are
//! called `hal..` run the drivers of the package on this computer, see program.h.

mod fake;

use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use nihilo_native::{HEADERS, RunOptions, run_scenario};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{LazyLock, OnceLock};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// What the tests of one chip share.
struct Lab {
    cc: Cc,
    /// All sources, under the names used here.
    dir: PathBuf,
    flags: Vec<String>,
    /// The chip and its surroundings, for every test program.
    objects: Vec<PathBuf>,
    /// The drivers, and what runs them here.
    drivers: OnceLock<Vec<PathBuf>>,
}

static F405: LazyLock<Lab> = LazyLock::new(|| Lab::new("f405", &[]));

fn drivers(lab: &Lab) -> Vec<PathBuf> {
    let mut list = Vec::new();
    files(&Path::new(ROOT).join("registry/mcu/stm32f4/fw"), "chip/fw/", &mut list);
    let mut sources: Vec<&str> = list.iter().map(|(name, _)| name.as_str()).filter(|n| n.ends_with(".c")).collect();
    // The vectors and the way to main() are for the chip only.
    sources.retain(|n| *n != "chip/fw/startup.c");
    sources.push("tests/program.c");
    lab.compile(&sources)
}

/// Files under `dir` with their paths behind `prefix`, in order.
fn files(dir: &Path, prefix: &str, list: &mut Vec<(String, Vec<u8>)>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        let name = format!("{prefix}{}", path.file_name().unwrap().to_str().unwrap());
        if path.is_dir() {
            files(&path, &format!("{name}/"), list);
        } else {
            list.push((name, std::fs::read(&path).unwrap()));
        }
    }
}

impl Lab {
    fn new(chip: &str, more: &[&str]) -> Lab {
        let mut list: Vec<(String, Vec<u8>)> = HEADERS.iter().map(|(n, text)| (n.to_string(), text.as_bytes().to_vec())).collect();
        let sources = [
            ("registry/mcu/stm32f4", "chip/"),
            ("crates/nihilo-native/rt", "rt/"),
            ("crates/nihilo-native/fw", "fw/"),
            ("crates/nihilo-native/tests/bench", "bench/"),
            ("crates/nihilo-native/tests/stm32f4", "tests/"),
        ];
        sources.iter().for_each(|(from, prefix)| files(&Path::new(ROOT).join(from), prefix, &mut list));
        let cc = Cc::new(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("stm32f4")).unwrap();
        let dir = cc.directory(list).unwrap();
        let mut flags: Vec<String> = HOST_FLAGS.iter().map(|s| s.to_string()).collect();
        flags.extend([
            "-Werror".into(),
            format!("-DCHIP=stm32{chip}"),
            format!("-DSTM32{}", chip.to_uppercase()),
            "-include".into(),
            dir.join("tests/names.h").display().to_string(),
        ]);
        flags.extend(more.iter().map(|s| s.to_string()));
        // In tests/host lies the file that takes the place of the one of the same name in chip/fw.
        flags.extend(["", "bench", "tests/host", "chip/fw", "fw"].map(|sub| format!("-I{}", dir.join(sub).display())));
        let mut lab = Lab { cc, dir, flags, objects: Vec::new(), drivers: OnceLock::new() };
        lab.objects = lab.compile(&[&format!("chip/{chip}.c"), "rt/nh_cortex.c", "tests/rig.c"]);
        lab
    }

    fn compile(&self, files: &[&str]) -> Vec<PathBuf> {
        let units: Vec<_> = files.iter().map(|f| (self.dir.join(f), self.flags.clone())).collect();
        self.cc.objects(&units, Key::Text).unwrap_or_else(|e| panic!("{e:#?}")).into_iter().map(|b| b.path).collect()
    }

    /// Builds the test program `name` and runs it. It says `ok` or what is wrong.
    fn run(&self, name: &str) {
        let own = self.compile(&[&format!("tests/{name}.c")]);
        let drivers: &[PathBuf] = if name.starts_with("hal") { self.drivers.get_or_init(|| drivers(self)) } else { &[] };
        let exe = self.cc.link(&[&self.objects[..], drivers, &own].concat(), &["-lm"], "exe").unwrap();
        let out = Command::new(exe).output().unwrap();
        let (said, cases) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert_eq!(said.trim_end(), "ok", "in {}", cases.lines().last().unwrap_or(name));
        assert!(out.status.success(), "{:?}", out.status);
    }
}

macro_rules! model {
    ($chip:ident $lab:ident: $($name:ident)*) => {
        mod $chip {
            $(#[test]
            fn $name() {
                super::$lab.run(stringify!($name));
            })*
        }
    };
}
model!(stm32f405 F405: adc can clock dma hal hal_buses hal_motor hal_usb pins spi timer usart usb);

/// The second device beside the package; the first is played with those of all packages.
#[test]
fn a_computer_finds_a_serial_port() {
    let from = Path::new(ROOT).join("registry/mcu/stm32f4/test/usb");
    let mut p = fake::project(&std::fs::read_to_string(from.join("main.nhl")).unwrap());
    p.root = fake::own_file("stm32f4-usb");
    std::fs::create_dir_all(&p.root).unwrap();
    std::fs::copy(from.join("main.c"), p.root.join("main.c")).unwrap();
    p.manifest.device.firmware = vec!["main.c".into()];
    let d = fake::compile(&p);
    let image = nihilo_native::build(&p, &d).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())));
    assert_eq!(d.scenarios.len(), 6);
    for sc in &d.scenarios {
        let report = run_scenario(&mut fake::start(&image, &d, sc), &d, sc, &RunOptions::default()).unwrap();
        assert!(report.passed, "{}: {:#?} {:#?}", sc.name, report.checks, fake::log(&report.nodes[0]));
    }
}
