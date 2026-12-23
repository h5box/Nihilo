//! The variants a source allows, and what device each of them is.

use super::source::written;
use nihilo_ir::*;
use nihilo_lang::{Project, compile};
use std::collections::BTreeMap;

/// The choice each variable takes, in the order of the source.
pub type Pick = Vec<usize>;

pub struct Space<'a> {
    pub p: &'a Project,
    /// What the source says now.
    pub d: &'a Design,
    /// What a catalog says about each choice for a part that inference added, by
    /// variable. The front end offers no way to ask for such a part.
    added: BTreeMap<usize, Vec<BTreeMap<String, Quantity>>>,
}

impl<'a> Space<'a> {
    pub fn new(p: &'a Project, d: &'a Design) -> Result<Space<'a>, Diags> {
        let vars = &d.search.vars;
        for (i, v) in vars.iter().enumerate() {
            if vars[..i].iter().any(|w| w.part == v.part) {
                let path = &d.parts[v.part].path;
                let twice = Diag::error("E041", format!("`{path}` varies twice")).at_opt(v.origin.as_ref()).about(path);
                return Err(twice.help("one `vary` with a list can name every value").into());
            }
        }
        let mut added = BTreeMap::new();
        for (i, v) in vars.iter().enumerate().filter(|(_, v)| d.parts[v.part].inferred.is_some()) {
            let params = v.choices.iter().map(|c| ratings(p, d, v.part, c)).collect::<Result<_, _>>()?;
            added.insert(i, params);
        }
        Ok(Space { p, d, added })
    }

    pub fn vars(&self) -> &'a [SearchVar] {
        &self.d.search.vars
    }

    pub fn sizes(&self) -> Vec<usize> {
        self.vars().iter().map(|v| v.choices.len()).collect()
    }

    pub fn path(&self, var: usize) -> &'a str {
        &self.d.parts[self.vars()[var].part].path
    }

    /// What the source says now, when it is one of the choices.
    pub fn now(&self) -> Option<Pick> {
        let choice = |v: &SearchVar| v.choices.iter().position(|c| Some(c.value) == self.d.parts[v.part].value);
        self.vars().iter().map(choice).collect()
    }

    /// How many parts are not what the source says now.
    pub fn changes(&self, pick: &[usize]) -> usize {
        let vars = self.vars().iter().zip(pick);
        vars.filter(|(v, k)| Some(v.choices[**k].value) != self.d.parts[v.part].value).count()
    }

    pub fn values(&self, pick: &[usize]) -> Vec<(String, Quantity)> {
        let vars = self.vars().iter().zip(pick);
        vars.map(|(v, k)| (self.d.parts[v.part].path.clone(), v.choices[*k].value)).collect()
    }

    /// `rled 1kΩ, usb.cout 22uF`
    pub fn show(&self, pick: &[usize]) -> String {
        let all: Vec<String> = self.values(pick).iter().map(|(path, v)| format!("{path} {v}")).collect();
        all.join(", ")
    }

    /// What the front end makes of the source with these values, if no law forbids it.
    pub fn design(&self, pick: &[usize]) -> Result<Design, Diags> {
        let (mut own, mut added) = (Vec::new(), Vec::new());
        for (i, (v, &k)) in self.vars().iter().zip(pick).enumerate() {
            let value = v.choices[k].value;
            match self.added.get(&i) {
                _ if Some(value) == self.d.parts[v.part].value => {}
                Some(params) => added.push((v, &v.choices[k], &params[k])),
                None => own.push((self.path(i), value)),
            }
        }
        let mut d = if own.is_empty() { self.d.clone() } else { compiled(&written(self.p, &own)?)? };
        for (v, choice, params) in added {
            let path = &self.d.parts[v.part].path;
            let gone = || Diag::error("E040", format!("`{path}` is not there with these values")).about(path);
            let part = d.part_by_path(path).ok_or_else(gone)?;
            let part = &mut d.parts[part];
            part.value = Some(choice.value);
            part.source = choice.source.clone();
            part.footprint = choice.footprint;
            part.elements = choice.elements.clone();
            part.params = params.clone();
        }
        let wrong: Vec<Diag> = nihilo_check::check(&d).0.into_iter().filter(Diag::is_error).collect();
        if wrong.is_empty() { Ok(d) } else { Err(Diags(wrong)) }
    }
}

fn compiled(p: &Project) -> Result<Design, Diags> {
    let c = compile(p);
    match c.design {
        Some(d) if !c.diags.has_errors() => Ok(d),
        _ => Err(c.diags),
    }
}

/// Parameters of a catalog part, as an instance of its own in the source has them.
fn ratings(p: &Project, d: &Design, part: PartId, c: &SearchChoice) -> Result<BTreeMap<String, Quantity>, Diags> {
    let def = d.def(part);
    let mut p = p.clone();
    let file = p.manifest.device.hardware.clone();
    let text = format!(
        "use {}\ndevice {} {{ net P 1V; net GND ground\n x: {}({:e}{}, mpn: {:?}); x.1 -- P; x.2 -- GND }}\n",
        def.package,
        p.manifest.device.name,
        def.name,
        c.value.value,
        c.value.unit.symbol(),
        c.source.mpn
    );
    p.overlay.insert(file, text);
    let found = compile(&p);
    let part = found.design.as_ref().and_then(|d| Some(&d.parts[d.part_by_path("x")?]));
    part.map(|x| x.params.clone()).ok_or(found.diags)
}

/// The same device with varied parts at an end of their tolerance: -1 for the low
/// one, 1 for the high one, 0 for the nominal value.
pub fn spread(d: &Design, ends: &[i8]) -> Design {
    let mut out = d.clone();
    for (v, end) in d.search.vars.iter().zip(ends) {
        let part = &mut out.parts[v.part];
        let factor = 1.0 + f64::from(*end) * tolerance(d, v.part);
        let Some(value) = part.value else { continue };
        for (_, x) in part.elements.iter_mut().flat_map(|e| &mut e.params) {
            if *x == value.value {
                *x *= factor;
            }
        }
    }
    out
}

/// Share of its value by which a part may differ from it.
pub fn tolerance(d: &Design, part: PartId) -> f64 {
    let known = d.parts[part].params.get("tolerance").map(|q| q.value);
    known.unwrap_or(match d.def(part).class {
        PartClass::Resistor => 0.05,
        // The widest of the usual classes, K and M.
        _ => 0.2,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEVICE: &str = "use world/bench-supply led/indicator
device T {
    net V 5V; net GND ground
    harness { b: BenchSupply; b.P -- V; b.N -- GND }
    V -- r: Res(1k) -- d: Led(green) -- GND
    V -- c: Cap(10uF) -- GND
    evolve { vary r in [330ohm, 1k, 2.2k]; vary c in [1uF, 10uF]; minimize cost }
}
";

    fn project(text: &str) -> Project {
        let mut p = Project::detached();
        p.manifest.device.name = "t".into();
        p.overlay.insert("hw/main.nhl".into(), text.into());
        p
    }

    fn design(p: &Project) -> Design {
        compiled(p).unwrap_or_else(|d| panic!("{}", d.render(&BTreeMap::from([("hw/main.nhl".into(), p.overlay["hw/main.nhl"].clone())]))))
    }

    #[test]
    fn picks_become_devices() {
        let p = project(DEVICE);
        let d = design(&p);
        let s = Space::new(&p, &d).unwrap();
        assert_eq!((s.sizes(), s.now()), (vec![3, 2], Some(vec![1, 1])));
        assert_eq!(s.design(&[1, 1]).unwrap(), d);
        let other = s.design(&[2, 0]).unwrap();
        let value = |path: &str| other.parts[other.part_by_path(path).unwrap()].value.unwrap().to_string();
        assert_eq!((value("r").as_str(), value("c").as_str()), ("2.2kΩ", "1uF"));
        assert_eq!((s.changes(&[1, 1]), s.changes(&[2, 1]), s.changes(&[2, 0])), (0, 1, 2));
        assert_eq!(s.show(&[2, 0]), "r 2.2kΩ, c 1uF");
    }

    #[test]
    fn ends_of_the_tolerance() {
        let p = project(DEVICE);
        let d = design(&p);
        let ohms = |d: &Design| d.parts[d.part_by_path("r").unwrap()].elements[0].params["ohms"];
        let farads = |d: &Design| d.parts[d.part_by_path("c").unwrap()].elements[0].params["farads"];
        let at = |ends: &[i8]| (ohms(&spread(&d, ends)), farads(&spread(&d, ends)));
        assert_eq!(at(&[0, 0]), (1000.0, 1e-5));
        assert_eq!(at(&[-1, 1]), (990.0, 1.2e-5));
        assert_eq!(at(&[1, -1]), (1010.0, 1e-5 * 0.8));
    }

    #[test]
    fn one_part_varies_once() {
        let p = project(&DEVICE.replace("vary c in", "vary r in [47ohm, 100ohm]; vary c in"));
        let c = compile(&p);
        if let Some(d) = c.design {
            assert_eq!(Space::new(&p, &d).err().unwrap().0[0].code, "E041");
        }
    }
}
