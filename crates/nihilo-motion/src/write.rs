//! Numbers in files for other programs.

use crate::model::Bodies;
use crate::space::Mass;
use nihilo_ir::math::Exact as _;
use nihilo_ir::{Diag, Span};

/// What a file left out of several joints: the same is said once (B004), and names them all.
#[derive(Default)]
pub struct Lost(Vec<Diag>);

impl Lost {
    /// `text` has a `@` where the names belong; `name` is what it calls the joint there.
    pub fn add(&mut self, text: &str, help: &str, joint: &str, name: &str, at: Option<&Span>) {
        let d = match self.0.iter().position(|d| d.message == text && d.help.as_deref() == Some(help)) {
            Some(i) => &mut self.0[i],
            None => {
                self.0.push(Diag::warning("B004", text).help(help).at_opt(at).data(serde_json::json!({ "names": [] })));
                let last = self.0.len() - 1;
                &mut self.0[last]
            }
        };
        d.subject.push(joint.to_string());
        if let Some(names) = d.data["names"].as_array_mut() {
            names.push(name.into());
        }
    }

    pub fn said(self) -> impl Iterator<Item = Diag> {
        self.0.into_iter().map(|d| {
            let names: Vec<&str> = d.data["names"].as_array().into_iter().flatten().filter_map(|n| n.as_str()).collect();
            Diag { message: d.message.replacen('@', &names.join(", "), 1), ..d }
        })
    }
}

/// Twelve digits, which is more than anybody can measure and hides the noise of calculating.
pub fn short(x: f64) -> String {
    let x: f64 = format!("{x:.11e}").parse().unwrap_or(x);
    // No -0.
    (x + 0.0).to_string()
}

pub fn list(v: &[f64]) -> String {
    let largest = v.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
    v.iter().map(|&x| short(if x.abs() < 1e-14 * largest { 0.0 } else { x })).collect::<Vec<_>>().join(" ")
}

/// MuJoCo and others take neither points nor lines nor nothing at all: those get the least that
/// changes nothing.
pub fn some_inertia(m: Mass) -> [f64; 6] {
    let mut i = m.inertia;
    let size = i[0] + i[1] + i[2];
    let whole = i[0] * (i[1] * i[2] - i[5] * i[5]) - i[3] * (i[3] * i[2] - i[5] * i[4]) + i[4] * (i[3] * i[5] - i[1] * i[4]);
    if whole <= 1e-9 * size.powi_(3) || whole < 1e-40 {
        i[..3].iter_mut().for_each(|x| *x += (1e-6 * size).max(1e-12));
    }
    i
}

/// Neither format knows springs at the corners of a link: whatever loads the file has rules of its own for what touches.
pub fn without_pads(b: &Bodies) -> Option<Diag> {
    let some = !b.pads.is_empty() || !b.blocks.is_empty();
    some.then(|| {
        let text = "the pads and the blocks that they touch were left out: this file only has the solids of the links";
        Diag::warning("B004", text).help("set friction and stiffness of what touches in the program that loads the file")
    })
}
