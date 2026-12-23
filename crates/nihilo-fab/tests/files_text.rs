//! Every character of the files of one small board, written down by hand after the
//! specifications of Gerber (2026.05) and XNC (2021.11). This needs no other program.

mod files;

use files::compile;
use nihilo_ir::*;
use std::collections::BTreeMap;

/// 20 x 10 mm with one part, turned by 90 degrees: a soldered pad, a plated slot and a
/// peg without copper. Two tracks and a via on its supply, ground below.
fn small() -> (Design, Layout) {
    let mut d = compile("device Small { net V5 5V\n net GND ground\n V5 -- r: Res(1k) -- GND\n board { size 20mm x 10mm; corner 1mm } }");
    (d.name, d.version) = ("small".into(), "1.2.3".into());
    d.board.rules.mask_margin_mm = 0.05;
    let part = d.part_by_path("r").unwrap();
    let pad = |num: &str, kind, shape, (x, y), (w, h), drill| Pad {
        num: num.into(),
        kind,
        shape,
        x,
        y,
        w,
        h,
        drill,
        paste: kind == PadKind::Smd,
    };
    let (def, choice) = (d.parts[part].def, d.parts[part].footprint);
    d.defs[def].footprints[choice] = Footprint {
        pads: vec![
            pad("1", PadKind::Smd, PadShape::Rect, (-1.5, 0.0), (1.0, 1.2), None),
            pad("2", PadKind::Tht, PadShape::Oval, (1.5, 0.0), (1.2, 2.0), Some((0.65, 1.45))),
            pad("", PadKind::Npth, PadShape::Circle, (0.0, 3.0), (1.05, 1.05), Some((1.05, 1.05))),
        ],
        silk: vec![SilkLine { from: (-2.5, 1.5), to: (2.5, 1.5), width_mm: 0.15 }],
        pin1_mark: Some((-1.5, -1.5)),
        ..d.footprint(part).clone()
    };
    let (v5, layer) = (d.net_by_name("V5").unwrap(), Layer::Top);
    let track = |from, to| Track { net: v5, layer, width_mm: 0.3, from, to };
    let ground = Polygon {
        outer: vec![(3.0, 1.0), (19.0, 1.0), (19.0, 9.0), (3.0, 9.0)],
        holes: vec![vec![(11.0, 4.0), (11.0, 6.0), (13.0, 6.0), (13.0, 4.0)]],
    };
    let l = Layout {
        placements: vec![Placement { part, x_mm: 5.0, y_mm: 5.0, rot_deg: 90.0, layer }],
        tracks: vec![track((5.0, 3.5), (12.0, 3.5)), track((12.0, 3.5), (12.0, 5.0))],
        vias: vec![Via { net: v5, x_mm: 12.0, y_mm: 5.0, drill_mm: 0.3, diameter_mm: 0.6 }],
        pours: vec![Pour { net: d.ground, layer: Layer::Bottom, polygons: vec![ground] }],
        ..Layout::default()
    };
    (d, l)
}

/// Head of a Gerber file, up to the apertures.
fn head(function: &str, polarity: &str) -> String {
    let polarity = if polarity.is_empty() { String::new() } else { format!("G04 #@! TF.FilePolarity,{polarity}*\n") };
    format!(
        "G04 small 1.2.3*\nG04 #@! TF.GenerationSoftware,Nihilo,nihilo-fab,{}*\nG04 #@! TF.Part,Single*\nG04 #@! TF.SameCoordinates*\n\
         G04 #@! TF.FileFunction,{function}*\n{polarity}%FSLAX46Y46*%\n%MOMM*%\n",
        env!("CARGO_PKG_VERSION")
    )
}

/// Between the apertures and the first object.
const START: &str = "G04 #@! TD*\n%LPD*%\nG01*\n";

fn file(d: &Design, l: &Layout, name: &str) -> String {
    let files: BTreeMap<String, Vec<u8>> = nihilo_fab::factory_files(d, l).into_iter().collect();
    String::from_utf8(files[name].clone()).unwrap()
}

fn check(name: &str, want: &str) {
    let (d, l) = small();
    let have = file(&d, &l, name);
    assert!(have == want, "{name} is\n{have}\nand not\n{want}");
}

#[test]
fn copper() {
    let pads = "G04 #@! TO.P,R1,1,A*\nD12*\nX5000000Y3500000D03*\n\
                G04 #@! TO.P,R1,2,B*\nG04 #@! TO.N,GND*\nD13*\nX5000000Y6500000D03*\n";
    let top = "G04 #@! TA.AperFunction,Conductor*\n%ADD10C,0.3*%\nG04 #@! TA.AperFunction,ViaPad*\n%ADD11C,0.6*%\n\
               G04 #@! TA.AperFunction,SMDPad,CuDef*\n%ADD12R,1.2X1*%\nG04 #@! TA.AperFunction,ComponentPad*\n%ADD13O,2X1.2*%\n";
    let tracks =
        "G04 #@! TO.N,V5*\nD10*\nX5000000Y3500000D02*\nX12000000Y3500000D01*\nX12000000Y5000000D01*\nD11*\nX12000000Y5000000D03*\n";
    check("gerber/small.GTL", &(head("Copper,L1,Top", "Positive") + top + START + tracks + pads + "M02*\n"));

    // The area first, then its hole, then what lies on it.
    let bottom = "G04 #@! TA.AperFunction,ViaPad*\n%ADD10C,0.6*%\nG04 #@! TA.AperFunction,ComponentPad*\n%ADD11O,2X1.2*%\n";
    let area = "G04 #@! TO.N,GND*\nG04 #@! TA.AperFunction,Conductor*\nG36*\nX3000000Y9000000D02*\nX3000000Y1000000D01*\n\
                X19000000Y1000000D01*\nX19000000Y9000000D01*\nX3000000Y9000000D01*\nG37*\nG04 #@! TD.AperFunction*\nG04 #@! TD.N*\n\
                %LPC*%\nG36*\nX11000000Y4000000D02*\nX11000000Y6000000D01*\nX13000000Y6000000D01*\nX13000000Y4000000D01*\n\
                X11000000Y4000000D01*\nG37*\n%LPD*%\n";
    let on_top = "G04 #@! TO.N,V5*\nD10*\nX12000000Y5000000D03*\n\
                  G04 #@! TO.P,R1,2,B*\nG04 #@! TO.N,GND*\nD11*\nX5000000Y6500000D03*\n";
    check("gerber/small.GBL", &(head("Copper,L2,Bot", "Positive") + bottom + START + area + on_top + "M02*\n"));
}

/// An area may lie in the hole of another. The larger ones have to come first: their
/// holes erase what is there already. And a hole is a hole whichever way its ring runs;
/// here all rings run counter-clockwise, against the promise of the IR.
#[test]
fn areas_inside_each_other() {
    let (d, mut l) = small();
    let frame = |[x0, y0, x1, y1]: [f64; 4]| vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let area = |net, outer, holes: &[[f64; 4]]| {
        let polygon = Polygon { outer: frame(outer), holes: holes.iter().map(|h| frame(*h)).collect() };
        Pour { net, layer: Layer::Bottom, polygons: vec![polygon] }
    };
    l.pours = vec![
        area(d.ground, [8.0, 4.5, 12.0, 5.5], &[]),
        area(d.net_by_name("V5").unwrap(), [4.0, 3.0, 16.0, 7.0], &[[6.0, 4.0, 14.0, 6.0]]),
        area(d.ground, [1.0, 1.0, 19.0, 9.0], &[[3.0, 2.0, 17.0, 8.0]]),
    ];
    // Polarity and extent of every region, in the order of the file.
    let mut seen: Vec<(bool, [f64; 4])> = Vec::new();
    let (mut dark, mut inside) = (true, false);
    for line in file(&d, &l, "gerber/small.GBL").lines() {
        match line {
            "%LPD*%" => dark = true,
            "%LPC*%" => dark = false,
            "G37*" => inside = false,
            "G36*" => {
                inside = true;
                seen.push((dark, [f64::MAX, f64::MAX, f64::MIN, f64::MIN]));
            }
            corner if inside => {
                let (x, y) = corner[1..corner.len() - 4].split_once('Y').unwrap();
                let (x, y) = (x.parse::<f64>().unwrap() / 1e6, y.parse::<f64>().unwrap() / 1e6);
                let [x0, y0, x1, y1] = seen.last().unwrap().1;
                seen.last_mut().unwrap().1 = [x0.min(x), y0.min(y), x1.max(x), y1.max(y)];
            }
            _ => {}
        }
    }
    let want = [
        (true, [1.0, 1.0, 19.0, 9.0]),
        (false, [3.0, 2.0, 17.0, 8.0]),
        (true, [4.0, 3.0, 16.0, 7.0]),
        (false, [6.0, 4.0, 14.0, 6.0]),
        (true, [8.0, 4.5, 12.0, 5.5]),
    ];
    assert_eq!(seen, want);
}

/// Pads 0.05 mm larger all around, the peg 0.1 mm, no opening over the via. What has
/// grown is round at its corners: the pad of 1 x 1.2 mm becomes two crossing bars and a
/// disc in each corner, all of them turned with the part.
#[test]
fn mask_and_paste() {
    let material = "G04 #@! TA.AperFunction,Material*\n";
    let top = "%AMPad10*\n21,1,1.1,1.2,0,0,90*\n21,1,1,1.3,0,0,90*\n1,1,0.1,-0.6,0.5*\n1,1,0.1,-0.6,-0.5*\n1,1,0.1,0.6,-0.5*\n\
               1,1,0.1,0.6,0.5*%\n%ADD10Pad10*%\n%ADD11O,2.1X1.3*%\n%ADD12C,1.25*%\n";
    let flashes = "D10*\nX5000000Y3500000D03*\nD11*\nX5000000Y6500000D03*\nD12*\nX2000000Y5000000D03*\n";
    check("gerber/small.GTS", &(head("Soldermask,Top", "Negative") + material + top + START + flashes + "M02*\n"));
    let bottom = "%ADD10O,2.1X1.3*%\n%ADD11C,1.25*%\n";
    let flashes = "D10*\nX5000000Y6500000D03*\nD11*\nX2000000Y5000000D03*\n";
    check("gerber/small.GBS", &(head("Soldermask,Bot", "Negative") + material + bottom + START + flashes + "M02*\n"));
    let paste = "%ADD10R,1.2X1*%\n";
    check("gerber/small.GTP", &(head("Paste,Top", "Positive") + material + paste + START + "D10*\nX5000000Y3500000D03*\nM02*\n"));
    check("gerber/small.GBP", &(head("Paste,Bot", "Positive") + material + "%ADD10C,0.1*%\n" + START + "M02*\n"));
}

#[test]
fn ink_and_outline() {
    let tools = "G04 #@! TA.AperFunction,Material*\n%ADD10C,0.15*%\n%ADD11C,0.4*%\n";
    let ink = "G04 #@! TO.C,R1*\nD10*\nX3500000Y2500000D02*\nX3500000Y7500000D01*\nD11*\nX6500000Y3500000D03*\n";
    check("gerber/small.GTO", &(head("Legend,Top", "Positive") + tools + START + ink + "M02*\n"));
    let around = "D10*\nG75*\nX1000000Y0D02*\nX19000000Y0D01*\nG03*\nX20000000Y1000000I0J1000000D01*\nG01*\n\
                  X20000000Y9000000D01*\nG03*\nX19000000Y10000000I-1000000J0D01*\nG01*\nX1000000Y10000000D01*\nG03*\n\
                  X0Y9000000I0J-1000000D01*\nG01*\nX0Y1000000D01*\nG03*\nX1000000Y0I1000000J0D01*\nG01*\n";
    check("gerber/small.GKO", &(head("Profile,NP", "") + "G04 #@! TA.AperFunction,Profile*\n%ADD10C,0.15*%\n" + START + around + "M02*\n"));
}

/// The slot is 1.45 mm long and 0.65 mm wide, so its ends are 0.8 mm apart.
#[test]
fn drills() {
    let head = |kind: &str| {
        let version = env!("CARGO_PKG_VERSION");
        format!(
            "M48\n; small 1.2.3\n; #@! TF.GenerationSoftware,Nihilo,nihilo-fab,{version}\n; #@! TF.SameCoordinates\n; #@! TF.FileFunction,{kind}\nMETRIC\n"
        )
    };
    let plated = "; #@! TA.AperFunction,ComponentDrill\nT01C0.650\n; #@! TA.AperFunction,ViaDrill\nT02C0.300\n%\nG05\n\
                  T01\nX5.4000Y6.5000G85X4.6000Y6.5000\nT02\nX12.0000Y5.0000\nM30\n";
    check("gerber/small-PTH.drl", &(head("Plated,1,2,PTH") + plated));
    let bare = "; #@! TA.AperFunction,MechanicalDrill\nT01C1.050\n%\nG05\nT01\nX2.0000Y5.0000\nM30\n";
    check("gerber/small-NPTH.drl", &(head("NonPlated,1,2,NPTH") + bare));
}

#[test]
fn lists() {
    check("small-bom.csv", "Comment,Designator,Footprint,JLCPCB Part #\r\n1k,R1,R0603,C21190\r\n");
    check("small-cpl.csv", "Designator,Mid X,Mid Y,Layer,Rotation\r\nR1,5.0000,5.0000,T,90\r\n");
}
