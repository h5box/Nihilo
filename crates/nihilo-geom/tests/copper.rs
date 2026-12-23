//! A small board, read as copper, mask and ink.

use nihilo_geom::copper::{Origin, holes, of_net, pieces};
use nihilo_geom::surface::{INK_GAP_MM, Ink, Mark, ink, letters, openings, paste, printed};
use nihilo_geom::{area, contains};
use nihilo_ir::{Design, Layer, Layout, Placement, Polygon, Pour, SilkText, Track, Via};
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

/// The header's outline ends before its holes, the resistor's ink is on the
/// other side, letters keep away from the edge.
#[test]
fn mask_and_ink_of_a_small_board() {
    let d = device();
    let (link, r) = (d.part_by_path("link").unwrap(), d.part_by_path("r").unwrap());
    let at = |part, x_mm, y_mm, layer| Placement { part, x_mm, y_mm, rot_deg: 0.0, layer };
    let mut placements = vec![at(link, 10.0, 10.0, Layer::Top), at(r, 20.0, 10.0, Layer::Bottom)];
    placements.sort_by_key(|p| p.part);
    let text = |text: &str, x_mm, y_mm, layer| SilkText { text: text.into(), layer, x_mm, y_mm, rot_deg: 0.0 };
    let texts = vec![text("TOP", 10.0, 16.0, Layer::Top), text("LL", 15.0, 0.6, Layer::Bottom), text("H", 3.5, 3.5, Layer::Bottom)];
    let l = Layout { placements, texts, ..Layout::default() };

    let (top, bottom) = (openings(&d, &l, Layer::Top), openings(&d, &l, Layer::Bottom));
    assert_eq!((top.len(), bottom.len()), (4 + 4, 4 + 2 + 4));
    assert_eq!((paste(&d, &l, Layer::Top).len(), paste(&d, &l, Layer::Bottom).len()), (0, 2));

    for layer in Layer::ALL {
        let open = openings(&d, &l, layer);
        let printed = printed(&d, &l, layer);
        for i in &printed {
            let gap = open.iter().map(|o| o.shape.distance(&i.shape())).fold(f64::INFINITY, f64::min);
            assert!(gap > INK_GAP_MM - 1e-6, "{gap} {i:?}");
            for p in [i.from, i.to] {
                let in_from_edge = p.0.min(30.0 - p.0).min(p.1).min(20.0 - p.1) - i.width_mm / 2.0;
                assert!(in_from_edge > INK_GAP_MM - 1e-6, "{i:?}");
            }
        }
        let whole = |text| {
            let of = |ink: &[Ink]| ink.iter().filter(|i| i.mark == Mark::Text(text)).copied().collect::<Vec<_>>();
            of(&printed) == of(&ink(&d, &l, layer))
        };
        assert_eq!([whole(0), whole(1), whole(2)], if layer == Layer::Top { [true; 3] } else { [true, false, false] });
    }

    // On the solder side an L has its foot to the left, as seen through the board.
    let foot = letters(&l.texts[1], &d.board.rules).into_iter().filter(|(a, b)| a.1 == b.1).map(|(a, b)| b.0 - a.0);
    assert!(foot.clone().count() == 2 && foot.clone().all(|dx| dx < 0.0), "{:?}", foot.collect::<Vec<_>>());
}
