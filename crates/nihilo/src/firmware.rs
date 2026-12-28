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
            let mut files = Vec::new();
            for (end, bytes) in f.files() {
                let file = dir.join(format!("{}.{end}", firmware_name(&s.design, f.chip)));
                nihilo_lang::replace_file(&file, &bytes).map_err(unwritten)?;
                files.push((end, file.display().to_string()));
            }
            let (path, file) = (&s.design.parts[f.chip].path, files[0].1.clone());
            let mcu: Option<&McuInfo> =
                chip.behavior.as_ref().and_then(|b| if let BehaviorKind::Mcu(m) = &b.kind { Some(&**m) } else { None });
            let (command, programmer) = match mcu {
                Some(m) if f.loaded.is_none() => (m.program.as_ref(), m.programmer.as_ref()),
                Some(m) => m.ram_program.as_ref().map_or((None, None), |(command, with)| (Some(command), with.as_ref())),
                None => (None, None),
            };
            // Between braces a Tcl of openocd takes it as it is, and the quotes of the shell are around all of that.
            let command = command.map(|c| c.replace("{{image}}", &format!("{{{file}}}")).replace("{image}", &quoted(&file)));
            let into = if f.loaded.is_some() { "into the chip's RAM, until its supply goes" } else { "into the chip" };
            let (bytes, room, base) = match &f.loaded {
                Some((base, bytes)) => (bytes.len() as u32, mcu.map_or(0, |m| m.ram_bytes), *base),
                None => (f.flash_bytes, mcu.map_or(0, |m| m.flash_bytes), f.base),
            };
            let _ = writeln!(text, "{path}, {}: {bytes} bytes of {room} at {base:#010x}", chip.name);
            for (_, file) in &files {
                let _ = writeln!(text, "  {file}");
            }
            let by_cable = f.loaded.is_some() && mcu.is_some_and(|m| m.rom_loader.is_some());
            if by_cable {
                let _ = writeln!(text, "  into the chip's RAM, until its supply goes: `nihilo dev --device PORT --load`");
            }
            let drive = files.iter().find(|(end, _)| *end == "uf2").map(|(_, file)| file);
            if let Some(file) = drive {
                let into = if f.loaded.is_some() { "RAM, until its supply goes" } else { "flash" };
                let _ = writeln!(text, "  into the chip's {into}: copy {file} to the drive that it is as a USB device");
            }
            match (&command, programmer) {
                (Some(c), Some(p)) => _ = writeln!(text, "  {into}, with {p}:\n    {c}"),
                (Some(c), None) => _ = writeln!(text, "  {into}:\n    {c}"),
                (None, _) if drive.is_some() || by_cable => {}
                (None, _) => _ = writeln!(text, "  package `{}` names no command that writes it into the chip", chip.package),
            }
            made.push(json!({ "chip": path, "file": file, "sha256": f.sha256, "files": files.iter().map(|(_, file)| file).collect::<Vec<_>>(), "bytes": bytes, "address": base, "command": command, "programmer": programmer }));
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
