//! The steps in which solids are put together, for whoever does it: in Markdown with a picture beside each, and as one page that holds all of
//! its pictures, to be sent to a telephone.

use crate::prints::File;
use crate::step_picture::{Picture, pictures};
use nihilo_solid::Assembled;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The page.
pub const PAGE: &str = "steps.html";
/// What the colours mean.
const COLOURS: &str = "Orange is what the step is about, grey is what is there already. Screws are blue and drawn before their holes, with a \
                       dashed line to where they go. The arrow is the way by which something comes. What is in front of it is drawn as glass. Where a picture is \
                       drawn from near, the small one shows where that is.";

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
        let mut s = format!("{COLOURS}\n\n");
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

    /// Of all of these, in this order, with nothing beside it.
    pub fn page(&self, title: &str, order: &[&Assembled]) -> String {
        const LOOKS: &str = "body{font:17px/1.45 system-ui,sans-serif;color:#1d1f22;background:#fff;max-width:900px;margin:0 auto;padding:12px}\
                             h1{font-size:1.5em}h2{font-size:1.25em;margin-top:2em;border-top:3px solid #f78f24;padding-top:.5em}\
                             figure{margin:1.4em 0}img{width:100%;height:auto;border:1px solid #d5d8dc;border-radius:6px}\
                             figcaption b{color:#b34d00;font-size:1.2em;margin-right:.4em}small{color:#5a5f66;display:block}\
                             label{float:right}input{width:22px;height:22px}td{padding:2px 14px 2px 0;vertical-align:top}";
        let mut s = format!(
            "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
             <title>{0}</title><style>{LOOKS}</style></head><body>\n<h1>{0}</h1>\n<p>{COLOURS}</p>\n",
            escaped(title)
        );
        for a in order {
            let _ = writeln!(s, "<h2>{}</h2>", escaped(&a.name));
            let lists = [("make", &a.made), ("buy", &a.bought)];
            let rows = lists.iter().flat_map(|(how, list)| list.iter().map(move |(what, n)| (how, what, n)));
            let rows: String =
                rows.map(|(how, what, n)| format!("<tr><td>{n}</td><td>{}</td><td>{how}</td></tr>", escaped(what))).collect();
            let _ = writeln!(s, "<details><summary>What it takes</summary><table>{rows}</table></details>");
            for (i, step) in a.steps.iter().enumerate() {
                let picture = self.0.get(&a.name).and_then(|all| all.get(i)).map_or(String::new(), |p| {
                    format!(
                        "<img loading=\"lazy\" alt=\"Step {}\" src=\"data:image/png;base64,{}\">",
                        i + 1,
                        nihilo_ir::base64::encode(&p.png)
                    )
                });
                let glass = self.glass(&a.name, i);
                let glass = if glass.is_empty() { glass } else { format!("<small>{}</small>", escaped(&glass)) };
                let _ = writeln!(
                    s,
                    "<figure>{picture}<figcaption><label><input type=\"checkbox\" aria-label=\"done\"></label><b>{}</b>{}{glass}</figcaption></figure>",
                    i + 1,
                    // A sign stays with its number at the end of a line.
                    escaped(&step.text).replace(" -", " &#8209;")
                );
            }
        }
        s + "</body></html>\n"
    }
}

/// The page and all pictures, by name. Nothing if nothing is put together.
pub fn files(drawn: &Drawn, title: &str, order: &[&Assembled]) -> Vec<File> {
    if order.is_empty() {
        return Vec::new();
    }
    let page = (PAGE.to_string(), drawn.page(title, order).into_bytes());
    drawn.files().into_iter().chain([page]).collect()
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

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}
