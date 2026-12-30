//! Copper below an antenna: on which layers a `keepout` clears it.

use nihilo_fab::{LayoutOptions, drc, layout};
use nihilo_geom::{Shape, area, intersect, place};
use nihilo_ir::*;
use nihilo_lang::{Project, compile};

fn board(word: &str, more: &str) -> Design {
    let source = format!(
        "use passive
        part Radio {{
            class module
            brief \"Radio with its antenna\"
            pin 1 V passive
            pin 2 G passive
            pin 3 IO passive
            source {{ mpn \"any\"; by-hand; price 1USD; as-of \"2026-12-24\" }}
            footprint \"RADIO\" {{
                pad 1 rect 1mm x 1mm at -4mm -6mm
                pad 2 rect 1mm x 1mm at 0mm -6mm
                pad 3 rect 1mm x 1mm at 4mm -6mm
                keepout 10mm x 9mm at 0mm 2mm {word}
                courtyard 12mm x 16mm
            }}
            body 12mm x 16mm x 1mm
        }}
        device Beacon {{
            net V5 5V
            net GND ground
            net IO
            net LEFT
            u: Radio
            u.V -- V5
            u.G -- GND
            u.IO -- IO
            V5 -- c: Cap(1uF, volts: 25V) -- GND
            IO -- r1: Res(1k) -- LEFT -- r2: Res(1k) -- GND
            board {{ size 30mm x 30mm; layers 4; test-points none
                place u at 15mm 15mm
                place r1 at 4mm 22mm
                place r2 at 26mm 22mm
                {more} }}
        }}"
    );
    let mut project = Project::detached();
    project.overlay.insert("hw/main.nhl".into(), source);
    let c = compile(&project);
    c.design.unwrap_or_else(|| panic!("{}", c.diags.render(&c.sources)))
}

/// Square millimetres of copper in the area on each layer, from the top down.
fn copper(d: &Design) -> Vec<f64> {
    let l = layout(d, &LayoutOptions { seed: 1, effort: 1 }).unwrap_or_else(|e| panic!("{e:?}"));
    let found = drc(d, &l);
    assert!(found.0.is_empty(), "{}", found.render(&Default::default()));
    let p = l.placements.iter().find(|p| d.parts[p.part].path == "u").unwrap();
    let kept = [place::rect(p, &d.footprint(p.part).keepouts[0].area).polygon(1e-3).into()];
    let on = |layer: Copper| {
        let poured = l.pours.iter().filter(|x| x.layer == layer).flat_map(|x| x.polygons.clone());
        let tracks = l.tracks.iter().filter(|t| t.layer == layer).map(|t| Shape::stroke(t.from, t.to, t.width_mm).polygon(1e-3).into());
        poured.chain(tracks).map(|x| area(&intersect(&[x], &kept))).sum()
    };
    d.board.coppers().map(on).collect()
}

#[test]
fn copper_on_the_other_side() {
    let one = copper(&board("", ""));
    assert!(one[..3].iter().all(|a| *a < 0.01) && one[3] > 50.0, "{one:?}");
    let all = copper(&board("through", ""));
    assert!(all.iter().all(|a| *a < 0.01), "{all:?}");
}

#[test]
fn parts_on_the_other_side() {
    let clashes = |word: &str| {
        let d = board(word, "place c at 15mm 17mm; place c bottom");
        let fixed: Vec<Placement> = d.real_parts().filter_map(|(id, _)| place::fixed(&d, id)).collect();
        place::clashes(&d, &fixed)
            .into_iter()
            .map(|(a, b, why)| (d.parts[a].path.clone(), b.map(|b| d.parts[b].path.clone()), why))
            .collect::<Vec<_>>()
    };
    assert_eq!(clashes(""), []);
    assert_eq!(clashes("through"), [("c".to_string(), Some("u".to_string()), place::Clash::Through)]);
}
