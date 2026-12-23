//! Runs clang, and never twice on the same input: what it makes is kept in a
//! directory under the hash of everything that went into it.

use nihilo_ir::{Diag, Diags, Severity, Span};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{fs, io, thread};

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

/// `Ubuntu clang version 18.1.3 (1ubuntu1)` -> 18
fn major(version: &str) -> Option<u32> {
    let number = version.lines().next()?.split_once("clang version ")?.1;
    number.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
}

impl Cc {
    /// Takes `NIHILO_CLANG` or `clang`, and keeps results in `cache`.
    pub fn new(cache: &Path) -> Result<Cc, Diag> {
        let clang = std::env::var("NIHILO_CLANG").unwrap_or("clang".into());
        let help = "install clang and lld, version 18 or later; NIHILO_CLANG names it if it is called differently";
        let out = Command::new(&clang).arg("--version").output();
        let out = out.map_err(|e| Diag::error("T010", format!("cannot run `{clang}`: {e}")).help(help))?;
        let version = String::from_utf8_lossy(&out.stdout).into_owned();
        match major(&version) {
            Some(MAJOR..) => {}
            Some(old) => return Err(Diag::error("T010", format!("`{clang}` is version {old}")).help(help)),
            None => return Err(Diag::error("T010", format!("`{clang}` is not clang")).help(help)),
        }
        fs::create_dir_all(cache).map_err(|e| failed(cache, e))?;
        // A relative path would stop working when the caller moves on.
        let cache = cache.canonicalize().map_err(|e| failed(cache, e))?;
        Ok(Cc { clang, version, cache })
    }

    /// A directory that holds exactly these files, named after their content.
    pub fn directory<P: AsRef<Path>, B: AsRef<[u8]>>(&self, files: impl IntoIterator<Item = (P, B)>) -> Result<PathBuf, Diag> {
        let files: Vec<(P, B)> = files.into_iter().collect();
        let key = hash(files.iter().flat_map(|(p, b)| [p.as_ref().as_os_str().as_encoded_bytes(), b.as_ref()]));
        let dir = self.cache.join(&key[..16]);
        if !dir.is_dir() {
            let new = self.scratch(&key);
            for (path, bytes) in &files {
                let path = new.join(path);
                let made = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&path, bytes.as_ref()));
                made.map_err(|e| failed(&path, e))?;
            }
            self.keep(&new, &dir)?;
        }
        Ok(dir)
    }

    /// Compiles one C file.
    pub fn object<S: AsRef<OsStr>>(&self, file: &Path, flags: &[S], key: Key) -> Result<Built, Diags> {
        let arguments = flags.iter().map(|f| f.as_ref().as_encoded_bytes());
        let mut parts: Vec<&[u8]> = vec![self.version.as_bytes(), file.as_os_str().as_encoded_bytes()];
        parts.extend(arguments);
        let text;
        if key == Key::Text {
            let out = self.run(&with(flags, &["-E".as_ref(), "-P".as_ref(), file.as_os_str()]))?;
            if !out.status.success() {
                return Err(self.complaints(&out.stderr, file));
            }
            text = out.stdout;
            // Where the file and its directories lie does not matter then.
            let moves = |f: &[u8]| f.starts_with(b"-I");
            parts.retain(|p| !moves(p) && *p != file.as_os_str().as_encoded_bytes());
            parts.push(file.file_name().unwrap_or_default().as_encoded_bytes());
            parts.push(&text);
        }
        let goal = self.cache.join(format!("{}.o", hash(parts)));
        self.make(&goal, file, with(flags, &["-c".as_ref(), file.as_os_str()]))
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
        let names = objects.iter().map(|o| o.as_os_str().as_encoded_bytes());
        let arguments = flags.iter().map(|f| f.as_ref().as_encoded_bytes());
        let goal = self.cache.join(hash([self.version.as_bytes()].into_iter().chain(arguments).chain(names))).with_extension(extension);
        let objects: Vec<&OsStr> = objects.iter().map(|o| o.as_os_str()).collect();
        self.make(&goal, Path::new("linker"), with(flags, &objects)).map(|b| b.path)
    }

    /// Runs clang with an output file, unless that is there already.
    fn make(&self, goal: &Path, about: &Path, args: Vec<&OsStr>) -> Result<Built, Diags> {
        let log = goal.with_extension("log");
        if !goal.is_file() {
            let new = self.scratch(&goal.file_name().unwrap_or_default().to_string_lossy());
            let out = self.run(&with(&args, &["-o".as_ref(), new.as_os_str()]))?;
            let said = self.complaints(&out.stderr, about);
            if !out.status.success() {
                let _ = fs::remove_file(&new);
                return Err(said);
            }
            // The log first: whoever sees the object can rely on it.
            let text = serde_json::to_vec(&said).expect("diagnostics can be written");
            fs::write(new.with_extension("log.new"), text).map_err(|e| failed(&log, e))?;
            self.keep(&new.with_extension("log.new"), &log)?;
            self.keep(&new, goal)?;
        }
        let said = fs::read(&log).map_err(|e| failed(&log, e))?;
        let warnings = serde_json::from_slice(&said).map_err(|e| failed(&log, e.into()))?;
        Ok(Built { path: goal.to_path_buf(), warnings })
    }

    fn run(&self, args: &[&OsStr]) -> Result<Output, Diag> {
        let plain = ["-fno-color-diagnostics", "-fno-caret-diagnostics"];
        let out = Command::new(&self.clang).args(plain).args(args).output();
        out.map_err(|e| Diag::error("T010", format!("cannot run `{}`: {e}", self.clang)))
    }

    /// Turns what clang or the linker said into diagnostics. Files in a
    /// [`Cc::directory`] appear under their own names.
    fn complaints(&self, said: &[u8], about: &Path) -> Diags {
        let mut diags = Diags::default();
        let text = String::from_utf8_lossy(said);
        for line in text.lines() {
            if let (Some(user), Some(last)) = (line.strip_prefix(">>> referenced by "), diags.0.last_mut()) {
                last.help.get_or_insert_with(|| format!("used in {user}"));
            }
            if line.starts_with("clang: error: linker command failed") && !diags.0.is_empty() {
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
    fn keep(&self, new: &Path, goal: &Path) -> Result<(), Diag> {
        match fs::rename(new, goal) {
            // Somebody else was faster, with the same content.
            Err(_) if goal.is_dir() => fs::remove_dir_all(new).map_err(|e| failed(new, e)),
            r => r.map_err(|e| failed(goal, e)),
        }
    }
}

fn with<'a, S: AsRef<OsStr>>(flags: &'a [S], more: &[&'a OsStr]) -> Vec<&'a OsStr> {
    flags.iter().map(AsRef::as_ref).chain(more.iter().copied()).collect()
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
    use super::major;

    #[test]
    fn versions() {
        assert_eq!(major("Ubuntu clang version 18.1.3 (1ubuntu1)\nTarget: x86_64-pc-linux-gnu\n"), Some(18));
        assert_eq!(major("clang version 21.0.0git (https://github.com/llvm/llvm-project 1f2e)"), Some(21));
        assert_eq!(major("Apple clang version 15.0.0 (clang-1500.3.9.4)"), Some(15));
        assert_eq!(major("cc (Ubuntu 13.3.0-6ubuntu2) 13.3.0"), None);
        assert_eq!(major(""), None);
    }
}
