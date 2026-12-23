//! Verdicts of earlier searches. A run is repeatable to the last digit, so another
//! search over the same device, with a larger budget or after a look at the results,
//! need not repeat it.

use super::score::Verdict;
use nihilo_ir::{Design, Fidelity};
use nihilo_lang::Project;
use nihilo_native::cc::hash;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::OnceLock;

pub struct Cache {
    /// Named after this program, because another version may judge otherwise. `None`
    /// when nothing can be kept.
    dir: Option<PathBuf>,
}

impl Cache {
    pub fn new(p: &Project) -> Cache {
        let root = std::env::var_os("NIHILO_CACHE").map_or_else(|| p.build_dir().join("cache"), PathBuf::from);
        let (all, Some(name)) = (root.join("evolve"), program()) else { return Cache { dir: None } };
        // What other versions left behind is of no use to anybody.
        for old in std::fs::read_dir(&all).into_iter().flatten().flatten().filter(|e| e.file_name() != **name) {
            let _ = std::fs::remove_dir_all(old.path());
        }
        Cache { dir: Some(all.join(name)) }
    }

    pub fn get(&self, key: &str) -> Option<Verdict> {
        let text = std::fs::read_to_string(self.dir.as_ref()?.join(key)).ok()?;
        read(&serde_json::from_str(&text).ok()?)
    }

    /// A verdict that cannot be kept is found again, so nobody hears of it. Those with
    /// findings are not kept: they came cheap.
    pub fn put(&self, key: &str, v: &Verdict) {
        let Some(dir) = self.dir.as_ref().filter(|dir| v.findings.is_empty() && std::fs::create_dir_all(dir).is_ok()) else { return };
        // Whole files only, whoever else is writing.
        let beside = dir.join(format!("{key}.{}", std::process::id()));
        if std::fs::write(&beside, write(v).to_string()).is_ok() {
            let _ = std::fs::rename(&beside, dir.join(key));
        }
    }
}

/// Names a verdict by everything it follows from: simulator and firmware are in the
/// image, all else in the design. `short` runs end at the first fault.
pub fn key(image: &str, d: &Design, fidelity: Fidelity, short: bool) -> String {
    let mut design = serde_json::to_value(d).expect("a design is plain data");
    forget_places(&mut design);
    hash([image, &format!("{fidelity:?} {short}"), &design.to_string()].map(str::as_bytes))
}

/// Hash of the running program.
fn program() -> Option<&'static String> {
    static HASH: OnceLock<Option<String>> = OnceLock::new();
    let read = || std::env::current_exe().and_then(std::fs::read).ok();
    HASH.get_or_init(|| Some(hash([&read()?[..]]))).as_ref()
}

/// Where something stands in the source changes nothing about the device.
fn forget_places(v: &mut Value) {
    match v {
        Value::Object(o) => {
            o.remove("origin");
            o.remove("span");
            o.values_mut().for_each(forget_places);
        }
        Value::Array(a) => a.iter_mut().for_each(forget_places),
        _ => {}
    }
}

/// Numbers as their bits: decimal digits could lose the last one.
fn write(v: &Verdict) -> Value {
    let bits = |x: f64| x.to_bits();
    let scores: Vec<Value> = v.scores.iter().map(|s| json!(s.map(bits))).collect();
    let broken: Vec<Value> = v.broken.iter().map(|(line, x)| json!([line, bits(*x)])).collect();
    let pledged: Vec<Value> = v.pledged.iter().map(|p| json!(p.map(|(a, b)| [bits(a), bits(b)]))).collect();
    json!({ "scores": scores, "broken": broken, "pledged": pledged, "cut": v.cut })
}

fn read(v: &Value) -> Option<Verdict> {
    let bits = |v: &Value| v.as_u64().map(f64::from_bits);
    // `null` is a number nobody measured, anything else a damaged file.
    let maybe = |v: &Value| if v.is_null() { Some(None) } else { bits(v).map(Some) };
    let pair = |v: &Value| if v.is_null() { Some(None) } else { Some(Some((bits(&v[0])?, bits(&v[1])?))) };
    Some(Verdict {
        scores: v["scores"].as_array()?.iter().map(maybe).collect::<Option<_>>()?,
        broken: v["broken"].as_array()?.iter().map(|b| Some((b[0].as_u64()? as usize, bits(&b[1])?))).collect::<Option<_>>()?,
        pledged: v["pledged"].as_array()?.iter().map(pair).collect::<Option<_>>()?,
        cut: v["cut"].as_bool()?,
        ..Verdict::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts_survive_to_the_last_bit() {
        let v = Verdict {
            scores: vec![Some(0.1 + 0.2), None, Some(f64::MIN_POSITIVE)],
            broken: vec![(2, f64::INFINITY), (0, 1.0 / 3.0)],
            pledged: vec![None, Some((-3.3, 1e300))],
            cut: true,
            ..Verdict::default()
        };
        assert_eq!(read(&serde_json::from_str(&write(&v).to_string()).unwrap()), Some(v));
        for damaged in ["{}", r#"{"scores": ["x"], "broken": [], "pledged": []}"#, r#"{"scores": [], "broken": [[1]], "pledged": []}"#] {
            assert_eq!(read(&serde_json::from_str(damaged).unwrap()), None, "{damaged}");
        }
    }

    /// Whatever could change what a run shows changes the name, and nothing else does.
    #[test]
    fn names() {
        let source = |text: &str| {
            let mut p = Project::detached();
            p.overlay.insert("hw/main.nhl".into(), text.into());
            nihilo_lang::compile(&p).design.expect("a sound device")
        };
        let text = "use world/bench-supply\ndevice D {\n net V 5V\n net M\n net GND ground\n harness { b: BenchSupply; b.P -- V; b.N -- GND }\n\
                    V -- r: Res(1k) -- M -- s: Res(1k) -- GND\n}\nscenario on for 20ms {\n expect volts M 2.4V..2.6V from 1ms\n}\n";
        let (d, fast) = (source(text), Fidelity::Fast);
        let name = key("image", &d, fast, true);
        let elsewhere = source(&text.replace("device D", "// A word about it.\n\ndevice D"));
        assert_ne!(elsewhere, d);
        assert_eq!(key("image", &elsewhere, fast, true), name);
        let others = [("r: Res(1k)", "r: Res(1.5k)"), ("20ms", "30ms"), ("2.6V", "2.7V"), ("from 1ms", "from 2ms")];
        let mut names: Vec<String> = others.iter().map(|(a, b)| key("image", &source(&text.replace(a, b)), fast, true)).collect();
        names.extend([key("other", &d, fast, true), key("image", &d, Fidelity::Exact, true), key("image", &d, fast, false), name]);
        let all = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all);
    }

    #[test]
    fn kept_and_found() {
        let dir = std::env::temp_dir().join(format!("nihilo-verdicts-{}", std::process::id()));
        let c = Cache { dir: Some(dir.clone()) };
        let v = Verdict { scores: vec![Some(1.5)], ..Verdict::default() };
        assert_eq!(c.get("a"), None);
        c.put("a", &v);
        assert_eq!(c.get("a"), Some(v.clone()));
        c.put("b", &Verdict { findings: vec![nihilo_ir::Diag::error("S001", "")], ..v.clone() });
        assert_eq!(c.get("b"), None);
        std::fs::write(dir.join("a"), r#"{"scores": [46"#).unwrap();
        assert_eq!(c.get("a"), None);
        std::fs::remove_dir_all(&dir).unwrap();
        // Without a place to keep anything the search goes on all the same.
        let nowhere = Cache { dir: None };
        nowhere.put("a", &v);
        assert_eq!(nowhere.get("a"), None);
    }
}
