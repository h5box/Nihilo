//! Copper that is drawn twice. Paths of one net may run over each other for a while, and what closes a narrow place may lie
//! on a track in whole. The copper is the same without it, but a second track within the first ends where nothing is: whoever
//! checks the files calls that a loose end.

use nihilo_geom::{Point, length, point_segment};
use nihilo_ir::Track;

/// Rounding of coordinates, mm.
const SAME_MM: f64 = 1e-6;

/// Leaves out every track that lies within another one of its net that is no narrower, and makes one of two as wide as each other that
/// lie on one line and overlap. The others stay as and where they are.
pub fn drawn_once(tracks: &mut Vec<Track>) {
    let mut i = 0;
    while i < tracks.len() {
        let (mut k, mut stays) = (i + 1, true);
        while k < tracks.len() {
            let (a, b) = (&tracks[i], &tracks[k]);
            if (a.net, a.layer) != (b.net, b.layer) {
                k += 1;
            } else if within(b, a) {
                tracks.remove(k);
            } else if within(a, b) {
                stays = false;
                break;
            } else if let Some((from, to)) = both(a, b) {
                (tracks[i].from, tracks[i].to) = (from, to);
                tracks.remove(k);
                // It is longer now, and what did not lie on it before may do so.
                k = i + 1;
            } else {
                k += 1;
            }
        }
        if stays {
            i += 1;
        } else {
            tracks.remove(i);
        }
    }
}

/// Whether nothing of `a` is outside of `b`.
fn within(a: &Track, b: &Track) -> bool {
    a.width_mm <= b.width_mm && [a.from, a.to].iter().all(|p| point_segment(*p, b.from, b.to) <= SAME_MM)
}

/// The ends of both together, as `a` runs, if they are one straight line and share more than a point.
fn both(a: &Track, b: &Track) -> Option<(Point, Point)> {
    let (dx, dy) = (a.to.0 - a.from.0, a.to.1 - a.from.1);
    let long = length((dx, dy));
    if a.width_mm != b.width_mm || long <= SAME_MM {
        return None;
    }
    let along = |p: Point| ((p.0 - a.from.0) * dx + (p.1 - a.from.1) * dy) / long;
    let aside = |p: Point| ((p.1 - a.from.1) * dx - (p.0 - a.from.0) * dy) / long;
    let (first, last) = if along(b.from) <= along(b.to) { (b.from, b.to) } else { (b.to, b.from) };
    let on_line = [first, last].iter().all(|p| aside(*p).abs() <= SAME_MM);
    let shared = along(last).min(long) - along(first).max(0.0);
    let from = if along(first) < 0.0 { first } else { a.from };
    let to = if along(last) > long { last } else { a.to };
    (on_line && shared > SAME_MM).then_some((from, to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::Copper;

    fn track(net: usize, layer: u8, width_mm: f64, from: Point, to: Point) -> Track {
        Track { net, layer: Copper(layer), width_mm, from, to }
    }
    fn once(all: &[Track]) -> Vec<Track> {
        let mut out = all.to_vec();
        drawn_once(&mut out);
        out
    }

    /// As it came out on the board of a joint: three tracks, the third within the first.
    #[test]
    fn a_track_within_another_goes() {
        let all = [
            track(3, 1, 0.15, (53.865, 36.5), (53.865, 40.19)),
            track(3, 1, 0.15, (53.865, 40.19), (54.925, 41.25)),
            track(3, 1, 0.15, (53.865, 37.976), (53.865, 38.876)),
        ];
        assert_eq!(once(&all), all[..2]);
        // Also if it comes first; the others keep their order.
        assert_eq!(once(&[all[2].clone(), all[1].clone(), all[0].clone()]), [all[1].clone(), all[0].clone()]);
        // A narrower one goes, too, but not a wider one, nor one of another net or side.
        let third = |net, layer, width| track(net, layer, width, all[2].from, all[2].to);
        assert_eq!(once(&[all[0].clone(), third(3, 1, 0.1)]).len(), 1);
        for other in [third(3, 1, 0.2), third(4, 1, 0.15), third(3, 0, 0.15)] {
            assert_eq!(once(&[all[0].clone(), other]).len(), 2);
        }
    }

    #[test]
    fn two_that_overlap_become_one() {
        let on = |a: f64, b: f64| track(1, 0, 0.2, (a * 0.6, a * 0.8), (b * 0.6, b * 0.8));
        let ends = |t: &Track| [length(t.from), length(t.to)].map(|v| (v * 1e6).round() / 1e6);
        for (a, b) in [(on(1.0, 5.0), on(3.0, 8.0)), (on(1.0, 5.0), on(8.0, 3.0)), (on(3.0, 8.0), on(1.0, 5.0))] {
            let one = once(&[a, b]);
            assert_eq!((one.len(), ends(&one[0])), (1, [1.0, 8.0]));
        }
        // The longer line reaches a third one that neither alone had met.
        let one = once(&[on(1.0, 3.0), on(6.0, 9.0), on(2.0, 7.0)]);
        assert_eq!((one.len(), ends(&one[0])), (1, [1.0, 9.0]));
        // End to end they stay two, as at a place where another one leaves, and so do two of another width or direction.
        assert_eq!(once(&[on(1.0, 3.0), on(3.0, 5.0)]).len(), 2);
        assert_eq!(once(&[on(1.0, 5.0), Track { width_mm: 0.3, ..on(3.0, 8.0) }]).len(), 2);
        assert_eq!(once(&[on(1.0, 5.0), track(1, 0, 0.2, (1.8, 2.4), (6.0, 2.4))]).len(), 2);
    }
}
