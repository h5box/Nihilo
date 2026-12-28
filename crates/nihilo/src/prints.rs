//! For whoever prints the solids of a source: how each lies in the printer, what holds it up, and how long that takes.

use crate::bed_picture;
use crate::beds::{self, Bed};
use crate::solids::Made;
use nihilo_ir::Diags;
use nihilo_ir::solid::Material;
use nihilo_solid::{Laid, Mesh};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The sheet beside the solids.
pub const SHEET: &str = "print.md";
/// How far the triangles for a printer lie from the solid.
const ERROR_MM: f64 = 0.01;

/// A name and what is in it.
pub type File = (String, Vec<u8>);

pub struct Print<'a> {
    pub made: &'a Made,
    pub laid: Laid,
    /// For one device or machine.
    pub count: usize,
}

/// All that a printer of filament makes, those that take longest first. `counts` says how many of each go into one; what goes into nothing is
/// printed once.
pub fn all<'a>(solids: &'a [Made], counts: &BTreeMap<String, usize>) -> Result<Vec<Print<'a>>, Diags> {
    let laid: Vec<_> = std::thread::scope(|s| {
        let running: Vec<_> = solids.iter().map(|m| s.spawn(|| nihilo_solid::lay(&m.spec, &m.solid))).collect();
        running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    let mut out = Vec::new();
    for (made, laid) in solids.iter().zip(laid) {
        if let Some(laid) = laid? {
            out.push(Print { made, laid, count: counts.get(&made.spec.name).copied().unwrap_or(1) });
        }
    }
    out.sort_by(|a: &Print, b: &Print| b.laid.seconds.total_cmp(&a.laid.seconds).then_with(|| a.name().cmp(b.name())));
    Ok(out)
}

/// `14:05`
pub fn clock(seconds: f64) -> String {
    let minutes = (seconds / 60.0).ceil() as u64;
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

impl Print<'_> {
    pub fn name(&self) -> &str {
        &self.made.spec.name
    }

    /// Material and colour.
    pub fn filament(&self) -> (&str, &str) {
        (&self.made.spec.material, &self.made.spec.color)
    }

    fn is_turned(&self) -> bool {
        self.laid.pose.quat[0] < 1.0 - 1e-9
    }

    /// The file that lies as it is printed.
    fn file(&self) -> String {
        if self.is_turned() { format!("print/{}.stl", self.name()) } else { format!("{}.stl", self.name()) }
    }

    /// How it lies on the bed, to look at.
    fn picture(&self) -> String {
        format!("print/{}.png", self.name())
    }

    /// Grams of the piece as it is printed, and of what holds it up.
    pub fn grams(&self) -> Option<[f64; 2]> {
        let of = Material::named(&self.made.spec.material)?;
        Some([self.laid.filament_mm3, self.laid.supports_mm3].map(|mm3| mm3 / 1000.0 * of.density))
    }

    pub fn numbers(&self) -> Value {
        let l = &self.laid;
        json!({
            "name": self.name(), "file": self.file(), "picture": self.picture(), "count": self.count, "quat": l.pose.quat, "size_mm": l.size_mm,
            "touches_mm2": l.touches_mm2, "hangs_mm2": l.hangs_mm2, "filament_mm3": l.filament_mm3, "supports_mm3": l.supports_mm3, "seconds": l.seconds,
        })
    }
}

/// Those that have to be turned, by name, a picture of each, all of them on beds of this size and the sheet. Empty if nothing is printed.
pub fn files(all: &[Print], bed: Bed) -> Result<Vec<File>, Diags> {
    let one = |p: &Print| -> Result<(Mesh, Vec<File>), Diags> {
        let mesh: Mesh = p.made.solid.mesh(ERROR_MM)?.placed(&p.laid.pose);
        let turned = p.is_turned().then(|| (p.file(), mesh.stl(p.name())));
        let files = turned.into_iter().chain([(p.picture(), bed_picture::on_bed(&mesh))]).collect();
        Ok((mesh, files))
    };
    let made: Vec<_> = std::thread::scope(|s| {
        let running: Vec<_> = all.iter().map(|p| s.spawn(|| one(p))).collect();
        running.into_iter().map(|r| r.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    });
    let (mut out, mut meshes) = (Vec::new(), Vec::new());
    for one in made {
        let (mesh, files) = one?;
        meshes.push(mesh);
        out.extend(files);
    }
    if !all.is_empty() {
        let (files, text) = beds::files(all, &meshes, bed);
        out.extend(files);
        out.push((SHEET.into(), sheet(all, &text).into_bytes()));
    }
    Ok(out)
}

/// `65 pieces to print, some 137 h of one printer, print.md has each`
pub fn told(all: &[Print]) -> String {
    let (pieces, seconds) = total(all);
    if pieces == 0 {
        return String::new();
    }
    let what = if pieces == 1 { "piece" } else { "pieces" };
    format!(
        "  {pieces} {what} to print, some {:.0} h of one printer: {SHEET} says of each how it lies and what holds it up\n",
        (seconds / 3600.0).ceil()
    )
}

fn total(all: &[Print]) -> (usize, f64) {
    (all.iter().map(|p| p.count).sum(), all.iter().map(|p| p.count as f64 * p.laid.seconds).sum())
}

fn sheet(all: &[Print], beds: &str) -> String {
    let (pieces, seconds) = total(all);
    // Without a material nobody knows what it weighs.
    let grams: Option<f64> = all.iter().map(|p| p.grams().map(|g| p.count as f64 * (g[0] + g[1]))).sum();
    let filament = grams.map_or(String::new(), |g| format!(" and {g:.0} g of filament"));
    let mut s = format!(
        "# Printing\n\nFor one device or machine: {pieces} pieces, some {:.0} h of one printer{filament}. The longest stand first.\n\n\
         | Pieces | File | Material | On the bed, and high, mm | Rests on mm2 | Weighs g | Supports g | Takes |\n\
         | ---: | --- | --- | --- | ---: | ---: | ---: | ---: |\n",
        (seconds / 3600.0).ceil()
    );
    for p in all {
        let [own, held] = p.grams().map_or(["?".into(), "?".into()], |g| g.map(|g| format!("{g:.1}")));
        let [x, y, z] = p.laid.size_mm;
        let material = &p.made.spec.material;
        let material = if material.is_empty() { "-" } else { material };
        let held = if p.laid.hangs_mm2 < 1.0 { "none".into() } else { held };
        let _ = writeln!(
            s,
            "| {} | `{}` | {material} | {x:.0} x {y:.0} x {z:.0} | {:.0} | {} | {held} | {} |",
            p.count,
            p.file(),
            p.laid.touches_mm2,
            own,
            clock(p.laid.seconds)
        );
    }
    s += "\nThe lower side of each file lies on the bed. Those in `print/` were turned from the way they are drawn, which took fewer supports or \
          less time, or for the side that the source wants `down`; what bears a `load` in the source is not turned, for it is weaker across its layers. What rests on little needs a brim.\n\n\
          Hours, minutes and grams are estimates, fitted to PrusaSlicer 2.7.2 with its own speeds: layers of 0.2 mm, two lines around, 15 % \
          filled, supports as a grid. For one piece the weight is off by a tenth as a rule and by a quarter at worst, the time by a sixth and \
          by half. A fast printer takes half as long or less. Elsewhere a printed solid counts as full inside, which is \
          heavier. Nobody has printed these files.\n";
    let soft = |p: &&Print| Material::named(&p.made.spec.material).is_some_and(|m| m.is_soft());
    let soft: Vec<String> = all.iter().filter(soft).map(|p| format!("`{}`", p.file())).collect();
    if !soft.is_empty() {
        let _ = write!(
            s,
            "\n**Slice these yourself:** {}. They are of rubber (TPU), and for that neither their time nor their weight nor whether a slicer \
             takes them was ever tried. Set the slicer to your filament, expect it to go slower than the table says, and look \
             at the first layers before you leave the printer alone.\n",
            soft.join(", ")
        );
    }
    s += beds;
    s += "\n## How each lies\n\nOn the left as it stands on the bed, whose lines are 10 mm apart. On the right the same from below, as if the \
          bed were of glass: blue lies on the bed, orange hangs over by more than 45 degrees. Supports belong there, but for ceilings as small \
          as those of screw holes. If the slicer shows a piece another way, turn it there.\n";
    for p in all {
        let _ = write!(s, "\n`{}`, {} of it\n\n![{} on the bed]({})\n", p.file(), p.count, p.name(), p.picture());
    }
    s
}
