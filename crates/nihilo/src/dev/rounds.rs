//! Looks at the files of the project and does everything again that somebody waits for, whenever one of them has changed.

use super::{Event, News};
use crate::brush::Brush;
use crate::known::Known;
use crate::package::sha256;
use crate::stages::{Sound, building, built, running};
use crate::step::Server;
use crate::words::{Table, Words};
use crate::{Context, check, page};
use nihilo_fab::LayoutOptions;
use nihilo_ir::{Diag, Diags, Fidelity, Severity};
use nihilo_lang::{BOARD_FILE, COPPER_FILE, Found, LOCK_FILE, MANIFEST_FILE, Project};
use nihilo_native::Stand;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};

/// Between two looks at the files, and how long they have to be left alone: many programs write one in several pieces.
const LOOKS: Duration = Duration::from_millis(100);
const SETTLES: Duration = Duration::from_millis(30);
/// Of its time it spends no more than one part in so many with looking.
const RESTS: u32 = 20;

/// The directory of the project that `dir` lies in, whatever is wrong with it.
pub fn root(dir: &Path) -> Result<PathBuf, Diag> {
    let found = std::path::absolute(dir).ok().and_then(|dir| dir.ancestors().find(|d| d.join(MANIFEST_FILE).is_file()).map(PathBuf::from));
    found.ok_or_else(|| {
        let text = format!("there is no {MANIFEST_FILE} in {} or above it", dir.display());
        Diag::error("E001", text).help("`nihilo init` begins a project")
    })
}

pub struct Rounds {
    pub dir: PathBuf,
    pub root: PathBuf,
    pub fidelity: Fidelity,
    /// Whether anybody wants a page, and the names on it in another language.
    pub draws: bool,
    pub words: Option<Table>,
    pub events: Sender<Event>,
    pub over: Arc<AtomicBool>,
}

/// What a file is known by. Its bytes are only read when the rest has changed.
struct Seen {
    size: u64,
    at: Option<SystemTime>,
    sum: String,
}

struct Files {
    roots: Vec<PathBuf>,
    seen: BTreeMap<PathBuf, Seen>,
    /// Where this program itself writes what it says: that would never end.
    own: Vec<Same>,
}

/// Two files are one if this is the same. A system without such a number gives none.
type Same = Option<(u64, u64)>;

#[cfg(unix)]
fn number(m: &std::fs::Metadata) -> Same {
    use std::os::unix::fs::MetadataExt;
    Some((m.dev(), m.ino()))
}

#[cfg(not(unix))]
fn number(_: &std::fs::Metadata) -> Same {
    None
}

/// The files into which standard output and standard error go, if they go into some.
#[cfg(unix)]
fn own() -> Vec<Same> {
    use std::os::fd::AsFd;
    let out = [std::io::stdout().as_fd().try_clone_to_owned(), std::io::stderr().as_fd().try_clone_to_owned()];
    out.into_iter().flatten().filter_map(|f| std::fs::File::from(f).metadata().ok()).map(|m| number(&m)).collect()
}

#[cfg(not(unix))]
fn own() -> Vec<Same> {
    Vec::new()
}

impl Files {
    /// Files that are not what they were, as people call them. `closely`: also those of the same size and time, as two that are saved
    /// within one tick of the system's clock have.
    fn look(&mut self, closely: bool) -> Vec<String> {
        let mut there = BTreeMap::new();
        for root in &self.roots {
            below(root, &self.own, &mut there);
        }
        let mut changed: Vec<PathBuf> = self.seen.keys().filter(|p| !there.contains_key(*p)).cloned().collect();
        self.seen.retain(|p, _| there.contains_key(p));
        for (path, (size, at)) in there {
            let before = self.seen.get(&path);
            if !closely && before.is_some_and(|b| (b.size, b.at) == (size, at)) {
                continue;
            }
            // Gone again meanwhile: the next look sees it.
            let Ok(bytes) = std::fs::read(&path) else { continue };
            let sum = sha256(&bytes);
            if before.is_none_or(|b| b.sum != sum) {
                changed.push(path.clone());
            }
            self.seen.insert(path, Seen { size, at, sum });
        }
        let name = |p: &PathBuf| self.roots.iter().find_map(|r| p.strip_prefix(r).ok()).unwrap_or(p).display().to_string();
        changed.iter().map(|p| if cfg!(windows) { name(p).replace('\\', "/") } else { name(p) }).collect()
    }

    /// One number for all files as they are now: the same again when somebody has taken a change back.
    fn whole(&self) -> String {
        let all = self.seen.iter().flat_map(|(path, seen)| {
            let name = path.as_os_str().as_encoded_bytes();
            [&name.len().to_le_bytes()[..], name, seen.sum.as_bytes()].concat()
        });
        sha256(&all.collect::<Vec<u8>>())
    }
}

/// All files that somebody may have written: not what lies in `build` or `__pycache__` or begins with a dot, no log, and not the lock file or the
/// board, which commands write themselves.
fn below(dir: &Path, own: &[Same], into: &mut BTreeMap<PathBuf, (u64, Option<SystemTime>)>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name();
        let name = name.to_string_lossy();
        let Ok(kind) = e.file_type() else { continue };
        if name.starts_with('.')
            || name.ends_with('~')
            || name.ends_with(".log")
            || [LOCK_FILE, BOARD_FILE, COPPER_FILE].contains(&&name[..])
        {
            continue;
        }
        if kind.is_dir() {
            if name != "build" && name != "__pycache__" {
                below(&e.path(), own, into);
            }
        } else if let Ok(m) = std::fs::metadata(e.path())
            && m.is_file()
            && !own.contains(&number(&m))
        {
            into.insert(e.path(), (m.len(), m.modified().ok()));
        }
    }
}

impl Rounds {
    /// `asked`: who wants to know whether something has been saved until now. That is told after it has been seen.
    pub fn run(self, asked: &Receiver<u64>) {
        let this = Arc::new(self);
        let registry = std::env::var_os("NIHILO_REGISTRY").map(PathBuf::from).filter(|r| r.is_dir());
        let mut files = Files { roots: [this.root.clone()].into_iter().chain(registry).collect(), seen: BTreeMap::new(), own: own() };
        files.look(false);
        let mut changed = Vec::new();
        // What all files together were in each round.
        let mut wholes: Vec<String> = Vec::new();
        let (mut at, mut who) = (Instant::now(), Vec::new());
        for number in 1.. {
            let whole = files.whole();
            let like = wholes.iter().position(|w| *w == whole).map_or(number, |i| i + 1);
            wholes.push(whole);
            if this.events.send(Event::News(News::Changed { round: number, files: changed, at, like })).is_err() {
                return;
            }
            this.has_looked(who);
            let cancel = Arc::new(AtomicBool::new(false));
            // Nobody waits for one that has become useless: it stops where it can, and says nothing more.
            let round = Round { of: this.clone(), number, began: Instant::now(), cancel: cancel.clone() };
            std::thread::spawn(move || round.goes());
            let next = this.next(&mut files, asked);
            cancel.store(true, Ordering::Relaxed);
            let Some(next) = next else { return };
            (changed, at, who) = next;
        }
    }

    fn has_looked(&self, who: Vec<u64>) {
        for who in who {
            let _ = self.events.send(Event::Looked(who));
        }
    }

    /// Waits until something has been saved, and tells who has asked for that. Nothing: it is over.
    fn next(&self, files: &mut Files, asked: &Receiver<u64>) -> Option<(Vec<String>, Instant, Vec<u64>)> {
        let mut rest = LOOKS;
        loop {
            let until = Instant::now() + rest;
            let mut who = Vec::new();
            while Instant::now() < until && who.is_empty() {
                if self.over.load(Ordering::Relaxed) {
                    return None;
                }
                who.extend(asked.recv_timeout(LOOKS.min(until.saturating_duration_since(Instant::now()))));
            }
            who.extend(asked.try_iter());
            let looked = Instant::now();
            let mut all = files.look(!who.is_empty());
            rest = LOOKS.max(looked.elapsed() * RESTS);
            if all.is_empty() {
                self.has_looked(who);
                continue;
            }
            loop {
                std::thread::sleep(SETTLES);
                let more = files.look(false);
                if more.is_empty() {
                    break;
                }
                all.extend(more);
            }
            all.sort();
            all.dedup();
            return Some((all, looked, who));
        }
    }
}

struct Round {
    of: Arc<Rounds>,
    number: usize,
    began: Instant,
    cancel: Arc<AtomicBool>,
}

/// Why it goes no further, and at which step.
struct Stopped(&'static str, Diags);

impl Round {
    /// Nobody waits for the page as for the rest: laying out a board takes all processors, and is not over at once when it has
    /// become useless. Whatever this thread begins from now on stands back.
    fn stands_back(&self) {
        // Elsewhere it would be the whole program.
        #[cfg(target_os = "linux")]
        if let Err(e) = rustix::process::nice(10) {
            self.tell(News::Doing(format!("the page is drawn as urgently as everything else: {e}")));
        }
    }

    fn tell(&self, news: News) {
        // Nobody listens any more: it is over, and that is seen where the files are looked at.
        if !self.cancel.load(Ordering::Relaxed) {
            let _ = self.of.events.send(Event::News(news));
        }
    }

    fn goes(self) {
        if let Err(Stopped(step, diags)) = self.steps() {
            self.stops(step, diags);
        }
    }

    fn stops(&self, step: &'static str, diags: Diags) {
        // The firmware is not among the sources of the compiler.
        let files = diags.0.iter().filter_map(|d| Some(d.span.as_ref()?.file.clone()));
        let sources = files.filter_map(|f| Some((f.clone(), std::fs::read_to_string(self.of.root.join(f)).ok()?))).collect();
        let text = diags.render(&sources);
        self.tell(News::Failed { round: self.number, step, diags, text });
    }

    fn steps(&self) -> Result<(), Stopped> {
        let mut progress = |text: &str| self.tell(News::Doing(text.into()));
        let ctx = &mut Context { dir: self.of.dir.clone(), progress: &mut progress, cancel: self.cancel.clone() };
        match Found::load(&ctx.dir) {
            Err(diags) => self.checked(false, diags, &BTreeMap::new()),
            Ok(Found::Device(_)) => match running(ctx) {
                Err(diags) => self.checked(false, diags, &BTreeMap::new()),
                Ok(Err(out)) => self.checked(false, out.diags, &out.sources),
                Ok(Ok(s)) => return self.device(s, ctx),
            },
            Ok(Found::Machine(p)) => match check::checked_machine(&p, false, ctx.progress) {
                Err(diags) => self.checked(false, diags, &BTreeMap::new()),
                Ok((c, mut diags)) => {
                    diags.0.retain(|x| x.severity > Severity::Note);
                    let Some(machine) = c.machine.as_ref().filter(|_| !diags.has_errors()) else {
                        self.checked(false, diags, &c.sources);
                        return Ok(());
                    };
                    self.checked(true, diags.clone(), &c.sources);
                    let projects: Vec<&Project> = c.devices.iter().map(|u| &u.project).collect();
                    let stand = building("building the simulator", &mut ctx.watch(), || Stand::build(machine, &p.root, &projects));
                    let stand = stand.map_err(|diags| Stopped("build", diags))?;
                    self.built(Server::of_machine(stand, self.of.fidelity))?;
                    if self.of.draws {
                        let words = &self.words()?;
                        self.stands_back();
                        if let Ok((page, _)) =
                            page::machine(&p, words, true, page::Ran::default(), ctx).map_err(|diags| Stopped("page", diags))?
                        {
                            self.arranged(diags, &page, &c.sources);
                            self.drawn(page, &[]);
                        }
                    }
                }
            },
        }
        Ok(())
    }

    /// The page comes in two pieces: first the parts in their places, then the tracks of the board. It moves by the wire: the small
    /// simulation that a page without one has takes minutes to be built and tried, the first time.
    fn device(&self, s: Sound, ctx: &mut Context) -> Result<(), Stopped> {
        self.checked(true, s.diags.clone(), s.sources());
        let (_, image) = built(&s, &mut Diags::default(), &mut ctx.watch()).map_err(|diags| Stopped("build", diags))?;
        self.built(Server::of_device(s.design.clone(), image, self.of.fidelity))?;
        if !self.of.draws {
            return Ok(());
        }
        let words = &self.words()?;
        self.stands_back();
        let failed = |d: Diag| Stopped("page", d.into());
        let mut k = Known::default();
        let routed = k.glance(&s, &LayoutOptions::default(), &mut ctx.watch());
        let draws = |k: &Known, stand: page::Stand| -> Result<(), Stopped> {
            if k.layout.is_some() {
                let page = page::quick(words, &s, k, stand, None).map_err(failed)?;
                self.arranged(s.diags.clone(), &page, s.sources());
                self.drawn(page, if stand == page::Stand::Done { &[] } else { &["layout"] });
            }
            Ok(())
        };
        draws(&k, if routed { page::Stand::Done } else { page::Stand::Rows })?;
        if !routed {
            k = Known::default();
            let mut all = Ok(());
            k.lay_out_early(&s, &LayoutOptions::default(), &mut ctx.watch(), &mut |k, _| {
                if all.is_ok() {
                    all = draws(k, page::Stand::Early);
                }
            });
            all?;
            draws(&k, page::Stand::Done)?;
        }
        Ok(())
    }

    /// The same scene for whoever cannot open a page: `build/dev/now.png`, as the page shows it at first.
    fn pictured(&self, page: &page::Page) {
        const SIZE: [usize; 2] = [1280, 860];
        if self.cancel.load(Ordering::Relaxed) {
            return;
        }
        let Some(brush) = Brush::of(&page.data["scene"]) else {
            return self.tell(News::Doing("build/dev/now.png is not written: this program does not understand its own scene".into()));
        };
        let png = brush.png(brush.stands(), &brush.whole(brush.stands(), SIZE));
        let at = self.of.root.join("build/dev/now.png");
        if let Err(e) = nihilo_lang::replace_file(&at, png) {
            self.tell(News::Doing(format!("cannot write {}: {e}", at.display())));
        }
    }

    fn words(&self) -> Result<Words, Stopped> {
        Words::beside(&self.of.dir, self.of.words.as_ref()).map_err(|d| Stopped("page", d.into()))
    }

    fn checked(&self, ok: bool, diags: Diags, sources: &BTreeMap<String, String>) {
        let text = diags.render(sources);
        self.tell(News::Checked { round: self.number, ok, diags, text, seconds: self.began.elapsed().as_secs_f64() });
    }

    /// Once there is a page one knows whether `view.toml` speaks of what is there. `diags`: what has been said before.
    fn arranged(&self, mut diags: Diags, page: &page::Page, sources: &BTreeMap<String, String>) {
        if !page.wrong.0.is_empty() {
            diags.extend(page.wrong.clone());
            self.checked(true, diags, sources);
        }
    }

    fn built(&self, server: Result<Server, Diag>) -> Result<(), Stopped> {
        let server = Box::new(server.map_err(|d| Stopped("run", d.into()))?);
        self.tell(News::Built { round: self.number, server });
        Ok(())
    }

    fn drawn(&self, page: page::Page, lacks: &[&'static str]) {
        self.pictured(&page);
        self.tell(News::Drawn {
            round: self.number,
            page: Box::new(page),
            lacks: lacks.to_vec(),
            seconds: self.began.elapsed().as_secs_f64(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_has_changed() {
        let dir = std::env::temp_dir().join(format!("nihilo-dev-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let write = |name: &str, text: &str| {
            std::fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
            std::fs::write(dir.join(name), text).unwrap();
        };
        write("nihilo.toml", "");
        write("hw/main.nhl", "a");
        let mut files = Files { roots: vec![dir.clone()], seen: BTreeMap::new(), own: Vec::new() };
        assert_eq!(files.look(false), ["hw/main.nhl", "nihilo.toml"]);
        assert!(files.look(false).is_empty());
        for unseen in [
            "build/view.html",
            "nihilo.lock",
            "nihilo.board",
            "nihilo.copper",
            ".git/index",
            "hw/.main.nhl.swp",
            "hw/main.nhl~",
            "dev.log",
            "__pycache__/arm.cpython-313.pyc",
        ] {
            write(unseen, "x");
        }
        assert!(files.look(false).is_empty(), "nobody has written these");
        let later = |name: &str, seconds| {
            let f = std::fs::File::options().write(true).open(dir.join(name)).unwrap();
            f.set_modified(SystemTime::now() + Duration::from_secs(seconds)).unwrap();
        };
        write("hw/main.nhl", "a");
        later("hw/main.nhl", 5);
        assert!(files.look(false).is_empty(), "saved, and nothing is different");
        write("hw/main.nhl", "b");
        later("hw/main.nhl", 9);
        write("fw/main.c", "");
        assert_eq!(files.look(false), ["fw/main.c", "hw/main.nhl"]);
        // As long as before, and at the same time.
        let f = std::fs::File::open(dir.join("hw/main.nhl")).unwrap();
        let then = f.metadata().unwrap().modified().unwrap();
        write("hw/main.nhl", "c");
        std::fs::File::options().write(true).open(dir.join("hw/main.nhl")).unwrap().set_modified(then).unwrap();
        assert!(files.look(false).is_empty());
        assert_eq!(files.look(true), ["hw/main.nhl"]);
        std::fs::remove_file(dir.join("fw/main.c")).unwrap();
        assert_eq!(files.look(false), ["fw/main.c"]);
        assert_eq!(root(&dir.join("hw")).unwrap(), dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(root(&dir).unwrap_err().code, "E001");
    }
}
