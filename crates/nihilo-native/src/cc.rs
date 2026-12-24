//! Runs clang, and never twice on the same input: what it makes is kept in a
//! directory under the hash of everything that went into it.

use nihilo_ir::{Diag, Diags, Severity, Span};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};
use std::{env, fs, io, path, thread};

/// For everything that runs on this machine. The same on every processor of an
/// architecture, so that results are the same, too.
pub const HOST_FLAGS: &[&str] = &["-std=c11", "-O2", "-ffp-contract=off", "-fno-strict-aliasing", "-Wall", "-Wextra"];

pub struct Cc {
    clang: String,
    version: String,
    cache: PathBuf,
}

/// Something clang made, and what it had to say about it.
#[derive(Clone, Debug)]
pub struct Built {
    pub path: PathBuf,
    pub warnings: Diags,
}

/// What the preprocessor makes of a file.
#[derive(Serialize, Deserialize)]
pub struct Preprocessed {
    /// Hash of the text.
    text: String,
    /// What clang said meanwhile.
    pub said: String,
}

/// What is known about something clang made. After a crash of the machine it may be there
/// and hold nothing, so it counts only together with this.
#[derive(Serialize, Deserialize)]
struct Record {
    /// Hash of the file.
    bytes: String,
    said: Diags,
}

/// What decides whether an object can be used again.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Path and flags. For files in a [`Cc::directory`], whose path changes with
    /// their content.
    Path,
    /// The text after preprocessing, so that a macro nobody uses may change.
    Text,
}

/// The first version of clang that knows RV32E.
const MAJOR: u32 = 18;

const DAY: Duration = Duration::from_secs(24 * 3600);
/// What nobody has used for so long is thrown away. What was never finished stays for a day.
const KEPT: Duration = Duration::from_secs(30 * 24 * 3600);

/// `Ubuntu clang version 18.1.3 (1ubuntu1)` -> 18
fn major(version: &str) -> Option<u32> {
    let number = version.lines().next()?.split_once("clang version ")?.1;
    number.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

impl Cc {
    /// Takes `NIHILO_CLANG` or `clang`, and keeps results in `cache`.
    pub fn new(cache: &Path) -> Result<Cc, Diag> {
        let mut clang = env::var("NIHILO_CLANG").unwrap_or("clang".into());
        fs::create_dir_all(cache).map_err(|e| failed(cache, e))?;
        // Relative paths would stop working when somebody moves on.
        let cache = cache.canonicalize().map_err(|e| failed(cache, e))?;
        if Path::new(&clang).components().count() > 1 {
            clang = path::absolute(&clang).map_err(|e| failed(Path::new(&clang), e))?.to_string_lossy().into_owned();
        }
        let mut cc = Cc { clang, version: String::new(), cache };
        cc.version = cc.known_version()?;
        Ok(cc)
    }

    /// The version of clang, asked only once for the same program.
    fn known_version(&self) -> Result<String, Diag> {
        let Some(identity) = identity(&self.clang) else { return self.ask_version() };
        let note = self.cache.join(format!("{}.version", hash([identity.as_bytes()])));
        if let Some(version) = fs::read_to_string(&note).ok().filter(|v| major(v).is_some_and(|v| v >= MAJOR)) {
            used(&note);
            return Ok(version);
        }
        let version = self.ask_version()?;
        self.write(&note, version.as_bytes())?;
        Ok(version)
    }

    fn ask_version(&self) -> Result<String, Diag> {
        let clang = &self.clang;
        let help = "install clang and lld, version 18 or later; NIHILO_CLANG names it if it is called differently";
        let out = Command::new(clang).arg("--version").output();
        let out = out.map_err(|e| Diag::error("T010", format!("cannot run `{clang}`: {e}")).help(help))?;
        let version = String::from_utf8_lossy(&out.stdout).into_owned();
        match major(&version) {
            Some(MAJOR..) => Ok(version),
            Some(old) => Err(Diag::error("T010", format!("`{clang}` is version {old}")).help(help)),
            None => Err(Diag::error("T010", format!("`{clang}` is not clang")).help(help)),
        }
    }

    /// A directory that holds exactly these files, named after their content. One that
    /// has been damaged since is repaired.
    pub fn directory<P: AsRef<Path>, B: AsRef<[u8]>>(&self, files: impl IntoIterator<Item = (P, B)>) -> Result<PathBuf, Diag> {
        let files: Vec<(P, B)> = files.into_iter().collect();
        let key = hash(files.iter().flat_map(|(p, b)| [p.as_ref().as_os_str().as_encoded_bytes(), b.as_ref()]));
        let dir = self.cache.join(&key[..16]);
        if dir.is_dir() {
            for (path, bytes) in &files {
                let path = dir.join(path);
                if fs::read(&path).is_ok_and(|there| there == bytes.as_ref()) {
                    continue;
                }
                path.parent().map_or(Ok(()), fs::create_dir_all).map_err(|e| failed(&path, e))?;
                self.write(&path, bytes.as_ref())?;
            }
        } else {
            let new = self.scratch(&key);
            for (path, bytes) in &files {
                let path = new.join(path);
                let made = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&path, bytes.as_ref()));
                made.map_err(|e| given_up(&new, &path, e))?;
            }
            self.keep(&new, &dir)?;
        }
        used(&dir);
        Ok(dir)
    }

    /// Compiles one C file.
    pub fn object<S: AsRef<OsStr>>(&self, file: &Path, flags: &[S], key: Key) -> Result<Built, Diags> {
        let key = match key {
            Key::Path => self.key(file, flags),
            Key::Text => {
                let text = self.preprocess(file, flags)?.text;
                // Where the file and its directories lie does not matter then.
                let flags = flags.iter().map(bytes).filter(|f| !f.starts_with(b"-I"));
                let name = file.file_name().unwrap_or_default().as_encoded_bytes();
                hash([self.version.as_bytes(), name, text.as_bytes()].into_iter().chain(flags))
            }
        };
        let goal = self.cache.join(format!("{key}.o"));
        self.make(&goal, file, with(flags, &["-c".as_ref(), file.as_os_str()]))
    }

    /// Runs the preprocessor alone. Never twice where all the file can include lies
    /// in a [`Cc::directory`], whose name changes with its content.
    pub fn preprocess<S: AsRef<OsStr>>(&self, file: &Path, flags: &[S]) -> Result<Preprocessed, Diags> {
        let directories = flags.iter().filter_map(|f| f.as_ref().to_str()?.strip_prefix("-I"));
        let fixed = directories.map(Path::new).chain([file]).all(|p| p.starts_with(&self.cache));
        let note = self.cache.join(format!("{}.text", self.key(file, flags)));
        if fixed && let Some(known) = fs::read(&note).ok().and_then(|text| serde_json::from_slice(&text).ok()) {
            used(&note);
            return Ok(known);
        }
        let out = self.run(&with(flags, &["-E".as_ref(), "-P".as_ref(), file.as_os_str()]))?;
        if !out.status.success() {
            return Err(self.complaints(&out.stderr, file));
        }
        let made = Preprocessed { text: hash([&out.stdout[..]]), said: String::from_utf8_lossy(&out.stderr).into_owned() };
        if fixed {
            self.write(&note, &serde_json::to_vec(&made).expect("text can be written"))?;
        }
        Ok(made)
    }

    /// Path and flags.
    fn key<S: AsRef<OsStr>>(&self, file: &Path, flags: &[S]) -> String {
        hash([self.version.as_bytes(), file.as_os_str().as_encoded_bytes()].into_iter().chain(flags.iter().map(bytes)))
    }

    /// Several files at a time, as many as there are processors.
    pub fn objects<S: AsRef<OsStr> + Sync>(&self, units: &[(PathBuf, Vec<S>)], key: Key) -> Result<Vec<Built>, Diags> {
        let results = parallel(units, |(file, flags)| self.object(file, flags, key));
        let mut diags = Diags::default();
        let mut built = Vec::new();
        for r in results {
            match r {
                Ok(b) => built.push(b),
                Err(d) => diags.extend(d),
            }
        }
        if diags.has_errors() { Err(diags) } else { Ok(built) }
    }

    /// Links objects, `flags` in front. The result is named after what goes in.
    pub fn link<S: AsRef<OsStr>>(&self, objects: &[PathBuf], flags: &[S], extension: &str) -> Result<PathBuf, Diags> {
        self.program(objects, flags, extension).map(|b| b.path)
    }

    /// The same with the linker's warnings.
    pub fn program<S: AsRef<OsStr>>(&self, objects: &[PathBuf], flags: &[S], extension: &str) -> Result<Built, Diags> {
        let names = objects.iter().map(bytes);
        let key = hash([self.version.as_bytes()].into_iter().chain(flags.iter().map(bytes)).chain(names));
        let goal = self.cache.join(key).with_extension(extension);
        let objects: Vec<&OsStr> = objects.iter().map(|o| o.as_os_str()).collect();
        self.make(&goal, Path::new("linker"), with(flags, &objects))
    }

    /// Throws away what nobody has used for a month and what somebody was killed over, and
    /// looks for it once a day.
    pub fn tidy(&self) {
        let mark = self.cache.join("tidied");
        if age(&mark).is_some_and(|a| a < DAY) || fs::write(&mark, "").is_err() {
            return;
        }
        let paths = fs::read_dir(&self.cache).into_iter().flatten().flatten().map(|e| e.path());
        let kept = |p: &Path| if is_scratch(p) { DAY } else { KEPT };
        for old in paths.filter(|p| made_here(p) && age(p).is_some_and(|a| a > kept(p))) {
            let _ = if old.is_dir() { fs::remove_dir_all(&old) } else { fs::remove_file(&old) };
        }
    }

    /// Runs clang with an output file, unless that is there already.
    fn make(&self, goal: &Path, about: &Path, args: Vec<&OsStr>) -> Result<Built, Diags> {
        let log = goal.with_extension("log");
        if let Some(warnings) = whole(goal, &log) {
            used(goal);
            used(&log);
            return Ok(Built { path: goal.to_path_buf(), warnings });
        }
        let new = self.scratch(&goal.file_name().unwrap_or_default().to_string_lossy());
        let out = self.run(&with(&args, &["-o".as_ref(), new.file_name().unwrap_or_default()]))?;
        let said = self.complaints(&out.stderr, about);
        if !out.status.success() {
            let _ = fs::remove_file(&new);
            return Err(said);
        }
        let bytes = fs::read(&new).map_err(|e| given_up(&new, goal, e))?;
        let record = Record { bytes: hash([&bytes[..]]), said };
        // The log first: whoever sees the object can rely on it.
        if let Err(e) = self.write(&log, &serde_json::to_vec(&record).expect("diagnostics can be written")) {
            let _ = fs::remove_file(&new);
            return Err(e.into());
        }
        self.keep(&new, goal)?;
        Ok(Built { path: goal.to_path_buf(), warnings: record.said })
    }

    /// In the cache, because lld puts other letters in place of every % in the path of
    /// what it writes, directories included.
    fn run(&self, args: &[&OsStr]) -> Result<Output, Diag> {
        let plain = ["-fno-color-diagnostics", "-fno-caret-diagnostics"];
        let out = Command::new(&self.clang).current_dir(&self.cache).args(plain).args(args).output();
        out.map_err(|e| Diag::error("T010", format!("cannot run `{}`: {e}", self.clang)))
    }

    /// Turns what clang or the linker said into diagnostics. Files in a
    /// [`Cc::directory`] appear under their own names.
    fn complaints(&self, said: &[u8], about: &Path) -> Diags {
        let mut diags = Diags::default();
        let text = String::from_utf8_lossy(said);
        // `clang-18: error: linker command failed with exit code 1`
        let program = Path::new(&self.clang).file_stem().unwrap_or_default().to_string_lossy();
        for line in text.lines() {
            if let (Some(user), Some(last)) = (line.strip_prefix(">>> referenced by "), diags.0.last_mut()) {
                last.help.get_or_insert_with(|| format!("used in {user}"));
            }
            let own = line.strip_prefix(&*program).and_then(|l| l.strip_prefix(": error: "));
            if own.is_some_and(|l| l.contains(" command failed ")) && !diags.0.is_empty() {
                continue;
            }
            // fw/main.c:12:5: error: expected ';'
            let mark = [(": error: ", Severity::Error), (": fatal error: ", Severity::Error), (": warning: ", Severity::Warning)];
            let Some((at, message, severity)) = mark.iter().find_map(|(m, s)| line.split_once(m).map(|(a, b)| (a, b, *s))) else {
                continue;
            };
            let mut d = Diag::new("S010", severity, message);
            let mut place = at.rsplitn(3, ':');
            let numbers = [place.next(), place.next()].map(|n| n?.parse::<u32>().ok());
            if let ([Some(col), Some(line)], Some(file)) = (numbers, place.next()) {
                d = d.at(&Span { file: self.own_name(file), line, col, end_line: line, end_col: col + 1 });
            }
            diags.push(d);
        }
        if diags.0.is_empty() && !text.trim().is_empty() {
            let name = self.own_name(&about.to_string_lossy());
            diags.push(Diag::error("S010", format!("{name}: {}", text.trim())));
        }
        diags
    }

    fn own_name(&self, file: &str) -> String {
        let Ok(rest) = Path::new(file).strip_prefix(&self.cache) else { return file.into() };
        rest.components().skip(1).collect::<PathBuf>().to_string_lossy().into_owned()
    }

    /// A name nobody else uses. What is finished moves to its real name in one
    /// step, so other threads and processes never see half of it.
    fn scratch(&self, name: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        self.cache.join(format!("new-{}-{}-{name}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)))
    }

    fn write(&self, goal: &Path, bytes: &[u8]) -> Result<(), Diag> {
        let new = self.scratch(&goal.file_name().unwrap_or_default().to_string_lossy());
        fs::write(&new, bytes).map_err(|e| given_up(&new, goal, e))?;
        self.keep(&new, goal)
    }

    fn keep(&self, new: &Path, goal: &Path) -> Result<(), Diag> {
        match fs::rename(new, goal) {
            // Somebody else was faster, with the same content.
            Err(_) if goal.is_dir() => fs::remove_dir_all(new).map_err(|e| failed(new, e)),
            r => r.map_err(|e| given_up(new, goal, e)),
        }
    }
}

fn with<'a, S: AsRef<OsStr>>(flags: &'a [S], more: &[&'a OsStr]) -> Vec<&'a OsStr> {
    flags.iter().map(AsRef::as_ref).chain(more.iter().copied()).collect()
}

fn bytes<S: AsRef<OsStr>>(s: &S) -> &[u8] {
    s.as_ref().as_encoded_bytes()
}

/// What tells one program from another, or from itself before an update.
fn identity(program: &str) -> Option<String> {
    let named = Path::new(program);
    let places: Vec<PathBuf> = match named.components().count() {
        1 => env::split_paths(&env::var_os("PATH")?).map(|dir| dir.join(named)).collect(),
        _ => vec![named.to_path_buf()],
    };
    let path = places.iter().find(|p| p.is_file())?.canonicalize().ok()?;
    let about = fs::metadata(&path).ok()?;
    Some(format!("{} {} {:?}", path.display(), about.len(), about.modified().ok()?))
}

/// Since the last change, or the last use of something in the cache.
fn age(path: &Path) -> Option<Duration> {
    fs::metadata(path).ok()?.modified().ok()?.elapsed().ok()
}

/// Notes the day of the last use.
fn used(path: &Path) {
    if age(path).is_some_and(|a| a > DAY) {
        let _ = fs::File::open(path).and_then(|f| f.set_modified(SystemTime::now()));
    }
}

/// Whether [`Cc`] gave something its name. Whoever names a directory for the cache
/// may have other things in it.
fn made_here(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(OsStr::to_str) else { return false };
    let stem = name.split('.').next().unwrap_or_default();
    let hashed = [16, 64].contains(&stem.len()) && stem.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    hashed || is_scratch(path)
}

fn is_scratch(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n.as_encoded_bytes().starts_with(b"new-"))
}

/// What clang said when it made this file, if both are as they were then.
fn whole(goal: &Path, log: &Path) -> Option<Diags> {
    let record: Record = serde_json::from_slice(&fs::read(log).ok()?).ok()?;
    (hash([&fs::read(goal).ok()?[..]]) == record.bytes).then_some(record.said)
}

/// `goal` could not be written. The half of it in `new` would only take room, of which there
/// may be none.
fn given_up(new: &Path, goal: &Path, e: io::Error) -> Diag {
    let _ = if new.is_dir() { fs::remove_dir_all(new) } else { fs::remove_file(new) };
    failed(goal, e)
}

fn failed(path: &Path, e: io::Error) -> Diag {
    Diag::error("T001", format!("{}: {e}", path.display()))
}

/// SHA-256 over all parts, in such a way that moving a byte from one part to the
/// next changes it.
pub fn hash<'a>(parts: impl IntoIterator<Item = &'a [u8]>) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update((p.len() as u64).to_le_bytes());
        h.update(p);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Applies `f` to all items, as many at a time as there are processors. Results
/// come in the order of the items.
pub fn parallel<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let threads = thread::available_parallelism().map_or(1, usize::from).min(items.len());
    let work = || {
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            let Some(item) = items.get(i) else { return done };
            done.push((i, f(item)));
        }
    };
    let mut all: Vec<(usize, R)> = thread::scope(|s| {
        let running: Vec<_> = (0..threads).map(|_| s.spawn(work)).collect();
        running.into_iter().flat_map(|t| t.join().expect("a worker panicked")).collect()
    });
    all.sort_by_key(|(i, _)| *i);
    all.into_iter().map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::{Cc, DAY, KEPT, age, major};
    use std::fs::{self, File};
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    /// Old things go, unless somebody used them lately or put them there himself.
    #[test]
    fn a_tidy_cache() {
        let dir = std::env::temp_dir().join(format!("nihilo-tidy-{}", std::process::id()));
        let cc = Cc::new(&dir).unwrap();
        let aged = |path: &Path, by: Duration| File::open(path).unwrap().set_modified(SystemTime::now() - by).unwrap();
        let long = KEPT + DAY;
        let kept = cc.directory([("kept.c", "int kept;\n")]).unwrap();
        let object = cc.object(&kept.join("kept.c"), &["-O2"], super::Key::Path).unwrap().path;
        let gone = cc.directory([("gone.c", "int gone;\n")]).unwrap();
        fs::write(dir.join("notes.txt"), "mine").unwrap();
        for path in [&kept, &object, &object.with_extension("log"), &gone, &dir.join("notes.txt")] {
            aged(path, long);
        }
        // Used once more after all this time.
        cc.directory([("kept.c", "int kept;\n")]).unwrap();
        cc.object(&kept.join("kept.c"), &["-O2"], super::Key::Path).unwrap();
        assert!(age(&object).unwrap() < DAY);
        cc.tidy();
        assert_eq!([&kept, &object, &object.with_extension("log"), &gone].map(|p| p.exists()), [true, true, true, false]);
        assert!(dir.join("notes.txt").exists());

        // The next look comes a day later.
        aged(&kept, long);
        cc.tidy();
        assert!(kept.exists());
        aged(&dir.join("tidied"), DAY * 2);
        cc.tidy();
        assert!(!kept.exists() && object.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn versions() {
        assert_eq!(major("Ubuntu clang version 18.1.3 (1ubuntu1)\nTarget: x86_64-pc-linux-gnu\n"), Some(18));
        assert_eq!(major("clang version 21.0.0git (https://github.com/llvm/llvm-project 1f2e)"), Some(21));
        assert_eq!(major("Apple clang version 15.0.0 (clang-1500.3.9.4)"), Some(15));
        assert_eq!(major("cc (Ubuntu 13.3.0-6ubuntu2) 13.3.0"), None);
        assert_eq!(major(""), None);
    }
}
