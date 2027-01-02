//! Groups wired-together terminals into nets and turns the elaborated design
//! into the final [`Design`].

use crate::elab::{DeclaredNet, Elab, Over, Terminal};
use crate::parser::StmtKind;
use crate::partdef::Resolved;
use crate::project::{FirmwareMemory, Manifest};
use crate::read::{Args, closest, range};
use nihilo_ir::*;
use std::collections::{BTreeMap, BTreeSet};

pub struct Groups {
    /// Group per terminal; `None` for a pin nothing is connected to.
    pub of: Vec<Option<usize>>,
    pub nets: Vec<GroupNet>,
}

#[derive(Clone, Debug)]
pub struct GroupNet {
    pub name: String,
    pub kind: NetKind,
    pub volts: Option<f64>,
    pub class: NetClass,
    pub pins: Vec<(usize, usize)>,
    pub span: Option<Span>,
    /// Declared in a module as a range: what the module can do with, not what is there.
    pub takes_range: bool,
    /// Of a ground, its first declaration in the device itself.
    pub outer_ground: Option<usize>,
    /// The ground that the source gives it, where that is not the first one.
    pub over: Option<usize>,
}

impl Groups {
    pub fn ground(&self) -> Option<usize> {
        let grounds = (0..self.nets.len()).filter(|n| self.nets[*n].kind == NetKind::Ground);
        grounds.min_by_key(|n| (self.nets[*n].outer_ground.unwrap_or(usize::MAX), *n))
    }
    pub fn of_pin(&self, e: &Elab, part: usize, pin: usize) -> Option<usize> {
        self.of[e.pin_terminal(part, pin)]
    }
}

/// Union-find over the wires. Reports supplies that were shorted together when
/// `report` is given.
pub fn group(e: &Elab, mut report: Option<&mut Diags>) -> Groups {
    let n = e.terminals.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut [usize], mut x: usize) -> usize {
        while p[x] != x {
            p[x] = p[p[x]];
            x = p[x];
        }
        x
    }
    // The supply each group of wires belongs to so far.
    let mut supply: Vec<Option<&DeclaredNet>> = e
        .terminals
        .iter()
        .map(|t| if let Terminal::Net(d) = t { Some(&**d).filter(|d: &&DeclaredNet| d.kind != NetKind::Signal) } else { None })
        .collect();
    let mut touched = vec![false; n];
    let mut shorts: BTreeSet<(&str, &str)> = BTreeSet::new();
    for (a, b, span) in &e.edges {
        touched[*a] = true;
        touched[*b] = true;
        let (ra, rb) = (find(&mut parent, *a), find(&mut parent, *b));
        if ra == rb {
            continue;
        }
        // The lower index wins, so group order follows declaration order.
        let (keep, gone) = (ra.min(rb), ra.max(rb));
        if let (Some(x), Some(y)) = (supply[keep], supply[gone])
            && !same_supply(x, y)
        {
            let show = |d: &DeclaredNet| match d.kind {
                NetKind::Ground => format!("{} (ground)", d.name),
                _ => match d.class.varies_to_volts {
                    Some(to) => format!("{} ({}..{})", d.name, format_si(d.volts.unwrap_or(0.0), Unit::Volt), format_si(to, Unit::Volt)),
                    None => format!("{} ({})", d.name, format_si(d.volts.unwrap_or(0.0), Unit::Volt)),
                },
            };
            if let Some(diags) = report.as_deref_mut()
                && shorts.insert((&x.name, &y.name))
            {
                diags.push(
                    Diag::error("E050", format!("{} and {} are wired together", show(x), show(y)))
                        .at(span)
                        .about(&x.name)
                        .about(&y.name)
                        .help(match [x, y].iter().any(|d| d.class.varies_to_volts.is_some()) && x.depth != y.depth {
                            true => "a module says at its port what it can do with, all of it: `port vin 8V..30V`. Outside of that it needs a regulator in front",
                            false => "different supplies stay separate; put a regulator, a switch or a level shifter between them",
                        }),
                );
            }
            // Joined, they would only cause complaints elsewhere.
            continue;
        }
        parent[gone] = keep;
        // A net of the device says more than the port of a module.
        supply[keep] = [supply[keep], supply[gone]].into_iter().flatten().min_by_key(|d| outermost(d));
    }

    let mut ids: BTreeMap<usize, usize> = BTreeMap::new();
    let mut of = vec![None; n];
    let mut members: Vec<Vec<usize>> = Vec::new();
    for t in 0..n {
        if !touched[t] && !matches!(e.terminals[t], Terminal::Net(_)) {
            continue;
        }
        let r = find(&mut parent, t);
        let id = *ids.entry(r).or_insert_with(|| {
            members.push(Vec::new());
            members.len() - 1
        });
        members[id].push(t);
        of[t] = Some(id);
    }

    let mut nets: Vec<GroupNet> = Vec::new();
    let mut ranks = Vec::new();
    for m in &members {
        let declared = supply[find(&mut parent, m[0])];
        let mut net = GroupNet {
            name: String::new(),
            kind: declared.map_or(NetKind::Signal, |d| d.kind),
            volts: declared.map(|d| if d.kind == NetKind::Ground { 0.0 } else { d.volts.unwrap_or(0.0) }),
            class: NetClass { varies_to_volts: declared.and_then(|d| d.class.varies_to_volts), ..NetClass::default() },
            pins: Vec::new(),
            span: None,
            takes_range: declared.is_some_and(|d| d.depth > 0 && d.class.varies_to_volts.is_some()),
            outer_ground: m
                .iter()
                .copied()
                .find(|t| matches!(&e.terminals[*t], Terminal::Net(d) if d.depth == 0 && d.kind == NetKind::Ground)),
            over: None,
        };
        let mut best = u32::MAX;
        for &t in m {
            let (rank, name, span) = match &e.terminals[t] {
                Terminal::Net(d) => {
                    // Of a net with several names the most that is said holds.
                    let more = |a: Option<f64>, b: Option<f64>| [a, b].into_iter().flatten().max_by(|a, b| a.abs().total_cmp(&b.abs()));
                    net.class.amps = more(net.class.amps, d.class.amps);
                    net.class.peak_volts = more(net.class.peak_volts, d.class.peak_volts);
                    (if d.depth == 0 { 0 } else { 2 }, d.name.clone(), Some(d.span.clone()))
                }
                Terminal::Role { request, role } => (1, role_name(e, *request, *role), Some(e.requests[*request].span.clone())),
                Terminal::Pin { part, pin } => {
                    net.pins.push((*part, *pin));
                    let p = &e.parts[*part];
                    (3, format!("{}.{}", p.path, p.template.def.pins[*pin].name), p.at.clone())
                }
            };
            if rank < best {
                best = rank;
                net.name = name;
                net.span = span;
            }
        }
        if let Some(to) = net.class.varies_to_volts {
            net.class.peak_volts = Some(net.class.peak_volts.filter(|p| p.abs() > to.abs()).unwrap_or(to));
        }
        // An undeclared net driven by a regulator is that regulator's supply.
        if net.volts.is_none() {
            for &(p, pin) in &net.pins {
                let def = &e.parts[p].template.def.pins[pin];
                if let (PinKind::PowerOut, Some(r)) = (def.kind, def.operating)
                    && r.max <= 1.2 * r.min
                {
                    net.volts = Some(r.mid());
                    net.kind = NetKind::Power;
                }
            }
        }
        nets.push(net);
        ranks.push(best);
    }

    // What the source calls a net it is called, whatever else wants the name.
    let mut order: Vec<usize> = (0..nets.len()).collect();
    order.sort_by_key(|&i| ranks[i]);
    let mut used: BTreeSet<String> = BTreeSet::new();
    for i in order {
        let name = nets[i].name.clone();
        let free = (2..).map(|k| format!("{name}_{k}"));
        let free = std::iter::once(name.clone()).chain(free).find(|n| !used.contains(n)).unwrap();
        used.insert(free.clone());
        nets[i].name = free;
    }
    let mut g = Groups { of, nets };
    count_from(e, &members, &mut g, report);
    g
}

/// Gives each net the ground that its declarations name. One that is known by two names, such as a supply at the port of a module,
/// counts from one ground all the same.
fn count_from(e: &Elab, members: &[Vec<usize>], g: &mut Groups, mut report: Option<&mut Diags>) {
    let Some(first) = g.ground() else { return };
    for (n, m) in members.iter().enumerate() {
        if g.nets[n].kind == NetKind::Ground {
            continue;
        }
        let mut found: Option<(usize, &DeclaredNet)> = None;
        for &t in m {
            let Terminal::Net(d) = &e.terminals[t] else { continue };
            let (ground, span) = match &d.over {
                Over::Said(ground, span) => (Some(*ground), span),
                // A signal that says nothing may run to any side.
                Over::First(ground) if d.kind != NetKind::Signal => (*ground, &d.span),
                _ => continue,
            };
            let Some(ground) = ground.and_then(|t| g.of[t]) else { continue };
            match found {
                None => found = Some((ground, d)),
                Some((other, _)) if other == ground => {}
                Some((other, before)) => {
                    if let Some(diags) = report.as_deref_mut() {
                        let (a, b) = (&g.nets[other].name, &g.nets[ground].name);
                        let text = format!("{} counts from {a}, and {}, which is wired to it, from {b}", before.name, d.name);
                        let help = format!(
                            "a net of the other side says so where it is declared: `net F24 24V over {}`",
                            g.nets[if other == first { ground } else { other }].name
                        );
                        diags.push(Diag::error("E050", text).at(span).about(&before.name).about(&d.name).help(help));
                    }
                }
            }
        }
        g.nets[n].over = found.map(|f| f.0).filter(|ground| *ground != first);
    }
}

/// Two names for one supply: grounds, or a port of a module on a net of about
/// its voltage. Two supplies of the device itself were declared apart for a
/// reason, even if their voltages are the same.
fn same_supply(a: &DeclaredNet, b: &DeclaredNet) -> bool {
    match (a.kind, b.kind) {
        (NetKind::Ground, NetKind::Ground) => true,
        (NetKind::Power, NetKind::Power) if a.depth > 0 || b.depth > 0 => {
            // The outer one says what is there, a range at the port of a module what it can do with.
            let (is, takes) = if outermost(b) < outermost(a) { (b, a) } else { (a, b) };
            let ends = |d: &DeclaredNet| (d.volts.unwrap_or(0.0), d.class.varies_to_volts.or(d.volts).unwrap_or(0.0));
            let ((near, far), (least, most)) = (ends(is), ends(takes));
            let slack = 0.01 * far.abs().max(most.abs());
            near * least >= 0.0 && near.abs() >= least.abs() - slack && far.abs() <= most.abs() + slack
        }
        _ => false,
    }
}

/// Of several names for one supply the net of the device says what it is, and of two ports the one with a single voltage.
fn outermost(d: &DeclaredNet) -> (usize, bool) {
    (d.depth, d.class.varies_to_volts.is_some())
}

/// Behind a fuse, a coil or a switch a module has what stands in front of it, not all that it could do with: of
/// `vin 8V..30V -- fuse -- fused` on a net of 24 V both have 24 V.
fn follow(nets: &mut [Net], g: &Groups, defs: &[PartDef], parts: &[Part]) {
    const PASSES_OHMS: f64 = 100.0;
    let mut ways: Vec<Vec<NetId>> = vec![Vec::new(); nets.len()];
    for p in parts.iter().filter(|p| !defs[p.def].is_virtual()) {
        for e in &p.elements {
            let other = match e.kind {
                ElementKind::Resistor if e.params.get("ohms").is_some_and(|x| *x <= PASSES_OHMS) => 1,
                ElementKind::Inductor | ElementKind::Diode | ElementKind::Switch => 1,
                ElementKind::Nmos | ElementKind::Pmos => 2,
                ElementKind::Ldo => match (e.nodes.get(1), e.params.get("volts")) {
                    (Some(Node::Pin(out)), Some(volts)) if defs[p.def].passes_on(*out, *volts) => 1,
                    _ => continue,
                },
                _ => continue,
            };
            let net = |i: usize| match e.nodes.get(i) {
                Some(Node::Pin(pin)) => p.pins[*pin].filter(|n| nets[*n].kind == NetKind::Power),
                _ => None,
            };
            if let (Some(a), Some(b)) = (net(0), net(other)) {
                ways[a].push(b);
                ways[b].push(a);
            }
        }
    }
    let ends = |n: &Net| Some((n.volts?, n.most_volts()?));
    let mut found = Vec::new();
    for start in (0..nets.len()).filter(|n| g.nets[*n].takes_range) {
        let Some((least, most)) = ends(&nets[start]) else { continue };
        let (mut seen, mut open, mut outer) = (BTreeSet::from([start]), vec![start], Vec::new());
        while let Some(at) = open.pop() {
            for &to in &ways[at] {
                if seen.insert(to) {
                    if g.nets[to].takes_range { open.push(to) } else { outer.extend(ends(&nets[to])) }
                }
            }
        }
        // A supply that this one cannot have does not feed it.
        outer.retain(|(a, b)| a * least > 0.0 && a.abs() <= most.abs() && b.abs() >= least.abs());
        let near = outer.iter().map(|x| x.0).min_by(|a, b| a.abs().total_cmp(&b.abs()));
        let far = outer.iter().map(|x| x.1).max_by(|a, b| a.abs().total_cmp(&b.abs()));
        if let (Some(near), Some(far)) = (near, far) {
            let near = if near.abs() < least.abs() { least } else { near };
            let far = if far.abs() > most.abs() { most } else { far };
            found.push((start, near, far));
        }
    }
    for (id, near, far) in found {
        let n = &mut nets[id];
        let written = n.class.peak_volts.filter(|p| Some(*p) != n.class.varies_to_volts);
        n.volts = Some(near);
        n.class.varies_to_volts = Some(far).filter(|far| *far != near);
        n.class.peak_volts = written.or(n.class.varies_to_volts);
    }
}

/// `BUZZ`, `BUS_SDA`: what the net of a function is called unless the source
/// names it.
fn role_name(e: &Elab, request: usize, role: usize) -> String {
    let r = &e.requests[request];
    let f = crate::pins::function(&e.parts[r.part].template.def, r.interface).unwrap();
    let label = macro_name(&r.label);
    if f.roles.len() == 1 { label } else { format!("{label}_{}", f.roles[role].to_uppercase()) }
}

/// Names that would mean two things, and grounds nobody connected.
pub fn name_clashes(e: &Elab, g: &Groups, diags: &mut Diags) {
    let mut declared: BTreeMap<&str, (usize, &Span)> = BTreeMap::new();
    for (t, terminal) in e.terminals.iter().enumerate() {
        if let (Terminal::Net(d), Some(net)) = (terminal, g.of[t])
            && d.depth == 0
        {
            declared.insert(&d.name, (net, &d.span));
        }
    }
    for (i, r) in e.requests.iter().enumerate() {
        let roles = crate::pins::function(&e.parts[r.part].template.def, r.interface).unwrap().roles.len();
        for role in 0..roles {
            // Expectations call a function by its label, so that is a name of its wire too.
            let names = [Some(role_name(e, i, role)), (roles == 1).then(|| r.label.clone())];
            let named = names.into_iter().flatten().find_map(|n| declared.get_key_value(n.as_str()));
            if let (Some(net), Some((name, (other, at)))) = (g.of[r.first_terminal + role], named)
                && net != *other
            {
                // The wire of a function has its name in capitals.
                let case = if **name == r.label { "" } else { ", for small and capital letters count as the same" };
                diags.push(
                    Diag::error("E041", format!("the function `{}` and the net {name} have one name but are not connected{case}", r.label))
                        .at(&r.span)
                        .help(format!("rename one of them; the net is declared in line {}", at.line)),
                );
            }
        }
    }
    let Some(first) = g.ground() else { return };
    let named: BTreeSet<usize> = (e.terminals.iter())
        .filter_map(|t| match t {
            Terminal::Net(d) => match d.over {
                Over::Said(ground, _) => g.of[ground],
                _ => None,
            },
            _ => None,
        })
        .collect();
    for (_, n) in g.nets.iter().enumerate().filter(|(i, n)| n.kind == NetKind::Ground && *i != first && !named.contains(i)) {
        let (one, other) = (&g.nets[first].name, &n.name);
        diags.push(
            Diag::error("E022", format!("{one} and {other} are both ground, but nothing connects them")).at_opt(n.span.as_ref()).help(
                format!("write `{one} -- {other}`, or say which supply counts from it if it is to stay apart: `net F24 24V over {other}`"),
            ),
        );
    }
}

/// How hot it gets around the parts: `ambient` in `limits` and what the board warms, or `board-temperature` if somebody lets the board get
/// hotter than that. `limits` is read in full when the netlist is finished, and what is wrong with it is told then.
fn hottest(e: &Elab) -> f64 {
    let limits = || e.deferred.iter().filter(|n| n.head.text == "limits").filter_map(|n| n.block.as_ref()).flatten();
    let stated = |name: &str| {
        limits().find_map(|x| match &x.kind {
            StmtKind::Node(x) if x.head.text == name => Some(Args::new(x)),
            _ => None,
        })
    };
    let ambient = stated("ambient").and_then(|mut a| range(a.next("a range of temperatures").ok()?, Unit::Celsius).ok()).map(|r| r.max);
    let board = stated("board-temperature").and_then(|mut a| a.quantity(Unit::Celsius).ok());
    let warmed = ambient.filter(|c| c.is_finite()).unwrap_or(Limits::default().ambient_c.max) + BOARD_WARMS_K;
    board.filter(|c| c.is_finite()).map_or(warmed, |c| c.max(warmed))
}

/// The highest supply there is. A module that says what it can do with has what a supply of the device in that range gives, and
/// all of its range only if there is none.
fn highest_volts(g: &Groups) -> f64 {
    let most = |n: &GroupNet| n.class.varies_to_volts.or(n.volts);
    let there: Vec<f64> = g.nets.iter().filter(|n| !n.takes_range).filter_map(most).collect();
    let bears = |n: &&GroupNet| n.takes_range && !there.iter().any(|v| n.volts.zip(most(n)).is_some_and(|(a, b)| a <= *v && *v <= b));
    let alone = g.nets.iter().filter(bears).filter_map(most);
    there.iter().copied().chain(alone).fold(0.0, f64::max)
}

/// Values each part would get if the design were finished now.
pub fn resolve_parts(e: &mut Elab, g: &Groups) -> Vec<Option<Resolved>> {
    let highest = highest_volts(g);
    let hot = hottest(e);
    let mut out = Vec::new();
    for i in 0..e.parts.len() {
        let p = &e.parts[i];
        let mut minimums = BTreeMap::from([("ambient".to_string(), hot)]);
        if p.template.params.iter().any(|x| x.name == "volts" && x.at_least) && p.template.def.pins.len() == 2 {
            // Ceramic capacitors lose capacitance near their rating and fail
            // short above it: insist on twice the voltage they will see.
            let v =
                |pin| g.of_pin(e, i, pin).map(|n| g.nets[n].class.varies_to_volts.or(g.nets[n].volts).unwrap_or(highest)).unwrap_or(0.0);
            minimums.insert("volts".to_string(), 2.0 * (v(0) - v(1)).abs());
        }
        let at =
            p.changed_at.clone().or(p.at.clone()).unwrap_or(Span { file: "<inferred>".into(), line: 1, col: 1, end_line: 1, end_col: 1 });
        let resolved = p.template.clone().resolve_values(p.given.clone(), &at, &minimums);
        e.parts[i].minimums = minimums;
        let p = &e.parts[i];
        match resolved {
            Ok(r) => {
                e.parts[i].template = e.parts[i].template.as_row(r.row).with_starts(&r.params);
                out.push(Some(r));
            }
            Err(d) => {
                let d = d.about(p.path.clone());
                e.diags.push(d);
                out.push(None);
            }
        }
    }
    out
}

/// Builds the final IR. Parts are sorted by path and nets follow declaration
/// order, so an unrelated edit does not reshuffle the output.
pub fn build(e: &mut Elab, g: Groups) -> Option<Design> {
    let resolved = resolve_parts(e, &g);
    let resolved: Vec<Resolved> = resolved.into_iter().collect::<Option<_>>()?;
    let ground = g.ground()?;

    let mut order: Vec<usize> = (0..e.parts.len()).collect();
    order.sort_by(|a, b| natural(&e.parts[*a].path).cmp(&natural(&e.parts[*b].path)));
    let mut new_id = vec![0; order.len()];
    for (new, &old) in order.iter().enumerate() {
        new_id[old] = new;
    }

    let mut defs: Vec<PartDef> = Vec::new();
    let mut counters: BTreeMap<&str, u32> = BTreeMap::new();
    let mut parts = Vec::new();
    for &old in &order {
        let p = &e.parts[old];
        let def = &p.template.def;
        let alike = p.template.variants.is_empty() && p.template.starts.is_empty();
        let one = |x: &PartDef| x.name == def.name && x.package == def.package && (alike || x == def);
        let d = defs.iter().position(one).unwrap_or_else(|| {
            defs.push(def.clone());
            defs.len() - 1
        });
        let n = counters.entry(def.class.prefix()).or_insert(0);
        *n += 1;
        let r = &resolved[old];
        let hints = p
            .hints
            .iter()
            .cloned()
            .map(|h| match h {
                PlacementHint::Near { part, pin, within_mm } => PlacementHint::Near { part: new_id[part], pin, within_mm },
                PlacementHint::Away { part, at_least_mm } => PlacementHint::Away { part: new_id[part], at_least_mm },
                PlacementHint::Feels { part } => PlacementHint::Feels { part: new_id[part] },
                h => h,
            })
            .collect();
        parts.push(Part {
            path: p.path.clone(),
            refdes: format!("{}{n}", def.class.prefix()),
            def: d,
            value: r.value,
            pins: (0..def.pins.len()).map(|pin| g.of_pin(e, old, pin)).collect(),
            source: Sourcing {
                owned: p.owned,
                // The assembler does not get it.
                by_hand: r.source.by_hand || p.owned,
                ..r.source.clone()
            },
            footprint: r.footprint,
            elements: r.elements.clone(),
            params: r.params.clone(),
            options: r.options.clone(),
            hints,
            origin: p.at.clone(),
            inferred: p.inferred.clone(),
        });
    }

    let mut nets: Vec<Net> = g
        .nets
        .iter()
        .map(|n| {
            let mut pins: Vec<PinRef> = n.pins.iter().map(|&(p, pin)| PinRef { part: new_id[p], pin }).collect();
            pins.sort();
            Net {
                name: n.name.clone(),
                kind: n.kind,
                volts: n.volts,
                class: n.class,
                over: n.over,
                apart: false,
                pins,
                origin: n.span.clone(),
            }
        })
        .collect();

    follow(&mut nets, &g, &defs, &parts);

    let pairs = pairs(e, &g);
    let taps = taps(e, &g, &new_id);

    let mut functions = Vec::new();
    let mut buses = Vec::new();
    for r in &e.requests {
        let Some((choice, pins)) = &r.choice else { continue };
        let def = &e.parts[r.part].template.def;
        let f = def.functions.iter().find(|f| f.interface == r.interface)?;
        let m = &f.maps[*choice];
        functions.push(PinFunction {
            part: new_id[r.part],
            label: r.label.clone(),
            interface: r.interface,
            pins: f.roles.iter().zip(pins).filter_map(|(role, pin)| Some((role.clone(), (*pin)?))).collect(),
            peripheral: m.peripheral.clone(),
            channel: m.channel,
            remap: m.remap.clone(),
            attrs: m.attrs.clone(),
            origin: Some(r.span.clone()),
        });
        if f.roles.len() > 1 {
            let on: Vec<(String, NetId)> =
                f.roles.iter().enumerate().filter_map(|(i, role)| Some((role.clone(), g.of[r.first_terminal + i]?))).collect();
            let mut members = Vec::new();
            for (id, p) in parts.iter().enumerate() {
                let d = &defs[p.def];
                if id == new_id[r.part] {
                    continue;
                }
                for (k, port) in d.ports.iter().enumerate() {
                    // A line that the function does not have, such as the one that selects, is no part of the bus.
                    let shared = || port.roles.iter().filter(|(role, _)| on.iter().any(|(r, _)| r == role));
                    let all_on = shared().all(|(_, pin)| p.pins[*pin].is_some_and(|n| on.iter().any(|(_, m)| *m == n)));
                    if port.interface == r.interface && shared().next().is_some() && all_on {
                        members.push((id, k));
                    }
                }
            }
            buses.push(Bus { interface: r.interface, chip: new_id[r.part], name: r.label.clone(), nets: on, members, hertz: r.hertz });
        }
    }

    let mut board = e.board.clone();
    for t in &mut board.texts {
        if let TextPlace::Near { part, .. } = &mut t.place {
            *part = new_id[*part];
        }
    }
    for v in &mut board.vias {
        v.pin.part = new_id[v.pin.part];
    }
    for m in &mut board.shaft_magnets {
        m.over = new_id[m.over];
    }

    let pin = |t: usize| match e.terminals[t] {
        Terminal::Pin { part, pin } => Some(PinRef { part: new_id[part], pin }),
        _ => None,
    };
    let harness = |r: &PinRef| defs[parts[r.part].def].is_virtual();
    let beside = |r: &PinRef| !defs[parts[r.part].def].on_board();
    let mut plugs: Vec<(PinRef, PinRef)> = Vec::new();
    let mut leads = Vec::new();
    for (a, b) in e.edges.iter().filter_map(|(a, b, _)| Some((pin(*a)?, pin(*b)?))) {
        match (harness(&a), harness(&b)) {
            (true, false) => plugs.push((a, b)),
            (false, true) => plugs.push((b, a)),
            (false, false) => match (beside(&a), beside(&b)) {
                (true, false) => leads.push((a, b)),
                (false, true) => leads.push((b, a)),
                _ => {}
            },
            _ => {}
        }
    }
    for all in [&mut plugs, &mut leads] {
        all.sort();
        all.dedup();
    }
    // A socket takes one cable: the first that the source names is in at the start, and of the others each hangs beside it.
    let mut taken: BTreeSet<PartId> = BTreeSet::new();
    for part in new_id.iter().copied() {
        let def = &defs[parts[part].def];
        let Some(cable) = def.ports.iter().find(|x| x.interface == Interface::Usb && def.is_virtual()) else { continue };
        let is_of_it = |r: &PinRef| r.part == part && cable.roles.iter().any(|(_, pin)| *pin == r.pin);
        let goes_into: BTreeSet<PartId> = plugs.iter().filter(|(h, _)| is_of_it(h)).map(|(_, real)| real.part).collect();
        if goes_into.is_disjoint(&taken) {
            taken.extend(goes_into);
            continue;
        }
        let mut own = def.clone();
        own.stimuli.iter_mut().filter(|s| s.name == "connected").for_each(|s| s.default.value = 0.0);
        parts[part].def = defs.iter().position(|x| *x == own).unwrap_or_else(|| {
            defs.push(own);
            defs.len() - 1
        });
    }

    let m = &e.project.manifest.device;
    if board.rules.part_gap_mm != DesignRules::PART_GAP_MM {
        defs.iter_mut().for_each(|def| crate::partdef::keep_apart(def, board.rules.part_gap_mm));
    }
    let mut design = Design {
        name: m.name.clone(),
        version: m.version.clone(),
        brief: e.brief.clone(),
        says: e.says.clone(),
        used: e.used(),
        defs,
        parts,
        nets,
        plugs,
        leads,
        pairs,
        taps,
        ground,
        functions,
        buses,
        board,
        stated: e.stated.clone(),
        enclosure: None,
        limits: Limits::default(),
        // Comes last, see `firmware`.
        firmware: Vec::new(),
        libraries: e.libraries.iter().map(|(package, drivers)| Library { package: package.clone(), drivers: drivers.clone() }).collect(),
        scenarios: Vec::new(),
        torn: Vec::new(),
        search: SearchSpace::default(),
        safety: None,
        notes: Vec::new(),
    };
    crate::sides::find(&mut design);
    let mut told: BTreeSet<String> = BTreeSet::new();
    // Without a controller too: whoever adds one later should not find names that collide.
    let chips = if design.mcus().next().is_some() { design.mcus().collect() } else { vec![usize::MAX] };
    for d in chips.into_iter().flat_map(|chip| same_name(design.defines(chip))) {
        // What concerns the parts, every controller is told.
        if told.insert(d.message.clone()) {
            e.diags.push(d);
        }
    }
    Some(design)
}

/// Two macros of one `board.h` with one name.
fn same_name(all: Vec<Define>) -> Vec<Diag> {
    let mut names: BTreeMap<String, Define> = BTreeMap::new();
    let mut found = Vec::new();
    for d in all {
        if let Some(old) = names.get(&d.name) {
            found.push(
                Diag::error("E041", format!("{} and {} would both be BOARD_{} in the firmware", old.about, d.about, d.name))
                    .at_opt(d.origin.as_ref().or(old.origin.as_ref()))
                    .help("rename one of them"),
            );
        } else {
            names.insert(d.name.clone(), d);
        }
    }
    found
}

/// Gives each controller what `nihilo.toml` has for it. The hardware is complete without:
/// what is wrong here keeps nobody from adding the controller that is missing.
pub fn firmware(m: &Manifest, d: &Design, diags: &mut Diags) -> Vec<FirmwareSpec> {
    let chips: Vec<PartId> = d.mcus().collect();
    let path = |chip: &PartId| d.parts[*chip].path.as_str();
    let section = |chip: &PartId| {
        let name = path(chip);
        // A dot would begin a table of its own.
        if name.contains('.') { format!("[firmware.\"{name}\"]") } else { format!("[firmware.{name}]") }
    };
    let sections = || chips.iter().map(section).collect::<Vec<_>>().join(" and ");
    let mut all: BTreeMap<PartId, FirmwareSpec> = BTreeMap::new();
    if !m.device.firmware.is_empty() {
        let sources = m.device.firmware.clone();
        match chips[..] {
            [] => diags.push(
                Diag::error("C050", "there is firmware but no microcontroller to run it")
                    .help("add one to the device, or take `firmware` out of nihilo.toml"),
            ),
            [chip] => {
                all.insert(
                    chip,
                    FirmwareSpec { chip, sources, defines: m.device.defines.clone(), ram: m.device.memory == FirmwareMemory::Ram },
                );
            }
            _ => diags.push(
                Diag::error("C050", format!("`firmware` in nihilo.toml does not say for which of {} controllers it is", chips.len()))
                    .help(format!("give each its own `sources = [..]` below {}", sections())),
            ),
        }
    }
    for (name, own) in &m.firmware {
        let Some(chip) = chips.iter().copied().find(|chip| path(chip) == name) else {
            let what = if d.part_by_path(name).is_some() { "is no microcontroller" } else { "does not exist" };
            let help = match (closest(name, chips.iter().map(path)), &chips[..]) {
                (Some(near), _) => format!("did you mean `{near}`?"),
                (None, []) => "the device has no controller".into(),
                (None, _) => format!("it has {}", sections()),
            };
            diags.push(Diag::error("C050", format!("nihilo.toml has firmware for `{name}`, which {what}")).help(help));
            continue;
        };
        if own.sources.is_empty() {
            diags.push(
                Diag::error("C050", format!("{} in nihilo.toml names no `sources`", section(&chip)))
                    .help("list the C files, or take it out"),
            );
            continue;
        }
        let mut defines = m.device.defines.clone();
        defines.extend(own.defines.clone());
        let spec = FirmwareSpec { chip, sources: own.sources.clone(), defines, ram: own.memory == FirmwareMemory::Ram };
        if all.insert(chip, spec).is_some() {
            diags.push(
                Diag::error("C050", format!("nihilo.toml has firmware for `{name}` twice"))
                    .help(format!("take either `firmware` below [device] or {}", section(&chip))),
            );
        }
    }
    all.into_values().collect()
}

/// The nets that are laid side by side. A net can have only one other beside it.
fn pairs(e: &mut Elab, g: &Groups) -> Vec<NetPair> {
    let mut out: Vec<NetPair> = Vec::new();
    for (ends, [ohms, skew_mm], at) in std::mem::take(&mut e.pairs) {
        let ends = ends.map(|t| g.of[t]);
        let [Some(a), Some(b)] = ends else { continue };
        let name = |n: usize| &g.nets[n].name;
        let wrong = if a == b {
            Some(format!("{} is no pair with itself", name(a)))
        } else if let Some(n) = [a, b].into_iter().find(|n| g.nets[*n].kind != NetKind::Signal) {
            Some(format!("{} is a supply and swings against nothing", name(n)))
        } else {
            let taken = [a, b].into_iter().find(|n| out.iter().any(|p| p.nets.contains(n)));
            taken.map(|n| format!("{} is in two pairs", name(n)))
        };
        match wrong {
            Some(what) => {
                e.diags.push(Diag::error("E051", what).at(&at).help("write it as `pair USB_DP USB_DM 90ohm`, once for two signals"))
            }
            None => out.push(NetPair { nets: [a, b], ohms, skew_mm, origin: Some(at) }),
        }
    }
    out
}

/// The pins that take their voltage at another pin.
fn taps(e: &mut Elab, g: &Groups, new_id: &[usize]) -> Vec<Tap> {
    let mut out: Vec<Tap> = Vec::new();
    for (ends, origin) in std::mem::take(&mut e.taps) {
        let [Terminal::Pin { part: p, pin: i }, Terminal::Pin { part: q, pin: k }] = ends.map(|t| e.terminals[t].clone()) else { continue };
        let name = |part: usize, pin: usize| {
            let p = &e.parts[part];
            format!("{}.{}", p.path, p.template.def.pins[pin].name)
        };
        let (pin, at) = (name(p, i), name(q, k));
        let away = [p, q].into_iter().find(|p| e.parts[*p].template.def.is_virtual());
        let wrong = if p == q {
            Some(format!("{pin} and {at} belong to the same part"))
        } else if let Some(part) = away {
            Some(format!("{} is not on the board", e.parts[part].path))
        } else if g.of[ends[0]].is_none() || g.of[ends[0]] != g.of[ends[1]] {
            Some(format!("{pin} and {at} are not connected"))
        } else {
            let own = PinRef { part: new_id[p], pin: i };
            out.iter().any(|t| t.pin == own).then(|| format!("{pin} takes its voltage at two places"))
        };
        match wrong {
            Some(what) => {
                let help = "connect both pins, then name the one that measures and where: `sense u.SN at shunt.B`";
                e.diags.push(Diag::error("E052", what).at(&origin).help(help));
            }
            None => {
                let [pin, at] = [(p, i), (q, k)].map(|(part, pin)| PinRef { part: new_id[part], pin });
                out.push(Tap { pin, at, origin: Some(origin) });
            }
        }
    }
    out
}

/// `r2` sorts before `r10`.
fn natural(s: &str) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut rest = s;
    while !rest.is_empty() {
        let text = rest.find(|c: char| c.is_ascii_digit()).unwrap_or(rest.len());
        let (head, tail) = rest.split_at(text);
        let digits = tail.find(|c: char| !c.is_ascii_digit()).unwrap_or(tail.len());
        out.push((head.to_string(), tail[..digits].parse().unwrap_or(0)));
        rest = &tail[digits..];
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn natural_order() {
        let mut v = ["r10", "r2", "r2.a", "c1"];
        v.sort_by_key(|s| super::natural(s));
        assert_eq!(v, ["c1", "r2", "r2.a", "r10"]);
    }
}
