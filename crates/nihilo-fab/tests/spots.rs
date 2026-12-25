//! Bare copper for the jig on finished boards.

mod files;

use files::*;
use nihilo_geom::{Shape, copper};
use nihilo_ir::*;

fn told(d: &Design, l: &Layout) -> Vec<String> {
    let mut all: Vec<String> = nihilo_fab::drc(d, l).0.into_iter().map(|x| x.message).collect();
    all.sort();
    all
}

/// Each lies on copper of its net, far enough from the others for a contact, and no rule is
/// broken that was kept before.
#[test]
fn a_spot_is_on_its_net_and_in_nobodys_way() {
    let d = sentinel();
    let mut l = board(&d, 1, &[0.0, 90.0, 180.0, 270.0]);
    let before = l.clone();
    nihilo_fab::add_spots(&d, &mut l);
    assert!(l.spots.len() >= 3, "{:?}", l.spots);
    let (old, new) = (told(&d, &before), told(&d, &l));
    assert!(new.iter().all(|m| old.contains(m)), "{new:#?}");
    assert_eq!(l.tracks[..before.tracks.len()], before.tracks[..], "nothing that was there moves");
    assert_eq!(l.vias[..before.vias.len()], before.vias[..]);
    for (i, s) in l.spots.iter().enumerate() {
        let disc = Shape::disc((s.x_mm, s.y_mm), s.diameter_mm);
        let layer = d.board.copper(s.face);
        let touches = |p: &copper::Piece| !matches!(p.origin, copper::Origin::Spot(_)) && p.shape.distance(&disc) <= 0.0;
        let around: Vec<Option<NetId>> = copper::pieces(&d, &l, layer).iter().filter(|p| touches(p)).map(|p| p.net).collect();
        assert!(!around.is_empty() && around.iter().all(|n| *n == Some(s.net)), "{s:?} touches {around:?}");
        // As squares: a board that is read back has a test point for each, and those have square courtyards.
        let apart = |x: f64, y: f64| (x - s.x_mm).abs().max((y - s.y_mm).abs()) >= CONTACTS_APART_MM;
        for o in &l.spots[i + 1..] {
            assert!(o.net != s.net && apart(o.x_mm, o.y_mm), "{s:?} {o:?}");
        }
        for p in l.placements.iter().filter(|p| d.def(p.part).class == PartClass::TestPoint && p.face == s.face) {
            assert!(apart(p.x_mm, p.y_mm), "{s:?} {p:?}");
        }
        let yard = Shape::rect((s.x_mm, s.y_mm), (CONTACTS_APART_MM, CONTACTS_APART_MM), 0.0, 0.0);
        for p in &l.placements {
            let footing = nihilo_geom::place::Footing::new(&d, p);
            assert!(footing.floor(s.face).iter().all(|f| f.distance(&yard) > 0.0), "{s:?} is in the way of {}", d.parts[p.part].path);
        }
        let round = |r: PinRef| d.footprint(r.part).pads.iter().any(|p| d.pad_pin(r.part, p) == Some(r) && p.kind == PadKind::Tht);
        assert!(!d.pins_on(s.net).any(|(r, _)| !d.def(r.part).is_virtual() && d.def(r.part).class == PartClass::TestPoint), "{s:?}");
        assert!(!d.pins_on(s.net).any(|(r, _)| !d.def(r.part).footprints.is_empty() && round(r)), "{s:?} has a hole to touch");
    }
    let mut again = before.clone();
    nihilo_fab::add_spots(&d, &mut again);
    assert_eq!(again.spots, l.spots);
}

/// Who wants no test points gets no bare copper either.
#[test]
fn none_where_the_source_says_so() {
    let mut d = sentinel();
    let mut l = board(&d, 1, &[0.0, 90.0, 180.0, 270.0]);
    d.board.spots = false;
    let before = l.clone();
    nihilo_fab::add_spots(&d, &mut l);
    assert_eq!((l.spots.len(), l.vias.len(), l.pours), (0, before.vias.len(), before.pours));
}
