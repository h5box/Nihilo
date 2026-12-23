//! A project directory: `nihilo.toml`, `nihilo.lock`, hardware and firmware
//! sources.

use crate::registry::Registry;
use nihilo_ir::{Diag, Diags};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub device: DeviceSection,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceSection {
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    /// Main hardware source file.
    #[serde(default = "default_hardware")]
    pub hardware: String,
    /// Firmware C sources.
    #[serde(default)]
    pub firmware: Vec<String>,
    /// Extra `-D` macros for the firmware.
    #[serde(default)]
    pub defines: BTreeMap<String, String>,
}

fn default_version() -> String {
    "0.1.0".into()
}
fn default_hardware() -> String {
    "hw/main.nhl".into()
}

/// Decisions Nihilo made that must not drift between builds. Commit this file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Lock {
    /// Package path to version and content hash.
    #[serde(default)]
    pub packages: BTreeMap<String, LockedPackage>,
    /// `mcu.buzz` to the names of the pins it was given, one per role.
    #[serde(default)]
    pub pins: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LockedPackage {
    pub version: String,
    pub sha256: String,
}

pub const MANIFEST_FILE: &str = "nihilo.toml";
pub const LOCK_FILE: &str = "nihilo.lock";

#[derive(Clone, Debug)]
pub struct Project {
    pub root: PathBuf,
    pub manifest: Manifest,
    pub lock: Lock,
    pub registry: Registry,
}

impl Project {
    /// Loads the project that contains `dir`, looking upwards for its manifest.
    pub fn load(dir: &Path) -> Result<Project, Diags> {
        let fail = |d: Diag| Err(Diags(vec![d]));
        let start = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        let Some(root) = start.ancestors().find(|d| d.join(MANIFEST_FILE).is_file()) else {
            return fail(
                Diag::error("E001", format!("no {MANIFEST_FILE} in {} or any parent directory", dir.display()))
                    .help("run `nihilo init <name>` to create a project"),
            );
        };
        let text = match std::fs::read_to_string(root.join(MANIFEST_FILE)) {
            Ok(t) => t,
            Err(e) => return fail(Diag::error("T001", format!("cannot read {MANIFEST_FILE}: {e}"))),
        };
        let manifest: Manifest = match toml::from_str(&text) {
            Ok(m) => m,
            Err(e) => return fail(Diag::error("E002", format!("{MANIFEST_FILE}: {e}"))),
        };
        let lock = match std::fs::read_to_string(root.join(LOCK_FILE)) {
            Ok(t) => match toml::from_str(&t) {
                Ok(l) => l,
                Err(e) => {
                    return fail(
                        Diag::error("E003", format!("{LOCK_FILE}: {e}"))
                            .help(format!("delete {LOCK_FILE} to let Nihilo decide again")),
                    );
                }
            },
            Err(_) => Lock::default(),
        };
        let mut registry = Registry::standard();
        registry.add_dir(&root.join("packages"));
        Ok(Project { root: root.to_path_buf(), manifest, lock, registry })
    }

    pub fn save_lock(&self) -> std::io::Result<()> {
        let body = toml::to_string(&self.lock).expect("a lock file always serialises");
        std::fs::write(
            self.root.join(LOCK_FILE),
            format!("# Written by nihilo. Commit it; do not edit it.\n\n{body}"),
        )
    }

    pub fn build_dir(&self) -> PathBuf {
        self.root.join("build")
    }
}
