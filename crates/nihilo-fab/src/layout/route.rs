//! Connects the pads of placed parts.

mod negotiate;
mod raster;
pub(crate) mod scene;
mod search;

use super::pour::pour;
use negotiate::Router;
use nihilo_ir::{Design, Layer, Layout, Placement, Track, Unrouted, Via};
use scene::Scene;
use search::Prices;

/// A layout without letters: tracks, vias, areas, and the connections that
/// could not be made. `placements` ascend by part and do not clash.
pub fn route(d: &Design, placements: Vec<Placement>, _seed: u64) -> Layout {
    let mut l = Layout { placements, ..Layout::default() };
    let scene = Scene::new(d, &l.placements);
    let prices = Prices { step: [[10, 14], [15, 21]], via: 250, bend: [8, 40], thin: 3 };
    let mut router = Router::new(&scene, prices);
    let order: Vec<usize> = (0..router.nets.len()).collect();
    router.run(&order);
    draw(&router, &mut l);
    l.pours = pour(d, &l);
    l
}

fn draw(r: &Router, l: &mut Layout) {
    let rules = &r.scene.board.rules;
    for net in &r.nets {
        for w in &net.ways {
            let nodes: Vec<usize> = w.path.nodes.iter().map(|n| *n as usize).collect();
            let mut i = 0;
            while i + 1 < nodes.len() {
                let step = negotiate::direction(nodes[i], nodes[i + 1], r.raster.nx);
                let Some(step) = step else {
                    let (x_mm, y_mm) = r.raster.point(nodes[i]);
                    let via = Via { net: net.id, x_mm, y_mm, drill_mm: rules.via_drill_mm, diameter_mm: rules.via_mm };
                    if !l.vias.contains(&via) {
                        l.vias.push(via);
                    }
                    i += 1;
                    continue;
                };
                let mut j = i + 1;
                while j + 1 < nodes.len()
                    && negotiate::direction(nodes[j], nodes[j + 1], r.raster.nx) == Some(step)
                    && w.path.wide[j] == w.path.wide[i]
                {
                    j += 1;
                }
                let layer = Layer::ALL[nodes[i] / r.raster.side()];
                let width_mm = if w.path.wide[i] { rules.power_track_mm } else { rules.track_mm };
                l.tracks.push(Track { net: net.id, layer, width_mm, from: r.raster.point(nodes[i]), to: r.raster.point(nodes[j]) });
                i = j;
            }
        }
        for (a, b) in &net.missing {
            let at = |i: usize| r.scene.pads[net.pads[i]].at;
            l.unrouted.push(Unrouted { net: net.id, from: at(*a), to: at(*b) });
        }
    }
}
