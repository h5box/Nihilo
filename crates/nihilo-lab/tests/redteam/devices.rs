//! Devices for the tests of the attacks: files of this directory with one thing
//! changed.
// Each test uses a part of this.
#![allow(dead_code)]

use nihilo_ir::{AttackResult, Design, RedteamReport, Severity};
use nihilo_lab::{RedteamOptions, Watch, redteam};
use nihilo_lang::{Package, Project, compile};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

pub const HEALTHY: &str = include_str!("healthy.nhl");
pub const LAMP: &str = include_str!("lamp.nhl");
const FIRMWARE: &str = include_str!("patient.c");

/// A contact in the world outside: a level switch, a start button on a cable.
const CONTACT: &str = "package \"1.0.0\"
brief \"A contact at the end of a cable\"
part Contact {
    class harness
    brief \"Closes when told to\"
    pin 1 A passive
    pin 2 B passive
    through A B
    stimulus closed 0 0..1 \"whether it is closed\"
    model { switch s A B ron 1ohm roff 10M closed closed }
}
part Winch {
    class motor
    brief \"Takes 3 mA from 3.3 V while something hangs on it\"
    pin 1 A passive
    pin 2 B passive
    through A B
    stimulus weight 0 0..1 \"whether something hangs on it\"
    model { switch s A B ron 1.1k roff 10M closed weight }
    source { mpn \"any\"; by-hand; price 0.1USD; as-of \"2026-12-25\" }
    footprint \"1206\" {
        pad 1 rect 1.13mm x 1.75mm at -1.46mm 0mm
        pad 2 rect 1.13mm x 1.75mm at 1.46mm 0mm
    }
    body 3.1mm x 1.55mm x 0.55mm
}
part Coil {
    class harness
    brief \"A magnet of 22 ohms and 10 mH\"
    pin 1 A passive
    pin 2 B passive
    model { inductor l A m henries 10mH; resistor r m B ohms 22ohm }
}
part Tank {
    class capacitor
    brief \"2.2 mF, just good enough for 5 V\"
    pin 1 A passive
    pin 2 B passive
    through A B
    model { capacitor c A B farads 2.2mF }
    rating { volts 5.02V }
    source { mpn \"any\"; by-hand; price 0.1USD; as-of \"2026-12-25\" }
    footprint \"1206\" {
        pad 1 rect 1.13mm x 1.75mm at -1.46mm 0mm
        pad 2 rect 1.13mm x 1.75mm at 1.46mm 0mm
    }
    body 3.1mm x 1.55mm x 0.55mm
}
";

/// A motor whose shaft somebody may hold.
const FAN: &str = "package \"1.0.0\"
brief \"A fan\"
part Fan {
    class motor
    brief \"Takes 5 mA, and 20 mA when something holds it\"
    pin 1 A passive
    pin 2 B passive
    through A B
    stimulus held 0 0..1 \"whether something holds the shaft\"
    model { resistor turns A B ohms 660ohm; switch s A B ron 220ohm roff 10M closed held }
    footprint \"fan\" {
        pad 1 rect 1mm x 1mm at -1mm 0mm
        pad 2 rect 1mm x 1mm at 1mm 0mm
    }
}
";

/// `hardware` with every `from` replaced, and the firmware with macros set.
pub struct Case {
    pub hardware: &'static str,
    pub changes: &'static [(&'static str, &'static str)],
    pub defines: &'static [&'static str],
}

impl Case {
    pub fn healthy() -> Case {
        Case { hardware: HEALTHY, changes: &[], defines: &[] }
    }

    pub fn compile(&self) -> (Project, Design) {
        let mut text = self.hardware.to_string();
        for (from, to) in self.changes {
            assert_eq!(text.matches(from).count(), 1, "`{from}`");
            text = text.replace(from, to);
        }
        let mut p = Project::detached();
        p.root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("redteam");
        p.manifest.device.name = "patient".into();
        if text.contains("mcu/") {
            p.manifest.device.firmware = vec!["fw/main.c".into()];
            p.manifest.device.defines = self.defines.iter().map(|d| (d.to_string(), "1".to_string())).collect();
            p.overlay.insert("fw/main.c".into(), FIRMWARE.into());
        }
        for (path, text) in [("lab/contact", CONTACT), ("lab/fan", FAN)] {
            let files = [("package.nhl".to_string(), text.as_bytes().into())].into();
            p.registry.insert(Package { path: path.into(), files });
        }
        p.overlay.insert(p.manifest.device.hardware.clone(), text);
        let c = compile(&p);
        let d = c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)));
        (p, d)
    }

    pub fn attacked(&self, only: &[&str]) -> RedteamReport {
        let (p, d) = self.compile();
        attack(&p, &d, only)
    }
}

pub fn attack(p: &Project, d: &Design, only: &[&str]) -> RedteamReport {
    let options = RedteamOptions { seed: 1, only: only.iter().map(|s| s.to_string()).collect() };
    let mut w = Watch { progress: &mut |_| {}, cancel: &AtomicBool::new(false) };
    redteam(p, d, &options, &mut w).unwrap_or_else(|e| panic!("{}", e.render(&Default::default())))
}

pub fn bad(r: &RedteamReport) -> Vec<&AttackResult> {
    r.attacks.iter().filter(|a| a.verdict > a.tolerated).collect()
}

/// Attacks after which somebody would be told something.
pub fn alarms(r: &RedteamReport) -> Vec<&AttackResult> {
    let said = |a: &&AttackResult| a.verdict > a.tolerated || a.findings.iter().any(|f| f.severity >= Severity::Warning);
    r.attacks.iter().filter(said).collect()
}

/// What went wrong, for a person who reads a failed test.
pub fn tell(attacks: &[&AttackResult]) -> String {
    let one = |a: &&AttackResult| {
        let why: Vec<String> = a.findings.iter().map(|f| format!("    {}: {}", f.code, f.message)).collect();
        format!("{:?} {}\n{}", a.verdict, a.name, why.join("\n"))
    };
    attacks.iter().map(one).collect::<Vec<_>>().join("\n")
}
