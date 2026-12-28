//! Voltages over time, made small enough for a page: all of a slow signal, of a
//! fast one its range and a close look at the moments that matter. And what can
//! be read out of them: the shape of the edges.

use super::pack::{Numbers, blob};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{NetId, Wave};
use serde::Serialize;

/// Points that all waves of a page may have together.
pub const POINTS: usize = 1_000_000;
/// Steps of the range of a wave that is too long to be there completely.
const HULL_STEPS: usize = 2000;
/// Steps between the lowest and the highest voltage of a wave.
const LEVELS: f64 = 8000.0;
/// No voltage is told finer than this.
const FINEST_VOLTS: f64 = 1e-6;
const NANO: f64 = 1e9;

type Point = (f64, f64);

/// One wave as the page reads it.
#[derive(Clone, Debug, Serialize)]
pub struct Packed {
    /// The name of its curve.
    pub id: String,
    pub low: f64,
    pub high: f64,
    /// Voltages are whole multiples of this above `low`.
    pub unit: f64,
    /// Stretches with every recorded point: steps in nanoseconds and in units.
    pub pieces: Vec<String>,
    /// Between the pieces only the range is there. None: there is no between.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hull: Option<Hull>,
}

/// Lowest and highest voltage of every step, in units.
#[derive(Clone, Debug, Serialize)]
pub struct Hull {
    pub step: f64,
    pub ranges: String,
}

/// Largest number of points a wave may keep so that all together stay below
/// `most`; what short waves leave over is for the long ones.
pub fn share(lengths: &[usize], most: usize) -> usize {
    let mut sorted = lengths.to_vec();
    sorted.sort_unstable();
    let mut left = most;
    for (i, n) in sorted.iter().enumerate() {
        let each = left / (sorted.len() - i);
        if *n > each {
            return each;
        }
        left -= n;
    }
    usize::MAX
}

/// The waves of one device in one run. A wave of more than `most` points, or one that
/// was not recorded completely, is there completely only around the given moments.
pub fn pack(waves: &[Wave], moments: &[f64], most: usize, id: impl Fn(NetId) -> String) -> (Vec<Packed>, Vec<(f64, f64)>) {
    let is_long = |w: &&Wave| w.points.len() > most || w.pulses.is_some();
    let long: Vec<&Wave> = waves.iter().filter(is_long).collect();
    let windows = windows(&long, moments, most);
    let end = waves.iter().filter_map(|w| w.points.last()).map(|p| p.0).fold(0.0, f64::max);
    let packed = waves.iter().filter(|w| !w.points.is_empty()).map(|w| one(w, id(w.net), is_long(&w).then_some(&windows[..]), end));
    (packed.collect(), if long.is_empty() { Vec::new() } else { windows })
}

fn one(w: &Wave, id: String, windows: Option<&[(f64, f64)]>, end: f64) -> Packed {
    let (low, high) = range(&w.points);
    let unit = ((high - low) / LEVELS).max(FINEST_VOLTS);
    let level = |v: f64| ((v - low) / unit).round() as i64;
    let piece = |points: &[Point]| {
        let mut out = Numbers::default();
        out.put(points.len() as u64);
        let (mut time, mut volts) = (0u64, 0i64);
        for (t, v) in points {
            // Steps cannot run backwards, whatever rounding does.
            let (t, v) = (((t * NANO).round() as u64).max(time), level(*v));
            out.put(t - time);
            out.put_signed(v - volts);
            (time, volts) = (t, v);
        }
        out.text()
    };
    let (pieces, hull) = match windows {
        None => (vec![piece(&w.points)], None),
        Some(windows) => {
            let cut = windows.iter().map(|(from, to)| piece(within(w, *from, *to)));
            (cut.collect(), Some(hull(&w.points, end, level)))
        }
    };
    Packed { id, low, high, unit, pieces, hull }
}

fn range(points: &[Point]) -> (f64, f64) {
    points.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.1), b.max(p.1)))
}

/// The points between two moments and the next one on either side, from the piece in
/// which they are all there.
fn within(w: &Wave, from: f64, to: f64) -> &[Point] {
    let holds = |p: &&[Point]| p.first().is_some_and(|a| a.0 <= from) && p.last().is_some_and(|b| b.0 >= to);
    let points = w.pieces().map(|(_, p)| p).find(holds).unwrap_or(&w.points);
    let first = points.partition_point(|p| p.0 < from).saturating_sub(1);
    let last = (points.partition_point(|p| p.0 <= to) + 1).min(points.len());
    &points[first..last.max(first)]
}

/// Around every moment as much time as the busiest wave has points for. None where one
/// of them was not recorded completely.
fn windows(long: &[&Wave], moments: &[f64], most: usize) -> Vec<(f64, f64)> {
    let each = most / moments.len().max(1);
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut moments = moments.to_vec();
    moments.sort_by(f64::total_cmp);
    for m in moments {
        let mut window = (0.0f64, f64::INFINITY);
        for w in long {
            let around = |p: &&[Point]| p.first().is_some_and(|a| a.0 <= m) && p.last().is_some_and(|b| b.0 >= m);
            let Some(points) = w.pieces().map(|(_, p)| p).find(around) else {
                window = (0.0, 0.0);
                break;
            };
            let at = points.partition_point(|p| p.0 < m);
            let first = at.saturating_sub(each / 8);
            let last = first.saturating_add(each).min(points.len() - 1);
            window = (window.0.max(points[first].0), window.1.min(points[last].0));
        }
        match out.last_mut() {
            Some(before) if before.1 >= window.0 => before.1 = before.1.max(window.1),
            _ if window.1 > window.0 => out.push(window),
            _ => {}
        }
    }
    out
}

fn hull(points: &[Point], end: f64, level: impl Fn(f64) -> i64) -> Hull {
    let step = (end / HULL_STEPS as f64).max(1.0 / NANO);
    let mut out = Numbers::default();
    let (mut i, mut before) = (0, 0);
    for k in 0..HULL_STEPS {
        let (from, to) = (step * k as f64, step * (k + 1) as f64);
        while i + 1 < points.len() && points[i + 1].0 <= from {
            i += 1;
        }
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        let mut see = |v: f64| (low, high) = (low.min(v), high.max(v));
        see(value(points, i, from));
        let mut j = i;
        while j + 1 < points.len() && points[j + 1].0 <= to {
            j += 1;
            see(points[j].1);
        }
        see(value(points, j, to));
        let (low, high) = (level(low), level(high));
        out.put_signed(low - before);
        out.put((high - low) as u64);
        before = low;
    }
    Hull { step, ranges: out.text() }
}

/// The voltage at `t`.
pub fn at(points: &[Point], t: f64) -> f64 {
    value(points, points.partition_point(|p| p.0 <= t).saturating_sub(1), t)
}

/// The voltage at `t`, which lies behind point `i` and not behind the next.
pub fn value(points: &[Point], i: usize, t: f64) -> f64 {
    let a = points[i];
    match points.get(i + 1) {
        Some(b) if t > a.0 && b.0 > a.0 => a.1 + (b.1 - a.1) * ((t - a.0) / (b.0 - a.0)).min(1.0),
        _ => a.1,
    }
}

// ---------------------------------------------------------------------------

/// What a receiver takes for low and for high.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Levels {
    pub low: f64,
    pub high: f64,
}

/// A change from one level to the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    /// When it passed the middle, and the point behind which that was.
    pub at: f64,
    index: usize,
    pub rising: bool,
}

impl Edge {
    /// The end of a recording, which ends whatever lasted.
    pub fn end(at: f64) -> Edge {
        Edge { at, index: 0, rising: false }
    }
}

/// Those of all pieces that were recorded completely.
pub fn edges_of(w: &Wave, l: Levels) -> Vec<Edge> {
    let of = |(first, points)| edges(points, l).into_iter().map(move |e: Edge| Edge { index: e.index + first, ..e });
    w.pieces().flat_map(of).collect()
}

pub fn edges(points: &[Point], l: Levels) -> Vec<Edge> {
    let middle = (l.low + l.high) / 2.0;
    let mut out = Vec::new();
    let mut state = None;
    let mut crossing = (0.0, 0);
    for (i, p) in points.iter().enumerate() {
        if i > 0 && (points[i - 1].1 < middle) != (p.1 < middle) {
            let a = points[i - 1];
            crossing = (a.0 + (p.0 - a.0) * (middle - a.1) / (p.1 - a.1), i - 1);
        }
        let now = if p.1 >= l.high {
            true
        } else if p.1 <= l.low {
            false
        } else {
            continue;
        };
        if state.replace(now) == Some(!now) {
            out.push(Edge { at: crossing.0, index: crossing.1, rising: now });
        }
    }
    out
}

/// Median time between two edges of the same direction.
pub fn period(w: &Wave, l: Levels) -> Option<f64> {
    let gaps = |points| edges(points, l).windows(3).map(|w| w[2].at - w[0].at).collect::<Vec<f64>>();
    let mut gaps: Vec<f64> = w.pieces().flat_map(|(_, points)| gaps(points)).collect();
    gaps.sort_by(f64::total_cmp);
    gaps.get(gaps.len() / 2).copied().filter(|g| *g > 0.0)
}

const COLUMNS: usize = 800;
const ROWS: usize = 400;

/// All edges of a net laid over each other.
#[derive(Clone, Debug, Serialize)]
pub struct Eye {
    pub net: NetId,
    /// The picture reaches from half a bit before the edge to one and a half
    /// after it.
    pub bit_seconds: f64,
    pub from_volts: f64,
    pub to_volts: f64,
    pub columns: usize,
    pub rows: usize,
    /// Per cell, lowest row first, how many edges run through it: 0 for none, 255
    /// for the most, evenly by the logarithm.
    pub cells: String,
    /// Edges in the picture.
    pub edges: usize,
    #[serde(flatten)]
    pub levels: Levels,
}

/// `lines` are the recordings of the net, each with the edges to show. One at the rim of
/// what was recorded completely is left out.
pub fn eye(net: NetId, mut lines: Vec<(&Wave, Vec<Edge>)>, bit: f64, levels: Levels) -> Option<Eye> {
    for (w, edges) in &mut lines {
        let gaps: Vec<(f64, f64)> = w.gaps().collect();
        edges.retain(|e| !gaps.iter().any(|(from, to)| *from < e.at + 1.5 * bit && *to > e.at - 0.5 * bit));
    }
    let total: usize = lines.iter().map(|(_, e)| e.len()).sum();
    if total == 0 {
        return None;
    }
    let (low, high) =
        lines.iter().map(|(w, _)| range(&w.points)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    let border = ((high - low) * 0.05).max(1e-3);
    let (from, to) = (low - border, high + border);
    let mut cells = Cells::new(from, to);
    for (wave, edges) in &lines {
        for e in edges {
            cells.trace(&wave.points, e, bit);
        }
    }
    let (columns, rows, cells) = (COLUMNS, ROWS, blob(&cells.shades()));
    Some(Eye { net, bit_seconds: bit, from_volts: from, to_volts: to, columns, rows, cells, edges: total, levels })
}

/// How many edges run through each cell. Every edge counts once from the lowest
/// to the highest row that it covers in a column. Written down are the corners
/// of rectangles, because a line rests most of the time.
struct Cells {
    corners: Vec<i32>,
    from: f64,
    per_volt: f64,
}

impl Cells {
    fn new(from: f64, to: f64) -> Cells {
        Cells { corners: vec![0; (COLUMNS + 1) * (ROWS + 1)], from, per_volt: ROWS as f64 / (to - from) }
    }

    /// Columns `c0` up to but not including `c1`, all rows between two voltages.
    fn add(&mut self, (c0, c1): (usize, usize), (low, high): (f64, f64)) {
        let row = |v: f64| ((v - self.from) * self.per_volt) as usize;
        let (r0, r1) = (row(low), row(high) + 1);
        for (c, r, n) in [(c0, r0, 1), (c0, r1, -1), (c1, r0, -1), (c1, r1, 1)] {
            self.corners[r * (COLUMNS + 1) + c] += n;
        }
    }

    fn trace(&mut self, points: &[Point], e: &Edge, bit: f64) {
        let start = e.at - bit / 2.0;
        let border = |c: usize| start + 2.0 * bit * c as f64 / COLUMNS as f64;
        let mut i = points[..=e.index].partition_point(|p| p.0 <= start).saturating_sub(1);
        let mut last = value(points, i, start);
        let mut c = 0;
        while c < COLUMNS {
            let resting = points.get(i + 1).is_none_or(|next| next.1 == last && points[i].1 == last);
            let next = points.get(i + 1).map_or(f64::INFINITY, |p| p.0);
            if resting && border(c + 1) < next {
                // The columns that end before the next point.
                let mut end = (((next - start) / (2.0 * bit) * COLUMNS as f64).min(COLUMNS as f64) as usize).max(c + 1);
                while end > c + 1 && border(end) >= next {
                    end -= 1;
                }
                self.add((c, end), (last, last));
                c = end;
                continue;
            }
            let (mut low, mut high) = (last, last);
            while points.get(i + 1).is_some_and(|p| p.0 <= border(c + 1)) {
                i += 1;
                (low, high) = (low.min(points[i].1), high.max(points[i].1));
            }
            last = value(points, i, border(c + 1));
            self.add((c, c + 1), (low.min(last), high.max(last)));
            c += 1;
        }
    }

    fn counts(mut self) -> Vec<i32> {
        let wide = COLUMNS + 1;
        for at in 0..self.corners.len() {
            let left = if at % wide > 0 { self.corners[at - 1] } else { 0 };
            let below = if at >= wide { self.corners[at - wide] } else { 0 };
            let both = if at % wide > 0 && at >= wide { self.corners[at - wide - 1] } else { 0 };
            self.corners[at] += left + below - both;
        }
        (0..ROWS).flat_map(|r| self.corners[r * wide..][..COLUMNS].to_vec()).collect()
    }

    fn shades(self) -> Vec<u8> {
        let count = self.counts();
        let most = f64::from(*count.iter().max().unwrap_or(&1)).ln_1p_();
        count.iter().map(|n| (f64::from(*n).ln_1p_() / most * 255.0).ceil() as u8).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::base64;

    const LOGIC: Levels = Levels { low: 0.8, high: 2.0 };

    /// A line that sends `text`, with edges of 100 ns.
    fn line(text: &[u8], baud: f64, start: f64) -> Vec<Point> {
        let mut out = vec![(0.0, 3.3)];
        let mut last = 3.3;
        let mut level = |t: f64, v: f64| {
            if v != last {
                out.extend([(t, last), (t + 1e-7, v)]);
                last = v;
            }
        };
        for (k, c) in text.iter().enumerate() {
            let t = start + 10.0 * k as f64 / baud;
            level(t, 0.0);
            for i in 0..8 {
                level(t + f64::from(i + 1) / baud, if c >> i & 1 == 1 { 3.3 } else { 0.0 });
            }
            level(t + 9.0 / baud, 3.3);
        }
        out.push((1.0, 3.3));
        out
    }

    #[test]
    fn edges_need_both_levels() {
        let points = [(0.0, 0.0), (1.0, 1.9), (2.0, 0.0), (3.0, 3.0), (4.0, 1.0), (5.0, 3.0), (6.0, 0.0)];
        let seen: Vec<(f64, bool)> = edges(&points, LOGIC).iter().map(|e| (e.at, e.rising)).collect();
        assert_eq!(seen.len(), 2);
        assert!((seen[0].0 - (2.0 + 1.4 / 3.0)).abs() < 1e-12 && seen[0].1);
        assert!((seen[1].0 - (5.0 + 1.6 / 3.0)).abs() < 1e-12 && !seen[1].1);
    }

    #[test]
    fn fair_shares() {
        assert_eq!(share(&[10, 20, 30], 100), usize::MAX);
        assert_eq!(share(&[10, 200, 300], 110), 50);
        assert_eq!(share(&[5, 40, 300], 100), 55);
        assert_eq!(share(&[], 100), usize::MAX);
    }

    fn unpacked(text: &str) -> Vec<u8> {
        // Short lists are not compressed beyond literals here.
        base64::decode(text).unwrap()
    }

    #[test]
    fn long_waves_keep_the_moments_that_matter() {
        let fast = Wave::new(1, (0..100_000).map(|i| (f64::from(i) * 1e-5, f64::from(i % 2) * 3.3)).collect());
        let slow = Wave::new(0, vec![(0.0, 5.0), (1.0, 5.0)]);
        let (packed, windows) = pack(&[slow.clone(), fast], &[0.0, 0.5, 0.501], 8000, |net| net.to_string());
        assert!(packed[0].hull.is_none() && packed[0].pieces.len() == 1);
        assert_eq!(windows.len(), 2, "two moments lie close together: {windows:?}");
        assert!(windows[1].0 < 0.5 && windows[1].1 > 0.501);
        assert_eq!(packed[1].pieces.len(), 2);
        assert_eq!(packed[1].hull.as_ref().unwrap().step, 1.0 / 2000.0);
        let (packed, windows) = pack(&[slow], &[0.0], 8000, |net| net.to_string());
        assert!(windows.is_empty());
        // Two points: 0 ns, level 0; 1e9 ns, level 0.
        assert_eq!(unpacked(&packed[0].pieces[0])[1..], [9 << 4, 2, 0, 0, 0x80, 0x94, 0xeb, 0xdc, 0x03, 0]);
    }

    #[test]
    fn an_open_eye() {
        let wave = Wave::new(3, line(&[0x55; 40], 115_200.0, 0.001));
        let e = eye(3, vec![(&wave, edges_of(&wave, LOGIC))], 1.0 / 115_200.0, LOGIC).unwrap();
        assert_eq!(e.edges, 400);
        assert!(eye(3, vec![(&wave, Vec::new())], 1e-5, LOGIC).is_none());
        assert_eq!(period(&wave, LOGIC).map(|t| (t * 1e8).round()), Some(1736.0));
    }

    /// A clock of 1 ms of which the middle is pulses.
    #[test]
    fn what_was_thinned_out_is_no_signal() {
        let clock = |from: usize, to: usize| {
            (from..to).flat_map(|i| {
                let t = i as f64 * 1e-3;
                [(t, 0.0), (t + 5e-4, 0.0), (t + 5e-4, 3.3), (t + 1e-3, 3.3)]
            })
        };
        let mut points: Vec<Point> = clock(0, 10).collect();
        let from = points.len();
        points.extend((0..8).flat_map(|i| {
            let t = 0.01 + f64::from(i) * 0.01;
            [(t, 0.0), (t + 5e-3, 0.0), (t + 5e-3, 3.3), (t + 0.01, 3.3)]
        }));
        let to = points.len();
        points.extend(clock(90, 100));
        let wave = Wave { net: 1, points, pulses: Some(nihilo_ir::Pulses { step: 0.01, stretches: vec![(from, to)] }) };
        let seen = edges_of(&wave, LOGIC);
        assert_eq!((seen.len(), seen[19].at, seen[19].index), (38, 0.0905, to + 1), "19 edges in each piece");
        assert!((period(&wave, LOGIC).unwrap() - 1e-3).abs() < 1e-9);
        // The last three edges before the stretch and the first behind it cannot be seen whole.
        let e = eye(1, vec![(&wave, seen)], 1.1e-3, LOGIC).unwrap();
        assert_eq!(e.edges, 38 - 4);
        // However few points: the page shows its range, and what lies around moments in the pieces.
        let (packed, windows) = pack(&[wave], &[0.0, 0.05, 0.095], usize::MAX, |net| net.to_string());
        assert!(packed[0].hull.is_some());
        let us = |t: f64| (1e6 * t).round();
        assert_eq!(windows.iter().map(|w| (us(w.0), us(w.1))).collect::<Vec<_>>(), [(0.0, 10_000.0), (90_000.0, 100_000.0)]);
        let behind = Wave::new(1, clock(90, 100).collect());
        assert_eq!(packed[0].pieces[1], one(&behind, String::new(), None, 0.1).pieces[0], "the points behind the stretch");
    }

    /// The same as `Cells`, one column of one edge after the other.
    fn counted(points: &[Point], bit: f64, from: f64, to: f64) -> Vec<i32> {
        let row = |v: f64| ((v - from) * (ROWS as f64 / (to - from))) as usize;
        let mut count = vec![0; ROWS * COLUMNS];
        for e in edges(points, LOGIC) {
            let start = e.at - bit / 2.0;
            let at = |t: f64| value(points, points.partition_point(|p| p.0 <= t).saturating_sub(1), t);
            for c in 0..COLUMNS {
                let (a, b) = (start + 2.0 * bit * c as f64 / COLUMNS as f64, start + 2.0 * bit * (c + 1) as f64 / COLUMNS as f64);
                let inside = points.iter().filter(|p| a < p.0 && p.0 <= b).map(|p| p.1);
                let (low, high) = inside.chain([at(a), at(b)]).fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
                (row(low)..=row(high)).for_each(|r| count[r * COLUMNS + c] += 1);
            }
        }
        count
    }

    #[test]
    fn eyes_count_every_edge_once_in_a_cell() {
        // Slow and fast edges, a ripple, a spike that is shorter than a column.
        let mut points = line(b"U3\x00", 115_200.0, 0.0001);
        let bit = 1.0 / 115_200.0;
        let ripple = (0..60).map(|i| (0.0002 + 0.03 * f64::from(i) * bit, 3.3 - 0.01 * f64::from(i % 7)));
        points.extend(ripple);
        points.extend([
            (0.0004, 3.3),
            (0.0004 + 0.4 * bit, 0.0),
            (0.0004 + 0.9 * bit, 0.0),
            (0.0004 + 0.9001 * bit, 3.0),
            (0.0004 + 0.9002 * bit, 0.0),
        ]);
        points.extend([(0.0004 + 1.5 * bit, 0.0), (0.0004 + 1.6 * bit, 3.3), (0.0006, 3.3)]);
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (from, to) = (-0.2, 3.5);
        let mut cells = Cells::new(from, to);
        edges(&points, LOGIC).iter().for_each(|e| cells.trace(&points, e, bit));
        let (is, should) = (cells.counts(), counted(&points, bit, from, to));
        let wrong: Vec<(usize, usize)> = (0..is.len()).filter(|i| is[*i] != should[*i]).map(|i| (i % COLUMNS, i / COLUMNS)).collect();
        assert!(wrong.is_empty(), "{} cells, first {:?}", wrong.len(), &wrong[..wrong.len().min(9)]);
        assert!(should.iter().max() > Some(&10));
    }

    /// A clock that is low twice as long as it is high, with a pause.
    #[test]
    fn period_of_an_uneven_clock() {
        let cycles = (0..40).flat_map(|i| {
            let t = f64::from(i) * 2.5e-6 + if i < 20 { 0.0 } else { 1e-3 };
            [(t, 0.0), (t + 1.6e-6, 0.0), (t + 1.7e-6, 3.3), (t + 2.4e-6, 3.3)]
        });
        let seen = period(&Wave::new(0, cycles.collect()), LOGIC).unwrap();
        assert!((seen - 2.5e-6).abs() < 1e-10, "{seen}");
    }
}
