//! `assembly Drive { .. }`: solids and bought parts, in the order in which somebody puts them together.

use crate::parser::{Arg, Node, StmtKind, Value, Word};
use crate::read::{Args, quantity, unknown, wrong};
use crate::solid::{CLASSES, axis, path, point};
use nihilo_ir::assembly::{AssemblySpec, Fast, Kind, OPENINGS_MM, PIECES, Put, Screws, Skin, Step, Swing};
use nihilo_ir::math::Exact as _;
use nihilo_ir::solid::{Form, Pose, SolidSpec, THREADS, Work};
use nihilo_ir::{Diag, Diags, Span, Unit};

type Read<T> = Result<T, Diag>;

struct Reader<'a> {
    solids: &'a [SolidSpec],
    before: &'a [AssemblySpec],
    device: Option<&'a str>,
    out: AssemblySpec,
}

/// What a name in an assembly leads to.
enum Found<'a> {
    Solid(&'a SolidSpec),
    Assembly(&'a AssemblySpec),
    /// The device or a piece of it.
    Device,
}

pub(crate) fn assembly(
    n: &Node,
    solids: &[SolidSpec],
    before: &[AssemblySpec],
    device: Option<&str>,
    diags: &mut Diags,
) -> Option<AssemblySpec> {
    let mut a = Args::new(n);
    let name = match a.word("a name").and_then(|name| a.done().map(|()| name)) {
        Ok(name) => name,
        Err(d) => {
            diags.push(d);
            return None;
        }
    };
    if solids.iter().any(|s| s.name == name) || before.iter().any(|s| s.name == name) {
        diags.push(Diag::error("E041", format!("there is a solid or an assembly {name} already")).at(&n.head.span));
        return None;
    }
    let mut r = Reader {
        solids,
        before,
        device,
        out: AssemblySpec { name: name.into(), steps: Vec::new(), skin: None, span: Some(n.head.span.clone()) },
    };
    let errors = diags.0.len();
    for s in n.block.as_deref().unwrap_or(&[]) {
        let step = match &s.kind {
            StmtKind::Node(n) if n.head.text == "put" => r.put(n, &s.span).map(Step::Put),
            StmtKind::Node(n) if n.head.text == "screws" => r.screws(n, &s.span).map(Step::Screws),
            StmtKind::Node(n) if n.head.text == "note" => {
                let mut a = Args::new(n);
                a.string("what to do, in quotes").map(str::to_string).and_then(|text| a.done().map(|()| Step::Note(text)))
            }
            StmtKind::Node(n) if n.head.text == "skin" => {
                r.skin(n, &s.span).unwrap_or_else(|d| diags.push(d));
                continue;
            }
            StmtKind::Node(n) => Err(unknown(&n.head, "an assembly", &["put", "screws", "note", "skin"])),
            _ => Err(Diag::error("E020", "an assembly has only steps").at(&s.span).help("such as `put Cover at 0mm 0mm 40mm`")),
        };
        match step {
            Ok(step) => r.out.steps.push(step),
            Err(d) => diags.push(d),
        }
    }
    if diags.0.len() > errors {
        return None;
    }
    if !r.out.steps.iter().any(|s| matches!(s, Step::Put(_))) {
        diags.push(Diag::error("E022", format!("assembly {name} has no steps")).at(&n.head.span).help("begin with `put` and a solid"));
        return None;
    }
    Some(r.out)
}

fn put_of<'a>(steps: &'a [Step], name: &str) -> Option<&'a Put> {
    steps.iter().find_map(|s| match s {
        Step::Put(p) if p.name == name => Some(p),
        _ => None,
    })
}

impl<'a> Reader<'a> {
    fn named(&self, what: &str) -> Option<Found<'a>> {
        let solid = self.solids.iter().find(|s| s.name == what).map(Found::Solid);
        let assembly = || self.before.iter().find(|s| s.name == what).map(Found::Assembly);
        solid.or_else(assembly).or_else(|| {
            let (device, piece) = what.split_once('.').map_or((what, None), |(d, p)| (d, Some(p)));
            (self.device == Some(device) && piece.is_none_or(|p| PIECES.contains(&p))).then_some(Found::Device)
        })
    }

    /// Follows `base.Cover.rim` through assemblies to a solid or the last assembly, and gives what is left of the path.
    fn follow<'p>(&self, at: &Arg, path: &'p str) -> Read<(Vec<&Put>, Found<'a>, Vec<&'p str>)> {
        let mut words: Vec<&str> = path.split('.').rev().collect();
        let (mut puts, mut found): (Vec<&Put>, Option<Found>) = (Vec::new(), None);
        loop {
            let steps = match &found {
                None => &self.out.steps,
                Some(Found::Assembly(a)) => &a.steps,
                Some(Found::Solid(_) | Found::Device) => break,
            };
            let Some(word) = words.pop() else { break };
            let next = put_of(steps, word).and_then(|p| Some((p, self.named(&p.what)?)));
            let Some((put, what)) = next else {
                let names: Vec<&str> =
                    steps.iter().filter_map(|s| if let Step::Put(p) = s { Some(p.name.as_str()) } else { None }).collect();
                let known = if names.is_empty() { "`put` it first".into() } else { format!("there are {}", names.join(", ")) };
                return Err(Diag::error("E030", format!("nothing that is called {word} was put here")).at(&at.span).help(known));
            };
            puts.push(put);
            found = Some(what);
        }
        words.reverse();
        // A path has a word at least.
        found.map(|f| (puts, f, words)).ok_or_else(|| wrong(at, "the name of a part"))
    }

    fn free(&self, name: &str, at: &Word) -> Read<()> {
        // A name leads to one step, for what goes wrong is said with it.
        let taken = self.out.steps.iter().find_map(|s| match s {
            Step::Put(p) => (p.name == name).then_some("put"),
            Step::Screws(s) => (s.name == name).then_some("screws"),
            Step::Note(_) => None,
        });
        if let Some(by) = taken {
            let own = if at.text == "screws" { "`screws rim \"M3\" ..`" } else { "`put Bearing as front ..`" };
            return Err(Diag::error("E041", format!("a `{by}` before this one is called {name} already"))
                .at(&at.span)
                .help(format!("`put` and `screws` share their names; give this one its own: {own}")));
        }
        Ok(())
    }

    /// `put Bearing as front ring 3 across 40mm at 0mm 0mm 12mm along x turn z 30deg on Plate from back z swung y 7deg over 0mm 0mm 40mm pressed 0.02mm`
    fn put(&self, n: &Node, span: &Span) -> Read<Put> {
        let mut a = Args::new(n);
        let at = a.next("a solid or an assembly")?;
        let what = &*path(at).ok_or_else(|| wrong(at, "a solid or an assembly"))?;
        let named = self.named(what);
        if named.is_none() {
            let own = self.device.into_iter().flat_map(|d| [d.to_string()].into_iter().chain(PIECES.map(|p| format!("{d}.{p}"))));
            let names: Vec<String> =
                self.solids.iter().map(|s| s.name.clone()).chain(self.before.iter().map(|s| s.name.clone())).chain(own).collect();
            return Err(Diag::error("E030", format!("no solid and no assembly before this one is called {what}"))
                .at(&at.span)
                .help(format!("there are {}", names.join(", "))));
        }
        let mut put = Put {
            name: what.rsplit('.').next().unwrap_or(what).into(),
            what: what.into(),
            device: matches!(named, Some(Found::Device)),
            places: Vec::new(),
            from: (2, true),
            swung: None,
            tilted: false,
            fast: Fast::Loose,
            span: Some(span.clone()),
        };
        let mut pattern = vec![[0.0, 0.0]];
        let (mut middles, mut turn, mut outer) = (Vec::new(), Pose::default(), Pose::default());
        while let Some(at) = a.peek() {
            match at.word() {
                Some("as") => {
                    a.eat("as");
                    put.name = a.word("a name")?.into();
                }
                Some("ring") => {
                    a.eat("ring");
                    let count = a.some("how many")?;
                    a.expect("across")?;
                    let across = a.size()?;
                    let start = if a.eat("start") { quantity(a.next("an angle")?, Unit::Degree)? } else { 0.0 };
                    if count > 1000 {
                        return Err(Diag::error("E021", "more than 1000 places").at(&at.span));
                    }
                    let angle = |i: u32| (start + 360.0 * f64::from(i) / f64::from(count)).to_radians();
                    pattern = (0..count).map(|i| [across / 2.0 * angle(i).cos_(), across / 2.0 * angle(i).sin_()]).collect();
                }
                Some("at") => {
                    a.eat("at");
                    middles.push(point(&mut a)?);
                    while a.peek().is_some_and(|p| p.num().is_some()) {
                        middles.push(point(&mut a)?);
                    }
                }
                Some("along") => {
                    a.eat("along");
                    let (axis, forwards) = axis(&mut a)?;
                    turn = Pose::facing(axis, forwards);
                }
                Some("turn") => {
                    a.eat("turn");
                    let (axis, forwards) = axis(&mut a)?;
                    let mut about = [0.0; 3];
                    about[axis] = if forwards { 1.0 } else { -1.0 };
                    turn = turn.turned(about, quantity(a.next("an angle")?, Unit::Degree)?);
                }
                Some("on") => {
                    a.eat("on");
                    let at = a.next("what it is measured from")?;
                    let name = path(at).ok_or_else(|| wrong(at, "the name of a part put before"))?;
                    let (puts, _, rest) = self.follow(at, &name)?;
                    if let Some(more) = rest.first() {
                        return Err(Diag::error(
                            "E021",
                            format!("{more} is inside of a solid; a place is measured from the axes of a whole one"),
                        )
                        .at(&at.span));
                    }
                    for p in puts.iter().rev() {
                        let [one] = p.places[..] else {
                            return Err(Diag::error("E021", format!("{} stands at {} places", p.name, p.places.len()))
                                .at(&at.span)
                                .help("measure from something that is there once"));
                        };
                        outer = outer.then(&one);
                    }
                }
                Some("from") => {
                    a.eat("from");
                    put.from = axis(&mut a)?;
                }
                Some("swung") => {
                    a.eat("swung");
                    let about = axis(&mut a)?;
                    let at = a.next("an angle")?;
                    let degrees = quantity(at, Unit::Degree)?;
                    if degrees == 0.0 || degrees.abs() > 90.0 {
                        return Err(Diag::error("E021", "a part is swung by up to 90 degrees, either way").at(&at.span));
                    }
                    a.expect("over")?;
                    put.swung = Some(Swing { about, degrees, over_mm: point(&mut a)? });
                }
                Some("tilted") => {
                    a.eat("tilted");
                    put.tilted = true;
                }
                Some("glued") => {
                    a.eat("glued");
                    put.fast = Fast::Glued;
                }
                Some("pressed") => {
                    a.eat("pressed");
                    let size = a.peek().is_some_and(|p| p.num().is_some());
                    put.fast = Fast::Pressed { over_mm: if size { a.gap()? } else { 0.0 } };
                }
                _ => {
                    return Err(
                        wrong(at, "how it is put").help("known are as, ring, at, along, turn, on, from, swung, tilted, glued and pressed")
                    );
                }
            }
        }
        a.done()?;
        self.free(&put.name, &n.head)?;
        if middles.is_empty() {
            middles.push([0.0; 3]);
        }
        let one = |m: &[f64; 3], [x, y]: [f64; 2]| Pose { at_mm: Pose { at_mm: *m, ..turn }.point([x, y, 0.0]), ..turn }.then(&outer);
        put.places = middles.iter().flat_map(|m| pattern.iter().map(move |p| one(m, *p))).collect();
        Ok(put)
    }

    /// `skin Front Back shows Horn Foot hides hub/led openings 60mm`
    fn skin(&mut self, n: &Node, span: &Span) -> Read<()> {
        if self.out.skin.is_some() {
            return Err(Diag::error("E041", "`skin` is given twice").at(span).help("name all of them in one: `skin Front Back`"));
        }
        let example = "for example `skin Front Back shows Horn hides hub/led`";
        let mut a = Args::new(n);
        let (mut names, mut openings_mm) = ([const { Vec::new() }; 3], OPENINGS_MM);
        // What the names are that come now: the skins, what may be seen, and what nobody needs.
        let mut now = 0;
        while a.peek().is_some() {
            if a.eat("openings") {
                openings_mm = a.size()?;
                break;
            }
            let word = ["shows", "hides"].iter().position(|w| a.eat(w)).map_or(0, |i| i + 1);
            if word > 0 {
                if names[now].is_empty() || !names[word].is_empty() {
                    return Err(Diag::error("E022", "`skin` names nothing before this, or this for the second time")
                        .at(span)
                        .help(example));
                }
                now = word;
                continue;
            }
            let at = a.next("what was put")?;
            let mut name = path(at).ok_or_else(|| wrong(at, "a name").help(example))?;
            if now == 2 {
                if a.peek().is_some_and(|x| matches!(x.value, Value::Sym("/"))) {
                    a.next("a dash")?;
                    let part = a.next("a part of the board")?;
                    name = format!("{name}/{}", path(part).ok_or_else(|| wrong(part, "a part of the board").help(example))?);
                }
            } else if let Some(more) = self.follow(at, &name)?.2.first() {
                return Err(Diag::error("E021", format!("{more} is inside of a solid, and all of it is skin or not")).at(&at.span));
            }
            names[now].push(name);
        }
        a.done()?;
        if names[now].is_empty() {
            return Err(Diag::error("E022", "`skin` names nothing").at(span).help(example));
        }
        let [of, shows, hides] = names;
        self.out.skin = Some(Skin { of, shows, hides, openings_mm, span: Some(span.clone()) });
        Ok(())
    }

    /// `screws rim "M3" 16mm [button] ["8.8"] in Plate.rim [back]`, `screws cup "M3" 5mm [sunk] into servo.horn [at 1 3 4] [through Cup] [only 2]`
    fn screws(&self, n: &Node, span: &Span) -> Read<Screws> {
        let mut a = Args::new(n);
        let name = a.word("a name")?;
        let at = a.next("a screw in quotes")?;
        let wide = at.str().and_then(|w| w.strip_prefix('M')).and_then(|w| w.parse::<f64>().ok());
        let wide_mm = wide.filter(|w| THREADS.iter().any(|t| t.wide_mm == *w)).ok_or_else(|| {
            let known: Vec<String> = THREADS.iter().map(|t| format!("\"M{}\"", t.wide_mm)).collect();
            wrong(at, "a screw in quotes").help(format!("one of {}", known.join(", ")))
        })?;
        let long_mm = a.size()?;
        let at = a.peek();
        let (button, tapping) = (a.eat("button"), a.eat("tapping"));
        if (button && wide_mm < 3.0) || (tapping && wide_mm > 4.0) {
            return Err(Diag::error("E021", format!("there are no such screws M{wide_mm}"))
                .at_opt(at.map(|a| &a.span))
                .help("`button` begins with \"M3\", `tapping` ends with \"M4\""));
        }
        let class = match a.peek().filter(|_| !tapping).and_then(|c| Some((c, c.str()?))) {
            None => CLASSES[0],
            Some((at, class)) => {
                a.next("a class")?;
                CLASSES.into_iter().find(|c| *c == class).ok_or_else(|| {
                    wrong(at, "the class of the screws in quotes")
                        .help(format!("one of {}; it stands on the head", CLASSES.map(|c| format!("{c:?}")).join(", ")))
                })?
            }
        };
        let kind = match (button, tapping) {
            (true, _) => Kind::Button(class.into()),
            (_, true) => Kind::Tapping,
            _ => Kind::Socket(class.into()),
        };
        let at = a.peek();
        let sunk = a.eat("sunk");
        let into = a.eat("into");
        if sunk && (button || !into) {
            return Err(Diag::error("E021", "only screws `into` a thread are called `sunk`, and `button` is another head")
                .at_opt(at.map(|a| &a.span))
                .help("with `in Lid.rim` the `cone` of the hole says it"));
        }
        if !into {
            a.expect("in")?;
        }
        let at = a.next("a hole of a part")?;
        let full = path(at).ok_or_else(|| wrong(at, "a hole of a part").help("for example `Cover.rim`"))?;
        let back = !into && a.eat("back");
        let mut places = Vec::new();
        if into && a.eat("at") {
            while places.is_empty() || a.peek().is_some_and(|p| p.num().is_some()) {
                let at = a.peek();
                let n = a.some("which of the holes, 1 for the first")? as usize;
                if places.contains(&n) {
                    return Err(Diag::error("E021", format!("hole {n} is named twice")).at_opt(at.map(|a| &a.span)));
                }
                places.push(n);
            }
        }
        let through = if into && a.eat("through") {
            let at = a.next("what their heads hold")?;
            let name = path(at).ok_or_else(|| wrong(at, "what their heads hold"))?;
            if let Some(more) = self.follow(at, &name)?.2.first() {
                return Err(Diag::error("E021", format!("{more} is inside of a solid")).at(&at.span).help("name the whole solid"));
            }
            Some(name)
        } else {
            None
        };
        let only = if into && a.eat("only") { Some(a.some("how many")? as usize) } else { None };
        a.done()?;
        self.free(name, &n.head)?;
        let (_, found, rest) = self.follow(at, &full)?;
        let hole = rest.join(".");
        if matches!(found, Found::Device) {
            return Err(Diag::error("E021", format!("{full} is the device, and no hole of a solid"))
                .at(&at.span)
                .help("begin at the solid that is screwed to it: `in Bracket.screws`, with the thread in the board, the case or a nut"));
        }
        let Found::Solid(solid) = found else {
            return Err(Diag::error("E021", format!("{full} is an assembly, and no hole")).at(&at.span).help("go on to a solid in it"));
        };
        let round = |w: &Work| matches!(w, Work::Cut { form: Form::Cylinder { .. } | Form::Turned { .. }, .. });
        if !solid.features.iter().any(|f| f.name == hole && round(&f.work)) {
            let holes: Vec<&str> = solid.features.iter().filter(|f| round(&f.work)).map(|f| f.name.as_str()).collect();
            let known = if holes.is_empty() { "it has none: add a `hole`".into() } else { format!("its holes are {}", holes.join(", ")) };
            return Err(Diag::error("E030", format!("{} has no hole {hole}", solid.name)).at(&at.span).help(known));
        }
        let count = solid.features.iter().find(|f| f.name == hole).map_or(0, |f| match &f.work {
            Work::Cut { places, .. } => places.len(),
            _ => 0,
        });
        if let Some(n) = places.iter().find(|n| **n > count) {
            return Err(Diag::error("E021", format!("{full} has {count} holes, and none is number {n}")).at(&at.span));
        }
        // What is left when the hole is taken away.
        let part = full.strip_suffix(&hole).unwrap_or(&full).trim_end_matches('.').to_string();
        Ok(Screws {
            name: name.into(),
            wide_mm,
            long_mm,
            kind,
            part,
            hole,
            back,
            into,
            sunk,
            at: places,
            through,
            only,
            span: Some(span.clone()),
        })
    }
}
