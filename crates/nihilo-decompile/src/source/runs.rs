//! What lets the device run: a supply in the harness, and a scenario to begin with.

use super::Sheet;
use crate::wiring::Kind;
use nihilo_ir::{Interface, PinKind};
use std::fmt::Write;

impl Sheet<'_> {
    /// The first USB socket, as the harness names it.
    pub(super) fn usb(&self) -> Option<String> {
        let in_module = self.modules.iter().zip(&self.names.modules).find_map(|(m, name)| {
            let ports = &self.library.modules[m.module].info.ports;
            Some(format!("{name}.{}", ports.iter().find(|p| p.interface.as_deref() == Some("usb"))?.name))
        });
        let port = |p: usize| self.def(p).ports.iter().find(|x| x.interface == Interface::Usb);
        let alone = (0..self.found.parts.len()).filter(|p| self.module_of(*p).is_none());
        in_module.or_else(|| alone.into_iter().find_map(|p| Some(format!("{}.{}", self.names.parts[p], port(p)?.name))))
    }

    /// Supplies that nothing on the board feeds, with their voltage: what a bench has
    /// to give them. Boards with a USB socket get theirs from there.
    pub(super) fn fed_from_outside(&self) -> Vec<(&str, f64)> {
        if self.usb().is_some() {
            return Vec::new();
        }
        let fed = |n: &crate::wiring::Net| n.pins.iter().any(|(p, pin)| self.def(*p).pins[*pin].kind == PinKind::PowerOut);
        let one = |n: &'_ crate::wiring::Net| match n.kind {
            Kind::Supply(Some(v)) if (0.0..=30.0).contains(&v) && !fed(n) => Some(v),
            _ => None,
        };
        self.wiring.nets.iter().filter_map(|n| Some((n.name.as_deref()?, one(n)?))).take(4).collect()
    }

    pub(super) fn harness(&self, out: &mut String) {
        if let Some(socket) = self.usb() {
            let _ = writeln!(
                out,
                "    // ASSUMED: a USB host feeds the device.\n    harness {{\n        host: UsbHost\n        host.cable -- {socket}\n    }}\n"
            );
        }
        let supplies = self.fed_from_outside();
        let ground = self.wiring.ground.and_then(|g| self.wiring.nets[g].name.as_deref());
        let Some(ground) = ground.filter(|_| !supplies.is_empty()) else { return };
        out.push_str("    // ASSUMED: the device is fed from outside, here from a laboratory supply.\n    harness {\n");
        for (k, (net, _)) in supplies.iter().enumerate() {
            let name = bench(k);
            let _ = writeln!(out, "        {name}: BenchSupply\n        {name}.P -- {net}\n        {name}.N -- {ground}");
        }
        out.push_str("    }\n\n");
    }

    pub(super) fn scenario(&self, out: &mut String) {
        let supplies = self.fed_from_outside();
        if self.usb().is_none() && supplies.is_empty() {
            return;
        }
        let what = if self.firmware {
            "the image that came with the files runs"
        } else {
            "supplies only, as there was no firmware with the files"
        };
        let _ = write!(out, "\n// ASSUMED: {what}.\n// What the device should do is for you to add.\nscenario runs for 2s {{\n");
        for (k, (_, volts)) in supplies.iter().enumerate() {
            let _ = writeln!(out, "    at 0s set {}.volts {volts}V", bench(k));
        }
        out.push_str(&self.expected());
        out.push_str("}\n");
    }

    /// What must hold when the device runs: a regulator holds its voltage.
    fn expected(&self) -> String {
        let mut out = String::new();
        for (n, net) in self.wiring.nets.iter().enumerate() {
            let regulated =
                net.pins.iter().find(|(p, pin)| self.def(*p).pins[*pin].kind == PinKind::PowerOut && self.wiring.of[*p][*pin] == Some(n));
            let Some((p, pin)) = regulated else { continue };
            let (Some(name), Some(r)) = (&net.name, self.def(*p).pins[*pin].operating) else { continue };
            // Loads pull a little.
            let _ = writeln!(out, "    expect volts {name} {:.2}V..{:.2}V from 1s", r.min * 0.97, r.max * 1.03);
        }
        out
    }
}

fn bench(k: usize) -> String {
    if k == 0 { "bench".into() } else { format!("bench{}", k + 1) }
}
