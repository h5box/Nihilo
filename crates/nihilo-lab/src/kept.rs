//! Results of earlier runs. Whatever is simulated or laid out here can be repeated to
//! the last digit, so nobody has to wait for the same thing twice.

use nihilo_ir::Design;
use nihilo_lang::{Project, touch};
use nihilo_native::cc::{hash, sealed, unsealed};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

/// All results of one kind take no more room than this.
const MOST_BYTES: u64 = 256 << 20;

/// Results of one kind, each under a name from [`name`].
pub struct Kept {
    /// Named after this program, because another version may come to other results. `None`
    /// when nothing can be kept.
    dir: Option<PathBuf>,
}

impl Kept {
    pub fn new(p: &Project, kind: &str) -> Kept {
        let root = std::env::var_os("NIHILO_CACHE").map_or_else(|| p.build_dir().join("cache"), PathBuf::from);
        let (all, Some(program)) = (root.join(kind), program(&root)) else { return Kept { dir: None } };
        // What other versions left behind is of no use to anybody.
        for old in fs::read_dir(&all).into_iter().flatten().flatten().filter(|e| e.file_name() != **program) {
            let _ = fs::remove_dir_all(old.path()).or_else(|_| fs::remove_file(old.path()));
        }
        Kept { dir: Some(all.join(program)) }
    }

    pub fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let path = self.dir.as_ref()?.join(name);
        let found = serde_json::from_slice(unsealed(&fs::read(&path).ok()?)?).ok()?;
        // What is of use stays longest.
        let _ = touch(&path);
        Some(found)
    }

    /// A result that cannot be kept is found again, so nobody hears of it.
    pub fn put<T: Serialize>(&self, name: &str, result: &T) {
        let Some(dir) = self.dir.as_ref().filter(|dir| fs::create_dir_all(dir).is_ok()) else { return };
        let Ok(text) = serde_json::to_vec(result) else { return };
        // Whole files only, whoever else is writing.
        let beside = dir.join(format!("{name}.{}", std::process::id()));
        if fs::write(&beside, sealed(text)).and_then(|()| fs::rename(&beside, dir.join(name))).is_err() {
            let _ = fs::remove_file(&beside);
        }
        make_room(dir, MOST_BYTES);
    }
}

/// Throws away what has not been used for longest, until the rest fits.
fn make_room(dir: &Path, most: u64) {
    let all = fs::read_dir(dir).into_iter().flatten().flatten();
    let mut all: Vec<(SystemTime, u64, PathBuf)> =
        all.filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.metadata().ok()?.len(), e.path()))).collect();
    all.sort_by(|a, b| b.cmp(a));
    let mut sum = 0;
    for (_, bytes, path) in all {
        sum += bytes;
        if sum > most {
            let _ = fs::remove_file(path);
        }
    }
}

/// Names a result by everything it follows from.
pub fn name(from: &[&str]) -> String {
    hash(from.iter().map(|x| x.as_bytes()))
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
        fs::remove_dir_all(&dir).unwrap();
    }
}
