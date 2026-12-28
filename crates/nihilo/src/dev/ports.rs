//! The serial cables of the simulated device as ports of this computer, as `nihilo sim --live` opens them: for programs that know nothing of the wire. All of them
//! together count as one more guest, who commands while they write.

use crate::live::Port;
use crate::step::Server;
use nihilo_ir::{Diag, PartId};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The number of that guest. Those who come over the wire begin with 1.
pub const WHO: u64 = 0;

pub struct Ports {
    folder: PathBuf,
    all: Vec<Port>,
    /// Whoever wrote last has been told that nobody listens.
    refused: bool,
}

impl Ports {
    /// `folder` gets a name for each of them that is the same the next time.
    pub fn new(folder: PathBuf) -> Ports {
        Ports { folder, all: Vec::new(), refused: false }
    }

    /// Another device runs. A cable that it has as well stays plugged in, and what was written for the last one goes nowhere. Those that are new.
    pub fn joins(&mut self, server: &Server) -> Result<Vec<(String, String)>, Diag> {
        let mut old = std::mem::take(&mut self.all);
        let mut new = Vec::new();
        for part in server.session.terminals() {
            if let Some(i) = old.iter().position(|p| p.fits(&server.design, part)) {
                let mut port = old.swap_remove(i);
                port.joins(part)?;
                self.all.push(port);
                continue;
            }
            let port = Port::open(&server.design, part, &self.folder)?;
            new.push((port.path().into(), port.place()));
            self.all.push(port);
        }
        old.iter().for_each(Port::leaves);
        Ok(new)
    }

    /// Tells the device which of its computers in a network a program is connected to.
    pub fn calls(&mut self, server: &mut Server) -> Result<(), Diag> {
        self.all.iter_mut().try_for_each(|p| p.calls(&mut server.session))
    }

    /// What programs have written until now.
    pub fn typed(&mut self, now: f64) -> Result<BTreeMap<String, Vec<u8>>, Diag> {
        let mut out = BTreeMap::new();
        for p in &mut self.all {
            let bytes = p.typed(now)?;
            if !bytes.is_empty() {
                out.insert(p.path().into(), bytes);
            }
        }
        Ok(out)
    }

    /// Whether it has to be said that what was written went nowhere: once, until something gets there again.
    pub fn is_refused(&mut self, refused: bool) -> bool {
        !std::mem::replace(&mut self.refused, refused) && refused
    }

    pub fn hears(&mut self, text: &BTreeMap<PartId, Vec<u8>>) -> Result<(), Diag> {
        for p in &mut self.all {
            if let Some(bytes) = text.get(&p.part) {
                p.hears(bytes)?;
            }
        }
        Ok(())
    }

    /// Time is another one, perhaps an earlier one.
    pub fn begins_anew(&mut self) {
        self.all.iter_mut().for_each(Port::begins_anew);
    }

    pub fn complaints(&mut self) -> Vec<String> {
        self.all.iter_mut().filter_map(Port::complaint).collect()
    }

    pub fn told(&self) -> Value {
        self.all.iter().map(|p| (p.path().to_string(), json!(p.place()))).collect::<Map<_, _>>().into()
    }
}

impl Drop for Ports {
    /// Names at which nobody is any more.
    fn drop(&mut self) {
        self.all.iter().for_each(Port::leaves);
    }
}

/// `build/live`, beside which `build/dev` is.
pub fn folder(root: &Path) -> PathBuf {
    root.join("build/live")
}
