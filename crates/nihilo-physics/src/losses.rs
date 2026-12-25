//! What transistors, coils and wires turn into heat while a power stage switches, from the
//! numbers of their models. For where a simulation averaged over the edges, or none ran.
//!
//! docs/PHYSICS.md, "Losses", has the equations and what they leave out.

use nihilo_ir::math::Exact as _;
use nihilo_ir::{Element, ElementKind};
use std::f64::consts::TAU;

/// On-resistance grows with the absolute temperature to this power, as the mobility in the
/// channel and in the drift zone falls. An estimate for all silicon transistors: AO3400A states
/// 18 and 28 mohm at 25 and 125 C, 1.56 times; this gives 1.54.
const MOBILITY: f64 = 1.5;
const KELVIN: f64 = 273.15;
const ROOM_C: f64 = 25.0;
/// Thermal voltage at 25 C.
pub(crate) const VT: f64 = 25.69e-3;
/// How softly a transistor turns on around its threshold, as in the simulator.
const SOFT: f64 = 39e-3;

/// A transistor with its body diode. P-channel ones are the same with all signs turned.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fet {
    pub vto: f64,
    pub kp: f64,
    pub lambda: f64,
    /// Resistance that no gate changes, ohms.
    pub rds: f64,
    pub cgs: f64,
    pub cgd: f64,
    pub cds: f64,
    pub body_is: f64,
    pub body_n: f64,
    pub body_rs: f64,
    /// Charge that the body diode gives back when it is forced off, coulombs, as the
    /// datasheet states it. The model of the simulator has none.
    pub recovery: Option<f64>,
}

/// On-resistance of a transistor against that at 25 C.
pub(crate) fn channel_ohms(celsius: f64) -> f64 {
    ((celsius + KELVIN) / (ROOM_C + KELVIN)).powf_(MOBILITY)
}

/// What drives the gates: volts between gate and source when on, and all resistance on the
/// way, that of the driver and of the gate itself included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gate {
    pub volts: f64,
    pub on_ohms: f64,
    pub off_ohms: f64,
}

/// Two transistors in series across a supply. The coil hangs between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leg {
    pub volts: f64,
    pub hertz: f64,
    /// Both are off for so long at every change, seconds.
    pub dead: f64,
    pub gate: Gate,
    pub high: Fet,
    pub low: Fet,
}

/// Average watts inside one transistor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FetLosses {
    pub conduction: f64,
    /// Beyond conduction while it turns on, the charge of both drains included, and off.
    pub turn_on: f64,
    pub turn_off: f64,
    /// Its body diode in the dead time.
    pub diode: f64,
    /// What the other body diode costs when this transistor forces it off.
    pub recovery: f64,
}

impl FetLosses {
    pub fn watts(&self) -> f64 {
        self.conduction + self.turn_on + self.turn_off + self.diode + self.recovery
    }

    fn plus(&self, o: &FetLosses, share: f64) -> FetLosses {
        FetLosses {
            conduction: self.conduction + share * o.conduction,
            turn_on: self.turn_on + share * o.turn_on,
            turn_off: self.turn_off + share * o.turn_off,
            diode: self.diode + share * o.diode,
            recovery: self.recovery + share * o.recovery,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LegLosses {
    pub high: FetLosses,
    pub low: FetLosses,
    /// Taken from the supply of the driver and left in it and in the gate resistors.
    pub gate: f64,
}

/// Why a loss cannot be told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unfit {
    /// With this voltage at its gate the transistor does not carry the current as a switch.
    Starved { most_amps: f64 },
    /// An edge takes longer than there is time.
    Slow { seconds: f64 },
}

impl Fet {
    pub fn new(e: &Element) -> Option<Fet> {
        if !matches!(e.kind, ElementKind::Nmos | ElementKind::Pmos) {
            return None;
        }
        let p = |name: &str| e.params.get(name).copied();
        Some(Fet {
            vto: p("vto")?,
            kp: p("kp")?,
            lambda: p("lambda")?,
            rds: p("rds")?,
            cgs: p("cgs")?,
            cgd: p("cgd")?,
            cds: p("cds")?,
            body_is: p("body_is")?,
            body_n: p("body_n")?,
            body_rs: p("body_rs")?,
            recovery: None,
        })
    }

    /// The same transistor at another temperature of its junction.
    pub fn at(&self, celsius: f64) -> Fet {
        let more = channel_ohms(celsius);
        Fet { kp: self.kp / more, rds: self.rds * more, ..*self }
    }

    /// Current from drain to source by the equations of the simulator, `vd` not negative.
    pub(crate) fn channel(&self, vg: f64, vd: f64) -> f64 {
        let u = (vg - self.vto) / (2.0 * SOFT);
        let over = 2.0 * SOFT * (u.max(0.0) + (-u.abs()).exp_().ln_1p_());
        let bent = 1.0 + self.lambda * vd;
        let g = if vd < over { self.kp * (over - vd / 2.0) * bent } else { self.kp / 2.0 * over * over * bent / vd };
        g * vd / (1.0 + self.rds * g)
    }

    /// Volts between drain and source while it is on and carries `amps`.
    pub fn on_volts(&self, gate_volts: f64, amps: f64) -> Result<f64, Unfit> {
        let edge = (gate_volts - self.vto).max(0.0);
        let most = self.channel(gate_volts, edge);
        if amps >= most {
            return Err(Unfit::Starved { most_amps: most });
        }
        let (mut low, mut high) = (0.0, edge);
        for _ in 0..60 {
            let middle = (low + high) / 2.0;
            if self.channel(gate_volts, middle) < amps { low = middle } else { high = middle }
        }
        Ok(high)
    }

    pub fn diode_volts(&self, amps: f64) -> f64 {
        self.body_n * VT * (amps / self.body_is).ln_1p_() + self.body_rs * amps
    }

    /// Charge that turns it on across `volts`, coulombs.
    pub fn gate_charge(&self, gate_volts: f64, volts: f64) -> f64 {
        self.cgs * gate_volts + self.cgd * (gate_volts + volts)
    }

    /// Farads at the drain while the gate is held.
    fn output(&self) -> f64 {
        self.cds + self.cgd
    }
}

impl Leg {
    /// `amps` flow out of the middle of the leg into the coil, or into it if negative, and stay
    /// the same over a period. The upper transistor is on for `duty` of it.
    pub fn losses(&self, amps: f64, duty: f64, celsius: f64) -> Result<LegLosses, Unfit> {
        self.warm(celsius).cold_losses(amps, duty)
    }

    fn warm(&self, celsius: f64) -> Leg {
        Leg { high: self.high.at(celsius), low: self.low.at(celsius), ..*self }
    }

    fn cold_losses(&self, amps: f64, duty: f64) -> Result<LegLosses, Unfit> {
        let duty = duty.clamp(0.0, 1.0);
        let gate_of = |f: &Fet| f.gate_charge(self.gate.volts, self.volts) * self.gate.volts * self.hertz;
        // The one that carries the current against the voltage switches hard, the other one
        // takes over from its own diode.
        let forward = amps >= 0.0;
        let (hard, soft, on) = if forward { (&self.high, &self.low, duty) } else { (&self.low, &self.high, 1.0 - duty) };
        let amps = amps.abs();
        let switching = duty > 0.0 && duty < 1.0 && self.hertz > 0.0;
        let gate = if switching { gate_of(&self.high) + gate_of(&self.low) } else { 0.0 };
        let hard_volts = hard.on_volts(self.gate.volts, amps)?;
        let soft_volts = soft.on_volts(self.gate.volts, amps)?;
        let (mut first, mut second) = (FetLosses::default(), FetLosses::default());
        first.conduction = on * amps * hard_volts;
        if switching {
            // Dead time is taken from the one that takes over.
            let blocked = 2.0 * self.dead * self.hertz;
            let through = 1.0 - on - blocked;
            if through < 0.0 {
                return Err(Unfit::Slow { seconds: 2.0 * self.dead });
            }
            second.conduction = through * amps * soft_volts;
            second.diode = blocked * amps * soft.diode_volts(amps);
            first.turn_on = self.edge(hard, soft, amps, true)? * self.hertz;
            first.turn_off = self.edge(hard, soft, amps, false)? * self.hertz;
            first.recovery = soft.recovery.unwrap_or(0.0) * self.volts * self.hertz;
            // A small current does not bring the middle to the other side in the dead time.
            // The other transistor does the rest against the charge of both drains.
            let farads = hard.output() + soft.output();
            let left = (self.volts - amps * self.dead / farads).max(0.0);
            second.turn_on = farads * left * left / 2.0 * self.hertz;
        } else {
            second.conduction = (1.0 - on) * amps * soft_volts;
        }
        let (high, low) = if forward { (first, second) } else { (second, first) };
        Ok(LegLosses { high, low, gate })
    }

    /// One of three phases that feed a motor with a sine of `amps` (effective value), whose
    /// voltage is `modulation` of the largest one, 0 to 1, and leads the current by `lead`
    /// radians. The average over a turn of the field; the same for both transistors.
    pub fn phase(&self, amps: f64, modulation: f64, lead: f64, celsius: f64) -> Result<LegLosses, Unfit> {
        let leg = self.warm(celsius);
        let mut sum = LegLosses::default();
        for i in 0..STEPS {
            let angle = (f64::from(i) + 0.5) / f64::from(STEPS) * TAU;
            let now = leg.cold_losses(2f64.sqrt() * amps * angle.cos_(), 0.5 + 0.5 * modulation * (angle + lead).cos_())?;
            let share = 1.0 / f64::from(STEPS);
            sum.high = sum.high.plus(&now.high, share);
            sum.low = sum.low.plus(&now.low, share);
            sum.gate += share * now.gate;
        }
        Ok(sum)
    }

    /// Joules that `hard` turns into heat in one edge beyond what it loses by being on.
    fn edge(&self, hard: &Fet, soft: &Fet, amps: f64, on: bool) -> Result<f64, Unfit> {
        let gate = self.gate;
        let (goal, ohms) = if on { (gate.volts, gate.on_ohms) } else { (0.0, gate.off_ohms) };
        let steady = amps * hard.on_volts(gate.volts, amps)?;
        let farads = [hard.cgs, hard.cgd, hard.cds + soft.output()];
        // The diode of the other one ends the rise: a straight line through its working point.
        let open = soft.diode_volts(amps.max(1e-3));
        let diode = |vd: f64| ((vd - self.volts - 0.8 * open) / (0.2 * open)).max(0.0) * amps.max(1e-3);
        let start = if on { [0.0, self.volts + soft.diode_volts(amps)] } else { [gate.volts, hard.on_volts(gate.volts, amps)?] };
        let flows = |[vg, vd]: [f64; 2]| {
            let vd = vd.max(0.0);
            [(goal - vg) / ohms, amps - hard.channel(vg, vd) - diode(vd)]
        };
        let heat = |[vg, vd]: [f64; 2]| (hard.channel(vg, vd.max(0.0)) * vd - steady).max(0.0);
        let scale = [gate.volts, self.volts];
        let time_constant = ohms * (hard.cgs + hard.cgd);
        let (mut at, mut now, mut joules) = (start, 0.0, 0.0);
        let mut step = 1e-4 * time_constant;
        let longest = 1.0 / self.hertz;
        for _ in 0..MOST_STEPS {
            if (at[0] - goal).abs() < 0.01 * gate.volts && heat(at) <= 0.02 * steady + 1e-6 {
                return Ok(joules);
            }
            if now > longest {
                break;
            }
            let (Some(next), Some(half)) = (advance(&farads, &flows, at, step), advance(&farads, &flows, at, step / 2.0)) else {
                step /= 4.0;
                continue;
            };
            let moved = (0..2).map(|i| ((next[i] - at[i]) / scale[i]).abs()).fold(0.0, f64::max);
            if moved > MOST_MOVE {
                step /= 2.0;
                continue;
            }
            joules += step / 6.0 * (heat(at) + 4.0 * heat(half) + heat(next));
            now += step;
            at = next;
            if moved < MOST_MOVE / 3.0 {
                step *= 1.5;
            }
        }
        Err(Unfit::Slow { seconds: now })
    }
}

/// Points of a turn of the field.
const STEPS: u32 = 48;
/// An edge is followed in steps in which no voltage moves by more than this share.
pub(crate) const MOST_MOVE: f64 = 0.01;
pub(crate) const MOST_STEPS: usize = 100_000;

/// Gate and drain a step later, by a method of second order that does not ring where the
/// drain follows at once (Alexander's SDIRK2). None where the equations do not close.
fn advance(farads: &[f64; 3], flows: &impl Fn([f64; 2]) -> [f64; 2], at: [f64; 2], step: f64) -> Option<[f64; 2]> {
    let share = 1.0 - 0.5f64.sqrt();
    let first = settle(farads, flows, at, at, share * step)?;
    let slope = [0, 1].map(|i| (first[i] - at[i]) / (share * step));
    let base = [0, 1].map(|i| at[i] + (1.0 - share) * step * slope[i]);
    settle(farads, flows, base, first, share * step)
}

/// The voltages `x` with `C (x - base) = step flows(x)`.
pub(crate) fn settle(
    [cgs, cgd, cds]: &[f64; 3],
    flows: &impl Fn([f64; 2]) -> [f64; 2],
    base: [f64; 2],
    guess: [f64; 2],
    step: f64,
) -> Option<[f64; 2]> {
    const NUDGE: f64 = 1e-6;
    let mut x = guess;
    for _ in 0..30 {
        let miss = |x: [f64; 2]| {
            let (f, g, d) = (flows(x), x[0] - base[0], x[1] - base[1]);
            [(cgs * g + cgd * (g - d)) / step - f[0], (cds * d + cgd * (d - g)) / step - f[1]]
        };
        let here = miss(x);
        let (by_gate, by_drain) = (miss([x[0] + NUDGE, x[1]]), miss([x[0], x[1] + NUDGE]));
        let m = [0, 1].map(|i| [(by_gate[i] - here[i]) / NUDGE, (by_drain[i] - here[i]) / NUDGE]);
        let whole = m[0][0] * m[1][1] - m[0][1] * m[1][0];
        let go = [(here[0] * m[1][1] - here[1] * m[0][1]) / whole, (here[1] * m[0][0] - here[0] * m[1][0]) / whole];
        if !go[0].is_finite() || !go[1].is_finite() {
            return None;
        }
        x = [x[0] - go[0], x[1] - go[1]];
        if go[0].abs() + go[1].abs() < 1e-7 {
            return Some(x);
        }
    }
    None
}

/// Effective value of a current of `amps` with a triangle of `ripple` from peak to peak.
pub fn with_ripple(amps: f64, ripple: f64) -> f64 {
    (amps * amps + ripple * ripple / 12.0).sqrt()
}

/// Peak to peak ripple of a coil behind a leg.
pub fn ripple(volts: f64, duty: f64, henries: f64, hertz: f64) -> f64 {
    volts * duty * (1.0 - duty) / (henries * hertz)
}

/// Watts in a resistance of copper that is stated at 20 C: windings, cables, contacts. What a
/// core loses comes on top; packages do not say how much.
pub fn copper_watts(amps_rms: f64, ohms_20: f64, celsius: f64) -> f64 {
    amps_rms * amps_rms * ohms_20 * crate::copper::warmer(celsius)
}

/// Ohms at 20 C of both wires of a cable, of `mm2` each, `metres` from end to end. Strands
/// are twisted and therefore longer by some percent, which counts as nothing here.
pub fn cable_ohms(metres: f64, mm2: f64) -> f64 {
    2.0 * crate::copper::RESISTIVITY * metres / (mm2 * 1e-6)
}
