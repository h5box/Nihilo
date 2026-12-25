//! `nihilo firmware`

use crate::fab::firmware_name;
use crate::stages::sound;
use crate::{Context, Done, Outcome};
use nihilo_ir::{BehaviorKind, Diag, Diags, McuInfo};
use nihilo_native::build_firmware;
use serde_json::json;
use std::fmt::Write as _;

#[derive(Clone, Debug, clap::Args, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Firmware {}

/// For a shell: what holds no other character than these is one word there, and any other is not sure to be.
fn quoted(path: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "/._-:\\".contains(c);
    if path.chars().all(plain) { path.into() } else { format!("\"{path}\"") }
}

impl Firmware {
    pub fn run(&self, ctx: &mut Context) -> Done {
        let s = match sound(ctx)? {
            Ok(s) => s,
            Err(outcome) => return Ok(outcome),
        };
        if s.design.firmware.is_empty() {
            let help = "name its C files in nihilo.toml, `firmware = [\"main.c\"]`";
            return Err(Diag::error("C050", "the device has no firmware").help(help).into());
        }
        ctx.watch().say("compiling the firmware");
        let all = match build_firmware(&s.project, &s.design) {
            Ok(all) => all,
            Err(diags) => return Ok(s.outcome(diags)),
        };
        let dir = s.project.build_dir().join("firmware");
        // An image that this device no longer has must not be taken for one of it.
        let unwritten = |e: std::io::Error| Diag::error("T001", format!("cannot write {}: {e}", dir.display()));
        match std::fs::remove_dir_all(&dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(unwritten(e).into()),
            _ => {}
        }
        std::fs::create_dir_all(&dir).map_err(unwritten)?;
        let (mut found, mut text, mut made) = (Diags::default(), String::new(), Vec::new());
        for f in &all {
            found.extend(f.warnings.clone());
            let chip = s.design.def(f.chip);
            let file = dir.join(format!("{}.bin", firmware_name(&s.design, f.chip)));
            nihilo_lang::replace_file(&file, &f.image).map_err(unwritten)?;
            let (path, file) = (&s.design.parts[f.chip].path, file.display().to_string());
            let mcu: Option<&McuInfo> =
                chip.behavior.as_ref().and_then(|b| if let BehaviorKind::Mcu(m) = &b.kind { Some(&**m) } else { None });
            let command = mcu.and_then(|m| m.program.as_ref()).map(|c| c.replace("{image}", &quoted(&file)));
            let programmer = mcu.and_then(|m| m.programmer.as_ref());
            let _ = writeln!(
                text,
                "{path}, {}: {} bytes of {} at {:#010x}",
                chip.name,
                f.flash_bytes,
                mcu.map_or(0, |m| m.flash_bytes),
                f.base
            );
            let _ = writeln!(text, "  {file}");
            match (&command, programmer) {
                (Some(c), Some(p)) => _ = writeln!(text, "  into the chip, with {p}:\n    {c}"),
                (Some(c), None) => _ = writeln!(text, "  into the chip:\n    {c}"),
                (None, _) => _ = writeln!(text, "  package `{}` names no command that writes it into the chip", chip.package),
            }
            made.push(json!({ "chip": path, "file": file, "sha256": f.sha256, "bytes": f.flash_bytes, "address": f.base, "command": command, "programmer": programmer }));
        }
        text += "\nNothing was simulated: `nihilo sim` tells whether the device does what it has to with this firmware.\n";
        Ok(Outcome { text, result: json!({ "images": made }), ..s.outcome(found) })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_path_is_one_word() {
        assert_eq!(super::quoted("/home/a/build/firmware/x-1.bin"), "/home/a/build/firmware/x-1.bin");
        assert_eq!(super::quoted("C:\\My Boards\\x.bin"), "\"C:\\My Boards\\x.bin\"");
    }
}
