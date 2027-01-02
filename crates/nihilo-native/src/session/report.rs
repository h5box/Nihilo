//! From the numbers of the runtime to reports.

use super::Heard;
use super::wire::Reader;
use crate::number::Numbers;
use nihilo_ir::{
    BITES_TOLD, Beside, Design, ElementKind, Event, EventKind, Fight, FirmwareUse, Frame, Laborious, Left, LogLine, Loose, Misused, NetId,
    NetStress, NodeReport, PartClass, PartId, PartStress, PinKind, PinRef, PinStress, Pulses, Read, Readings, Restless, Strain, SupplyUse,
    Together, Tried, Warmth, Wave, Wear,
};
use std::ops::Range;

/// What `rt/serve.c` recorded about one event of a device, in its words.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    pub at: u64,
    pub node: i32,
    pub due: u8,
    pub what: u8,
    pub part: u16,
    pub detail: i32,
}

/// What does not change from report to report.
pub struct Layout<'a> {
    pub d: &'a Design,
    pub numbers: &'a Numbers,
    /// Parts that show text.
    pub consoles: &'a [bool],
    pub now: u64,
}

const PICOSECOND: f64 = 1e12;
/// Windows for the heat of a transistor, `NH_WIDTHS` and `NH_NARROWEST` in `rt/nh_circuit.h`, and the W below which nobody asks.
const STRAIN_WIDTHS: usize = 11;
const STRAIN_NARROWEST: f64 = 1e-4;
const STRAIN_WATTS: f64 = 1e-3;
/// What a usual processor does in a second, in the unit of `nh_circuit_work` in `rt/nh_circuit.h`.
const WORK_PER_SECOND: f64 = 8e7;

impl Layout<'_> {
    /// The report on one device. `None`: that is not what the runtime writes.
    pub fn node(&self, r: &mut Reader) -> Option<(NodeReport, Vec<Seen>)> {
        let (origin, counted_from) = (r.u64()?, r.u64()?);
        let seconds = |t: u64| (t as f64 - origin as f64) / PICOSECOND;
        let span = self.now.checked_sub(counted_from)? as f64 / PICOSECOND;
        let mut n = NodeReport { log: self.log(r, seconds)?, ..NodeReport::default() };
        for (part, shows) in self.d.parts.iter().zip(self.consoles) {
            let (text, last, mut ends) = (r.text()?, seconds(r.u64()?), Reader(r.text()?));
            // A display is read only if somebody expects a text of it.
            let unread = text.is_empty() && self.d.defs[part.def].class == PartClass::Display;
            if *shows && !unread {
                let mut lines: Vec<f64> = std::iter::from_fn(|| ends.u64().map(seconds)).collect();
                lines.extend(text.last().filter(|b| **b != b'\n').map(|_| last));
                n.consoles.insert(part.path.clone(), String::from_utf8_lossy(text).into_owned());
                n.lines.insert(part.path.clone(), lines);
            }
        }
        // Over no time at all an average is what it began with: nothing.
        let mean = |total: f64| if span > 0.0 { total / span } else { 0.0 };
        n.supply = SupplyUse {
            avg_amps: mean(r.f64()?),
            peak_amps: r.f64()?,
            joules: r.f64()?,
            peak_at: seconds(r.u64()?),
            ..SupplyUse::default()
        };
        for _ in &self.d.parts {
            n.parts.push(part(r, mean, seconds)?);
        }
        (n.pins, n.nowhere, n.hanging) = self.pins(r)?;
        let mut work = Vec::new();
        for net in 0..self.numbers.net_count() {
            let stress = net_stress(r, span, origin)?;
            work.push(r.f64()?);
            let stress = NetStress { fight: self.fight(r, seconds)?, ..stress };
            if net < self.d.nets.len() {
                n.nets.push(stress);
            }
        }
        for net in 0..self.numbers.net_count() {
            let fastest = r.f64()?;
            if let Some(stress) = n.nets.get_mut(net) {
                stress.fastest = fastest;
            }
        }
        work.truncate(self.d.nets.len());
        n.laborious = self.laborious(&work, span);
        n.pins.iter_mut().for_each(|s| {
            self.lasting(s, &n.nets);
            self.above_own_supply(s, &n.nets);
            self.above_own_ground(s, &n.nets);
        });
        while r.u32()? == 1 {
            n.warmth.push(Warmth { part: r.u32()? as usize, now_c: r.f64()?, min_c: r.f64()?, max_c: r.f64()? });
        }
        for list in [&mut n.undebugged, &mut n.unseen] {
            while r.u32()? == 1 {
                let (pin, after) = (r.u32()? as usize, r.u64()? as f64 / PICOSECOND);
                let part = (0..self.d.parts.len()).rfind(|part| self.numbers.first_pin(*part) <= pin)?;
                list.push(Misused { pin: PinRef { part, pin: pin - self.numbers.first_pin(part) }, after });
            }
            list.sort_by_key(|u| u.pin);
        }
        while r.u32()? == 1 {
            let (part, element) = (r.u32()? as usize, r.u32()? as usize);
            for w in 0..STRAIN_WIDTHS {
                let (joules, volts, from, seconds) = (r.f64()?, r.f64()?, seconds(r.u64()?), STRAIN_NARROWEST * (1u32 << w) as f64);
                if joules > STRAIN_WATTS * seconds {
                    n.strains.push(Strain { part, element, seconds, joules, volts, from });
                }
            }
        }
        while r.u32()? == 1 {
            let (part, at, bytes, times, cycles) = (r.u32()? as usize, r.u32()?, r.u32()?, r.u64()?, r.f64()?);
            let mut last = [0.0; 4];
            for t in &mut last {
                *t = seconds(r.u64()?);
            }
            n.worn.push(Wear { part, at, bytes, times, cycles, last });
        }
        n.worn.sort_by_key(|w| (w.part, w.at, w.bytes));
        while r.u32()? == 1 {
            n.firmware.push(firmware(r, mean, seconds)?);
        }
        while r.u32()? == 1 {
            n.frames.push(frame(r, seconds)?);
        }
        let (waves, step) = (r.u32()?, r.u64()? as f64 / PICOSECOND);
        for _ in 0..waves {
            n.waves.push(wave(r, step, seconds)?);
        }
        let mut readings = Reader(r.text()?);
        while !readings.0.is_empty() {
            let (at, pin, code) = (seconds(readings.u64()?), readings.u32()? as usize, readings.u32()?);
            let part = (0..self.d.parts.len()).rfind(|part| self.numbers.first_pin(*part) <= pin)?;
            let pin = PinRef { part, pin: pin - self.numbers.first_pin(part) };
            match n.readings.iter_mut().find(|of| of.pin == pin) {
                Some(of) => of.codes.push((at, code)),
                None => n.readings.push(Readings { pin, codes: vec![(at, code)] }),
            }
        }
        n.readings.sort_by_key(|of| of.pin);
        let mut events = Reader(r.text()?);
        while !events.0.is_empty() {
            let (at, what, kind, _) = (seconds(events.u64()?), events.u64()?, events.u32()?, events.u32()?);
            let what = match (kind, what) {
                (0, what) => EventKind::Asked(what),
                (1, what) => EventKind::Jolted(what),
                (2, u64::MAX) => EventKind::Pulses,
                (2, what) => EventKind::Gates(what),
                _ => return None,
            };
            n.events.push(Event { at, what });
        }
        // That a bridge has come to rest is known some time later only.
        n.events.sort_by(|a, b| a.at.total_cmp(&b.at));
        n.unread = r.u64()?;
        n.tried = tried(r, self.d.nets.len(), seconds)?;
        Some((n, seen(Reader(r.text()?))?))
    }

    fn pin(&self, number: f64) -> Option<PinRef> {
        let all = |part: PartId| (0..self.d.parts[part].pins.len()).map(move |pin| PinRef { part, pin });
        (0..self.d.parts.len()).flat_map(all).nth(number as usize)
    }

    fn fight(&self, r: &mut Reader, moment: impl Fn(u64) -> f64) -> Option<Option<Fight>> {
        let (times, seconds, longest, from) = (r.f64()?, r.f64()?, r.f64()?, r.f64()?);
        let (high, low, volts, amps) = (r.f64()?, r.f64()?, r.f64()?, r.f64()?);
        if times == 0.0 {
            return Some(None);
        }
        let (high, low, from) = (self.pin(high)?, self.pin(low)?, moment(from as u64));
        Some(Some(Fight { times: times as u64, seconds, longest, from, high, low, volts, amps }))
    }

    /// The circuit that takes most of the work, if that is more than a processor does in the same time. All nets of
    /// one circuit bring the same number.
    fn laborious(&self, work: &[f64], span: f64) -> Option<Laborious> {
        let most = work.iter().copied().fold(0.0, f64::max);
        if most <= WORK_PER_SECOND * span || span <= 0.0 {
            return None;
        }
        let mut each = work.to_vec();
        each.sort_by(f64::total_cmp);
        each.dedup();
        let inside = |net: &NetId| work[*net] == most;
        let pins = |net: NetId| self.d.parts.iter().flat_map(|p| &p.pins).filter(|n| **n == Some(net)).count();
        let bridges = |p: PartId| self.d.parts[p].elements.iter().any(|e| e.kind == ElementKind::Bridge);
        Some(Laborious {
            net: (0..work.len()).filter(inside).max_by_key(|&net| (pins(net), std::cmp::Reverse(net)))?,
            bridges: (0..self.d.parts.len()).filter(|&p| bridges(p) && self.d.parts[p].pins.iter().flatten().any(inside)).collect(),
            share: most / each.iter().sum::<f64>(),
            pace: most / WORK_PER_SECOND / span,
        })
    }

    /// Datasheets count from the ground of the part, which need not be that of the device: a chip that
    /// guards a cell stands on the cell's minus. What both nets went through does not say what was
    /// between them at one time, only what has been between them at least; no pin is blamed for more.
    fn above_own_ground(&self, s: &mut PinStress, nets: &[NetStress]) {
        let own = self.d.ground_pin(s.pin).and_then(|pin| self.d.parts[s.pin.part].pins[pin]).filter(|net| !self.d.is_zero(*net));
        if let Some(own) = own.and_then(|net| nets.get(net)) {
            let (a, b) = (s.min_volts - own.min_volts, s.max_volts - own.max_volts);
            (s.min_volts, s.max_volts) = (a.min(b), a.max(b));
        }
    }

    /// At a `passive` pin nothing leads a spike away that is shorter than any real one, so it does not count.
    fn lasting(&self, s: &mut PinStress, nets: &[NetStress]) {
        let net = self.d.parts[s.pin.part].pins[s.pin.pin].and_then(|n| nets.get(n));
        if let Some(net) = net.filter(|_| self.d.def(s.pin.part).pins[s.pin.pin].kind == PinKind::Passive) {
            (s.min_volts, s.max_volts) = (net.held_min_volts, net.held_max_volts);
        }
    }

    /// The circuit follows how far a pin lies above its supply only where it has a cell. Of a `passive` one the extremes of
    /// both nets say how far it has been above it at least.
    fn above_own_supply(&self, s: &mut PinStress, nets: &[NetStress]) {
        let passive = self.d.def(s.pin.part).pins[s.pin.pin].kind == PinKind::Passive;
        let net = self.d.parts[s.pin.part].pins[s.pin.pin].and_then(|n| nets.get(n));
        if let Some((own, supply)) = net.zip(self.d.supply_net(s.pin).and_then(|n| nets.get(n))).filter(|_| passive) {
            s.over_supply_volts = (own.max_volts - supply.max_volts).max(own.min_volts - supply.min_volts).max(0.0);
        }
    }

    /// See [`super::Heard`].
    pub fn heard(&self, r: &mut Reader) -> Option<Heard> {
        let log = self.log(r, |t| t as f64 / PICOSECOND)?;
        let mut text = Vec::new();
        for part in 0..self.d.parts.len() {
            let bytes = r.text()?;
            if !bytes.is_empty() {
                text.push((part, bytes.to_vec()));
            }
        }
        Some(Heard { log, text })
    }

    fn log(&self, r: &mut Reader, seconds: impl Fn(u64) -> f64) -> Option<Vec<LogLine>> {
        let mut lines = Vec::new();
        for _ in 0..r.u64()? {
            let (at, part, fault) = (r.u64()?, r.u32()? as usize, r.u32()? != 0);
            let text = String::from_utf8_lossy(r.text()?).into_owned();
            lines.push(LogLine { at: seconds(at), part: self.d.parts.get(part)?.path.clone(), text, fault });
        }
        match r.u64()? {
            0 => {}
            lost => {
                let text = format!("{lost} more notes are not shown");
                lines.push(LogLine { at: seconds(self.now), part: String::new(), text, fault: false });
            }
        }
        Some(lines)
    }

    /// Every digital, analog and supply pin of real parts that is on a net, and what else has a limit of volts, `NodeReport::nowhere` and `::hanging`.
    fn pins(&self, r: &mut Reader) -> Option<(Vec<PinStress>, Vec<PinRef>, Vec<PinRef>)> {
        let count = self.d.parts.iter().map(|p| p.pins.len()).sum();
        let told: Vec<u32> = (0..count).map(|_| r.u32()).collect::<Option<_>>()?;
        let mut told = told.into_iter();
        let (mut all, mut nowhere, mut hanging) = (Vec::new(), Vec::new(), Vec::new());
        for (id, part) in self.d.parts.iter().enumerate() {
            let def = self.d.def(id);
            for (pin, net) in part.pins.iter().enumerate() {
                let kind = def.pins[pin].kind;
                let (at, told) = (PinRef { part: id, pin }, told.next()?);
                let stress = pin_stress(r, at)?;
                let (apart, from) = (r.f64()?, r.f64()?);
                let from = if from < 0.0 { None } else { Some(self.pin(from)?) };
                let stress = PinStress { held: told & 1 != 0, read: (apart > 0.0).then_some(Read { apart, from }), ..stress };
                if told & 2 != 0 && def.class == PartClass::Mcu && net.is_none_or(|n| self.d.nets[n].pins.len() < 2) {
                    nowhere.push(at);
                }
                if told & 4 != 0 {
                    hanging.push(at);
                }
                let limited =
                    kind == PinKind::Passive && (def.pins[pin].absolute.is_some() || def.pins[pin].absolute_over_supply.is_some());
                let counts = kind.is_digital() || limited || matches!(kind, PinKind::Analog | PinKind::PowerIn | PinKind::PowerOut);
                if net.is_some() && counts && !def.is_virtual() {
                    all.push(stress);
                }
            }
        }
        Some((all, nowhere, hanging))
    }
}

fn part(r: &mut Reader, mean: impl Fn(f64) -> f64, moment: impl Fn(u64) -> f64) -> Option<PartStress> {
    let (coulombs, peak_amps, peak_volts, joules, peak_watts) = (r.f64()?, r.f64()?, r.f64()?, r.f64()?, r.f64()?);
    let (times, with, seconds, amps, heat) = (r.f64()?, r.f64()?, r.f64()?, r.f64()?, r.f64()?);
    let together = (times > 0.0).then(|| Together { with: with as usize, times: times as u64, seconds, amps, watts: mean(heat) });
    let (seconds, from, volts, across, on) = (r.f64()?, r.f64()?, r.f64()?, r.f64()?, r.f64()?);
    let loose = (seconds > 0.0).then(|| Loose { from: moment(from as u64), seconds, volts, across, on: on > 0.0 });
    let gate_volts = Some(r.f64()?).filter(|v| *v > 0.0);
    let beside = Beside { avg_amps: mean(r.f64()?), peak_amps: r.f64()?, peak_volts: r.f64()?, second_amps: 0.0 };
    let beside = Some(beside).filter(|b| b.peak_amps > 0.0 || b.peak_volts > 0.0);
    let (avg_amps, avg_watts) = (mean(coulombs), mean(joules));
    Some(PartStress {
        avg_amps,
        peak_amps,
        peak_volts,
        avg_watts,
        peak_watts,
        together,
        loose,
        gate_volts,
        beside,
        ..PartStress::default()
    })
}

fn pin_stress(r: &mut Reader, pin: PinRef) -> Option<PinStress> {
    Some(PinStress {
        pin,
        min_volts: r.f64()?,
        max_volts: r.f64()?,
        over_supply_volts: r.f64()?,
        drive_amps: r.f64()?,
        clamp_amps: r.f64()?,
        clamp_sustained_amps: r.f64()?,
        clamp_coulombs: r.f64()?,
        doubtful: r.f64()? as u64,
        held: false,
        read: None,
    })
}

fn net_stress(r: &mut Reader, span: f64, origin: u64) -> Option<NetStress> {
    let some = |v: f64| (!v.is_nan()).then_some(v);
    let (min_volts, max_volts, volt_seconds, final_volts) = (r.f64()?, r.f64()?, r.f64()?, r.f64()?);
    let (held_min_volts, held_max_volts) = (r.f64()?, r.f64()?);
    let settled_at = some(r.f64()?).map(|t| t - origin as f64 / PICOSECOND);
    let (settled_min_volts, settled_max_volts) = (r.f64()?, r.f64()?);
    let (lowest_high, highest_low) = (some(r.f64()?), some(r.f64()?));
    let (rise_seconds, fall_seconds, rises, falls) = (r.f64()?, r.f64()?, r.f64()?, r.f64()?);
    let swings = r.f64()? as u64;
    let avg_volts = if span > 0.0 { volt_seconds / span } else { final_volts };
    let edges = (rises + falls) as u64;
    Some(NetStress {
        min_volts,
        max_volts,
        held_min_volts,
        held_max_volts,
        avg_volts,
        final_volts,
        edges,
        swings,
        rise_seconds,
        fall_seconds,
        lowest_high,
        highest_low,
        settled_at,
        settled_min_volts,
        settled_max_volts,
        fastest: 0.0,
        fight: None,
    })
}

/// What the runtime tells about one core.
fn firmware(r: &mut Reader, mean: impl Fn(f64) -> f64, seconds: impl Fn(u64) -> f64) -> Option<FirmwareUse> {
    let chip = r.u32()? as usize;
    let busy = mean(r.u64()? as f64 / PICOSECOND);
    let (longest, from) = (r.u64()? as f64 / PICOSECOND, r.u64()?);
    let at = if longest > 0.0 { seconds(from) } else { 0.0 };
    let restless = Restless { longest, at, other: r.u64()? as f64 / PICOSECOND, times: r.u64()? };
    let instructions = r.u64()?;
    let (lowest, watched, bites) = (r.u32()?, r.u32()? != 0, r.u32()?);
    let mut bitten = [0.0; BITES_TOLD];
    for (i, at) in bitten.iter_mut().enumerate() {
        let t = r.u64()?;
        *at = if i < bites as usize { seconds(t) } else { 0.0 };
    }
    let (flash_bytes, flash_total) = (r.u32()?, r.u32()?);
    let (ram_base, stack_top, stack_limit) = (r.u32()?, r.u32()?, r.u32()?);
    let ram_total = stack_top.wrapping_sub(ram_base);
    let stack_bytes = if lowest == u32::MAX { 0 } else { stack_top.saturating_sub(lowest) };
    let ram_bytes = stack_limit.wrapping_sub(ram_base).wrapping_add(stack_bytes);
    Some(FirmwareUse {
        chip,
        busy,
        restless,
        instructions,
        flash_bytes,
        flash_total,
        ram_bytes,
        ram_total,
        stack_bytes,
        watched,
        bites,
        bitten,
    })
}

/// Only a small form knows what is taken from its supplies. Those inside of parts are numbered behind the nets of the board.
fn tried(r: &mut Reader, nets: usize, seconds: impl Fn(u64) -> f64) -> Option<Option<Tried>> {
    let mut amps = Vec::new();
    while r.u32()? == 1 {
        amps.push((r.u32()? as usize, r.f64()?));
    }
    let left = match r.u32()? {
        0 => None,
        _ => Some(Left { at: seconds(r.u64()?), net: r.u32()? as usize, taken: r.u32()? != 0, number: r.f64()? }),
    };
    let small = !amps.is_empty();
    amps.retain(|(net, _)| *net < nets);
    Some(small.then_some(Tried { amps, left }))
}

fn frame(r: &mut Reader, seconds: impl Fn(u64) -> f64) -> Option<Frame> {
    let (at, part, width, height) = (r.u64()?, r.u32()? as usize, r.u16()? as u32, r.u16()? as u32);
    let channels = u8::try_from(r.u64()?).ok()?;
    Some(Frame { part, at: seconds(at), width, height, channels, pixels: base64(r.text()?) })
}

fn wave(r: &mut Reader, step: f64, seconds: impl Fn(u64) -> f64) -> Option<Wave> {
    let net = r.u32()? as usize;
    let mut curve = Reader(r.text()?);
    let mut points = Vec::with_capacity(curve.0.len() / 16);
    let mut borders = Vec::new();
    while !curve.0.is_empty() {
        match (seconds(curve.u64()?), curve.f64()?) {
            // Points without a voltage enclose what was thinned out.
            (_, volts) if volts.is_nan() => borders.push(points.len()),
            point => points.push(point),
        }
    }
    let stretches: Vec<(usize, usize)> =
        borders.as_chunks().0.iter().map(|[from, to]| (*from, *to)).filter(|(from, to)| from < to).collect();
    Some(Wave { net, points, pulses: (!stretches.is_empty()).then_some(Pulses { step, stretches }) })
}

fn seen(mut r: Reader) -> Option<Vec<Seen>> {
    let mut all = Vec::with_capacity(r.0.len() / 24);
    while !r.0.is_empty() {
        let (at, node, due, what, part, detail) = (r.u64()?, r.u32()? as i32, r.u8()?, r.u8()?, r.u16()?, r.u32()? as i32);
        r.u32()?;
        all.push(Seen { at, node, due, what, part, detail });
    }
    Some(all)
}

pub fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let digits = |three: &[u8], shifts: Range<u32>| {
        let word = three.iter().fold(0, |w, b| w << 8 | *b as u32) << (8 * (3 - three.len()));
        shifts.map(move |i| DIGITS[(word >> (18 - 6 * i) & 63) as usize] as char)
    };
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let used = three.len() as u32 + 1;
        out.extend(digits(three, 0..used));
        out.extend((used..4).map(|_| '='));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::base64;

    /// The vectors of RFC 4648.
    #[test]
    fn base64_of_short_texts() {
        let expected = ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg==", "Zm9vYmE=", "Zm9vYmFy"];
        for (length, expected) in expected.iter().enumerate() {
            assert_eq!(base64(&b"foobar"[..length]), *expected);
        }
        assert_eq!(base64(&[0xff, 0xfb, 0xf0]), "//vw");
    }
}
