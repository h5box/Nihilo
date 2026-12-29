//! What compiles the model of a chip with a Cortex-M, the rig around it and the test programs, and runs them. The
//! programs are C; cortex_rig.h says how they work. Those that are called `hal..` run the drivers of the package on
//! this computer, see cortex_program.c.

use nihilo_native::HEADERS;
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// What the tests of one chip share.
pub struct Lab {
    cc: Cc,
    /// All sources, under the names used here.
    dir: PathBuf,
    flags: Vec<String>,
    /// The chip and its surroundings, for every test program.
    objects: Vec<PathBuf>,
    /// Where the packages lie whose model and drivers this one shares.
    lenders: Vec<String>,
    /// The drivers, and what runs them here.
    drivers: OnceLock<Vec<PathBuf>>,
}

fn drivers(lab: &Lab) -> Vec<PathBuf> {
    let mut list = Vec::new();
    files(&lab.dir.join("chip/fw"), "chip/fw/", &mut list);
    // What the package of another chip lends comes after the own files, which take the place of those with their name.
    for from in &lab.lenders {
        files(&lab.dir.join(from).join("fw"), &format!("{from}/fw/"), &mut list);
    }
    let last = |name: &str| name.rsplit('/').next().unwrap_or_default().to_string();
    let mut known = std::collections::BTreeSet::new();
    let mut sources: Vec<&str> =
        list.iter().map(|(name, _)| name.as_str()).filter(|n| n.ends_with(".c") && known.insert(last(n))).collect();
    // The vectors and the way to main() are for the chip only.
    sources.retain(|n| !["startup.c", "boot2.c"].contains(&last(n).as_str()));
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
    /// `package` below registry/mcu has the chip of that name, whose model is `chip`.c; `tests` holds the programs,
    /// `define` is what the package has among its cflags, and `shared` are files that the tests of another one have.
    /// `lenders`: packages that this one shares files of its model and its drivers with, such as `mcu/rp2350`.
    pub fn new(package: &str, chip: &str, symbol: &str, define: &[&str], shared: &[String], lenders: &[&str]) -> Lab {
        let mut list: Vec<(String, Vec<u8>)> = HEADERS.iter().map(|(n, text)| (n.to_string(), text.as_bytes().to_vec())).collect();
        let sources: [(&str, &str); 5] = [
            (&format!("registry/mcu/{package}"), "chip/"),
            ("crates/nihilo-native/rt", "rt/"),
            ("crates/nihilo-native/fw", "fw/"),
            ("crates/nihilo-native/tests/bench", "bench/"),
            (&format!("crates/nihilo-native/tests/{package}"), "tests/"),
        ];
        sources.iter().for_each(|(from, prefix)| files(&Path::new(ROOT).join(from), prefix, &mut list));
        for part in lenders.iter().flat_map(|l| ["fw", "soc"].map(|sub| format!("{l}/{sub}"))) {
            files(&Path::new(ROOT).join("registry").join(&part), &format!("{part}/"), &mut list);
        }
        for file in shared {
            let path = Path::new(ROOT).join("crates/nihilo-native/tests").join(file);
            list.push((format!("tests/{}", path.file_name().unwrap().to_str().unwrap()), std::fs::read(&path).unwrap()));
        }
        let cc = Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join(package)).unwrap();
        let dir = cc.directory(list).unwrap();
        let mut flags: Vec<String> = HOST_FLAGS.iter().map(|s| s.to_string()).collect();
        flags.extend(["-Werror".into(), format!("-DCHIP={symbol}"), "-include".into(), dir.join("tests/names.h").display().to_string()]);
        flags.extend(define.iter().map(|s| s.to_string()));
        // In tests/host lies the file that takes the place of the one of the same name in chip/fw.
        flags.extend(["", "bench", "tests", "tests/host", "chip/fw", "fw"].map(|sub| format!("-I{}", dir.join(sub).display())));
        let lenders = lenders.iter().map(|l| l.to_string()).collect();
        let mut lab = Lab { cc, dir, flags, objects: Vec::new(), lenders, drivers: OnceLock::new() };
        lab.objects = lab.compile(&[&format!("chip/{chip}.c"), "rt/nh_cortex.c", "tests/rig.c", "bench/bus.c"]);
        lab
    }

    fn compile(&self, files: &[&str]) -> Vec<PathBuf> {
        let units: Vec<_> = files.iter().map(|f| (self.dir.join(f), self.flags.clone())).collect();
        self.cc.objects(&units, Key::Text).unwrap_or_else(|e| panic!("{e:#?}")).into_iter().map(|b| b.path).collect()
    }

    /// Builds the test program `name` and runs it. It says `ok` or what is wrong.
    pub fn run(&self, name: &str) {
        let own = self.compile(&[&format!("tests/{name}.c")]);
        let drivers: &[PathBuf] = if name.starts_with("hal") { self.drivers.get_or_init(|| drivers(self)) } else { &[] };
        let exe = self.cc.link(&[&self.objects[..], drivers, &own].concat(), &["-lm"], "exe").unwrap();
        let out = Command::new(exe).output().unwrap();
        let (said, cases) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert_eq!(said.trim_end(), "ok", "in {}", cases.lines().last().unwrap_or(name));
        assert!(out.status.success(), "{:?}", out.status);
    }
}
