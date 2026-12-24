//! Impedance of pairs against `atlc` of Dr. David Kirkby, <http://atlc.sourceforge.net>, a
//! field solver under the GPL that counts squares of a picture of the cross section. It is a
//! referee of this test and no part of the program.

use nihilo_geom::classes::{pair_form, pair_section};
use nihilo_geom::impedance::Section;
use nihilo_ir::{BoardSpec, Copper};
use std::path::Path;
use std::process::Command;

/// Red, green and blue: what `atlc` takes for +1 V, -1 V and ground. White is air.
const PLUS: [u8; 3] = [255, 0, 0];
const MINUS: [u8; 3] = [0, 0, 255];
const GROUND: [u8; 3] = [0, 255, 0];
const AIR: [u8; 3] = [255, 255, 255];
/// Colours of our own for what insulates.
const BOARD: [u8; 3] = [0x10, 0x60, 0x10];
const ABOVE: [u8; 3] = [0x20, 0x70, 0x90];
const MASK: [u8; 3] = [0x80, 0x50, 0x20];

/// The section as squares of `dot` millimetres.
fn picture(s: &Section, dot: f64) -> Vec<u8> {
    let beside = s.beside.unwrap_or(0.0);
    let (mask, _) = s.mask.unwrap_or((0.0, 1.0));
    // Ground beside the tracks holds the field together: it does not reach farther.
    let far = 1.0;
    let half = s.gap / 2.0 + s.width + beside + far;
    let top = s.lid.map_or(s.thick + mask + far, |(up, _)| up);
    let count = |mm: f64| (mm / dot).round() as usize;
    // One row and one column of ground all around.
    let (nx, ny) = (2 * count(half) + 2, count(s.height + top) + 2);
    let colour = |i: usize, j: usize| {
        if i == 0 || j == 0 || i == nx - 1 || j == ny - 1 {
            return GROUND;
        }
        let x = (i as f64 - 0.5) * dot - half;
        let y = (j as f64 - 0.5) * dot - s.height;
        let out = x.abs() - s.gap / 2.0;
        let track = out > 0.0 && out < s.width;
        let wall = s.beside.is_some_and(|b| out > s.width + b);
        if y > 0.0 && y < s.thick && (track || wall) {
            return if wall {
                GROUND
            } else if x < 0.0 {
                MINUS
            } else {
                PLUS
            };
        }
        let near = track || wall || out > -mask && out < s.width + mask || out > s.width + beside - mask;
        match (y < 0.0, s.lid) {
            (true, _) => BOARD,
            (_, Some(_)) => ABOVE,
            _ if y < if near { s.thick + mask } else { mask } => MASK,
            _ => AIR,
        }
    };
    let row = (3 * nx).next_multiple_of(4);
    let size = 54 + row * ny;
    let mut out = b"BM".to_vec();
    for v in [size as u32, 0, 54, 40, nx as u32, ny as u32, 1 | 24 << 16, 0, (row * ny) as u32, 2835, 2835, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    // From the lowest row upwards, as blue, green, red.
    for j in 0..ny {
        out.extend((0..nx).flat_map(|i| colour(i, j).into_iter().rev().collect::<Vec<_>>()));
        out.resize(54 + row * (j + 1), 0);
    }
    out
}

/// Squares in which every section is drawn, millimetres.
const DOTS: [f64; 3] = [0.02, 0.01, 0.005];

/// The section with lengths that all of [`DOTS`] can show without rounding.
fn on_squares(s: Section) -> Section {
    let whole = |mm: f64| (mm / DOTS[0]).round() * DOTS[0];
    let lid = s.lid.map(|(up, er)| (whole(up), er));
    let mask = s.mask.map(|(mm, er)| (whole(mm), er));
    Section { width: whole(s.width), gap: whole(s.gap), thick: whole(s.thick), height: whole(s.height), lid, mask, ..s }
}

fn asked(s: &Section, dot: f64, at: &Path) -> f64 {
    std::fs::write(at, picture(s, dot)).unwrap();
    let hex = |[r, g, b]: [u8; 3]| format!("{r:02x}{g:02x}{b:02x}");
    let mut run = Command::new("atlc");
    run.arg("-S").args(["-d", &format!("{}={}", hex(BOARD), s.er)]);
    s.lid.iter().for_each(|(_, er)| _ = run.args(["-d", &format!("{}={er}", hex(ABOVE))]));
    s.mask.iter().for_each(|(_, er)| _ = run.args(["-d", &format!("{}={er}", hex(MASK))]));
    let out = run.arg(at).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let words: Vec<&str> = text.split_whitespace().collect();
    let at = words.iter().position(|w| *w == "Zdiff=").unwrap_or_else(|| panic!("{text}{}", String::from_utf8_lossy(&out.stderr)));
    words[at + 1].parse().unwrap()
}

#[test]
fn pairs_as_another_solver_sees_them() {
    if Command::new("atlc").output().is_err() {
        eprintln!("skipped: atlc is not installed, see tools/setup.sh");
        return;
    }
    let four = BoardSpec { layers: 4, ..BoardSpec::default() };
    let mut thin = BoardSpec { stackup: Some("JLC04161H-3313".into()), ..four.clone() };
    (thin.rules.track_mm, thin.rules.clearance_mm) = (0.1, 0.1);
    let six = BoardSpec { layers: 6, stackup: Some("JLC06161H-3313".into()), ..thin.clone() };
    let cases =
        [(&four, 0, 90.0), (&four, 3, 120.0), (&thin, 0, 90.0), (&thin, 0, 100.0), (&six, 0, 85.0), (&six, 2, 90.0), (&six, 2, 100.0)];
    std::thread::scope(|scope| {
        for (k, (board, layer, ohms)) in cases.into_iter().enumerate() {
            scope.spawn(move || {
                let layer = Copper(layer);
                let form = pair_form(board, layer, ohms);
                assert!((form.ohms / ohms - 1.0).abs() < 0.04, "{form:?} for {ohms} ohm in {layer:?}");
                let s = on_squares(pair_section(board, layer, form.width_mm, form.gap_mm));
                let ours = s.differential_ohms();
                let at = std::env::temp_dir().join(format!("nihilo-pair-{}-{k}.bmp", std::process::id()));
                let [a, b, c] = DOTS.map(|dot| asked(&s, dot, &at));
                // What it misses shrinks by the same factor each time: where this ends, by Aitken.
                let theirs = c - (c - b).powi(2) / ((c - b) - (b - a));
                std::fs::remove_file(&at).unwrap();
                println!("{s:?}: {ours:.1} ohm, atlc says {theirs:.1} after {a:.1}, {b:.1}, {c:.1}");
                assert!((ours / theirs - 1.0).abs() < 0.02, "{s:?}: {ours} ohm, atlc says {theirs}");
            });
        }
    });
}
