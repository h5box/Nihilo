//! What others make of a board: KiCad checks it, Freerouting routes the same placement.

use crate::referee;
use nihilo_ir::{Design, Layout, Placement};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const PYTHON: &str = "/usr/bin/python3";

/// What a router made of a placement.
#[derive(Clone, Debug, Default)]
pub struct Verdict {
    /// Connections that KiCad misses.
    pub open: usize,
    /// Its other findings about copper and holes, without those that the bare board has.
    pub faults: usize,
    pub track_mm: f64,
    /// Those that only lead into the ground do not count.
    pub vias: usize,
    pub seconds: f64,
}

impl Verdict {
    pub fn is_finished(&self) -> bool {
        self.open == 0 && self.faults == 0
    }
    pub fn json(&self) -> Value {
        json!({ "open": self.open, "faults": self.faults, "track_mm": self.track_mm, "vias": self.vias, "seconds": self.seconds })
    }
    pub fn read(v: &Value) -> Option<Verdict> {
        let count = |k: &str| Some(v[k].as_u64()? as usize);
        Some(Verdict {
            open: count("open")?,
            faults: count("faults")?,
            track_mm: v["track_mm"].as_f64()?,
            vias: count("vias")?,
            seconds: v["seconds"].as_f64()?,
        })
    }
}

/// Runs a script of this directory. Its output, or why there is none.
pub fn script(name: &str, args: &[&str]) -> Result<String, String> {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/bench").join(name);
    let out = Command::new(PYTHON).arg(script).args(args).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr).into_owned();
        return Err(format!("{name}: {}", said.lines().last().unwrap_or("no reason given")));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Writes a layout as a KiCad project below `dir`. The path of its board.
pub fn export(d: &Design, l: &Layout, dir: &Path) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let files = nihilo_fab::kicad_project(d, l);
    for (name, bytes) in &files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    dir.join(&files.iter().find(|f| f.0.ends_with(".kicad_pcb")).unwrap().0)
}

/// The number of open connections and of faults in the copper of every board.
pub fn kicad(boards: &[PathBuf], scratch: &Path) -> Vec<(usize, usize)> {
    /// Findings about ink, courtyards and libraries are not about routing.
    const ASIDE: [&str; 6] = ["silk", "courtyard", "lib_", "text", "footprint", "malformed_courtyard"];
    let list = scratch.join("boards.txt");
    std::fs::write(&list, boards.iter().map(|b| format!("{}\n", b.display())).collect::<String>()).unwrap();
    let found = referee::script("check.py", &[&list]);
    let count = |board: &Value| {
        let kinds: Vec<&str> = board.as_array().unwrap().iter().map(|f| f[0].as_str().unwrap()).collect();
        let open = kinds.iter().filter(|k| **k == "unconnected_items").count();
        let aside = kinds.iter().filter(|k| ASIDE.iter().any(|a| k.starts_with(a))).count();
        (open, kinds.len() - open - aside)
    };
    found.as_array().unwrap().iter().map(count).collect()
}

/// The command that starts Freerouting, without arguments: `FREEROUTING`, for example
/// `java -jar freerouting.jar`. It stays offline and tells nobody about the board.
pub fn freerouting() -> Option<String> {
    std::env::var("FREEROUTING").ok().filter(|s| !s.is_empty())
}

/// Lets Freerouting connect a placement. What it made is kept in `dir` and not made again
/// as long as the board is the same. `Err` if it came to no end in time.
pub fn freeroute(command: &str, d: &Design, placements: &[Placement], dir: &Path, limit: Duration) -> Result<Verdict, String> {
    let bare = Layout { placements: placements.to_vec(), ..Layout::default() };
    let same = dir.join("asked.json");
    let asked = serde_json::to_string(&(&bare, &d.board, &d.nets)).unwrap();
    let kept = dir.join("verdict.json");
    if std::fs::read_to_string(&same).is_ok_and(|s| s == asked)
        && let Some(v) = std::fs::read_to_string(&kept).ok().and_then(|s| Verdict::read(&serde_json::from_str(&s).ok()?))
    {
        return Ok(v);
    }
    let _ = std::fs::remove_dir_all(dir);
    let board = export(d, &bare, dir);
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let (board, dsn, ses, routed) = (board.to_str().unwrap(), path("board.dsn"), path("board.ses"), path("routed.kicad_pcb"));
    let rules = board.replace(".kicad_pcb", ".kicad_pro");
    let mut boards = vec![export(d, &bare, &dir.join("bare"))];
    script("freeroute.py", &["ask", board, &d.nets[d.ground].name, &dsn])?;
    let started = Instant::now();
    // With the rules and areas that a Specctra file cannot hold.
    let design = format!("{dsn}+{rules}+{board}");
    let mut words = command.split_whitespace();
    let mut run = Command::new(words.next().ok_or("FREEROUTING is empty")?);
    run.args(words).args(["-de", &design, "-do", &ses, "--gui.enabled=false", "--feature_flags.offline_mode=true"]);
    // It needs no network, so it gets no way into one.
    for proxy in ["JAVA_TOOL_OPTIONS", "http_proxy", "https_proxy", "HTTP_PROXY", "HTTPS_PROXY"] {
        run.env_remove(proxy);
    }
    let log = std::fs::File::create(dir.join("log.txt")).unwrap();
    let mut child = run.stdout(log.try_clone().unwrap()).stderr(log).stdin(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    while child.try_wait().map_err(|e| e.to_string())?.is_none() {
        if started.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("no end after {} s", limit.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let seconds = started.elapsed().as_secs_f64();
    let drawn: Value = serde_json::from_str(&script("freeroute.py", &["answer", board, &ses, &routed])?).map_err(|e| e.to_string())?;
    // The rules belong to a board by its name.
    std::fs::copy(&rules, path("routed.kicad_pro")).map_err(|e| e.to_string())?;
    boards.push(PathBuf::from(routed));
    let found = kicad(&boards, dir);
    let v = Verdict {
        open: found[1].0,
        faults: found[1].1.saturating_sub(found[0].1),
        track_mm: drawn["track_mm"].as_f64().unwrap_or(0.0),
        vias: drawn["vias"].as_u64().unwrap_or(0) as usize,
        seconds,
    };
    std::fs::write(kept, v.json().to_string()).unwrap();
    std::fs::write(same, asked).unwrap();
    Ok(v)
}
