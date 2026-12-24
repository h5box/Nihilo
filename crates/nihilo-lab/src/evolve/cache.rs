//! Verdicts of earlier searches. A run is repeatable to the last digit, so another
//! search over the same device, with a larger budget or after a look at the results,
//! need not repeat it.

use super::score::Verdict;
use crate::kept::{self, Kept};
use nihilo_ir::{Design, Fidelity};
use nihilo_lang::Project;
use serde_json::{Value, json};

pub struct Cache(Kept);

impl Cache {
    pub fn new(p: &Project) -> Cache {
        Cache(Kept::new(p, "evolve"))
    }

    pub fn get(&self, key: &str) -> Option<Verdict> {
        read(&self.0.get(key)?)
    }

    /// Those with findings are not kept: they came cheap.
    pub fn put(&self, key: &str, v: &Verdict) {
        if v.findings.is_empty() {
            self.0.put(key, &write(v));
        }
    }
}

/// Names a verdict by everything it follows from: simulator and firmware are in the
/// image, all else in the design. `short` runs end at the first fault.
pub fn key(image: &str, d: &Design, fidelity: Fidelity, short: bool) -> String {
    kept::name(&[image, &format!("{fidelity:?} {short}"), &kept::device(d)])
}

/// Numbers as their bits: decimal digits could lose the last one.
fn write(v: &Verdict) -> Value {
    let bits = |x: f64| x.to_bits();
    let scores: Vec<Value> = v.scores.iter().map(|s| json!(s.map(bits))).collect();
    let broken: Vec<Value> = v.broken.iter().map(|(line, x)| json!([line, bits(*x)])).collect();
    let pledged: Vec<Value> = v.pledged.iter().map(|p| json!(p.map(|(a, b)| [bits(a), bits(b)]))).collect();
    json!({ "scores": scores, "broken": broken, "pledged": pledged, "cut": v.cut, "pace": bits(v.pace) })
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
        pace: bits(&v["pace"])?,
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
}
