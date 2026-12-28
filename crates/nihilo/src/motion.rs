//! `nihilo motion`: the bodies of a machine.

use crate::play::play;
use crate::weighed::compile_machine;
use crate::{Context, Done, Outcome, fail};
use nihilo_ir::{Diag, Diags, Unit, format_si};
use nihilo_lang::Found;
use nihilo_motion::machine::{Moving, rotor};
use nihilo_motion::{Joint, mjcf, urdf};
use serde_json::json;
use std::fmt::Write as _;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Motion {
    /// Play a way that something else has worked out, such as a gait: a CSV with `time` in s and `JOINT.angle` in rad, or `JOINT.position` in m,
    /// for each joint, as `sim` writes it, and base.x, y, z, qw, qx, qy, qz if the base moves. Says what hits what on it, and writes a film
    #[arg(long, value_name = "FILE")]
    #[serde(default)]
    pub play: Option<std::path::PathBuf>,
}

impl Motion {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let project = match Found::load(&ctx.dir)? {
            Found::Machine(m) => m,
            Found::Device(_) => {
                let help = "`nihilo motion` works in the directory of a machine; see `nihilo explain language`, Machines";
                return fail(Diag::error("E002", "this is a device, and it has no joints").help(help));
            }
        };
        let c = compile_machine(&project);
        // What is wrong with a device or a circuit is for `check` to say.
        let mut diags = Diags::default();
        for used in &c.devices {
            diags.extend(used.told(&used.compiled.diags));
        }
        diags.extend(c.diags);
        diags.0.retain(Diag::is_error);
        let Some(m) = &c.machine else { return Ok(Outcome { refused: true, diags, sources: c.sources, ..Outcome::default() }) };
        let (moving, light) = Moving::new(m, |d| rotor(m, d));
        diags.extend(light);
        let (bodies, left) = moving.alone(m);
        diags.extend(left);
        let wrong = bodies.check();
        if wrong.has_errors() {
            diags.extend(wrong);
            return Ok(Outcome { refused: true, diags, sources: c.sources, ..Outcome::default() });
        }
        diags.extend(wrong);

        let mut text = format!("{} {}\n", m.name, m.version);
        let mut joints = Vec::new();
        for h in bodies.hardest() {
            let joint = &bodies.links[h.joint].joint;
            let Some(axis) = joint.axis() else { continue };
            let (unit, word) = if let Joint::Slide(_) = joint { (Unit::Newton, "force") } else { (Unit::NewtonMetre, "torque") };
            let most = m.joints.iter().find(|j| j.name == axis.name).and_then(|j| j.max_torque);
            let of = most.map(|t| format!(" of {}", format_si(t, unit))).unwrap_or_default();
            let _ = writeln!(text, "  {} holds up to {}{of}", axis.name, format_si(h.torque, unit));
            joints.push(json!({ "name": axis.name, format!("holds_{word}"): h.torque, format!("max_{word}"): most }));
        }

        let dir = project.root.join("build/motion");
        let failed = |e: std::io::Error| Diag::error("T001", format!("cannot write {}: {e}", dir.display()));
        // What the source no longer says must not lie there as if it did.
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(failed)?;
        }
        std::fs::create_dir_all(&dir).map_err(failed)?;
        let mut files = Vec::new();
        for (end, (xml, said)) in [("xml", mjcf::write(&bodies)), ("urdf", urdf::write(&bodies))] {
            let name = format!("{}.{end}", m.name);
            nihilo_lang::replace_file(&dir.join(&name), xml).map_err(failed)?;
            let _ = writeln!(text, "wrote build/motion/{name}");
            files.push(format!("build/motion/{name}"));
            diags.extend(Diags(said.0.into_iter().map(|d| d.about(&name)).collect()));
        }
        let mut result = json!({ "machine": m.name, "joints": joints });
        if let Some(path) = &self.play {
            match play(m, &moving, c.bodies.as_ref(), &ctx.dir.join(path)) {
                Ok(played) => {
                    nihilo_lang::replace_file(&dir.join("film.html"), played.page).map_err(failed)?;
                    text += &played.text;
                    let _ = writeln!(text, "wrote build/motion/film.html, which shows the machine on its way");
                    files.push("build/motion/film.html".into());
                    result["played"] = json!({ "seconds": played.seconds });
                    diags.extend(played.said);
                }
                Err(said) => diags.extend(said),
            }
        }
        result["files"] = json!(files);
        Ok(Outcome { diags, sources: c.sources, text, result, ..Outcome::default() })
    }
}
