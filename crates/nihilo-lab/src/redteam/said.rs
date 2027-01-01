//! What a device tells its owner during an attack. Nobody judges it: that a window says MAGNET while somebody holds it is for its
//! designer to nod at or not, but they have to hear of it.

use super::cold::split;
use nihilo_ir::{NodeReport, Words};
use std::collections::{BTreeMap, BTreeSet};

/// The kinds of lines that came to each terminal and display. Lines are of one kind if only numbers differ.
#[derive(Clone, Debug, Default)]
pub struct Said(BTreeMap<String, Kinds>);

#[derive(Clone, Debug, Default)]
struct Kinds {
    whole: BTreeSet<String>,
    /// Where a run ends a line may be on its way.
    begun: BTreeSet<String>,
}

pub fn kind(line: &str) -> String {
    split(line.trim()).0
}

impl Said {
    pub fn of(nodes: &[NodeReport]) -> Said {
        let mut out = Said::default();
        for (by, text) in nodes.iter().flat_map(|n| &n.consoles) {
            let of = out.0.entry(by.clone()).or_default();
            let end = text.rfind('\n').map_or(0, |end| end + 1);
            of.whole.extend(text[..end].lines().map(kind));
            of.begun.extend(Some(kind(&text[end..])).filter(|k| !k.is_empty()));
        }
        out
    }

    pub fn add(&mut self, more: &Said) {
        for (by, kinds) in &more.0 {
            let of = self.0.entry(by.clone()).or_default();
            of.whole.extend(kinds.whole.iter().cloned());
            of.begun.extend(kinds.begun.iter().cloned());
        }
    }

    /// Whether a complete line is one of these. Of the first one of a run the beginning may have come before.
    fn knows(&self, by: &str, kind: &str, first: bool) -> bool {
        self.0.get(by).is_some_and(|of| {
            of.whole.contains(kind)
                || of.begun.iter().any(|b| kind.starts_with(b.as_str()))
                || first && of.whole.iter().any(|w| w.ends_with(kind))
        })
    }
}

/// Adds what came in one more run to `words`. `usual`: what an undisturbed device says.
pub fn hear(nodes: &[NodeReport], usual: &[&Said], words: &mut Vec<Words>) {
    for (i, n) in nodes.iter().enumerate() {
        for (path, text) in &n.consoles {
            let end = text.rfind('\n').map_or(0, |end| end + 1);
            let is_new = |(at, line): &(usize, &str)| {
                let kind = kind(line);
                !kind.is_empty() && !usual.iter().any(|u| u.knows(path, &kind, *at == 0))
            };
            let new = text[..end].lines().enumerate().filter(is_new).map(|(_, l)| l.trim().to_string()).collect();
            let last = text.lines().rfind(|l| !l.trim().is_empty()).map_or(String::new(), |l| l.trim().to_string());
            let by = if nodes.len() > 1 { format!("{path} of node {i}") } else { path.clone() };
            join(words, vec![Words { by, new, last }]);
        }
    }
}

/// Puts what was heard later behind what was heard before.
pub fn join(words: &mut Vec<Words>, later: Vec<Words>) {
    for w in later {
        let at = words.iter().position(|x| x.by == w.by).unwrap_or(words.len());
        if at == words.len() {
            words.push(Words { by: w.by, ..Words::default() });
        }
        let of = &mut words[at];
        let mut known: BTreeSet<String> = of.new.iter().map(|l| kind(l)).collect();
        of.new.extend(w.new.into_iter().filter(|l| known.insert(kind(l))));
        if !w.last.is_empty() {
            of.last = w.last;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> Vec<NodeReport> {
        vec![NodeReport { consoles: [("wall".to_string(), text.to_string())].into(), ..NodeReport::default() }]
    }

    #[test]
    fn a_line_with_other_numbers_is_no_news() {
        let usual = Said::of(&run("boot\nT=23.0 C\nOPEN\nT=2"));
        let mut words = Vec::new();
        hear(&run("3.5 C\nT=-4.0 C\nMAGNET 3\nOPEN\n"), &[&usual], &mut words);
        hear(&run("MAGNET 4\nOPEN\nJAM"), &[&usual], &mut words);
        // The first line began before the run, and nobody knows what comes of the last one.
        let news = |new: &str, last: &str| vec![Words { by: "wall".into(), new: vec![new.into()], last: last.into() }];
        assert_eq!(words, news("MAGNET 3", "JAM"));
        hear(&run(""), &[&usual], &mut words);
        assert_eq!(words, news("MAGNET 3", "JAM"));
    }
}
