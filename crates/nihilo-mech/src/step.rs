//! ISO 10303-21 (STEP), application protocol 214.

use crate::boundary::{Boundary, Curve, Surface};
use crate::solid::Solid;
use std::collections::BTreeMap;
use std::fmt::Write as _;

struct File {
    text: String,
    next: usize,
}

impl File {
    fn put(&mut self, entity: std::fmt::Arguments) -> usize {
        self.next += 1;
        let _ = writeln!(self.text, "#{}={entity};", self.next);
        self.next
    }
    fn point(&mut self, p: [f64; 3]) -> usize {
        let [x, y, z] = p.map(real);
        self.put(format_args!("CARTESIAN_POINT('',({x},{y},{z}))"))
    }
    fn direction(&mut self, d: [f64; 3]) -> usize {
        let [x, y, z] = d.map(real);
        self.put(format_args!("DIRECTION('',({x},{y},{z}))"))
    }
    fn placement(&mut self, at: [f64; 3], axis: [f64; 3], x: [f64; 3]) -> usize {
        let (p, a, x) = (self.point(at), self.direction(axis), self.direction(x));
        self.put(format_args!("AXIS2_PLACEMENT_3D('',#{p},#{a},#{x})"))
    }
}

/// STEP wants a decimal point in every real number.
fn real(v: f64) -> String {
    let v = if v == 0.0 { 0.0 } else { v };
    let s = format!("{v:.9}");
    let s = s.trim_end_matches('0');
    s.to_string()
}

fn list(ids: &[usize]) -> String {
    ids.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",")
}

const UP: [f64; 3] = [0.0, 0.0, 1.0];
const X: [f64; 3] = [1.0, 0.0, 0.0];

impl Solid {
    /// The solid as a STEP file, in millimetres.
    pub fn step(&self) -> String {
        let b = Boundary::of(self);
        let name = self.name.replace(['\'', '\\'], "_");
        let mut f = File {
            // No time stamp: equal solids give equal files.
            text: format!(
                "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
                 FILE_NAME('{name}.step','1970-01-01T00:00:00',(''),(''),'nihilo','nihilo','');\n\
                 FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n"
            ),
            next: 0,
        };
        let bodies = f.bodies(&b);

        let length = f.put(format_args!("(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))"));
        let angle = f.put(format_args!("(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))"));
        let solid_angle = f.put(format_args!("(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT())"));
        let precision = f.put(format_args!(
            "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-04),#{length},'distance_accuracy_value','')"
        ));
        let context = f.put(format_args!(
            "(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{precision})) \
             GLOBAL_UNIT_ASSIGNED_CONTEXT((#{length},#{angle},#{solid_angle})) REPRESENTATION_CONTEXT('',''))"
        ));
        let origin = f.placement([0.0; 3], UP, X);
        let items = list(&[&[origin], &bodies[..]].concat());
        let shape = f.put(format_args!("ADVANCED_BREP_SHAPE_REPRESENTATION('{name}',({items}),#{context})"));

        let application = f.put(format_args!("APPLICATION_CONTEXT('core data for automotive mechanical design processes')"));
        f.put(format_args!(
            "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{application})"
        ));
        let product_context = f.put(format_args!("PRODUCT_CONTEXT('',#{application},'mechanical')"));
        let product = f.put(format_args!("PRODUCT('{name}','{name}','',(#{product_context}))"));
        f.put(format_args!("PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{product}))"));
        let formation = f.put(format_args!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
        let stage = f.put(format_args!("PRODUCT_DEFINITION_CONTEXT('part definition',#{application},'design')"));
        let definition = f.put(format_args!("PRODUCT_DEFINITION('design','',#{formation},#{stage})"));
        let definition_shape = f.put(format_args!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
        f.put(format_args!("SHAPE_DEFINITION_REPRESENTATION(#{definition_shape},#{shape})"));

        if let Some([r, g, b]) = rgb(&self.color) {
            let colour = f.put(format_args!("COLOUR_RGB('',{},{},{})", real(r), real(g), real(b)));
            let fill = f.put(format_args!("FILL_AREA_STYLE_COLOUR('',#{colour})"));
            let fill = f.put(format_args!("FILL_AREA_STYLE('',(#{fill}))"));
            let fill = f.put(format_args!("SURFACE_STYLE_FILL_AREA(#{fill})"));
            let side = f.put(format_args!("SURFACE_SIDE_STYLE('',(#{fill}))"));
            let usage = f.put(format_args!("SURFACE_STYLE_USAGE(.BOTH.,#{side})"));
            let style = f.put(format_args!("PRESENTATION_STYLE_ASSIGNMENT((#{usage}))"));
            let styled: Vec<usize> =
                bodies.iter().map(|b| f.put(format_args!("STYLED_ITEM('',(#{style}),#{b})"))).collect();
            f.put(format_args!(
                "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',({}),#{context})",
                list(&styled)
            ));
        }
        f.text.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        f.text
    }
}

impl File {
    fn bodies(&mut self, b: &Boundary) -> Vec<usize> {
        let at = |corner: usize, level: usize| [b.corners[corner].0, b.corners[corner].1, b.levels[level]];
        let mut vertices: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        let mut curves: BTreeMap<Curve, usize> = BTreeMap::new();
        for u in b.faces.iter().flat_map(|f| &f.loops).flatten() {
            if curves.contains_key(&u.curve) {
                continue;
            }
            let ends = match u.curve {
                Curve::Line { level, a, b } | Curve::Arc { level, a, b, .. } => [(a, level), (b, level)],
                Curve::Upright { corner, from, to } => [(corner, from), (corner, to)],
            };
            let [from, to] = ends.map(|(c, l)| {
                *vertices.entry((c, l)).or_insert_with(|| {
                    let p = self.point(at(c, l));
                    self.put(format_args!("VERTEX_POINT('',#{p})"))
                })
            });
            let geometry = if let Curve::Arc { level, circle, .. } = u.curve {
                let c = b.circles[circle];
                let place = self.placement([c.centre.0, c.centre.1, b.levels[level]], UP, X);
                self.put(format_args!("CIRCLE('',#{place},{})", real(c.radius)))
            } else {
                let (p, q) = (at(ends[0].0, ends[0].1), at(ends[1].0, ends[1].1));
                let d = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
                let l = d.iter().map(|v| v * v).sum::<f64>().sqrt();
                let (start, d) = (self.point(p), self.direction(d.map(|v| v / l)));
                let v = self.put(format_args!("VECTOR('',#{d},1.)"));
                self.put(format_args!("LINE('',#{start},#{v})"))
            };
            let e = self.put(format_args!("EDGE_CURVE('',#{from},#{to},#{geometry},.T.)"));
            curves.insert(u.curve, e);
        }
        let mut bodies = Vec::new();
        for shell in b.shells() {
            let faces: Vec<usize> = shell.iter().map(|i| self.face(b, *i, &curves)).collect();
            let shell = self.put(format_args!("CLOSED_SHELL('',({}))", list(&faces)));
            bodies.push(self.put(format_args!("MANIFOLD_SOLID_BREP('',#{shell})")));
        }
        bodies
    }

    fn face(&mut self, b: &Boundary, i: usize, curves: &BTreeMap<Curve, usize>) -> usize {
        let face = &b.faces[i];
        let sense = |yes: bool| if yes { ".T." } else { ".F." };
        let mut bounds = Vec::new();
        for (k, uses) in face.loops.iter().enumerate() {
            let edges: Vec<usize> = uses
                .iter()
                .map(|u| self.put(format_args!("ORIENTED_EDGE('',*,*,#{},{})", curves[&u.curve], sense(u.forward))))
                .collect();
            let l = self.put(format_args!("EDGE_LOOP('',({}))", list(&edges)));
            let kind = if k == 0 { "FACE_OUTER_BOUND" } else { "FACE_BOUND" };
            bounds.push(self.put(format_args!("{kind}('',#{l},.T.)")));
        }
        let (surface, outward) = match face.surface {
            Surface::Flat { level, up } => {
                let axis = [0.0, 0.0, if up { 1.0 } else { -1.0 }];
                let place = self.placement([0.0, 0.0, b.levels[level]], axis, X);
                (self.put(format_args!("PLANE('',#{place})")), true)
            }
            Surface::Wall { corner, along } => {
                let p = b.corners[corner];
                let place = self.placement([p.0, p.1, 0.0], [along.1, -along.0, 0.0], [along.0, along.1, 0.0]);
                (self.put(format_args!("PLANE('',#{place})")), true)
            }
            Surface::Round { circle, hollow } => {
                let c = b.circles[circle];
                let place = self.placement([c.centre.0, c.centre.1, 0.0], UP, X);
                (self.put(format_args!("CYLINDRICAL_SURFACE('',#{place},{})", real(c.radius))), !hollow)
            }
        };
        self.put(format_args!("ADVANCED_FACE('',({}),#{surface},{})", list(&bounds), sense(outward)))
    }
}

fn rgb(hex: &str) -> Option<[f64; 3]> {
    let v = u32::from_str_radix(hex.strip_prefix('#').filter(|h| h.len() == 6)?, 16).ok()?;
    Some([v >> 16, v >> 8, v].map(|c| f64::from(c & 255) / 255.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::samples;

    #[test]
    fn numbers() {
        assert_eq!([real(1.0), real(-0.0), real(2.5), real(-0.1)], ["1.", "0.", "2.5", "-0.1"]);
        assert_eq!(rgb("#ff0080"), Some([1.0, 0.0, 128.0 / 255.0]));
        assert_eq!(rgb("red"), None);
    }

    /// OpenCASCADE reads the files, finds nothing wrong and measures the same.
    #[test]
    fn opencascade_agrees() {
        let dir = std::env::temp_dir().join(format!("nihilo-step-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let samples = samples();
        let files: Vec<_> = (0..samples.len()).map(|i| dir.join(format!("{i}.step"))).collect();
        for (s, f) in samples.iter().zip(&files) {
            std::fs::write(f, s.step()).unwrap();
        }
        let python = std::env::var("NIHILO_PYTHON").unwrap_or("python3".into());
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/step.py");
        let out = std::process::Command::new(python).arg(script).args(&files).output();
        let out = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or("missing".into());
        std::fs::remove_dir_all(&dir).unwrap();
        if out == "missing" {
            eprintln!("skipped: no Python with cadquery-ocp (set NIHILO_PYTHON)");
            return;
        }
        let found: Vec<serde_json::Value> = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
        for (s, f) in samples.iter().zip(found) {
            assert_eq!(f["valid"], true, "{}", s.name);
            assert_eq!(f["solids"], s.bodies(), "{}", s.name);
            assert!((f["volume"].as_f64().unwrap() / s.volume() - 1.0).abs() < 1e-6, "{}: {f} {}", s.name, s.volume());
            let (low, high) = s.bounds().unwrap();
            for (i, want) in low.into_iter().chain(high).enumerate() {
                assert!((f["box"][i].as_f64().unwrap() - want).abs() < 1e-3, "{}: {f}", s.name);
            }
        }
    }
}
