//! What reading any description of a robot needs.

use crate::xml::Element;
use nihilo_ir::{Diag, Diags};

pub struct Reading<'a> {
    pub file: &'a str,
    pub said: Diags,
}

impl Reading<'_> {
    /// B002: something is not what it must be.
    pub fn wrong(&mut self, e: &Element, what: impl std::fmt::Display, help: &str) {
        self.said.push(Diag::error("B002", format!("`<{}>`: {what}", e.name)).at(&e.span(self.file)).help(help));
    }
    /// B003: something that would change how the robot moves, and that nobody here can do.
    pub fn refused(&mut self, e: &Element, what: impl std::fmt::Display, help: &str) {
        self.said.push(Diag::error("B003", format!("{what} is not modelled")).at(&e.span(self.file)).help(help));
    }
    /// B004: something was left out, and what follows from it.
    pub fn left_out(&mut self, e: &Element, what: impl std::fmt::Display, help: &str) {
        self.said.push(Diag::warning("B004", what.to_string()).at(&e.span(self.file)).help(help));
    }

    /// The numbers of an attribute, however many there are.
    pub fn numbers(&mut self, e: &Element, name: &str, text: &str) -> Vec<f64> {
        let read: Result<Vec<f64>, _> = text.split_whitespace().map(str::parse).collect();
        match read {
            Ok(v) if v.iter().all(|x| x.is_finite()) => v,
            _ => {
                self.wrong(e, format!("`{name}=\"{text}\"` is not a list of numbers"), "write numbers with spaces between them");
                Vec::new()
            }
        }
    }
    pub fn exactly<const N: usize>(&mut self, e: &Element, name: &str, text: &str) -> Option<[f64; N]> {
        let errors = self.said.0.len();
        let v = self.numbers(e, name, text);
        let array = <[f64; N]>::try_from(v.as_slice()).ok();
        if array.is_none() && self.said.0.len() == errors {
            self.wrong(e, format!("`{name}` has {} numbers, not {N}", v.len()), "see the format's documentation");
        }
        array
    }
}
