//! Results of earlier runs. Whatever is simulated or laid out here can be repeated to
//! the last digit, so nobody has to wait for the same thing twice.

use nihilo_ir::{BoardSpec, Design, Diag, PartId, SearchSpace, SimReport};
use nihilo_lang::{Project, touch};
use nihilo_native::cc::{hash, sealed, unsealed};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

/// All results of one kind take no more room than this. The runs of a large device come to most
/// of it with their waves, and those of one command must not throw each other out.
const MOST_BYTES: u64 = 1 << 30;
/// For smaller ones room is made when the next command begins: of these there are thousands, and
/// each would have to look at all others.
const LARGE_BYTES: usize = 1 << 20;

/// Results of one kind, each under a name from [`name`].
pub struct Kept {
    /// Named after this program, because another version may come to other results. `None`
    /// when nothing can be kept.
    dir: Option<PathBuf>,
}

impl Kept {
    pub fn new(p: &Project, kind: &str) -> Kept {
        Kept::within(&p.build_dir(), kind)
    }

    /// Beside what else is built, unless `NIHILO_CACHE` names another place.
    pub fn within(build: &Path, kind: &str) -> Kept {
        let root = std::env::var_os("NIHILO_CACHE").map_or_else(|| build.join("cache"), PathBuf::from);
        let (all, Some(program)) = (root.join(kind), program(&root)) else { return Kept { dir: None } };
        // What other versions left behind is of no use to anybody.
        for old in fs::read_dir(&all).into_iter().flatten().flatten().filter(|e| e.file_name() != **program) {
            let _ = fs::remove_dir_all(old.path()).or_else(|_| fs::remove_file(old.path()));
        }
        let dir = all.join(program);
        make_room(&dir, MOST_BYTES);
        Kept { dir: Some(dir) }
    }

    /// In this directory, whichever program it was.
    pub fn at(dir: &Path) -> Kept {
        Kept { dir: Some(dir.to_path_buf()) }
    }

    /// Keeps nothing.
    pub fn nowhere() -> Kept {
        Kept { dir: None }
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
            make_room(dir, MOST_BYTES);
        }
    }
}

fn number(bytes: &[u8]) -> f64 {
    f64::from_le_bytes(bytes.try_into().expect("eight bytes"))
}

/// Throws away what has not been used for longest, until the rest fits. What is too large alone
/// takes nothing else with it.
fn make_room(dir: &Path, most: u64) {
    let all = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut all: Vec<(SystemTime, u64, PathBuf)> =
        all.filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.metadata().ok()?.len(), e.path()))).collect();
    all.sort_by(|a, b| b.cmp(a));
    let mut sum = 0;
    for (_, bytes, path) in all {
        if sum + bytes > most {
            let _ = fs::remove_file(path);
        } else {
            sum += bytes;
        }
    }
}

/// Names a result by everything it follows from.
pub fn name(from: &[&str]) -> String {
    hash(from.iter().map(|x| x.as_bytes()))
}

/// All that an attack reads of a design: nothing of the board, the case and the wishes where
/// parts stand.
pub fn circuit(d: &Design) -> Design {
    let (board, enclosure, search, notes) = (BoardSpec::default(), None, SearchSpace::default(), Vec::new());
    let mut d = Design { board, enclosure, search, notes, ..d.clone() };
    d.parts.iter_mut().for_each(|p| p.hints.clear());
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
        let k = Kept { dir: Some(dir.clone()) };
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
        let nowhere = Kept { dir: None };
        nowhere.put("a", &1);
        assert_eq!(nowhere.get::<i32>("a"), None);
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

    #[test]
    fn what_is_of_use_stays_longest() {
        let dir = std::env::temp_dir().join(format!("nihilo-room-{}", std::process::id()));
        let k = Kept { dir: Some(dir.clone()) };
        for (i, name) in ["a", "b", "c", "d"].iter().enumerate() {
            k.put(name, &"x".repeat(33));
            let when = SystemTime::now() - Duration::from_secs(100 - i as u64);
            fs::File::open(dir.join(name)).unwrap().set_modified(when).unwrap();
        }
        assert!(k.get::<String>("a").is_some());
        make_room(&dir, 250);
        assert_eq!(["a", "b", "c", "d"].map(|name| dir.join(name).exists()), [true, false, false, true]);
        // One that does not fit at all.
        k.put("e", &"x".repeat(333));
        make_room(&dir, 250);
        assert_eq!(["a", "d", "e"].map(|name| dir.join(name).exists()), [true, true, false]);
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Every number comes back as it was, and half of them are none.
    #[test]
    fn a_run_with_waves() {
        let dir = std::env::temp_dir().join(format!("nihilo-waves-{}", std::process::id()));
        let k = Kept { dir: Some(dir.clone()) };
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
