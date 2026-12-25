//! Bodies put together, and what OpenCASCADE says about the room they share.
#![allow(dead_code)] // no test needs all of it

pub mod skin;

use nihilo_ir::gear::{Cycloid, GearPart};
use nihilo_ir::solid::{Form, Loop, Outline, Pose, SolidSpec};
use nihilo_lang::{Compiled, Project, compile};
use nihilo_solid::{Solid, build};
use serde_json::{Value, json};
use std::f64::consts::TAU;
use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const DEVICE: &str = "device Lamp {\nnet V 3.3V\nnet GND ground\nV -- r: Res(1k) -- GND\n}\n";

pub fn compiled(text: &str) -> Compiled {
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), format!("{text}\n{DEVICE}"));
    let c = compile(&project);
    assert!(!c.diags.has_errors(), "{:#?}", c.diags.0);
    c
}

pub fn pin(name: &str, across: f64, length: f64) -> Solid {
    let form = Form::Cylinder { radius: across / 2.0, height: length };
    build(&SolidSpec::new(name, "").add("pin", form, &[Pose::default()])).unwrap()
}

/// A bearing, a hair smaller than the seat it is pressed into and wider than what goes through.
pub fn bearing(name: &str, [bore, outer, width]: [f64; 3]) -> Solid {
    let outline = Outline { outer: Loop::circle([0.0; 2], outer / 2.0 - 5e-4), holes: vec![Loop::circle([0.0; 2], bore / 2.0 + 5e-4)] };
    build(&SolidSpec::new(name, "").add("rings", Form::Prism { outline, height: width }, &[Pose::default()])).unwrap()
}

/// Whether all assemblies of the source go together, with the last of them.
pub fn assembled(c: &Compiled) -> nihilo_solid::Assembled {
    all_assembled(c).pop().unwrap()
}

pub fn all_assembled(c: &Compiled) -> Vec<nihilo_solid::Assembled> {
    let solids: Vec<_> = c.solids.iter().map(|s| (s, build(s).unwrap())).collect();
    let parts: Vec<_> = solids.iter().map(|(a, b)| (*a, b)).collect();
    let (all, diags) = nihilo_solid::assemble(&c.assemblies, &parts, Vec::new());
    assert!(diags.0.is_empty(), "{:#?}", diags.0);
    assert_eq!(all.len(), c.assemblies.len());
    all
}

pub fn inverse(p: &Pose) -> Pose {
    let [w, x, y, z] = p.quat;
    let back = Pose { at_mm: [0.0; 3], quat: [w, -x, -y, -z] };
    Pose { at_mm: back.direction(p.at_mm.map(|v| -v)), ..back }
}

pub fn about_z(radians: f64) -> Pose {
    Pose::default().turned([0.0, 0.0, 1.0], radians.to_degrees())
}

/// One of so many places on a circle, the first of them turned by `start` radians.
pub fn on_ring(count: u32, across: f64, i: u32, start: f64, z: f64) -> Pose {
    let (s, c) = (start + TAU * f64::from(i) / f64::from(count)).sin_cos();
    Pose::at(across / 2.0 * c, across / 2.0 * s, z)
}

/// The solid that is this part of the gear, and how it stands in the axes of the gear when the crank
/// has turned.
pub fn geared(c: &Compiled, part: GearPart, then: &Pose) -> (String, Pose) {
    let mut all = c.solids.iter().flat_map(|s| s.geared.iter().map(move |x| (s, x)));
    let (solid, own) = all.find(|(_, x)| x.part == part).unwrap();
    (solid.name.clone(), inverse(&own.pose).then(then))
}

/// The output upside down above the discs, turned with them.
pub fn output(g: &Cycloid, crank: f64) -> Pose {
    let over = Pose::default().turned([1.0, 0.0, 0.0], 180.0).then(&Pose::at(0.0, 0.0, g.depth_mm()));
    over.then(&about_z(-crank / f64::from(g.lobes)))
}

/// Files of solids, which go away with it.
pub struct Bodies(PathBuf);

impl Drop for Bodies {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Bodies {
    pub fn new(name: &str) -> Bodies {
        let dir = std::env::temp_dir().join(format!("nihilo-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Bodies(dir)
    }

    pub fn put(&self, s: &Solid) {
        std::fs::write(self.0.join(&s.name), s.step().unwrap()).unwrap();
    }

    pub fn at(&self, name: &str, p: &Pose) -> Value {
        let file = self.0.join(name);
        assert!(file.exists(), "{name}");
        let m = p.matrix();
        let rows = [0, 1, 2].map(|i| [m[i][0], m[i][1], m[i][2], p.at_mm[i]]);
        json!([file, rows])
    }
}

/// Cubic millimetres that each pair shares; nothing where the referee is not installed.
pub fn shared(pairs: &[Value]) -> Option<Vec<f64>> {
    let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
    // Four at a time: each pair stands for itself.
    let run = |some: &[Value]| {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/overlap.py");
        let mut p = Command::new(&python).arg(script).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
        // Without the program it goes away before it has read this.
        let _ = p.stdin.take().unwrap().write_all(Value::from(some).to_string().as_bytes());
        let out = String::from_utf8(p.wait_with_output().unwrap().stdout).unwrap();
        (out.trim() != "missing").then(|| serde_json::from_str::<Vec<Option<f64>>>(&out).unwrap_or_else(|e| panic!("{e}: {out}")))
    };
    let found: Option<Vec<Vec<_>>> = std::thread::scope(|s| {
        let all: Vec<_> = pairs.chunks(pairs.len().div_ceil(4)).map(|c| s.spawn(move || run(c))).collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    if found.is_none() {
        eprintln!("skipped: no Python with cadquery-ocp (set NIHILO_PYTHON)");
    }
    Some(found?.concat().into_iter().map(|v| v.expect("two bodies can be compared")).collect())
}
