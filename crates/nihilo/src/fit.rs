//! `nihilo fit`

use crate::{Context, Done, Outcome};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Diag, Diags};
use nihilo_motion::identify::{Known, REPLAY, Record, Shown, identify};
use nihilo_motion::reduced::REDUCED;
use nihilo_motion::{Bodies, ENGINE, MATH, mjcf, urdf};
use nihilo_native::Host;
use nihilo_native::cc::{Cc, Key};
use serde_json::json;
use std::fmt::Write as _;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Fit {
    /// Description of the robot, MJCF or URDF: its links with their masses, and its joints
    robot: PathBuf,
    /// What it did: a CSV table with `time` in seconds, and `<joint>.command` and `<joint>.angle` of every joint in radians, or `<joint>.command_deg` and `<joint>.angle_deg`; `<joint>.volts` and `<joint>.amps` of the motors too, if they are known
    record: PathBuf,
    /// Write the robot with what was found to this new file: URDF if it ends with .urdf, else MJCF
    #[arg(long, short, value_name = "FILE")]
    #[serde(default)]
    out: Option<PathBuf>,
}

fn is_urdf(path: &Path) -> bool {
    path.extension().is_some_and(|x| x.eq_ignore_ascii_case("urdf"))
}

impl Fit {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let read = |path: &Path| {
            let at = ctx.dir.join(path);
            std::fs::read_to_string(&at).map_err(|e| Diag::error("T001", format!("cannot read {}: {e}", at.display())))
        };
        let (robot, record) = (read(&self.robot)?, read(&self.record)?);
        let out = self.out.as_ref().map(|o| ctx.dir.join(o));
        if let Some(out) = out.as_ref().filter(|o| o.exists()) {
            let d = Diag::error("T001", format!("{} is there already", out.display())).help("name a new file");
            return Err(d.into());
        }
        let name = self.robot.display().to_string();
        let (bodies, mut diags) = if is_urdf(&self.robot) { urdf::read(&name, &robot) } else { mjcf::read(&name, &robot) };
        let Some(bodies) = bodies else { return Err(diags) };
        diags.extend(bodies.check());
        if diags.has_errors() {
            return Err(diags);
        }
        let record = Record::from_csv(&self.record.display().to_string(), &record)?;
        ctx.watch().say("playing the record to the robot with other joints until they agree");
        let cache = std::env::var_os("NIHILO_CACHE").map(PathBuf::from);
        let cache = cache.or_else(|| Some(ctx.project().ok()?.build_dir().join("cache")));
        let program = program(&bodies, &cache.unwrap_or_else(|| std::env::temp_dir().join("nihilo")))?;
        let found = identify(&bodies, &record, &|question| play(&program, question, &ctx.cancel));
        if ctx.cancelled() {
            return Err(Diag::error("T011", "interrupted").into());
        }
        let (joints, said) = found?;
        diags.extend(said);
        let mut text = table(&joints);
        if let Some(out) = &out {
            let better = bodies.shown(&joints);
            let (written, said) = if is_urdf(out) { urdf::write(&better) } else { mjcf::write(&better) };
            diags.extend(said);
            nihilo_lang::replace_file(out, written).map_err(|e| Diag::error("T001", format!("cannot write {}: {e}", out.display())))?;
            let _ = writeln!(text, "\nThe robot with these joints: {}", out.display());
        }
        let result = json!({ "joints": joints, "seconds": record.time.last().zip(record.time.first()).map(|(b, a)| b - a), "out": out.as_deref().map(crate::answered) });
        Ok(Outcome { diags, text, result, ..Outcome::default() })
    }
}

/// The robot with the program that plays records to it.
fn program(b: &Bodies, cache: &Path) -> Result<PathBuf, Diags> {
    let cc = Cc::shared(cache)?;
    let files = ENGINE.iter().chain(MATH).chain(REDUCED).chain([&REPLAY]).map(|(name, text)| (*name, text.to_string()));
    let at = cc.directory(files.chain([("machine.c", b.table("machine"))]))?;
    let host = Host::here();
    let flags = host.flags(&cc)?;
    let units = ["nh_bodies.c", "nh_math.c", "nh_reduced.c", "replay.c", "machine.c"].map(|f| (at.join(f), flags.clone()));
    let objects: Vec<PathBuf> = cc.objects(&units, Key::Path)?.into_iter().map(|b| b.path).collect();
    host.link(&cc, &objects)
}

/// `None` if it failed or nobody waits any more.
pub fn play(program: &Path, question: &[u8], cancel: &AtomicBool) -> Option<Vec<u8>> {
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let mut child = Command::new(program).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let (mut stdin, mut stdout) = (child.stdin.take()?, child.stdout.take()?);
    std::thread::scope(|s| {
        s.spawn(move || stdin.write_all(question));
        let answer = s.spawn(move || {
            let mut all = Vec::new();
            stdout.read_to_end(&mut all).map(|_| all)
        });
        while !answer.is_finished() {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let fine = child.wait().is_ok_and(|s| s.success());
        answer.join().ok()?.ok().filter(|_| fine)
    })
}

fn table(joints: &[Shown]) -> String {
    let mut out = String::new();
    // As many digits as the uncertainty leaves: two of its own.
    let show = |k: Known, by: f64| {
        let (value, sigma) = (k.value * by, k.sigma * by);
        let digits = if sigma > 0.0 { (1.0 - sigma.log10_().floor()).clamp(0.0, 9.0) as usize } else { 4 };
        format!("{value:.digits$} +- {sigma:.digits$}")
    };
    for j in joints {
        let _ = writeln!(out, "{}: {:.3} deg between record and replay (root mean square)", j.joint, j.apart.to_degrees());
        let mut line = |what: &str, value: String, unit: &str| {
            let _ = writeln!(out, "  {what:<13}{value} {unit}");
        };
        line("stiffness", show(j.kp, 1.0), "Nm/rad");
        line("damping", show(j.damping, 1.0), "Nms/rad");
        line("friction", show(j.friction, 1.0), "Nm");
        line("rotor", show(j.rotor, 1.0), "kg m2 at the joint");
        line("delay", show(j.delay, 1e3), "ms");
        if let (Some(r), Some(k)) = (j.ohms, j.constant) {
            line("resistance", show(r, 1.0), "ohm");
            line("constant", show(k, 1.0), "Nm/A at the joint");
        }
        line("gear loses", j.loss.map_or("nothing that is seen".into(), |k| show(k, 100.0)), if j.loss.is_some() { "%" } else { "" });
        for (what, limit, unit) in
            [("speed", j.rate, "rad/s"), ("acceleration", j.change, "rad/s2"), ("torque", j.most, "Nm of the loop at rest")]
        {
            line(what, limit.map_or("no limit seen".into(), |k| show(k, 1.0)), if limit.is_some() { unit } else { "" });
        }
    }
    out.push_str("Of a slide read N and m. The uncertainty is one standard deviation, from the scatter of the record alone.\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(dir: &Path, robot: &str, record: &str, out: Option<&str>) -> Done {
        let fit = Fit { robot: robot.into(), record: record.into(), out: out.map(PathBuf::from) };
        let mut quiet = |_: &str| {};
        fit.run(&mut Context { dir: dir.into(), progress: &mut quiet, cancel: Default::default() })
    }

    /// A pendulum of 1 kg at 0.3 m with a motor whose driver gives volts in proportion to the way that is left, moved by
    /// explicit small steps written down here, no program of ours.
    fn pendulum(gain: f64, ohms: f64, constant: f64, damping: f64, friction: f64) -> String {
        let (h, inertia) = (1e-5, 0.09 + 0.002 + 0.01);
        let order = |t: f64| {
            if t < 0.5 {
                0.0
            } else if t % 3.0 < 1.5 {
                0.6 * (2.0 * t).sin_()
            } else {
                ((t * 1.7) as i64 % 3 - 1) as f64 * 0.5
            }
        };
        let (mut angle, mut speed, mut text) =
            (0f64, 0f64, String::from("time,swing.command_deg,swing.angle_deg,swing.volts,swing.amps\n"));
        let mut command = 0f64;
        for i in 0..1_200_001u64 {
            let t = i as f64 * h;
            if i % 1000 == 0 {
                command = order(t);
            }
            let volts = gain * (command - angle);
            let amps = (volts - constant * speed) / ohms;
            if i % 1000 == 0 {
                let _ = writeln!(text, "{t:.3},{:.5},{:.4},{volts:.3},{amps:.3}", command.to_degrees(), angle.to_degrees());
            }
            // It hangs down at 0.
            let torque = constant * amps - damping * speed - 9.81 * 0.3 * angle.sin_();
            let next = speed + h * torque / inertia;
            let rub = h * friction / inertia;
            speed = if next.abs() <= rub { 0.0 } else { next - rub * next.signum() };
            angle += h * speed;
        }
        text
    }

    #[test]
    fn a_pendulum_from_its_record() {
        let dir = std::env::temp_dir().join(format!("nihilo-fit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let robot = r#"<mujoco><option gravity="0 0 -9.81"/><worldbody><body name="bob"><joint name="swing" axis="0 1 0"/>
            <inertial pos="0 0 -.3" mass="1" diaginertia=".002 .002 .002"/></body></worldbody></mujoco>"#;
        std::fs::write(dir.join("robot.xml"), robot).unwrap();
        std::fs::write(dir.join("run.csv"), pendulum(50.0, 3.0, 1.5, 0.45, 0.15)).unwrap();
        let done = run(&dir, "robot.xml", "run.csv", Some("fitted.xml")).unwrap_or_else(|d| panic!("{d:#?}"));
        assert!(done.ok(), "{}", done.render());
        let j = &done.result["joints"][0];
        // 1.5 * 50 / 3 and 0.45 + 1.5 * 1.5 / 3.
        for (what, truth, share) in [
            ("ohms", 3.0, 0.01),
            ("constant", 1.5, 0.01),
            ("kp", 25.0, 0.01),
            ("damping", 1.2, 0.02),
            ("friction", 0.15, 0.05),
            ("rotor", 0.01, 0.1),
        ] {
            let found = j[what]["value"].as_f64().unwrap();
            assert!((found / truth - 1.0).abs() < share, "{what} {found} instead of {truth}\n{}", done.text);
        }
        assert!(j["rate"].is_null() && j["change"].is_null() && done.text.contains("no limit seen"), "{}", done.text);

        // What was written is a robot with that servo.
        let (again, _) = mjcf::read("fitted.xml", &std::fs::read_to_string(dir.join("fitted.xml")).unwrap());
        let servo = again.unwrap().axes().next().unwrap().1.motor.clone().unwrap().servo.unwrap();
        assert!((servo.kp - j["kp"]["value"].as_f64().unwrap()).abs() < 1e-3 * servo.kp);

        let code = |d: Done| d.map(|_| ()).unwrap_err().0.remove(0).code;
        assert_eq!(code(run(&dir, "robot.xml", "run.csv", Some("fitted.xml"))), "T001");
        assert_eq!(code(run(&dir, "nothing.xml", "run.csv", None)), "T001");
        assert_eq!(code(run(&dir, "robot.xml", "robot.xml", None)), "B007");
        assert_eq!(code(run(&dir, "run.csv", "run.csv", None)), "B001");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
