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
    stand_well(Face::Bottom);
}

/// A board whose solder side lies against cells is touched from above, between the parts.
#[test]
fn spots_stand_on_the_side_that_the_source_says() {
    stand_well(Face::Top);
}

fn stand_well(side: Face) {
    let mut d = sentinel();
    d.board.spots = Some(side);
    let mut l = board(&d, 1, &[0.0, 90.0, 180.0, 270.0]);
    let before = l.clone();
    nihilo_fab::add_spots(&d, &mut l);
    assert!(l.spots.len() >= 3, "{:?}", l.spots);
    assert!(l.spots.iter().all(|s| s.face == side), "{:?}", l.spots);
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
        // A pin in a hole shows on the side where its part is not.
        let faces = |part: PartId| l.placement(part).is_some_and(|p| p.face != side);
        let probe = Probe { name: "the contact".into(), net: s.net, at_mm: (s.x_mm, s.y_mm), from_below: side == Face::Bottom };
        assert_eq!(nihilo_mech::obstacle(&d, &l, &probe), None, "{s:?}");
        let round =
            |r: PinRef| faces(r.part) && d.footprint(r.part).pads.iter().any(|p| d.pad_pin(r.part, p) == Some(r) && p.kind == PadKind::Tht);
        let point = |r: PinRef| d.def(r.part).class == PartClass::TestPoint && l.placement(r.part).is_some_and(|p| p.face == side);
        assert!(!d.pins_on(s.net).any(|(r, _)| point(r)), "{s:?}");
        assert!(!d.pins_on(s.net).any(|(r, _)| !d.def(r.part).footprints.is_empty() && round(r)), "{s:?} has a hole to touch");
    }
    let mut again = before.clone();
    nihilo_fab::add_spots(&d, &mut again);
    assert_eq!(again.spots, l.spots);
}

/// A spot is a test point for whoever reads the files, and that has a courtyard: a screw may stand no
/// nearer to a spot, and the edge of the board neither.
#[test]
fn a_spot_leaves_room_for_screws_and_edges() {
    let d = sentinel();
    let l = board(&d, 1, &[0.0, 90.0, 180.0, 270.0]);
    let with = |d: &Design| {
        let mut l = l.clone();
        nihilo_fab::add_spots(d, &mut l);
        l.spots
    };
    let stands = |d: &Design, s: &Spot| {
        let yard = Shape::rect((s.x_mm, s.y_mm), (CONTACTS_APART_MM, CONTACTS_APART_MM), 0.0, 0.0);
        nihilo_geom::place::takes_yard(d, &yard)
    };
    let mut moved = 0;
    for s in with(&d) {
        assert!(stands(&d, &s), "{s:?}");
        let mut other = d.clone();
        // Its copper is far enough from the screw, its courtyard is not.
        other.board.holes.push(BoardHole { x_mm: s.x_mm + 2.0, y_mm: s.y_mm, thread_mm: 1.0, drill_mm: 1.0, keepout_mm: 2.0 });
        assert!(!stands(&other, &s));
        let new = with(&other);
        assert!(new.iter().all(|s| stands(&other, s)), "{new:?}");
        let mut narrow = d.clone();
        narrow.board.width_mm = s.x_mm + 1.1;
        assert!(!stands(&narrow, &s));
        assert!(with(&narrow).iter().all(|s| stands(&narrow, s)));
        moved += usize::from(!new.contains(&s));
    }
    assert!(moved > 0);
}

/// Who wants no test points gets no bare copper either.
#[test]
fn none_where_the_source_says_so() {
    let mut d = sentinel();
    let mut l = board(&d, 1, &[0.0, 90.0, 180.0, 270.0]);
    d.board.spots = None;
    let before = l.clone();
    nihilo_fab::add_spots(&d, &mut l);
    assert_eq!((l.spots.len(), l.vias.len(), l.pours), (0, before.vias.len(), before.pours));
}
