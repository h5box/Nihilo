//! How the tables and the runtime count: pins and element parameters are
//! numbered through all parts. Nothing else in this crate counts for itself.

use nihilo_ir::{Design, Element, NetId, PartId, PinRef};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Numbers {
    /// First number of each part, and one past the last at the end.
    pins: Vec<usize>,
    params: Vec<usize>,
    /// Net of every pin, by the number of the pin. A further ground that lies at 0 V is the first one here.
    nets: Vec<NetId>,
    net_count: usize,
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
        let mut net_count = d.nets.len();
        let mut loose = || {
            net_count += 1;
            net_count - 1
        };
        Numbers {
            pins: count(&mut d.parts.iter().map(|p| p.pins.len())),
            params: count(&mut d.parts.iter().map(|p| values(&p.elements).count())),
            nets: d
                .parts
                .iter()
                .flat_map(|p| &p.pins)
                .map(|net| net.map_or_else(&mut loose, |n| if d.is_zero(n) { d.ground } else { n }))
                .collect(),
            net_count,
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

    /// Net of a pin. One that is wired to nothing has a net of its own, behind
    /// those of the design.
    pub fn net(&self, r: PinRef) -> NetId {
        self.nets[self.pin(r)]
    }
    /// Those of loose pins included.
    pub fn net_count(&self) -> usize {
        self.net_count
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
