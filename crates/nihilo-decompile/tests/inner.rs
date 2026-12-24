//! Copper inside of a board that small files draw by hand: planes shown as what is missing from
//! them, holes that end inside, layers that are not there.

mod common;

use common::compare::rendered;
use nihilo_decompile::Board;
use nihilo_ir::{Diags, Face};

type Files = Vec<(String, Vec<u8>)>;

fn file(name: &str, text: String) -> (String, Vec<u8>) {
    (name.into(), text.into_bytes())
}

/// A film with attributes at its head, discs `(x, y, diameter)` and lines `(from, to, width)`.
type Line = ((f64, f64), (f64, f64), f64);
fn film(head: &str, discs: &[(f64, f64, f64)], lines: &[Line]) -> String {
    let n = |v: f64| (v * 1e6).round() as i64;
    let (mut apertures, mut body, mut d) = (String::new(), String::new(), 9);
    for (x, y, wide) in discs {
        d += 1;
        apertures += &format!("%ADD{d}C,{wide}*%\n");
        body += &format!("D{d}*\nX{}Y{}D03*\n", n(*x), n(*y));
    }
    for (a, b, wide) in lines {
        d += 1;
        apertures += &format!("%ADD{d}C,{wide}*%\n");
        body += &format!("D{d}*\nX{}Y{}D02*\nX{}Y{}D01*\n", n(a.0), n(a.1), n(b.0), n(b.1));
    }
    format!("{head}%FSLAX46Y46*%\n%MOMM*%\n{apertures}G01*\n{body}M02*\n")
}

const HOLES: [(f64, f64); 6] = [(5.0, 5.0), (10.0, 5.0), (15.0, 5.0), (5.0, 15.0), (10.0, 15.0), (15.0, 15.0)];

fn drill(head: &str, at: &[(f64, f64)]) -> String {
    let holes: String = at.iter().map(|(x, y)| format!("X{x:.3}Y{y:.3}\n")).collect();
    format!("M48\n{head}METRIC\nT1C0.600\n%\nG90\nT1\n{holes}M30\n")
}

fn rings(at: &[(f64, f64)], wide: f64) -> Vec<(f64, f64, f64)> {
    at.iter().map(|(x, y)| (*x, *y, wide)).collect()
}

/// 20 x 20 mm with six plated holes; what is inside is for the test to add.
fn outside() -> Files {
    let square = [
        ((0.0, 0.0), (20.0, 0.0), 0.1),
        ((20.0, 0.0), (20.0, 20.0), 0.1),
        ((20.0, 20.0), (0.0, 20.0), 0.1),
        ((0.0, 20.0), (0.0, 0.0), 0.1),
    ];
    vec![
        file("x.GTL", film("", &rings(&HOLES, 1.2), &[])),
        file("x.GBL", film("", &rings(&HOLES, 1.2), &[])),
        file("x.GTS", film("", &rings(&HOLES, 1.3), &[])),
        file("x.GBS", film("", &rings(&HOLES, 1.3), &[])),
        file("x.GKO", film("", &[], &square)),
    ]
}

fn with(more: &[(&str, String)]) -> Files {
    let mut files = outside();
    files.extend(more.iter().map(|(n, t)| file(n, t.clone())));
    files
}

fn read(files: &Files) -> (Board, Diags) {
    Board::read(files).unwrap_or_else(|e| panic!("{}", rendered(&e)))
}

/// The groups that the holes fall into, each named by the first of its holes.
fn groups(board: &Board, side: Face) -> Vec<usize> {
    let nets: Vec<usize> = HOLES.iter().map(|p| board.net_at(side, *p).expect("a ring")).collect();
    nets.iter().map(|n| nets.iter().position(|m| m == n).unwrap()).collect()
}

fn refused(files: &Files) -> String {
    match Board::read(files) {
        Ok((_, notes)) => panic!("not refused: {}", rendered(&notes)),
        Err(e) => {
            assert_eq!(e.0[0].code, "D005", "{}", rendered(&e));
            e.0[0].message.clone()
        }
    }
}

/// Holes 0 and 1 have a clearance around them, a line divides the plane between 2 and the rest.
/// Said by an attribute, by the polarity of the image, and by nothing but the name.
#[test]
fn planes_drawn_as_what_is_missing() {
    let cut = [((13.0, -1.0), (13.0, 10.0), 0.4), ((13.0, 10.0), (21.0, 10.0), 0.4)];
    let clear = rings(&HOLES[..2], 1.4);
    for (name, head, noted) in
        [("x.G1", "%TF.FileFunction,Copper,L2,Inr,Plane*%\n%TF.FilePolarity,Negative*%\n", 0), ("x.G1", "%IPNEG*%\n", 0), ("x.GP1", "", 1)]
    {
        let (board, notes) = read(&with(&[(name, film(head, &clear, &cut)), ("x.drl", drill("", &HOLES))]));
        for side in Face::ALL {
            assert_eq!(groups(&board, side), [0, 1, 2, 3, 3, 3], "{name} {head}");
        }
        let said = notes.0.iter().filter(|n| n.message.contains("what is cut out")).count();
        assert_eq!(said, noted, "{}", rendered(&notes));
    }
    // An image that is turned around twice shows the copper itself.
    let twice = "%IPNEG*%\n%TF.FilePolarity,Negative*%\n";
    let track = [((5.0, 5.0), (10.0, 5.0), 0.3)];
    let (board, _) = read(&with(&[("x.G1", film(twice, &rings(&HOLES, 1.0), &track)), ("x.drl", drill("", &HOLES))]));
    assert_eq!(groups(&board, Face::Top), [0, 0, 2, 3, 4, 5]);
}

/// Copper that only passes over a hole that ends above it is not joined by it.
#[test]
fn holes_that_end_inside() {
    let across = |y: f64| film("", &[], &[((4.0, y), (16.0, y), 0.3)]);
    let layers = |blind: &str| {
        let mut files = with(&[("x.G1", across(5.0)), ("x.G2", across(15.0)), ("x.drl", drill("", &HOLES[..3]))]);
        files.push(file("y.drl", drill(blind, &HOLES[3..])));
        files
    };
    // Through all, the second track inside joins the last three.
    assert_eq!(groups(&read(&layers("; #@! TF.FileFunction,Plated,1,4,PTH\n")).0, Face::Top), [0, 0, 0, 3, 3, 3]);
    let (board, _) = read(&layers("; #@! TF.FileFunction,Plated,1,2,Blind\n"));
    assert_eq!(groups(&board, Face::Top), [0, 0, 0, 3, 4, 5]);
    assert_eq!(groups(&board, Face::Bottom), [0, 0, 0, 3, 4, 5]);
    let (board, _) = read(&layers("; #@! TF.FileFunction,Plated,3,4,Blind\n"));
    assert_eq!(groups(&board, Face::Top), [0, 0, 0, 3, 4, 5]);
    assert_eq!(groups(&board, Face::Bottom), [0, 0, 0, 3, 3, 3]);
    // A name is no proof, and asks for one.
    let mut files = layers("");
    files.last_mut().unwrap().0 = "x-blind.drl".into();
    assert!(refused(&files).contains("x-blind.drl"));
}

#[test]
fn layers_that_are_not_there() {
    let track = |y: f64| film("", &rings(&HOLES, 1.0), &[((4.0, y), (16.0, y), 0.3)]);
    let through = "; #@! TF.FileFunction,Plated,1,4,PTH\n";
    assert!(refused(&with(&[("x.drl", drill(through, &HOLES))])).contains("4 layers"));
    assert!(refused(&with(&[("x.G1", track(5.0)), ("x.drl", drill(through, &HOLES))])).contains("inside there are 1"));
    assert!(refused(&with(&[("x.G1", track(5.0)), ("x.G3", track(15.0)), ("x.drl", drill("", &HOLES))])).contains("from number 1 to 3"));
    // The pads of a layer from another board.
    let strange = film("", &[(3.0, 3.0, 1.0), (7.0, 3.0, 1.0), (3.0, 8.0, 1.0), (9.0, 9.0, 1.0), (17.0, 11.0, 1.0)], &[]);
    let refused = Board::read(&with(&[("x.G1", strange), ("x.drl", drill("", &HOLES))])).err().expect("another board");
    assert_eq!(refused.0[0].code, "D007");
}

/// Nothing says how many layers there are, but tracks lead to holes and end there.
#[test]
fn vias_that_lead_nowhere() {
    let mut files = with(&[("x.drl", drill("", &HOLES))]);
    let tracks: Vec<_> = HOLES.iter().map(|p| (*p, (p.0 + 2.5, p.1 + 2.0), 0.3)).collect();
    files[0] = file("x.GTL", film("", &rings(&HOLES, 1.2), &tracks));
    // Covered by the mask, as vias are.
    files[2] = file("x.GTS", film("", &[(1.0, 1.0, 0.5)], &[]));
    files[3] = file("x.GBS", film("", &[(1.0, 1.0, 0.5)], &[]));
    let (_, notes) = read(&files);
    assert!(notes.0.iter().any(|n| n.code == "D005"), "{}", rendered(&notes));
}
