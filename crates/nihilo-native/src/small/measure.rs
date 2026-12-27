//! The numbers of a board whose firmware lets a bridge pulse.
//!
//! As soon as a motor turns, some tenths of a step of noise go through the control into the current, and even two runs in full with
//! their events some microseconds apart cannot be held against each other reading by reading. So the numbers are compared with the noise
//! switched off in both forms, and behind the first pulse the measure is what more full runs make of it.

use super::{Apart, EVERYTHING, How, LATER, Which, against, beside, events, events_agree, frame, moved, pieces, pulses, split};
use nihilo_ir::{Action, Design, EventKind, NodeReport, Scenario, SimReport, Step};
use serde::Serialize;

/// Seconds by which all comes later in the runs that measure: one between each two of [`super::later`], in a period of 50, 100, 250 us and 1 ms.
const BETWEEN: [f64; 4] = [156.25e-6, 218.75e-6, 593.75e-6, 781.25e-6];
/// So many times as many numbers as of the measuring runs may lie beyond the range of the full runs, and so many steps farther out.
/// Both were written down before anybody had seen a run without noise.
const TIMES: usize = 2;
const FARTHER: f64 = 1.0;
/// Behind the first pulse the readings of each pin are averaged over so many seconds as well. A phase of the control that differs hides in
/// the range above, and what is wrong by the same share all the time shows here: the average may differ by a step, or by so many times what
/// it differs between two full runs.
const SECTION: f64 = 10e-3;
const MEAN_TIMES: f64 = 2.0;
/// What an instrument beside the device shows on the average, such as the torque of a motor, by the same rule. A control that is told too
/// small a current makes it larger until its readings are right again, so that only the motor tells. Of the average itself, and of the most
/// that it shows for one that is hardly any.
const SHOWN_MEAN: f64 = 5e-3;
const SHOWN_MOST: f64 = 1e-3;

/// The scenario with every noise that a part of the device has at 0.
pub fn quiet(d: &Design, sc: &Scenario) -> Scenario {
    let mut out = sc.clone();
    let noise = |name: &str| name == "noise" || name.ends_with("-noise");
    let hushes = |action: &Action| matches!(action, Action::Set { stimulus, .. } | Action::Pulse { stimulus, .. } if noise(stimulus));
    out.steps.retain(|s| !hushes(&s.action));
    let parts =
        (0..d.parts.len()).flat_map(|part| d.def(part).stimuli.iter().filter(|s| noise(&s.name)).map(move |s| (part, s.name.clone())));
    let off = parts.map(|(part, stimulus)| Step { at: 0.0, node: None, action: Action::Set { part, stimulus, value: 0.0, over: 0.0 } });
    out.steps.splice(0..0, off.collect::<Vec<_>>());
    out
}

/// The same scenario for the runs that measure. Nothing if nothing happens in it.
pub fn measuring(sc: &Scenario) -> Vec<Scenario> {
    BETWEEN.into_iter().filter_map(|by| moved(sc, by)).collect()
}

/// Runs of [`quiet`] scenarios.
#[derive(Clone, Copy, Debug)]
pub struct Quiet<'a> {
    /// In full and in the small form, as it is and at the moments of [`super::later`]. The first alone may be enough.
    pub runs: &'a [(SimReport, SimReport)],
    /// In full, of [`measuring`].
    pub measure: &'a [SimReport],
    /// In full, the first scenario with every reading one step higher and one lower, as [`super::Runs::beside`]. They count before the first
    /// pulse, where nothing else says how many hundredths of a volt a step of the converter is in a frame.
    pub beside: &'a [SimReport],
}

/// How many numbers lie beyond the range of the full runs and one step at either end.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Beyond {
    pub all: usize,
    pub beyond: usize,
    /// The farthest, in steps beyond that.
    pub farthest: f64,
}

impl Beyond {
    fn add(&mut self, value: f64, range: impl Iterator<Item = f64>) {
        let (low, high) = range.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| (low.min(v), high.max(v)));
        let out = (low - value).max(value - high) - 1.0;
        self.all += 1;
        // A tenth of a tenth is none in binary.
        if out > 1e-6 {
            self.beyond += 1;
            self.farthest = self.farthest.max(out);
        }
    }
}

/// Behind the first pulse: the four small runs, and the four that measure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Measured {
    pub readings: [Beyond; 2],
    /// Numbers in texts and in frames of a bus.
    pub figures: [Beyond; 2],
    pub means: Means,
}

/// Averages of readings over 10 ms, of a small run against the full one of the same moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Means {
    pub all: usize,
    pub beyond: usize,
    /// The one that is worst against what is allowed: by how many steps, and how many are allowed there.
    pub farthest: f64,
    pub allowed: f64,
}

/// Whether the numbers of the small form are those of the device.
pub fn numbers(d: &Design, quiet: &Quiet) -> Apart {
    let only = |numbers| How { numbers, rest: false, ..EVERYTHING };
    let Some((full, small)) = quiet.runs.first() else {
        return Apart { wrong: vec!["nobody has played it".into()], ..Apart::default() };
    };
    let mut out = against(d, full, small, &[], only(Which::All));
    let shown = shown(d, quiet);
    if out.wrong.is_empty() {
        out.wrong = shown;
        return out;
    }
    let fulls: Vec<&SimReport> = quiet.runs.iter().map(|(full, _)| full).collect();
    out.wrong.clear();
    for (i, (full, small)) in quiet.runs.iter().enumerate() {
        let others: Vec<&SimReport> = fulls.iter().copied().filter(|r| !std::ptr::eq(*r, full)).collect();
        let strict = against(d, full, small, &others, only(Which::BeforePulses));
        let more = if strict.wrong.is_empty() || quiet.beside.is_empty() {
            strict
        } else {
            out.by_a_step = true;
            against(d, full, small, &others, How { beside: quiet.beside, ..only(Which::BeforePulses) })
        };
        let when = if i == 0 { 0.0 } else { LATER.get(i - 1).map_or(0.0, |t| t * 1e6) };
        out.wrong.extend(more.wrong.into_iter().map(|w| if i == 0 { w } else { format!("with all {when} us later, {w}") }));
    }
    let measured = measured(quiet);
    for (what, [small, full]) in [("readings", measured.readings), ("numbers in texts", measured.figures)] {
        if small.beyond > TIMES * full.beyond {
            let (some, all, others, more) = (small.beyond, small.all, full.beyond, full.all);
            out.wrong.push(format!(
                "{some} of {all} {what} behind the first pulse lie beyond those of the full runs, and of other full runs {others} of {more}"
            ));
        } else if small.farthest > full.farthest + FARTHER {
            let (small, full) = (small.farthest, full.farthest);
            out.wrong.push(format!(
                "{what} behind the first pulse lie {small:.0} steps beyond those of the full runs, and of other full runs {full:.0}"
            ));
        }
    }
    out.wrong.extend(shown);
    let means = measured.means;
    if means.beyond > 0 {
        out.wrong.push(format!(
            "{} of {} averages of a pin over 10 ms behind the first pulse differ too much, one by {:.1} steps where {:.1} are allowed",
            means.beyond, means.all, means.farthest, means.allowed
        ));
    }
    out.measured = Some(measured);
    out
}

/// Every small run against the full one of the same moment.
fn shown(d: &Design, quiet: &Quiet) -> Vec<String> {
    let mut out = Vec::new();
    for (node, first) in quiet.runs[0].0.nodes.iter().enumerate() {
        for net in (0..first.nets.len()).filter(|net| beside(d, *net)) {
            let of = |r: &SimReport| r.nodes.get(node).map(|n| n.nets[net].avg_volts);
            let other = quiet.measure.iter().zip(quiet.runs).filter_map(|(more, (full, _))| Some((of(more)? - of(full)?).abs()));
            let most = first.nets[net].held_min_volts.abs().max(first.nets[net].held_max_volts.abs());
            let least = (MEAN_TIMES * other.fold(0.0, f64::max)).max(SHOWN_MOST * most);
            let pairs = quiet.runs.iter().filter_map(|(full, small)| of(full).zip(of(small)));
            if let Some((a, b)) = pairs.into_iter().find(|(a, b)| (a - b).abs() > least.max(SHOWN_MEAN * a.abs())) {
                out.push(format!("{} is at {a:.4} V on the average in full and at {b:.4} V in the small form", d.nets[net].name));
            }
        }
    }
    out
}

fn measured(quiet: &Quiet) -> Measured {
    let mut out = Measured::default();
    let fulls: Vec<&SimReport> = quiet.runs.iter().map(|(full, _)| full).collect();
    let groups = [quiet.runs.iter().map(|(_, small)| small).collect::<Vec<_>>(), quiet.measure.iter().collect()];
    for node in 0..fulls[0].nodes.len() {
        let of = |runs: &[&SimReport]| -> Vec<NodeReport> { runs.iter().filter_map(|r| r.nodes.get(node).cloned()).collect() };
        let (fulls, groups) = (of(&fulls), [of(&groups[0]), of(&groups[1])]);
        for (i, group) in groups.iter().enumerate() {
            readings(&fulls, group, &mut out.readings[i]);
        }
        figures(&fulls, &groups, &mut out.figures);
        means(&fulls, &groups, &mut out.means);
    }
    out
}

/// Every reading of `runs` against those of `fulls` with the same place behind the same event.
fn readings(fulls: &[NodeReport], runs: &[NodeReport], out: &mut Beyond) {
    let first = &fulls[0];
    let Some(pulse) = events(first).iter().position(|(_, e)| *e == EventKind::Pulses) else { return };
    for pin in first.readings.iter().map(|r| r.pin) {
        let of = |n: &NodeReport| -> (Vec<Vec<(f64, u32)>>, usize) {
            (pieces(n, pin).into_iter().map(<[_]>::to_vec).collect(), events_agree(first, n))
        };
        let fulls: Vec<_> = fulls.iter().map(of).collect();
        for (run, same) in runs.iter().map(of) {
            for (event, piece) in run.iter().enumerate().take(same + 1).skip(pulse + 1) {
                let theirs: Vec<&Vec<(f64, u32)>> = fulls.iter().filter(|(_, same)| event <= *same).map(|(all, _)| &all[event]).collect();
                for (i, (_, code)) in piece.iter().enumerate() {
                    let mut range = theirs.iter().filter_map(|all| all.get(i)).map(|(_, code)| f64::from(*code)).peekable();
                    if range.peek().is_some() {
                        out.add(f64::from(*code), range);
                    }
                }
            }
        }
    }
}

/// The averages of each pin behind the first pulse, over every whole [`SECTION`] behind an event. Which readings belong to one is what the
/// first full run says, so all runs take those with the same place.
fn means(fulls: &[NodeReport], [small, more]: &[Vec<NodeReport>; 2], out: &mut Means) {
    let first = &fulls[0];
    let begun = events(first);
    let Some(pulse) = begun.iter().position(|(_, e)| *e == EventKind::Pulses) else { return };
    for pin in first.readings.iter().map(|r| r.pin) {
        for (event, piece) in pieces(first, pin).into_iter().enumerate().skip(pulse + 1) {
            let place = |at: f64| ((at - begun[event - 1].0) / SECTION) as usize;
            for section in piece.chunk_by(|a, b| place(a.0) == place(b.0)).filter(|s| s.len() > 1) {
                let from = piece.partition_point(|r| r.0 < section[0].0);
                let last = section[section.len() - 1].0;
                // The last one before an event or the end is hardly ever whole.
                let gap = section[1].0 - section[0].0;
                if place(last + 1.5 * gap) == place(last) {
                    continue;
                }
                let of = |n: &NodeReport| {
                    let codes = pieces(n, pin).get(event).filter(|_| events_agree(first, n) >= event)?.get(from..from + section.len())?;
                    Some(codes.iter().map(|(_, code)| f64::from(*code)).sum::<f64>() / section.len() as f64)
                };
                let full: Vec<Option<f64>> = fulls.iter().map(of).collect();
                let apart = |runs: &[NodeReport]| -> Vec<f64> {
                    runs.iter().zip(&full).filter_map(|(n, full)| Some((of(n)? - (*full)?).abs())).collect()
                };
                let allowed = apart(more).into_iter().fold(0.0, f64::max) * MEAN_TIMES;
                let allowed = allowed.max(1.0);
                for off in apart(small) {
                    out.all += 1;
                    out.beyond += usize::from(off > allowed);
                    if out.all == 1 || off - allowed > out.farthest - out.allowed {
                        (out.farthest, out.allowed) = (off, allowed);
                    }
                }
            }
        }
    }
}

/// As [`readings`] for the numbers in the lines, which are counted from the begin.
fn figures(fulls: &[NodeReport], groups: &[Vec<NodeReport>; 2], out: &mut [Beyond; 2]) {
    let first = &fulls[0];
    let pulse = pulses(first);
    for part in first.consoles.keys() {
        let lines = |n: &NodeReport| -> Vec<String> { n.consoles.get(part).map_or("", String::as_str).lines().map(String::from).collect() };
        let theirs: Vec<Vec<String>> = fulls.iter().map(lines).collect();
        let ours: Vec<(usize, Vec<String>)> = groups
            .iter()
            .enumerate()
            .flat_map(|(group, runs)| runs.iter().map(move |n| (group, n)))
            .map(|(group, n)| (group, lines(n)))
            .collect();
        let times = first.lines.get(part).map_or(&[][..], Vec::as_slice);
        for i in (0..theirs[0].len()).filter(|i| times.get(*i).is_some_and(|at| *at >= pulse)) {
            let full: Vec<&str> = theirs.iter().filter_map(|l| l.get(i)).map(String::as_str).collect();
            let run: Vec<(usize, &str)> = ours.iter().filter_map(|(group, l)| Some((*group, l.get(i)?.as_str()))).collect();
            let all: Vec<&str> = full.iter().copied().chain(run.iter().map(|(_, text)| *text)).collect();
            let values = values(&all);
            let range: Vec<&Vec<f64>> = values[..full.len()].iter().flatten().collect();
            for ((group, _), own) in run.iter().zip(&values[full.len()..]) {
                for (k, value) in own.iter().flatten().enumerate() {
                    out[*group].add(*value, range.iter().map(|of| of[k]));
                }
            }
        }
    }
}

/// The numbers of each line in steps, `None` for one that does not say the same as the first but for its numbers. In a frame each word of
/// two bytes is one, its lowest byte first, or the one of them that differs between any two. Nobody says where a number ends; a longer one
/// is held by its lowest word, and two that were taken for one would hide in each other: the sign of the second is the largest part of it.
fn values(lines: &[&str]) -> Vec<Option<Vec<f64>>> {
    let Some((head, bytes)) = frame(lines[0]) else {
        let (words, first) = split(lines[0]);
        let of = |line: &&str| Some(split(line)).filter(|(w, all)| *w == words && all.len() == first.len());
        return lines.iter().map(|l| of(l).map(|(_, all)| all.iter().zip(&first).map(|(f, one)| f.value / one.step).collect())).collect();
    };
    let of = |line: &&str| frame(line).filter(|(h, b)| *h == head && b.len() == bytes.len()).map(|(_, b)| b);
    let all: Vec<Option<Vec<u8>>> = lines.iter().map(of).collect();
    let differs = |i: usize| all.iter().flatten().any(|b| b[i] != bytes[i]);
    let word = |i: usize| {
        let (low, high) = (differs(i), i + 1 < bytes.len() && differs(i + 1));
        (low || high).then_some(i + usize::from(!low)..i + 1 + usize::from(high))
    };
    let fields: Vec<_> = (0..bytes.len()).step_by(2).filter_map(word).collect();
    // How far it is above that of the first, over the end and round.
    let above = |b: &[u8], field: &std::ops::Range<usize>| {
        let of = |b: &[u8]| b[field.clone()].iter().rev().fold(0u64, |n, b| n << 8 | u64::from(*b));
        let spare = 64 - 8 * field.len() as u32;
        ((of(b).wrapping_sub(of(&bytes)) << spare) as i64 >> spare) as f64
    };
    all.iter().map(|b| b.as_ref().map(|b| fields.iter().map(|f| above(b, f)).collect())).collect()
}

#[cfg(test)]
mod tests {
    use super::super::LATER;
    use super::{BETWEEN, values};

    fn of(lines: &[&str]) -> Vec<Vec<f64>> {
        values(lines).into_iter().map(Option::unwrap).collect()
    }

    /// Four bytes of a position, two of a speed and two of a torque, as a joint sends them. A speed that goes through zero is one step
    /// off, and does not hide how far off the torque is.
    #[test]
    fn numbers_beside_each_other_in_a_frame_are_not_one() {
        let all = of(&["181##1FEFF000000001000", "181##101000100FFFF2000", "181##1FDFF000001001100"]);
        assert_eq!(all[0], [0.0; 4]);
        assert_eq!(all[1], [3.0, 1.0, -1.0, 16.0]);
        assert_eq!(all[2], [-1.0, 0.0, 1.0, 1.0]);
    }

    /// A single byte that differs is a number by itself.
    #[test]
    fn a_byte_in_a_frame_is_a_number() {
        assert_eq!(of(&["181##1001F00", "181##1002100"])[1], [2.0]);
        assert_eq!(of(&["181##1001F", "181##1001E"])[1], [-1.0]);
    }

    /// The firmware of a joint sets its currents every 50 us and its speed in every fifth of these turns. The moments were 0, 262.5, 525 and
    /// 787.5 us: 0, 12.5, 25 and 37.5 us of 250, so that all four runs showed one of five ways in which it begins to turn.
    #[test]
    fn the_moments_lie_all_over_the_periods_of_a_control() {
        for period in [50e-6, 100e-6, 250e-6, 1e-3] {
            let phase = |t: &f64| (t / period).fract();
            let mut four: Vec<f64> = [0.0].iter().chain(&LATER).map(phase).collect();
            four.sort_by(f64::total_cmp);
            let ends = four[1..].iter().copied().chain([1.0]);
            for (from, to) in four.iter().zip(ends) {
                assert!(to - from < 0.4, "{period}: {four:?}");
                assert_eq!(BETWEEN.iter().map(phase).filter(|p| *p > from + 1e-6 && *p < to - 1e-6).count(), 1, "{period}: {from} to {to}");
            }
        }
    }
}
