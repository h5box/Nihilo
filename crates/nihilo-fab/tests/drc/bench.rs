//! A board drawn by hand, small enough to work out every distance on paper.

#![allow(dead_code)]

use super::board::device;
use nihilo_fab::drc;
use nihilo_ir::*;

/// The heights at which the four nets run across the board.
pub const V: f64 = 9.0;
pub const G: f64 = 13.0;
pub const S: f64 = 17.0;
pub const T: f64 = 21.0;

pub struct Bench {
    pub d: Design,
    pub l: Layout,
}

/// Two combs with four pads each, joined by four tracks:
///
/// ```text
///  21  a4 ------ T ------ b4
///  17  a3 ------ S ------ b3
///  13  a2 ------ G ------ b2
///   9  a1 ------ V ------ b1
///      10        20       30
/// ```
pub fn bench() -> Bench {
    let nets: String = ["V", "G", "S", "T"].iter().enumerate().map(|(i, n)| format!("a.P{p} -- {n}\nb.P{p} -- {n}\n", p = i + 1)).collect();
    let body = format!("net V 3.3V\nnet G ground\nnet S\nnet T\na: Header4\nb: Header4\n{nets}board {{ size 40mm x 30mm; corner 0mm }}");
    let mut d = device("connector/header", &body);
    let pads = (0..4).map(|i| pad(&(i + 1).to_string(), PadKind::Smd, (0.0, 4.0 * f64::from(i)), (1.0, 1.0), None)).collect();
    let comb = Footprint {
        name: "Comb".into(),
        pads,
        windows: Vec::new(),
        courtyard: RectMm { x0: -1.0, y0: -1.0, x1: 1.0, y1: 13.0 },
        silk: Vec::new(),
        pin1_mark: None,
        edge: None,
        keepouts: Vec::new(),
        body: Some(Body { size_mm: (1.0, 12.0, 1.0), offset_mm: (0.0, 6.0, 0.0), ..Body::default() }),
    };
    let def = d.parts[0].def;
    let first = d.defs[def].footprints.len();
    d.defs[def].footprints.extend([comb.clone(), comb]);
    for (i, part) in d.parts.iter_mut().enumerate().take(2) {
        part.footprint = first + i;
    }
    let at = |part: PartId, x_mm: f64| Placement { part, x_mm, y_mm: V, rot_deg: 0.0, face: Face::Top };
    let l = Layout { placements: vec![at(0, 10.0), at(1, 30.0)], ..Layout::default() };
    let mut b = Bench { d, l };
    for y in [V, G, S, T] {
        b.lay(y, Face::Top, &[(10.0, y), (30.0, y)]);
    }
    b
}

pub fn pad(num: &str, kind: PadKind, (x, y): (f64, f64), (w, h): (f64, f64), drill: Option<(f64, f64)>) -> Pad {
    let shape = if kind == PadKind::Smd { PadShape::Rect } else { PadShape::Oval };
    Pad { num: num.into(), kind, shape, x, y, w, h, drill, paste: kind == PadKind::Smd }
}

pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Polygon {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)].into()
}

impl Bench {
    /// The net that runs at this height.
    pub fn net(&self, y: f64) -> NetId {
        let name = ["V", "G", "S", "T"][[V, G, S, T].iter().position(|h| *h == y).unwrap()];
        self.d.nets.iter().position(|n| n.name == name).unwrap()
    }

    /// Footprint of the left or the right comb.
    pub fn comb(&mut self, i: usize) -> &mut Footprint {
        let part = &self.d.parts[i];
        &mut self.d.defs[part.def].footprints[part.footprint]
    }

    pub fn lay(&mut self, net: f64, layer: Face, points: &[(f64, f64)]) {
        let net = self.net(net);
        self.l.tracks.extend(points.windows(2).map(|w| Track { net, layer: Copper(layer as u8), width_mm: 0.2, from: w[0], to: w[1] }));
    }

    pub fn cut(&mut self, net: f64) {
        let net = self.net(net);
        self.l.tracks.retain(|t| t.net != net);
    }

    /// The track of a net leaves its height between 15 and 25 mm and runs at `y`.
    pub fn detour(&mut self, net: f64, y: f64) {
        self.cut(net);
        self.lay(net, Face::Top, &[(10.0, net), (15.0, net), (15.0, y), (25.0, y), (25.0, net), (30.0, net)]);
    }

    pub fn via(&mut self, net: f64, x_mm: f64, y_mm: f64) -> &mut Via {
        self.l.vias.push(Via { net: self.net(net), x_mm, y_mm, drill_mm: 0.3, diameter_mm: 0.6 });
        self.l.vias.last_mut().unwrap()
    }

    pub fn pour(&mut self, net: f64, layer: Face, polygons: Vec<Polygon>) {
        self.l.pours.push(Pour { net: self.net(net), layer: Copper(layer as u8), polygons });
    }

    /// One more pad of the left comb, in coordinates of the board, without a net.
    pub fn extra(&mut self, kind: PadKind, (x, y): (f64, f64), size: (f64, f64), drill: Option<(f64, f64)>) {
        self.comb(0).pads.push(pad("9", kind, (x - 10.0, y - V), size, drill));
    }

    pub fn keepout(&mut self, (x0, y0, x1, y1): (f64, f64, f64, f64), tracks: bool, vias: bool, pour: bool) {
        let area = RectMm { x0: x0 - 10.0, y0: y0 - V, x1: x1 - 10.0, y1: y1 - V };
        self.comb(0).keepouts.push(Keepout { area, tracks, vias, pour, through: false });
    }

    /// The last one goes through to the other side.
    pub fn through(&mut self) {
        self.comb(0).keepouts.last_mut().unwrap().through = true;
    }

    pub fn screw(&mut self, x_mm: f64, y_mm: f64) {
        self.d.board.holes.push(BoardHole { x_mm, y_mm, thread_mm: 2.0, drill_mm: 2.2, keepout_mm: 5.0 });
    }

    pub fn found(&self) -> Diags {
        drc(&self.d, &self.l)
    }

    pub fn codes(&self) -> Vec<String> {
        self.found().0.iter().map(|x| x.code.clone()).collect()
    }

    #[track_caller]
    pub fn is_right(&self) {
        let found = self.found();
        assert!(found.0.is_empty(), "{}", found.render(&Default::default()));
    }

    /// Exactly one finding, with this code. It is returned.
    #[track_caller]
    pub fn is_wrong(&self, code: &str) -> Diag {
        let found = self.found();
        let said = found.render(&Default::default());
        assert!(found.0.len() == 1 && found.0[0].code == code, "expected {code} alone: {said}");
        found.0[0].clone()
    }
}
