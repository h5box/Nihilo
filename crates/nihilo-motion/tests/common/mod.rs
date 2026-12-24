//! The engine as a program of its own, and MuJoCo beside it.
#![allow(dead_code)]

use nihilo_motion::*;
use nihilo_native::cc::{Cc, HOST_FLAGS, Key};
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn run(program: &Path, args: &[&str], input: &str) -> String {
    let mut child = Command::new(program).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let out = std::thread::scope(|s| {
        s.spawn(move || stdin.write_all(input.as_bytes()));
        child.wait_with_output().unwrap()
    });
    assert!(out.status.success(), "{}: {}", program.display(), String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// The engine with one machine in it.
pub struct Engine(PathBuf);

impl Engine {
    pub fn new(b: &Bodies) -> Engine {
        Engine::with(b, &[])
    }
    /// With acts of a scenario, that `play` in the script plays.
    pub fn with(b: &Bodies, acts: &[machine::Act]) -> Engine {
        let (cc, sources, flags) = Engine::files(b, acts);
        let units: Vec<_> = sources.into_iter().map(|f| (f, flags.clone())).collect();
        let built = cc.objects(&units, Key::Path).unwrap_or_else(|d| panic!("{d:#?}"));
        let warnings: Vec<_> = built.iter().flat_map(|b| &b.warnings.0).collect();
        assert!(warnings.is_empty(), "{warnings:#?}");
        let objects: Vec<PathBuf> = built.into_iter().map(|b| b.path).collect();
        Engine(cc.link(&objects, &["-O2", "-fuse-ld=lld", "-lm"], "exe").unwrap_or_else(|d| panic!("{d:#?}")))
    }
    /// Under gcc's sanitizers; `None` if there are none.
    pub fn sanitized(b: &Bodies) -> Option<Engine> {
        let (_, sources, flags) = Engine::files(b, &[]);
        let exe = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("sanitized-{}", std::process::id()));
        let sanitize = ["-fsanitize=address,undefined", "-fno-sanitize-recover=all", "-g", "-O1"];
        let out = Command::new("gcc").args(flags).args(sanitize).args(sources).args(["-lm", "-o"]).arg(&exe).output().ok()?;
        let said = String::from_utf8_lossy(&out.stderr);
        if said.contains("asan") {
            return None;
        }
        assert!(out.status.success() && said.is_empty(), "{said}");
        Some(Engine(exe))
    }
    fn files(b: &Bodies, acts: &[machine::Act]) -> (Cc, [PathBuf; 6], Vec<String>) {
        let said = b.check();
        assert!(said.0.is_empty(), "{said:?}");
        let cache = std::env::var_os("NIHILO_CACHE").map_or(Path::new(env!("CARGO_TARGET_TMPDIR")).join("cache"), PathBuf::from);
        let cc = Cc::new(&cache).unwrap();
        let mut files: Vec<(&str, String)> = ENGINE.iter().chain(machine::ACTS).map(|(n, t)| (*n, t.to_string())).collect();
        files.push(("nh_math.h", include_str!("../../../nihilo-native/rt/nh_math.h").into()));
        files.push(("nh_math.c", include_str!("../../../nihilo-native/rt/nh_math.c").into()));
        files.push(("bench.c", include_str!("bench.c").into()));
        let common = cc.directory(files).unwrap();
        let own = cc.directory([("machine.c", b.table("machine")), ("acts.c", machine::acts_table(acts, "acts"))]).unwrap();
        let flags = HOST_FLAGS.iter().map(|f| f.to_string()).chain([format!("-I{}", common.display())]).collect();
        let [bodies, math, acts, bench] = ["nh_bodies.c", "nh_math.c", "nh_acts.c", "bench.c"].map(|f| common.join(f));
        let sources = [bodies, math, acts, bench, own.join("machine.c"), own.join("acts.c")];
        (cc, sources, flags)
    }
    /// One list of numbers per question in the script.
    pub fn play(&self, script: &str) -> Vec<Vec<f64>> {
        run(&self.0, &[], script).lines().map(|l| l.split_whitespace().map(|x| x.parse().unwrap()).collect()).collect()
    }
}

/// `None` if MuJoCo is not installed; says so.
pub fn referee(xml: &str, ask: Value) -> Option<Vec<Value>> {
    Some(referees(&[(xml.into(), ask)])?.remove(0))
}

/// Several robots, each with its questions.
pub fn referees(robots: &[(String, Value)]) -> Option<Vec<Vec<Value>>> {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    let there = Command::new(&python).args(["-c", "import mujoco"]).output().is_ok_and(|o| o.status.success());
    if !there {
        println!("not compared: `{python}` has no mujoco (NIHILO_PYTHON names another interpreter)");
        return None;
    }
    let input = json!(robots.iter().map(|(xml, ask)| json!({"xml": xml, "ask": ask})).collect::<Vec<_>>()).to_string();
    let out = run(Path::new(&python), &["-c", include_str!("referee.py")], &input);
    Some(serde_json::from_str(&out).unwrap())
}

pub fn floats(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}

pub fn read(xml: &str) -> Bodies {
    let (b, said) = mjcf::read("robot.xml", xml);
    b.unwrap_or_else(|| panic!("{said:#?}\n{xml}"))
}

/// Splitmix64.
pub struct Random(pub u64);

impl Random {
    pub fn bits(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn range(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * (self.bits() >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn pick(&mut self, count: usize) -> usize {
        (self.bits() % count as u64) as usize
    }
    pub fn three(&mut self, r: f64) -> [f64; 3] {
        std::array::from_fn(|_| self.range(-r, r))
    }
    pub fn turn(&mut self) -> Turn {
        Turn::new(std::array::from_fn(|_| self.range(-1.0, 1.0))).unwrap()
    }
}

/// A state of all joints: for the engine as a script, for MuJoCo as qpos, qvel and qfrc_applied.
pub struct State {
    pub script: String,
    pub qpos: Vec<f64>,
    pub qvel: Vec<f64>,
    pub torque: Vec<f64>,
}

pub fn random_state(b: &Bodies, r: &mut Random, speed: f64) -> State {
    let mut s = State { script: "start\n".into(), qpos: Vec::new(), qvel: Vec::new(), torque: Vec::new() };
    for (i, l) in b.links.iter().enumerate() {
        match &l.joint {
            Joint::Fixed => {}
            Joint::Free => {
                let (at, turn, v, w) = (r.three(2.0), r.turn(), r.three(speed), r.three(speed));
                s.qpos.extend(at.iter().chain(&turn.0));
                s.qvel.extend(v.iter().chain(&w));
                s.torque.extend([0.0; 6]);
                let all: Vec<String> = at.iter().chain(&turn.0).chain(&v).chain(&w).map(f64::to_string).collect();
                let _ = writeln!(s.script, "free {i} {}", all.join(" "));
            }
            Joint::Hinge(a) | Joint::Slide(a) => {
                let way = if matches!(l.joint, Joint::Hinge(_)) { 3.0 } else { 0.3 };
                let (q, v, t) = (r.range(-way, way), r.range(-speed, speed), r.range(-1.0, 1.0));
                s.qpos.push(q);
                s.qvel.push(v);
                let ratio = a.motor.as_ref().map(|m| m.ratio);
                s.torque.push(if ratio.is_some() { t } else { 0.0 });
                let _ = writeln!(s.script, "place {i} {q} {v}");
                if let Some(ratio) = ratio {
                    let _ = writeln!(s.script, "motor {i} {}", t / ratio);
                }
            }
        }
    }
    s
}

pub const DEGREE: f64 = std::f64::consts::PI / 180.0;
