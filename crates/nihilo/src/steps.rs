//! The steps in which solids are put together, for whoever does it: in Markdown with a picture beside each, and as one page that holds all of
//! its pictures, to be sent to a telephone.

use crate::prints::File;
use crate::step_picture::{Picture, pictures};
use crate::words::Words;
use nihilo_solid::{Act, Assembled};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The page.
pub const PAGE: &str = "steps.html";
/// What the colours mean.
const COLOURS: [&str; 5] = [
    "Orange is what the step is about, grey is what is there already.",
    "Screws are blue and drawn before their holes, with a dashed line to where they go; those that come out again are red, with the line away from the hole.",
    "The arrow is the way by which something comes.",
    "What is in front of it is drawn as glass.",
    "Where a picture is drawn from near, the small one shows where that is.",
];

/// The pictures of all steps, by the name of the assembly.
pub struct Drawn(BTreeMap<String, Vec<Picture>>);

impl Drawn {
    /// Of these. The others are told in words alone.
    pub fn new(order: &[&Assembled]) -> Drawn {
        Drawn(order.iter().map(|a| (a.name.clone(), pictures(a))).collect())
    }

    /// `steps/Hub-3.png`
    fn name(a: &str, step: usize) -> String {
        format!("steps/{a}-{}.png", step + 1)
    }

    pub fn files(&self) -> Vec<File> {
        let of = |(a, all): (&String, &Vec<Picture>)| {
            all.iter().enumerate().map(|(i, p)| (Drawn::name(a, i), p.png.clone())).collect::<Vec<_>>()
        };
        self.0.iter().flat_map(of).collect()
    }

    /// `Drawn as glass: Cover.`
    fn glass(&self, a: &str, step: usize) -> String {
        match self.0.get(a).and_then(|all| all.get(step)).map(|p| &p.glass[..]) {
            None | Some([]) => String::new(),
            Some(some) => format!("Drawn as glass: {}.", some.join(", ")),
        }
    }

    /// Of one assembly, for a sheet that stands beside the directory of the pictures.
    pub fn list(&self, a: &Assembled) -> String {
        if !self.0.contains_key(&a.name) {
            return a.steps.iter().enumerate().map(|(i, s)| format!("{}. {}\n", i + 1, s.text)).collect();
        }
        let mut s = format!("{}\n\n", COLOURS.join(" "));
        for (i, step) in a.steps.iter().enumerate() {
            let _ = write!(s, "{}. {}\n\n   ![Step {}]({})\n", i + 1, step.text, i + 1, Drawn::name(&a.name, i));
            let glass = self.glass(&a.name, i);
            if !glass.is_empty() {
                let _ = write!(s, "\n   {glass}\n");
            }
            s.push('\n');
        }
        s
    }

    /// Of all of these, in this order, in one file. The last is what the others go into; what is `beside` goes into none of them.
    pub fn page(&self, title: &str, order: &[&Assembled], beside: &[&Assembled], words: &Words) -> String {
        const LOOKS: &str = "body{font:17px/1.45 system-ui,sans-serif;color:#1d1f22;background:#fff;max-width:900px;margin:0 auto;padding:12px}\
                             h1{font-size:1.5em}h2{font-size:1.25em;margin-top:2em;border-top:3px solid #f78f24;padding-top:.5em}\
                             figure{margin:1.4em 0}img{width:100%;height:auto;border:1px solid #d5d8dc;border-radius:6px}\
                             figcaption b{color:#b34d00;font-size:1.2em;margin-right:.4em}figcaption p{margin:.4em 0 0}small{color:#5a5f66;display:block}\
                             label{float:right}input{width:22px;height:22px}td,th{padding:2px 14px 2px 0;vertical-align:top;text-align:left;overflow-wrap:anywhere}td:first-child{white-space:nowrap}details p{margin:.8em 0}";
        let say = |s: &str| escaped(&words.say(s));
        let title = escaped(&words.fill("Putting {what} together", &[("what", &words.say(title))]));
        let mut s = format!(
            "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
             <title>{title}</title><style>{LOOKS}</style></head><body>\n<h1>{title}</h1>\n<p>{}</p>\n",
            words.lang,
            COLOURS.map(say).join(" ")
        );
        let all = [order, beside].concat();
        let screws = screws(&all);
        if !screws.is_empty() {
            let called = |name: &str| all.iter().find(|a| a.name == name).map_or(name.to_string(), |a| words.say(called(a, name)));
            // `Left leg 12 (2), 15 (2)`
            let listed = |steps: &[(String, usize, usize)]| {
                let one = |(i, (a, step, n)): (usize, &(String, usize, usize))| {
                    let again = i > 0 && steps[i - 1].0 == *a;
                    let between = if i == 0 {
                        ""
                    } else if again {
                        ", "
                    } else {
                        "; "
                    };
                    let name = if again { String::new() } else { format!("{} ", called(a)) };
                    format!("{between}{name}{step} ({n})")
                };
                escaped(&steps.iter().enumerate().map(one).collect::<String>())
            };
            let row = |x: &Screw| {
                let (size, head) = screw(&x.what);
                let what = if head.is_empty() { words.say(size) } else { format!("{}, {}", sized(size), words.say(head)) };
                let out = if x.out.is_empty() { String::new() } else { format!("<br>{}: {}", say("Out again in"), listed(&x.out)) };
                let steps = format!("{}: {}", say("In steps, and how many there"), listed(&x.steps));
                format!("<p><b>{}</b> \u{2013} {}<br>{steps}{out}</p>", x.pieces, escaped(&what))
            };
            let rows: String = screws.iter().map(row).collect();
            let _ = writeln!(s, "<details><summary>{}</summary>{rows}</details>", say("All screws"));
        }
        for (i, a) in all.iter().enumerate() {
            if i == order.len() {
                words.at("steps");
                let _ = writeln!(s, "<h1>{}</h1>", say("Put together apart: no moving part of the machine has it"));
            }
            words.at(called(a, &a.name));
            let _ = writeln!(s, "<h2>{}</h2>", say(called(a, &a.name)));
            let rows: String = takes(a)
                .iter()
                .map(|(what, n, how)| {
                    let what = match screw(what) {
                        (_, "") => say(called(a, what)),
                        (size, head) => escaped(&words.fill("screw {size}, {head}", &[("size", &sized(size)), ("head", &words.say(head))])),
                    };
                    format!("<tr><td>{n}</td><td>{what}</td><td>{}</td></tr>", say(how))
                })
                .collect();
            let _ = writeln!(s, "<details><summary>{}</summary><table>{rows}</table></details>", say("What it takes"));
            let mut i = 0;
            while i < a.steps.len() {
                // What hands do right away to what has just come has the same picture.
                words.at(&format!("{} {}", called(a, &a.name), i + 1));
                let about = |s: &nihilo_solid::Done| if s.act == Act::Hands { s.at.clone() } else { vec![s.name.clone()] };
                let subject = about(&a.steps[i]);
                let more = a.steps[i + 1..]
                    .iter()
                    .take_while(|s| s.act == Act::Hands && s.at == subject && !matches!(a.steps[i].act, Act::Screws { .. }));
                let last = i + more.count();
                let picture = self.0.get(&a.name).and_then(|all| all.get(i));
                let drawn = picture.map_or(String::new(), |p| {
                    let data = nihilo_ir::base64::encode(&p.png);
                    format!("<img loading=\"lazy\" alt=\"{}\" src=\"data:image/png;base64,{data}\">", i + 1)
                });
                let numbers = if last > i { format!("{}\u{2013}{}", i + 1, last + 1) } else { (i + 1).to_string() };
                let mut told: Vec<String> = a.steps[i..=last].iter().map(|s| escaped(&sentence(a, s, i == 0, words))).collect();
                let first = told.remove(0);
                let told: String = told.iter().map(|t| format!("<p>{t}</p>")).collect();
                let glass: Vec<&str> =
                    picture.map_or(Vec::new(), |p| p.glass.iter().map(|g| a.solid_of.get(g).map_or("a screw", String::as_str)).collect());
                let glass = if glass.is_empty() {
                    String::new()
                } else {
                    format!("<small>{}</small>", escaped(&words.fill("Drawn as glass: {parts}.", &[("parts", &names(a, &glass, words))])))
                };
                let _ = writeln!(
                    s,
                    "<figure>{drawn}<figcaption><label><input type=\"checkbox\" aria-label=\"{}\"></label><b>{numbers}</b>{first}{told}{glass}</figcaption></figure>",
                    say("done")
                );
                i = last + 1;
            }
        }
        s + "</body></html>\n"
    }
}

/// What to have at hand for this one alone: what was put together before is one piece of it.
fn takes(a: &Assembled) -> Vec<(&str, usize, &'static str)> {
    let mut out: Vec<(&str, usize, &str)> = Vec::new();
    for s in &a.steps {
        let (what, n, how) = match &s.act {
            Act::Put(p) => match &p.stock {
                Some(stock) => (&**stock, p.places, "buy"),
                None if a.within.contains(&p.what) => (&*p.what, p.places, "put together before"),
                None => (&*p.what, p.places, "make"),
            },
            Act::Screws { order, n, .. } => (&**order, *n, "buy"),
            Act::Out { .. } | Act::Hands => continue,
        };
        match out.iter_mut().find(|x| x.0 == what) {
            Some(x) => x.1 += n,
            None => out.push((what, n, how)),
        }
    }
    out
}

/// What people call a solid or an assembly, else its name.
fn called<'a>(a: &'a Assembled, name: &'a str) -> &'a str {
    a.called.get(name).map_or(name, String::as_str)
}

/// Each once.
fn names<S: AsRef<str>>(a: &Assembled, all: &[S], words: &Words) -> String {
    let mut out: Vec<String> = Vec::new();
    for n in all {
        let n = words.say(called(a, n.as_ref()));
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out.join(&words.say(", "))
}

/// `screw M3 x 10 ISO 7380-1 8.8`: its size and what its head looks like. No head if it is none of ours.
fn screw(order: &str) -> (&str, &'static str) {
    const HEADS: [(&str, &str); 5] = [
        (" ISO 4762 ", "cylinder head"),
        (" ISO 7380-1 ", "low round head"),
        (" ISO 10642 ", "countersunk head"),
        (" for plastic, countersunk", "for plastic, countersunk head"),
        (" for plastic", "for plastic, pan head"),
    ];
    let own = || {
        let rest = order.strip_prefix("screw ")?;
        HEADS.iter().find_map(|(mark, head)| Some((rest.split_once(mark)?.0, *head)))
    };
    own().unwrap_or((order, ""))
}

/// `M2 x 12` also of a screw that cuts its own thread, as shops call it.
fn sized(size: &str) -> String {
    let wide = size.split(' ').next().and_then(|w| w.parse::<f64>().ok());
    let known = wide.is_some_and(|w| nihilo_ir::solid::THREADS.iter().any(|t| t.wide_mm == w));
    if known { format!("M{size}") } else { size.into() }
}

/// For hands: what to do, without the axes, for the arrow shows the way.
fn sentence(a: &Assembled, step: &nihilo_solid::Done, first: bool, words: &Words) -> String {
    let some = |one: &str, many: &str, n: usize, with: &[(&str, &str)]| {
        let n_ = n.to_string();
        let with: Vec<(&str, &str)> = with.iter().copied().chain([("n", &*n_)]).collect();
        words.fill(if n == 1 { one } else { many }, &with)
    };
    let kind = |order: &str| words.say(screw(order).1);
    match &step.act {
        Act::Hands => words.tell(&step.text),
        Act::Screws { order, size, n, part, into, deep_mm } => {
            let with = [("size", &*sized(size)), ("head", &*kind(order)), ("part", &*names(a, &[part], words))];
            let mut out =
                some("Turn in 1 screw {size}, {head}, through: {part}.", "Turn in {n} screws {size}, {head}, through: {part}.", *n, &with);
            // Into a nut or another thing that is no solid of the source nothing is said.
            if !into.is_empty() {
                let (deep, into) = (format!("{deep_mm:.1}"), names(a, into, words));
                out += " ";
                out += &words.fill("Their thread holds {deep} mm deep in: {parts}.", &[("deep", &deep), ("parts", &into)]);
            }
            out
        }
        Act::Out { order, size, n, part } => {
            let with = [("size", &*sized(size)), ("head", &*kind(order)), ("part", &*names(a, &[part], words))];
            some("Take 1 screw {size}, {head}, out again: {part}.", "Take {n} screws {size}, {head}, out again: {part}.", *n, &with)
        }
        Act::Put(p) => {
            use nihilo_ir::assembly::Fast;
            let what = words.say(called(a, &p.what));
            let with = [("what", &*what)];
            if first {
                return some("Begin with: {what}.", "Begin with {n} of: {what}.", p.places, &with);
            }
            let pressed = matches!(p.fast, Fast::Pressed { .. });
            let mut out = vec![match (&p.screw, p.fast) {
                (Some(order), _) => {
                    let (size, head) = screw(order);
                    if head.is_empty() {
                        return some("Turn in: {what}.", "Turn in {n} of: {what}.", p.places, &with);
                    }
                    let with = [("size", &*sized(size)), ("head", &*kind(order))];
                    some("Turn in 1 screw {size}, {head}.", "Turn in {n} screws {size}, {head}.", p.places, &with)
                }
                (None, Fast::Loose) => some("Put in place: {what}.", "Put {n} in place: {what}.", p.places, &with),
                (None, Fast::Glued) => some("Glue in place: {what}.", "Glue {n} in place: {what}.", p.places, &with),
                (None, Fast::Pressed { .. }) => some("Press in place: {what}.", "Press {n} in place: {what}.", p.places, &with),
            }];
            if p.tilted {
                out.push(words.say("Tilt it in: how it gets there nobody has looked at, only that it fits in its place."));
            }
            if let Some(degrees) = p.swung {
                let degrees = degrees.abs().to_string();
                out.push(words.fill("Bring it in turned by {degrees} degrees and swing it back into its place.", &[("degrees", &degrees)]));
            }
            if let Some(mm) = p.last_mm {
                let text = "Its way has a corner, and the picture shows only what is behind it, the last {mm} mm: bring it in from the side first.";
                out.push(words.fill(text, &[("mm", &mm.to_string())]));
            }
            match &p.rests {
                Some(at) if !at.is_empty() => out.push(words.fill("It stops at: {parts}.", &[("parts", &names(a, at, words))])),
                None if p.device => {}
                None if p.through || p.screwed && !pressed => {
                    out.push(words.say("Nothing stops it: line up the holes, and hold it until the screws are in."))
                }
                None if pressed => {
                    out.push(words.say("Nothing stops it: press it until it sits as the next pictures show it."));
                }
                None => out.push(words.say("Nothing stops it: put it where the picture shows it.")),
                Some(_) => {}
            }
            out.join(" ")
        }
    }
}

/// Screws of one kind in all that is put together.
struct Screw {
    pieces: usize,
    what: String,
    /// The assembly, its step, and how many it takes there.
    steps: Vec<(String, usize, usize)>,
    out: Vec<(String, usize, usize)>,
}

/// `Hub 3 (4), Hub 5 (2)`
fn listed(steps: &[(String, usize, usize)]) -> String {
    steps.iter().map(|(name, step, n)| format!("{name} {step} ({n})")).collect::<Vec<_>>().join(", ")
}

/// By what to order, as they come. Those of an assembly that goes in twice count twice, and what comes out again was bought as well.
fn screws(order: &[&Assembled]) -> Vec<Screw> {
    let mut times: BTreeMap<&str, usize> = BTreeMap::new();
    for a in order.iter().rev() {
        // Whatever goes into nothing is made once.
        let n = *times.entry(&a.name).or_insert(1);
        for s in &a.steps {
            if let Act::Put(p) = &s.act {
                *times.entry(&p.what).or_default() += n * p.places;
            }
        }
    }
    let mut out: Vec<Screw> = Vec::new();
    for a in order {
        let times = times.get(a.name.as_str()).copied().unwrap_or(1);
        for (i, s) in a.steps.iter().enumerate() {
            let (what, n) = match &s.act {
                Act::Screws { order, n, .. } | Act::Out { order, n, .. } => (order, *n),
                Act::Put(p) => match &p.screw {
                    Some(order) => (order, p.places),
                    None => continue,
                },
                Act::Hands => continue,
            };
            let at = out.iter().position(|x| x.what == *what).unwrap_or_else(|| {
                out.push(Screw { pieces: 0, what: what.clone(), steps: Vec::new(), out: Vec::new() });
                out.len() - 1
            });
            let step = (a.name.clone(), i + 1, n * times);
            if matches!(s.act, Act::Out { .. }) {
                out[at].out.push(step);
            } else {
                out[at].pieces += step.2;
                out[at].steps.push(step);
            }
        }
    }
    out.sort_by(|a, b| a.what.cmp(&b.what));
    out
}

/// In Markdown, with its title. Nothing without screws.
pub fn screw_table(order: &[&Assembled]) -> String {
    let all = screws(order);
    if all.is_empty() {
        return String::new();
    }
    let mut s = "\n## Screws\n\nIn which steps, and how many in each. What comes out again is counted among the pieces.\n\n| Pieces | What | In steps | Out again in |\n| ---: | --- | --- | --- |\n".to_string();
    all.iter().for_each(|x| s += &format!("| {} | {} | {} | {} |\n", x.pieces, x.what, listed(&x.steps), listed(&x.out)));
    s
}

/// The page, its words and all pictures, by name; with a table also the page in its language. `title` is what is put together. Nothing if
/// nothing is.
pub fn files(drawn: &Drawn, title: &str, order: &[&Assembled], other: Option<&Words>) -> Vec<File> {
    if order.is_empty() {
        return Vec::new();
    }
    let english = Words::english();
    let mut out = pages(drawn, title, order, &[], &english, other);
    out.push(("words.csv".into(), other.unwrap_or(&english).csv().into_bytes()));
    out
}

/// The same without the words, where another page has some as well.
/// `beside` is put together as well and does not go into the last of `order`.
pub fn pages(drawn: &Drawn, title: &str, order: &[&Assembled], beside: &[&Assembled], english: &Words, other: Option<&Words>) -> Vec<File> {
    if order.is_empty() && beside.is_empty() {
        return Vec::new();
    }
    let mut out = drawn.files();
    out.push((PAGE.to_string(), drawn.page(title, order, beside, english).into_bytes()));
    if let Some(words) = other {
        out.push((format!("steps.{}.html", words.lang), drawn.page(title, order, beside, words).into_bytes()));
    }
    out
}

/// Those that go into one of `whole`, and it, each after what goes into it.
pub fn order<'a>(together: &'a [Assembled], whole: &[&str]) -> Vec<&'a Assembled> {
    let mut wanted: Vec<&str> = whole.to_vec();
    let mut i = 0;
    while i < wanted.len() {
        if let Some(a) = together.iter().find(|a| a.name == wanted[i]) {
            let more: Vec<&str> = a.within.iter().map(String::as_str).filter(|w| !wanted.contains(w)).collect();
            wanted.extend(more);
        }
        i += 1;
    }
    together.iter().filter(|a| wanted.contains(&a.name.as_str())).collect()
}

pub fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screws_are_called_as_in_shops() {
        assert_eq!(["2 x 12", "M3 x 6", "2.2 x 6.5"].map(sized), ["M2 x 12", "M3 x 6", "2.2 x 6.5"]);
        assert_eq!(screw("screw 2 x 3 for plastic, countersunk"), ("2 x 3", "for plastic, countersunk head"));
        assert_eq!(screw("a magnet"), ("a magnet", ""));
    }

    /// Counted by hand: a pair of legs with 2 screws each, of which one comes out and is not put back, and a solid that is a screw.
    #[test]
    fn all_screws_are_counted_with_their_steps() {
        let source = r#"
solid Plate { material "PLA"; box all 40mm x 20mm x 10mm; hole a 3.3mm in all.top depth 9mm at -12mm 0mm; hole b 3.3mm in all.top depth 9mm at 12mm 0mm }
solid Cap { material "PLA"; box all 40mm x 20mm x 3mm; hole a 4.5mm in all.top through at -12mm 0mm; hole b 4.5mm in all.top through at 12mm 0mm }
solid Peg { bought "screw 2 x 5" 0.1g; cylinder all 2mm x 5mm }
assembly Leg { put Plate; put Cap at 0mm 0mm 10mm; screws a "M4" 10mm in Cap.a; screws b "M4" 10mm in Cap.b }
assembly Pair { put Leg as left; put Leg as right at 50mm 0mm 0mm glued; out left.a; put Peg at 0mm 30mm 0mm, 0mm 35mm 0mm glued }
device Lamp { net V 3.3V; net GND ground; V -- r: Res(1k) -- GND }
"#;
        let mut project = nihilo_lang::Project::detached();
        project.overlay.insert("hw/main.nhl".into(), source.into());
        let c = nihilo_lang::compile(&project);
        assert!(!c.diags.has_errors(), "{:#?}", c.diags.0);
        let solids: Vec<_> = c.solids.iter().map(|s| (s, nihilo_solid::build(s).unwrap())).collect();
        let all = nihilo_solid::assemble(&c.assemblies, &solids.iter().map(|(a, b)| (*a, b)).collect::<Vec<_>>(), Vec::new()).0;
        let order = order(&all, &["Pair"]);
        let table = screw_table(&order);
        let rows: Vec<&str> = table.lines().filter(|l| l.contains("| screw")).collect();
        assert_eq!(rows, ["| 2 | screw 2 x 5 | Pair 4 (2) |  |", "| 4 | screw M4 x 10 ISO 4762 8.8 | Leg 3 (2), Leg 4 (2) | Pair 3 (1) |"]);
        // The legs are there already, and nobody takes their parts again.
        let screw_ = "screw M4 x 10 ISO 4762 8.8";
        assert_eq!(takes(order[0]), [("Plate", 1, "make"), ("Cap", 1, "make"), (screw_, 2, "buy")]);
        assert_eq!(takes(order[1]), [("Leg", 2, "put together before"), ("screw 2 x 5", 2, "buy")]);
        let told = |step: usize| sentence(order[1], &order[1].steps[step], false, &Words::english());
        assert_eq!(told(3), "Turn in 2 of: Peg.");
        // As many as are bought.
        for (what, n) in &order.last().unwrap().bought {
            assert!(table.contains(&format!("| {n} | {what} |")), "{what} {n}: {table}");
        }
    }

    /// What is pressed in is held for screws only if they come next; an insert goes to its depth, and a solid that is a screw is turned.
    #[test]
    fn what_is_pressed_is_told_by_what_holds_it() {
        let source = r#"
solid Base { material "PLA"; box all 40mm x 20mm x 10mm; hole seat 4mm in all.top depth 9mm at -12mm 0mm; hole pin 1.7mm in all.top depth 8mm at 12mm 0mm }
solid Nut { bought "a nut" 1g; cylinder all 4mm x 5mm; cut cylinder bore 2.5mm x 5mm }
solid Lid { material "PLA"; box all 40mm x 20mm x 3mm; hole a 3.4mm in all.top through at -12mm 0mm; hole pin 2mm in all.top through at 12mm 0mm }
solid Peg { bought "screw 2.2 x 6.5 for plastic, countersunk" 0.1g; cylinder all 1.7mm x 6mm }
assembly Box {
    put Base
    put Nut at -12mm 0mm 5mm pressed 0.1mm
    put Lid at 0mm 0mm 10.5mm pressed 0.1mm
    do "Hold it."
    screws a "M3" 8mm in Lid.a
    put Peg at 12mm 0mm 7mm pressed 0.1mm
}
device Lamp { net V 3.3V; net GND ground; V -- r: Res(1k) -- GND }
"#;
        let mut project = nihilo_lang::Project::detached();
        project.overlay.insert("hw/main.nhl".into(), source.into());
        let c = nihilo_lang::compile(&project);
        assert!(!c.diags.has_errors(), "{:#?}", c.diags.0);
        let solids: Vec<_> = c.solids.iter().map(|s| (s, nihilo_solid::build(s).unwrap())).collect();
        let a = nihilo_solid::assemble(&c.assemblies, &solids.iter().map(|(a, b)| (*a, b)).collect::<Vec<_>>(), Vec::new()).0.remove(0);
        let told = |step: usize| sentence(&a, &a.steps[step], step == 0, &Words::english());
        assert_eq!(told(1), "Press in place: Nut. Nothing stops it: press it until it sits as the next pictures show it.");
        assert_eq!(told(2), "Press in place: Lid. Nothing stops it: line up the holes, and hold it until the screws are in.");
        assert!(told(5).starts_with("Turn in 1 screw 2.2 x 6.5, for plastic, countersunk head."), "{}", told(5));
    }
}
