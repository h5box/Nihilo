//! Puts all pieces for one device onto as few beds of a printer as it finds, those of one filament together, and writes a file for
//! each that a slicer opens as it is.

use crate::bed_picture;
use crate::prints::Print;
use nihilo_solid::Mesh;
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// The bed of most small printers. Whoever has another says so.
pub const USUAL: Bed = Bed { x_mm: 220, y_mm: 220 };
/// Free between two pieces, seen from above. The supports of PrusaSlicer 2.7.2 reach beyond what they hold, in the first layer by 3 mm more:
/// with 5 mm it found paths of two pieces in each other on 9 of the 16 beds of `examples/duck`, with 8 mm on 2, with 10 mm on 1, with 12 mm on none.
const FREE_MM: f64 = 12.0;
/// Free at the edge of the bed, where many hold their sheet with clamps.
const EDGE_MM: i32 = 5;

/// How much room a printer has for one print, in whole millimetres.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(try_from = "String")]
pub struct Bed {
    pub x_mm: u32,
    pub y_mm: u32,
}

impl std::str::FromStr for Bed {
    type Err = String;

    /// `256x256`
    fn from_str(text: &str) -> Result<Bed, String> {
        let side = |s: &str| s.trim().trim_end_matches("mm").parse().ok().filter(|mm| (50..=1000).contains(mm));
        let sides = text.split_once('x').and_then(|(x, y)| Some(Bed { x_mm: side(x)?, y_mm: side(y)? }));
        sides.ok_or_else(|| "write width and depth in whole millimetres, each 50 to 1000: 256x256".into())
    }
}

impl TryFrom<String> for Bed {
    type Error = String;

    fn try_from(text: String) -> Result<Bed, String> {
        text.parse()
    }
}

/// One piece on a bed: which of the prints, how many quarters it is turned to the left, and where its middle is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Put {
    print: usize,
    quarters: usize,
    at: [i32; 2],
}

/// What is printed at once.
struct Full {
    puts: Vec<Put>,
}

/// Which cells of a millimetre are taken, row by row.
#[derive(Clone)]
struct Cells {
    /// Of the lower left cell.
    from: [i32; 2],
    wide: usize,
    rows: Vec<Vec<u64>>,
}

impl Cells {
    fn new(from: [i32; 2], wide: usize, high: usize) -> Cells {
        Cells { from, wide, rows: vec![vec![0; wide.div_ceil(64)]; high] }
    }

    fn set(&mut self, x: i32, y: i32) {
        let (x, y) = ((x - self.from[0]) as usize, (y - self.from[1]) as usize);
        if x < self.wide && y < self.rows.len() {
            self.rows[y][x / 64] |= 1 << (x % 64);
        }
    }

    fn all(&self) -> impl Iterator<Item = (i32, i32)> {
        let has = |y: usize, x: usize| self.rows[y][x / 64] >> (x % 64) & 1 == 1;
        let cells = (0..self.rows.len()).flat_map(move |y| (0..self.wide).map(move |x| (y, x)));
        cells.filter(move |(y, x)| has(*y, *x)).map(|(y, x)| (x as i32 + self.from[0], y as i32 + self.from[1]))
    }

    /// Every cell that a mesh touches, seen from above, after so many quarters of a turn.
    fn below(mesh: &Mesh, quarters: usize) -> Cells {
        let corners: Vec<[f64; 2]> = mesh.corners.iter().map(|c| turned([c[0], c[1]], quarters)).collect();
        let span = |k: usize| {
            let (low, high) = corners.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), c| (a.min(c[k]), b.max(c[k])));
            (low.floor() as i32, high.floor() as i32)
        };
        let ((left, right), (low, high)) = (span(0), span(1));
        let mut out = Cells::new([left, low], (right - left + 1) as usize, (high - low + 1) as usize);
        for t in &mesh.triangles {
            let t = t.map(|i| corners[i as usize]);
            let (first, last) =
                (t.map(|c| c[1]).into_iter().fold(f64::INFINITY, f64::min), t.map(|c| c[1]).into_iter().fold(f64::NEG_INFINITY, f64::max));
            for y in first.floor() as i32..=last.floor() as i32 {
                // How far left and right the triangle goes between y and y + 1.
                let strip = [f64::from(y), f64::from(y) + 1.0];
                let mut reach = (f64::INFINITY, f64::NEG_INFINITY);
                let mut take = |x: f64| reach = (reach.0.min(x), reach.1.max(x));
                for i in 0..3 {
                    let (a, b) = (t[i], t[(i + 1) % 3]);
                    if a[1] >= strip[0] && a[1] <= strip[1] {
                        take(a[0]);
                    }
                    for level in strip {
                        if (a[1] - level) * (b[1] - level) < 0.0 {
                            take(a[0] + (b[0] - a[0]) * (level - a[1]) / (b[1] - a[1]));
                        }
                    }
                }
                if reach.0 <= reach.1 {
                    (reach.0.floor() as i32..=reach.1.floor() as i32).for_each(|x| out.set(x, y));
                }
            }
        }
        out
    }

    /// With everything that is too close to it for another piece.
    fn grown(&self) -> Cells {
        // Two points may be nearer to each other than the middles of their cells, by the diagonal of one.
        let far = FREE_MM + std::f64::consts::SQRT_2;
        let around = far.ceil() as i32;
        let size = [self.wide, self.rows.len()].map(|n| n + 2 * around as usize);
        let mut out = Cells::new(self.from.map(|c| c - around), size[0], size[1]);
        let disc: Vec<(i32, i32)> = (-around..=around)
            .flat_map(|y| (-around..=around).map(move |x| (x, y)))
            .filter(|(x, y)| f64::from(x * x + y * y) < far * far)
            .collect();
        for (x, y) in self.all() {
            disc.iter().for_each(|(dx, dy)| out.set(x + dx, y + dy));
        }
        out
    }

    /// The rows with their left end at bit `by` of rows of so many words.
    fn shifted(&self, by: usize, words: usize) -> Vec<Vec<u64>> {
        let one = |row: &Vec<u64>| {
            let mut out = vec![0; words + 1];
            for (i, w) in row.iter().enumerate() {
                let at = i + by / 64;
                if at < words {
                    out[at] |= w << (by % 64);
                    if !by.is_multiple_of(64) {
                        out[at + 1] |= w >> (64 - by % 64);
                    }
                }
            }
            out.truncate(words);
            out
        };
        self.rows.iter().map(one).collect()
    }
}

fn turned(p: [f64; 2], quarters: usize) -> [f64; 2] {
    match quarters % 4 {
        0 => p,
        1 => [-p[1], p[0]],
        2 => [-p[0], -p[1]],
        _ => [p[1], -p[0]],
    }
}

/// How a piece may lie: what it covers, and that with the room around it.
struct Shape {
    covers: Cells,
    keeps: Cells,
}

/// A place for a piece, turned so many quarters. The least rank is the best.
struct Room {
    rank: [usize; 3],
    quarters: usize,
    at: [i32; 2],
}

/// The place closest to the front, and of those to the left, where a piece has room among what is `taken`.
fn room(taken: &Cells, shape: &[Shape]) -> Option<(usize, [i32; 2])> {
    let (wide, high) = (taken.wide, taken.rows.len());
    let words = wide.div_ceil(64);
    let mut best: Option<Room> = None;
    for (quarters, s) in shape.iter().enumerate() {
        let (w, h) = (s.covers.wide, s.covers.rows.len());
        if w > wide || h > high {
            continue;
        }
        for x in 0..=wide - w {
            let rows = s.covers.shifted(x, words);
            for y in 0..=high - h {
                let rank = [y + h, x + w, quarters];
                if best.as_ref().is_some_and(|b| b.rank <= rank) {
                    break;
                }
                let is_free = rows.iter().zip(&taken.rows[y..]).all(|(a, b)| a.iter().zip(b).all(|(a, b)| a & b == 0));
                if is_free {
                    let from = s.covers.from;
                    let at = [taken.from[0] + x as i32 - from[0], taken.from[1] + y as i32 - from[1]];
                    best = Some(Room { rank, quarters, at });
                    break;
                }
            }
        }
    }
    best.map(|b| (b.quarters, b.at))
}

/// Puts `(which, how many, its mesh)` onto beds, the largest first, each onto the first bed with room. Then those that no bed holds.
fn fill(pieces: &[(usize, usize, &Mesh)], bed: Bed) -> (Vec<Full>, Vec<usize>) {
    let shapes: Vec<Vec<Shape>> = std::thread::scope(|s| {
        let of = |mesh: &Mesh| {
            let one = |quarters| {
                let covers = Cells::below(mesh, quarters);
                Shape { keeps: covers.grown(), covers }
            };
            (0..4).map(one).collect::<Vec<_>>()
        };
        let running: Vec<_> = pieces.iter().map(|p| s.spawn(move || of(p.2))).collect();
        running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    let mut order: Vec<usize> = (0..pieces.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(shapes[*i][0].covers.all().count()));
    let half = [bed.x_mm, bed.y_mm].map(|mm| mm as i32 / 2);
    let inside = [bed.x_mm, bed.y_mm].map(|mm| (mm as i32 - 2 * EDGE_MM) as usize);
    let empty = Cells::new(half.map(|h| EDGE_MM - h), inside[0], inside[1]);
    let (mut beds, mut taken, mut left) = (Vec::<Full>::new(), Vec::<Cells>::new(), Vec::new());
    for i in order {
        let (print, count, _) = pieces[i];
        if room(&empty, &shapes[i]).is_none() {
            left.push(print);
            continue;
        }
        for _ in 0..count {
            let there = taken.iter().enumerate().find_map(|(k, t)| Some((k, room(t, &shapes[i])?)));
            let (k, (quarters, at)) = there.unwrap_or_else(|| {
                beds.push(Full { puts: Vec::new() });
                taken.push(empty.clone());
                (beds.len() - 1, room(&empty, &shapes[i]).expect("it has room on an empty bed"))
            });
            for (x, y) in shapes[i][quarters].keeps.all() {
                taken[k].set(x + at[0], y + at[1]);
            }
            beds[k].puts.push(Put { print, quarters, at });
        }
    }
    for full in &mut beds {
        centre(full, &shapes, pieces, &empty);
    }
    (beds, left)
}

/// Moves everything to the middle of the bed: a bed is warmest there, and there is room for a line around.
fn centre(full: &mut Full, shapes: &[Vec<Shape>], pieces: &[(usize, usize, &Mesh)], bed: &Cells) {
    let spans = full.puts.iter().map(|p| {
        let i = pieces.iter().position(|x| x.0 == p.print).expect("it is one of them");
        let covers = &shapes[i][p.quarters].covers;
        let from = [0, 1].map(|k| p.at[k] + covers.from[k]);
        [from[0], from[1], from[0] + covers.wide as i32, from[1] + covers.rows.len() as i32]
    });
    let [left, low, right, high] =
        spans.reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]).unwrap_or_default();
    let by = |size: usize, from: i32, first: i32, last: i32| (2 * from + size as i32 - first - last).div_euclid(2);
    let by = [by(bed.wide, bed.from[0], left, right), by(bed.rows.len(), bed.from[1], low, high)];
    for p in &mut full.puts {
        p.at = [p.at[0] + by[0], p.at[1] + by[1]];
    }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;")
}

/// A 3MF file (Core Specification 1.3) in which every piece is a thing of its own, with its name, at its place on the bed.
fn model(puts: &[Put], names: &[&str], meshes: &[Mesh], bed: Bed) -> Vec<u8> {
    let mut m = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" \
         xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n<resources>\n",
    );
    for i in puts.iter().map(|p| p.print).collect::<BTreeSet<_>>() {
        let _ = writeln!(m, "<object id=\"{}\" type=\"model\" name=\"{}\"><mesh><vertices>", i + 1, escaped(names[i]));
        for [x, y, z] in &meshes[i].corners {
            let _ = writeln!(m, "<vertex x=\"{x:.4}\" y=\"{y:.4}\" z=\"{z:.4}\"/>");
        }
        m += "</vertices><triangles>\n";
        for [a, b, c] in &meshes[i].triangles {
            let _ = writeln!(m, "<triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\"/>");
        }
        m += "</triangles></mesh></object>\n";
    }
    m += "</resources>\n<build>\n";
    for p in puts {
        // Rows of the matrix are where the axes of the piece go.
        let [x, y] = [[1.0, 0.0], [0.0, 1.0]].map(|axis| turned(axis, p.quarters).map(|v| v as i32));
        let at = [p.at[0] + bed.x_mm as i32 / 2, p.at[1] + bed.y_mm as i32 / 2];
        let _ = writeln!(
            m,
            "<item objectid=\"{}\" transform=\"{} {} 0 {} {} 0 0 0 1 {} {} 0\"/>",
            p.print + 1,
            x[0],
            x[1],
            y[0],
            y[1],
            at[0],
            at[1]
        );
    }
    m += "</build>\n</model>\n";
    let types = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
                 <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
                 <Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>\n";
    let relations = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                     <Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                     <Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" \
                     Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>\n";
    nihilo_fab::archive(&[
        ("[Content_Types].xml".into(), types.into()),
        ("_rels/.rels".into(), relations.into()),
        ("3D/3dmodel.model".into(), m.into_bytes()),
    ])
}

/// All pieces of a bed as one, for its picture.
fn together(puts: &[Put], meshes: &[Mesh]) -> Mesh {
    let mut all = Mesh { corners: Vec::new(), triangles: Vec::new() };
    for p in puts {
        let from = all.corners.len() as u32;
        let place = |c: &[f64; 3]| {
            let [x, y] = turned([c[0], c[1]], p.quarters);
            [x + f64::from(p.at[0]), y + f64::from(p.at[1]), c[2]]
        };
        all.corners.extend(meshes[p.print].corners.iter().map(place));
        all.triangles.extend(meshes[p.print].triangles.iter().map(|t| t.map(|i| i + from)));
    }
    all
}

/// A file and a picture for every bed, and what the sheet says of them. `meshes` lie as they are printed, one for each print.
pub fn files(all: &[Print], meshes: &[Mesh], bed: Bed) -> (Vec<(String, Vec<u8>)>, String) {
    let filaments: BTreeSet<(&str, &str)> = all.iter().map(Print::filament).collect();
    let names: Vec<&str> = all.iter().map(Print::name).collect();
    let (mut out, mut rows, mut pictures, mut left) = (Vec::new(), String::new(), String::new(), Vec::new());
    for (material, color) in filaments {
        let of = |i: &usize| all[*i].filament() == (material, color) && all[*i].count > 0;
        let pieces: Vec<_> = (0..all.len()).filter(of).map(|i| (i, all[i].count, &meshes[i])).collect();
        let (beds, too_large) = fill(&pieces, bed);
        left.extend(too_large);
        for full in beds {
            let n = out.len() / 2 + 1;
            let file = format!("print/bed-{n}.3mf");
            let picture = format!("print/bed-{n}.png");
            let on = full.puts.iter().map(|p| p.print).collect::<BTreeSet<_>>();
            let each = on.iter().map(|i| {
                let count = full.puts.iter().filter(|p| p.print == *i).count();
                if count == 1 { names[*i].to_string() } else { format!("{count} x {}", names[*i]) }
            });
            let color = if color.is_empty() { "any colour" } else { color };
            let material = if material.is_empty() { "?" } else { material };
            let seconds: f64 = full.puts.iter().map(|p| all[p.print].laid.seconds).sum();
            let grams: Option<f64> = full.puts.iter().map(|p| all[p.print].grams().map(|g| g[0] + g[1])).sum();
            let grams = grams.map_or("?".into(), |g| format!("{g:.0}"));
            let high = full.puts.iter().map(|p| all[p.print].laid.size_mm[2]).fold(0.0, f64::max);
            let _ = writeln!(
                rows,
                "| {n} | `{file}` | {material}, {color} | {} | {high:.0} | {grams} | {} |",
                full.puts.len(),
                crate::prints::clock(seconds)
            );
            let _ = write!(pictures, "\nBed {n}, {material}, {color}: {}\n\n![Bed {n}]({picture})\n", each.collect::<Vec<_>>().join(", "));
            out.push((file, model(&full.puts, &names, meshes, bed)));
            out.push((picture, bed_picture::whole(&together(&full.puts, meshes), [bed.x_mm, bed.y_mm].map(f64::from))));
        }
    }
    let mut text = format!(
        "\n## Beds\n\nAll pieces together, for a bed of {} x {} mm, those of one filament on one bed; `nihilo solids --bed 256x256` does it for \
         another. Each file opens in the slicer with every piece by its name. Do not let the slicer arrange or turn them. Between two pieces \
         are {FREE_MM:.0} mm or more. Supports are still to be switched on, and for pieces that rest on little a brim. If one piece comes loose, all on \
         its bed are lost: watch the first layers, and print the tall ones alone if your printer is not to be trusted.\n\n\
         | Bed | File | Filament | Pieces | High, mm | Weighs g, with supports | Takes |\n| ---: | --- | --- | ---: | ---: | ---: | ---: |\n{rows}",
        bed.x_mm, bed.y_mm
    );
    if !left.is_empty() {
        let names: Vec<String> = left.iter().map(|i| format!("`{}`", names[*i])).collect();
        let _ = write!(
            text,
            "\n**On none of these beds**, for they are too large for one: {}. They need a larger printer.\n",
            names.join(", ")
        );
    }
    (out, text + &pictures)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An L with legs of so many millimetres, 10 wide.
    fn angle(x: f64, y: f64) -> Mesh {
        let mut all = Mesh::block([-x / 2.0, -y / 2.0, 0.0], [x / 2.0, 10.0 - y / 2.0, 5.0]);
        let other = Mesh::block([-x / 2.0, -y / 2.0, 0.0], [10.0 - x / 2.0, y / 2.0, 5.0]);
        let from = all.corners.len() as u32;
        all.corners.extend(other.corners);
        all.triangles.extend(other.triangles.iter().map(|t| t.map(|i| i + from)));
        all
    }

    /// Points along all edges, seen from above, on the bed.
    fn points(mesh: &Mesh, put: &Put) -> Vec<[f64; 2]> {
        let placed = together(&[Put { print: 0, ..*put }], std::slice::from_ref(mesh));
        let ends = placed.triangles.iter().flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]);
        ends.flat_map(|(a, b)| {
            let [a, b] = [a, b].map(|i| placed.corners[i as usize]);
            (0..=40).map(move |k| [0, 1].map(|i| a[i] + (b[i] - a[i]) * f64::from(k) / 40.0))
        })
        .collect()
    }

    #[test]
    fn pieces_keep_their_distance_and_lie_in_each_other() {
        let meshes = [angle(200.0, 180.0), angle(120.4, 90.7), Mesh::block([-150.0, -5.0, 0.0], [150.0, 5.0, 5.0])];
        let pieces = [(0, 2, &meshes[0]), (1, 1, &meshes[1]), (2, 1, &meshes[2])];
        let (beds, left) = fill(&pieces, USUAL);
        // The bar of 300 mm fits on no bed. By their boxes each large angle would need a bed of its own.
        assert_eq!(left, [2]);
        assert_eq!(beds.iter().map(|b| b.puts.len()).sum::<usize>(), 3);
        assert_eq!(beds.len(), 1, "{:?}", beds.iter().map(|b| &b.puts).collect::<Vec<_>>());
        let puts = &beds[0].puts;
        let all: Vec<_> = puts.iter().map(|p| points(&meshes[p.print], p)).collect();
        assert!(all.iter().flatten().flatten().all(|v| v.abs() <= 105.0));
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                let square = |p: &[f64; 2], q: &[f64; 2]| (p[0] - q[0]) * (p[0] - q[0]) + (p[1] - q[1]) * (p[1] - q[1]);
                let least = a.iter().flat_map(|p| b.iter().map(move |q| square(p, q))).fold(f64::INFINITY, f64::min).sqrt();
                assert!(least >= FREE_MM, "{least} mm between two pieces");
            }
        }
    }

    #[test]
    fn beds_have_a_size() {
        assert_eq!("256x250".parse(), Ok(Bed { x_mm: 256, y_mm: 250 }));
        assert_eq!("300mm x 300mm".parse(), Ok(Bed { x_mm: 300, y_mm: 300 }));
        for wrong in ["", "256", "0x0", "-5x200", "axb", "20000x200", "200x"] {
            assert!(wrong.parse::<Bed>().is_err(), "{wrong}");
        }
    }
}
