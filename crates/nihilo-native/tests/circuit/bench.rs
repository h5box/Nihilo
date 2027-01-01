//! Small designs put together by hand, without the language and its rules.

use nihilo_ir::*;
use nihilo_native::number::Numbers;
use std::collections::BTreeMap;
use std::path::Path;

/// A design under construction. Nets come into being when a part names them.
pub struct Bench {
    pub design: Design,
}

/// A pin of a chip: definition and net.
pub type Pin<'a> = (PinDef, Option<&'a str>);
/// An element of a part: kind, nodes, parameters that are not the usual ones.
pub type Inside<'a> = (ElementKind, &'a [&'a str], &'a [(&'a str, f64)]);

impl Bench {
    pub fn new() -> Bench {
        let mut project = nihilo_lang::Project::detached();
        let source = "use passive\ndevice Bench {\nnet GND ground\nnet A\nA -- r: Res(1k) -- GND\n}\n";
        project.overlay.insert("hw/main.nhl".into(), source.into());
        let c = nihilo_lang::compile(&project);
        let mut design = c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0));
        design.parts.clear();
        design.defs.clear();
        design.nets.clear();
        design.notes.clear();
        design.functions.clear();
        design.buses.clear();
        design.nets.push(Net {
            name: "GND".into(),
            kind: NetKind::Ground,
            volts: Some(0.0),
            class: NetClass::default(),
            pins: Vec::new(),
            origin: None,
        });
        design.ground = 0;
        Bench { design }
    }

    /// A project on disk.
    pub fn load(dir: &Path) -> Bench {
        let c = nihilo_lang::compile(&nihilo_lang::Project::load(dir).unwrap());
        Bench { design: c.design.unwrap_or_else(|| panic!("{:#?}", c.diags.0)) }
    }

    pub fn supply(&mut self, name: &str, volts: f64) -> &mut Bench {
        let net = self.net(name);
        self.design.nets[net].kind = NetKind::Power;
        self.design.nets[net].volts = Some(volts);
        self
    }

    pub fn net(&mut self, name: &str) -> NetId {
        self.design.net_by_name(name).unwrap_or_else(|| {
            self.design.nets.push(Net {
                name: name.into(),
                kind: NetKind::Signal,
                volts: None,
                class: NetClass::default(),
                pins: Vec::new(),
                origin: None,
            });
            self.design.nets.len() - 1
        })
    }

    fn add(&mut self, path: &str, class: PartClass, pins: &[Pin], behavior: Option<Behavior>, elements: Vec<Element>) -> PartId {
        let id = self.design.parts.len();
        let nets: Vec<Option<NetId>> = pins.iter().map(|(_, net)| net.map(|n| self.net(n))).collect();
        for (pin, net) in nets.iter().enumerate() {
            if let Some(net) = net {
                self.design.nets[*net].pins.push(PinRef { part: id, pin });
            }
        }
        self.design.defs.push(PartDef {
            name: path.into(),
            package: "test".into(),
            version: "1.0.0".into(),
            brief: String::new(),
            class,
            pins: pins.iter().map(|(p, _)| p.clone()).collect(),
            ports: Vec::new(),
            functions: Vec::new(),
            footprints: Vec::new(),
            body: Body::default(),
            ratings: Ratings::default(),
            needs: Vec::new(),
            stimuli: Vec::new(),
            params: Vec::new(),
            behavior,
            through: None,
            drivers: Vec::new(),
            accessories: Vec::new(),
            mates: Vec::new(),
            off_board: false,
            plug: None,
            plug_pins: Vec::new(),
            plug_varies: None,
            analog: Vec::new(),
            mass_g: None,
            forgets: None,
            assumes: Vec::new(),
            fails: Vec::new(),
            tells_temperature: false,
            lens: None,
            screen: None,
            span: None,
        });
        self.design.parts.push(Part {
            path: path.into(),
            refdes: String::new(),
            def: self.design.defs.len() - 1,
            value: None,
            pins: nets,
            source: Sourcing::default(),
            footprint: 0,
            elements,
            params: BTreeMap::new(),
            options: BTreeMap::new(),
            hints: Vec::new(),
            origin: None,
            inferred: None,
        });
        id
    }

    /// A part that is nothing but one element between these nets.
    pub fn element(&mut self, path: &str, kind: ElementKind, nets: &[&str], params: &[(&str, f64)]) -> PartId {
        self.lone(path, PartClass::Other, kind, nets, params)
    }
    /// The same as a transistor of the board.
    pub fn transistor(&mut self, path: &str, kind: ElementKind, nets: &[&str], params: &[(&str, f64)]) -> PartId {
        self.lone(path, PartClass::Transistor, kind, nets, params)
    }
    /// The same in the harness.
    pub fn outside(&mut self, path: &str, kind: ElementKind, nets: &[&str], params: &[(&str, f64)]) -> PartId {
        self.lone(path, PartClass::Harness, kind, nets, params)
    }
    fn lone(&mut self, path: &str, class: PartClass, kind: ElementKind, nets: &[&str], params: &[(&str, f64)]) -> PartId {
        assert_eq!(nets.len(), kind.terminals(), "{path}");
        let pins: Vec<Pin> = nets.iter().enumerate().map(|(i, n)| (pin(&format!("P{i}"), PinKind::Passive), Some(*n))).collect();
        let nodes: Vec<Node> = (0..nets.len()).map(Node::Pin).collect();
        self.add(path, class, &pins, None, vec![make("e", kind, nodes, params)])
    }

    pub fn resistor(&mut self, path: &str, a: &str, b: &str, ohms: f64) -> PartId {
        self.element(path, ElementKind::Resistor, &[a, b], &[("ohms", ohms)])
    }
    pub fn capacitor(&mut self, path: &str, a: &str, b: &str, farads: f64) -> PartId {
        self.element(path, ElementKind::Capacitor, &[a, b], &[("farads", farads)])
    }
    /// A source in the harness that feeds a net.
    pub fn source(&mut self, path: &str, net: &str, volts: f64, ohms: f64) -> PartId {
        self.outside(path, ElementKind::Supply, &[net, "GND"], &[("volts", volts), ("ohms", ohms)])
    }

    /// Several elements between pins and inner nodes. `nodes` of an element are
    /// names of pins, or else of nodes inside.
    pub fn assembly(&mut self, path: &str, class: PartClass, pins: &[Pin], elements: &[Inside]) -> PartId {
        let names: Vec<String> = pins.iter().map(|(p, _)| p.name.clone()).collect();
        let node = |n: &&str| names.iter().position(|p| p == n).map_or_else(|| Node::Internal(n.to_string()), Node::Pin);
        let elements = elements.iter().enumerate();
        let made =
            elements.map(|(i, (kind, nodes, params))| make(&format!("e{i}"), *kind, nodes.iter().map(node).collect(), params)).collect();
        self.add(path, class, pins, None, made)
    }

    /// A chip with a model that runs while the voltage at `supply` is high enough.
    pub fn chip(&mut self, path: &str, supply: Option<&str>, on: f64, off: f64, pins: &[Pin]) -> PartId {
        self.modelled(path, PartClass::Mcu, supply, on, off, pins)
    }
    pub fn modelled(&mut self, path: &str, class: PartClass, supply: Option<&str>, on: f64, off: f64, pins: &[Pin]) -> PartId {
        let supply = supply.map(|s| pins.iter().position(|(p, _)| p.name == s).unwrap());
        let behavior = Behavior {
            kind: BehaviorKind::Device,
            file: "none.c".into(),
            symbol: "none".into(),
            shows_text: false,
            takes_text: false,
            lines: false,
            supply,
            supply_on: on,
            supply_off: off,
            tunes: Default::default(),
        };
        self.add(path, class, pins, Some(behavior), Vec::new())
    }

    /// Another element of a part, between pins of these names. `.x` is a node inside of it.
    pub fn inside(&mut self, part: PartId, name: &str, kind: ElementKind, pins: &[&str], params: &[(&str, f64)]) {
        let def = &self.design.defs[self.design.parts[part].def];
        let node = |p: &&str| match p.strip_prefix('.') {
            Some(inner) => Node::Internal(inner.into()),
            None => Node::Pin(def.pin(p).unwrap()),
        };
        let nodes = pins.iter().map(node).collect();
        self.design.parts[part].elements.push(make(name, kind, nodes, params));
    }

    pub fn numbers(&self) -> Numbers {
        Numbers::of(&self.design)
    }
}

fn make(name: &str, kind: ElementKind, nodes: Vec<Node>, params: &[(&str, f64)]) -> Element {
    let known = kind.params();
    for (p, _) in params {
        assert!(known.iter().any(|(k, _)| k == p), "{} has no {p}", kind.name());
    }
    let value = |name: &str, usual: Option<f64>| {
        let given = params.iter().find(|(p, _)| *p == name).map(|(_, v)| *v);
        given.or(usual).unwrap_or_else(|| panic!("{} needs {name}", kind.name()))
    };
    let params = known.iter().map(|(p, usual)| (p.to_string(), value(p, *usual))).collect();
    Element { name: name.into(), kind, nodes, params, bind: BTreeMap::new() }
}

pub fn pin(name: &str, kind: PinKind) -> PinDef {
    PinDef::new(name, name, kind)
}
/// A digital pin fed by the supply pin VDD.
pub fn io(name: &str, kind: PinKind) -> PinDef {
    PinDef { supply: Some("VDD".into()), ..PinDef::new(name, name, kind) }
}
