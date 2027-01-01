//! What devices have answered before, on disk.
//!
//! An answer follows from the program that gives it and from everything that this program was told
//! since it began. So it is kept under a [`Name`] made of just that, and holds for whoever asks the
//! same again: another run, another version of this program, another machine.
//!
//! All answers of one simulator lie in a directory with its name, in packs: files to which one
//! process of ours appends and which nobody changes afterwards.

use miniz_oxide::deflate::compress_to_vec;
use miniz_oxide::inflate::decompress_to_vec_with_limit;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::SystemTime;

/// Of a question, with all that came before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Name([u8; 16]);

impl Name {
    /// Moving a byte from one part to the next makes another name.
    pub fn of(parts: &[&[u8]]) -> Name {
        let mut h = Sha256::new();
        for p in parts {
            h.update((p.len() as u64).to_le_bytes());
            h.update(p);
        }
        Name(*h.finalize().first_chunk().expect("32 bytes"))
    }

    pub fn then(&self, parts: &[&[u8]]) -> Name {
        Name::of(&[&[&self.0[..]], parts].concat())
    }

    /// The same name gives the same number, and different ones any.
    pub fn number(&self) -> u64 {
        u64::from_le_bytes(*self.0.first_chunk().expect("16 bytes"))
    }
}

/// One answer as it is kept.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// `S020` and its like, if the simulation refused or could not go on.
    pub code: u8,
    /// Picoseconds.
    pub now: u64,
    pub body: Vec<u8>,
}

/// A long answer that somebody has just heard. The next of its kind differs from it in one byte of twenty, so what is written down is the
/// difference.
#[derive(Clone, Debug)]
pub struct Near {
    pub name: Name,
    pub body: Arc<Vec<u8>>,
    /// So many others have to be read to read this one.
    pub behind: u8,
}

/// Whoever wants one from the middle reads so many at most.
const BEHIND: u8 = 24;
/// In front of a difference: from what, and how many that one has behind it.
const FROM: usize = 16 + 1;
/// Beside the code of an answer: it is a difference.
const DIFFERS: u8 = 0x80;

const MAGIC: &[u8; 8] = b"NHSAID01";
/// Name, code, time, length on disk, length as it was, and the first bytes of the sum over the rest and the body.
const HEAD: usize = 16 + 1 + 8 + 4 + 4 + 8;
/// Shorter ones are not made smaller, and stay in memory.
const SHORT: usize = 200;
/// Those that are longer on the disk are curves for a picture. Nine runs of one board come to 500 MB of them, which hardly get smaller, and
/// all else that was asked of it to a tenth. Whoever wants one again waits for that run. What dozens of boards say of all their parts is as
/// long before it is made smaller, and of those the run takes minutes.
const LONGEST: usize = 1 << 20;
/// Nobody tries whether a longer one gets small enough.
const WORTH_A_TRY: usize = 32 << 20;
/// More packs than this are put together: each has to be read to know what is in it.
const PACKS: usize = 24;

enum Place {
    Here(Said),
    There { file: Arc<Mutex<File>>, at: u64, head: [u8; HEAD] },
}

pub struct Answers {
    dir: PathBuf,
    all: Mutex<HashMap<Name, Place>>,
    /// The one that is appended to, and its length.
    mine: Mutex<Option<(Arc<Mutex<File>>, u64)>>,
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Those in use, so that all sessions of one simulator share them.
static OPEN: Mutex<Vec<(PathBuf, Weak<Answers>)>> = Mutex::new(Vec::new());

impl Answers {
    /// Below `dir`, of the simulator with this name.
    pub fn of(dir: &Path, image: &str) -> Arc<Answers> {
        let dir = dir.join(image);
        let mut open = locked(&OPEN);
        open.retain(|(_, a)| a.strong_count() > 0);
        if let Some(a) = open.iter().find(|(d, _)| *d == dir).and_then(|(_, a)| a.upgrade()) {
            return a;
        }
        let a = Arc::new(Answers { all: Mutex::new(read_all(&dir)), mine: Mutex::new(None), dir: dir.clone() });
        open.push((dir, Arc::downgrade(&a)));
        a
    }

    pub fn get(&self, name: &Name) -> Option<Said> {
        self.get_near(name, None).map(|(said, _)| said)
    }

    /// The same for whoever has just heard one like it, and how many it has behind it.
    pub fn get_near(&self, name: &Name, near: Option<&Near>) -> Option<(Said, u8)> {
        let (file, at, head) = match locked(&self.all).get(name)? {
            Place::Here(said) => return Some((said.clone(), 0)),
            Place::There { file, at, head } => (file.clone(), *at, *head),
        };
        let mut kept = vec![0; Head::of(&head).kept];
        let mut file = locked(&file);
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(&mut kept).ok()?;
        drop(file);
        let mut said = opened(&head, &kept)?;
        if said.code & DIFFERS == 0 {
            return Some((said, 0));
        }
        let (from, behind) = (Name(*kept.first_chunk()?), *kept.get(16)?);
        // Never round in a circle, whatever the file says.
        let before = match near.filter(|n| n.name == from) {
            Some(near) => near.body.clone(),
            None if behind < BEHIND => Arc::new(self.get_near(&from, None).filter(|(_, b)| *b == behind)?.0.body),
            None => return None,
        };
        said.code &= !DIFFERS;
        (before.len() == said.body.len()).then(|| said.body.iter_mut().zip(&*before).for_each(|(b, a)| *b ^= a))?;
        Some((said, behind + 1))
    }

    /// What cannot be kept is found again, so nobody hears of it. Of several for one name the last counts.
    pub fn put(&self, name: Name, said: &Said) {
        self.put_near(name, said, None);
    }

    /// The same beside one like it, and how many it has behind it now. `None`: it was not kept, and nothing may be written down beside it.
    pub fn put_near(&self, name: Name, said: &Said, near: Option<&Near>) -> Option<u8> {
        let near = near.filter(|n| n.behind < BEHIND && n.name != name && n.body.len() == said.body.len() && n.body.len() >= SHORT);
        if said.body.len() > WORTH_A_TRY {
            return None;
        }
        let (head, kept) = closed(name, said, near);
        if kept.len() > LONGEST {
            return None;
        }
        self.write(name, said, head, &kept);
        Some(near.map_or(0, |n| n.behind + 1))
    }

    fn write(&self, name: Name, said: &Said, head: [u8; HEAD], kept: &[u8]) {
        let mut mine = locked(&self.mine);
        if mine.is_none() {
            *mine = self.new_pack();
        }
        let Some((file, length)) = &mut *mine else { return };
        {
            let mut f = locked(file);
            let there = f.seek(SeekFrom::Start(*length)).and_then(|_| f.write_all(&[&head[..], kept].concat()));
            if there.is_err() {
                // The next one is written over what there is of it.
                return;
            }
        }
        let at = *length + HEAD as u64;
        *length = at + kept.len() as u64;
        let place = if said.body.len() < SHORT { Place::Here(said.clone()) } else { Place::There { file: file.clone(), at, head } };
        locked(&self.all).insert(name, place);
    }

    fn new_pack(&self) -> Option<(Arc<Mutex<File>>, u64)> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        fs::create_dir_all(&self.dir).ok()?;
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        // In the order in which they began: of two answers the later counts.
        let name = format!("{since:032x}-{}-{}.pack", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let path = self.dir.join(name);
        let mut file = OpenOptions::new().read(true).write(true).create_new(true).open(path).ok()?;
        file.write_all(MAGIC).ok()?;
        Some((Arc::new(Mutex::new(file)), MAGIC.len() as u64))
    }
}

struct Head {
    name: Name,
    code: u8,
    now: u64,
    kept: usize,
    whole: usize,
}

impl Head {
    fn of(h: &[u8; HEAD]) -> Head {
        let number = |at: usize| u32::from_le_bytes(*h[at..].first_chunk().expect("in the head")) as usize;
        Head {
            name: Name(*h.first_chunk().expect("in the head")),
            code: h[16],
            now: u64::from_le_bytes(*h[17..].first_chunk().expect("in the head")),
            kept: number(25),
            whole: number(29),
        }
    }
}

fn sum(head: &[u8], kept: &[u8]) -> [u8; 8] {
    let mut h = Sha256::new();
    h.update(&head[..HEAD - 8]);
    h.update(kept);
    *h.finalize().first_chunk().expect("32 bytes")
}

fn closed(name: Name, said: &Said, near: Option<&Near>) -> ([u8; HEAD], Vec<u8>) {
    let whole = said.body.len();
    let (code, kept) = match near {
        Some(near) => {
            let differs: Vec<u8> = said.body.iter().zip(&*near.body).map(|(b, a)| b ^ a).collect();
            (said.code | DIFFERS, [&near.name.0[..], &[near.behind], &compress_to_vec(&differs, 1)].concat())
        }
        None if whole < SHORT => (said.code, said.body.clone()),
        None => (said.code, compress_to_vec(&said.body, 1)),
    };
    let mut head = [0; HEAD];
    let parts: [&[u8]; 5] = [&name.0, &[code], &said.now.to_le_bytes(), &(kept.len() as u32).to_le_bytes(), &(whole as u32).to_le_bytes()];
    head[..HEAD - 8].copy_from_slice(&parts.concat());
    let sum = sum(&head, &kept);
    head[HEAD - 8..].copy_from_slice(&sum);
    (head, kept)
}

fn opened(head: &[u8; HEAD], kept: &[u8]) -> Option<Said> {
    let h = Head::of(head);
    if sum(head, kept)[..] != head[HEAD - 8..] {
        return None;
    }
    let packed = if h.code & DIFFERS == 0 { kept } else { kept.get(FROM..)? };
    let body = if h.whole < SHORT { kept.to_vec() } else { decompress_to_vec_with_limit(packed, h.whole).ok()? };
    (body.len() == h.whole).then_some(Said { code: h.code, now: h.now, body })
}

fn packs(dir: &Path) -> Vec<PathBuf> {
    let there = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let mut all: Vec<PathBuf> = there.filter(|p| p.extension().is_some_and(|e| e == "pack")).collect();
    all.sort();
    all
}

fn read_all(dir: &Path) -> HashMap<Name, Place> {
    let mut there = packs(dir);
    if there.len() > PACKS && put_together(dir, &there).is_ok() {
        there = packs(dir);
    }
    let mut all = HashMap::new();
    for path in there {
        // What is of use stays longest.
        let _ = nihilo_lang::touch(&path);
        // Of one that somebody else is still writing: what there is so far.
        let _ = read_pack(&path, &mut all);
    }
    all
}

/// Makes one pack of these. Whoever has one of them open goes on with it; what is appended to it from now on is lost.
fn put_together(dir: &Path, packs: &[PathBuf]) -> std::io::Result<()> {
    let mut whole = MAGIC.to_vec();
    for path in packs {
        let bytes = fs::read(path)?;
        let end = if bytes.starts_with(MAGIC) { good(&bytes) } else { MAGIC.len().min(bytes.len()) };
        whole.extend(&bytes[MAGIC.len().min(end)..end]);
    }
    let new = dir.join(format!("{}.new", std::process::id()));
    fs::write(&new, &whole)?;
    let Some((last, before)) = packs.split_last() else { return Ok(()) };
    fs::rename(&new, last)?;
    for path in before {
        // On Windows not while somebody reads it.
        let _ = fs::remove_file(path);
    }
    Ok(())
}

/// How many bytes of a pack are whole answers.
fn good(bytes: &[u8]) -> usize {
    let mut at = MAGIC.len();
    while let Some(head) = bytes.get(at..).and_then(|b| b.first_chunk::<HEAD>()) {
        let end = at + HEAD + Head::of(head).kept;
        if !bytes.get(at + HEAD..end).is_some_and(|kept| sum(head, kept)[..] == head[HEAD - 8..]) {
            break;
        }
        at = end;
    }
    at
}

fn read_pack(path: &Path, all: &mut HashMap<Name, Place>) -> std::io::Result<()> {
    let bytes = fs::read(path)?;
    if !bytes.starts_with(MAGIC) {
        return Ok(());
    }
    let file = Arc::new(Mutex::new(File::open(path)?));
    let mut at = MAGIC.len();
    while let Some(head) = bytes.get(at..).and_then(|b| b.first_chunk::<HEAD>()) {
        let h = Head::of(head);
        at += HEAD;
        let Some(kept) = bytes.get(at..at + h.kept) else { break };
        let place = if h.whole < SHORT {
            // After something that makes no sense nothing does.
            let Some(said) = opened(head, kept) else { break };
            Place::Here(said)
        } else {
            Place::There { file: file.clone(), at: at as u64, head: *head }
        };
        // How far a run went: the furthest.
        let further = |old: &Place| matches!((old, &place), (Place::Here(old), Place::Here(new)) if old.now > new.now);
        if !all.get(&h.name).is_some_and(further) {
            all.insert(h.name, place);
        }
        at += h.kept;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_counts_is_how_long_an_answer_is_on_the_disk() {
        let dir = std::env::temp_dir().join(format!("nihilo-answers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let name = |n: u8| Name([n; 16]);
        let said = |body: Vec<u8>| Said { code: 0, now: 7, body };
        // Numbers that look like chance, as curves do, and those of many boards of which most are the same.
        let mut x = 1u64;
        let chance: Vec<u8> = (0..3 << 18)
            .flat_map(|_| {
                x = x.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
                (x >> 32).to_le_bytes()
            })
            .collect();
        let many: Vec<u8> = chance[..4000].repeat(1000);
        let here = Answers::of(&dir, "one");
        here.put(name(1), &said(many.clone()));
        assert_eq!(here.put_near(name(2), &said(chance.clone()), None), None);
        // Beside one that is like it a long one is short.
        let mut next = many.clone();
        next[5] ^= 1;
        let near = Near { name: name(1), body: Arc::new(many.clone()), behind: 0 };
        assert_eq!(here.put_near(name(3), &said(next.clone()), Some(&near)), Some(1));
        drop(here);
        let again = Answers::of(&dir, "one");
        let body = |n: u8| again.get(&name(n)).map(|s| s.body);
        assert!(body(1) == Some(many) && body(2).is_none() && body(3) == Some(next));
        fs::remove_dir_all(&dir).unwrap();
    }
}
