//! How the tables and the runtime count: pins and element parameters are
//! numbered through all parts. Nothing else in this crate counts for itself.

use nihilo_ir::{Design, Element, PartId, PinRef};

/// First number of each part, and one past the last at the end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Numbers {
    pins: Vec<usize>,
    params: Vec<usize>,
}

impl Numbers {
    pub fn of(d: &Design) -> Numbers {
        let count = |sizes: &mut dyn Iterator<Item = usize>| {
            let mut all = vec![0];
            for n in sizes {
                all.push(all[all.len() - 1] + n);
            }
            all
        };
        Numbers {
            pins: count(&mut d.parts.iter().map(|p| p.pins.len())),
            params: count(&mut d.parts.iter().map(|p| values(&p.elements).count())),
        }
    }

    pub fn pin(&self, r: PinRef) -> usize {
        self.pins[r.part] + r.pin
    }
    pub fn first_pin(&self, part: PartId) -> usize {
        self.pins[part]
    }
    pub fn pin_count(&self) -> usize {
        self.pins[self.pins.len() - 1]
    }

    /// Number of `part.element.param`.
    pub fn param(&self, d: &Design, part: PartId, element: &str, param: &str) -> Option<usize> {
        let found = values(&d.parts[part].elements).position(|(e, p, _)| e == element && p == param)?;
        Some(self.params[part] + found)
    }
    pub fn first_param(&self, part: PartId) -> usize {
        self.params[part]
    }
    pub fn param_count(&self) -> usize {
        self.params[self.params.len() - 1]
    }
}

/// Element, parameter and value in the order they are numbered.
pub fn values(elements: &[Element]) -> impl Iterator<Item = (&str, &'static str, f64)> {
    elements.iter().flat_map(|e| e.kind.params().iter().map(|(p, _)| (e.name.as_str(), *p, e.params[*p])))
}

/// Values of all parameters of a design, by number.
pub fn all_values(d: &Design) -> Vec<f64> {
    d.parts.iter().flat_map(|p| values(&p.elements).map(|(_, _, v)| v)).collect()
}
