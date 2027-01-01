//! A project directory: `nihilo.toml`, `nihilo.lock`, hardware and firmware
//! sources.

use crate::parser::{StmtKind, parse};
use crate::registry::{Registry, read_file};
use nihilo_ir::{Diag, Diags};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// What it is written for, see [`API`](crate::API). 1 if it does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nihilo: Option<u32>,
    pub device: DeviceSection,
    /// `[firmware.radio]`: of the controller with this path, where there are several.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub firmware: BTreeMap<String, FirmwareSection>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FirmwareSection {
    /// C files, or one finished image.
    #[serde(default)]
    pub sources: Vec<String>,
    /// Macros beside those of the device, which they replace where the names are the same.
    #[serde(default)]
    pub defines: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "FirmwareMemory::is_flash")]
    pub memory: FirmwareMemory,
}

/// Where a program lies in its controller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FirmwareMemory {
    #[default]
    Flash,
    /// Loaded once, and gone with the supply: for a trial that leaves the flash as it is.
    Ram,
}

impl FirmwareMemory {
    fn is_flash(&self) -> bool {
        *self == FirmwareMemory::Flash
    }
}

impl Manifest {
    /// Every file that firmware is made of, each once, in the order of the manifest.
    pub fn firmware_files(&self) -> Vec<&str> {
        let mut all: Vec<&str> = Vec::new();
        for file in self.device.firmware.iter().chain(self.firmware.values().flat_map(|f| &f.sources)) {
            if !all.contains(&file.as_str()) {
                all.push(file);
            }
        }
        all
    }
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
    /// Firmware C sources, with one controller.
    #[serde(default)]
    pub firmware: Vec<String>,
    /// Extra `-D` macros for the firmware of every controller.
    #[serde(default)]
    pub defines: BTreeMap<String, String>,
    /// Of that firmware.
    #[serde(default, skip_serializing_if = "FirmwareMemory::is_flash")]
    pub memory: FirmwareMemory,
}

fn default_version() -> String {
    "0.1.0".into()
}
fn default_hardware() -> String {
    "hw/main.nhl".into()
}

/// What this program writes. A file without a number is older than the first one that has it; its pins are read as ever.
pub const LOCK_FORMAT: u32 = 1;

/// Decisions Nihilo made that must not drift between builds. Commit this file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lock {
    #[serde(default)]
    pub format: u32,
    /// Package path to version and content hash.
    #[serde(default)]
    pub packages: BTreeMap<String, LockedPackage>,
    /// `mcu.buzz` to the names of the pins it was given, one per role.
    #[serde(default)]
    pub pins: BTreeMap<String, Vec<String>>,
}

impl Default for Lock {
    fn default() -> Lock {
        Lock { format: LOCK_FORMAT, packages: BTreeMap::new(), pins: BTreeMap::new() }
    }
}

impl Lock {
    fn read(text: &str) -> Result<Lock, String> {
        // A newer file may hold anything, so its number is looked at first.
        let format = text.parse::<toml::Table>().ok().and_then(|t| t.get("format")?.as_integer()).unwrap_or(0);
        if format > i64::from(LOCK_FORMAT) {
            return Err(format!("it has format {format}, and this program knows up to {LOCK_FORMAT}"));
        }
        toml::from_str(text).map_err(|e| e.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LockedPackage {
    pub version: String,
    /// Of all its files but its tests. What a part costs is no part of them.
    pub sha256: String,
    /// The program that brought it, as in "nihilo 0.1.0", or [`FROM_PROJECT`]. As long as the content is the same, the first one stays.
    #[serde(default)]
    pub from: String,
}

/// Where a package below `packages/` is from.
pub const FROM_PROJECT: &str = "project";

pub const MANIFEST_FILE: &str = "nihilo.toml";
pub const LOCK_FILE: &str = "nihilo.lock";
/// The finished board, see `nihilo_fab::Board`.
pub const BOARD_FILE: &str = "nihilo.board";
/// What is poured on it: that follows from the board, and is kept beside it.
pub const COPPER_FILE: &str = "nihilo.copper";

#[derive(Clone, Debug)]
pub struct Project {
    pub root: PathBuf,
    pub manifest: Manifest,
    pub lock: Lock,
    pub registry: Registry,
    /// Source files, relative to the root, whose text here counts instead of
    /// what is on disk. For trying a change before making it.
    pub overlay: BTreeMap<String, String>,
    /// Takes the packages that there are, even if they are not those of the lock file: to compare them with it, or to write it anew.
    pub any_package: bool,
}

pub const OWN_PACKAGES: &str = "packages";

impl Project {
    /// No directory, no device: just the standard packages.
    pub fn detached() -> Project {
        Project {
            root: PathBuf::new(),
            manifest: Manifest {
                nihilo: None,
                device: DeviceSection {
                    name: String::new(),
                    version: default_version(),
                    hardware: default_hardware(),
                    firmware: Vec::new(),
                    defines: BTreeMap::new(),
                    memory: FirmwareMemory::Flash,
                },
                firmware: BTreeMap::new(),
            },
            lock: Lock::default(),
            registry: Registry::standard(),
            overlay: BTreeMap::new(),
            any_package: false,
        }
    }

    /// Loads the project that contains `dir`, looking upwards for its manifest.
    pub fn load(dir: &Path) -> Result<Project, Diags> {
        let fail = |d: Diag| Err(Diags(vec![d]));
        let (root, text) = manifest_of(dir)?;
        if text.parse::<toml::Table>().is_ok_and(|t| t.contains_key("machine")) {
            let text = format!("{MANIFEST_FILE} in {} describes a machine, and this works on one device", root.display());
            let devices = Found::load(dir).map_or_else(|_| Vec::new(), |f| f.devices());
            let all: Vec<String> = devices.iter().map(|d| format!("`nihilo -C {d} ..`")).collect();
            let help = match all.is_empty() {
                true => "`nihilo check` takes the whole machine".to_string(),
                false => format!("take one of its devices: {}; `nihilo check` takes the whole machine", all.join(", ")),
            };
            return fail(Diag::error("E002", text).help(help));
        }
        let manifest: Manifest = match toml::from_str(&text) {
            Ok(m) => m,
            Err(e) => return fail(Diag::error("E002", format!("{MANIFEST_FILE}: {e}"))),
        };
        let hardware = &manifest.device.hardware;
        if !stays_inside(hardware) {
            let text = format!("`hardware` in {MANIFEST_FILE}: `{hardware}` does not lie in the project");
            return fail(Diag::error("E002", text).help("copy it into the project"));
        }
        let damaged =
            |why: String| Diag::error("E003", format!("{LOCK_FILE}: {why}")).help(format!("delete {LOCK_FILE} to let Nihilo decide again"));
        let lock = match read_text(&root.join(LOCK_FILE)) {
            Ok(t) => match Lock::read(&t) {
                Ok(l) => l,
                Err(e) if e.starts_with("it has format") => {
                    let help =
                        "it was written by a newer program: renew this one. Deleting the file would choose the pins of the board anew";
                    return fail(Diag::error("E003", format!("{LOCK_FILE}: {e}")).help(help));
                }
                Err(e) => return fail(damaged(e)),
            },
            // Without the pins of an earlier board the next one may get others, so
            // only a file that is not there counts as none.
            Err(e) if e.kind() == ErrorKind::NotFound => Lock::default(),
            Err(e) if e.kind() == ErrorKind::InvalidData => return fail(damaged(e.to_string())),
            Err(e) => return fail(Diag::error("T001", format!("cannot read {LOCK_FILE}: {e}"))),
        };
        let mut registry = Registry::standard();
        registry.add_dir(&root.join(OWN_PACKAGES));
        if !registry.problems.0.is_empty() {
            return Err(registry.problems);
        }
        Ok(Project { root, manifest, lock, registry, overlay: BTreeMap::new(), any_package: false })
    }

    /// Whether the project brings this package itself.
    pub fn owns(&self, package: &str) -> bool {
        self.root.join(OWN_PACKAGES).join(package).join("package.nhl").is_file()
    }

    /// Text of a source file, `path` relative to the root.
    pub fn source(&self, path: &str) -> Result<String, Diag> {
        if let Some(text) = self.overlay.get(path) {
            return Ok(text.clone());
        }
        read_text(&self.root.join(path)).map_err(|e| Diag::error("T001", format!("cannot read {path}: {e}")))
    }

    /// What is in any file of the project, `path` relative to the root.
    pub fn bytes(&self, path: &str) -> Result<Vec<u8>, Diag> {
        self.overlay.get(path).map_or_else(|| bytes_of(&self.root, path), |text| Ok(text.clone().into_bytes()))
    }

    pub fn save_lock(&self) -> std::io::Result<()> {
        let body = toml::to_string(&self.lock).expect("a lock file always serialises");
        replace_file(&self.root.join(LOCK_FILE), format!("# Written by nihilo. Commit it; do not edit it.\n\n{body}"))
    }

    pub fn build_dir(&self) -> PathBuf {
        self.root.join("build")
    }
}

/// `[machine]` in `nihilo.toml`: devices, links, joints and cables, see [`compile_machine`](crate::compile_machine).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachineSection {
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_hardware")]
    pub hardware: String,
    /// Where devices, and machines that are a part of this one, are that do not lie below it: a name for `use`, and the directory seen from here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub devices: BTreeMap<String, String>,
}

/// The project of a machine. Its devices are projects of their own in directories below it, or where its manifest says.
#[derive(Clone, Debug)]
pub struct MachineProject {
    pub root: PathBuf,
    pub manifest: MachineSection,
    /// As in [`Project::overlay`], for the source of the machine.
    pub overlay: BTreeMap<String, String>,
    /// As in [`Project::any_package`], for its devices.
    pub any_package: bool,
}

impl MachineProject {
    /// The directory of a device that the source calls so. None for one outside that the manifest does not name.
    pub fn device_dir(&self, place: &str) -> Option<PathBuf> {
        match self.manifest.devices.get(place) {
            Some(dir) => Some(self.root.join(dir)),
            None => stays_inside(place).then(|| self.root.join(place)),
        }
    }

    pub fn source(&self, path: &str) -> Result<String, Diag> {
        match self.overlay.get(path) {
            Some(text) => Ok(text.clone()),
            None => read_text(&self.root.join(path)).map_err(|e| Diag::error("T001", format!("cannot read {path}: {e}"))),
        }
    }

    /// What is in any file of the project, `path` relative to the root.
    pub fn bytes(&self, path: &str) -> Result<Vec<u8>, Diag> {
        self.overlay.get(path).map_or_else(|| bytes_of(&self.root, path), |text| Ok(text.clone().into_bytes()))
    }
}

fn bytes_of(root: &Path, path: &str) -> Result<Vec<u8>, Diag> {
    if !stays_inside(path) {
        return Err(Diag::error("T001", format!("{path} is not in the project")));
    }
    std::fs::read(root.join(path)).map_err(|e| Diag::error("T001", format!("cannot read {path}: {e}")))
}

impl MachineProject {
    /// Whether a project of a device lies there.
    pub fn has_device(&self, place: &str) -> bool {
        stays_inside(place) && self.root.join(place).join(MANIFEST_FILE).is_file()
    }

    /// The packages that the bodies of the machine may come from, its own ones among them.
    pub fn packages(&self) -> Result<Project, Diags> {
        let mut p = Project { root: self.root.clone(), ..Project::detached() };
        p.registry.add_dir(&self.root.join(OWN_PACKAGES));
        if p.registry.problems.0.is_empty() { Ok(p) } else { Err(p.registry.problems) }
    }
}

/// What the nearest `nihilo.toml` describes.
#[derive(Clone, Debug)]
pub enum Found {
    Device(Box<Project>),
    Machine(MachineProject),
}

impl Found {
    /// The directories of the devices of a machine, as its source names them.
    pub fn devices(&self) -> Vec<String> {
        let Found::Machine(m) = self else { return Vec::new() };
        let file = &m.manifest.hardware;
        let text = m.source(file).unwrap_or_default();
        let nodes = parse(file, &text, &mut Diags::default()).into_iter().filter_map(|s| match s.kind {
            StmtKind::Node(n) if n.head.text == "use" => Some(n),
            _ => None,
        });
        let places = nodes.flat_map(|n| n.package_paths(|_| {})).map(|(place, _)| place).filter(|place| m.has_device(place));
        // A machine that stands in this one has devices of its own. It lies deeper, so this ends.
        let within = |place: String| match Found::load(&m.root.join(&place)) {
            Ok(inner @ Found::Machine(_)) => inner.devices().into_iter().map(|d| format!("{place}/{d}")).collect(),
            _ => vec![place],
        };
        places.flat_map(within).collect()
    }

    /// Loads what contains `dir`, looking upwards.
    pub fn load(dir: &Path) -> Result<Found, Diags> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Whole {
            #[serde(default, rename = "nihilo")]
            _nihilo: Option<u32>,
            machine: MachineSection,
        }
        let (root, text) = manifest_of(dir)?;
        if !text.parse::<toml::Table>().is_ok_and(|t| t.contains_key("machine")) {
            return Project::load(dir).map(|p| Found::Device(Box::new(p)));
        }
        let fail = |d: Diag| Err(Diags(vec![d]));
        let manifest = match toml::from_str::<Whole>(&text) {
            Ok(w) => w.machine,
            Err(e) => return fail(Diag::error("E002", format!("{MANIFEST_FILE}: {e}"))),
        };
        if !stays_inside(&manifest.hardware) {
            let text = format!("`hardware` in {MANIFEST_FILE}: `{}` does not lie in the project", manifest.hardware);
            return fail(Diag::error("E002", text).help("copy it into the project"));
        }
        // Names are directories of what is written for the machine.
        if let Some(name) =
            manifest.devices.keys().find(|n| n.is_empty() || !Path::new(n).components().all(|c| matches!(c, Component::Normal(_))))
        {
            let text = format!("`devices` in {MANIFEST_FILE}: `{name}` is no name for a device");
            return fail(Diag::error("E002", text).help("the name stands on the left, its directory on the right: joint = \"../joint\""));
        }
        Ok(Found::Machine(MachineProject { root, manifest, overlay: BTreeMap::new(), any_package: false }))
    }
}

/// The path without links and detours. On Windows without the `\\?\` that the system puts in front,
/// which other programs do not understand, clang among them.
pub fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    let real = std::fs::canonicalize(path)?;
    if !cfg!(windows) {
        return Ok(real);
    }
    Ok(real.to_str().and_then(without_prefix).map_or(real.clone(), PathBuf::from))
}

/// `\\?\C:\x` is `C:\x`, and `\\?\UNC\server\x` is `\\server\x`.
fn without_prefix(path: &str) -> Option<String> {
    let rest = path.strip_prefix(r"\\?\")?;
    match rest.strip_prefix(r"UNC\") {
        Some(share) => Some(format!(r"\\{share}")),
        None => rest.get(1..3).filter(|r| *r == r":\").map(|_| rest.to_string()),
    }
}

/// The directory of the nearest manifest, from `dir` upwards, and its text.
fn manifest_of(dir: &Path) -> Result<(PathBuf, String), Diags> {
    let fail = |d: Diag| Err(Diags(vec![d]));
    // Above a directory that does not exist lies a project nobody meant.
    let start = match real_path(dir) {
        Ok(d) => d,
        Err(e) => {
            let help = "name the directory of a project, which holds nihilo.toml, or one below it; `nihilo init <name>` makes a new one";
            return fail(Diag::error("T001", format!("cannot open {}: {e}", dir.display())).help(help));
        }
    };
    let Some(root) = start.ancestors().find(|d| d.join(MANIFEST_FILE).is_file()) else {
        return fail(
            Diag::error("E001", format!("no {MANIFEST_FILE} in {} or any parent directory", dir.display()))
                .help("run `nihilo init <name>` to create a project"),
        );
    };
    match std::fs::read_to_string(root.join(MANIFEST_FILE)) {
        Ok(t) => crate::api::manifest_fits(&t).map(|()| (root.to_path_buf(), t)).or_else(fail),
        Err(e) => fail(Diag::error("T001", format!("cannot read {MANIFEST_FILE}: {e}"))),
    }
}

fn read_text(path: &Path) -> std::io::Result<String> {
    let bytes = read_file(path)?;
    String::from_utf8(bytes).map_err(|_| std::io::Error::new(ErrorKind::InvalidData, "stream did not contain valid UTF-8"))
}

/// Whether a path below the project never leaves it on its way.
pub fn stays_inside(path: &str) -> bool {
    let mut depth = 0;
    Path::new(path).components().all(|c| {
        depth += match c {
            Component::Normal(_) => 1,
            Component::CurDir => 0,
            Component::ParentDir => -1,
            Component::RootDir | Component::Prefix(_) => return false,
        };
        depth >= 0
    })
}

/// Writes a file that people keep, completely or not at all: on a full disk what
/// was there before stays.
pub fn replace_file(path: &Path, text: impl AsRef<[u8]>) -> std::io::Result<()> {
    static NUMBER: AtomicU32 = AtomicU32::new(0);
    // A link stays a link.
    let path = real_path(path).unwrap_or_else(|_| path.to_path_buf());
    // A name of its own, because another command may be writing the same file, and a hidden
    // one, because whatever else lies there belongs to the device.
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let beside = path.with_file_name(format!(".{name}.{}-{}", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed)));
    let written = std::fs::write(&beside, text)
        .and_then(|()| path.metadata().map_or(Ok(()), |old| give_like(&old, &beside)))
        .and_then(|()| std::fs::rename(&beside, &path));
    if written.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    written
}

/// Notes that a file or directory has been of use just now.
pub fn touch(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_WRITE_ATTRIBUTES, and FILE_FLAG_BACKUP_SEMANTICS, without which there are no directories.
        std::fs::OpenOptions::new().access_mode(0x0100).custom_flags(0x0200_0000).open(path)?
    };
    #[cfg(not(windows))]
    let file = std::fs::File::open(path)?;
    file.set_modified(std::time::SystemTime::now())
}

/// Lets a new file belong to whoever had the old one, with the same rights.
fn give_like(old: &std::fs::Metadata, new: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, chown};
        // Root in a container would otherwise take the source away from its owner. Nobody
        // else may give a file away, and nobody else needs to.
        let _ = chown(new, Some(old.uid()), Some(old.gid()));
    }
    std::fs::set_permissions(new, old.permissions())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn directory(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nihilo-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_lock_file_that_cannot_be_read_is_no_absent_one() {
        let root = directory("lock");
        std::fs::write(root.join(MANIFEST_FILE), "[device]\nname = \"x\"\n").unwrap();
        let lock = || Project::load(&root).map(|p| p.lock).map_err(|e| e.0[0].code.to_string());
        assert_eq!(lock(), Ok(Lock::default()));
        // One without a number is the oldest, and its pins count; one of tomorrow is not touched.
        std::fs::write(root.join(LOCK_FILE), "[packages.\"a/b\"]\nversion = \"1\"\nsha256 = \"x\"\n[pins]\n\"mcu.led\" = [\"P1\"]\n")
            .unwrap();
        let old = lock().unwrap();
        assert_eq!((old.format, &old.pins["mcu.led"][0][..], &old.packages["a/b"].from[..]), (0, "P1", ""));
        std::fs::write(root.join(LOCK_FILE), "format = 2\npins = 7\n").unwrap();
        let told = Project::load(&root).unwrap_err().0.remove(0);
        assert_eq!((&told.code[..], &told.message[..]), ("E003", "nihilo.lock: it has format 2, and this program knows up to 1"));
        assert!(told.help.unwrap().contains("newer program"));
        std::fs::write(root.join(LOCK_FILE), b"[pins]\n\"mcu.led\" = [\"P\xff").unwrap();
        assert_eq!(lock(), Err("E003".into()));
        std::fs::remove_file(root.join(LOCK_FILE)).unwrap();
        std::fs::create_dir(root.join(LOCK_FILE)).unwrap();
        assert_eq!(lock(), Err("T001".into()));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_directory_that_does_not_exist_has_no_project() {
        let root = directory("nowhere");
        std::fs::write(root.join(MANIFEST_FILE), "[device]\nname = \"x\"\n").unwrap();
        std::fs::create_dir(root.join("hw")).unwrap();
        let load = |dir: &str| Project::load(&root.join(dir)).map(|p| p.manifest.device.name).map_err(|e| e.0[0].code.clone());
        assert_eq!(load("hw"), Ok("x".into()));
        assert_eq!([load("wh"), load("../nowhere")], [Err("T001".into()), Err("T001".into())]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn paths_that_other_programs_understand() {
        let plain = |path: &str| without_prefix(path).unwrap_or(path.into());
        assert_eq!(plain(r"\\?\C:\a b\main.nhl"), r"C:\a b\main.nhl");
        assert_eq!(plain(r"\\?\UNC\server\share\x"), r"\\server\share\x");
        // There is no other name for these.
        for path in [r"\\?\Volume{4c1b02c1}\x", r"\\?\C", r"C:\x", "/home/x"] {
            assert_eq!(plain(path), path);
        }
    }

    #[test]
    fn a_file_is_replaced_or_stays() {
        let dir = directory("replace");
        // Of a name this long there is no room for a longer one beside it.
        let file = dir.join("n".repeat(255));
        std::fs::write(&file, "old").unwrap();
        assert!(replace_file(&file, "new").is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "old");

        // Two commands that write at once do not get into each other's way.
        let file = dir.join("main.nhl");
        let write = |text: &str| (0..200).for_each(|_| replace_file(&file, text.repeat(1000)).unwrap());
        std::thread::scope(|s| {
            s.spawn(|| write("a"));
            s.spawn(|| write("b"));
        });
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text == "a".repeat(1000) || text == "b".repeat(1000));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "nothing is left behind");

        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};
            // Only root can do this. For others it stays their own.
            let _ = chown(&file, Some(4711), Some(4712));
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
            let rights = || file.metadata().map(|m| (m.uid(), m.gid(), m.mode())).unwrap();
            let before = rights();
            replace_file(&file, "new").unwrap();
            assert_eq!(rights(), before);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
