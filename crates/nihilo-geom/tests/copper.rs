//! A small board, read as copper.

use nihilo_geom::copper::{Origin, holes, of_net, pieces};
use nihilo_geom::{area, contains};
use nihilo_ir::{Design, Layer, Layout, Placement, Polygon, Pour, Track, Via};
use nihilo_lang::{Project, compile};

fn device() -> Design {
    let source = "use connector/header, passive
        device T {
            net V 3.3V
            net GND ground
            link: Header4
            link.P1 -- GND
            link.P4 -- V
            V -- r: Res(1k) -- GND
            board { size 30mm x 20mm; screws \"M2.5\" inset 3.5mm }
        }";
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source.into());
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

#[test]
fn copper_and_holes_of_a_small_board() {
    let d = device();
    let (v, gnd) = (d.net_by_name("V").unwrap(), d.net_by_name("GND").unwrap());
    let (link, r) = (d.part_by_path("link").unwrap(), d.part_by_path("r").unwrap());
    let at = |part, x_mm, y_mm, layer| Placement { part, x_mm, y_mm, rot_deg: 0.0, layer };
    let mut placements = vec![at(link, 10.0, 10.0, Layer::Top), at(r, 20.0, 10.0, Layer::Bottom)];
    placements.sort_by_key(|p| p.part);
    let square = Polygon::from(vec![(16.0, 4.0), (22.0, 4.0), (22.0, 8.0), (16.0, 8.0)]);
    let l = Layout {
        placements,
        tracks: vec![Track { net: v, layer: Layer::Top, width_mm: 0.4, from: (15.0, 5.0), to: (18.0, 5.0) }],
        vias: vec![Via { net: v, x_mm: 18.0, y_mm: 5.0, drill_mm: 0.3, diameter_mm: 0.6 }],
        pours: vec![Pour { net: v, layer: Layer::Bottom, polygons: vec![square] }],
        ..Layout::default()
    };

    // The header is on both sides, the resistor below only, its first pad to the
    // right of the second as seen from above.
    let (top, bottom) = (pieces(&d, &l, Layer::Top), pieces(&d, &l, Layer::Bottom));
    assert_eq!((top.len(), bottom.len()), (4 + 1 + 1, 4 + 2 + 1));
    let first = bottom.iter().find(|p| p.origin == Origin::Pad(r, 0)).unwrap();
    assert_eq!((first.net, first.shape.distance_to((20.825, 10.0))), (Some(v), 0.0));
    let loose = top.iter().filter(|p| p.net.is_none()).count();
    assert_eq!(loose, 2);

    // Track and via overlap in half a disc and a bit.
    let track = 3.0 * 0.4 + std::f64::consts::PI * 0.04;
    let on_top = of_net(&d, &l, Layer::Top, v);
    let pad = top.iter().find(|p| p.net == Some(v) && matches!(p.origin, Origin::Pad(..))).unwrap();
    let pad = area(&[pad.shape.polygon(1e-4).into()]);
    assert!((track + pad..track + pad + 0.2).contains(&area(&on_top)), "{}", area(&on_top));
    assert!(contains(&on_top, (16.5, 5.1)) && !contains(&on_top, (16.5, 6.0)));
    // The via lies within the pour.
    assert!(contains(&of_net(&d, &l, Layer::Bottom, v), (16.5, 6.0)));
    assert!(!contains(&of_net(&d, &l, Layer::Bottom, gnd), (16.5, 6.0)));

    let holes = holes(&d, &l);
    assert_eq!(holes.iter().filter(|h| h.plated).count(), 4 + 1);
    let screws: Vec<Origin> = holes.iter().filter(|h| !h.plated).map(|h| h.origin).collect();
    assert_eq!(screws, (0..4).map(Origin::Screw).collect::<Vec<_>>());
}
