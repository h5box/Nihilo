//! Snapshots, in memory and in files.

use super::talk::Shot;
use super::wire::{Reader, Writer};
use super::{Story, wrong};
use nihilo_ir::{Diag, Fidelity, PartId};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Everything a session knows. Fits every session of the same image and number
/// of nodes.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub(super) image: String,
    pub(super) nodes: usize,
    pub(super) fidelity: Fidelity,
    pub(super) chain: Option<PartId>,
    pub(super) now: u64,
    pub(super) story: Option<Arc<Story>>,
    pub(super) spent: Duration,
    pub(super) shot: Arc<Shot>,
}

/// First bytes of a file; the last two are the version of the format.
const MAGIC: &[u8; 8] = b"NHSNAP02";

/// What a file says besides the bytes of the runtime.
#[derive(Serialize, Deserialize)]
struct Head {
    image: String,
    nodes: usize,
    fidelity: Fidelity,
    chain: Option<PartId>,
    now: u64,
    /// Beginning, end and text of the scenario.
    story: Option<(u64, u64, Value)>,
    spent: Duration,
}

impl Snapshot {
    /// The state of the devices and what they have recorded.
    #[doc(hidden)]
    pub fn bytes(&self) -> Result<Arc<Vec<u8>>, Diag> {
        self.shot.bytes()
    }

    /// The file is there at once: whoever reads meanwhile finds the one before.
    pub fn write(&self, path: &Path) -> Result<(), Diag> {
        let story = self.story.as_ref().map(|s| (s.origin, s.end, exact(json!([s.scenario, s.own, s.probes]))));
        let head = Head {
            image: self.image.clone(),
            nodes: self.nodes,
            fidelity: self.fidelity,
            chain: self.chain,
            now: self.now,
            story,
            spent: self.spent,
        };
        let mut w = Writer(MAGIC.to_vec());
        w.text(json!(head).to_string().as_bytes());
        w.0.extend(self.bytes()?.iter());
        let sum = Sha256::digest(&w.0);
        w.0.extend(sum);
        static COUNT: AtomicU64 = AtomicU64::new(0);
        let mut new = path.as_os_str().to_owned();
        new.push(format!(".{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        fs::write(&new, w.0).and_then(|()| fs::rename(&new, path)).map_err(|e| {
            // Whatever could be written of it is of no use, and may not exist.
            let _ = fs::remove_file(&new);
            Diag::error("T001", format!("cannot write {}: {e}", path.display()))
        })
    }

    pub fn read(path: &Path) -> Result<Snapshot, Diag> {
        let file = fs::read(path).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", path.display())))?;
        Snapshot::parse(&file).ok_or_else(|| wrong(format!("{} is not a snapshot, or is damaged", path.display())))
    }

    fn parse(file: &[u8]) -> Option<Snapshot> {
        let (content, sum) = file.split_last_chunk::<32>()?;
        if Sha256::digest(content)[..] != sum[..] {
            return None;
        }
        let mut r = Reader(content);
        if r.take(MAGIC.len())? != MAGIC {
            return None;
        }
        let head: Head = serde_json::from_slice(r.text()?).ok()?;
        let story = match head.story {
            Some((origin, end, scenario)) => {
                let (scenario, own, probes) = serde_json::from_value(plain(scenario)?).ok()?;
                Some(Arc::new(Story { scenario, own, probes, origin, end }))
            }
            None => None,
        };
        let Head { image, nodes, fidelity, chain, now, spent, .. } = head;
        Some(Snapshot { image, nodes, fidelity, chain, now, story, spent, shot: Arc::new(Shot::given(now, r.0.to_vec())) })
    }
}

/// Reading a decimal number may miss the last bit, so numbers with a fraction are
/// written bit by bit, as a text beginning with `#`. Any other text gets a `"` in
/// front.
fn exact(v: Value) -> Value {
    match v {
        Value::Number(n) if n.is_f64() => Value::String(format!("#{:016x}", n.as_f64().unwrap_or(0.0).to_bits())),
        Value::String(s) => Value::String(format!("\"{s}")),
        Value::Array(all) => all.into_iter().map(exact).collect(),
        Value::Object(all) => Value::Object(all.into_iter().map(|(k, v)| (k, exact(v))).collect()),
        other => other,
    }
}

fn plain(v: Value) -> Option<Value> {
    Some(match v {
        Value::String(s) => match s.split_at_checked(1)? {
            ("#", bits) => Value::Number(Number::from_f64(f64::from_bits(u64::from_str_radix(bits, 16).ok()?))?),
            (_, text) => Value::String(text.into()),
        },
        Value::Array(all) => Value::Array(all.into_iter().map(plain).collect::<Option<_>>()?),
        Value::Object(all) => Value::Object(all.into_iter().map(|(k, v)| Some((k, plain(v)?))).collect::<Option<Map<_, _>>>()?),
        other => other,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_keep_every_bit() {
        let v = json!({ "a": [0.1 + 0.2, 1.0e-300, f64::from_bits(0x3ff0_0000_0000_0001), 3, -7, null, true], "#b": "#x", "c": "" });
        let text = exact(v.clone()).to_string();
        assert_eq!(plain(serde_json::from_str(&text).unwrap()).unwrap(), v);
    }
}
