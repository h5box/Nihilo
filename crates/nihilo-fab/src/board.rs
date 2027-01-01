//! `nihilo.board`: the finished board of a device beside its source. Parts stand in it by their paths and nets by their names, so it
//! outlives a change of the source, and it holds every number to the last digit, so it outlives any change of the program that laid it out.

use crate::drc::drc;
use crate::layout::{Shown, lettered, pierced, warmest_kelvin};
use nihilo_ir::*;
use nihilo_mech::enclosure;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt::Write;

/// Whoever changes what stands in the file counts this up, and goes on reading what was written before.
const FORMAT: u32 = 1;

/// A board that was laid out before.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Board {
    format: u32,
    /// Kelvin above the board at the warmest place of a large current then; 0 if none was too warm.
    warm_kelvin: f64,
    /// A sum over what the source said of the board then.
    shape: String,
    /// The same over the texts and designators.
    letters: String,
    parts: BTreeMap<String, String>,
    nets: BTreeMap<String, String>,
    /// What the scenarios had shown.
    #[serde(default)]
    amps: BTreeMap<String, f64>,
    #[serde(default)]
    volts: BTreeMap<String, f64>,
    copper: Lines,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Lines {
    #[serde(default)]
    vias: Vec<String>,
    #[serde(default)]
    tracks: Vec<String>,
    #[serde(default)]
    spots: Vec<String>,
    #[serde(default)]
    texts: Vec<String>,
    #[serde(default)]
    areas: Vec<String>,
}

/// What a board comes to for a device.
pub enum Fit {
    /// The device is the one that it was laid out for.
    Same(Layout),
    /// Something is different, and the board is still good.
    Good(Layout),
    /// It has to be laid out anew, and why.
    Not(String),
}

/// Scenarios that differ by less show the same current.
const LITTLE: f64 = 1.05;
/// Points of an area in a line.
const IN_A_LINE: usize = 12;
/// Corners of areas are whole nanometres.
const PER_MM: f64 = 1e6;

/// FNV-1a. It tells whether something has changed, and keeps nobody from anything.
fn sum(text: &str) -> String {
    let mix = |h: u64, b: u8| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    format!("{:016x}", text.bytes().fold(0xcbf2_9ce4_8422_2325, mix))
}

/// What the source says of the board as a whole. All of it stands here by itself: a program that knows more of a board must not take an old
/// one for another.
fn shape(d: &Design) -> String {
    let b = &d.board;
    let mut t = format!("{} {} {} {} {} {} {:?}", b.width_mm, b.height_mm, b.corner_mm, b.thickness_mm, b.layers, b.copper_um, b.stackup);
    let r = &b.rules;
    let _ = write!(t, " {} {} {} {} {} {}", r.track_mm, r.power_track_mm, r.clearance_mm, r.via_mm, r.via_drill_mm, r.edge_mm);
    for c in &b.outline {
        let _ = write!(t, "\ncorner {} {} {}", c.x_mm, c.y_mm, c.r_mm);
    }
    for h in &b.holes {
        let _ = write!(t, "\nhole {} {} {} {} {}", h.x_mm, h.y_mm, h.thread_mm, h.drill_mm, h.keepout_mm);
    }
    for c in &b.cutouts {
        let _ = write!(t, "\ncut {} {} {} {} {} {}", c.x_mm, c.y_mm, c.w_mm, c.h_mm, c.corner_mm, c.rot_deg);
    }
    for v in &b.vias {
        let _ = write!(t, "\nvias {} {}", v.count, d.pin_path(v.pin));
    }
    for p in &d.pairs {
        let _ = write!(t, "\n{} {} {}", d.nets[p.nets[0]].name, d.nets[p.nets[1]].name, p.ohms);
    }
    if let Some(e) = &d.enclosure {
        let _ = write!(t, "\n{} {}", e.gap_mm, e.wall_mm);
    }
    sum(&t)
}

/// What is printed, and where the source wants it.
fn letters(d: &Design) -> String {
    let mut t = String::new();
    for x in &d.board.texts {
        let _ = match x.place {
            TextPlace::At { x_mm, y_mm, rot_deg } => writeln!(t, "{:?} at {x_mm} {y_mm} {rot_deg}", x.text),
            TextPlace::Near { part, pin: Some(pin) } => writeln!(t, "{:?} near {}", x.text, d.pin_path(PinRef { part, pin })),
            TextPlace::Near { part, pin: None } => writeln!(t, "{:?} near {}", x.text, d.parts[part].path),
        };
    }
    let mut named: Vec<String> = d.real_parts().map(|(_, p)| format!("{} {} {}\n", p.path, p.refdes, p.source.by_hand)).collect();
    named.sort();
    sum(&(t + &named.concat()))
}

/// What the source and the package say of a part on the board.
fn part_sum(d: &Design, part: PartId) -> String {
    let f = d.footprint(part);
    let c = &f.courtyard;
    let mut t = format!("{} {} {} {} {:?} {:?}", c.x0, c.y0, c.x1, c.y1, f.edge, f.keepouts);
    for p in &f.pads {
        let _ = write!(t, "\n{} {:?} {:?} {} {} {} {} {:?}", p.num, p.kind, p.shape, p.x, p.y, p.w, p.h, p.drill);
    }
    for h in &d.parts[part].hints {
        let _ = write!(t, "\n{h:?}");
    }
    sum(&t)
}

/// The pins of a net, and what the source says of its copper.
fn net_line(d: &Design, net: NetId) -> String {
    let n = &d.nets[net];
    let mut pins: Vec<String> = n.pins.iter().map(|p| d.pin_path(*p).replace([' ', '='], "_")).collect();
    pins.sort();
    let said = [("amps", n.class.amps), ("volts", n.volts), ("peak", n.class.peak_volts), ("to", n.class.varies_to_volts)];
    let said = said.into_iter().filter_map(|(word, v)| Some(format!("{word}={}", v?)));
    said.chain(pins).collect::<Vec<_>>().join(" ")
}

/// The pins alone.
fn pins_of(line: &str) -> Vec<&str> {
    line.split(' ').filter(|w| !w.contains('=')).collect()
}

fn amps_of(d: &Design, shown: &Shown) -> BTreeMap<String, f64> {
    let ground = Some(shown.through_ground()).filter(|a| *a > 0.0).map(|a| (d.ground, a));
    shown.nets.iter().copied().chain(ground).map(|(n, a)| (d.nets[n].name.clone(), a)).collect()
}

fn errors(d: &Design, shown: &Shown, l: &Layout) -> Vec<Diag> {
    drc(&shown.laid_for(d), l).0.into_iter().filter(Diag::is_error).collect()
}

/// The file for a finished layout. None where connections are missing: such a board is none to be kept.
pub fn board_text(d: &Design, shown: &Shown, l: &Layout) -> Option<String> {
    if !l.unrouted.is_empty() {
        return None;
    }
    let name = |net: NetId| &d.nets[net].name;
    let q = |s: &str| serde_json::to_string(s).expect("a text");
    let mut t = format!(
        "# The finished board of {}, written by nihilo. Commit it: as long as it is there and the source still fits it, nothing on the board\n\
         # moves, whatever a later version of the program would do. Delete it to have the board laid out anew.\n\n\
         format = {FORMAT}\nwarm_kelvin = {:?}\nshape = \"{}\"\nletters = \"{}\"\n",
        d.name.replace(['\n', '\r'], " "),
        warmest_kelvin(d, shown, l),
        shape(d),
        letters(d)
    );
    let mut table = |what: &str, says: &str, rows: Vec<(String, String)>| {
        if !rows.is_empty() {
            let _ = write!(t, "\n# {says}\n[{what}]\n");
            rows.iter().for_each(|(k, v)| t.push_str(&format!("{} = {v}\n", q(k))));
        }
    };
    let face = |f: Face| if f == Face::Top { "top" } else { "bottom" };
    let place = |p: &Placement| {
        let part = &d.parts[p.part];
        let line = format!("{} {} {} {} {}", face(p.face), p.x_mm, p.y_mm, p.rot_deg, part_sum(d, p.part));
        (part.path.clone(), q(&line))
    };
    table(
        "parts",
        "Side, x and y in millimetres, degrees, and a sum over what the source and the package say of the part.",
        l.placements.iter().map(place).collect(),
    );
    table(
        "nets",
        "What the source says of the copper, and the pins.",
        (0..d.nets.len()).map(|n| (name(n).clone(), q(&net_line(d, n)))).collect(),
    );
    let number = |(k, v): (String, f64)| (k, format!("{v:?}"));
    table("amps", "Amperes that the scenarios had shown, where they are many.", amps_of(d, shown).into_iter().map(number).collect());
    table(
        "volts",
        "Volts against ground that the scenarios had shown, where they are high.",
        shown.volts.iter().map(|(n, v)| number((name(*n).clone(), *v))).collect(),
    );
    t.push_str("\n[copper]\n");
    // One line each, so that a difference shows what has changed.
    let mut list = |what: &str, says: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            let _ = write!(t, "\n# {says}\n{what} = [\n");
            lines.iter().for_each(|x| t.push_str(&format!("  {},\n", q(x))));
            t.push_str("]\n");
        }
    };
    let layer = |c: Copper| String::from(d.board.copper_name(c));
    let track = |x: &Track| {
        let ((a, b), (u, v)) = (x.from, x.to);
        format!("{} {} {a} {b} {u} {v} {}", layer(x.layer), x.width_mm, name(x.net))
    };
    list("tracks", "Layer, width, from x y, to x y, net.", l.tracks.iter().map(track).collect());
    list(
        "vias",
        "Drill, diameter, x, y, net.",
        l.vias.iter().map(|v| format!("{} {} {} {} {}", v.drill_mm, v.diameter_mm, v.x_mm, v.y_mm, name(v.net))).collect(),
    );
    let spot = |s: &Spot| format!("{} {} {} {} {}", face(s.face), s.diameter_mm, s.x_mm, s.y_mm, name(s.net));
    list("spots", "Places for a test probe: side, diameter, x, y, net.", l.spots.iter().map(spot).collect());
    let text = |x: &SilkText| format!("{} {} {} {} {}", face(x.face), x.x_mm, x.y_mm, x.rot_deg, x.text);
    list("texts", "Side, x, y, degrees, text.", l.texts.iter().map(text).collect());
    list(
        "areas",
        "Poured copper: each corner is so many nanometres to the right and up from the one before.",
        areas(l, &|p: &Pour| format!("{} {}", layer(p.layer), name(p.net))),
    );
    Some(t)
}

/// Every ring from its first corner on, each corner as the way from the one before it in nanometres: one that moves changes one line.
fn areas(l: &Layout, head: &dyn Fn(&Pour) -> String) -> Vec<String> {
    let mut out = Vec::new();
    for p in &l.pours {
        out.push(format!("area {}", head(p)));
        for a in &p.polygons {
            for (what, ring) in std::iter::once(("outer", &a.outer)).chain(a.holes.iter().map(|h| ("hole", h))) {
                let mut last = (0i64, 0i64);
                let mut points = Vec::with_capacity(ring.len());
                for &(x, y) in ring {
                    let now = ((x * PER_MM).round() as i64, (y * PER_MM).round() as i64);
                    let same = |n: i64, v: f64| (n as f64 / PER_MM).to_bits() == v.to_bits();
                    if same(now.0, x) && same(now.1, y) {
                        points.push(format!("{},{}", now.0 - last.0, now.1 - last.1));
                        last = now;
                    } else {
                        points.push(format!("@{x},{y}"));
                    }
                }
                let mut rows = points.chunks(IN_A_LINE);
                out.push(format!("{what} {}", rows.next().unwrap_or_default().join(" ")));
                out.extend(rows.map(|r| r.join(" ")));
            }
        }
    }
    out
}

fn numbers<const N: usize>(words: &mut std::str::SplitN<char>) -> Option<[f64; N]> {
    let mut out = [0.0; N];
    for v in &mut out {
        *v = words.next()?.parse().ok().filter(|v: &f64| v.is_finite())?;
    }
    Some(out)
}

fn face_of(word: &str) -> Option<Face> {
    match word {
        "top" => Some(Face::Top),
        "bottom" => Some(Face::Bottom),
        _ => None,
    }
}

/// The words of a part.
struct Stand<'a> {
    face: Face,
    at: [f64; 3],
    sum: &'a str,
}

fn stand(line: &str) -> Option<Stand<'_>> {
    let mut w = line.splitn(5, ' ');
    Some(Stand { face: face_of(w.next()?)?, at: numbers(&mut w)?, sum: w.next()? })
}

impl Board {
    /// What stands in a file, or what is wrong with it.
    pub fn read(text: &str) -> Result<Board, String> {
        let b: Board = toml::from_str(text).map_err(|e| e.to_string().trim_end().replace('\n', "; "))?;
        if b.format != FORMAT {
            return Err(format!("it has format {}, and this version of nihilo knows format {FORMAT}", b.format));
        }
        // Whatever cannot be read is told of now and not when somebody needs it.
        let whole = |_: &str| Some(0);
        b.layout(&whole, &whole, &|_| Some(Copper::TOP)).map(|_| b)
    }

    /// With the numbers that parts, nets and layers have in a device. Copper of a net that is gone goes with it: whether anything is missing
    /// then is for the rules to say.
    fn layout(
        &self,
        part: &dyn Fn(&str) -> Option<PartId>,
        net: &dyn Fn(&str) -> Option<NetId>,
        layer: &dyn Fn(&str) -> Option<Copper>,
    ) -> Result<Layout, String> {
        let wrong = |line: &str| format!("`{line}` cannot be read");
        let on = |name: &str| layer(name).ok_or_else(|| format!("there is no layer `{name}`"));
        let mut l = Layout::default();
        for (path, line) in &self.parts {
            let s = stand(line).ok_or_else(|| wrong(line))?;
            // Who has gone leaves the others where they are.
            if let Some(part) = part(path) {
                let [x_mm, y_mm, rot_deg] = s.at;
                l.placements.push(Placement { part, x_mm, y_mm, rot_deg, face: s.face });
            }
        }
        l.placements.sort_by_key(|p| p.part);
        for line in &self.copper.tracks {
            let mut w = line.splitn(7, ' ');
            let name = w.next().unwrap_or_default();
            let (Some([width_mm, a, b, u, v]), Some(n)) = (numbers(&mut w), w.next()) else { return Err(wrong(line)) };
            let layer = on(name)?;
            l.tracks.extend(net(n).map(|net| Track { net, layer, width_mm, from: (a, b), to: (u, v) }));
        }
        for line in &self.copper.vias {
            let mut w = line.splitn(5, ' ');
            let (Some([drill_mm, diameter_mm, x_mm, y_mm]), Some(n)) = (numbers(&mut w), w.next()) else { return Err(wrong(line)) };
            l.vias.extend(net(n).map(|net| Via { net, x_mm, y_mm, drill_mm, diameter_mm }));
        }
        for line in &self.copper.spots {
            let mut w = line.splitn(5, ' ');
            let face = w.next().and_then(face_of);
            let (Some(face), Some([diameter_mm, x_mm, y_mm]), Some(n)) = (face, numbers(&mut w), w.next()) else { return Err(wrong(line)) };
            l.spots.extend(net(n).map(|net| Spot { net, face, x_mm, y_mm, diameter_mm }));
        }
        for line in &self.copper.texts {
            let mut w = line.splitn(5, ' ');
            let face = w.next().and_then(face_of);
            let (Some(face), Some([x_mm, y_mm, rot_deg]), Some(text)) = (face, numbers(&mut w), w.next()) else { return Err(wrong(line)) };
            l.texts.push(SilkText { text: text.into(), face, x_mm, y_mm, rot_deg });
        }
        let (mut last, mut gone) = ((0i64, 0i64), false);
        for line in &self.copper.areas {
            let (first, rest) = line.split_once(' ').unwrap_or((line, ""));
            let points = match first {
                "area" => {
                    let (name, n) = rest.split_once(' ').ok_or_else(|| wrong(line))?;
                    let (layer, net) = (on(name)?, net(n));
                    gone = net.is_none();
                    l.pours.extend(net.map(|net| Pour { net, layer, polygons: Vec::new() }));
                    continue;
                }
                _ if gone => continue,
                "outer" => {
                    last = (0, 0);
                    l.pours.last_mut().ok_or_else(|| wrong(line))?.polygons.push(Polygon::default());
                    rest
                }
                "hole" => {
                    last = (0, 0);
                    l.pours.last_mut().and_then(|p| p.polygons.last_mut()).ok_or_else(|| wrong(line))?.holes.push(Vec::new());
                    rest
                }
                _ => line,
            };
            let a = l.pours.last_mut().and_then(|p| p.polygons.last_mut()).ok_or_else(|| wrong(line))?;
            let ring = a.holes.last_mut().unwrap_or(&mut a.outer);
            for point in points.split_whitespace() {
                ring.push(corner(point, &mut last).ok_or_else(|| wrong(line))?);
            }
        }
        Ok(l)
    }

    /// Whether it is still the board of this device. Where the source says the same as when it was laid out it is, and nobody asks the
    /// rules: that a newer version of the program is stricter is told, and moves nothing. Where something is different the rules decide.
    pub fn fits(&self, d: &Design, shown: &Shown) -> Fit {
        match self.fitted(d, shown) {
            Ok((l, true)) => Fit::Same(l),
            Ok((l, false)) => Fit::Good(l),
            Err(why) => Fit::Not(why),
        }
    }

    fn fitted(&self, d: &Design, shown: &Shown) -> Result<(Layout, bool), String> {
        let (mut same, named) = (self.shape == shape(d), self.letters == letters(d));
        let real: BTreeMap<&str, PartId> = d.real_parts().map(|(id, p)| (&p.path[..], id)).collect();
        for (path, part) in &real {
            let line = self.parts.get(*path).ok_or_else(|| format!("{path} has no place on it"))?;
            let s = stand(line).ok_or_else(|| format!("`{line}` cannot be read"))?;
            same &= s.sum == part_sum(d, *part);
        }
        // A net is the one that has its name, or had other words for the same pins.
        let now: BTreeMap<&str, String> = d.nets.iter().enumerate().map(|(n, net)| (&net.name[..], net_line(d, n))).collect();
        let mut nets: BTreeMap<&str, NetId> = BTreeMap::new();
        for (name, line) in &self.nets {
            let pins = pins_of(line);
            let other = || (0..d.nets.len()).find(|n| !pins.is_empty() && pins_of(&now[&d.nets[*n].name[..]]) == pins);
            if let Some(n) = d.net_by_name(name).or_else(other) {
                nets.insert(name, n);
            }
            same &= now.get(&name[..]) == Some(line);
        }
        same &= named && self.nets.len() == now.len() && self.parts.len() == real.len();
        let layers: BTreeMap<String, Copper> = d.board.coppers().map(|c| (d.board.copper_name(c).into(), c)).collect();
        let mut l = self.layout(&|p| real.get(p).copied(), &|n| nets.get(n).copied(), &|c| layers.get(c).copied())?;
        let more = |now: &BTreeMap<String, f64>, then: &BTreeMap<String, f64>| {
            now.iter().find(|(n, v)| v.abs() > LITTLE * then.get(*n).map_or(0.0, |v| v.abs())).map(|x| x.0.clone())
        };
        let volts: BTreeMap<String, f64> = shown.volts.iter().map(|(n, v)| (d.nets[*n].name.clone(), *v)).collect();
        let grown = more(&amps_of(d, shown), &self.amps).or_else(|| more(&volts, &self.volts));
        if same && grown.is_none() {
            return Ok((l, true));
        }
        if !d.board.vias.is_empty() {
            l = pierced(d, shown, l);
        }
        if !named {
            l = lettered(&shown.laid_for(d), l).ok_or("a text or a designator finds no room on it")?;
        }
        let found = errors(d, shown, &l);
        if !found.is_empty() {
            return Err(found[0].message.clone());
        }
        let warm = warmest_kelvin(d, shown, &l);
        if warm > self.warm_kelvin {
            let why = grown.map_or(String::new(), |net| format!(", now that {net} carries more"));
            return Err(format!("its copper gets {warm:.0} K warmer than the board{why}"));
        }
        if let Err(why) = enclosure(d, &l) {
            return Err(why.0.first().map_or("no case goes around it".into(), |x| x.message.clone()));
        }
        Ok((l, false))
    }
}

fn corner(word: &str, last: &mut (i64, i64)) -> Option<(f64, f64)> {
    if let Some(whole) = word.strip_prefix('@') {
        let (x, y) = whole.split_once(',')?;
        let of = |v: &str| v.parse().ok().filter(|v: &f64| v.is_finite());
        return Some((of(x)?, of(y)?));
    }
    let (x, y) = word.split_once(',')?;
    *last = (last.0.checked_add(x.parse().ok()?)?, last.1.checked_add(y.parse().ok()?)?);
    Some((last.0 as f64 / PER_MM, last.1 as f64 / PER_MM))
}
