//! Parts in rows on their board, for eyes that do not want to wait for a layout.

use nihilo_geom::place::{face, fixed};
use nihilo_ir::math::Exact as _;
use nihilo_ir::{BoardHole, BoardSpec, Design, Face, Layout, PartId, Placement, RectMm};

/// mm of the squares by which free room is looked for.
const CELL_MM: f64 = 0.5;

/// Every part on its side of the board: where the source fixes its place there, all others in rows, the largest first. It has no
/// track, and the places mean nothing. What finds no room lies below the lower edge of the board.
pub fn arranged(d: &Design) -> Layout {
    let mut sides = [Face::Top, Face::Bottom].map(|f| (f, Room::new(&d.board)));
    let mut out: Vec<Placement> = Vec::new();
    let mut open: Vec<(PartId, RectMm)> = Vec::new();
    for (part, _) in d.real_parts() {
        let size = extent(d, part);
        match fixed(d, part) {
            Some(p) => {
                sides.iter_mut().filter(|s| s.0 == p.face).for_each(|s| s.1.take(&turned(&p, &size)));
                out.push(p);
            }
            None => open.push((part, size)),
        }
    }
    open.sort_by(|(p, a), (q, b)| (b.width() * b.height()).total_cmp(&(a.width() * a.height())).then(p.cmp(q)));
    let mut beside = 0.0;
    for (part, size) in open {
        let side = sides.iter_mut().find(|s| s.0 == face(d, part)).expect("both faces are there");
        let at = |rot_deg: f64, x: f64, y: f64| {
            let p = Placement { part, x_mm: 0.0, y_mm: 0.0, rot_deg, face: side.0 };
            let r = turned(&p, &size);
            Placement { x_mm: x - r.x0, y_mm: y - r.y0, ..p }
        };
        let gap = d.board.rules.part_gap_mm;
        let place = [(0.0, size.width(), size.height()), (90.0, size.height(), size.width())]
            .into_iter()
            .find_map(|(rot, w, h)| side.1.find(w + gap, h + gap).map(|(x, y)| at(rot, x + gap / 2.0, y + gap / 2.0)));
        let p = place.unwrap_or_else(|| {
            beside += size.width() + gap;
            at(0.0, beside - size.width(), -size.height() - 2.0)
        });
        side.1.take(&turned(&p, &size));
        out.push(p);
    }
    out.sort_by_key(|p| p.part);
    Layout { placements: out, ..Layout::default() }
}

/// Body and pads of a part in the frame of its footprint.
fn extent(d: &Design, part: PartId) -> RectMm {
    let ((x, y, _), (w, h, _)) = (d.body(part).offset_mm, d.body(part).size_mm);
    let body = RectMm { x0: x - w / 2.0, y0: y - h / 2.0, x1: x + w / 2.0, y1: y + h / 2.0 };
    d.footprint(part).pads.iter().fold(body, |r, p| {
        let half = (p.w / 2.0, p.h / 2.0);
        RectMm { x0: r.x0.min(p.x - half.0), y0: r.y0.min(p.y - half.1), x1: r.x1.max(p.x + half.0), y1: r.y1.max(p.y + half.1) }
    })
}

/// The box around it on the board.
fn turned(p: &Placement, r: &RectMm) -> RectMm {
    let corners = [(r.x0, r.y0), (r.x1, r.y0), (r.x1, r.y1), (r.x0, r.y1)].map(|c| p.apply(c));
    let far = |of: fn(&(f64, f64)) -> f64, pick: fn(f64, f64) -> f64| corners.iter().map(of).reduce(pick).unwrap_or(0.0);
    RectMm { x0: far(|c| c.0, f64::min), y0: far(|c| c.1, f64::min), x1: far(|c| c.0, f64::max), y1: far(|c| c.1, f64::max) }
}

/// One side of a board in squares.
struct Room {
    wide: usize,
    high: usize,
    taken: Vec<bool>,
}

impl Room {
    fn new(b: &BoardSpec) -> Room {
        let count = |mm: f64| (mm / CELL_MM).floor().max(0.0) as usize;
        let (wide, high) = (count(b.width_mm), count(b.height_mm));
        let off = |i: usize| {
            let (x, y) = (((i % wide) as f64 + 0.5) * CELL_MM, ((i / wide) as f64 + 0.5) * CELL_MM);
            let near = |h: &BoardHole| (h.x_mm - x).hypot_(h.y_mm - y) < h.keepout_mm / 2.0 + CELL_MM;
            let screwed = b.holes.iter().any(near);
            b.depth_mm(x, y) < CELL_MM || screwed
        };
        Room { wide, high, taken: (0..wide * high).map(off).collect() }
    }

    fn take(&mut self, r: &RectMm) {
        let cells = |low: f64, high: f64, most: usize| {
            let cell = |mm: f64| (mm / CELL_MM).max(0.0) as usize;
            cell(low).min(most)..((high / CELL_MM).ceil().max(0.0) as usize).min(most)
        };
        for y in cells(r.y0, r.y1, self.high) {
            for x in cells(r.x0, r.x1, self.wide) {
                self.taken[y * self.wide + x] = true;
            }
        }
    }

    /// The lowest free place of this size, of these the one on the left.
    fn find(&self, w: f64, h: f64) -> Option<(f64, f64)> {
        let [w, h] = [w, h].map(|mm| (mm / CELL_MM).ceil().max(1.0) as usize);
        for y in 0..(self.high + 1).checked_sub(h)? {
            let mut x = 0;
            while x + w <= self.wide {
                let last = |row: usize| (x..x + w).rev().find(|x| self.taken[row * self.wide + x]);
                match (y..y + h).filter_map(last).max() {
                    None => return Some((x as f64 * CELL_MM, y as f64 * CELL_MM)),
                    Some(in_the_way) => x = in_the_way + 1,
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_lang::{Project, compile};

    /// All parts are there, none on another of the same side, and all of them on the board.
    #[test]
    fn nothing_lies_on_something_else() {
        for name in ["sentinel", "arm6/hub"] {
            let dir = format!("{}/../../examples/{name}", env!("CARGO_MANIFEST_DIR"));
            let d = compile(&Project::load(dir.as_ref()).unwrap()).design.unwrap();
            let l = arranged(&d);
            assert_eq!(l.placements.len(), d.real_parts().count(), "{name}");
            let boxes: Vec<(&Placement, RectMm)> = l.placements.iter().map(|p| (p, turned(p, &extent(&d, p.part)))).collect();
            let free = |p: &Placement| fixed(&d, p.part).is_none();
            for (i, (p, a)) in boxes.iter().enumerate().filter(|(_, (p, _))| free(p)) {
                assert!(a.x0 >= 0.0 && a.y0 >= 0.0 && a.x1 <= d.board.width_mm && a.y1 <= d.board.height_mm, "{name}: {p:?} {a:?}");
                for (q, b) in boxes.iter().enumerate().filter(|(k, (q, _))| *k != i && q.face == p.face).map(|x| x.1) {
                    let apart = a.x1 <= b.x0 + 1e-9 || b.x1 <= a.x0 + 1e-9 || a.y1 <= b.y0 + 1e-9 || b.y1 <= a.y0 + 1e-9;
                    assert!(apart, "{name}: {p:?} on {q:?}");
                }
            }
        }
    }
}
