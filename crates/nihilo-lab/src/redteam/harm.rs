//! What an attack has destroyed.

use nihilo_ir::*;
use nihilo_native::judge::{Overload, overloads};

/// Human body model: 100 pF behind 1500 ohm.
const BODY_FARADS: f64 = 100e-12;
const BODY_OHMS: f64 = 1500.0;
/// What a pin takes where the datasheet is silent.
const ESD_VOLTS: f64 = 2e3;

pub const SPARK_AMPS: &str = "peak current of a spark through the protection";
pub const SPARK_COULOMBS: &str = "charge of a spark through the protection";
pub const SPARK_VOLTS: &str = "voltage while a spark strikes";
pub const SPARK: &str = "contact discharge";

pub fn is_strike(o: &Overload) -> bool {
    [SPARK_AMPS, SPARK_COULOMBS, SPARK_VOLTS, SPARK].contains(&o.what)
}

/// Heat needs time: an average over less than this counts as spread over it.
pub const HEAT_SECONDS: f64 = 1.0;

/// What a pin's protection survives of a spark: amperes and coulombs.
pub fn spark_limits(d: &Design, part: PartId) -> (f64, f64) {
    let volts = d.def(part).ratings.esd_hbm_volts.unwrap_or(ESD_VOLTS);
    (volts / BODY_OHMS, volts * BODY_FARADS)
}

fn is_protected(pin: &PinDef) -> bool {
    pin.kind.is_digital() || pin.kind == PinKind::Analog
}

/// Damage done by a spark of so many volts into `net`, from the report of the first
/// 10 us.
pub fn struck(d: &Design, n: &NodeReport, net: NetId, volts: f64) -> Vec<Overload> {
    let mut out = Vec::new();
    for s in &n.pins {
        let pin = &d.def(s.pin.part).pins[s.pin.pin];
        let mut above = |what, value: f64, limit: f64, unit| {
            if value.abs() > limit.abs() {
                out.push(Overload { part: s.pin.part, subject: d.pin_path(s.pin), what, value, limit, unit });
            }
        };
        if is_protected(pin) {
            // One pin is one finding, by whichever limit is exceeded further.
            let (amps, coulombs) = spark_limits(d, s.pin.part);
            if s.clamp_amps * coulombs >= s.clamp_coulombs * amps {
                above(SPARK_AMPS, s.clamp_amps, amps, Unit::Ampere);
            } else {
                above(SPARK_COULOMBS, s.clamp_coulombs, coulombs, COULOMB);
            }
        } else if let Some(r) = pin.absolute {
            above(SPARK_VOLTS, s.max_volts.max(r.max), r.max, Unit::Volt);
            if s.min_volts < r.min - 1e-3 {
                out.push(Overload {
                    part: s.pin.part,
                    subject: d.pin_path(s.pin),
                    what: SPARK_VOLTS,
                    value: s.min_volts,
                    limit: r.min,
                    unit: Unit::Volt,
                });
            }
        }
    }
    for (part, p) in d.real_parts().filter(|(_, p)| p.pins.contains(&Some(net))) {
        if let Some(limit) = d.def(part).ratings.esd_contact_volts.filter(|l| volts.abs() > *l) {
            out.push(Overload { part, subject: p.path.clone(), what: SPARK, value: volts.abs(), limit, unit: Unit::Volt });
        }
    }
    out
}

/// There is no unit for charge; its symbol is added where it is shown.
const COULOMB: Unit = Unit::One;

/// Damage done by anything else, from a report over so many seconds.
pub fn loaded(d: &Design, n: &NodeReport, seconds: f64, hottest: Option<f64>) -> Vec<Overload> {
    let share = (seconds / HEAT_SECONDS).min(1.0);
    let mut n = n.clone();
    for p in &mut n.parts {
        p.avg_watts *= share;
        p.avg_amps *= share;
    }
    limits(d, &n, hottest)
}

fn limits(d: &Design, n: &NodeReport, hottest: Option<f64>) -> Vec<Overload> {
    match hottest {
        None => overloads(d, n),
        Some(celsius) => {
            let mut d = d.clone();
            d.limits.ambient_c.max = celsius;
            overloads(&d, n)
        }
    }
}

/// Whether a run with coarse tolerances comes so close to a limit that fine ones may
/// see it exceeded. `seconds` is how long the run took, `attack` how much of it the
/// attack.
pub fn close(d: &Design, n: &NodeReport, seconds: f64, attack: f64, hottest: Option<f64>) -> bool {
    // The solver leaves a millivolt, and protection has 2 ohm.
    const VOLTS: f64 = 1.01;
    const CLAMP_AMPS: f64 = 0.6e-3;
    const AMPS: f64 = 1.05;
    let crowded = seconds / attack.min(seconds).max(HEAT_SECONDS);
    let mut n = n.clone();
    for s in &mut n.pins {
        s.max_volts *= VOLTS;
        s.drive_amps *= AMPS;
        if s.clamp_sustained_amps > 0.0 {
            s.clamp_sustained_amps += CLAMP_AMPS;
        }
    }
    for p in &mut n.parts {
        p.avg_watts *= AMPS * crowded.max(1.0);
        p.avg_amps *= AMPS * crowded.max(1.0);
        p.peak_amps *= AMPS;
        p.peak_volts *= VOLTS;
    }
    !limits(d, &n, hottest).is_empty()
}

/// Amperes, volts.. of a load as text. Charge has no unit of its own in the IR.
pub fn amount(o: &Overload, value: f64) -> String {
    let rounded = format!("{value:.3e}").parse().unwrap_or(value);
    if o.what == SPARK_COULOMBS { format!("{}C", format_si(rounded, Unit::One)) } else { format_si(rounded, o.unit) }
}
