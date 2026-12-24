//! Results of earlier runs. Whatever is simulated or laid out here can be repeated to
//! the last digit, so nobody has to wait for the same thing twice.

use nihilo_ir::Design;
use nihilo_lang::Project;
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
        let (all, Some(program)) = (root.join(kind), program()) else { return Kept { dir: None } };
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
        let _ = fs::File::open(&path).and_then(|f| f.set_modified(SystemTime::now()));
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
    let mut design = serde_json::to_value(d).expect("a design is plain data");
    forget_places(&mut design);
    design.to_string()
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

/// Hash of the running program.
fn program() -> Option<&'static String> {
    static HASH: OnceLock<Option<String>> = OnceLock::new();
    let read = || std::env::current_exe().and_then(fs::read).ok();
    HASH.get_or_init(|| Some(hash([&read()?[..]]))).as_ref()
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
