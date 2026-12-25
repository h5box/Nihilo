//! The board file: outline, parts, tracks, vias, areas, letters.

use super::slit::one_outline;
use crate::drc::{factory, keepout};
use nihilo_geom::surface::{Ink, Mark, printed};
use nihilo_geom::{Point, Rect, Shape, classes, contains, place, subtract, union};
use nihilo_ir::*;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The outline is drawn as wide as in the factory's files. Only its middle counts.
const OUTLINE_MM: f64 = 0.15;
/// Solder mask on each side, as KiCad assumes it.
const MASK_MM: f64 = 0.01;
/// How much larger than an unplated hole the opening around it is, on each side.
const HOLE_MARGIN_MM: f64 = 0.1;
/// Polygons that stand for arcs reach less than this beyond them. KiCad overlooks
/// 0.0005 mm.
const ROUND_MM: f64 = 0.0004;
/// Courtyards may touch. KiCad takes that for an overlap as soon as rounding adds a
/// few nanometres, so every courtyard is drawn smaller by this on each side.
const SEAM_MM: f64 = 0.0005;
/// Sheets of paper, wide side across, and the room a drawing frame needs on them.
const PAPERS: &[(&str, f64, f64)] =
    &[("A4", 297.0, 210.0), ("A3", 420.0, 297.0), ("A2", 594.0, 420.0), ("A1", 841.0, 594.0), ("A0", 1189.0, 841.0)];
const FRAME_MM: f64 = 80.0;

/// All layers that are not copper.
const LAYERS: &str = r#"    (32 "B.Adhes" user "B.Adhesive")
    (33 "F.Adhes" user "F.Adhesive")
    (34 "B.Paste" user)
    (35 "F.Paste" user)
    (36 "B.SilkS" user "B.Silkscreen")
    (37 "F.SilkS" user "F.Silkscreen")
    (38 "B.Mask" user)
    (39 "F.Mask" user)
    (40 "Dwgs.User" user "User.Drawings")
    (41 "Cmts.User" user "User.Comments")
    (44 "Edge.Cuts" user)
    (45 "Margin" user)
    (46 "B.CrtYd" user "B.Courtyard")
    (47 "F.CrtYd" user "F.Courtyard")
    (48 "B.Fab" user)
    (49 "F.Fab" user)
  )
"#;

/// In a line. KiCad opens no file with a line of more than a million characters.
const POINTS: usize = 5;

/// `l` holds only what makes sense, see [`sound`](crate::drc::sound::sound).
pub fn board(d: &Design, l: &Layout) -> String {
    let mut b = Board { d, l, sheet: Sheet::of(&d.board), out: String::new() };
    b.head();
    let ink = Face::ALL.map(|layer| printed(d, l, layer));
    for p in &l.placements {
        b.part(p, &ink[p.face.index()]);
    }
    for (i, h) in d.board.holes.iter().enumerate() {
        b.screw(i, h);
    }
    for (i, s) in l.spots.iter().enumerate() {
        b.spot(i, s);
    }
    b.outline();
    for (i, c) in d.board.cutouts.iter().enumerate() {
        b.cutout(i, c);
    }
    for layer in Face::ALL {
        b.letters(layer, &ink[layer.index()]);
    }
    b.copper();
    b.areas();
    b.out.push_str(")\n");
    b.out
}

/// Where the board lies on the paper. KiCad counts y downwards.
struct Sheet {
    paper: String,
    left: f64,
    bottom: f64,
}

impl Sheet {
    fn of(b: &BoardSpec) -> Sheet {
        let (w, h) = (b.width_mm + FRAME_MM, b.height_mm + FRAME_MM);
        let (paper, width, height) = match PAPERS.iter().find(|p| p.1 >= w && p.2 >= h) {
            Some((name, width, height)) => (quoted(name), *width, *height),
            None => (format!("\"User\" {} {}", mm(w.ceil()), mm(h.ceil())), w.ceil(), h.ceil()),
        };
        let (left, top) = (((width - b.width_mm) / 2.0).floor(), ((height - b.height_mm) / 2.0).floor());
        Sheet { paper, left, bottom: top + b.height_mm }
    }

    fn xy(&self, p: Point) -> String {
        format!("{} {}", mm(self.left + p.0), mm(self.bottom - p.1))
    }
}

struct Board<'a> {
    d: &'a Design,
    l: &'a Layout,
    sheet: Sheet,
    out: String,
}

impl Board<'_> {
    fn head(&mut self) {
        let (d, b, r) = (self.d, &self.d.board, &self.d.board.rules);
        let color = quoted(&capital(&b.color));
        let finish = match b.finish {
            Finish::Hasl => "HAL lead-free",
            Finish::LeadedHasl => "HAL SnPb",
            Finish::Enig => "ENIG",
        };
        let _ = write!(
            self.out,
            r#"(kicad_pcb (version 20221018) (generator nihilo)
  (general
    (thickness {})
  )
  (paper {})
  (title_block
    (title {})
    (rev {})
    (comment 1 {})
  )
  (layers
{}{LAYERS}  (setup
    (stackup
      (layer "F.SilkS" (type "Top Silk Screen"))
      (layer "F.Paste" (type "Top Solder Paste"))
      (layer "F.Mask" (type "Top Solder Mask") (color {color}) (thickness {MASK_MM}))
{}      (layer "B.Mask" (type "Bottom Solder Mask") (color {color}) (thickness {MASK_MM}))
      (layer "B.Paste" (type "Bottom Solder Paste"))
      (layer "B.SilkS" (type "Bottom Silk Screen"))
      (copper_finish "{finish}")
      (dielectric_constraints no)
    )
    (pad_to_mask_clearance {})
    (solder_mask_min_width {})
    (aux_axis_origin {})
    (grid_origin {})
    (pcbplotparams
      (layerselection 0x00010fc_ffffffff)
      (usegerberattributes true)
      (usegerberadvancedattributes true)
      (creategerberjobfile false)
      (svgprecision 6)
      (plotframeref false)
      (viasonmask false)
      (mode 1)
      (useauxorigin true)
      (outputformat 1)
      (drillshape 0)
      (scaleselection 1)
      (outputdirectory "gerber/")
    )
  )
  (net 0 "")
"#,
            mm(b.thickness_mm),
            self.sheet.paper,
            quoted(&d.name),
            quoted(&d.version),
            quoted(&d.brief),
            self.copper_layers(),
            self.pressed(),
            mm(r.mask_margin_mm),
            mm(factory::web_mm(b)),
            self.sheet.xy((0.0, 0.0)),
            self.sheet.xy((0.0, 0.0)),
        );
        for (i, n) in d.nets.iter().enumerate() {
            let _ = writeln!(self.out, "  (net {} {})", i + 1, quoted(&n.name));
        }
    }

    /// KiCad 7 numbers the copper from 0, and that of the solder side is always 31.
    fn copper_layers(&self) -> String {
        let b = &self.d.board;
        let number = |c: Copper| if b.face(c) == Some(Face::Bottom) { 31 } else { c.index() };
        b.coppers().map(|c| format!("    ({} \"{}\" signal)\n", number(c), self.copper_name(c))).collect()
    }

    /// Copper and what lies between, from the component side downwards.
    fn pressed(&self) -> String {
        let b = &self.d.board;
        let mut out = String::new();
        let mut between = b.dielectrics().into_iter().enumerate();
        for c in b.coppers() {
            let _ =
                writeln!(out, "      (layer \"{}\" (type \"copper\") (thickness {}))", self.copper_name(c), mm(b.copper_um_of(c) / 1e3));
            let Some((i, x)) = between.next() else { continue };
            let (kind, material) = if x.material == "core" { ("core", "FR4") } else { ("prepreg", x.material) };
            // The solder mask of a board with two layers is part of its thickness.
            let thick = if b.pressed().is_some() { x.mm } else { (x.mm - 2.0 * MASK_MM).max(0.0) };
            let _ = writeln!(
                out,
                "      (layer \"dielectric {}\" (type \"{kind}\") (thickness {}) (material \"{material}\") (epsilon_r {}) (loss_tangent 0.02))",
                i + 1,
                mm(thick),
                x.er
            );
        }
        out
    }

    /// Every layer of copper, for things that go through the board.
    fn through(&self) -> &'static str {
        if self.d.board.layers > 2 { "*.Cu" } else { "F&B.Cu" }
    }

    /// `(net 3 "GND")`, or nothing.
    fn net(&self, net: Option<NetId>) -> String {
        net.map_or(String::new(), |n| format!(" (net {} {})", n + 1, quoted(&self.d.nets[n].name)))
    }

    fn part(&mut self, p: &Placement, ink: &[Ink]) {
        let d = self.d;
        let (part, def, fp) = (&d.parts[p.part], d.def(p.part), d.footprint(p.part));
        let through = fp.pads.iter().any(|x| x.kind == PadKind::Tht);
        let mut attr = String::from(if through { "through_hole" } else { "smd" });
        if def.class == PartClass::TestPoint {
            attr.push_str(" exclude_from_pos_files exclude_from_bom");
        } else if part.source.by_hand {
            attr.push_str(" exclude_from_pos_files");
        }
        let value = part.value.map_or(def.name.clone(), |v| v.to_string());
        let name = format!("part/{}", part.path);
        self.begin(&fp.name, p, &name, &def.brief);
        let known = [("Path", part.path.as_str()), ("MPN", &part.source.mpn), ("LCSC", part.source.lcsc.as_deref().unwrap_or(""))];
        for (key, text) in known.into_iter().filter(|(_, text)| !text.is_empty()) {
            let _ = writeln!(self.out, "    (property {} {})", quoted(key), quoted(text));
        }
        let _ = writeln!(self.out, "    (attr {attr})");
        self.names(p, &name, &part.refdes, &value);
        for (i, x) in ink.iter().enumerate().filter(|(_, x)| matches!(x.mark, Mark::Line(q, _) | Mark::Pin1(q) if q == p.part)) {
            self.ink(p, x, &format!("{name}/ink/{i}"));
        }
        for (layer, room) in Face::ALL.into_iter().zip(rooms(d, p)) {
            for (i, x) in room.iter().enumerate() {
                self.courtyard(p, layer, x, &format!("{name}/yard/{layer:?}/{i}"));
            }
        }
        for (i, x) in fp.pads.iter().enumerate() {
            self.pad(p, x, d.pad_pin(p.part, x), &format!("{name}/pad/{i}"));
        }
        for (i, w) in fp.windows.iter().enumerate() {
            let (a, own) = (&w.area, side(p.face));
            let _ = writeln!(
                self.out,
                "    (pad \"\" smd rect (at {} {}) (size {} {}) (layers \"{own}.Paste\") (tstamp {}))",
                pair(local_of(p.face, ((a.x0 + a.x1) / 2.0, (a.y0 + a.y1) / 2.0))),
                mm(angle(p)),
                mm(a.width()),
                mm(a.height()),
                id(&format!("{name}/paste/{i}"))
            );
        }
        self.keepouts(p, &name);
        self.out.push_str("  )\n");
    }

    fn begin(&mut self, footprint: &str, p: &Placement, name: &str, about: &str) {
        let _ = writeln!(self.out, "  (footprint {} (layer \"{}.Cu\")", quoted(&library_name(footprint)), side(p.face));
        let _ = writeln!(self.out, "    (tstamp {})", id(name));
        let _ = writeln!(self.out, "    (at {} {})", self.sheet.xy((p.x_mm, p.y_mm)), mm(angle(p)));
        let _ = writeln!(self.out, "    (descr {})", quoted(about));
    }

    /// Designator and value for the drawing of the assembly. What is printed on the
    /// board are strokes.
    fn names(&mut self, p: &Placement, name: &str, refdes: &str, value: &str) {
        let mirror = if p.face == Face::Bottom { " (justify mirror)" } else { "" };
        for (kind, text, hide) in [("reference", refdes, ""), ("value", value, " hide")] {
            let _ = writeln!(
                self.out,
                "    (fp_text {kind} {} (at 0 0 {}) (layer \"{}.Fab\"){hide}\n      (effects (font (size 0.8 0.8) (thickness 0.12)){mirror})\n      (tstamp {})\n    )",
                quoted(text),
                mm(angle(p)),
                side(p.face),
                id(&format!("{name}/{kind}")),
            );
        }
    }

    fn ink(&mut self, p: &Placement, x: &Ink, name: &str) {
        let (from, to, layer) = (local(p, x.from), local(p, x.to), side(p.face));
        let _ = if x.from == x.to {
            let rim = (from.0 + x.width_mm / 2.0, from.1);
            writeln!(
                self.out,
                "    (fp_circle (center {}) (end {}) (stroke (width 0) (type solid)) (fill solid) (layer \"{layer}.SilkS\") (tstamp {}))",
                pair(from),
                pair(rim),
                id(name)
            )
        } else {
            writeln!(
                self.out,
                "    (fp_line (start {}) (end {}) (stroke (width {}) (type solid)) (layer \"{layer}.SilkS\") (tstamp {}))",
                pair(from),
                pair(to),
                mm(x.width_mm),
                id(name)
            )
        };
    }

    fn courtyard(&mut self, p: &Placement, layer: Face, room: &Polygon, name: &str) {
        let points: Vec<String> = one_outline(room).into_iter().map(|q| format!("(xy {})", pair(local(p, q)))).collect();
        let _ = writeln!(
            self.out,
            "    (fp_poly (pts {}) (stroke (width 0.05) (type solid)) (fill none) (layer \"{}.CrtYd\") (tstamp {}))",
            points.join(" "),
            side(layer),
            id(name)
        );
    }

    fn pad(&mut self, p: &Placement, x: &Pad, pin: Option<PinRef>, name: &str) {
        let own = side(p.face);
        let (kind, mut layers) = match x.kind {
            PadKind::Smd => ("smd", format!("\"{own}.Cu\" \"{own}.Mask\"")),
            PadKind::Tht => ("thru_hole", "\"*.Cu\" \"*.Mask\"".to_string()),
            PadKind::Via => ("thru_hole", "\"*.Cu\"".to_string()),
            PadKind::Npth => ("np_thru_hole", format!("\"{}\" \"*.Mask\"", self.through())),
        };
        if x.paste && x.kind != PadKind::Npth {
            let _ = write!(layers, " \"{own}.Paste\"");
        }
        let hole = x.drill.unwrap_or((x.w, x.h));
        let (w, h) = if x.kind == PadKind::Npth { hole } else { (x.w, x.h) };
        let round = if w == h { "circle" } else { "oval" };
        let shape = match (x.kind, x.shape) {
            (PadKind::Npth, _) | (_, PadShape::Oval | PadShape::Circle) => round,
            (_, PadShape::Rect) => "rect",
            (_, PadShape::RoundRect) => "roundrect",
        };
        let at = x.drill.map_or(String::new(), |(w, h)| match w == h {
            true => format!(" (drill {})", mm(w)),
            false => format!(" (drill oval {} {})", mm(w), mm(h)),
        });
        let probe = match x.kind {
            _ if self.d.def(p.part).class == PartClass::TestPoint => " (property pad_prop_testpoint)",
            PadKind::Via => " (property pad_prop_heatsink)",
            _ => "",
        };
        let _ = write!(
            self.out,
            "    (pad {} {kind} {shape} (at {} {}) (size {} {}){at}{probe} (layers {layers})",
            quoted(&x.num),
            pair(local_of(p.face, (x.x, x.y))),
            mm(angle(p)),
            mm(w),
            mm(h)
        );
        if shape == "roundrect" {
            self.out.push_str(" (roundrect_rratio 0.25)");
        }
        let net = pin.and_then(|r| self.d.parts[r.part].pins[r.pin]);
        self.out.push_str(&self.net(net));
        if let Some(r) = pin {
            let def = &self.d.def(r.part).pins[r.pin];
            let _ = write!(self.out, " (pinfunction {}) (pintype \"{}\")", quoted(&def.name), pin_type(def.kind));
        }
        if x.kind == PadKind::Npth {
            let _ = write!(self.out, " (solder_mask_margin {HOLE_MARGIN_MM})");
        }
        if let (PadKind::Tht, Some(net)) = (x.kind, net) {
            if classes::is_solid(&self.d.board, &self.d.nets[net].class) {
                self.out.push_str(" (zone_connect 2)");
            } else {
                let _ = write!(self.out, " (thermal_bridge_angle {})", self.spokes(p, x, net));
            }
        }
        if x.kind == PadKind::Via {
            self.out.push_str(" (zone_connect 2)");
        }
        let _ = writeln!(self.out, " (tstamp {}))", id(name));
    }

    /// The angle, seen from the pad, at which spokes lead from it to the areas of its net.
    fn spokes(&self, p: &Placement, x: &Pad, net: NetId) -> u32 {
        let gap = self.d.board.rules.clearance_mm;
        let (s, c) = sin_cos_deg(p.rot_deg);
        let shape = place::pad(p, x);
        let centre = p.apply((x.x, x.y));
        let meets = |turn: f64| -> usize {
            let (ds, dc) = sin_cos_deg(turn);
            let to = (c * dc - s * ds, s * dc + c * ds);
            let reach =
                (0..400).map(|i| f64::from(i) * 0.02).find(|r| shape.distance_to((centre.0 + r * to.0, centre.1 + r * to.1)) > gap / 2.0);
            let Some(r) = reach else { return 0 };
            let q = (centre.0 + r * to.0, centre.1 + r * to.1);
            self.l.pours.iter().filter(|a| a.net == net && contains(&a.polygons, q)).count()
        };
        let straight: usize = [0.0, 90.0, 180.0, 270.0].into_iter().map(meets).sum();
        let across: usize = [45.0, 135.0, 225.0, 315.0].into_iter().map(meets).sum();
        if across > straight { 45 } else { 90 }
    }

    /// Rule areas that move with the part. A track may leave a pad of the part itself.
    fn keepouts(&mut self, p: &Placement, name: &str) {
        for (i, k) in self.d.footprint(p.part).keepouts.iter().enumerate() {
            let all = [Polygon::from(place::rect(p, &k.area).polygon(ROUND_MM))];
            let b = &self.d.board;
            let on: Vec<Copper> = b.coppers().filter(|c| k.means(p.face, b.face(*c))).collect();
            if k.vias || k.pour {
                self.rule_area(&all, &on, [false, k.vias, false, k.pour], &format!("{name}/keepout/{i}"));
            }
            if k.tracks {
                let ways: Vec<Polygon> = keepout::ways_out(self.d, p, k).iter().map(|(_, w)| w.polygon(ROUND_MM).into()).collect();
                self.rule_area(&subtract(&all, &ways), &on, [true, false, false, false], &format!("{name}/keepout/{i}/tracks"));
            }
        }
    }

    /// `not`: whether tracks, vias, pads and areas are kept out.
    fn rule_area(&mut self, area: &[Polygon], layers: &[Copper], not: [bool; 4], name: &str) {
        let [tracks, vias, pads, pour] = not.map(|n| if n { "not_allowed" } else { "allowed" });
        for (i, x) in area.iter().enumerate() {
            let on = match layers {
                [one] => format!("(layer \"{}\")", self.copper_name(*one)),
                some if some.len() == self.d.board.coppers().len() => format!("(layers \"{}\")", self.through()),
                some => format!("(layers {})", some.iter().map(|c| format!("\"{}\"", self.copper_name(*c))).collect::<Vec<_>>().join(" ")),
            };
            let _ = writeln!(
                self.out,
                "    (zone (net 0) (net_name \"\") {on} (tstamp {}) (hatch edge 0.5)\n      (connect_pads (clearance 0))\n      (min_thickness 0.25) (filled_areas_thickness no)\n      (keepout (tracks {tracks}) (vias {vias}) (pads {pads}) (copperpour {pour}) (footprints allowed))\n      (fill (thermal_gap 0.5) (thermal_bridge_width 0.5))\n      (polygon (pts {}))\n    )",
                id(&format!("{name}/{i}")),
                self.points(&one_outline(x)),
            );
        }
    }

    fn copper_name(&self, layer: Copper) -> String {
        match self.d.board.face(layer) {
            Some(face) => format!("{}.Cu", side(face)),
            None => format!("In{}.Cu", layer.0),
        }
    }

    fn points(&self, ring: &[Point]) -> String {
        let some = |some: &[Point]| some.iter().map(|p| format!("(xy {})", self.sheet.xy(*p))).collect::<Vec<_>>().join(" ");
        ring.chunks(POINTS).map(some).collect::<Vec<_>>().join("\n      ")
    }

    /// Bare copper for a contact of the jig. No sheet of the circuit has it.
    fn spot(&mut self, i: usize, s: &Spot) {
        let at = Placement { part: 0, x_mm: s.x_mm, y_mm: s.y_mm, rot_deg: 0.0, face: s.face };
        let name = format!("spot/{i}");
        self.begin(&format!("Spot-{}", mm(s.diameter_mm)), &at, &name, "bare copper for the contact of a jig");
        self.out.push_str("    (attr board_only exclude_from_pos_files exclude_from_bom)\n");
        self.names(&at, &name, &format!("P{}", i + 1), &self.d.nets[s.net].name);
        let _ = writeln!(
            self.out,
            "    (pad \"1\" smd circle (at 0 0) (size {size} {size}) (property pad_prop_testpoint) (layers \"{side}.Cu\" \"{side}.Mask\"){} (tstamp {}))",
            self.net(Some(s.net)),
            id(&format!("{name}/pad")),
            size = mm(s.diameter_mm),
            side = side(s.face),
        );
        self.out.push_str("  )\n");
    }

    /// A hole for a screw, and the room for its head on both sides.
    fn screw(&mut self, i: usize, h: &BoardHole) {
        let at = Placement { part: 0, x_mm: h.x_mm, y_mm: h.y_mm, rot_deg: 0.0, face: Face::Top };
        let name = format!("screw/{i}");
        self.begin(&format!("Screw-M{}", mm(h.thread_mm)), &at, &name, &format!("hole for a screw M{}", mm(h.thread_mm)));
        self.out.push_str("    (attr exclude_from_pos_files exclude_from_bom)\n");
        self.names(&at, &name, &format!("H{}", i + 1), &format!("M{}", mm(h.thread_mm)));
        let room = Shape::disc((h.x_mm, h.y_mm), h.keepout_mm);
        let yard = Polygon::from(room.grown(-SEAM_MM).polygon(ROUND_MM));
        for layer in Face::ALL {
            self.courtyard(&at, layer, &yard, &format!("{name}/yard/{layer:?}"));
        }
        let hole = mm(h.drill_mm);
        let _ = writeln!(
            self.out,
            "    (pad \"\" np_thru_hole circle (at 0 0) (size {hole} {hole}) (drill {hole}) (layers \"{}\" \"*.Mask\") (solder_mask_margin {HOLE_MARGIN_MM}) (tstamp {}))",
            self.through(),
            id(&format!("{name}/pad"))
        );
        self.rule_area(
            &[room.polygon(ROUND_MM).into()],
            &self.d.board.coppers().collect::<Vec<_>>(),
            [true, true, false, true],
            &format!("{name}/keepout"),
        );
        self.out.push_str("  )\n");
    }

    fn outline(&mut self) {
        let b = &self.d.board;
        if !b.outline.is_empty() {
            for (i, e) in nihilo_geom::edge::ring(b).into_iter().enumerate() {
                self.edge(&format!("outline/{i}"), e.from, e.middle(), e.to);
            }
            return;
        }
        let (w, h) = (b.width_mm, b.height_mm);
        let r = b.corner_mm.min(w / 2.0).min(h / 2.0).max(0.0);
        let bow = r * (1.0 - std::f64::consts::FRAC_1_SQRT_2);
        let sides = [((r, 0.0), (w - r, 0.0)), ((w, r), (w, h - r)), ((w - r, h), (r, h)), ((0.0, h - r), (0.0, r))];
        let corners = [
            ((w - r, 0.0), (w - bow, bow), (w, r)),
            ((w, h - r), (w - bow, h - bow), (w - r, h)),
            ((r, h), (bow, h - bow), (0.0, h - r)),
            ((0.0, r), (bow, bow), (r, 0.0)),
        ];
        let tail =
            |i: usize| format!("(stroke (width {OUTLINE_MM}) (type solid)) (layer \"Edge.Cuts\") (tstamp {})", id(&format!("outline/{i}")));
        for (i, (from, to)) in sides.into_iter().enumerate().filter(|(_, (a, b))| a != b) {
            let _ = writeln!(self.out, "  (gr_line (start {}) (end {}) {})", self.sheet.xy(from), self.sheet.xy(to), tail(i));
        }
        for (i, (from, middle, to)) in corners.into_iter().enumerate().filter(|_| r > 0.0) {
            let points = [from, middle, to].map(|p| self.sheet.xy(p));
            let _ = writeln!(self.out, "  (gr_arc (start {}) (mid {}) (end {}) {})", points[0], points[1], points[2], tail(4 + i));
        }
    }

    fn cutout(&mut self, i: usize, c: &Cutout) {
        for (k, bow) in place::cutout(c).ring().into_iter().enumerate() {
            self.edge(&format!("cutout/{i}/{k}"), bow.from, bow.middle(), bow.to);
        }
    }

    /// A line of the edge, or an arc through its middle.
    fn edge(&mut self, name: &str, from: Point, middle: Option<Point>, to: Point) {
        let tail = format!("(stroke (width {OUTLINE_MM}) (type solid)) (layer \"Edge.Cuts\") (tstamp {})", id(name));
        let (from, to) = (self.sheet.xy(from), self.sheet.xy(to));
        let _ = match middle {
            None => writeln!(self.out, "  (gr_line (start {from}) (end {to}) {tail})"),
            Some(m) => writeln!(self.out, "  (gr_arc (start {from}) (mid {}) (end {to}) {tail})", self.sheet.xy(m)),
        };
    }

    /// Every text as a group of strokes, so that it can be moved as one.
    fn letters(&mut self, layer: Face, ink: &[Ink]) {
        let mut groups: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for (k, x) in ink.iter().enumerate() {
            let Mark::Text(i) = x.mark else { continue };
            let stroke = id(&format!("text/{layer:?}/{i}/{k}"));
            let (from, to) = (self.sheet.xy(x.from), self.sheet.xy(x.to));
            let _ = writeln!(
                self.out,
                "  (gr_line (start {from}) (end {to}) (stroke (width {}) (type solid)) (layer \"{}.SilkS\") (tstamp {stroke}))",
                mm(x.width_mm),
                side(layer)
            );
            groups.entry(i).or_default().push(stroke);
        }
        for (i, strokes) in groups {
            let name = quoted(&self.l.texts[i].text);
            let _ = writeln!(
                self.out,
                "  (group {name} (id {})\n    (members\n      {}\n    )\n  )",
                id(&format!("text/{layer:?}/{i}")),
                strokes.join("\n      ")
            );
        }
    }

    fn copper(&mut self) {
        for (i, t) in self.l.tracks.iter().enumerate() {
            let _ = writeln!(
                self.out,
                "  (segment (start {}) (end {}) (width {}) (layer \"{}\") (net {}) (tstamp {}))",
                self.sheet.xy(t.from),
                self.sheet.xy(t.to),
                mm(t.width_mm),
                self.copper_name(t.layer),
                t.net + 1,
                id(&format!("track/{i}"))
            );
        }
        for (i, v) in self.l.vias.iter().enumerate() {
            let _ = writeln!(
                self.out,
                "  (via (at {}) (size {}) (drill {}) (layers \"F.Cu\" \"B.Cu\") (net {}) (tstamp {}))",
                self.sheet.xy((v.x_mm, v.y_mm)),
                mm(v.diameter_mm),
                mm(v.drill_mm),
                v.net + 1,
                id(&format!("via/{i}"))
            );
        }
    }

    /// Areas with their filling, and settings that lead to the same filling again. The
    /// largest of a layer reaches over the whole board, the others lie on top of it.
    fn areas(&mut self) {
        for layer in self.d.board.coppers() {
            let on = self.d.board.copper_name(layer);
            let mut by_net: BTreeMap<NetId, Vec<Polygon>> = BTreeMap::new();
            for p in self.l.pours.iter().filter(|p| p.layer == layer) {
                by_net.entry(p.net).or_default().extend(p.polygons.iter().cloned());
            }
            let mut areas: Vec<(NetId, Vec<Polygon>)> = by_net.into_iter().map(|(net, a)| (net, union(&a, &[]))).collect();
            areas.sort_by(|a, b| nihilo_geom::area(&b.1).total_cmp(&nihilo_geom::area(&a.1)));
            for (rank, (net, filled)) in areas.iter().enumerate() {
                let (w, h) = (self.d.board.width_mm, self.d.board.height_mm);
                let outlines = match rank {
                    0 => vec![vec![(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)]],
                    _ => filled.iter().map(|p| p.outer.clone()).collect(),
                };
                for (i, outline) in outlines.iter().enumerate() {
                    let inside: Vec<&Polygon> = if rank == 0 { filled.iter().collect() } else { vec![&filled[i]] };
                    self.zone(*net, layer, rank, outline, &inside, &format!("area/{on:?}/{net}/{i}"));
                }
            }
        }
    }

    fn zone(&mut self, net: NetId, layer: Copper, rank: usize, outline: &[Point], filled: &[&Polygon], name: &str) {
        let r = &self.d.board.rules;
        let title = quoted(&self.d.nets[net].name);
        let layer = self.copper_name(layer);
        let priority = if rank > 0 { format!("\n    (priority {rank})") } else { String::new() };
        let _ = writeln!(
            self.out,
            "  (zone (net {}) (net_name {title}) (layer \"{layer}\") (tstamp {}) (name {title}) (hatch edge 0.5){priority}\n    (connect_pads thru_hole_only (clearance {}))\n    (min_thickness {}) (filled_areas_thickness no)\n    (fill yes (thermal_gap {}) (thermal_bridge_width {}))\n    (polygon (pts {}))",
            net + 1,
            id(name),
            mm(r.clearance_mm),
            mm(r.track_mm),
            mm(r.clearance_mm),
            mm(r.power_track_mm),
            self.points(outline),
        );
        for p in filled {
            let _ = writeln!(self.out, "    (filled_polygon (layer \"{layer}\") (pts {}))", self.points(&one_outline(p)));
        }
        self.out.push_str("  )\n");
    }
}

/// What a part needs of the surface of each side: its courtyard, and room around its
/// holes on both.
fn rooms(d: &Design, p: &Placement) -> [Vec<Polygon>; 2] {
    let fp = d.footprint(p.part);
    let room = |x: &Pad| Polygon::from(place::pad(p, x).grown(place::excess_mm(&d.board) - SEAM_MM).polygon(ROUND_MM));
    let c = &fp.courtyard;
    let inner = RectMm { x0: c.x0 + SEAM_MM, y0: c.y0 + SEAM_MM, x1: c.x1 - SEAM_MM, y1: c.y1 - SEAM_MM };
    let yard = Polygon::from(place::rect(p, &inner).polygon(ROUND_MM));
    let own = union(&fp.pads.iter().map(room).collect::<Vec<_>>(), &[yard]);
    let other = union(&fp.pads.iter().filter(|x| matches!(x.kind, PadKind::Tht | PadKind::Npth)).map(room).collect::<Vec<_>>(), &[]);
    let (own, other) = (without_holes(own), without_holes(other));
    if p.face == Face::Top { [own, other] } else { [other, own] }
}

/// The same area in pieces that have no holes: KiCad takes an outline that touches itself for a
/// broken courtyard. They are apart by twice [`SEAM_MM`], where nothing has room.
fn without_holes(all: Vec<Polygon>) -> Vec<Polygon> {
    let Some(high) = all.iter().flat_map(|p| &p.outer).map(|q| q.1.abs()).reduce(f64::max) else { return all };
    let cut = |hole: &Vec<Point>| -> Option<Polygon> {
        let b = Rect::around(hole.iter().copied())?;
        let x = (b.min.0 + b.max.0) / 2.0;
        Some(Shape::stroke((x, -high - 1.0), (x, high + 1.0), 2.0 * SEAM_MM).polygon(ROUND_MM).into())
    };
    let cuts: Vec<Polygon> = all.iter().flat_map(|p| &p.holes).filter_map(cut).collect();
    if cuts.is_empty() { all } else { subtract(&all, &cuts) }
}

/// From the board into the frame in which KiCad stores a part.
fn local(p: &Placement, q: Point) -> Point {
    let (s, c) = sin_cos_deg(p.rot_deg);
    let (dx, dy) = (q.0 - p.x_mm, q.1 - p.y_mm);
    let (x, y) = (c * dx + s * dy, c * dy - s * dx);
    local_of(p.face, (if p.face == Face::Bottom { -x } else { x }, y))
}

/// From the frame of a footprint. KiCad turns a part over its x axis and counts y
/// downwards.
fn local_of(layer: Face, (x, y): Point) -> Point {
    (x, if layer == Face::Top { -y } else { y })
}

fn angle(p: &Placement) -> f64 {
    let turn = if p.face == Face::Bottom { p.rot_deg + 180.0 } else { p.rot_deg };
    turn.rem_euclid(360.0)
}

/// `Green`, as KiCad names colours.
fn capital(name: &str) -> String {
    let mut all = name.chars();
    all.next().map_or(String::new(), |first| first.to_uppercase().chain(all).collect())
}

fn side(l: Face) -> char {
    match l {
        Face::Top => 'F',
        Face::Bottom => 'B',
    }
}

fn pin_type(k: PinKind) -> &'static str {
    match k {
        PinKind::PowerIn | PinKind::Ground => "power_in",
        PinKind::PowerOut => "power_out",
        PinKind::Input => "input",
        PinKind::Output => "output",
        PinKind::Bidir => "bidirectional",
        PinKind::OpenDrain => "open_collector",
        PinKind::Analog | PinKind::Passive => "passive",
        PinKind::NoConnect => "no_connect",
    }
}

/// Millimetres as KiCad writes them: to the nanometre, no zeros at the end.
fn mm(v: f64) -> String {
    let text = format!("{v:.6}");
    let short = text.trim_end_matches('0').trim_end_matches('.');
    if short == "-0" { "0".into() } else { short.into() }
}

fn pair(p: Point) -> String {
    format!("{} {}", mm(p.0), mm(p.1))
}

fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `nihilo:SOT-23`. KiCad does not allow a colon or a slash in the second half.
fn library_name(footprint: &str) -> String {
    format!("nihilo:{}", footprint.replace([':', '/'], "_"))
}

/// A UUID that depends on nothing but the name, so that the file of a board changes
/// only where the board does.
fn id(name: &str) -> String {
    // FNV-1a, with a last mixing step because short names differ little.
    let hash = |seed: u64| {
        let mut h = name.bytes().fold(seed, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h ^ (h >> 31)
    };
    let (a, b) = (hash(0xcbf2_9ce4_8422_2325), hash(0x9e37_79b9_7f4a_7c15));
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        a >> 32,
        (a >> 16) & 0xffff,
        a & 0xfff,
        0x8000 | (b >> 48) & 0x3fff,
        b & 0xffff_ffff_ffff
    )
}
