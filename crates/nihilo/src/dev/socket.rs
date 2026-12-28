//! The door of `nihilo dev`: a page over HTTP and a WebSocket (RFC 6455) at one address, for as many as come.
//!
//! Who may come in: whoever knows the word in the address, which is made anew each time. A page of somebody else in the
//! same browser does not know it, and is turned away by its origin as well. A name in place of the number of this computer
//! is refused, or a page could point its own name at it (DNS rebinding).

use super::{Event, Page};
use nihilo_ir::{Diag, base64};
use std::io::{BufRead, BufReader, Error, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Bytes of the lines before a request, and of a message: more is a mistake or worse.
const HEAD: u64 = 8 << 10;
const MESSAGE: u64 = 1 << 20;
/// What the other side of the wire may send at once: all names of a large machine.
const TOLD: u64 = 64 << 20;
/// Who does not take a call for so long is not there.
const CALLS: Duration = Duration::from_secs(2);
/// Who has not finished asking after so long is not waited for.
const ASKS: Duration = Duration::from_secs(5);
/// Who takes nothing for so long has gone.
const TAKES: Duration = Duration::from_secs(5);
/// Bytes that somebody may still send who has been told to go, and how long that may take.
const LEAVES: u64 = 16 << 20;
const GOES: Duration = Duration::from_secs(5);
/// Messages that wait for somebody slow.
const WAITING: usize = 256;
/// And of these so many pictures of cameras.
const PICTURES: usize = 4;
/// Requests at a time, of pages and wires together.
const GUESTS: usize = 64;

/// The way to somebody who has come.
pub struct Guest {
    out: SyncSender<Message>,
    /// Pictures of cameras on their way.
    large: Arc<AtomicUsize>,
}

/// What has become of a picture.
#[derive(PartialEq)]
pub enum Sent {
    Taken,
    /// The ones before it have not been fetched.
    Full,
    Gone,
}

enum Message {
    Text(String),
    Row(Vec<u8>),
    Picture(Vec<u8>),
}

impl Guest {
    /// `false`: gone, or so far behind that it is better to begin anew.
    pub fn tell(&self, text: String) -> bool {
        self.out.try_send(Message::Text(text)).is_ok()
    }

    /// A row of numbers is worth nothing later: who has no room for it goes without. Whether there was room.
    pub fn show(&self, row: Vec<u8>) -> bool {
        self.out.try_send(Message::Row(row)).is_ok()
    }

    /// A picture of a camera. One has megabytes, so few are on their way at a time.
    pub fn picture(&self, bytes: &[u8]) -> Sent {
        if self.large.load(Ordering::Acquire) >= PICTURES {
            // One who has gone never fetches them.
            return if Arc::strong_count(&self.large) == 1 { Sent::Gone } else { Sent::Full };
        }
        self.large.fetch_add(1, Ordering::AcqRel);
        match self.out.try_send(Message::Picture(bytes.to_vec())) {
            Ok(()) => Sent::Taken,
            Err(e) => {
                self.large.fetch_sub(1, Ordering::AcqRel);
                if matches!(e, TrySendError::Full(_)) { Sent::Full } else { Sent::Gone }
            }
        }
    }
}

pub struct Door {
    at: SocketAddr,
    word: String,
    hand: String,
}

struct House {
    port: u16,
    word: String,
    /// The word by which a page says that a person holds its button.
    hand: String,
    page: Page,
    events: Sender<Event>,
    /// How many have come so far, and how many are there.
    count: Mutex<(u64, usize)>,
}

impl Door {
    /// `lan`: for other computers too. The page is what a browser gets that opens the address.
    pub fn open(lan: bool, port: u16, page: Page, events: Sender<Event>) -> Result<Door, Diag> {
        let own = if lan { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
        let cannot = |e: Error| {
            let help =
                if port == 0 { "a firewall may forbid programs to listen" } else { "another program may have it; leave `--port` out" };
            Diag::error("T017", format!("cannot listen on port {port}: {e}")).help(help)
        };
        let listener = TcpListener::bind((own, port)).map_err(cannot)?;
        let bound = listener.local_addr().map_err(cannot)?;
        let at = SocketAddr::new(if lan { outward().unwrap_or(bound.ip()) } else { bound.ip() }, bound.port());
        let new = || word().map_err(|e| Diag::error("T017", format!("the system gives no random numbers for the address: {e}")));
        let (word, hand) = (new()?, new()?);
        let house = Arc::new(House { port: at.port(), word: word.clone(), hand: hand.clone(), page, events, count: Mutex::default() });
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { continue };
                let house = house.clone();
                if house.enters() {
                    std::thread::spawn(move || {
                        let _ = house.serve(stream);
                        house.count.lock().expect("nobody panics with it").1 -= 1;
                    });
                }
            }
        });
        Ok(Door { at, word, hand })
    }

    pub fn port(&self) -> u16 {
        self.at.port()
    }

    /// For a browser. A program takes [`Door::wire`].
    pub fn page(&self) -> String {
        format!("http://{}/{}/", self.at, self.word)
    }

    /// See [`House::hand`].
    pub fn hand(&self) -> &str {
        &self.hand
    }

    pub fn wire(&self) -> String {
        format!("ws://{}/{}/wire", self.at, self.word)
    }
}

/// 128 bits that nobody can guess.
#[cfg(unix)]
fn word() -> std::io::Result<String> {
    let mut bits = [0; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bits)?;
    Ok(format!("{:032x}", u128::from_ne_bytes(bits)))
}

/// 128 bits that nobody can guess: the standard library keys its hashes with numbers from the system, so that nobody
/// can foresee those of a program.
#[cfg(not(unix))]
fn word() -> std::io::Result<String> {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let half = || RandomState::new().build_hasher().finish();
    Ok(format!("{:016x}{:016x}", half(), half()))
}

/// Takes the same time wherever the two part, so nobody finds the word letter by letter.
pub(super) fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

/// What comes in, up to a moment as long as nobody knows who it is from.
struct Ear {
    stream: TcpStream,
    until: Option<Instant>,
}

impl Ear {
    /// Lets the other side read why this was the end: with bytes of it unread the system would throw that away.
    fn hangs_up(mut self) {
        self.until = Some(Instant::now() + GOES);
        let _ = self.stream.shutdown(Shutdown::Write);
        let _ = std::io::copy(&mut self.by_ref().take(LEAVES), &mut std::io::sink());
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

impl Read for Ear {
    fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
        if let Some(until) = self.until {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(std::io::ErrorKind::TimedOut.into());
            }
            self.stream.set_read_timeout(Some(left))?;
        }
        self.stream.read(into)
    }
}

/// The number under which others find this computer. Nothing is sent: it only asks which way out the system would take.
fn outward() -> Option<IpAddr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    s.local_addr().ok().map(|a| a.ip()).filter(|a| !a.is_unspecified())
}

/// What a browser or a program asks for.
#[derive(Default)]
struct Asked {
    path: String,
    host: String,
    origin: Option<String>,
    /// A browser says of a page of ours that it asks for something of its own place.
    own: bool,
    upgrade: bool,
    version: String,
    key: String,
}

fn asked(r: &mut impl BufRead) -> Option<Asked> {
    let mut lines = r.take(HEAD).lines();
    let first = lines.next()?.ok()?;
    let mut words = first.split(' ');
    let (Some("GET"), Some(path), Some("HTTP/1.1"), None) = (words.next(), words.next(), words.next(), words.next()) else { return None };
    let mut out = Asked { path: path.into(), ..Asked::default() };
    for line in lines {
        let line = line.ok()?;
        if line.is_empty() {
            return Some(out);
        }
        let (name, value) = line.split_once(':')?;
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "host" => out.host = value.into(),
            "origin" => out.origin = Some(value.into()),
            "sec-fetch-site" => out.own = value == "same-origin",
            "upgrade" => out.upgrade = value.eq_ignore_ascii_case("websocket"),
            "sec-websocket-version" => out.version = value.into(),
            "sec-websocket-key" => out.key = value.into(),
            _ => {}
        }
    }
    None
}

impl House {
    fn enters(&self) -> bool {
        let mut count = self.count.lock().expect("nobody panics with it");
        let room = count.1 < GUESTS;
        count.1 += usize::from(room);
        room
    }

    /// The address as a number and with our port, or `localhost`.
    fn is_ours(&self, host: &str) -> bool {
        host == format!("localhost:{}", self.port) || host.parse().is_ok_and(|a: SocketAddr| a.port() == self.port)
    }

    fn serve(&self, stream: TcpStream) -> std::io::Result<()> {
        stream.set_write_timeout(Some(TAKES))?;
        stream.set_nodelay(true)?;
        let mut r = BufReader::new(Ear { stream: stream.try_clone()?, until: Some(Instant::now() + ASKS) });
        let mut w = stream;
        let a = asked(&mut r);
        if self.answers(&mut w, a.as_ref())? {
            return self.wire(r, w);
        }
        r.into_inner().hangs_up();
        Ok(())
    }

    /// `true`: a wire begins.
    fn answers(&self, w: &mut TcpStream, a: Option<&Asked>) -> std::io::Result<bool> {
        let Some(a) = a else { return refuse(w, "400 Bad Request", "this is no request of a browser") };
        if !self.is_ours(&a.host) {
            return refuse(w, "403 Forbidden", "write the address as `nihilo dev` has printed it");
        }
        // A page that was opened as a file has the origin `null`, and it needs the word like all others.
        if a.origin.as_ref().is_some_and(|o| o != "null" && *o != format!("http://{}", a.host)) {
            return refuse(w, "403 Forbidden", "a page of another place may not come in");
        }
        match a.path.strip_prefix('/').and_then(|p| p.split_once('/')).filter(|(word, _)| same(word, &self.word)).map(|(_, rest)| rest) {
            Some("") => {
                let head = "Content-Type: text/html; charset=utf-8\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n";
                let page = self.page.lock().expect("nobody panics with it").clone();
                answer(w, "200 OK", head, &page.html)?;
                Ok(false)
            }
            Some("module") => {
                let page = self.page.lock().expect("nobody panics with it").clone();
                if page.module.is_empty() {
                    return refuse(w, "404 Not Found", "the page has no simulation of its own, or not yet");
                }
                // A page that was opened as a file asks from outside.
                let head = "Content-Type: application/wasm\r\nAccess-Control-Allow-Origin: null\r\n";
                answer(w, "200 OK", head, &page.module)?;
                Ok(false)
            }
            // For the page on this computer alone. A program that says it is one lies: that is no mistake that happens to somebody.
            Some("hand") if a.own && is_here(w) => {
                answer(w, "200 OK", "Content-Type: text/plain; charset=utf-8\r\n", self.hand.as_bytes())?;
                Ok(false)
            }
            Some("hand") => refuse(w, "403 Forbidden", "only the page on the computer that has the cable may hold the button"),
            Some("wire") if a.upgrade && a.version == "13" && !a.key.is_empty() => {
                let accept = accepts(&a.key);
                let head = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade";
                w.write_all(format!("{head}\r\nSec-WebSocket-Accept: {accept}\r\n\r\n").as_bytes())?;
                Ok(true)
            }
            Some("wire") => refuse(w, "426 Upgrade Required", "here is a WebSocket, version 13"),
            _ => refuse(w, "404 Not Found", "the address is not that of this run; `nihilo dev` prints it"),
        }
    }

    fn wire(&self, mut r: BufReader<Ear>, w: TcpStream) -> std::io::Result<()> {
        let number = {
            let mut count = self.count.lock().expect("nobody panics with it");
            count.0 += 1;
            count.0
        };
        // Whoever only looks says nothing for hours.
        r.get_mut().until = None;
        w.set_read_timeout(None)?;
        let (out, waiting) = sync_channel(WAITING);
        let shared = Arc::new(Mutex::new(w));
        let writer = shared.clone();
        // Whoever is told why they have to go still reads that.
        let leaves = Arc::new(AtomicBool::new(false));
        let left = leaves.clone();
        let large = Arc::new(AtomicUsize::new(0));
        let guest = Guest { out, large: large.clone() };
        std::thread::spawn(move || writes(&writer, &waiting, &left, &large));
        if self.events.send(Event::Came(number, guest)).is_err() {
            return Ok(());
        }
        let mut begun = None;
        let end = loop {
            match next(&mut r, &mut begun, true) {
                Ok(Came::Text(text)) => {
                    if self.events.send(Event::Said(number, text)).is_err() {
                        break Some(1001);
                    }
                }
                Ok(Came::Ping(bytes)) => send(&shared, 10, &bytes)?,
                Ok(Came::Nothing) => {}
                Ok(Came::Close) => break Some(1000),
                Err(End::Wrong(code)) => break Some(code),
                Err(End::Gone) => break None,
            }
        };
        leaves.store(true, Ordering::Release);
        let _ = self.events.send(Event::Left(number));
        if let Some(code) = end {
            let _ = send(&shared, 8, &u16::to_be_bytes(code));
        }
        r.into_inner().hangs_up();
        Ok(())
    }
}

/// Whether the other side is this computer, by whichever of its numbers.
fn is_here(stream: &TcpStream) -> bool {
    let both = (stream.peer_addr(), stream.local_addr());
    matches!(both, (Ok(theirs), Ok(ours)) if theirs.ip().is_loopback() || theirs.ip() == ours.ip())
}

fn answer(w: &mut impl Write, status: &str, head: &str, body: &[u8]) -> std::io::Result<()> {
    let length = body.len();
    let more = "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n";
    let head = format!("HTTP/1.1 {status}\r\n{head}Content-Length: {length}\r\n{more}");
    // In one piece: some take what comes first for all of it.
    w.write_all(&[head.as_bytes(), body].concat())
}

fn refuse(w: &mut impl Write, status: &str, why: &str) -> std::io::Result<bool> {
    answer(w, status, "Content-Type: text/plain; charset=utf-8\r\n", format!("{why}\n").as_bytes())?;
    Ok(false)
}

/// Until nobody wants to say anything any more, or the other side takes nothing. `leaves`: the other half knows that this is the end.
fn writes(to: &Mutex<TcpStream>, waiting: &Receiver<Message>, leaves: &AtomicBool, large: &AtomicUsize) {
    while let Ok(m) = waiting.recv() {
        let done = match m {
            Message::Text(text) => send(to, 1, text.as_bytes()),
            Message::Row(row) => send(to, 2, &row),
            Message::Picture(bytes) => {
                let done = send(to, 2, &bytes);
                large.fetch_sub(1, Ordering::AcqRel);
                done
            }
        };
        if done.is_err() {
            break;
        }
    }
    // The other half wakes up by this. If it is awake it still hears what comes, or the last word would be lost, see [`Ear::hangs_up`].
    if !leaves.load(Ordering::Acquire) {
        let _ = to.lock().expect("nobody panics with it").shutdown(Shutdown::Both);
    }
}

/// One frame, whole, as a server sends it, or as a client does, with a mask.
fn frame(code: u8, bytes: &[u8], mask: Option<[u8; 4]>) -> Vec<u8> {
    let mut frame = vec![0x80 | code];
    let masked = if mask.is_some() { 0x80 } else { 0 };
    match bytes.len() {
        n @ ..126 => frame.push(masked | n as u8),
        n @ ..0x1_0000 => {
            frame.push(masked | 126);
            frame.extend((n as u16).to_be_bytes());
        }
        n => {
            frame.push(masked | 127);
            frame.extend((n as u64).to_be_bytes());
        }
    }
    frame.extend(mask.unwrap_or_default().iter().filter(|_| mask.is_some()));
    frame.extend(bytes.iter().zip(mask.unwrap_or_default().iter().cycle()).map(|(b, m)| b ^ m));
    frame
}

fn send(to: &Mutex<TcpStream>, code: u8, bytes: &[u8]) -> std::io::Result<()> {
    let frame = frame(code, bytes, None);
    to.lock().expect("nobody panics with it").write_all(&frame)
}

#[derive(Debug, PartialEq)]
enum Came {
    Text(String),
    Ping(Vec<u8>),
    Nothing,
    Close,
}

#[derive(Debug, PartialEq)]
enum End {
    Gone,
    /// RFC 6455, 7.4.1
    Wrong(u16),
}

impl From<Error> for End {
    fn from(_: Error) -> End {
        End::Gone
    }
}

/// A guest of somebody's wire, as the second `nihilo dev` in a directory is one.
pub struct Caller {
    r: BufReader<Ear>,
    w: TcpStream,
}

impl Caller {
    /// `at`: as [`Door::wire`] tells it.
    pub fn to(at: &str) -> std::io::Result<Caller> {
        let wrong = || Error::from(std::io::ErrorKind::InvalidData);
        let (host, path) = at.trim().strip_prefix("ws://").and_then(|a| a.split_once('/')).ok_or_else(wrong)?;
        let mut w = TcpStream::connect_timeout(&host.parse().map_err(|_| wrong())?, CALLS)?;
        w.set_nodelay(true)?;
        w.set_write_timeout(Some(TAKES))?;
        let mut r = BufReader::new(Ear { stream: w.try_clone()?, until: Some(Instant::now() + ASKS) });
        let key = base64::encode(&word()?.as_bytes()[..16]);
        let upgrade = "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13";
        w.write_all(format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\n{upgrade}\r\nSec-WebSocket-Key: {key}\r\n\r\n").as_bytes())?;
        let head: Vec<String> =
            (&mut r).take(HEAD).lines().take_while(|l| !l.as_ref().is_ok_and(String::is_empty)).collect::<Result<_, _>>()?;
        let accept = format!("Sec-WebSocket-Accept: {}", accepts(&key));
        if !head.first().is_some_and(|l| l.starts_with("HTTP/1.1 101 ")) || !head.iter().any(|l| l.eq_ignore_ascii_case(&accept)) {
            return Err(wrong());
        }
        // How long an answer takes is known to whoever gives it. If that one ends, so does the wire.
        r.get_mut().until = None;
        r.get_ref().stream.set_read_timeout(None)?;
        Ok(Caller { r, w })
    }

    pub fn says(&mut self, text: &str) -> std::io::Result<()> {
        let mask = word()?.as_bytes().first_chunk().copied();
        self.w.write_all(&frame(1, text.as_bytes(), mask))
    }

    /// The next text. Nothing: there will be none.
    pub fn hears(&mut self) -> Option<String> {
        let mut begun = None;
        loop {
            match next(&mut self.r, &mut begun, false) {
                Ok(Came::Text(text)) => return Some(text),
                Ok(Came::Ping(_) | Came::Nothing) => {}
                Ok(Came::Close) | Err(_) => return None,
            }
        }
    }
}

/// What a server answers to the key of a client.
fn accepts(key: &str) -> String {
    base64::encode(&sha1(format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes()))
}

/// What comes next. A message may come in several frames, and between them others may stand that say something about the
/// wire itself: `begun` has what has come of it.
///
/// `client`: it is a client that sends.
fn next(r: &mut impl Read, begun: &mut Option<Vec<u8>>, client: bool) -> Result<Came, End> {
    loop {
        let mut two = [0; 2];
        r.read_exact(&mut two)?;
        let (last, code, masked) = (two[0] & 0x80 != 0, two[0] & 15, two[1] & 0x80 != 0);
        let mut long = u64::from(two[1] & 127);
        // Nobody has agreed on an extension, and a client masks, but no server (5.1).
        if two[0] & 0x70 != 0 || masked != client || (code >= 8 && (!last || long > 125)) {
            return Err(End::Wrong(1002));
        }
        if long == 126 {
            let mut b = [0; 2];
            r.read_exact(&mut b)?;
            long = u16::from_be_bytes(b).into();
        } else if long == 127 {
            let mut b = [0; 8];
            r.read_exact(&mut b)?;
            long = u64::from_be_bytes(b);
        }
        if long > if client { MESSAGE } else { TOLD } - begun.as_ref().map_or(0, |b| b.len() as u64) {
            return Err(End::Wrong(1009));
        }
        let mut mask = [0; 4];
        if masked {
            r.read_exact(&mut mask)?;
        }
        let mut bytes = vec![0; long as usize];
        r.read_exact(&mut bytes)?;
        bytes.iter_mut().zip(mask.iter().cycle()).for_each(|(b, m)| *b ^= m);
        match (code, begun.as_mut()) {
            (1, None) => *begun = Some(bytes),
            (0, Some(b)) => b.extend(bytes),
            // Rows and pictures only go out.
            (2, None) => return Err(End::Wrong(1003)),
            (8, _) => return Ok(Came::Close),
            (9, _) => return Ok(Came::Ping(bytes)),
            (10, _) => return Ok(Came::Nothing),
            _ => return Err(End::Wrong(1002)),
        }
        if last {
            return String::from_utf8(begun.take().unwrap_or_default()).map(Came::Text).map_err(|_| End::Wrong(1007));
        }
    }
}

/// FIPS 180-4. RFC 6455 wants it, and it guards nothing there.
fn sha1(text: &[u8]) -> [u8; 20] {
    let mut h = [0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0];
    let mut all = text.to_vec();
    all.push(0x80);
    all.resize((text.len() + 9).next_multiple_of(64) - 8, 0);
    all.extend((text.len() as u64 * 8).to_be_bytes());
    for block in all.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (w, b) in w.iter_mut().zip(block.as_chunks::<4>().0) {
            *w = u32::from_be_bytes(*b);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, w) in w.iter().enumerate() {
            let (f, k) = match i / 20 {
                0 => (b & c | !b & d, 0x5a82_7999),
                1 => (b ^ c ^ d, 0x6ed9_eba1),
                2 => (b & c | b & d | c & d, 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6u32),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*w);
            (a, b, c, d, e) = (t, a, b.rotate_left(30), c, d);
        }
        for (h, x) in h.iter_mut().zip([a, b, c, d, e]) {
            *h = h.wrapping_add(x);
        }
    }
    let mut out = [0; 20];
    out.as_chunks_mut::<4>().0.iter_mut().zip(h).for_each(|(o, h)| *o = h.to_be_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::super::Served;
    use super::*;

    const SUMS: [(usize, &str); 7] = [
        (55, "c1c8bbdc22796e28c0e15163d20899b65621d65a"),
        (56, "c2db330f6083854c99d4b5bfb6e8f29f201be699"),
        (63, "03f09f5b158a7a8cdad920bddc29b81c18a551f5"),
        (64, "0098ba824b5c16427bd7a1122a5a442a25ec644d"),
        (65, "11655326c708d70319be2610e8a57d9a5b959d3b"),
        (119, "ee971065aaa017e0632a8ca6c77bb3bf8b1dfc56"),
        (120, "f34c1488385346a55709ba056ddd08280dd4c6d6"),
    ];

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The examples of FIPS 180-4, and lengths around the end of a block against what `sha1sum` of coreutils says.
    #[test]
    fn a_hash() {
        assert_eq!(hex(&sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        let two = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(hex(&sha1(two)), "84983e441c3bd26ebaae4aa1f95129e5e54670f1");
        for (n, sum) in SUMS {
            assert_eq!(hex(&sha1(&vec![b'a'; n])), sum, "{n}");
        }
    }

    /// The simulation that the page of a machine has, for a page that was opened as a file as well
    #[test]
    fn a_module_is_served() {
        let (events, _heard) = std::sync::mpsc::channel();
        let page = Page::default();
        let door = Door::open(false, 0, page.clone(), events).unwrap();
        let asks = |word: &str| {
            let mut s = TcpStream::connect(door.at).unwrap();
            write!(s, "GET /{word}/module HTTP/1.1\r\nHost: {}\r\nOrigin: null\r\n\r\n", door.at).unwrap();
            let mut said = Vec::new();
            s.read_to_end(&mut said).unwrap();
            said
        };
        assert!(asks(&door.word).starts_with(b"HTTP/1.1 404 "));
        *page.lock().unwrap() = Arc::new(Served { module: b"\0asm and more".to_vec(), ..Default::default() });
        let said = asks(&door.word);
        let head = String::from_utf8_lossy(&said);
        assert!(said.starts_with(b"HTTP/1.1 200 OK\r\n") && said.ends_with(b"\r\n\r\n\0asm and more"), "{head}");
        assert!(head.contains("Content-Type: application/wasm\r\n") && head.contains("Access-Control-Allow-Origin: null\r\n"), "{head}");
        assert!(asks(&"0".repeat(32)).starts_with(b"HTTP/1.1 404 "));
    }

    fn all(bytes: &[u8]) -> Vec<Result<Came, End>> {
        let (mut r, mut begun, mut out) = (bytes, None, Vec::new());
        loop {
            out.push(next(&mut r, &mut begun, true));
            if out.last().unwrap().is_err() {
                return out;
            }
        }
    }

    /// RFC 6455, 5.7
    #[test]
    fn frames() {
        let hello = [0x81, 0x85, 0x37, 0xfa, 0x21, 0x3d, 0x7f, 0x9f, 0x4d, 0x51, 0x58];
        assert_eq!(all(&hello), [Ok(Came::Text("Hello".into())), Err(End::Gone)]);
        // In two pieces, with a ping between them
        let masked = |first: u8, text: &str| [&[first, 0x80 | text.len() as u8, 0, 0, 0, 0], text.as_bytes()].concat();
        let pieces = [masked(1, "Hel"), masked(0x89, "?"), masked(0x80, "lo"), masked(0x88, "")].concat();
        let (hello, ping) = (Came::Text("Hello".into()), Came::Ping(b"?".to_vec()));
        assert_eq!(all(&pieces), [Ok(ping), Ok(hello), Ok(Came::Close), Err(End::Gone)]);
        let wrong = |bytes: &[u8]| all(bytes).pop().unwrap().unwrap_err();
        assert_eq!(wrong(&[0x81, 5, b'H', b'e', b'l', b'l', b'o']), End::Wrong(1002), "without a mask");
        assert_eq!(wrong(&masked(0xc1, "x")), End::Wrong(1002), "with an extension");
        assert_eq!(wrong(&masked(0x80, "x")), End::Wrong(1002), "goes on with nothing");
        assert_eq!(wrong(&[masked(1, "x"), masked(0x81, "y")].concat()), End::Wrong(1002), "a second one within the first");
        assert_eq!(wrong(&masked(0x82, "x")), End::Wrong(1003), "numbers");
        assert_eq!(wrong(&[0x81, 0x81, 0, 0, 0, 0, 0xff]), End::Wrong(1007), "no text");
        assert_eq!(wrong(&[0x81, 0xff, 0, 0, 0, 0, 0, 0x10, 0, 1]), End::Wrong(1009), "a byte too long");
        assert_eq!(wrong(&[0x81, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff]), End::Wrong(1009));
    }

    /// RFC 6455, 1.3 and 5.7
    #[test]
    fn a_client() {
        assert_eq!(accepts("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
        assert_eq!(frame(1, b"Hello", None), [0x81, 5, 0x48, 0x65, 0x6c, 0x6c, 0x6f]);
        let masked = [0x81, 0x85, 0x37, 0xfa, 0x21, 0x3d, 0x7f, 0x9f, 0x4d, 0x51, 0x58];
        assert_eq!(frame(1, b"Hello", Some([0x37, 0xfa, 0x21, 0x3d])), masked);
        assert_eq!(next(&mut &frame(1, b"Hello", None)[..], &mut None, false), Ok(Came::Text("Hello".into())));
        assert_eq!(next(&mut &masked[..], &mut None, false), Err(End::Wrong(1002)), "a server does not mask");
    }

    #[test]
    fn words_differ() {
        let words = [word().unwrap(), word().unwrap()];
        assert!(words[0].len() == 32 && words[0] != words[1] && same(&words[0], &words[0]) && !same(&words[0], &words[1]));
    }
}
