//! What a camera sees: the statement `lens` of a part.

use nihilo_ir::math::Exact as _;
use nihilo_ir::{Diag, Diags, Lens, PictureMode, Sensitivity, Unit};

use crate::parser::Node;
use crate::read::{Args, Words, each_node, once, wrong};

const WORDS: &[&str] = &["at", "looks", "view", "pixels", "mode", "sharp", "light"];
const ONCE: &[&str] = &["at", "looks", "view", "pixels", "sharp", "light"];
const AXES: &Words<(f64, f64, f64)> = &[("x", (1.0, 0.0, 0.0)), ("y", (0.0, 1.0, 0.0)), ("z", (0.0, 0.0, 1.0))];
/// So much may the sides of the picture and the angles of the view differ: a wide lens bends what it shows, and makers round.
const BENT: f64 = 1.15;

/// `x`, or `back x` for the other way.
fn axis(a: &mut Args) -> Result<(f64, f64, f64), Diag> {
    let back = a.eat("back");
    let (x, y, z) = a.one_of("an axis", AXES)?;
    Ok(if back { (0.0 - x, 0.0 - y, 0.0 - z) } else { (x, y, z) })
}

fn angle(a: &mut Args) -> Result<f64, Diag> {
    let at = a.first("an angle")?;
    match a.positive(Unit::Degree)? {
        v if v < 180.0 => Ok(v),
        _ => Err(wrong(at, "an angle below 180 degrees")),
    }
}

/// `66deg x 41deg`, across the picture and up.
fn view(a: &mut Args) -> Result<(f64, f64), Diag> {
    let wide = angle(a)?;
    a.eat("x");
    Ok((wide, angle(a)?))
}

/// `128 x 64`.
pub fn pixels(a: &mut Args) -> Result<(u32, u32), Diag> {
    let wide = a.some("pixels across")?;
    a.eat("x");
    Ok((wide, a.some("pixels up")?))
}

/// Width over height of what lies on a plane before a lens without any bending.
fn shape(view_deg: (f64, f64)) -> f64 {
    let half = |deg: f64| (deg.to_radians() / 2.0).tan_();
    half(view_deg.0) / half(view_deg.1)
}

/// `light 16lxs noise 0.98% gain ..16`
fn light(a: &mut Args) -> Result<Sensitivity, Diag> {
    let white_lxs = a.positive(Unit::LuxSecond)?;
    a.expect("noise")?;
    let noise = a.positive(Unit::Percent)?;
    a.expect("gain")?;
    let at = a.first("a range of gains")?;
    let gain = a.range(Unit::One)?;
    if !(gain.max >= 1.0 && gain.max.is_finite()) || gain.min > 1.0 {
        return Err(wrong(at, "the highest gain of the sensor, `..16`"));
    }
    Ok(Sensitivity { white_lxs, noise, gain_max: gain.max })
}

pub fn lens(n: &Node, diags: &mut Diags) -> Option<Lens> {
    let block = n.block.as_deref().unwrap_or(&[]);
    let before = diags.0.len();
    once(block, ONCE, diags);
    let (mut at_mm, mut looks, mut whole, mut size, mut modes, mut sharp_mm, mut dark) = (None, None, None, None, Vec::new(), None, None);
    each_node(block, "`lens`", WORDS, diags, |n, _, _| {
        let mut a = Args::new(n);
        match n.head.text.as_str() {
            "at" => at_mm = Some((a.mm()?, a.mm()?, a.mm()?)),
            "looks" => {
                let out = axis(&mut a)?;
                a.expect("up")?;
                let at = a.first("an axis")?;
                let up = axis(&mut a)?;
                if out.0 * up.0 + out.1 * up.1 + out.2 * up.2 != 0.0 {
                    return Err(wrong(at, "another axis than the one along which it looks"));
                }
                looks = Some((out, up));
            }
            "view" => whole = Some(view(&mut a)?),
            "pixels" => size = Some(pixels(&mut a)?),
            "mode" => {
                let pixels = pixels(&mut a)?;
                a.expect("at")?;
                let hertz = a.positive(Unit::Hertz)?;
                modes.push(PictureMode { pixels, hertz, view_deg: if a.eat("view") { Some(view(&mut a)?) } else { None } });
            }
            "sharp" => {
                let r = a.range(Unit::Metre)?;
                sharp_mm = Some((r.min.max(0.0) * 1e3, r.max.is_finite().then_some(r.max * 1e3)));
            }
            "light" => dark = Some(light(&mut a)?),
            _ => return Ok(false),
        }
        a.done()?;
        Ok(true)
    });
    let missing = |what: &str, example: &str| {
        Diag::error("E022", format!("`lens` does not say {what}")).at(&n.head.span).help(format!("for example `{example}`"))
    };
    if diags.0[before..].iter().any(Diag::is_error) {
        return None;
    }
    let mut said = Vec::new();
    if at_mm.is_none() {
        said.push(missing("where the glass is", "at 0mm 2.47mm 6.98mm"));
    }
    if looks.is_none() {
        said.push(missing("which way it looks and what is up in its picture", "looks z up y"));
    }
    if whole.is_none() {
        said.push(missing("how much it sees", "view 66deg x 41deg"));
    }
    if size.is_none() {
        said.push(missing("how many pixels it has", "pixels 4608 x 2592"));
    }
    if modes.is_empty() {
        said.push(missing("what pictures it gives, and how many in a second", "mode 1920 x 1080 at 50Hz"));
    }
    if let (Some(v), Some(p)) = (whole, size) {
        let (seen, taken) = (shape(v), f64::from(p.0) / f64::from(p.1));
        if seen > taken * BENT || taken > seen * BENT {
            let text = format!(
                "a view of {} x {} degrees is {seen:.2} times as wide as high, and {} x {} pixels {taken:.2} times",
                v.0, v.1, p.0, p.1
            );
            said.push(
                Diag::error("E022", text)
                    .at(&n.head.span)
                    .help("both count across the picture first, then up; the diagonal belongs to neither"),
            );
        }
    }
    let whole_picture = said.is_empty();
    diags.0.extend(said);
    let ((out, up), true) = (looks?, whole_picture) else { return None };
    Some(Lens { at_mm: at_mm?, out, up, view_deg: whole?, pixels: size?, modes, sharp_mm, light: dark })
}
