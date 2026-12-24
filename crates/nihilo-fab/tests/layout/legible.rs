//! Whether everybody can read the texts on a board and knows what they mean,
//! judged without the code that places them.

use nihilo_geom::place::{self, AIR_MM};
use nihilo_geom::surface::{self, Mark};
use nihilo_geom::{Point, Rect, Shape};
use nihilo_ir::*;

/// Ink closer than this to other ink runs into it.
const APART_MM: f64 = 0.1;

/// What is wrong with the texts of a layout, in words.
pub fn faults(d: &Design, l: &Layout) -> Vec<String> {
    let mut out = Vec::new();
    for layer in Layer::ALL {
        cut(d, l, layer, &mut out);
        crossed(d, l, layer, &mut out);
    }
    for (i, t) in l.texts.iter().enumerate() {
        covered(d, l, i, &mut out);
        let below = t.layer == Layer::Bottom;
        let source = d.board.texts.iter().any(|s| s.text == t.text);
        if !source && ![0.0, if below { -90.0 } else { 90.0 }].contains(&t.rot_deg) {
            out.push(format!("{} is turned by {}", t.text, t.rot_deg));
        }
    }
    sources(d, l, &mut out);
    designators(d, l, &mut out);
    out
}

fn strokes(d: &Design, t: &SilkText) -> Vec<Shape> {
    let width = d.board.rules.silk_width_mm;
    surface::letters(t, &d.board.rules).into_iter().map(|(a, b)| Shape::stroke(a, b, width)).collect()
}

fn gap(a: &[Shape], b: &Shape) -> f64 {
    a.iter().map(|s| s.distance(b)).fold(f64::INFINITY, f64::min)
}

/// Letters that openings of the solder mask or the edge of the board cut.
fn cut(d: &Design, l: &Layout, layer: Layer, out: &mut Vec<String>) {
    let printed = surface::printed(d, l, layer);
    for x in surface::ink(d, l, layer) {
        if let Mark::Text(i) = x.mark
            && !printed.contains(&x)
        {
            out.push(format!("{} is cut", l.texts[i].text));
        }
    }
}

fn crossed(d: &Design, l: &Layout, layer: Layer, out: &mut Vec<String>) {
    let all = surface::ink(d, l, layer);
    for (i, t) in l.texts.iter().enumerate().filter(|(_, t)| t.layer == layer) {
        let own = strokes(d, &l.texts[i]);
        for x in all.iter().filter(|x| x.mark != Mark::Text(i)) {
            if gap(&own, &x.shape()) < APART_MM {
                out.push(format!("{} runs into {:?}", t.text, x.mark));
            }
        }
    }
}

/// The part whose designator this is.
fn named(d: &Design, l: &Layout, t: &SilkText) -> Option<Placement> {
    l.placements.iter().find(|p| d.parts[p.part].refdes == t.text && p.layer == t.layer).copied()
}

pub fn is_below(d: &Design, t: &SilkText, body: &Shape) -> bool {
    gap(&strokes(d, t), body) == 0.0
}

fn body(d: &Design, p: &Placement) -> Option<(Shape, f64)> {
    place::needs(d, p.part).body.map(|(plan, low, _)| (place::rect(p, &plan), low))
}

/// Letters below something, once everything is soldered. Below a body that
/// covers most of its part a designator is as visible as the part.
fn covered(d: &Design, l: &Layout, text: usize, out: &mut Vec<String>) {
    let t = &l.texts[text];
    let part = named(d, l, t);
    for p in l.placements.iter().filter(|p| p.layer == t.layer) {
        let Some((plan, low)) = body(d, p) else { continue };
        let shared = part.is_some_and(|q| q.part != p.part && low >= AIR_MM && plan.distance_to(middle(d, &q)) < 1e-6);
        let by_hand = part.is_some_and(|q| q.part == p.part) && d.parts[p.part].source.by_hand;
        if is_below(d, t, &plan) && !shared && !by_hand {
            out.push(format!("{} is below {}", t.text, d.parts[p.part].refdes));
        }
    }
    for h in &d.board.holes {
        if is_below(d, t, &Shape::disc((h.x_mm, h.y_mm), h.keepout_mm)) {
            out.push(format!("{} is below a screw", t.text));
        }
    }
}

/// What the eye takes for the part: its pads and its body.
fn seen(d: &Design, p: &Placement) -> Shape {
    let fp = d.footprint(p.part);
    let pads = fp.pads.iter().flat_map(|x| [(x.x - x.w / 2.0, x.y - x.h / 2.0), (x.x + x.w / 2.0, x.y + x.h / 2.0)]);
    let corners = place::needs(d, p.part).body.into_iter().flat_map(|(b, ..)| [(b.x0, b.y0), (b.x1, b.y1)]);
    let all: Vec<Point> = pads.chain(corners).collect();
    let least = |f: fn(&Point) -> f64| all.iter().map(f).fold(f64::INFINITY, f64::min);
    let most = |f: fn(&Point) -> f64| all.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    place::rect(p, &RectMm { x0: least(|p| p.0), y0: least(|p| p.1), x1: most(|p| p.0), y1: most(|p| p.1) })
}

fn middle(d: &Design, p: &Placement) -> Point {
    let b = seen(d, p).bounds();
    ((b.min.0 + b.max.0) / 2.0, (b.min.1 + b.max.1) / 2.0)
}

/// Whether letters that name a pin are closest to a pad of another one.
pub fn misnames(d: &Design, l: &Layout, t: &SilkText, pin: PinRef) -> bool {
    let letters = strokes(d, t);
    let pads = l.placements.iter().flat_map(|p| d.footprint(p.part).pads.iter().map(move |pad| (p, pad)));
    let copper: Vec<_> = pads.filter(|(p, pad)| p.pad_layers(pad).contains(&t.layer)).collect();
    let named = |(p, pad): &&(&Placement, &Pad)| d.pad_pin(p.part, pad) == Some(pin);
    let distance = |x: &(&Placement, &Pad)| gap(&letters, &place::pad(x.0, x.1));
    let closest = copper.iter().min_by(|a, b| distance(a).total_cmp(&distance(b)));
    // What is only on the other side has no neighbours on this one.
    copper.iter().any(|x| named(&x)) && !closest.as_ref().is_some_and(named)
}

/// Texts of the source are there, where it says. A word may stand in several
/// places.
fn sources(d: &Design, l: &Layout, out: &mut Vec<String>) {
    for (k, t) in d.board.texts.iter().enumerate() {
        let before = d.board.texts[..k].iter().filter(|x| x.text == t.text).count();
        let same: Vec<&SilkText> = l.texts.iter().filter(|x| x.text == t.text && x.layer == surface::text_layer(d, l, t)).collect();
        if same.len() <= before {
            out.push(format!("{:?} is missing", t.text));
            continue;
        }
        match t.place {
            TextPlace::At { x_mm, y_mm, rot_deg } => {
                if !same.iter().any(|x| (x.x_mm, x.y_mm, x.rot_deg) == (x_mm, y_mm, rot_deg)) {
                    out.push(format!("{:?} is not where the source wants it", t.text));
                }
            }
            TextPlace::Near { part, pin: Some(pin) } => {
                if same.iter().all(|x| misnames(d, l, x, PinRef { part, pin })) {
                    out.push(format!("{:?} is closer to another pad", t.text));
                }
            }
            TextPlace::Near { .. } => {}
        }
    }
}

/// The parts that a designator is as close to as to its own.
pub fn rivals<'d>(d: &'d Design, l: &Layout, t: &SilkText) -> Vec<&'d str> {
    let letters = strokes(d, t);
    let Some(own) = named(d, l, t).map(|p| gap(&letters, &seen(d, &p))) else { return Vec::new() };
    let raised = |p: &Placement| body(d, p).is_some_and(|(_, low)| low >= AIR_MM);
    let near = |p: &&Placement| p.layer == t.layer && !raised(p) && gap(&letters, &seen(d, p)) <= own;
    l.placements.iter().filter(near).map(|p| &d.parts[p.part].refdes[..]).filter(|r| *r != t.text).collect()
}

/// Nobody takes a designator for that of another part, and whoever solders finds
/// all of his.
fn designators(d: &Design, l: &Layout, out: &mut Vec<String>) {
    for t in &l.texts {
        out.extend(rivals(d, l, t).into_iter().map(|r| format!("{} is closer to {r}", t.text)));
    }
    for p in l.placements.iter().filter(|p| d.parts[p.part].source.by_hand) {
        let refdes = &d.parts[p.part].refdes;
        let count = l.texts.iter().filter(|t| t.text == *refdes && t.layer == p.layer).count();
        if count != 1 {
            out.push(format!("{refdes} is soldered by hand and is named {count} times"));
        }
    }
}

/// Share of the parts that have their designator.
pub fn named_share(d: &Design, l: &Layout) -> f64 {
    let named = l.placements.iter().filter(|p| l.texts.iter().any(|t| t.text == d.parts[p.part].refdes));
    named.count() as f64 / l.placements.len().max(1) as f64
}

/// Whether these texts read the same way and end or begin on one line.
pub fn in_line(d: &Design, l: &Layout, texts: &[&str]) -> bool {
    let all: Vec<(f64, Rect)> = (0..l.texts.len())
        .filter(|i| texts.contains(&&l.texts[*i].text[..]))
        .map(|i| (l.texts[i].rot_deg, Rect::around(strokes(d, &l.texts[i]).iter().flat_map(|s| [s.bounds().min, s.bounds().max])).unwrap()))
        .collect();
    let same = |f: &dyn Fn(&(f64, Rect)) -> f64| all.iter().all(|t| (f(t) - f(&all[0])).abs() < 0.06);
    let ends = same(&|t| t.1.min.0) || same(&|t| t.1.min.1) || same(&|t| t.1.max.0) || same(&|t| t.1.max.1);
    all.len() == texts.len() && same(&|t| t.0) && ends
}
