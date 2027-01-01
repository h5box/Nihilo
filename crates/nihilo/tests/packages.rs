//! Every package of the registry against what lies beside it in `test/`: a device whose
//! scenarios show what the datasheet promises, devices that are wrong, and the pin table as
//! somebody read it who had not seen the package. docs/PARTS.md says how to write them.
//!
//! `NIHILO_PACKAGES=sensor/,power/ap2112k` takes only this package and those whose path begins with `sensor/`.

use nihilo_ir::{
    Design, DesignRules, Diag, Element, ElementKind, Face, Fidelity, Footprint, Layout, Need, Net, NetKind, Pad, PadKind, PartClass,
    PartDef, PinDef, PinKind, PinRef, Placement, Range, Severity, SimReport, Sourcing,
};
use nihilo_lang::{PackageInfo, Project, Registry, TESTS, compile, describe};
use nihilo_native::build::build_for;
use nihilo_native::cc::Cc;
use nihilo_native::{Host, RunOptions, Session, SessionOptions, build_firmware, build_with, findings, run_scenario};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

#[path = "packages/limits.rs"]
mod limits;

/// `NIHILO_PACKAGES_ROOT` names another directory, such as one with a mistake in it.
fn root() -> PathBuf {
    let own = || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../registry");
    std::env::var_os("NIHILO_PACKAGES_ROOT").map_or_else(own, PathBuf::from).canonicalize().unwrap()
}

/// The packages as they are on the disk, not as they were when this was compiled.
fn registry() -> Registry {
    let mut r = Registry::default();
    r.add_dir(&root());
    assert!(r.problems.0.is_empty(), "{:?}", r.problems);
    r
}

fn chosen(r: &Registry) -> Vec<String> {
    let wanted = std::env::var("NIHILO_PACKAGES").unwrap_or_default();
    let wanted: Vec<&str> = wanted.split(',').map(str::trim).filter(|w| !w.is_empty()).collect();
    let all: Vec<&str> = r.paths().collect();
    if wanted.is_empty() {
        return all.into_iter().map(String::from).collect();
    }
    // In the order in which they are named, so that whoever knows which one takes longest can begin with it.
    let mut out: Vec<String> = Vec::new();
    for w in wanted {
        let whole = all.contains(&w);
        out.extend(all.iter().filter(|p| if whole { **p == w } else { p.starts_with(w) }).map(|p| p.to_string()));
    }
    let mut seen = BTreeSet::new();
    out.retain(|p| seen.insert(p.clone()));
    assert!(!out.is_empty(), "NIHILO_PACKAGES names no package");
    out
}

/// Runs `f` for every item on all cores. The answers come in the order of the items.
fn on_all_cores<T: Sync>(items: &[T], f: impl Fn(&T) -> Vec<String> + Sync) -> Vec<String> {
    let (next, found) = (AtomicUsize::new(0), Mutex::new(BTreeMap::new()));
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, usize::from).min(items.len()) {
            s.spawn(|| {
                while let Some((i, item)) = Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|i| Some((i, items.get(i)?))) {
                    let answer = f(item);
                    found.lock().unwrap().insert(i, answer);
                }
            });
        }
    });
    found.into_inner().unwrap().into_values().flatten().collect()
}

fn shown(d: &Diag) -> String {
    let at = d.span.as_ref().map_or(String::new(), |s| format!("{}:{}: ", s.file, s.line));
    let help = d.help.as_ref().map_or(String::new(), |h| format!(" ({h})"));
    format!("{at}{} {}{help}", d.code, d.message)
}

/// Every display whose model gives a picture says its size, and it is the one of the picture: `check` holds the pictures that
/// a scenario expects against what the package says, before anything runs.
fn screens(d: &Design, package: &str, played: &[SimReport]) -> Vec<String> {
    let mut wrong = BTreeSet::new();
    for (i, p) in d.parts.iter().enumerate() {
        let def = &d.defs[p.def];
        if def.package != package || def.class != PartClass::Display {
            continue;
        }
        let seen: BTreeSet<_> =
            played.iter().flat_map(|r| &r.nodes).flat_map(|n| &n.frames).filter(|f| f.part == i).map(|f| (f.width, f.height)).collect();
        if seen != def.screen.into_iter().collect() {
            wrong.insert(format!("{}: `screen` says {:?}, and its model gives {seen:?}", def.name, def.screen));
        }
    }
    wrong.into_iter().collect()
}

/// A device to be built and played, and the codes that have to be found in it.
struct Trial {
    package: String,
    dir: PathBuf,
    /// `None` for the device that is right.
    wrong: Option<String>,
}

fn trials(packages: &[String]) -> Vec<Trial> {
    let mut out = Vec::new();
    for package in packages {
        let dir = root().join(package).join(TESTS);
        if !dir.is_dir() {
            continue;
        }
        if dir.join("nihilo.toml").is_file() {
            out.push(Trial { package: package.clone(), dir: dir.clone(), wrong: None });
        }
        let Ok(all) = std::fs::read_dir(dir.join("wrong")) else { continue };
        let mut names: Vec<String> = all.map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.ends_with(".nhl")).collect();
        names.sort();
        out.extend(names.into_iter().map(|n| Trial { package: package.clone(), dir: dir.clone(), wrong: Some(n) }));
    }
    out
}

fn attempt(t: &Trial, registry: &Registry) -> Result<(), Vec<String>> {
    let failed = |d: nihilo_ir::Diags| d.0.iter().map(shown).collect::<Vec<_>>();
    let mut project = Project::load(&t.dir).map_err(failed)?;
    if project.root != t.dir {
        return Err(vec!["test/ has no nihilo.toml".into()]);
    }
    // The packages of the disk, and those that the test brings itself. A lock file that somebody's run left here counts for the pins alone.
    project.any_package = true;
    project.registry = registry.clone();
    project.registry.add_dir(&t.dir.join("packages"));
    let mut wanted = BTreeSet::new();
    let mut words: Vec<String> = Vec::new();
    if let Some(file) = &t.wrong {
        project.manifest.device.hardware = format!("wrong/{file}");
        let text = project.source(&format!("wrong/{file}")).map_err(|d| vec![shown(&d)])?;
        let first = text.lines().next().unwrap_or_default();
        // `// S003 "average current"`: with words that one of its findings has to say, where a code tells of several things.
        let pieces: Vec<&str> = first.trim_start_matches('/').split('"').collect();
        wanted = pieces.iter().step_by(2).flat_map(|p| p.split_whitespace()).map(String::from).collect();
        words = pieces.iter().skip(1).step_by(2).map(|w| w.to_string()).collect();
        let is_code =
            |c: &String| c.len() == 4 && c.starts_with(|x: char| x.is_ascii_uppercase()) && c[1..].bytes().all(|b| b.is_ascii_digit());
        if wanted.is_empty() || !wanted.iter().all(is_code) {
            return Err(vec!["its first line has to name what is found, for example `// C004`".into()]);
        }
    }

    let compiled = compile(&project);
    let mut found = compiled.diags.0;
    let design = compiled.design;
    found.extend(design.iter().flat_map(|d| nihilo_check::check(d).0));
    let mut played = Vec::new();
    if let Some(d) = design.as_ref().filter(|_| !found.iter().any(Diag::is_error)) {
        if t.wrong.is_none() && !d.scenarios.iter().any(|s| !s.expects.is_empty()) {
            return Err(vec!["no scenario expects anything, so nothing is tested".into()]);
        }
        let firmware = build_firmware(&project, d).map_err(failed)?;
        let image = build_with(&project, d, firmware.as_ref()).map_err(failed)?;
        for fidelity in [Fidelity::Fast, Fidelity::Exact] {
            for sc in &d.scenarios {
                let start = SessionOptions { fidelity, nodes: sc.nodes, chain: sc.chain };
                let run = Session::start(&image, d, &start).and_then(|mut s| run_scenario(&mut s, d, sc, &RunOptions::default()));
                played.push(run.map_err(|e| vec![format!("scenario {} ({fidelity:?}): {}", sc.name, shown(&e))])?);
            }
        }
        found.extend(findings(d, &played).0);
        let wrong = screens(d, &t.package, &played);
        if !wrong.is_empty() {
            return Err(wrong);
        }
    }
    // A test shows what a part does, also after its maker has given it up; whoever puts one into a device is told.
    // Any other part in the test has to be one that can be bought.
    let own: BTreeSet<&str> =
        design.iter().flat_map(|d| d.parts.iter().filter(|p| d.defs[p.def].package == t.package).map(|p| p.path.as_str())).collect();
    found.retain(|d| d.code != "C040" || !d.subject.iter().any(|s| own.contains(s.as_str())));
    if t.wrong.is_none() {
        let errors: Vec<String> = found.iter().filter(|d| d.is_error()).map(shown).collect();
        return if errors.is_empty() { Ok(()) } else { Err(errors) };
    }
    let codes: BTreeSet<String> = found.iter().map(|d| d.code.clone()).collect();
    let missing = wanted.difference(&codes).map(|c| format!("{c} was not found"));
    let unsaid = words.iter().filter(|w| !found.iter().any(|d| d.message.contains(*w))).map(|w| format!("nothing says \"{w}\""));
    let more =
        found.iter().filter(|d| d.severity > Severity::Note && !wanted.contains(&d.code)).map(|d| format!("also found: {}", shown(d)));
    let all: Vec<String> = missing.chain(unsaid).chain(more).collect();
    if all.is_empty() { Ok(()) } else { Err(all) }
}

#[test]
fn devices_do_what_their_datasheets_say() {
    let registry = registry();
    let all = trials(&chosen(&registry));
    let took = Mutex::new(BTreeMap::new());
    let failures = on_all_cores(&all, |t| {
        let name = format!("{}/{TESTS}{}", t.package, t.wrong.as_ref().map_or(String::new(), |w| format!("/wrong/{w}")));
        let begun = Instant::now();
        let answer = attempt(t, &registry);
        *took.lock().unwrap().entry(t.package.clone()).or_insert(0.0) += begun.elapsed().as_secs_f64();
        match answer {
            Ok(()) => Vec::new(),
            Err(why) => vec![format!("{name}\n    {}", why.join("\n    "))],
        }
    });
    // `.github/parts.py` shares the packages out by this.
    let mut took: Vec<(String, f64)> = took.into_inner().unwrap().into_iter().filter(|t| t.1 >= 20.0).collect();
    took.sort_by(|a, b| b.1.total_cmp(&a.1));
    took.iter().for_each(|(package, seconds)| println!("{seconds:.0} s  {package}"));
    assert!(failures.is_empty(), "{} of {} devices:\n{}", failures.len(), all.len(), failures.join("\n"));
    println!("{} devices", all.len());
}

/// On Windows our own headers stand in for the C library, and clang and lld make its programs on any system: what they lack
/// is found here, and not by somebody who has only that computer.
#[test]
fn models_compile_for_windows() {
    // The one that belongs to clang, which need not be on the path.
    let clang = std::env::var("NIHILO_CLANG").unwrap_or("clang".into());
    let linker = std::process::Command::new(clang).arg("-print-prog-name=lld-link").output().unwrap();
    let linker = String::from_utf8(linker.stdout).unwrap();
    if !std::process::Command::new(linker.trim()).arg("--version").output().is_ok_and(|o| o.status.success()) {
        eprintln!("lld-link is not installed, nothing was tested");
        return;
    }
    let registry = registry();
    let all: Vec<Trial> = trials(&chosen(&registry)).into_iter().filter(|t| t.wrong.is_none()).collect();
    let cc = Cc::shared(&Path::new(env!("CARGO_TARGET_TMPDIR")).join("windows")).unwrap();
    let failures = on_all_cores(&all, |t| {
        let mut project = Project::load(&t.dir).unwrap();
        project.registry = registry.clone();
        project.registry.add_dir(&t.dir.join("packages"));
        // What is wrong with it otherwise, the test above says.
        let Some(d) = compile(&project).design else { return Vec::new() };
        let said = build_for(Host::Windows, &cc, &project, &d, &[]).err().unwrap_or_default();
        said.0.iter().map(|d| format!("{}: {}", t.package, shown(d))).collect()
    });
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// ------------------------------------------------------------------- what a package says

/// Packages from the time before there were two readers. The list only gets shorter.
const READ_ONCE: &[&str] = &["switch/ts1187a"];

const KINDS: &[(&str, PinKind)] = &[
    ("power-in", PinKind::PowerIn),
    ("power-out", PinKind::PowerOut),
    ("ground", PinKind::Ground),
    ("input", PinKind::Input),
    ("output", PinKind::Output),
    ("bidir", PinKind::Bidir),
    ("open-drain", PinKind::OpenDrain),
    ("analog", PinKind::Analog),
    ("passive", PinKind::Passive),
    ("no-connect", PinKind::NoConnect),
];

/// Letters and digits: one writes `CS#`, the other `CS`.
fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_uppercase()
}

/// `pad,name,kind`, and `part` in front where a package has several.
fn compare_pins(info: &PackageInfo, table: &str) -> Vec<String> {
    let mut lines = table.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#'));
    let head = lines.next().map_or("", |(_, l)| l.trim());
    let many = match head {
        "pad,name,kind" => false,
        "part,pad,name,kind" => true,
        _ => return vec![format!("pins.csv begins with `{head}` instead of `pad,name,kind` or `part,pad,name,kind`")],
    };
    let real: Vec<&PartDef> = info.parts.iter().map(|p| &p.def).filter(|d| !d.is_virtual()).collect();
    if !many && real.len() != 1 {
        return vec![format!("pins.csv needs the column `part`: the package has {} parts", real.len())];
    }
    let mut out = Vec::new();
    let mut seen: BTreeSet<(&str, String)> = BTreeSet::new();
    for (i, line) in lines {
        let mut fields: Vec<&str> = line.split(',').map(str::trim).collect();
        let part = if many { fields.remove(0) } else { real[0].name.as_str() };
        let at = format!("pins.csv:{}", i + 1);
        let (Some(def), [pad, name, kind]) = (real.iter().find(|d| d.name == part), &fields[..]) else {
            out.push(format!("{at}: `{line}` is not a pad of a part of this package"));
            continue;
        };
        seen.insert((&def.name, pad.to_string()));
        let Some(pin) = def.pins.iter().find(|p| p.pads.iter().any(|x| x == pad)) else {
            out.push(format!("{at}: pad {pad} is {name}, but {} has no such pad", def.name));
            continue;
        };
        if plain(&pin.name) != plain(name) {
            out.push(format!("{at}: pad {pad} is {name}, but the package says {}", pin.name));
        }
        let own = KINDS.iter().find(|(_, k)| *k == pin.kind).unwrap().0;
        if own != *kind {
            out.push(format!("{at}: pad {pad} ({name}) is {kind}, but the package says {own}"));
        }
    }
    for def in real {
        // A shaft has a number and no pad.
        let soldered = |pad: &String| def.footprints.iter().any(|f| f.pads.iter().any(|x| x.num == *pad));
        let all = def.pins.iter().flat_map(|p| &p.pads).filter(|pad| soldered(pad));
        let missing = all.filter(|pad| !seen.contains(&(def.name.as_str(), pad.to_string())));
        out.extend(missing.map(|pad| format!("pins.csv does not have pad {pad} of {}", def.name)));
    }
    out
}

#[test]
fn two_readers_agree_about_the_pins() {
    let project = Project { registry: registry(), ..Project::detached() };
    let mut wrong = Vec::new();
    for path in chosen(&project.registry) {
        let info = describe(&project, &path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        let found = match std::fs::read_to_string(root().join(&path).join(TESTS).join("pins.csv")) {
            Ok(table) => compare_pins(&info, &table),
            Err(_) => {
                // The two ends of a resistor are alike, those of a diode are not.
                let turned = |d: &PartDef| d.needs.iter().any(|n| matches!(n, Need::Polarity { .. }));
                let polar = |d: &PartDef| matches!(d.class, PartClass::Diode | PartClass::Led | PartClass::Battery) || turned(d);
                let many = |d: &PartDef| !d.is_virtual() && (polar(d) || d.pins.iter().flat_map(|p| &p.pads).count() > 2);
                let needed = info.parts.iter().any(|p| many(&p.def)) && !READ_ONCE.contains(&path.as_str());
                needed.then(|| "it has no test/pins.csv".to_string()).into_iter().collect()
            }
        };
        wrong.extend(found.into_iter().map(|f| format!("{path}: {f}")));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Open drains at which the part listens too: buses, lines with one wire, a reset that others may pull. Every other one that no
/// port of the part reads only speaks.
const LISTENS: &[&str] = &["SDA", "SCL", "SDI", "SDIO", "DIO", "DQ", "RST", "LIN", "SDA1", "SDA2", "SCL1", "SCL2"];
/// Packages whose pins that only speak still have input levels, or which nobody has asked yet whether they listen. Such a
/// pin gets S006 for a slow supply behind its resistor. Whoever repairs one takes it away here.
const SPEAKS_AND_HAS_LEVELS: &[&str] = &[
    "battery/bq24074",
    "battery/bq24650",
    "battery/bq25756",
    "battery/bq25895",
    "battery/bq27220",
    "battery/bq34z100",
    "battery/max17048",
    "connector/raspberry-cm5",
    "encoder/magnetic",
    "gate-driver/drv8301",
    "gate-driver/drv8323",
    "imu/bmi270",
    "imu/bno055",
    "imu/icm20948",
    "imu/lsm6dsv16x",
    "imu/six-axis",
    "motor-driver/h-bridge",
    "motor-driver/stepper",
    "motor-driver/tmc2240",
    "power/ch221k",
    "power/ch224a",
    "power/fusb302b",
    "power/lm5069",
    "power/lm5146",
    "power/lm5164",
    "power/lmr16030",
    "power/lmr33630",
    "power/stusb4500",
    "power/tps25940",
    "power/tps259474",
    "power/tps26600",
    "power/tps62130",
    "power/tps63020",
    "power/tps63802",
    "protection/tpd2s701",
    "sensor/magnetometer",
];

/// `vih` and `vil` belong to an input. A pin that only speaks has none, so nothing can leave its guaranteed level there.
#[test]
fn a_pin_that_only_speaks_has_no_input_levels() {
    let project = Project { registry: registry(), ..Project::detached() };
    let mut wrong = Vec::new();
    for path in chosen(&project.registry) {
        let info = describe(&project, &path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        let reads = |def: &PartDef, i: usize| def.ports.iter().any(|x| x.roles.iter().any(|(_, pin)| *pin == i));
        let speaks = |def: &PartDef, i: usize| match def.pins[i].kind {
            PinKind::Output => true,
            PinKind::OpenDrain => !LISTENS.contains(&def.pins[i].name.as_str()) && !reads(def, i),
            _ => false,
        };
        let odd = |def: &PartDef| -> Vec<String> {
            let levels = |i: &usize| def.pins[*i].vih.is_some() || def.pins[*i].vil.is_some();
            let pins = (0..def.pins.len()).filter(|i| speaks(def, *i) && levels(i));
            pins.map(|i| format!("{path}: {}.{} only speaks and has `vih` or `vil`", def.name, def.pins[i].name)).collect()
        };
        let found: Vec<String> = info.parts.iter().flat_map(|part| odd(&part.def)).collect();
        match (found.is_empty(), SPEAKS_AND_HAS_LEVELS.contains(&path.as_str())) {
            (false, false) => wrong.extend(found),
            (true, true) => wrong.push(format!("{path} is repaired: take it out of SPEAKS_AND_HAS_LEVELS")),
            _ => {}
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Footprints that do not count around the case counter-clockwise, and why.
const NOT_AROUND: &[(&str, &str, &str)] = &[
    ("sensor/bme280", "LGA-8-2.5x2.5", "Bosch counts clockwise; KiCad has it as Bosch_LGA-8_2.5x2.5mm_P0.65mm_ClockwisePinNumbering"),
    ("sensor/bme688", "LGA-8-3x3", "Bosch counts clockwise; KiCad has it as Bosch_LGA-8_3x3mm_P0.8mm_ClockwisePinNumbering"),
    ("imu/six-axis", "LGA-16 3x4.5", "Bosch counts the BMI088 clockwise, figure 11 of its datasheet"),
    ("relay/hf2150", "RELAY-HF2150-1A", "the maker gives the pins of the relay no order around the case"),
];

/// Twice the area around which the pads 1, 2, 3 .. run, square millimetres: positive if they go
/// counter-clockwise. `None` for less than three, and for those that lie in one row.
fn turning(fp: &Footprint) -> Option<f64> {
    // Several pads of one number count as one: x and y of the middle, and the area.
    let mut by_number: BTreeMap<u32, (f64, f64, f64)> = BTreeMap::new();
    for p in fp.pads.iter().filter(|p| p.kind != PadKind::Via) {
        let (x, y, area) = by_number.entry(p.num.parse().ok()?).or_default();
        let more = p.w * p.h;
        (*x, *y) = ((*x * *area + p.x * more) / (*area + more), (*y * *area + p.y * more) / (*area + more));
        *area += more;
    }
    let mut pads: Vec<(f64, f64, f64)> = by_number.into_values().collect();
    // The row ends at the one in the middle below the case; what follows, such as pads that hold
    // the corners of a module, does not run around it.
    if let Some(middle) = pads.iter().skip(4).position(|(x, y, _)| x.abs() < 0.3 && y.abs() < 0.3) {
        pads.truncate(4 + middle);
    }
    // A tab lies across from the legs and has the number of the one in their middle: it comes last.
    let tab = (0..pads.len()).max_by(|a, b| pads[*a].2.total_cmp(&pads[*b].2))?;
    if pads.iter().enumerate().all(|(i, p)| i == tab || p.2 * 2.0 < pads[tab].2) {
        let tab = pads.remove(tab);
        pads.push(tab);
    }
    let next = pads.iter().cycle().skip(1);
    let area: f64 = pads.iter().zip(next).map(|(a, b)| a.0 * b.1 - b.0 * a.1).sum();
    (pads.len() > 2 && area.abs() > 0.1).then_some(area)
}

/// Three legs with and without a tab, as makers draw them from above.
#[test]
fn which_way_round_pads_run() {
    let project = Project { registry: registry(), ..Project::detached() };
    // Pin 2 is the leg in the middle and the tab; pin 3 stands alone across from two; around an IC;
    // a module with four more pads at its corners.
    for path in ["power/78l05", "transistor/ao3400a", "power/ap2112k", "mcu/esp32c3"] {
        let mut fp = describe(&project, path).unwrap().parts[0].def.footprints[0].clone();
        assert!(turning(&fp).unwrap() > 0.0, "{path}");
        fp.pads.iter_mut().for_each(|p| p.x = -p.x);
        assert!(turning(&fp).unwrap() < 0.0, "{path} mirrored");
    }
}

/// A chip that sends a current of its own through a resistor outside is judged on the production test with 30 % more and
/// less of it, for such a current has a spread: the limit that the resistor sets is still that of the resistor.
#[test]
fn a_limit_belongs_to_the_resistor_outside() {
    let registry = registry();
    let mut wrong = Vec::new();
    for package in ["power/lm5069", "power/tps2553", "power/tps26600"] {
        let mut project = Project::load(&root().join(package).join("test")).unwrap();
        project.registry = registry.clone();
        project.registry.add_dir(&project.root.join("packages"));
        let good = compile(&project).design.unwrap();
        for share in [0.7, 1.3] {
            let mut d = good.clone();
            let mut probes = 0;
            for e in d.parts.iter_mut().flat_map(|p| &mut p.elements).filter(|e| e.name == "probe") {
                *e.params.get_mut("amps").unwrap() *= share;
                probes += 1;
            }
            assert!(probes > 0, "{package}");
            let image = build_with(&project, &d, &[]).unwrap();
            for sc in &d.scenarios {
                let start = SessionOptions { fidelity: Fidelity::Fast, nodes: sc.nodes, chain: sc.chain };
                let run = Session::start(&image, &d, &start).and_then(|mut s| run_scenario(&mut s, &d, sc, &RunOptions::default()));
                let found = findings(&d, &[run.unwrap()]).0;
                wrong.extend(found.iter().filter(|x| x.is_error()).map(|x| format!("{package}, {share} of the current: {}", shown(x))));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `tools/parts` writes packages from tables. Those of its examples, which are invented, compile, bear what their tables say
/// and do on the bench what they promise; and its own tests pass.
#[test]
fn tables_become_packages() {
    let tools = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/parts");
    let run = |args: &[&std::ffi::OsStr]| {
        // The program writes nothing beside itself.
        let out = std::process::Command::new("python3").env("PYTHONDONTWRITEBYTECODE", "1").args(args).output();
        out.map(|o| (o.status.success(), format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr))))
    };
    let Ok((good, said)) = run(&[tools.join("test_parts.py").as_os_str()]) else {
        println!("no python3: what writes packages from tables was not tried");
        return;
    };
    assert!(good, "{said}");
    let made = std::env::temp_dir().join(format!("nihilo-tables-{}", std::process::id()));
    let examples = tools.join("examples");
    let shop = examples.join("shop.csv");
    let words =
        [tools.join("parts.py").into(), "write".into(), examples.into(), "--to".into(), made.clone().into(), "--shop".into(), shop.into()];
    let words: Vec<std::ffi::OsString> = words.into();
    let (good, said) = run(&words.iter().map(|w| w.as_os_str()).collect::<Vec<_>>()).unwrap();
    assert!(good && said.contains(", 0 parts without one"), "{said}");
    let mut registry = registry();
    registry.add_dir(&made);
    let mut wrong = Vec::new();
    let mut all = Vec::new();
    // Beside the packages lies what the parts cost.
    let groups = std::fs::read_dir(&made).unwrap().map(Result::unwrap).filter(|g| g.path().is_dir());
    for group in groups {
        for one in std::fs::read_dir(group.path()).unwrap() {
            let package = format!("{}/{}", group.file_name().to_str().unwrap(), one.unwrap().file_name().to_str().unwrap());
            let dir = made.join(&package).join(TESTS);
            let project = Project { registry: registry.clone(), ..Project::detached() };
            let info = describe(&project, &package).unwrap_or_else(|d| panic!("{package}: {:#?}", d.0));
            wrong.extend(compare_pins(&info, &std::fs::read_to_string(dir.join("pins.csv")).unwrap()));
            for part in &info.parts {
                let each = if part.variants.is_empty() { std::slice::from_ref(&part.def) } else { &part.variants[..] };
                wrong.extend(each.iter().flat_map(|d| impossible(d).into_iter().chain(marks(d))));
            }
            all.push(Trial { package: package.clone(), dir: dir.clone(), wrong: None });
            for file in std::fs::read_dir(dir.join("wrong")).into_iter().flatten() {
                all.push(Trial {
                    package: package.clone(),
                    dir: dir.clone(),
                    wrong: Some(file.unwrap().file_name().into_string().unwrap()),
                });
            }
        }
    }
    assert!(all.len() > 10, "{}", all.len());
    wrong.extend(on_all_cores(&all, |t| match attempt(t, &registry) {
        Ok(()) => Vec::new(),
        Err(why) => vec![format!("{} {:?}\n    {}", t.package, t.wrong, why.join("\n    "))],
    }));
    // A resistor sets the frequency: that of the table, half as much again with two thirds of it, and where it sets how long the
    // high side is closed, six tenths at six tenths of the output.
    for (package, ohms, upper, hertz) in [
        ("power/pace2", 1.0, 1.0, 500e3),
        ("power/pace2", 1.5, 1.0, 750e3),
        ("power/ron1", 1.0, 1.0, 400e3),
        ("power/ron1", 1.5, 1.0, 600e3),
        ("power/ron1", 1.0, 0.6, 240e3),
    ] {
        let dir = made.join("paces");
        wrong.extend(paces(&made.join(package).join(TESTS), &dir, &registry, (ohms, upper), hertz).err());
    }
    std::fs::remove_dir_all(&made).unwrap();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The bench of a step-down converter with another resistor for its frequency, `ohms` times smaller, and with `volts` times its
/// output: whether that is what comes, counted at its switches. Only `exact` has pulses there.
fn paces(bench: &Path, dir: &Path, registry: &Registry, (ohms, volts): (f64, f64), hertz: f64) -> Result<(), String> {
    let text = std::fs::read_to_string(bench.join("main.nhl")).unwrap();
    let number = |line: &str| line.split_once("BenchOhms(").unwrap().1.split_once("kohm").unwrap().0.parse::<f64>().unwrap();
    let mut lines = Vec::new();
    for line in text.lines() {
        let word = line.trim_start();
        if word.starts_with("r_11: ") {
            lines.push(format!("r_11: BenchOhms({}kohm)", number(line) / ohms));
        } else if word.starts_with("u_11: ") {
            // 10 kohm to ground are the other half of the divider.
            lines.push(format!("u_11: BenchOhms({}kohm)", (number(line) + 10.0) * volts - 10.0));
        } else if word.starts_with("expect ") {
            lines.extend((volts == 1.0).then(|| line.to_string()));
        } else {
            lines.push(line.to_string());
        }
    }
    // The second look at the current is that at nine tenths of the load.
    let nine = text.lines().filter(|l| l.trim_start().starts_with("expect current s11")).nth(1).unwrap();
    let when = &nine[nine.find(" from ").unwrap()..];
    let text = lines.join("\n").replacen("harness {", "harness {\ncount: Counter\ncount.IN -- X11\ncount.GND -- GND", 1);
    let text = text.replacen("\ndevice ", "\nuse a/counter\ndevice ", 1).replacen(
        "ms {\n",
        &format!("ms {{\nexpect frequency X11 {}Hz..{}Hz{when}\n", 0.93 * hertz, 1.07 * hertz),
        1,
    );
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir.join("packages/a/counter")).unwrap();
    std::fs::copy(bench.join("nihilo.toml"), dir.join("nihilo.toml")).unwrap();
    std::fs::write(dir.join("main.nhl"), text).unwrap();
    let counter = "package \"1.0.0\"\npart Counter { class harness; pin 1 IN input vih 2V vil 1V; pin 2 GND ground }\n";
    std::fs::write(dir.join("packages/a/counter/package.nhl"), counter).unwrap();
    let mut project = Project::load(dir).unwrap();
    project.registry = registry.clone();
    project.registry.add_dir(&dir.join("packages"));
    let compiled = compile(&project);
    let Some(d) = compiled.design else { return Err(compiled.diags.0.iter().map(shown).collect::<Vec<_>>().join("\n")) };
    let image = build_with(&project, &d, &[]).unwrap();
    let sc = &d.scenarios[0];
    let start = SessionOptions { fidelity: Fidelity::Exact, nodes: sc.nodes, chain: sc.chain };
    let run = Session::start(&image, &d, &start).and_then(|mut s| run_scenario(&mut s, &d, sc, &RunOptions::default())).unwrap();
    let found: Vec<String> = findings(&d, &[run]).0.iter().filter(|x| x.is_error()).map(shown).collect();
    if found.is_empty() { Ok(()) } else { Err(format!("{}, {ohms}, {volts}: {}", bench.display(), found.join("\n"))) }
}

/// The dot that whoever solders goes by lies beside pad 1, or beside the cathode.
fn marks(def: &PartDef) -> Vec<String> {
    // Cases with more legs are marked at pad 1 whatever is inside.
    let two = def.pins.iter().flat_map(|p| &p.pads).count() == 2;
    let cathode = def.pins.iter().find(|p| two && p.name == "K").and_then(|p| p.pads.first());
    let wanted = |num: &str| cathode.map_or(num == "1" || num == "A1", |k| k == num);
    let mut out = Vec::new();
    for fp in &def.footprints {
        let Some((x, y)) = fp.pin1_mark else { continue };
        // From the dot to the edge of the pad.
        let far = |p: &Pad| f64::hypot(((p.x - x).abs() - p.w / 2.0).max(0.0), ((p.y - y).abs() - p.h / 2.0).max(0.0));
        let pads = || fp.pads.iter().filter(|p| !matches!(p.kind, PadKind::Via | PadKind::Npth));
        let Some(own) = pads().filter(|p| wanted(&p.num)).map(far).min_by(f64::total_cmp) else { continue };
        if let Some(near) = pads().filter(|p| !wanted(&p.num)).find(|p| far(p) <= own) {
            out.push(format!("the mark of {} lies beside pad {}", fp.name, near.num));
        }
    }
    out
}

/// Inputs that bear more than three times what they work at, because the chip opens its switch above that: part, pin, and where the
/// document has the two numbers and the threshold between them.
const LETS_GO: &[(&str, &str, &str)] = &[
    ("Bq21040", "VIN", "TI SLUSCE2D, pages 3 to 5: 30 V, 6.45 V, lets go at 6.65 V"),
    ("Bq24072", "IN", "TI SLUS810N, pages 10 and 12: 28 V, 6.4 V, lets go at 6.6 V"),
    ("Bq24073", "IN", "as above"),
    ("Bq24075", "IN", "as above"),
    ("Bq25185", "IN", "TI SLUSF65B, pages 5 and 6: 25 V, 5.5 V, lets go at 18.5 V"),
    ("Tps25200", "IN", "TI SLVSCJ0F, pages 1, 4 and 5: 20 V, 6.5 V, lets go at 7.6 V"),
];

/// What limits cannot be, whatever the document says: found without a second reader, and the only
/// guard of a number that the package has derived itself.
fn impossible(d: &PartDef) -> Vec<String> {
    let r = &d.ratings;
    let mut out = Vec::new();
    if let (Some(watts), Some(theta), Some(junction)) = (r.watts, r.theta_ja, r.junction_c) {
        // The two may hold for different areas of copper, but not for a factor of ten. A chip may be
        // allowed less than its case bears; what is made for power is not.
        let bears = (junction.max - 25.0) / theta;
        let least = if matches!(d.class, PartClass::Transistor | PartClass::Diode | PartClass::Regulator) { 0.3 * bears } else { 0.0 };
        if !(least..=3.0 * bears).contains(&watts) {
            out.push(format!(
                "{watts} W at {theta} C/W would heat it by {:.0} C, and its junction bears {} C",
                watts * theta,
                junction.max
            ));
        }
    }
    for (what, range) in [("ambient", r.ambient_c), ("junction", r.junction_c)] {
        let Some(range) = range else { continue };
        if (range.min.is_finite() && !(-70.0..=0.0).contains(&range.min)) || !(50.0..=200.0).contains(&range.max) {
            out.push(format!("{what} from {} C to {} C", range.min, range.max));
        }
    }
    if let (Some(ambient), Some(junction)) = (r.ambient_c, r.junction_c)
        && ambient.max > junction.max
    {
        out.push(format!("air of {} C around a junction that bears {} C", ambient.max, junction.max));
    }
    if let (Some(amps), Some(peak)) = (r.amps, r.peak_amps)
        && amps > peak
    {
        out.push(format!("{amps} A for long, but only {peak} A for a moment"));
    }
    for p in &d.pins {
        if let (Some(operating), Some(absolute)) = (p.operating, p.absolute)
            && (operating.max > absolute.max || operating.min < absolute.min)
        {
            out.push(format!("{} works at a voltage that destroys it", p.name));
        }
        // No maker leaves that much between the supply he recommends and the one that destroys, but for a chip that lets go of too much.
        if let (PinKind::PowerIn, Some(operating), Some(absolute)) = (p.kind, p.operating, p.absolute)
            && absolute.max.is_finite()
            && !LETS_GO.iter().any(|(part, pin, _)| *part == d.name && *pin == p.name)
            // A lower supply works up to ground.
            && operating.max > 0.0
            && absolute.max > 3.0 * operating.max
        {
            out.push(format!("{} works up to {} V and is said to survive {} V", p.name, operating.max, absolute.max));
        }
    }
    out
}

#[test]
fn limits_do_not_contradict_each_other() {
    let project = Project { registry: registry(), ..Project::detached() };
    let mut wrong = Vec::new();
    for path in chosen(&project.registry) {
        let info = describe(&project, &path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        for p in &info.parts {
            // Each product of a family has limits of its own.
            let all = if p.variants.is_empty() { std::slice::from_ref(&p.def) } else { &p.variants[..] };
            for (i, def) in all.iter().enumerate() {
                let name = p.rows.get(i).map_or(&def.name, |(_, s)| &s.mpn);
                wrong.extend(impossible(def).into_iter().map(|w| format!("{path}: {name}: {w}")));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The land that takes the heat of a case with a tab or a pad below it: larger than three of the
/// others together, and mostly under the body.
fn heat_land(def: &PartDef) -> Option<&str> {
    let fp = def.footprints.first()?;
    let ((w, d, _), (x, y, _)) = (def.body.size_mm, def.body.offset_mm);
    let shared =
        |at: f64, size: f64, of: f64, body: f64| ((at + size / 2.0).min(of + body / 2.0) - (at - size / 2.0).max(of - body / 2.0)).max(0.0);
    let mut lands: Vec<_> = fp.pads.iter().filter(|p| p.drill.is_none() && !p.num.is_empty()).map(|p| (p.w * p.h, p)).collect();
    lands.sort_by(|a, b| b.0.total_cmp(&a.0));
    let [(area, largest), (next, _), ..] = lands[..] else { return None };
    let under = shared(largest.x, largest.w, x, w) * shared(largest.y, largest.h, y, d);
    (area > 3.0 * next && under > 0.5 * area).then_some(&largest.num)
}

/// Older than the law below. Nothing is added to this list; whoever writes the number of a
/// package takes it out.
const WITHOUT_TAB: &str = include_str!("packages/tabs.txt");

/// Without the resistance from the chip to its tab the heat is taken to leave as badly as from a
/// case that has none, and good boards are told that they get too warm.
#[test]
fn a_tab_says_how_well_it_takes_the_heat() {
    let project = Project { registry: registry(), ..Project::detached() };
    let mut wrong = Vec::new();
    for path in chosen(&project.registry) {
        let info = describe(&project, &path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        let all = info.parts.iter().flat_map(|p| if p.variants.is_empty() { std::slice::from_ref(&p.def) } else { &p.variants[..] });
        let mut lacks: Vec<String> = all
            .filter(|d| d.ratings.theta_ja.is_some() && d.ratings.theta_jb.is_none())
            .filter_map(|d| {
                Some(format!(
                    "{path}: {} has a large pad {} and no `theta-jb`: junction to case (bottom), or to the tab",
                    d.name,
                    heat_land(d)?
                ))
            })
            .collect();
        lacks.dedup();
        match (WITHOUT_TAB.lines().any(|l| l == path), lacks.is_empty()) {
            (true, true) => wrong.push(format!("{path}: it says how its tab takes the heat, take it out of tabs.txt")),
            (true, false) => {}
            (false, _) => wrong.append(&mut lacks),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Older than the law below. Nothing is added to this list; whoever has read about the pins of a
/// package takes it out.
const SILENT: &str = include_str!("packages/pins.txt");

/// Pins of a chip that nobody would miss: the check tells of an open supply, ground or input by
/// itself, and an output may always stay open. Of all others only the package knows.
fn silent_pins(def: &PartDef) -> Vec<&str> {
    use PartClass::{Display, Logic, Mcu, Module, Other, Regulator, Sensor, Transistor};
    if !matches!(def.class, Display | Logic | Mcu | Module | Other | Regulator | Sensor | Transistor) || def.pins.len() < 3 {
        return Vec::new();
    }
    let needed = |i: usize| {
        def.needs.iter().any(|n| match n {
            Need::Decoupling { pin, to, .. } => *pin == i || *to == Some(i),
            Need::PullUp { pin, .. } | Need::PullDown { pin, .. } => *pin == i,
            Need::Load { pins, .. } => pins.0 == i || pins.1 == i,
            _ => false,
        })
    };
    let open = |(i, p): &(usize, &PinDef)| {
        matches!(p.kind, PinKind::Analog | PinKind::Passive | PinKind::PowerOut) && !p.required && !p.optional && !needed(*i)
    };
    def.pins.iter().enumerate().filter(open).map(|(_, p)| p.name.as_str()).collect()
}

/// A compensation or a bootstrap that was forgotten looks like a pin that is not used.
/// `cargo test -p nihilo --test packages -- --ignored` tells about all of them.
#[test]
#[ignore = "a law after the sixth train: until then packages arrive that were written without the word"]
fn every_pin_says_whether_it_may_stay_open() {
    let project = Project { registry: registry(), ..Project::detached() };
    let mut wrong = Vec::new();
    for path in chosen(&project.registry) {
        let info = describe(&project, &path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        let lacks: Vec<String> = info
            .parts
            .iter()
            .map(|p| (&p.def.name, silent_pins(&p.def)))
            .filter(|(_, pins)| !pins.is_empty())
            .map(|(name, pins)| format!("{path}: {name} does not say whether {} may stay open: `required` or `optional`", pins.join(", ")))
            .collect();
        match (SILENT.lines().any(|l| l == path), lacks.is_empty()) {
            (true, true) => wrong.push(format!("{path}: every pin is spoken for, take it out of pins.txt")),
            (true, false) => {}
            (false, _) => wrong.extend(lacks),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Packages whose charge pump or upper driver does not name its capacitor yet. It only gets shorter.
const NO_BOOST: &str = include_str!("packages/boost.txt");

/// Whether makers call a pin so that carries a supply above the highest or below the lowest: its capacitor goes to another
/// pin and never to ground.
fn is_boosted(def: &PartDef, p: &PinDef) -> bool {
    const PUMPS: [&str; 13] = ["CP", "CP1", "CP2", "CPH", "CPL", "CPI", "CPO", "VCP", "CB1", "CB2", "CAP2", "CAP3", "VB"];
    let name = p.name.as_str();
    let starts = ["BST", "BOOT", "VBST", "CFLY"].iter().any(|x| name.starts_with(x));
    let phase = name.strip_prefix("VB").is_some_and(|x| x.parse::<u8>().is_ok());
    // A monitor of many cells calls the pins that balance them so.
    let balances = def.pins.iter().any(|x| x.name == "CB3");
    !balances && matches!(p.kind, PinKind::Analog | PinKind::Passive | PinKind::PowerOut) && (starts || phase || PUMPS.contains(&name))
}

/// With this capacitor on ground no upper transistor turns on, and in the simulation of a package that keeps still about it
/// everything runs.
#[test]
fn a_boosted_supply_names_both_ends_of_its_capacitor() {
    let project = Project { registry: registry(), ..Project::detached() };
    let (mut wrong, mut done) = (Vec::new(), Vec::new());
    for path in chosen(&project.registry) {
        let info = describe(&project, &path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        let mut lacks = Vec::new();
        for def in info.parts.iter().map(|p| &p.def) {
            let named =
                |i: usize| def.needs.iter().any(|n| matches!(n, Need::Decoupling { pin, to: Some(to), .. } if *pin == i || *to == i));
            for (_, p) in def.pins.iter().enumerate().filter(|(i, p)| is_boosted(def, p) && !named(*i)) {
                lacks.push(format!("{path}: {}: `need decoupling {} to ..` is missing", def.name, p.name));
            }
        }
        match (NO_BOOST.lines().any(|l| l == path), lacks.is_empty()) {
            (true, true) => done.push(path),
            (true, false) => {}
            (false, _) => wrong.extend(lacks),
        }
    }
    println!("may leave boost.txt: {}", done.join(", "));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A case is counted counter-clockwise when it is seen from above. A footprint that was drawn
/// from the view below runs the other way, and every pad but two carries the wrong net.
/// The case is closed over whatever does not ask for an opening, without a word: a light sensor would sit in the dark.
#[test]
fn what_looks_and_listens_gets_an_opening() {
    use nihilo_ir::PartClass::{Display, Led, Sensor, Sounder, Switch};
    let registry = registry();
    let mut wrong = Vec::new();
    let project = Project { registry: registry.clone(), ..Project::detached() };
    for package in chosen(&registry) {
        let info = describe(&project, &package).unwrap_or_else(|d| panic!("{package}: {:#?}", d.0));
        let text = std::fs::read_to_string(root().join(&package).join("package.nhl")).unwrap();
        for p in &info.parts {
            let d = &p.def;
            let meets_people = matches!(d.class, Display | Led | Sensor | Sounder | Switch) && !d.off_board && !d.is_virtual();
            if meets_people && d.body.openings.is_empty() && !text.contains("// No opening: ") {
                wrong.push(format!("{package}: {} has no `opening`, and no line `// No opening: ..` says why it needs none", d.name));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A scenario for the worst piece with the wrong sign tries the best one, and passes. So whoever turns a knob for the error of a piece
/// has to read which way it goes: "1: reads too much", "above 0 the output is too high".
#[test]
fn a_knob_for_an_error_says_which_way_it_goes() {
    const ERRORS: &[&str] =
        &["deviation", "error", "bias", "offset", "gain", "drift", "linearity", "late", "zero", "span", "creep", "bend"];
    let project = Project { registry: registry(), ..Project::detached() };
    let mut wrong = Vec::new();
    for package in chosen(&project.registry) {
        let info = describe(&project, &package).unwrap_or_else(|d| panic!("{package}: {:#?}", d.0));
        for d in info.parts.iter().map(|p| &p.def) {
            let signed = d.stimuli.iter().filter(|s| s.range.is_some_and(|r| r.min < 0.0 && r.max > 0.0));
            for s in signed.filter(|s| s.name.split(['_', '-']).any(|word| ERRORS.contains(&word))) {
                if !["1: ", "above 0 ", "how much faster", "for more than there are"].iter().any(|says| s.brief.contains(says)) {
                    wrong.push(format!("{package}: {}.{} \"{}\"", d.name, s.name, s.brief));
                }
            }
        }
    }
    wrong.dedup();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The error at rest of a sensor of motion is mostly given as a typical number or as one standard deviation, and whoever takes that for
/// the end proves nothing for one piece in three: its words say which it is, and a knob goes four times as far where it is no limit.
#[test]
fn an_error_at_rest_says_what_kind_of_number_it_is() {
    let project = Project { registry: registry(), ..Project::detached() };
    let mut wrong = Vec::new();
    for package in chosen(&project.registry).iter().filter(|p| p.starts_with("imu/")) {
        let info = describe(&project, package).unwrap_or_else(|d| panic!("{package}: {:#?}", d.0));
        for part in &info.parts {
            for x in part.def.stimuli.iter().filter(|x| x.name.ends_with("_bias")) {
                let most = if x.brief.contains("the most that the datasheet allows") {
                    1.0
                } else if x.brief.contains("no limit") || x.brief.contains("one standard deviation") {
                    4.0
                } else {
                    f64::NAN
                };
                let whole = Some(Range::new(-most, most));
                if x.range != whole || x.bench != whole {
                    wrong.push(format!("{}.{} \"{}\"", part.def.name, x.name, x.brief));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A transistor at the end of its rating is warm, and conducts worse than its curve at 25 °C.
#[test]
fn a_transistor_says_how_it_conducts_when_it_is_hot() {
    // Their documents say nothing of it.
    const SILENT: [&str; 3] = ["M2n7002", "Bss84", "Fs8205a"];
    let project = Project { registry: registry(), ..Project::detached() };
    let mut wrong = Vec::new();
    for package in chosen(&project.registry) {
        let info = describe(&project, &package).unwrap_or_else(|d| panic!("{package}: {:#?}", d.0));
        for part in info.parts.iter().filter(|p| p.def.class == PartClass::Transistor && !p.def.is_virtual()) {
            let field = part.elements.iter().flatten().any(|e| matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos));
            // Silicon between 20 and 100 V: the curves of the makers lie between these.
            let good = part.def.ratings.hot.map_or(SILENT.contains(&part.def.name.as_str()), |h| (1.2..2.2).contains(&h));
            if field && !good {
                wrong.push(format!("{package}: {}", part.def.name));
            }
        }
    }
    assert!(wrong.is_empty(), "no `hot` in `rating`: {wrong:?}");
}

/// The first element of a circuit stands for its part: S003 judges the rating by it where there is no model in C, and the sums for the
/// copper follow it from pin to pin in any part. The few microamperes of a `load` there hide whatever flows through the rest.
#[test]
fn what_is_rated_is_the_first_element() {
    let project = Project { registry: registry(), ..Project::detached() };
    let mut wrong = BTreeSet::new();
    let carries = |e: &Element| {
        use ElementKind::*;
        matches!(e.kind, Ldo | Switch | Nmos | Pmos | Npn | Pnp)
    };
    for package in chosen(&project.registry) {
        let info = describe(&project, &package).unwrap_or_else(|d| panic!("{package}: {:#?}", d.0));
        for part in info.parts.iter().filter(|p| p.def.ratings.amps.is_some()) {
            let mut elements = part.elements.iter().flatten();
            let Some(first) = elements.next() else { continue };
            let hides = matches!(first.kind, ElementKind::Load | ElementKind::Supply);
            if hides && (part.def.behavior.is_none() || elements.any(carries)) {
                wrong.insert(format!("{package}: {} of {}", first.name, part.def.name));
            }
        }
    }
    assert!(wrong.is_empty(), "nobody judges what flows through these: {wrong:#?}");
}

/// `iq` of an `ldo` is gone together with its enable. A chip that takes nothing while it is off makes every promise for months in a
/// drawer look good, and none takes nothing: what always flows is an element of its own, in the package.
#[test]
fn what_is_switched_off_takes_something() {
    let project = Project { registry: registry(), ..Project::detached() };
    let mut wrong = Vec::new();
    for package in chosen(&project.registry) {
        let info = describe(&project, &package).unwrap_or_else(|d| panic!("{package}: {:#?}", d.0));
        for part in &info.parts {
            let number = |e: &Element, name: &str| e.params.get(name).copied().unwrap_or(0.0);
            for e in part
                .elements
                .iter()
                .flatten()
                .filter(|e| e.kind == ElementKind::Ldo && number(e, "iq") > 0.0 && number(e, "en_volts") > 0.0)
            {
                let (supply, ground) = (&e.nodes[0], &e.nodes[2]);
                let flows = |l: &&Element| l.kind == ElementKind::Load && l.nodes[..] == [supply.clone(), ground.clone()];
                if part.elements.iter().flatten().filter(flows).all(|l| number(l, "amps") == 0.0) {
                    wrong.push(format!("{package}: {}", part.def.name));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "take nothing while they are off: {wrong:?}");
}

#[test]
fn pads_run_counter_clockwise() {
    let project = Project { registry: registry(), ..Project::detached() };
    let mut wrong = Vec::new();
    for path in chosen(&project.registry) {
        let info = describe(&project, &path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        for fp in info.parts.iter().flat_map(|p| &p.def.footprints) {
            let excused = NOT_AROUND.iter().any(|(package, name, _)| *package == path && *name == fp.name);
            if turning(fp).is_some_and(|area| area < 0.0) && !excused {
                wrong.push(format!("{path}: the pads of {} run clockwise: seen from below?", fp.name));
            }
        }
        for def in info.parts.iter().map(|p| &p.def) {
            wrong.extend(marks(def).into_iter().map(|w| format!("{path}: {w}")));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Pins with a highest voltage above their supply, and no fixed lowest one in the document: package, part, pins (none for all of
/// them), and where it does not say so.
const NO_FLOOR: &[(&str, &str, &[&str], &str)] = &[
    ("analog/timer", "Ne555", &[], "TI SLFS022K, page 4: the lowest input voltage is left blank"),
    ("analog/comparator", "Lmv331", &["OUT1"], "TI SLCS136V, page 4: no output voltage in the table"),
    ("encoder/magnetic", "As5047p", &[], "datasheet v2-00, page 5: the lowest voltage is left blank"),
    ("encoder/magnetic", "Mt6701", &[], "page 6 has VDD alone"),
    ("encoder/magnetic", "Mt6701Board", &[], "the same chip, and its page 6 has VDD alone"),
    ("encoder/magnetic", "Mt6701qt", &[], "page 6 has VDD alone"),
    ("encoder/magnetic", "Mt6701Board", &[], "the same chip, and its page 6 has VDD alone"),
    ("encoder/magnetic", "Mt6816", &["CSN"], "page 6 does not name the pin"),
    ("gate-driver/drv8301", "Drv8301", &["SDO"], "TI SLOS719F, page 6: a highest voltage alone"),
    ("imu/six-axis", "Lsm6ds3trc", &[], "page 29 prints 0.3 to Vdd_IO + 0.3, without a sign"),
    ("mcu/esp32c3", "Esp32c3Mini1", &[], "ESP32-C3-MINI-1 V2.3, table 6-1, page 21: VDD33 alone; -0.3 V stands under working conditions"),
    ("monitor/cc6920", "Cc6920x5", &["VZCR"], "page 3 has VOUT alone"),
    ("sensor/tmp112", "Tmp112", &["ALERT"], "TI SBOS473L, table 5.1, page 5: the lowest voltage is left blank"),
    ("sensor/tmp112", "Tmp102", &["ALERT"], "TI SBOS397I, page 4: the lowest voltage is left blank"),
    ("gate-driver/half-bridge", "Ir2104s", &["HO"], "the lowest is VS - 0.3 V, and no word counts from a pin that moves"),
    ("gate-driver/half-bridge", "Fd6288q", &["HO1", "HO2", "HO3"], "the lowest is VS - 0.3 V, as above"),
    ("gate-driver/half-bridge", "Eg2134", &["HO1", "HO2", "HO3"], "the lowest is VS - 0.3 V, as above"),
    ("gate-driver/half-bridge", "Ucc27211a", &["HO"], "the lowest is counted from HS, as above"),
    ("motor-driver/h-bridge", "Drv8876", &["VCP", "CPH"], "the lowest is VM - 0.3 V, and no word counts down from a supply"),
    ("motor-driver/drv8874", "Drv8874", &["VCP", "CPH"], "page 4: as above"),
    ("imu/icm45686", "Icm45686", &["INT1/INT", "RESV/AUX1_SDO"], "page 26 does not name the pins"),
];

/// A pin that bears so much more than its supply has a lowest voltage in the same table, and `check` needs it.
#[test]
fn what_is_counted_from_the_supply_has_a_floor() {
    let project = Project { registry: registry(), ..Project::detached() };
    let (mut seen, mut open) = (0, Vec::new());
    for path in chosen(&project.registry) {
        let info = describe(&project, &path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        for def in info.parts.iter().map(|p| &p.def) {
            let counted: Vec<_> = def.pins.iter().filter(|p| p.absolute_over_supply.is_some()).collect();
            seen += counted.len();
            let row = NO_FLOOR.iter().find(|(p, part, ..)| *p == path && *part == def.name);
            let known = |pin: &str| row.is_some_and(|(_, _, pins, _)| pins.is_empty() || pins.contains(&pin));
            let bare: Vec<&str> = counted.iter().filter(|p| p.absolute.is_none()).map(|p| p.name.as_str()).filter(|p| !known(p)).collect();
            if !bare.is_empty() {
                open.push(format!("{path}: {}: {}", def.name, bare.join(" ")));
            }
        }
    }
    println!("{seen} pins");
    assert!(open.is_empty(), "{} parts:\n{}", open.len(), open.join("\n"));
}

/// A converter that needs a diode outside has to ask for it, or `check` passes a board without one.
#[test]
fn every_converter_with_a_diode_outside_asks_for_it() {
    let project = Project { registry: registry(), ..Project::detached() };
    let (mut seen, mut silent) = (0, Vec::new());
    for path in chosen(&project.registry) {
        let text = project.registry.get(&path).and_then(|p| p.text("package.nhl")).unwrap_or_default();
        if !text.lines().any(|l| l.starts_with("brief") && l.contains("diode outside")) {
            continue;
        }
        let info = describe(&project, &path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        for def in info.parts.iter().map(|p| &p.def).filter(|d| d.class == nihilo_ir::PartClass::Regulator) {
            seen += 1;
            if !def.needs.iter().any(|n| matches!(n, nihilo_ir::Need::Diode { .. })) {
                silent.push(format!("{path}: {}", def.name));
            }
        }
    }
    println!("{seen} converters");
    assert!(silent.is_empty(), "{silent:?}");
}

/// A capacitor with a side that is plus bursts the other way round, and only `need polarity` lets `check` say so.
#[test]
fn every_capacitor_with_a_plus_says_so() {
    let project = Project { registry: registry(), ..Project::detached() };
    let (mut seen, mut silent) = (0, Vec::new());
    for path in chosen(&project.registry) {
        let info = describe(&project, &path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        for def in info.parts.iter().map(|p| &p.def).filter(|d| d.class == nihilo_ir::PartClass::Capacitor) {
            if def.pins.iter().any(|p| p.name == "PLUS") {
                seen += 1;
                if !def.needs.iter().any(|n| matches!(n, nihilo_ir::Need::Polarity { .. })) {
                    silent.push(format!("{path}: {}", def.name));
                }
            }
        }
    }
    println!("{seen} capacitors with a plus");
    assert!(silent.is_empty(), "{silent:?}");
}

/// Every land pattern alone in the middle of a board that is large enough, through the rules of the
/// factory: pads, holes, the web of the solder mask, the dot at pin 1. What no device could be made
/// with is found here and not by the first who orders it.
#[test]
fn every_land_pattern_can_be_made() {
    let mut project = Project { registry: registry(), ..Project::detached() };
    let seed = "use passive\ndevice Alone {\nnet A 3.3V\nnet B ground\nr: Res(10k)\nA -- r -- B\nboard { size 50mm x 50mm }\n}";
    project.overlay.insert("hw/main.nhl".into(), seed.into());
    let c = compile(&project);
    let seed = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
    let packages = chosen(&project.registry);
    let mut patterns = 0;
    let wrong = on_all_cores(&packages, |path| {
        let info = describe(&project, path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        let defs = info.parts.iter().map(|p| &p.def).filter(|d| d.on_board());
        let all = defs.flat_map(|def| (0..def.footprints.len()).map(move |i| (def, i)));
        all.flat_map(|(def, i)| unmakable(&seed, def, i).into_iter().map(move |w| format!("{path}: {}: {w}", def.name))).collect()
    });
    for path in &packages {
        let info = describe(&project, path).unwrap();
        patterns += info.parts.iter().filter(|p| p.def.on_board()).map(|p| p.def.footprints.len()).sum::<usize>();
    }
    println!("{patterns} land patterns");
    assert!(wrong.is_empty(), "{} complaints\n{}", wrong.len(), wrong.join("\n"));
    // The test itself: a dot that lies on its pad is found.
    let mut def = describe(&project, "power/ap2112k").unwrap().parts[0].def.clone();
    let pad = def.footprints[0].pads[0].clone();
    assert_eq!(unmakable(&seed, &def, 0), [""; 0]);
    def.footprints[0].pin1_mark = Some((pad.x, pad.y));
    assert!(unmakable(&seed, &def, 0).iter().any(|w| w.starts_with("F019")));
}

/// A diode with next to no voltage stands for a way that current takes only once. What `tc_v` says, 2 mV less for each kelvin unless
/// it is written, is more than all of it: warm by 35 K such a diode conducts both ways.
#[test]
fn a_way_that_goes_only_once_stays_one_when_it_is_warm() {
    let project = Project { registry: registry(), ..Project::detached() };
    // At 1 mA.
    let volts = |e: &Element| e.params["n"] * 25.69e-3 * (1.0 + 1e-3 / e.params["is"]).ln();
    let (mut seen, mut wrong) = (0, BTreeSet::new());
    for path in chosen(&project.registry) {
        let info = describe(&project, &path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        for part in &info.parts {
            for e in part.elements.iter().flatten().filter(|e| e.kind == ElementKind::Diode && e.params["n"] < 0.5 && volts(e) < 0.1) {
                seen += 1;
                if e.params["tc_v"] != 0.0 {
                    wrong.insert(format!("{path}: write `tc_v 0` for {} of {}", e.name, part.def.name));
                }
            }
        }
    }
    println!("{seen} diodes with next to no voltage");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// What the rules of the factory say about a part that stands alone, every pin on a net of its own.
fn unmakable(seed: &Design, def: &PartDef, footprint: usize) -> Vec<String> {
    let mut d = seed.clone();
    let reach = def.footprints[footprint].pads.iter().map(|p| p.x.abs().max(p.y.abs()) + p.w.max(p.h)).fold(0.0, f64::max);
    let size = 2.0 * reach + 60.0;
    (d.board.width_mm, d.board.height_mm) = (size, size);
    // A device may ask for more room; less the factory does not make.
    d.board.rules = DesignRules::LIMIT;
    let net = d.nets[0].clone();
    d.nets = (0..def.pins.len().max(1))
        .map(|pin| Net { name: format!("N{pin}"), kind: NetKind::Signal, volts: None, pins: vec![PinRef { part: 0, pin }], ..net.clone() })
        .collect();
    d.ground = 0;
    d.parts.truncate(1);
    let part = &mut d.parts[0];
    (part.def, part.footprint, part.value) = (0, footprint, None);
    part.pins = (0..def.pins.len()).map(Some).collect();
    part.elements.clear();
    d.defs = vec![def.clone()];
    let at = Placement { part: 0, x_mm: size / 2.0, y_mm: size / 2.0, rot_deg: 0.0, face: Face::Top };
    let l = Layout { placements: vec![at], ..Layout::default() };
    // No wire is laid, so nothing is asked about connections.
    let of_surface = |d: &Diag| ["F010", "F011", "F012", "F013", "F014", "F018", "F019"].contains(&d.code.as_str());
    nihilo_fab::drc(&d, &l).0.iter().filter(|d| of_surface(d)).map(shown).collect()
}

/// The page for those who add a part shows a real one, and stays right when that one changes.
#[test]
fn the_page_shows_a_package_as_it_is() {
    let page = include_str!("../../../docs/PARTS.md");
    let shown = page.split("```\n").nth(1).unwrap();
    assert_eq!(shown, std::fs::read_to_string(root().join("display/oled-096/package.nhl")).unwrap());
}

/// Part numbers that belong to one maker. A copy sold under the number of the original has
/// limits of its own, and whoever orders it gets something else than the datasheet describes.
const ORIGINALS: &[(&str, &str)] = &[
    ("TPS", "Texas Instruments"),
    ("TLV", "Texas Instruments"),
    ("TXB", "Texas Instruments"),
    ("TXS", "Texas Instruments"),
    ("SN74", "Texas Instruments"),
    ("SN65", "Texas Instruments"),
    ("DRV8", "Texas Instruments"),
    ("INA2", "Texas Instruments"),
    ("BQ", "Texas Instruments"),
    ("STM32", "STMicroelectronics"),
    ("USBLC6", "STMicroelectronics"),
    ("LIS", "STMicroelectronics"),
    ("LSM", "STMicroelectronics"),
    ("ICM-", "TDK InvenSense"),
    ("FT232", "FTDI"),
    ("CP210", "Silicon Labs"),
    ("W25Q", "Winbond"),
    ("ESP32", "Espressif"),
    ("CH32", "WCH"),
    ("CH340", "WCH"),
    ("CH343", "WCH"),
    ("BMI", "Bosch"),
    ("BME", "Bosch"),
    ("SHT4", "Sensirion"),
    ("AS5", "ams"),
    ("MT6", "MagnTek"),
];

fn is_date(text: &str) -> bool {
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    matches!(text.split('-').collect::<Vec<_>>()[..], [y, m, d] if [y, m, d].map(str::len) == [4, 2, 2] && [y, m, d].iter().all(|x| digits(x)))
}

/// What is missing for somebody who wants to order it or to look something up.
fn complaints(s: &Sourcing) -> Vec<String> {
    let mut out = Vec::new();
    if s.maker.is_empty() || s.mpn.is_empty() {
        out.push("no maker or no part number".to_string());
    }
    if s.price_usd.is_empty() {
        out.push("no price".to_string());
    }
    match &s.as_of {
        Some(date) if is_date(date) => {}
        Some(date) => out.push(format!("`{date}` is no date such as 2026-12-24")),
        None => out.push("a price without the day on which it was read (`as-of`, `as_of`)".to_string()),
    }
    if !s.datasheet.as_deref().is_some_and(|d| d.starts_with("http")) {
        out.push("no datasheet: which document do its numbers come from?".to_string());
    }
    if let Some((_, owner)) = ORIGINALS.iter().find(|(start, _)| s.mpn.starts_with(start))
        && !s.maker.to_lowercase().contains(&owner.to_lowercase())
    {
        out.push(format!("{} is a number of {owner}, but {} makes it: take the original, or a number of its own", s.mpn, s.maker));
    }
    // Made up numbers were `C99000` and more digits; C99009 is a crystal of Epson.
    if s.lcsc.as_deref().is_some_and(|n| n.starts_with("C99000") || !n.starts_with('C') || !n[1..].bytes().all(|b| b.is_ascii_digit())) {
        out.push(format!("nobody can order {}", s.lcsc.as_deref().unwrap_or_default()));
    }
    out
}

/// The part number says which ceramic it is, and EIA-198 how warm that may become.
#[test]
fn a_capacitor_bears_what_its_ceramic_does() {
    let registry = registry();
    let rows = String::from_utf8(registry.get("passive").unwrap().files["capacitors.csv"].to_vec()).unwrap();
    let mut lines = rows.lines().map(|l| l.split(',').collect::<Vec<_>>());
    let head = lines.next().unwrap();
    let column = |name: &str| head.iter().position(|h| *h == name).unwrap();
    let (mpn, ambient) = (column("mpn"), column("ambient"));
    for row in lines {
        let letters = row[mpn];
        let highest = match (letters.get(..2), letters.get(4..5)) {
            (Some("CL"), Some("A")) => 85,
            (Some("CL"), Some("B" | "C")) | (Some("06"), Some("B")) => 125,
            (Some("CC"), _) if letters.contains("X7R") || letters.contains("NPO") => 125,
            _ => panic!("which ceramic is {letters}? Teach this test the numbers of its maker"),
        };
        assert_eq!(row[ambient], format!("-55C..{highest}C"), "{letters}");
    }
}

/// The board is warmer than the air around the device, so what is chosen for a device bears more than that air.
#[test]
fn a_capacitor_is_chosen_for_the_heat_around_it() {
    let chosen = |limits: &str| {
        let mut project = Project { registry: registry(), ..Project::detached() };
        let source = format!(
            "use passive\nuse power/ap2112k\ndevice Warm {{\nnet VIN 5V\nnet V3 3.3V\nnet GND ground\nldo: Ap2112k33\nldo.VIN -- VIN\nldo.EN -- VIN\nldo.GND -- GND\nldo.VOUT -- V3\nboard {{ size 50mm x 50mm }}\n{limits}\n}}"
        );
        project.overlay.insert("hw/main.nhl".into(), source);
        let c = compile(&project);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        let added: Vec<f64> =
            (0..d.parts.len()).filter(|&p| d.def(p).name == "Cap").map(|p| d.def(p).ratings.ambient_c.unwrap().max).collect();
        assert!(!added.is_empty());
        let warned = nihilo_check::check(&d).0.iter().any(|x| x.code == "C042");
        (added.iter().copied().fold(f64::INFINITY, f64::min), warned)
    };
    // Without a word the device is at 40 C at most, and what is cheapest will do.
    assert_eq!(chosen(""), (85.0, false));
    assert_eq!(chosen("limits { ambient 0C..60C }"), (85.0, false));
    assert_eq!(chosen("limits { ambient 0C..70C }"), (125.0, false));
    // Nothing here bears 135 C.
    assert_eq!(chosen("limits { ambient 0C..110C }"), (125.0, true));
}

/// What programs write into files that we may not pass on.
const MARKS: &[&str] = &[
    "(kicad_",
    "(footprint \"",
    "(symbol \"",
    "generator \"pcbnew\"",
    "easyeda",
    "lceda",
    "snapeda",
    "snapmagic",
    "ultralibrarian",
    "ultra librarian",
];

#[test]
fn numbers_have_a_source() {
    let project = Project { registry: registry(), ..Project::detached() };
    let mut wrong = Vec::new();
    for path in chosen(&project.registry) {
        let info = describe(&project, &path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        let files = &project.registry.get(&path).unwrap().files;
        // A table of a datasheet has no price. Whoever wants the cost of such a part is told that nobody knows it (C041); once it has
        // the number of a distributor, somebody has seen the price beside it.
        let written = String::from_utf8_lossy(&files["package.nhl"]).contains("Written by tools/parts");
        let complaints = |s: &Sourcing| {
            let unsold = written && s.lcsc.is_none() && s.price_usd.is_empty() && s.as_of.is_none();
            complaints(s).into_iter().filter(|c| !(unsold && c.contains("price"))).collect::<Vec<_>>()
        };
        for p in info.parts.iter().filter(|p| !p.def.is_virtual() && p.def.class != nihilo_ir::PartClass::TestPoint) {
            if p.rows.is_empty() {
                wrong.extend(complaints(&p.source).into_iter().map(|c| format!("{path}: {}: {c}", p.def.name)));
            }
            for (line, s) in &p.rows {
                wrong.extend(complaints(s).into_iter().map(|c| format!("{path}: {}, line {line} of its catalog: {c}", p.def.name)));
            }
        }
        for (name, bytes) in files {
            let text = String::from_utf8_lossy(bytes).to_lowercase();
            if let Some(mark) = MARKS.iter().find(|m| text.contains(**m)) {
                wrong.push(format!("{path}/{name}: `{mark}` looks like a file of a library that we may not pass on"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} complaints\n{}", wrong.len(), wrong.join("\n"));
}

/// A price in a package would be another hash in the lock file of whoever uses it, each time somebody looks it up. And a row that
/// belongs to no part has a mistake in its number.
#[test]
fn prices_lie_beside_the_packages() {
    let project = Project { registry: registry(), ..Project::detached() };
    let (mut orders, mut wrong) = (BTreeSet::new(), Vec::new());
    for (path, info) in nihilo_lang::describe_all(&project) {
        let info = info.unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        for p in &info.parts {
            let beside = p.def.accessories.iter().map(|a| &a.source).chain(p.def.mates.iter().map(|m| &m.source));
            for s in std::iter::once(&p.source).chain(p.rows.iter().map(|(_, s)| s)).chain(beside) {
                orders.extend(s.lcsc.clone());
                orders.insert(format!("{} {}", s.maker, s.mpn));
            }
        }
        for (name, bytes) in &project.registry.get(path).unwrap().files {
            let text = String::from_utf8_lossy(bytes);
            let says = |l: &str| l.split(['{', ';']).any(|s| ["price ", "as-of \""].iter().any(|w| s.trim_start().starts_with(w)));
            let named = name.ends_with(".nhl") && text.lines().any(|l| says(l.split("//").next().unwrap()));
            let column = name.ends_with(".csv") && text.lines().next().is_some_and(|l| l.split(',').any(|c| ["usd", "as_of"].contains(&c)));
            if named || column {
                wrong.push(format!("{path}/{name} has a price or its day: both belong into registry/prices.csv"));
            }
        }
    }
    let lost = project.registry.prices.orders().filter(|o| !orders.contains(o));
    wrong.extend(lost.map(|o| format!("registry/prices.csv has a price for {o}, and no part has that order number")));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Packages that have an order number in common, and why. Those of one kind are locked by devices under both names: whoever
/// takes the line out of one breaks the locks of all who use the rest of it. Their numbers were held against each other.
const ORDERED_TWICE: &[(&[&str], &str)] = &[
    (&["capacitor/x7r-100v", "passive"], "locked under both names; 44 and 52 mohm at two frequencies"),
    (&["connector/df40", "connector/raspberry-cm5"], "the module stands on two of these sockets"),
    (
        &["connector/plug-3mm81", "connector/screw-terminal"],
        "one plug fits the lying header of the first and the standing one of the second",
    ),
    (&["crystal/smd3225", "crystal/yxc-3225"], "locked under both names; 0.7 and 0.8 mm high"),
    (&["diode/b5819w", "diode/schottky"], "locked under both names; one loses what its curve has, the other the most of its table"),
    (&["diode/smbj", "diode/tvs"], "locked under both names; one breaks down at the most of its table, the other in the middle"),
    (&["mcu/esp32c3", "radio/esp-at"], "one module with a program of its own, or with that of its maker which takes commands"),
    (&["passive/shunt", "resistor/shunt"], "locked under both names; the same numbers"),
];

/// Who asks for an order number gets one answer, and two packages of one part can differ in what they say about it.
#[test]
fn every_order_belongs_to_one_package() {
    let project = Project { registry: registry(), ..Project::detached() };
    // Every package, also where only some are chosen: the other one may be any.
    let all: Vec<String> = project.registry.paths().map(String::from).collect();
    let mut orders: BTreeMap<String, BTreeSet<&str>> = BTreeMap::new();
    for path in &all {
        let info = describe(&project, path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        for p in info.parts.iter().filter(|p| !p.def.is_virtual()) {
            let own = p.rows.is_empty().then_some(&p.source);
            for s in own.into_iter().chain(p.rows.iter().map(|(_, s)| s)) {
                let number = (!s.mpn.is_empty()).then(|| format!("{} {}", s.maker, s.mpn));
                for order in number.into_iter().chain(s.lcsc.clone()) {
                    orders.entry(order).or_default().insert(path);
                }
            }
        }
    }
    let shared: Vec<(&String, Vec<&str>)> =
        orders.iter().filter(|(_, p)| p.len() > 1).map(|(order, p)| (order, p.iter().copied().collect())).collect();
    let mut wrong = Vec::new();
    for (order, paths) in shared.iter().filter(|(_, paths)| !ORDERED_TWICE.iter().any(|(of, _)| of == paths)) {
        wrong.push(format!("{order} is in {}", paths.join(" and ")));
    }
    for (of, _) in ORDERED_TWICE.iter().filter(|(of, _)| !shared.iter().any(|(_, paths)| of == paths)) {
        wrong.push(format!("{} have no order in common any more: take them out of the list", of.join(" and ")));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn what_the_two_readers_can_differ_in() {
    let project = Project { registry: registry(), ..Project::detached() };
    let info = describe(&project, "power/ap2112k").unwrap();
    let good = "pad,name,kind\n1,VIN,power-in\n2,GND,ground\n3,EN,input\n4,NC,no-connect\n5,VOUT,power-out\n";
    assert_eq!(compare_pins(&info, good), [""; 0]);
    for (from, to, told) in [
        ("1,VIN", "1,VOUT", "pad 1 is VOUT, but the package says VIN"),
        ("3,EN,input", "3,EN,output", "pad 3 (EN) is output, but the package says input"),
        ("4,NC,no-connect\n", "", "pins.csv does not have pad 4 of Ap2112k33"),
        ("5,VOUT,power-out", "5,VOUT,power-out\n6,EP,ground", "pad 6 is EP, but Ap2112k33 has no such pad"),
        ("pad,name,kind", "pin,name", "pins.csv begins with `pin,name`"),
    ] {
        let found = compare_pins(&info, &good.replace(from, to));
        assert!(found.len() == 1 && found[0].contains(told), "{found:?}");
    }
}

#[test]
fn what_nobody_can_order_is_refused() {
    let good = Sourcing {
        maker: "Texas Instruments".into(),
        mpn: "TPS54560BDDAR".into(),
        lcsc: Some("C1850284".into()),
        price_usd: vec![(1, 1.0)],
        datasheet: Some("https://example.com/x.pdf".into()),
        as_of: Some("2026-12-24".into()),
        ..Default::default()
    };
    assert_eq!(complaints(&good), [""; 0]);
    let bad = [
        Sourcing { maker: "Other".into(), ..good.clone() },
        Sourcing { mpn: String::new(), ..good.clone() },
        Sourcing { lcsc: Some("C9900012345".into()), ..good.clone() },
        Sourcing { price_usd: vec![], ..good.clone() },
        Sourcing { as_of: Some("yesterday".into()), ..good.clone() },
        Sourcing { as_of: None, ..good.clone() },
        Sourcing { datasheet: None, ..good.clone() },
    ];
    for s in bad {
        assert_eq!(complaints(&s).len(), 1, "{s:?}");
    }
}
