//! `gear Reducer { .. }`: the numbers that all parts of a cycloidal gear share.

use crate::parser::Node;
use crate::read::{Args, each_node, once, wrong};
use nihilo_ir::gear::Cycloid;
use nihilo_ir::{Diag, Diags, Unit};

const GEAR_WORDS: &[&str] = &["lobes", "rollers", "offset", "discs", "bearing", "outputs", "screws", "play", "torque", "friction"];

pub(crate) fn gear(n: &Node, diags: &mut Diags) -> Option<Cycloid> {
    let mut a = Args::new(n);
    let name = match a.word("a name").and_then(|name| a.done().map(|()| name)) {
        Ok(name) => name,
        Err(d) => {
            diags.push(d);
            return None;
        }
    };
    let before = diags.0.len();
    let block = n.block.as_deref().unwrap_or(&[]);
    once(block, GEAR_WORDS, diags);
    let mut g = Cycloid {
        name: name.into(),
        lobes: 0,
        roller_mm: 0.0,
        roller_length_mm: 0.0,
        ring_mm: 0.0,
        offset_mm: 0.0,
        discs: 0,
        thick_mm: 0.0,
        gap_mm: 0.0,
        bearing_mm: [0.0; 3],
        bearing_n: None,
        outputs: 0,
        output_mm: 0.0,
        output_length_mm: 0.0,
        output_ring_mm: 0.0,
        screws: None,
        play_mm: 0.0,
        torque_nm: None,
        friction: None,
        drag_nm: 0.0,
        span: Some(n.head.span.clone()),
    };
    let mut said = Vec::new();
    each_node(block, "a gear", GEAR_WORDS, diags, |n, _, _| {
        let mut a = Args::new(n);
        match n.head.text.as_str() {
            "lobes" => g.lobes = a.some("how many")?,
            "rollers" => {
                (g.roller_mm, g.roller_length_mm) = a.size2()?;
                a.expect("across")?;
                g.ring_mm = a.size()?;
            }
            "offset" => g.offset_mm = a.size()?,
            "discs" => {
                g.discs = a.some("how many")?;
                a.eat("x");
                g.thick_mm = a.size()?;
                a.expect("gap")?;
                g.gap_mm = a.size()?;
            }
            "bearing" => {
                let (bore, outer) = a.size2()?;
                a.eat("x");
                g.bearing_mm = [bore, outer, a.size()?];
                if a.eat("rated") {
                    g.bearing_n = Some(a.positive(Unit::Newton)?);
                }
            }
            "outputs" => {
                g.outputs = a.some("how many")?;
                a.eat("x");
                (g.output_mm, g.output_length_mm) = a.size2()?;
                a.expect("across")?;
                g.output_ring_mm = a.size()?;
            }
            "screws" => {
                let count = a.some("how many")?;
                a.eat("x");
                let hole = a.size()?;
                a.expect("across")?;
                g.screws = Some((count, hole, a.size()?));
            }
            "play" => g.play_mm = a.size()?,
            "torque" => g.torque_nm = Some(a.positive(Unit::NewtonMetre)?),
            "friction" => {
                let at = a.next("a coefficient of friction")?;
                let share = at.num().filter(|q| q.unit == Unit::One && (0.0..=1.0).contains(&q.value));
                g.friction = Some(
                    share
                        .ok_or_else(|| wrong(at, "a coefficient of friction from 0 to 1").help("greased steel on nylon has about 0.1"))?
                        .value,
                );
                if a.eat("drag") {
                    g.drag_nm = a.positive(Unit::NewtonMetre)?;
                }
            }
            _ => return Ok(false),
        }
        a.done()?;
        said.push(n.head.text.clone());
        Ok(true)
    });
    if diags.0[before..].iter().any(Diag::is_error) {
        return None;
    }
    let missing: Vec<&str> =
        GEAR_WORDS.iter().copied().filter(|w| !["screws", "torque", "friction"].contains(w) && !said.iter().any(|s| s == w)).collect();
    if !missing.is_empty() {
        diags.push(Diag::error("E021", format!("gear {name} does not say its {}", missing.join(", "))).at(&n.head.span));
        return None;
    }
    if let Some((what, help)) = g.problem() {
        diags.push(Diag::error("M004", format!("{name} {what}")).about(name).at(&n.head.span).help(help));
        return None;
    }
    Some(g)
}
