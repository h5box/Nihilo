//! The limits of a part as somebody read them who had not seen the package. A limit that is ten
//! times too large passes every test of a device that is right: only a second reading finds it.

use super::{TESTS, chosen, plain, registry, root};
use nihilo_ir::{PartDef, Quantity, Range, Unit, format_si};
use nihilo_lang::{PackageInfo, PartInfo, Project, describe};
use std::collections::BTreeSet;

const HEAD: &str = "part,what,pin,low,high,page";

/// Of how many products of a catalog the limits have to be read.
const SAMPLE: usize = 5;

#[derive(Clone, Debug, PartialEq)]
struct Limit {
    what: &'static str,
    /// Empty for a limit of the whole part.
    pin: String,
    range: Range,
    unit: Unit,
}

/// Everything about the part that may not be exceeded.
fn limits(def: &PartDef) -> Vec<Limit> {
    let up_to = |max: f64| Range { min: f64::NEG_INFINITY, max };
    let mut out = Vec::new();
    for p in &def.pins {
        let of_pin = [
            ("absolute", p.absolute, Unit::Volt),
            ("over-supply", p.absolute_over_supply.map(up_to), Unit::Volt),
            ("operating", p.operating, Unit::Volt),
            ("max", p.max_amps.map(up_to), Unit::Ampere),
        ];
        out.extend(of_pin.into_iter().filter_map(|(what, r, unit)| Some(Limit { what, pin: p.name.clone(), range: r?, unit })));
    }
    let r = &def.ratings;
    let of_part = [
        ("amps", r.amps.map(up_to), Unit::Ampere),
        ("peak-amps", r.peak_amps.map(up_to), Unit::Ampere),
        ("volts", r.volts.map(up_to), Unit::Volt),
        ("watts", r.watts.map(up_to), Unit::Watt),
        ("theta-ja", r.theta_ja.map(up_to), Unit::CelsiusPerWatt),
        ("junction", r.junction_c, Unit::Celsius),
        ("ambient", r.ambient_c, Unit::Celsius),
        ("esd-hbm", r.esd_hbm_volts.map(up_to), Unit::Volt),
        ("esd-contact", r.esd_contact_volts.map(up_to), Unit::Volt),
        ("esd-bus", r.esd_bus_volts.map(up_to), Unit::Volt),
        ("standoff", r.standoff_volts.map(up_to), Unit::Volt),
        ("gate", r.gate_volts.map(up_to), Unit::Volt),
    ];
    out.extend(of_part.into_iter().filter_map(|(what, r, unit)| Some(Limit { what, pin: String::new(), range: r?, unit })));
    out
}

const PIN_WORDS: &[&str] = &["absolute", "over-supply", "operating", "max"];
const PART_WORDS: &[&str] =
    &["amps", "peak-amps", "volts", "watts", "theta-ja", "junction", "ambient", "esd-hbm", "esd-contact", "esd-bus", "standoff", "gate"];

fn same(a: f64, b: f64) -> bool {
    // Without the first question every number would be as large as infinity.
    a == b || (a.is_finite() && b.is_finite() && (a - b).abs() <= 1e-9 * a.abs().max(b.abs()))
}

fn end(v: f64, unit: Unit) -> String {
    if v.is_finite() { format_si(v, unit) } else { "no limit".into() }
}

/// What the package calls one product: the part itself, or a row of its catalog.
struct Product<'a> {
    /// The order number; empty for a part without a catalog.
    number: &'a str,
    def: &'a PartDef,
}

fn products(p: &PartInfo) -> Vec<Product<'_>> {
    if p.rows.is_empty() {
        return vec![Product { number: "", def: &p.def }];
    }
    p.rows.iter().enumerate().map(|(i, (_, s))| Product { number: &s.mpn, def: p.variants.get(i).unwrap_or(&p.def) }).collect()
}

/// `VIN`, `PA0 PA1`, `PA*`.
fn names(field: &str, pin: &str) -> bool {
    field.split_whitespace().any(|w| match w.strip_suffix('*') {
        Some(start) => plain(pin).starts_with(&plain(start)),
        None => plain(w) == plain(pin),
    })
}

/// What the comparison tells.
#[derive(Default)]
pub struct Told {
    /// The two readers have different numbers, or the table cannot be read.
    pub wrong: Vec<String>,
    /// Only one of the two has a number.
    pub gaps: Vec<String>,
}

pub fn compare(info: &PackageInfo, table: &str) -> Told {
    let mut lines = table.lines().enumerate().filter(|(_, l)| !l.trim().is_empty() && !l.starts_with('#'));
    let head = lines.next().map_or("", |(_, l)| l.trim());
    if head != HEAD {
        return Told { wrong: vec![format!("limits.csv begins with `{head}` instead of `{HEAD}`")], ..Told::default() };
    }
    let parts: Vec<(&PartInfo, Vec<Product>)> = info.parts.iter().filter(|p| !p.def.is_virtual()).map(|p| (p, products(p))).collect();
    let (mut out, mut gaps) = (Vec::new(), Vec::new());
    // Part, product, word and pin of what has been read.
    let mut read: BTreeSet<(usize, usize, &str, String)> = BTreeSet::new();
    let mut sampled: BTreeSet<(usize, usize)> = BTreeSet::new();
    for (i, line) in lines {
        let at = format!("limits.csv:{}", i + 1);
        // An order number may have a comma: `"BAV99,215",amps,..`.
        let (first, rest) = match line.strip_prefix('"').and_then(|l| l.split_once("\",")) {
            Some((quoted, rest)) => (Some(quoted), rest),
            None => (None, line),
        };
        let fields: Vec<&str> = first.into_iter().chain(rest.split(',').map(str::trim)).collect();
        let [part, what, pin, low, high, page] = fields[..] else {
            out.push(format!("{at}: `{line}` does not have the {} fields of `{HEAD}`", HEAD.split(',').count()));
            continue;
        };
        if page.is_empty() {
            out.push(format!("{at}: no page; `-` for what the document does not say"));
        }
        let mut of: Vec<(usize, usize)> = Vec::new();
        for (n, (p, all)) in parts.iter().enumerate() {
            of.extend(all.iter().enumerate().filter(|(_, x)| p.def.name == part || x.number == part).map(|(k, _)| (n, k)));
            sampled.extend(all.iter().enumerate().filter(|(_, x)| x.number == part).map(|(k, _)| (n, k)));
        }
        if of.is_empty() {
            out.push(format!("{at}: `{part}` is neither a part of this package nor a number of a catalog"));
            continue;
        }
        let of_pin = PIN_WORDS.contains(&what);
        if !of_pin && !PART_WORDS.contains(&what) {
            out.push(format!("{at}: `{what}` is not one of {} {}", PIN_WORDS.join(" "), PART_WORDS.join(" ")));
            continue;
        }
        if of_pin == pin.is_empty() {
            out.push(format!("{at}: {what} is a limit of {}", if of_pin { "a pin: which one?" } else { "the whole part, not of a pin" }));
            continue;
        }
        let number = |text: &str, open: f64| match text {
            "" | "-" => Ok((open, None)),
            _ => Quantity::parse(text).map(|q| (q.value, Some(q.unit))),
        };
        let (min, max) = match (number(low, f64::NEG_INFINITY), number(high, f64::INFINITY)) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(e), _) | (_, Err(e)) => {
                out.push(format!("{at}: {e}"));
                continue;
            }
        };
        let silent = low.is_empty() && high.is_empty();
        // What holds for a whole catalog is told once, not for each of its rows.
        let mut told: BTreeSet<String> = BTreeSet::new();
        let mut open: BTreeSet<String> = BTreeSet::new();
        for (n, k) in of {
            let (info, all) = &parts[n];
            let def = all[k].def;
            let name = if all[k].number == part { part } else { info.def.name.as_str() };
            let pins: Vec<&str> =
                if of_pin { def.pins.iter().map(|p| p.name.as_str()).filter(|p| names(pin, p)).collect() } else { vec![""] };
            if pins.is_empty() {
                told.insert(format!("{name} has no pin {pin}"));
            }
            let own = limits(def);
            for pin in pins {
                read.insert((n, k, what, pin.to_string()));
                let whose = if pin.is_empty() { format!("{what} of {name}") } else { format!("{what} of {name}.{pin}") };
                match own.iter().find(|l| l.what == what && l.pin == pin) {
                    _ if silent => {}
                    None => {
                        open.insert(format!("{whose} is {low}..{high}, but the package does not say it"));
                    }
                    Some(l) if [min.1, max.1].into_iter().flatten().any(|u| u != l.unit) => {
                        told.insert(format!("{whose} is measured in another unit, such as {}", end(l.range.max, l.unit)));
                    }
                    // An end with `-` is one that the document does not say.
                    Some(l) if (low != "-" && !same(l.range.min, min.0)) || (high != "-" && !same(l.range.max, max.0)) => {
                        let show = |a: f64, b: f64| format!("{} to {}", end(a, l.unit), end(b, l.unit));
                        // An end that is empty here or there is no other number.
                        let differs = |a: f64, b: f64| a.is_finite() && b.is_finite() && !same(a, b);
                        let numbers = differs(l.range.min, min.0) || differs(l.range.max, max.0);
                        let text = format!("{whose} is {}, but the package says {}", show(min.0, max.0), show(l.range.min, l.range.max));
                        if numbers {
                            told.insert(text)
                        } else {
                            open.insert(text)
                        };
                    }
                    Some(_) => {}
                }
            }
        }
        out.extend(told.into_iter().map(|t| format!("{at}: {t}")));
        gaps.extend(open.into_iter().map(|t| format!("{at}: {t}")));
    }

    for (n, (p, all)) in parts.iter().enumerate() {
        let of_this: Vec<usize> = sampled.iter().filter(|(part, _)| *part == n).map(|(_, k)| *k).collect();
        let wanted = if p.variants.is_empty() { 0 } else { SAMPLE.min(all.len()) };
        if of_this.len() < wanted {
            gaps.push(format!("limits.csv has {} products of {}, {wanted} have to be read", of_this.len(), p.def.name));
        }
        let mut missing = BTreeSet::new();
        for k in if of_this.is_empty() { vec![0] } else { of_this } {
            let name = if all[k].number.is_empty() || p.variants.is_empty() { &p.def.name } else { all[k].number };
            for l in limits(all[k].def).into_iter().filter(|l| !read.contains(&(n, k, l.what, l.pin.clone()))) {
                missing.insert(format!(
                    "limits.csv does not have {} of {name}{}{}",
                    l.what,
                    if l.pin.is_empty() { "" } else { "." },
                    l.pin
                ));
            }
        }
        gaps.extend(missing);
    }
    Told { wrong: out, gaps }
}

/// Packages whose table was written before a number that only one reader has was a finding.
/// Nothing is added to this list; whoever fills the gaps of a package takes it out.
const OPEN: &str = include_str!("open.txt");

#[test]
fn two_readers_agree_about_the_limits() {
    let project = Project { registry: registry(), ..Project::detached() };
    let (mut wrong, mut once, mut open) = (Vec::new(), Vec::new(), Vec::new());
    for path in chosen(&project.registry) {
        let info = describe(&project, &path).unwrap_or_else(|d| panic!("{path}: {:#?}", d.0));
        match std::fs::read_to_string(root().join(&path).join(TESTS).join("limits.csv")) {
            Ok(table) => {
                let told = compare(&info, &table);
                wrong.extend(told.wrong.iter().map(|f| format!("{path}: {f}")));
                match (OPEN.lines().any(|l| l == path), told.gaps.len()) {
                    (true, 0) => wrong.push(format!("{path}: its limits have no gaps any more, take it out of open.txt")),
                    (true, n) => open.push(format!("{path} ({n})")),
                    (false, _) => wrong.extend(told.gaps.iter().map(|f| format!("{path}: {f}"))),
                }
            }
            Err(_) if info.parts.iter().any(|p| !limits(&p.def).is_empty()) => once.push(path),
            Err(_) => {}
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    println!("limits read once only: {}", once.join(" "));
    println!("limits with gaps: {}", open.join(" "));
}

#[test]
fn what_the_two_readers_can_differ_in() {
    let project = Project { registry: registry(), ..Project::detached() };
    let info = describe(&project, "power/ap2112k").unwrap();
    // Written from the package itself: here the comparison is on trial, not the package.
    let mut good = format!("{HEAD}\n");
    for l in limits(&info.parts[0].def) {
        let show = |v: f64| if v.is_finite() { format!("{v}{}", l.unit.symbol()) } else { String::new() };
        good += &format!("Ap2112k33,{},{},{},{},4\n", l.what, l.pin, show(l.range.min), show(l.range.max));
    }
    // All that is told, contradictions first.
    let all = |table: &str| {
        let told = compare(&info, table);
        (told.wrong, told.gaps)
    };
    let silent = || (Vec::<String>::new(), Vec::<String>::new());
    assert_eq!(all(&good), silent());
    let line = |start: &str| good.lines().find(|l| l.starts_with(start)).unwrap_or_else(|| panic!("no {start} in {good}")).to_string();
    let (vin, amps) = (line("Ap2112k33,absolute,VIN"), line("Ap2112k33,amps"));
    let high = vin.split(',').nth(4).unwrap();
    for (from, to, told) in [
        (&vin, vin.replace(high, "65V"), "but the package says"),
        (&vin, vin.replace("VIN", "VX"), "has no pin VX"),
        (&amps, amps.replace("amps", "ampere"), "`ampere` is not one of"),
        (&amps, amps.replace("Ap2112k33", "Ap2112k18"), "neither a part of this package"),
        (&amps, amps.replace('A', "V").replace("Vp2112k33", "Ap2112k33"), "another unit"),
        (&amps, amps.replace(",4", ","), "no page"),
    ] {
        let (wrong, _) = all(&good.replace(from.as_str(), &to));
        assert!(wrong.iter().any(|f| f.contains(told)), "{to}: {wrong:?}");
    }
    // What only one of the two has is a gap and no contradiction.
    let volts = "Ap2112k33,volts,,,40V,4";
    for (table, told) in [
        (good.replace(vin.as_str(), ""), "does not have absolute of Ap2112k33.VIN"),
        (good.replace(vin.as_str(), &vin.replace(high, "")), "but the package says"),
        (format!("{good}{volts}\n"), "but the package does not say it"),
    ] {
        let (wrong, gaps) = all(&table);
        assert!(wrong.is_empty() && gaps.len() == 1 && gaps[0].contains(told), "{told}: {wrong:?} {gaps:?}");
    }
    // An end that the table says is not in the document, and a number that was looked for in vain.
    assert_eq!(all(&good.replace(vin.as_str(), &vin.replace(high, "-"))), silent());
    assert_eq!(all(&good.replace(amps.as_str(), "Ap2112k33,amps,,,,-")), silent());
}
