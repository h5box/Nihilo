//! Results of earlier runs. Whatever is simulated or laid out here can be repeated to
//! the last digit, so nobody has to wait for the same thing twice.

use nihilo_ir::{BoardSpec, Design, Diag, PartId, SearchSpace, SimReport, Sourcing};
use nihilo_lang::{Project, touch};
use nihilo_native::cc::{hash, sealed, unsealed};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

/// All results together take no more room than this, in megabytes, unless [`SIZE`] says so. The runs of a
/// large device come to most of it with their waves.
const MOST_MB: u64 = 1024;
/// The variable of the environment that says how many megabytes instead.
pub const SIZE: &str = "NIHILO_CACHE_MB";
/// Clocks of files go in steps, and may lie behind that of the program by one.
const STEP: Duration = Duration::from_secs(1);
/// For smaller ones room is made when the next command begins: of these there are thousands, and
/// each would have to look at all others.
const LARGE_BYTES: usize = 1 << 20;

pub mod order;

mod made_by {
    include!(concat!(env!("OUT_DIR"), "/made_by.rs"));
}
use made_by::LAB;

/// Results of one kind, each under a name from [`name`].
pub struct Kept {
    /// Named after the part of the text of this program that the results come from, or after the whole program, because
    /// another version may come to others. `None` when nothing can be kept.
    dir: Option<PathBuf>,
    /// Of the results of all kinds.
    root: PathBuf,
}

/// When the command began that runs now.
static BEGAN: Mutex<Option<SystemTime>> = Mutex::new(None);

/// A command begins: what it uses or makes from now on stays, even if that is more than there is room for.
/// Otherwise a command would throw out what it needs in the end.
pub fn begins() {
    *BEGAN.lock().unwrap_or_else(PoisonError::into_inner) = Some(SystemTime::now());
}

/// How many bytes all results may take, or what is wrong with [`SIZE`].
pub fn room() -> Result<u64, Diag> {
    let Some(text) = std::env::var_os(SIZE) else { return Ok(MOST_MB << 20) };
    let megabytes = text.to_str().and_then(|t| t.trim().parse::<u64>().ok()).and_then(|mb| mb.checked_mul(1 << 20));
    megabytes.ok_or_else(|| {
        let text = format!("{SIZE} is `{}`, which is no number of megabytes", text.to_string_lossy());
        Diag::error("T015", text).help(format!("a whole number such as `{SIZE}=4096`, or leave it out for {MOST_MB}"))
    })
}

/// Where the results of a row of jobs go, and what all of them follow from.
pub struct Keep<'a> {
    pub store: &'a Kept,
    under: String,
    known: AtomicUsize,
    of: AtomicUsize,
}

impl Keep<'_> {
    /// `under` names everything that the jobs have in common.
    pub fn new(store: &Kept, under: String) -> Keep<'_> {
        Keep { store, under, known: AtomicUsize::new(0), of: AtomicUsize::new(0) }
    }

    pub(crate) fn name(&self, job: &str) -> String {
        name(&[&self.under, job])
    }

    pub(crate) fn count(&self, known: usize, of: usize) {
        self.known.fetch_add(known, Ordering::Relaxed);
        self.of.fetch_add(of, Ordering::Relaxed);
    }

    /// How many results were there already, and how many were asked for.
    pub fn taken(&self) -> (usize, usize) {
        (self.known.load(Ordering::Relaxed), self.of.load(Ordering::Relaxed))
    }
}

/// Where all of it lies, and how many bytes: results, firmware and simulators.
pub fn holds(build: &Path) -> (PathBuf, u64) {
    fn bytes(dir: &Path) -> u64 {
        let all = fs::read_dir(dir).into_iter().flatten().flatten();
        all.map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => bytes(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
    }
    let root = root(build);
    let sum = bytes(&root);
    (root, sum)
}

fn root(build: &Path) -> PathBuf {
    std::env::var_os("NIHILO_CACHE").map_or_else(|| build.join("cache"), PathBuf::from)
}

impl Kept {
    pub fn new(p: &Project, kind: &str) -> Kept {
        Kept::within(&p.build_dir(), kind)
    }

    /// Results that hold for every program in which `text`, a sum over the source that they come from, is the same. `at` is as in
    /// [`Kept::within`].
    pub fn made_by(at: impl AsRef<Path>, kind: &str, text: &str) -> Kept {
        let root = root(at.as_ref());
        let kept = Kept { dir: Some(root.join(kind).join(name(&[text]))), root };
        kept.make_room();
        kept
    }

    /// Beside what else is built, unless `NIHILO_CACHE` names another place. These are results of this crate: a program that differs
    /// elsewhere comes to the same. What it reads of the registry has to be in their names.
    pub fn within(build: &Path, kind: &str) -> Kept {
        Kept::made_by(build, kind, LAB)
    }

    /// Results in which any part of the program may have had a hand.
    pub fn of_this_program(p: &Project, kind: &str) -> Kept {
        let root = root(&p.build_dir());
        let Some(program) = program(&root) else { return Kept::nowhere() };
        // What other versions left behind goes when there is no more room: whoever goes back to one finds it.
        let kept = Kept { dir: Some(root.join(kind).join(program)), root };
        kept.make_room();
        kept
    }

    /// In this directory, whichever program it was.
    pub fn at(dir: &Path) -> Kept {
        Kept { dir: Some(dir.to_path_buf()), root: dir.to_path_buf() }
    }

    /// Keeps nothing.
    pub fn nowhere() -> Kept {
        Kept { dir: None, root: PathBuf::new() }
    }

    fn make_room(&self) {
        // Whoever began the command has heard of a wrong size.
        let most = room().unwrap_or(MOST_MB << 20);
        let began = BEGAN.lock().unwrap_or_else(PoisonError::into_inner);
        // Outside of a command nothing is in use.
        make_room(&self.root, most, began.map_or(SystemTime::now() + STEP, |began| began - STEP));
    }

    pub fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        self.read(name, |bytes| serde_json::from_slice(bytes).ok())
    }

    /// The other half of [`Kept::put_run`].
    pub fn get_run(&self, name: &str) -> Option<SimReport> {
        self.read(name, |bytes| {
            let (text, points) = bytes.split_at_checked(bytes.iter().position(|b| *b == b'\n')?)?;
            let mut r: SimReport = serde_json::from_slice(text).ok()?;
            let mut points = points[1..].as_chunks::<16>().0.iter().map(|p| (number(&p[..8]), number(&p[8..])));
            for w in r.nodes.iter_mut().flat_map(|n| &mut n.waves) {
                let count = w.points.first()?.0 as usize;
                w.points = points.by_ref().take(count).collect();
                if w.points.len() < count {
                    return None;
                }
            }
            Some(r)
        })
    }

    fn read<T>(&self, name: &str, from: impl FnOnce(&[u8]) -> Option<T>) -> Option<T> {
        let path = self.dir.as_ref()?.join(name);
        let found = from(unsealed(&fs::read(&path).ok()?)?)?;
        // What is of use stays longest.
        let _ = touch(&path);
        Some(found)
    }

    /// A result that cannot be kept is found again, so nobody hears of it.
    pub fn put<T: Serialize>(&self, name: &str, result: &T) {
        if self.dir.is_some()
            && let Ok(text) = serde_json::to_vec(result)
        {
            self.write(name, text);
        }
    }

    /// A run with its waves. As the numbers lie in memory they take less than half the room of
    /// their digits, and no time to read. In the text stands only how many there are.
    pub fn put_run(&self, name: &str, r: &SimReport) {
        if self.dir.is_none() {
            return;
        }
        let (mut r, mut points) = (r.clone(), Vec::new());
        for w in r.nodes.iter_mut().flat_map(|n| &mut n.waves) {
            points.extend(w.points.iter().flat_map(|(t, v)| [t.to_le_bytes(), v.to_le_bytes()]).flatten());
            w.points = vec![(w.points.len() as f64, 0.0)];
        }
        if let Ok(text) = serde_json::to_vec(&r) {
            self.write(name, [text, b"\n".to_vec(), points].concat());
        }
    }

    fn write(&self, name: &str, bytes: Vec<u8>) {
        let Some(dir) = self.dir.as_ref().filter(|dir| fs::create_dir_all(dir).is_ok()) else { return };
        // Whole files only, whoever else is writing.
        let beside = dir.join(format!("{name}.{}", std::process::id()));
        let large = bytes.len() >= LARGE_BYTES;
        if fs::write(&beside, sealed(bytes)).and_then(|()| fs::rename(&beside, dir.join(name))).is_err() {
            let _ = fs::remove_file(&beside);
        }
        if large {
            self.make_room();
        }
    }
}

fn number(bytes: &[u8]) -> f64 {
    f64::from_le_bytes(bytes.try_into().expect("eight bytes"))
}

/// Throws away what has not been used for longest, of whatever kind, until the rest fits. What is
/// too large alone takes nothing else with it, and what was used after `since` stays.
fn make_room(root: &Path, most: u64, since: SystemTime) {
    let inside = |dir: &Path| fs::read_dir(dir).into_iter().flatten().flatten();
    // Beside the results lie the firmware and the simulators that were compiled; those are not named after a program.
    let programs = inside(root).flat_map(|kind| inside(&kind.path())).filter(|e| is_hash(&e.file_name()));
    let files = programs.flat_map(|program| inside(&program.path()));
    let mut all: Vec<(SystemTime, u64, PathBuf)> = files
        .filter_map(|e| e.metadata().ok().filter(|m| m.is_file()).and_then(|m| Some((m.modified().ok()?, m.len(), e.path()))))
        .collect();
    all.sort_by(|a, b| b.cmp(a));
    let mut sum = 0;
    for (when, bytes, path) in all {
        if when < since && sum + bytes > most {
            let _ = fs::remove_file(path);
        } else {
            sum += bytes;
        }
    }
}

fn is_hash(name: &std::ffi::OsStr) -> bool {
    name.to_str().is_some_and(|n| n.len() == 64 && n.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Names a result by everything it follows from.
pub fn name(from: &[&str]) -> String {
    hash(from.iter().map(|x| x.as_bytes()))
}

/// All that an attack reads of a design: nothing of the board, the case and the wishes where
/// parts stand.
pub fn circuit(d: &Design) -> Design {
    let (board, enclosure, search, notes) = (BoardSpec::default(), None, SearchSpace::default(), Vec::new());
    let mut d = Design { board, enclosure, search, notes, ..unpriced(d) };
    d.parts.iter_mut().for_each(|p| p.hints.clear());
    d
}

/// A design without what its parts cost, who makes and sells them, and the numbers and words of its packages: nobody who plays or measures a
/// board gets to see that. Its own version stays, for a firmware may say it, see [`beside_firmware`].
pub fn unpriced(d: &Design) -> Design {
    let mut d = Design { brief: String::new(), ..d.clone() };
    d.parts.iter_mut().for_each(|p| p.source = Sourcing::default());
    for def in &mut d.defs {
        (def.version, def.brief) = (String::new(), String::new());
    }
    d
}

/// The parts at whose places in the source these findings point. A place is nothing about the
/// device, so what is kept of a finding is whose place it is; see [`put_back`].
pub fn whose(d: &Design, found: &[Diag]) -> Vec<Option<PartId>> {
    let one = |f: &Diag| {
        let there = |i: &PartId| f.span.is_some() && d.parts[*i].origin == f.span;
        let named = |i: &PartId| f.subject.iter().any(|s| *s == d.parts[*i].path || s.starts_with(&format!("{}.", d.parts[*i].path)));
        let all = || (0..d.parts.len()).filter(there);
        all().find(named).or_else(|| all().next())
    };
    found.iter().map(one).collect()
}

/// Lets findings point to where these parts stand now.
pub fn put_back(d: &Design, found: &mut [Diag], whose: &[Option<PartId>]) {
    for (f, part) in found.iter_mut().zip(whose) {
        f.span = part.and_then(|p| d.parts.get(p)).and_then(|p| p.origin.clone());
    }
}

/// The device without the places in the source: a line more or less changes nothing
/// about it.
pub fn device(d: &Design) -> String {
    without_places(d)
}

/// The same without its version, for names that name what it runs as well: only through the firmware does that reach a circuit.
pub fn beside_firmware(d: &Design) -> String {
    device(&Design { version: String::new(), ..d.clone() })
}

/// The same for anything that the source describes.
pub fn without_places<T: Serialize>(what: &T) -> String {
    let mut value = serde_json::to_value(what).expect("what a source says is plain data");
    forget_places(&mut value);
    value.to_string()
}

fn forget_places(v: &mut Value) {
    // Not by the names of fields: a parameter of a part may be called `span`.
    let is_place = |v: &Value| v.get("file").is_some() && v.get("line").is_some() && v.get("col").is_some();
    match v {
        Value::Object(o) => {
            o.retain(|_, v| !is_place(v));
            o.values_mut().for_each(forget_places);
        }
        Value::Array(a) => a.iter_mut().for_each(forget_places),
        _ => {}
    }
}

/// Hash of the running program. It is large, so the hash is kept as well.
fn program(root: &Path) -> Option<&'static String> {
    static HASH: OnceLock<Option<String>> = OnceLock::new();
    HASH.get_or_init(|| hash_of(&std::env::current_exe().ok()?, root)).as_ref()
}

#[cfg(unix)]
fn state(m: &fs::Metadata) -> String {
    use std::os::unix::fs::MetadataExt;
    format!("{} {} {} {}.{}", m.dev(), m.ino(), m.len(), m.ctime(), m.ctime_nsec())
}

/// Windows does not tell when it changed what it knows about a file, but when the file came and when it was written.
#[cfg(windows)]
fn state(m: &fs::Metadata) -> String {
    use std::os::windows::fs::MetadataExt;
    format!("{} {} {}", m.len(), m.creation_time(), m.last_write_time())
}

/// Hash of a file, which is read only once as long as nobody touches it: whatever is written
/// to a file, the system notes the time.
fn hash_of(file: &Path, root: &Path) -> Option<String> {
    let state = state(&fs::metadata(file).ok()?);
    let note = root.join(format!("{}.program", name(&[&file.to_string_lossy()])));
    if let Some((hash, of)) = fs::read_to_string(&note).unwrap_or_default().split_once(' ')
        && (hash.len(), of) == (64, &state)
    {
        return Some(hash.to_string());
    }
    let found = hash([&fs::read(file).ok()?[..]]);
    let beside = root.join(format!("new-{}-program", std::process::id()));
    if fs::create_dir_all(root)
        .and_then(|()| fs::write(&beside, format!("{found} {state}")))
        .and_then(|()| fs::rename(&beside, &note))
        .is_err()
    {
        let _ = fs::remove_file(&beside);
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn kept_and_found() {
        let dir = std::env::temp_dir().join(format!("nihilo-kept-{}", std::process::id()));
        let k = Kept { dir: Some(dir.clone()), root: dir.clone() };
        let numbers = vec![0.1 + 0.2, 1.0 / 3.0, f64::MIN_POSITIVE, 27.099999999999998];
        assert_eq!(k.get::<Vec<f64>>("a"), None);
        k.put("a", &numbers);
        assert_eq!(k.get("a"), Some(numbers));
        // One digit is another, half a file, and something else than was expected.
        let text = String::from_utf8(fs::read(dir.join("a")).unwrap()).unwrap();
        fs::write(dir.join("a"), text.replacen("0.333", "0.332", 1)).unwrap();
        assert_eq!(k.get::<Vec<f64>>("a"), None);
        fs::write(dir.join("a"), "[0.3000").unwrap();
        assert_eq!(k.get::<Vec<f64>>("a"), None);
        fs::write(dir.join("a"), "{}").unwrap();
        assert_eq!(k.get::<Vec<f64>>("a"), None);
        fs::remove_dir_all(&dir).unwrap();
        // Without a place to keep anything everybody goes on all the same.
        let nowhere = Kept::nowhere();
        nowhere.put("a", &1);
        assert_eq!(nowhere.get::<i32>("a"), None);
    }

    /// What a part costs, who sells it and how its package is numbered is asked by no attack and no broken part.
    #[test]
    fn a_price_is_nothing_about_a_circuit() {
        let p = Project::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lever/tip")).unwrap();
        let d = nihilo_lang::compile(&p).design.unwrap();
        let under = |change: &dyn Fn(&mut Design)| {
            let mut d = d.clone();
            change(&mut d);
            beside_firmware(&circuit(&d))
        };
        let as_it_is = under(&|_| ());
        let board = |d: &Design| device(&unpriced(d));
        let larger = Design { board: BoardSpec { width_mm: d.board.width_mm + 1.0, ..d.board.clone() }, ..d.clone() };
        assert!(board(&larger) != board(&d) && beside_firmware(&circuit(&larger)) == as_it_is);
        let same: [&dyn Fn(&mut Design); 4] = [
            &|d| d.parts[0].source.price_usd = vec![(1, 12.34)],
            &|d| d.parts[0].source.mpn = "ANOTHER".into(),
            &|d| d.defs[0].version = "9.9.9".into(),
            &|d| d.version = "9.9.9".into(),
        ];
        assert!(same.iter().all(|change| under(change) == as_it_is));
        let other: [&dyn Fn(&mut Design); 3] = [
            &|d| d.parts[0].params = [("volts".to_string(), nihilo_ir::Quantity::parse("123V").unwrap())].into(),
            &|d| d.defs[0].ratings.volts = Some(123.0),
            &|d| d.parts[0].path = "another".into(),
        ];
        assert!(other.iter().all(|change| under(change) != as_it_is));
    }

    /// Whoever attacks a device builds its firmware anew from what is left of the design: it has to become the same.
    #[test]
    fn firmware_is_told_the_same_of_a_circuit() {
        for example in ["sentinel", "lever/tip", "door-sign"] {
            let p = Project::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples").join(example)).unwrap();
            let d = nihilo_lang::compile(&p).design.unwrap();
            assert!(!d.version.is_empty() && d.mcus().next().is_some());
            for chip in d.mcus() {
                assert_eq!(circuit(&d).defines(chip), d.defines(chip), "{example}");
                assert_eq!(unpriced(&d).defines(chip), d.defines(chip), "{example}");
            }
        }
    }

    /// Another program at the same place, as large and as old as the one before, has other results.
    #[test]
    fn hash_of_a_file_that_changes() {
        let root = std::env::temp_dir().join(format!("nihilo-hash-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let file = root.join("file");
        let write = |text: &str| {
            fs::write(&file, text).unwrap();
            fs::File::open(&file).unwrap().set_modified(SystemTime::UNIX_EPOCH).unwrap();
        };
        let cache = root.join("cache");
        write("one");
        let one = hash_of(&file, &cache);
        assert_eq!(one, Some(hash([&b"one"[..]])));
        // From the note, unless that is damaged.
        let note = fs::read_dir(&cache).unwrap().next().unwrap().unwrap().path();
        let kept = fs::read_to_string(&note).unwrap().replace(one.as_ref().unwrap(), &"a".repeat(64));
        fs::write(&note, kept).unwrap();
        assert_eq!(hash_of(&file, &cache), Some("a".repeat(64)));
        fs::write(&note, "").unwrap();
        assert_eq!(hash_of(&file, &cache), one);
        std::thread::sleep(Duration::from_millis(20));
        write("two");
        assert_eq!(hash_of(&file, &cache), Some(hash([&b"two"[..]])));
        assert_eq!(fs::read_dir(&cache).unwrap().count(), 1);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_parameter_is_no_place() {
        let place = serde_json::json!({ "file": "hw/main.nhl", "line": 3, "col": 1, "end_line": 3, "end_col": 9 });
        let mut v =
            serde_json::json!({ "origin": place, "params": { "span": { "value": 0.01, "unit": "m" } }, "all": [{ "span": place }] });
        forget_places(&mut v);
        assert_eq!(v, serde_json::json!({ "params": { "span": { "value": 0.01, "unit": "m" } }, "all": [{}] }));
    }

    /// Of all kinds together the oldest go, and never what the command that runs has used.
    #[test]
    fn what_is_of_use_stays_longest() {
        let root = std::env::temp_dir().join(format!("nihilo-room-{}", std::process::id()));
        let program = "0123456789abcdef".repeat(4);
        let kind = |kind: &str| Kept { dir: Some(root.join(kind).join(&program)), root: root.clone() };
        let (runs, plans) = (kind("runs"), kind("plan"));
        let place = |k: &Kept, name: &str| k.dir.as_ref().unwrap().join(name);
        let old = SystemTime::now() - Duration::from_secs(1000);
        for (i, (k, name)) in [(&runs, "a"), (&plans, "b"), (&runs, "c"), (&plans, "d")].into_iter().enumerate() {
            k.put(name, &"x".repeat(33));
            fs::File::open(place(k, name)).unwrap().set_modified(old + Duration::from_secs(i as u64)).unwrap();
        }
        // What is compiled lies beside the results and is not counted.
        let compiled = root.join("cc").join("firmware.o");
        fs::create_dir_all(compiled.parent().unwrap()).unwrap();
        fs::write(&compiled, [0; 1000]).unwrap();
        let there = || [(&runs, "a"), (&plans, "b"), (&runs, "c"), (&plans, "d")].map(|(k, name)| place(k, name).exists());
        assert!(runs.get::<String>("a").is_some());
        let now = SystemTime::now() + Duration::from_secs(1);
        make_room(&root, 250, now);
        assert_eq!(there(), [true, false, false, true]);
        // One that does not fit at all.
        plans.put("e", &"x".repeat(333));
        make_room(&root, 250, now);
        assert_eq!((there(), place(&plans, "e").exists()), ([true, false, false, true], false));
        // `a` was used since then, and there is room for nothing.
        make_room(&root, 0, old + Duration::from_secs(100));
        assert_eq!(there(), [true, false, false, false]);
        assert!(compiled.exists());
        fs::remove_dir_all(&root).unwrap();
    }

    /// Every number comes back as it was, and half of them are none.
    #[test]
    fn a_run_with_waves() {
        let dir = std::env::temp_dir().join(format!("nihilo-waves-{}", std::process::id()));
        let k = Kept { dir: Some(dir.clone()), root: dir.clone() };
        let wave = |net, points: &[(f64, f64)]| nihilo_ir::Wave { net, points: points.to_vec(), pulses: None };
        let odd = [(0.0, -0.0), (1.0 / 3.0, 0.1 + 0.2), (27.099999999999998, f64::MIN_POSITIVE)];
        let waves = vec![wave(3, &odd), wave(5, &[]), wave(7, &odd[1..])];
        let node = nihilo_ir::NodeReport { waves, ..Default::default() };
        let r = SimReport {
            scenario: "a\nb".into(),
            fidelity: nihilo_ir::Fidelity::Exact,
            passed: true,
            seconds: 1.5,
            host_seconds: 0.1,
            checks: Vec::new(),
            nodes: vec![node.clone(), node],
        };
        k.put_run("a", &r);
        let back = k.get_run("a").unwrap();
        assert_eq!(back, r);
        assert!(back.nodes[0].waves[0].points[0].1.is_sign_negative());
        let bytes = fs::read(dir.join("a")).unwrap();
        fs::write(dir.join("a"), sealed(unsealed(&bytes).unwrap()[..bytes.len() - 65 - 16].to_vec())).unwrap();
        assert_eq!(k.get_run("a"), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}
