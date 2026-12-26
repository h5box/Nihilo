//! Aperture macros: small programs that draw an aperture from numbers.

use crate::geometry::{filled, mapped, moved, turned};
use nihilo_geom::{Point, Shape, TOLERANCE_MM, subtract, union};
use nihilo_ir::Polygon;
use nihilo_ir::math::Exact as _;
use std::collections::BTreeMap;
use std::f64::consts::FRAC_PI_2;

/// Deepest nesting of parentheses.
const MAX_DEPTH: usize = 50;
/// Longest expression, in characters.
const MAX_LENGTH: usize = 1000;

enum Statement {
    Assign(u32, Expr),
    Draw(u32, Vec<Expr>),
}

enum Expr {
    Number(f64),
    Variable(u32),
    Binary(char, Box<Expr>, Box<Expr>),
}

pub struct Macro {
    body: Vec<Statement>,
}

impl Macro {
    /// `blocks` are the parts between asterisks, without blanks.
    pub fn parse(blocks: &[String]) -> Result<Macro, String> {
        let mut body = Vec::new();
        // `0` begins a comment, with or without a comma.
        for block in blocks.iter().filter(|b| !b.is_empty() && !b.starts_with('0')) {
            if let Some((name, value)) = block.split_once('=') {
                let number = name.strip_prefix('$').and_then(|n| n.parse().ok());
                body.push(Statement::Assign(number.ok_or_else(|| format!("`{block}` in a macro"))?, expression(value)?));
                continue;
            }
            let code: String = block.chars().take_while(char::is_ascii_digit).collect();
            let code: u32 = code.parse().map_err(|_| format!("`{block}` in a macro"))?;
            let values = block.trim_end_matches(',').split(',').skip(1);
            body.push(Statement::Draw(code, values.map(expression).collect::<Result<_, _>>()?));
        }
        Ok(Macro { body })
    }

    /// The area for the parameters of an aperture, around its origin. Lengths
    /// are multiplied by `scale`.
    pub fn draw(&self, parameters: &[f64], scale: f64) -> Result<Vec<Polygon>, String> {
        let mut variables: BTreeMap<u32, f64> = (1..).zip(parameters.iter().copied()).collect();
        let mut out: Vec<Polygon> = Vec::new();
        for statement in &self.body {
            match statement {
                Statement::Assign(name, value) => {
                    let value = value.value(&variables);
                    variables.insert(*name, value);
                }
                Statement::Draw(code, values) => {
                    let values: Vec<f64> = values.iter().map(|v| v.value(&variables)).collect();
                    if values.iter().any(|v| !v.is_finite() || v.abs() > 1e5) {
                        return Err(format!("primitive {code} of a macro has impossible numbers"));
                    }
                    let (dark, area) = primitive(*code, &values, scale)?;
                    out = if dark { union(&out, &area) } else { subtract(&out, &area) };
                }
            }
        }
        Ok(out)
    }
}

impl Expr {
    /// Variables without a value are 0.
    fn value(&self, variables: &BTreeMap<u32, f64>) -> f64 {
        match self {
            Expr::Number(n) => *n,
            Expr::Variable(v) => variables.get(v).copied().unwrap_or(0.0),
            Expr::Binary(op, a, b) => {
                let (a, b) = (a.value(variables), b.value(variables));
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    'x' => a * b,
                    _ => a / b,
                }
            }
        }
    }
}

fn expression(text: &str) -> Result<Expr, String> {
    let chars: Vec<char> = text.chars().map(|c| if c == 'X' { 'x' } else { c }).collect();
    if chars.len() > MAX_LENGTH {
        return Err(format!("an expression of {} characters in a macro", chars.len()));
    }
    let mut at = 0;
    let e = sum(&chars, &mut at, 0).filter(|_| at == chars.len());
    e.ok_or_else(|| format!("`{text}` in a macro is no expression"))
}

fn sum(c: &[char], at: &mut usize, depth: usize) -> Option<Expr> {
    let mut left = product(c, at, depth)?;
    while let Some(op @ ('+' | '-')) = c.get(*at).copied() {
        *at += 1;
        left = Expr::Binary(op, Box::new(left), Box::new(product(c, at, depth)?));
    }
    Some(left)
}

fn product(c: &[char], at: &mut usize, depth: usize) -> Option<Expr> {
    let mut left = factor(c, at, depth)?;
    while let Some(op @ ('x' | '/')) = c.get(*at).copied() {
        *at += 1;
        left = Expr::Binary(op, Box::new(left), Box::new(factor(c, at, depth)?));
    }
    Some(left)
}

fn factor(c: &[char], at: &mut usize, depth: usize) -> Option<Expr> {
    if depth > MAX_DEPTH {
        return None;
    }
    match c.get(*at)? {
        '+' => {
            *at += 1;
            factor(c, at, depth + 1)
        }
        '-' => {
            *at += 1;
            Some(Expr::Binary('-', Box::new(Expr::Number(0.0)), Box::new(factor(c, at, depth + 1)?)))
        }
        '(' => {
            *at += 1;
            let e = sum(c, at, depth + 1)?;
            *at += 1;
            (c.get(*at - 1) == Some(&')')).then_some(e)
        }
        '$' => {
            *at += 1;
            Some(Expr::Variable(number(c, at)?.parse().ok()?))
        }
        _ => Some(Expr::Number(number(c, at)?.parse().ok()?)),
    }
}

fn number(c: &[char], at: &mut usize) -> Option<String> {
    let digits: String = c[*at..].iter().take_while(|c| c.is_ascii_digit() || **c == '.').collect();
    *at += digits.len();
    (!digits.is_empty()).then_some(digits)
}

/// Whether a primitive adds or removes, and its area.
fn primitive(code: u32, v: &[f64], scale: f64) -> Result<(bool, Vec<Polygon>), String> {
    let at = |i: usize| v.get(i).copied().unwrap_or(0.0);
    let mm = |i: usize| at(i) * scale;
    let need = |n: usize| if v.len() < n { Err(format!("primitive {code} of a macro needs {n} numbers, not {}", v.len())) } else { Ok(()) };
    let dark = at(0) != 0.0;
    let done = |area: Vec<Polygon>, rotation: usize| Ok((dark, mapped(&area, |p| turned(p, at(rotation)))));
    match code {
        1 => {
            need(4)?;
            done(disc((mm(2), mm(3)), mm(1)), 4)
        }
        2 | 20 => {
            need(6)?;
            done(line((mm(2), mm(3)), (mm(4), mm(5)), mm(1)), 6)
        }
        21 => {
            need(5)?;
            done(rect((mm(3), mm(4)), (mm(1), mm(2))), 5)
        }
        22 => {
            need(5)?;
            done(rect((mm(3) + mm(1) / 2.0, mm(4) + mm(2) / 2.0), (mm(1), mm(2))), 5)
        }
        4 => {
            let corners = at(1);
            need(2)?;
            if !(2.0..=20_000.0).contains(&corners) {
                return Err(format!("primitive 4 of a macro with {corners} corners"));
            }
            let n = corners as usize + 1;
            need(2 + 2 * n)?;
            done(filled((0..n).map(|i| (mm(2 + 2 * i), mm(3 + 2 * i))).collect())?, 2 + 2 * n)
        }
        5 => {
            need(5)?;
            if !(3.0..=12.0).contains(&at(1)) {
                return Err(format!("primitive 5 of a macro with {} corners", at(1)));
            }
            done(moved(&regular(at(1) as usize, mm(4), 0.0), (mm(2), mm(3))), 5)
        }
        6 => {
            need(8)?;
            let area = moire((mm(0), mm(1)), mm(2), mm(3), mm(4), at(5), mm(6), mm(7));
            Ok((true, mapped(&area, |p| turned(p, at(8)))))
        }
        7 => {
            need(5)?;
            let area = thermal((mm(0), mm(1)), mm(2), mm(3), mm(4));
            Ok((true, mapped(&area, |p| turned(p, at(5)))))
        }
        _ => Err(format!("primitive {code} of a macro is not known")),
    }
}

pub fn disc(centre: Point, diameter: f64) -> Vec<Polygon> {
    oval(centre, (diameter, diameter))
}

/// A rectangle whose short sides are half circles. It touches its box on all four sides, so that the box tells the
/// size that the file gives: tangents beside those places would make it larger by up to the tolerance, and two
/// pads as close as a factory can make them would come back closer.
/// Everything else of it lies outside the curve, by a quarter of the tolerance at most.
pub fn oval(centre: Point, (w, h): (f64, f64)) -> Vec<Polygon> {
    if w <= 0.0 || h <= 0.0 {
        return Vec::new();
    }
    let radius = w.min(h) / 2.0;
    let (ox, oy) = (w / 2.0 - radius, h / 2.0 - radius);
    let widest = 2.0 * (radius / (radius + TOLERANCE_MM / 4.0)).acos_();
    let steps = (FRAC_PI_2 / widest).ceil().max(1.0);
    let half = FRAC_PI_2 / steps / 2.0;
    let far = radius / half.cos_();
    let quarter = |(q, (sx, sy)): (usize, (f64, f64))| {
        (0..steps as usize).map(move |k| {
            let (s, c) = (FRAC_PI_2 * q as f64 + (2 * k + 1) as f64 * half).sin_cos_();
            (centre.0 + sx * ox + far * c, centre.1 + sy * oy + far * s)
        })
    };
    let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
    vec![corners.into_iter().enumerate().flat_map(quarter).collect::<Vec<Point>>().into()]
}

pub fn rect(centre: Point, size: (f64, f64)) -> Vec<Polygon> {
    if size.0 <= 0.0 || size.1 <= 0.0 { Vec::new() } else { vec![Shape::rect(centre, size, 0.0, 0.0).polygon(TOLERANCE_MM).into()] }
}

/// A line with square ends, which end at its two points.
fn line(a: Point, b: Point, width: f64) -> Vec<Polygon> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx.hypot_(dy);
    if length <= 0.0 || width <= 0.0 {
        return Vec::new();
    }
    let (nx, ny) = (-dy / length * width / 2.0, dx / length * width / 2.0);
    vec![vec![(a.0 - nx, a.1 - ny), (b.0 - nx, b.1 - ny), (b.0 + nx, b.1 + ny), (a.0 + nx, a.1 + ny)].into()]
}

/// A regular polygon around the origin, its first corner at the angle `rot`.
pub fn regular(corners: usize, diameter: f64, rot: f64) -> Vec<Polygon> {
    if diameter <= 0.0 {
        return Vec::new();
    }
    let corner = |i: usize| turned((diameter / 2.0, 0.0), rot + 360.0 * i as f64 / corners as f64);
    vec![(0..corners).map(corner).collect::<Vec<Point>>().into()]
}

#[allow(clippy::too_many_arguments)]
fn moire(centre: Point, outer: f64, ring: f64, gap: f64, rings: f64, hair: f64, length: f64) -> Vec<Polygon> {
    let mut out = union(&rect(centre, (length, hair)), &rect(centre, (hair, length)));
    let mut diameter = outer;
    for _ in 0..rings.clamp(0.0, 1000.0) as usize {
        if diameter <= 0.0 || ring <= 0.0 {
            break;
        }
        out = union(&out, &subtract(&disc(centre, diameter), &disc(centre, diameter - 2.0 * ring)));
        diameter -= 2.0 * (ring + gap);
    }
    out
}

fn thermal(centre: Point, outer: f64, inner: f64, gap: f64) -> Vec<Polygon> {
    let ring = subtract(&disc(centre, outer), &disc(centre, inner));
    let cross = union(&rect(centre, (2.0 * outer, gap)), &rect(centre, (gap, 2.0 * outer)));
    subtract(&ring, &cross)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_geom::area;

    fn value(text: &str) -> Option<f64> {
        let variables = BTreeMap::from([(1, 2.0), (2, 3.0), (10, 7.0)]);
        expression(text).ok().map(|e| e.value(&variables))
    }

    #[test]
    fn arithmetic() {
        assert_eq!(value("1.08239X$1"), Some(2.16478));
        assert_eq!(value("$1+$2x2"), Some(8.0));
        assert_eq!(value("($1+$2)x2"), Some(10.0));
        assert_eq!(value("-$1-$2/2"), Some(-3.5));
        assert_eq!(value("$10-$1-$2"), Some(2.0));
        assert_eq!(value("$2/2/2"), Some(0.75));
        assert_eq!(value("--1"), Some(1.0));
        assert_eq!(value("$99"), Some(0.0));
        for wrong in ["", "1+", "(1", "1)", "$", "1 1", "a", "1..2"] {
            assert_eq!(value(wrong), None, "{wrong}");
        }
        assert_eq!(value(&"(".repeat(100_000)), None);
        assert_eq!(value(&"-".repeat(100_000)), None);
    }

    fn drawn(blocks: &[&str], parameters: &[f64]) -> f64 {
        let blocks: Vec<String> = blocks.iter().map(|b| b.to_string()).collect();
        area(&Macro::parse(&blocks).unwrap().draw(parameters, 1.0).unwrap())
    }

    #[test]
    fn primitives() {
        use std::f64::consts::PI;
        let close = |a: f64, b: f64| assert!((a - b).abs() < 0.02 * b, "{a} {b}");
        close(drawn(&["1,1,2,5,5"], &[]), PI);
        close(drawn(&["04corners=2", "1,1,$1,5,5,30", "1,0,$1/2,5,5,30"], &[2.0]), PI * 0.75);
        close(drawn(&["20,1,1,0,0,3,4,0"], &[]), 5.0);
        close(drawn(&["21,1,3,2,0,0,45"], &[]), 6.0);
        close(drawn(&["22,1,3,2,1,1,45", "21,0,1,1,2.5,2,45"], &[]), 5.0);
        close(drawn(&["4,1,3,0,0,4,0,0,4,0,0,10"], &[]), 8.0);
        close(drawn(&["5,1,4,1,1,2,45"], &[]), 2.0);
        close(drawn(&["7,0,0,4,2,0.5,0"], &[]), PI * 3.0 - 4.0 * 0.5 * 1.0);
        close(drawn(&["$3=$1x$2", "21,1,$3,1,0,0,0"], &[2.0, 3.0]), 6.0);
        // Two rings and a cross through them.
        close(drawn(&["6,0,0,10,1,1,2,0.001,10,0"], &[]), PI * (25.0 - 16.0 + 9.0 - 4.0));
    }
}
