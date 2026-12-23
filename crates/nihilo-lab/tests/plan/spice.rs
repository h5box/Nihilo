//! ngspice as referee for a board without power. Between 0 and 0.2 V only a few
//! lines of `rt/analog.md` matter, and those are written down here once more.

use nihilo_ir::*;
use std::fmt::Write;
use std::path::Path;
use std::process::Command;

/// Voltage of `net` over time, fed from 0.2 V behind 1 kohm. None if the referee
/// is not installed.
pub fn charge(d: &Design, net: NetId, seconds: f64, dir: &Path) -> Option<Vec<(f64, f64)>> {
    if Command::new("ngspice").arg("--version").output().is_err() {
        println!("ngspice is not installed: nobody checks the resistances");
        return None;
    }
    std::fs::create_dir_all(dir).unwrap();
    let (netlist, waves) = (dir.join(format!("net{net}.cir")), dir.join(format!("net{net}.txt")));
    let mut s = String::from("a board without power\n.options tnom=25 temp=25 reltol=1e-5 abstol=1e-15 vntol=1e-9\n");
    writeln!(s, "Vsource src 0 0.2\nRsource src {} 1000", node(d, net)).unwrap();
    for (id, _) in d.real_parts() {
        elements(d, id, &mut s);
        pins(d, id, &mut s);
    }
    for n in (0..d.nets.len()).filter(|n| *n != d.ground) {
        // Nets of loose pins must not float.
        writeln!(s, "Rfloat{n} {} 0 1e12\nCfloat{n} {} 0 1e-15", node(d, n), node(d, n)).unwrap();
    }
    let step = seconds / 20_000.0;
    writeln!(s, ".control\nset wr_singlescale\nset numdgt=12\ntran {step:e} {seconds:e} uic").unwrap();
    writeln!(s, "wrdata {} v({})\nquit\n.endc\n.end", waves.display(), node(d, net)).unwrap();
    std::fs::write(&netlist, &s).unwrap();
    let said = Command::new("ngspice").arg("-b").arg(&netlist).output().unwrap();
    let text = std::fs::read_to_string(&waves).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&said.stderr)));
    let number = |t: &str| t.parse::<f64>().unwrap();
    Some(text.lines().map(|l| l.split_whitespace().map(number).collect::<Vec<_>>()).map(|v| (v[0], v[1])).collect())
}

fn node(d: &Design, net: NetId) -> String {
    if net == d.ground { "0".into() } else { format!("n{net}") }
}

fn elements(d: &Design, id: PartId, s: &mut String) {
    let pin = |n: usize| d.parts[id].pins[n].map_or(format!("loose{id}_{n}"), |net| node(d, net));
    for (i, e) in d.parts[id].elements.iter().enumerate() {
        let at: Vec<String> = e
            .nodes
            .iter()
            .map(|n| match n {
                Node::Pin(n) => pin(*n),
                Node::Internal(name) => format!("in{id}_{name}"),
            })
            .collect();
        let v = |name: &str| e.params.get(name).copied().unwrap_or(0.0);
        let name = format!("{id}_{i}");
        let mut resistor = |a: &str, b: &str, ohms: f64| writeln!(s, "R{name}{a}{b} {a} {b} {:e}", ohms.max(1e-3)).unwrap();
        match e.kind {
            ElementKind::Resistor => resistor(&at[0], &at[1], v("ohms")),
            ElementKind::Capacitor => {
                resistor(&at[0], &format!("esr{name}"), v("esr"));
                writeln!(s, "C{name} esr{name} {} {:e} IC=0", at[1], v("farads")).unwrap();
            }
            ElementKind::Inductor => {
                resistor(&at[0], &format!("dcr{name}"), v("dcr"));
                writeln!(s, "L{name} dcr{name} {} {:e} IC=0", at[1], v("henries")).unwrap();
            }
            ElementKind::Diode => diode(s, &name, &at[0], &at[1], (v("is"), v("n"), v("rs"), v("cj"))),
            // Off, so that only the capacitors and the body diode are left.
            ElementKind::Nmos | ElementKind::Pmos => {
                let (drain, gate, source) = (&at[0], &at[1], &at[2]);
                for (what, a, b) in [("cgs", gate, source), ("cgd", gate, drain), ("cds", drain, source)] {
                    writeln!(s, "C{name}{what} {a} {b} {:e} IC=0", v(what).max(1e-18)).unwrap();
                }
                let (a, k) = if e.kind == ElementKind::Nmos { (source, drain) } else { (drain, source) };
                diode(s, &name, a, k, (v("body_is"), v("body_n"), v("body_rs"), 0.0));
            }
            // Below 0.5 V its own consumption follows the voltage, and it gives nothing.
            ElementKind::Ldo => resistor(&at[0], &at[2], 0.5 / v("iq")),
            ElementKind::Load => resistor(&at[0], &at[1], v("volts_min") / v("amps")),
            ElementKind::Switch => resistor(&at[0], &at[1], if v("closed") >= 0.5 { v("ron") } else { v("roff") }),
            ElementKind::Supply => panic!("a real part with a source in it"),
        }
    }
}

fn diode(s: &mut String, name: &str, a: &str, k: &str, (is, n, rs, cj): (f64, f64, f64, f64)) {
    writeln!(s, "D{name} {a} {k} m{name}\n.model m{name} D(IS={is:e} N={n:e} RS={:e} CJO={cj:e} M=0)", rs.max(1e-3)).unwrap();
}

/// Leakage and capacitance of the pins of a chip.
fn pins(d: &Design, id: PartId, s: &mut String) {
    for (n, pin) in d.def(id).pins.iter().enumerate() {
        let Some(net) = d.parts[id].pins[n].filter(|net| *net != d.ground) else { continue };
        let at = node(d, net);
        let own = if pin.kind.is_digital() || pin.kind == PinKind::Analog { 5e-12 } else { 0.0 };
        writeln!(s, "Cpin{id}_{n} {at} 0 {:e} IC=0", pin.farads.unwrap_or(own) + 2e-12).unwrap();
        if let (true, Some(leak)) = (pin.kind.is_digital(), pin.leakage_amps) {
            let supply = d.supply_net(PinRef { part: id, pin: n }).and_then(|net| d.nets[net].volts).filter(|v| *v > 0.0);
            writeln!(s, "Rpin{id}_{n} {at} 0 {:e}", supply.unwrap_or(3.3) / leak).unwrap();
        }
    }
}
