//! `solid Bracket { .. }`: parts that carry load.
//!
//! All positions are in the axes of the solid. A hole or a bought part sits in a flat side of
//! a feature, `in foot.top`; two coordinates say where, and the side gives the third.

use crate::parser::{Arg, Instance, Node, Path, Stmt, StmtKind, Value, Word};
use crate::partdef::PartTemplate;
use crate::read::{Args, Words, each_node, once, quantity, too_small, unknown, wrong};
use nihilo_ir::assembly::Stock;
use nihilo_ir::gear::{Cycloid, GearPart};
use nihilo_ir::math::Exact as _;
use nihilo_ir::sheet::Flange;
use nihilo_ir::solid::{
    Between, Bought, Drawn, Feature, Flat, Form, Geared, Load, Loop, MATERIALS, Made, Material, Pose, Push, Screwed, SolidSpec, THREADS,
    Work,
};
use nihilo_ir::{Diag, Diags, Span, Unit};
use std::rc::Rc;

pub(crate) const SOLID_WORDS: &[&str] = &[
    "brief", "material", "made", "bought", "color", "box", "cylinder", "plate", "turned", "hole", "cut", "round", "bevel", "gear", "hold",
    "load", "flange", "thin", "file", "like", "turn", "down",
];
/// What a solid may say beside a `file`: the rest asks for sides that have no names there.
const FILE_WORDS: &[&str] = &["brief", "material", "made", "bought", "color", "thin", "file", "hole", "down"];
/// What a 1 in an STL may be, mm.
const UNITS: &Words<f64> = &[("mm", 1.0), ("cm", 10.0), ("m", 1000.0), ("inch", 25.4)];
/// What the `mount` of a part may ask of the solid it is put into.
const MOUNT_WORDS: &[&str] = &["box", "cylinder", "plate", "turned", "hole", "cut", "round", "bevel"];
const FORMS: &[&str] = &["box", "cylinder", "plate", "turned"];
const MADE: &Words<Made> = &[("printed", Made::Printed), ("milled", Made::Milled), ("sheet", Made::Sheet)];
const GEAR_PARTS: &Words<GearPart> =
    &[("disc", GearPart::Disc), ("ring", GearPart::Ring), ("crank", GearPart::Crank), ("cap", GearPart::Cap), ("output", GearPart::Output)];
/// Of screws, as their heads say.
pub(crate) const CLASSES: [&str; 4] = ["8.8", "10.9", "12.9", "A2-70"];
const AXES: &Words<(usize, bool)> = &[("x", (0, true)), ("y", (1, true)), ("z", (2, true))];

type Read<T> = Result<T, Diag>;
/// Finds the part that a name in the source means.
pub(crate) type FindPart<'a> = dyn Fn(&Word) -> Read<Rc<PartTemplate>> + 'a;
/// What is in a file that this source names.
pub(crate) type ReadFile<'a> = dyn Fn(&str, &Span) -> Read<Vec<u8>> + 'a;

/// Where statements stand: in the solid itself, or in the `mount` of a part that sits in a side.
struct Frame {
    /// `front.` in front of every name.
    prefix: String,
    pose: Pose,
    /// How far the material reaches behind the side.
    depth: Option<f64>,
}

struct Reader<'a> {
    solid: SolidSpec,
    find: &'a FindPart<'a>,
    gears: &'a [Cycloid],
    before: &'a [SolidSpec],
}

/// `above` are the solids that stand above it.
pub(crate) fn solid(
    n: &Node,
    find: &FindPart,
    read: &ReadFile,
    gears: &[Cycloid],
    above: &[SolidSpec],
    diags: &mut Diags,
) -> Option<SolidSpec> {
    let mut a = Args::new(n);
    let name = match a.word("a name").and_then(|name| a.done().map(|()| name)) {
        Ok(name) => name,
        Err(d) => {
            diags.push(d);
            return None;
        }
    };
    let before = diags.0.len();
    let block = n.block.as_deref().unwrap_or(&[]);
    once(block, &["brief", "material", "made", "bought", "color", "file", "like", "down"], diags);
    let from_file = block.iter().any(|s| matches!(&s.kind, StmtKind::Node(n) if n.head.text == "file"));
    let own = |s: &Stmt| {
        Diag::error("E020", "a solid from a file is taken as it is").at(&s.span).help(
        "do this in the program that drew the file, where its faces have names; beside `file` there may be material, made, down, color, bought, thin, brief and the holes that it has",
    )
    };
    let mut r = Reader { solid: SolidSpec::new(name, ""), find, gears, before: above };
    let whole = Frame { prefix: String::new(), pose: Pose::default(), depth: None };
    for (i, s) in block.iter().enumerate() {
        let done = match &s.kind {
            StmtKind::Instance(_) if from_file => Err(own(s)),
            StmtKind::Node(n) if from_file && SOLID_WORDS.contains(&&*n.head.text) && !FILE_WORDS.contains(&&*n.head.text) => Err(own(s)),
            StmtKind::Node(n) if n.head.text == "file" => r.file(n, read, &s.span),
            StmtKind::Node(n) if from_file && n.head.text == "hole" => r.hole_there(n, &s.span),
            StmtKind::Instance(i) => r.part(i, &s.span),
            StmtKind::Node(n) => match r.setting(n) {
                Ok(true) => Ok(()),
                Ok(false) if n.head.text == "gear" => r.gear(n, &s.span),
                Ok(false) if n.head.text == "like" => r.like(n, i == 0),
                Ok(false) if n.head.text == "turn" => r.turn(n),
                Ok(false) if n.head.text == "flange" => r.flange(n, &s.span),
                Ok(false) if n.head.text == "hold" => r.hold(n),
                Ok(false) if n.head.text == "load" => r.load(n, &s.span),
                Ok(false) if n.head.text == "thin" => r.thin(n),
                Ok(false) => r.feature(n, &s.span, &whole, "a solid", SOLID_WORDS),
                Err(d) => Err(d),
            },
            StmtKind::Chain(_) => Err(Diag::error("E020", "there are no wires in a solid").at(&s.span)),
        };
        if let Err(d) = done {
            diags.push(d);
        }
    }
    let solid = r.solid;
    if solid.down.is_some() {
        let said = |s: &&Stmt| matches!(&s.kind, StmtKind::Node(n) if n.head.text == "down");
        let at = block.iter().find(said).map_or(&n.head.span, |s| &s.span);
        if solid.made != Made::Printed || solid.stock.is_some() {
            let e = Diag::error("E031", format!("{} is not printed, so nothing of it lies on the bed of a printer", solid.name)).at(at);
            diags.push(e.help("leave `down` away, or say `made printed`"));
        } else if !solid.loads.is_empty() && solid.down != Some((2, false)) {
            let e = Diag::error("E031", format!("{} bears a load, which is computed for layers along z", solid.name)).at(at);
            diags.push(e.help("draw it so that this side looks down and say `down back z`, or leave `down` away"));
        }
    }
    let errors = diags.0[before..].iter().any(Diag::is_error);
    (!errors).then_some(solid)
}

/// Whether the block of a `mount` can be read, on a face of its own.
pub(crate) fn mount(part: &str, block: &[Stmt], diags: &mut Diags) {
    let none = |_: &Word| Err(Diag::error("E020", "a mount holds no parts"));
    let mut r = Reader { solid: SolidSpec::new(part, ""), find: &none, gears: &[], before: &[] };
    let face = Frame { prefix: String::new(), pose: Pose::default(), depth: Some(1.0) };
    each_node(block, "`mount`", MOUNT_WORDS, diags, |n, span, _| {
        if !MOUNT_WORDS.contains(&n.head.text.as_str()) {
            return Ok(false);
        }
        r.feature(n, span, &face, "`mount`", MOUNT_WORDS).map(|()| true)
    });
}

impl Reader<'_> {
    fn setting(&mut self, n: &Node) -> Read<bool> {
        let mut a = Args::new(n);
        match n.head.text.as_str() {
            "brief" => self.solid.brief = a.string("a text in quotes")?.trim().into(),
            "made" => self.solid.made = a.one_of("a way to make it", MADE)?,
            "bought" => {
                let what = a.string("what to order, in quotes")?.to_string();
                let arg = a.next(Unit::Gram.noun())?;
                let grams = quantity(arg, Unit::Gram)?;
                if grams < 0.0 {
                    return Err(too_small(arg, "a mass, or 0g if it is counted elsewhere", grams, Unit::Gram));
                }
                self.solid.stock = Some(Stock { what, kg: grams / 1000.0 });
            }
            "color" => self.solid.color = a.colour()?,
            "down" => self.solid.down = Some(axis(&mut a)?),
            "material" => {
                self.solid.material = material(a.next("a material in quotes")?)?.name.into();
            }
            _ => return Ok(false),
        }
        a.done()?;
        Ok(true)
    }

    /// `like Sts3215`: all that another solid is, under a name of its own.
    fn like(&mut self, n: &Node, first: bool) -> Read<()> {
        let mut a = Args::new(n);
        let at = a.next("a solid")?;
        let what = path(at).ok_or_else(|| wrong(at, "a solid"))?;
        a.done()?;
        if !first {
            return Err(Diag::error("E020", "`like` stands first in its solid").at(&n.head.span).help("what follows is changed or added"));
        }
        let Some(other) = self.before.iter().find(|s| s.name == what) else {
            let names: Vec<&str> = self.before.iter().map(|s| s.name.as_str()).collect();
            let known = if names.is_empty() { "there is none".into() } else { format!("there are {}", names.join(", ")) };
            return Err(Diag::error("E030", format!("no solid before this one is called {what}")).at(&at.span).help(known));
        };
        self.solid = SolidSpec { name: std::mem::take(&mut self.solid.name), ..other.clone() };
        Ok(())
    }

    /// `turn horn idle about z 36deg`: rings of holes, each about the middle of its places.
    fn turn(&mut self, n: &Node) -> Read<()> {
        let mut a = Args::new(n);
        let mut rings = Vec::new();
        while !a.eat("about") {
            let at = a.next("a ring of holes, and `about`")?;
            let name = path(at).ok_or_else(|| wrong(at, "a ring of holes, and `about`"))?;
            let holes = |f: &Feature| matches!(&f.work, Work::Cut { places, .. } if places.len() > 1);
            let found = self.solid.features.iter().position(|f| f.name == name && holes(f)).ok_or_else(|| {
                let names: Vec<&str> = self.solid.features.iter().filter(|f| holes(f)).map(|f| f.name.as_str()).collect();
                let known = if names.is_empty() { "none was made before this".into() } else { format!("there are {}", names.join(", ")) };
                Diag::error("E030", format!("{name} is no ring of holes")).at(&at.span).help(known)
            })?;
            rings.push(found);
        }
        let (which, forwards) = axis(&mut a)?;
        let degrees = quantity(a.next("an angle")?, Unit::Degree)?;
        a.done()?;
        let mut about = [0.0; 3];
        about[which] = if forwards { 1.0 } else { -1.0 };
        for ring in rings {
            let Work::Cut { places, .. } = &mut self.solid.features[ring].work else { continue };
            let middle = [0, 1, 2].map(|i| places.iter().map(|p| p.at_mm[i]).sum::<f64>() / places.len() as f64);
            places.iter_mut().for_each(|p| *p = p.swung(middle, about, degrees));
        }
        Ok(())
    }

    /// `file "skins/trunk.stl" in mm`, `file "skins/trunk.step"`
    fn file(&mut self, n: &Node, read: &ReadFile, span: &Span) -> Read<()> {
        let mut a = Args::new(n);
        let at = a.peek();
        let file = a.string("a file in quotes")?;
        let end = file.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        let next = a.peek();
        let unit_mm = match (end.as_str(), a.eat("in")) {
            ("stl", true) => Some(a.one_of("the unit of the file", UNITS)?),
            ("stl", false) => {
                return Err(Diag::error("E021", "an STL does not know in what it is measured").at(span).help(format!(
                    "write what the program that wrote it was set to, mostly `file \"{file}\" in mm`; known are mm, cm, m and inch"
                )));
            }
            ("step" | "stp", false) => None,
            ("step" | "stp", true) => {
                let what = "a STEP file says itself in what it is measured";
                return Err(Diag::error("E021", what).at_opt(next.map(|a| &a.span)).help("leave out `in` and the unit"));
            }
            _ => {
                return Err(Diag::error("E021", format!("{file} is neither an STL nor a STEP file"))
                    .at_opt(at.map(|a| &a.span))
                    .help("save it as one of the two in the program that drew it, with the ending .stl, .step or .stp"));
            }
        };
        a.done()?;
        let data = read(file, at.map_or(span, |a| &a.span))?;
        let work = Work::File(Drawn { file: file.into(), unit_mm, data });
        // Before a `thin` that stands above it.
        self.solid.features.insert(0, Feature { name: "file".into(), work, span: Some(span.clone()) });
        Ok(())
    }

    /// `hole keel 3.4mm from back z at 10mm 10mm -88mm, -10mm 10mm -88mm [depth 6mm] [cone 6mm]`: one that the file has, for screws. Where it begins, and
    /// from where a screw comes; `from 0.67 -0.06 -0.74` if that is no axis.
    fn hole_there(&mut self, n: &Node, span: &Span) -> Read<()> {
        let mut a = Args::new(n);
        let example = "a file has its holes already: name one with its width, where screws come from and where it begins, `hole feet 3.4mm from back z at 10mm 10mm 0mm`";
        let name = a.word("a name")?;
        let wide = a.size()?;
        if !a.eat("from") {
            return Err(Diag::error("E020", "a solid from a file is taken as it is, and no hole is drilled into it")
                .at(span)
                .help(example));
        }
        let from = match askew(&mut a)? {
            Some(from) => from,
            None => {
                let (axis, forwards) = axis(&mut a)?;
                let mut from = [0.0; 3];
                from[axis] = if forwards { 1.0 } else { -1.0 };
                from
            }
        };
        let pose = Pose::towards(from.map(|v| -v)).ok_or_else(|| Diag::error("E021", "this direction has no length").at(span))?;
        a.expect("at").map_err(|d| d.help(example))?;
        let mut places = vec![point(&mut a)?];
        while a.peek().is_some_and(|x| x.num().is_some()) {
            places.push(point(&mut a)?);
        }
        let given = if a.eat("depth") { Some(a.size()?) } else { None };
        let at = a.peek();
        let cone = if a.eat("cone") { Some(a.size()?) } else { None };
        a.done()?;
        let sunk = cone.map_or(0.0, |cone| (cone - wide) / 2.0);
        let deep = given.unwrap_or(sunk + wide);
        if cone.is_some_and(|cone| cone <= wide) || sunk >= deep {
            return Err(Diag::error("E021", "the cone leaves nothing of the hole")
                .at_opt(at.map(|a| &a.span))
                .help("it must be wider than the hole and less deep"));
        }
        let form = match cone {
            Some(cone) => Form::Turned {
                outline: Loop::polygon(&[[0.0, 0.0], [cone / 2.0, 0.0], [wide / 2.0, sunk], [wide / 2.0, deep], [0.0, deep]]).into(),
            },
            None => Form::Cylinder { radius: wide / 2.0, height: deep },
        };
        let places = places.into_iter().map(|at_mm| Pose { at_mm, ..pose }).collect();
        let work = Work::Cut { form, places };
        self.solid.features.push(Feature { name: name.into(), work, span: Some(span.clone()) });
        Ok(())
    }

    fn push(&mut self, frame: &Frame, name: &str, work: Work, span: &Span) {
        self.solid.features.push(Feature { name: format!("{}{name}", frame.prefix), work, span: Some(span.clone()) });
    }

    fn feature(&mut self, n: &Node, span: &Span, frame: &Frame, place: &str, words: &[&str]) -> Read<()> {
        let mut a = Args::new(n);
        match n.head.text.as_str() {
            word if FORMS.contains(&word) => {
                let (name, form, places) = self.form(word, n, &mut a, frame)?;
                self.push(frame, name, Work::Add { form, places }, span);
            }
            "cut" => {
                let at = a.next("a form to cut away")?;
                let word = at.word().filter(|w| FORMS.contains(w));
                let word = word.ok_or_else(|| wrong(at, "a form to cut away").help(format!("one of {}", FORMS.join(", "))))?;
                let (name, form, places) = self.form(word, n, &mut a, frame)?;
                self.push(frame, name, Work::Cut { form, places }, span);
            }
            "hole" => {
                let (name, form, places, through) = self.hole(&mut a, frame)?;
                if through {
                    self.solid.through.push(format!("{}{name}", frame.prefix));
                }
                self.push(frame, name, Work::Cut { form, places }, span);
            }
            word @ ("round" | "bevel") => {
                let name = a.word("a name")?;
                let size = a.size()?;
                let edges = edges(&mut a, frame)?;
                let work = if word == "round" { Work::Round { edges, radius: size } } else { Work::Bevel { edges, size } };
                self.push(frame, name, work, span);
            }
            _ => return Err(unknown(&n.head, place, words)),
        }
        a.done()
    }

    fn form<'n>(&self, word: &str, n: &'n Node, a: &mut Args<'n>, frame: &Frame) -> Read<(&'n str, Form, Vec<Pose>)> {
        let name = a.word("a name")?;
        let form = match word {
            "box" if a.eat("from") => {
                let low = point(a)?;
                let to = a.next("`to` and the other corner")?;
                if to.word() != Some("to") {
                    return Err(wrong(to, "`to` and the other corner"));
                }
                let high = point(a)?;
                if (0..3).any(|i| high[i] <= low[i]) {
                    return Err(Diag::error("E021", "the second corner is not beyond the first in every direction")
                        .at(&to.span)
                        .help("write the corner with the smaller numbers first"));
                }
                Form::Box { low, high }
            }
            "box" => {
                let (w, d) = a.size2()?;
                a.eat("x");
                let h = a.size()?;
                Form::Box { low: [-w / 2.0, -d / 2.0, 0.0], high: [w / 2.0, d / 2.0, h] }
            }
            "cylinder" => {
                let (across, height) = a.size2()?;
                Form::Cylinder { radius: across / 2.0, height }
            }
            "plate" => {
                let height = a.size()?;
                Form::Prism { outline: self.outline(n, false)?.into(), height }
            }
            _ => Form::Turned { outline: self.outline(n, true)?.into() },
        };
        if n.block.is_some() && !matches!(word, "plate" | "turned") {
            return Err(Diag::error("E020", format!("`{word}` takes no block")).at(&n.head.span));
        }
        let mut at = Vec::new();
        if a.eat("at") {
            while a.peek().is_some_and(|p| p.num().is_some()) {
                at.push(point(a)?);
            }
        }
        if at.is_empty() {
            at.push([0.0; 3]);
        }
        let mut turn = Pose::default();
        if a.eat("along") {
            let (axis, forwards) = axis(a)?;
            turn = Pose::facing(axis, forwards);
        }
        while a.eat("turn") {
            let (axis, forwards) = axis(a)?;
            let mut about = [0.0; 3];
            about[axis] = if forwards { 1.0 } else { -1.0 };
            turn = turn.turned(about, quantity(a.next("an angle")?, Unit::Degree)?);
        }
        Ok((name, form, at.into_iter().map(|at_mm| Pose { at_mm, ..turn }.then(&frame.pose)).collect()))
    }

    /// `point 0mm 0mm round 3mm` makes a polygon, `circle 40mm at 0mm 0mm` something for the
    /// line to go around.
    fn outline(&self, n: &Node, turned: bool) -> Read<Loop> {
        let head = &n.head.text;
        let block = n.block.as_deref().unwrap_or(&[]);
        let (mut corners, mut circles) = (Vec::new(), Vec::new());
        for s in block {
            let StmtKind::Node(p) = &s.kind else {
                return Err(Diag::error("E020", format!("only plain statements are allowed in `{head}`")).at(&s.span));
            };
            let mut a = Args::new(p);
            match p.head.text.as_str() {
                "point" => {
                    let at = [a.mm()?, a.mm()?];
                    corners.push((at, if a.eat("round") { a.size()? } else { 0.0 }, &s.span));
                }
                "circle" => {
                    let across = a.size()?;
                    let (x, y) = a.at_or_origin()?;
                    circles.push(([x, y], across / 2.0));
                }
                _ => return Err(unknown(&p.head, &format!("`{head}`"), &["point", "circle"])),
            }
            a.done()?;
        }
        let at = &n.head.span;
        if !corners.is_empty() && !circles.is_empty() {
            return Err(Diag::error("E021", format!("`{head}` has corners and circles"))
                .at(at)
                .help("a line goes either through points, or around circles; add the rest as another feature"));
        }
        if !circles.is_empty() {
            return Loop::around(&circles).ok_or_else(|| Diag::error("E021", "these circles enclose nothing").at(at));
        }
        if corners.len() < 3 {
            return Err(Diag::error("E021", format!("`{head}` needs an outline in its block"))
                .at(at)
                .help("at least three `point 0mm 0mm`, or one or more `circle 40mm at 0mm 0mm` to go around"));
        }
        if let Some((_, _, span)) = corners.iter().find(|c| turned && c.0[0] < 0.0) {
            return Err(Diag::error("E021", "this point lies on the other side of the axis")
                .at(span)
                .help("the first number is the distance from the axis, the second the height"));
        }
        let points: Vec<([f64; 2], f64)> = corners.iter().map(|c| (c.0, c.1)).collect();
        if let Some(i) = (0..points.len()).find(|i| points[*i].0 == points[(i + 1) % points.len()].0) {
            return Err(Diag::error("E021", "this point is the same as the next one")
                .at(corners[i].2)
                .help("the outline closes by itself: leave out the second one"));
        }
        Loop::rounded(&points).map_err(|i| {
            Diag::error("E021", "there is no room for this round corner")
                .at(corners[i].2)
                .help("its arc would begin beyond the next corner: make the radius smaller")
        })
    }

    /// `flange wall 30mm on base.right up radius 2mm turn 60deg wide 20mm at 12mm`
    fn flange(&mut self, n: &Node, span: &Span) -> Read<()> {
        let mut a = Args::new(n);
        let name = a.word("a name")?;
        let length_mm = a.size()?;
        a.expect("on")?;
        let at = a.next("a side of a sheet")?;
        let example = "for example `flange wall 30mm on base.right up`";
        let (on, side) = path(at)
            .as_deref()
            .and_then(|p| p.rsplit_once('.'))
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .ok_or_else(|| wrong(at, "a side of a sheet").help(example))?;
        let up = a.one_of("which way it is bent", &[("up", true), ("down", false)])?;
        let mut f = Flange {
            name: name.into(),
            on,
            side,
            length_mm,
            up,
            angle_deg: 90.0,
            radius_mm: 0.0,
            thick_mm: 0.0,
            wide_mm: 0.0,
            beside_mm: 0.0,
        };
        let Some(edge) = self.solid.edge_of(&f) else {
            return Err(Diag::error("E021", format!("{}.{} is no edge of a sheet", f.on, f.side))
                .at(&at.span)
                .help("a flange begins at `left`, `right`, `front` or `back` of an earlier `box` that lies flat, or of another flange"));
        };
        (f.thick_mm, f.radius_mm, f.wide_mm) = (edge.thick_mm, edge.thick_mm, edge.long_mm);
        if a.eat("radius") {
            f.radius_mm = a.size()?;
        }
        if a.eat("turn") {
            let angle = a.next("an angle")?;
            f.angle_deg = quantity(angle, Unit::Degree)?;
            if !(1.0..=135.0).contains(&f.angle_deg) {
                return Err(Diag::error("E021", "a flange is turned by 1 to 135 degrees")
                    .at(&angle.span)
                    .help("with `up` or `down` the angle has no sign; 90deg stands upright"));
            }
        }
        if a.eat("wide") {
            f.wide_mm = a.size()?;
        }
        if a.eat("at") {
            let place = a.peek();
            let to = a.mm()?;
            let right = edge.at.direction([1.0, 0.0, 0.0]);
            let Some(axis) = (0..3).find(|i| right[*i].abs() == 1.0) else {
                return Err(Diag::error("E021", "this edge runs along none of the axes x, y and z")
                    .at_opt(place.map(|p| &p.span))
                    .help("leave out `at`: the flange is in the middle"));
            };
            f.beside_mm = (to - edge.at.at_mm[axis]) * right[axis];
        }
        a.done()?;
        if f.beside_mm.abs() + f.wide_mm / 2.0 > edge.long_mm / 2.0 + 1e-9 {
            let what = format!("the flange reaches beyond the edge, which is {} mm long", edge.long_mm);
            return Err(Diag::error("E021", what)
                .at(span)
                .help("make it less `wide`, or move it with `at`, the middle of the flange along x, y or z"));
        }
        if f.straight_mm() < 1e-3 {
            let what = format!("nothing of this flange is left beyond its bend, which takes {:.2} mm", f.setback_mm());
            return Err(Diag::error("E021", what).at(span).help("make the flange longer or the radius smaller"));
        }
        for (name, work) in f.features(&edge) {
            self.solid.features.push(Feature { name, work, span: Some(span.clone()) });
        }
        self.solid.flanges.push(f);
        Ok(())
    }

    /// `hole mount 5.5mm in foot.top through at 30mm 8mm, 52mm 8mm`
    fn hole<'n>(&self, a: &mut Args<'n>, frame: &Frame) -> Read<(&'n str, Form, Vec<Pose>, bool)> {
        let name = a.word("a name")?;
        let across = a.size()?;
        let (flat, name_of_side) = if a.eat("in") {
            let (flat, name) = self.side(a.next("a side")?, frame)?;
            (flat, name)
        } else if let Some(depth) = frame.depth {
            (Flat { out: frame.pose, depth }, "the side".to_string())
        } else {
            let at = a.next("`in` and the side it starts in")?;
            return Err(wrong(at, "`in` and the side it starts in").help("for example `hole screw 3.4mm in foot.top through at 10mm 10mm`"));
        };
        let at = a.next("`through` or `depth`")?;
        let through = at.word() == Some("through");
        let depth = match at.word() {
            Some("through") => flat.depth,
            Some("depth") => a.size()?,
            _ => {
                return Err(
                    wrong(at, "`through` or `depth`").help("`through` ends where the feature does; `depth 10mm` goes on into the next")
                );
            }
        };
        let mut outline = vec![[0.0, 0.0]];
        // The head of a screw, sunk with a step or a cone of 90 degrees.
        let at = a.peek();
        let (step, cone) = (a.eat("head"), a.eat("cone"));
        if step || cone {
            let head = a.size()?;
            let deep = if step {
                let word = a.next("`depth`")?;
                if word.word() != Some("depth") {
                    return Err(wrong(word, "`depth` and how deep the head sits"));
                }
                a.size()?
            } else {
                (head - across) / 2.0
            };
            if head <= across || deep >= depth {
                return Err(Diag::error("E021", format!("the head in {name_of_side} leaves nothing of the hole"))
                    .at_opt(at.map(|a| &a.span))
                    .help("it must be wider than the hole and less deep"));
            }
            outline.push([head / 2.0, 0.0]);
            if step {
                outline.push([head / 2.0, deep]);
            }
            outline.push([across / 2.0, deep]);
        } else {
            outline.push([across / 2.0, 0.0]);
        }
        outline.extend([[across / 2.0, depth], [0.0, depth]]);
        let places = places(a, frame, &flat)?;
        // Into the material, seen from outside.
        let inwards = Pose::facing(2, false);
        let places = places.into_iter().map(|p| inwards.then(&p)).collect();
        let form = if step || cone {
            Form::Turned { outline: Loop::polygon(&outline).into() }
        } else {
            Form::Cylinder { radius: across / 2.0, height: depth }
        };
        Ok((name, form, places, through))
    }

    /// A flat side of a feature that has one place, seen from outside.
    fn side(&self, arg: &Arg, frame: &Frame) -> Read<(Flat, String)> {
        let example = "for example `foot.top`";
        let Some(path) = path(arg) else { return Err(wrong(arg, "a side of a feature").help(example)) };
        let Some((name, side)) = path.rsplit_once('.') else {
            return Err(wrong(arg, "a side of a feature").help(format!("say which one: `{path}.top`")));
        };
        let full = format!("{}{name}", frame.prefix);
        let Some(feature) = self.solid.features.iter().find(|f| f.name == full) else {
            let names: Vec<&str> = self.solid.features.iter().map(|f| f.name.as_str()).collect();
            let known = if names.is_empty() { "add a form first".into() } else { format!("made before it are {}", names.join(", ")) };
            return Err(Diag::error("E030", format!("no feature before this one is called {name}")).at(&arg.span).help(known));
        };
        let (form, places) = match &feature.work {
            Work::Add { form, places } | Work::Cut { form, places } => (form, places),
            _ => return Err(Diag::error("E021", format!("{name} has no flat side")).at(&arg.span)),
        };
        let Some(flat) = form.flat(side) else {
            let sides = ["top", "bottom", "left", "right", "front", "back"].into_iter().filter(|s| form.flat(s).is_some());
            let sides = sides.collect::<Vec<_>>().join(", ");
            let d = Diag::error("E021", format!("{name} has no flat side {side}")).at(&arg.span);
            return Err(d.help(if sides.is_empty() {
                "a hole starts in a flat side; elsewhere use `cut cylinder .. along x`".into()
            } else {
                format!("its flat sides are {sides}; elsewhere use `cut cylinder .. along x`")
            }));
        };
        let [one] = places[..] else {
            return Err(Diag::error("E021", format!("{name} stands at {} places, so its side is not one", places.len()))
                .at(&arg.span)
                .help("make one feature for each place, or use `cut cylinder`"));
        };
        if let Work::Cut { .. } = feature.work {
            return Err(Diag::error("E021", format!("{path} is where material was cut away"))
                .at(&arg.span)
                .help("start in the side of a form that was added, and go deeper"));
        }
        let flat = Flat { out: flat.out.then(&one), ..flat };
        Ok((flat, path))
    }

    /// `front: Ball6811 { in bar.top at 0mm 0mm }`
    fn part(&mut self, i: &Instance, span: &Span) -> Read<()> {
        let t = (self.find)(&i.ty)?;
        let Some(mount) = &t.mount else {
            return Err(Diag::error("E021", format!("{} does not say how it is mounted", t.def.name))
                .at(&i.ty.span)
                .help("its package needs a `mount` block with the holes it wants"));
        };
        if !i.args.is_empty() {
            return Err(Diag::error("E021", format!("{} takes no arguments in a solid", t.def.name)).at(&i.args[0].span));
        }
        let whole = Frame { prefix: String::new(), pose: Pose::default(), depth: None };
        let mut sides = Vec::new();
        for s in i.block.as_deref().unwrap_or(&[]) {
            match &s.kind {
                StmtKind::Node(n) if n.head.text == "in" => {
                    let mut a = Args::new(n);
                    let (flat, _) = self.side(a.next("a side")?, &whole)?;
                    let mut turn = 0.0;
                    let places = places(&mut a, &whole, &flat)?;
                    if a.eat("turn") {
                        turn = quantity(a.next("an angle")?, Unit::Degree)?;
                    }
                    a.done()?;
                    let turn = Pose::default().turned([0.0, 0.0, 1.0], turn);
                    sides.extend(places.into_iter().map(|p| (turn.then(&p), flat.depth)));
                }
                StmtKind::Node(n) => return Err(unknown(&n.head, "the place of a part", &["in"])),
                _ => return Err(Diag::error("E020", "only `in` stands here").at(&s.span)),
            }
        }
        let [(pose, depth)] = sides[..] else {
            return Err(Diag::error("E021", format!("{} needs exactly one place", i.name.text))
                .at(&i.name.span)
                .help(format!("for example `{}: {} {{ in plate.top at 0mm 0mm }}`", i.name.text, i.ty.text)));
        };
        let frame = Frame { prefix: format!("{}.", i.name.text), pose, depth: Some(depth) };
        for s in mount {
            let StmtKind::Node(n) = &s.kind else { continue };
            // What is wrong in it was said where the part is defined, except what depends on the side.
            self.feature(n, span, &frame, "`mount`", MOUNT_WORDS)?;
        }
        self.solid.bought.push(Bought { name: i.name.text.clone(), package: t.def.package.clone(), part: t.def.name.clone(), pose });
        Ok(())
    }
}

impl Reader<'_> {
    /// `gear drive ring of Reducer in body.top at 0mm 0mm turn 10deg`
    fn gear(&mut self, n: &Node, span: &Span) -> Read<()> {
        let mut a = Args::new(n);
        let name = a.word("a name")?;
        let part = a.one_of("a part of the gear", GEAR_PARTS)?;
        a.expect("of")?;
        let of = a.next("a gear")?;
        let gear = of.word().and_then(|w| self.gears.iter().find(|g| g.name == w)).ok_or_else(|| {
            let names: Vec<&str> = self.gears.iter().map(|g| g.name.as_str()).collect();
            let known =
                if names.is_empty() { "define one: `gear Reducer { .. }`".into() } else { format!("defined are {}", names.join(", ")) };
            Diag::error("E030", "there is no such gear").at(&of.span).help(known)
        })?;
        let whole = Frame { prefix: String::new(), pose: Pose::default(), depth: None };
        let cuts = matches!(part, GearPart::Ring | GearPart::Output);
        let (mut pose, mut depth) = (Pose::default(), 0.0);
        if a.eat("in") {
            let side = a.next("a side")?;
            let (flat, path) = self.side(side, &whole)?;
            let [one] = places(&mut a, &whole, &flat)?[..] else {
                return Err(Diag::error("E021", format!("{name} needs exactly one place")).at(&side.span));
            };
            (pose, depth) = (one, flat.depth);
            let [floor, seat] = gear.seats_mm();
            let deep = match part {
                GearPart::Ring => gear.depth_mm() + floor,
                GearPart::Output => seat,
                _ => 0.0,
            };
            if deep >= depth {
                return Err(Diag::error("E021", format!("{name} goes {deep:.1} mm deep and {path} is only {depth:.1} mm thick"))
                    .at(&side.span)
                    .help("make the form thicker, or the pins in the gear shorter"));
            }
        } else if cuts {
            return Err(Diag::error("E021", format!("{name} is cut into something"))
                .at(&n.head.span)
                .help("say in which side, for example `in body.top`"));
        }
        if a.eat("turn") {
            let turn = Pose::default().turned([0.0, 0.0, 1.0], quantity(a.next("an angle")?, Unit::Degree)?);
            pose = turn.then(&pose);
        }
        a.done()?;
        for (own, mut work) in gear.features(part, depth) {
            if let Work::Add { places, .. } | Work::Cut { places, .. } = &mut work {
                for p in places {
                    *p = p.then(&pose);
                }
            }
            self.push(&whole, &format!("{name}.{own}"), work, span);
        }
        // The ring is spoken of from its floor, everything else from the side it stands on.
        let pose = if part == GearPart::Ring { Pose::at(0.0, 0.0, -gear.depth_mm()).then(&pose) } else { pose };
        self.solid.geared.push(Geared { name: name.into(), gear: gear.name.clone(), part, pose });
        Ok(())
    }
}

impl Reader<'_> {
    /// `hold foot.bottom screws.side`
    /// `thin window 0.6mm`
    fn thin(&mut self, n: &Node) -> Read<()> {
        let mut a = Args::new(n);
        let at = a.next("a feature of the solid")?;
        let name = at.word().ok_or_else(|| wrong(at, "a feature of the solid"))?.to_string();
        if !self.solid.features.iter().any(|f| f.name == name) {
            let known: Vec<&str> = self.solid.features.iter().map(|f| f.name.as_str()).collect();
            return Err(Diag::error("E030", format!("no feature is called {name}"))
                .at(&at.span)
                .help(format!("it stands after the feature that it is about; so far there are {}", known.join(", "))));
        }
        if self.solid.thin.iter().any(|t| t.0 == name) {
            return Err(Diag::error("E041", format!("`thin {name}` is given twice")).at(&at.span).help("keep one of them"));
        }
        let least = a.size()?;
        a.done()?;
        self.solid.thin.push((name, least));
        Ok(())
    }

    fn hold(&mut self, n: &Node) -> Read<()> {
        let mut a = Args::new(n);
        let mut held = Vec::new();
        while held.is_empty() || a.peek().is_some_and(|p| p.word() != Some("with")) {
            held.push(side_of(a.next("a side of a feature")?)?);
        }
        if a.eat("with") {
            let at = a.next("a screw in quotes")?;
            let wide = at.str().and_then(|w| w.strip_prefix('M')).and_then(|w| w.parse::<f64>().ok());
            let wide_mm = wide.filter(|w| THREADS.iter().any(|t| t.wide_mm == *w)).ok_or_else(|| {
                let known: Vec<String> = THREADS.iter().map(|t| format!("\"M{}\"", t.wide_mm)).collect();
                wrong(at, "a screw in quotes").help(format!("one of {}", known.join(", ")))
            })?;
            let at = a.next("the class of the screws in quotes")?;
            let class = at.str().filter(|c| CLASSES.contains(c)).ok_or_else(|| {
                wrong(at, "the class of the screws in quotes")
                    .help(format!("one of {}; it stands on the head", CLASSES.map(|c| format!("{c:?}")).join(", ")))
            })?;
            let (mut into, mut deep_mm) = (None, 0.0);
            if a.eat("into") {
                into = Some(material(a.next("a material in quotes")?)?.name.to_string());
                deep_mm = a.size()?;
            }
            self.solid.screwed.extend(held.iter().map(|on| Screwed {
                on: on.clone(),
                wide_mm,
                class: class.into(),
                into: into.clone(),
                deep_mm,
            }));
        }
        self.solid.held.extend(held);
        a.done()
    }

    /// `load tip 200N along back z on boss.side`, or a torque: `load twist 5Nm along x on boss.side`
    fn load(&mut self, n: &Node, span: &Span) -> Read<()> {
        let mut a = Args::new(n);
        let name = a.word("a name")?;
        let turns = a.peek().and_then(Arg::num).is_some_and(|q| q.unit == Unit::NewtonMetre);
        let size = a.positive(if turns { Unit::NewtonMetre } else { Unit::Newton })?;
        a.expect("along")?;
        let (axis, forwards) = axis(&mut a)?;
        let mut way = [0.0; 3];
        way[axis] = if forwards { size } else { -size };
        a.expect("on")?;
        let on = sides(&mut a)?;
        a.done()?;
        let push = if turns { Push::Torque(way) } else { Push::Force(way) };
        self.solid.loads.push(Load { name: name.into(), push, on, span: Some(span.clone()) });
        Ok(())
    }
}

/// One side or more, or whole features.
fn sides(a: &mut Args) -> Read<Vec<String>> {
    let mut out = Vec::new();
    while out.is_empty() || a.peek().is_some() {
        out.push(side_of(a.next("a side of a feature")?)?);
    }
    Ok(out)
}

fn side_of(one: &Arg) -> Read<String> {
    path(one).ok_or_else(|| wrong(one, "a side of a feature").help("for example `foot.bottom`"))
}

fn material(at: &Arg) -> Read<Material> {
    at.str().and_then(Material::named).ok_or_else(|| {
        let names = MATERIALS.map(|m| format!("{:?}", m.name));
        wrong(at, "a material").help(format!("one of {}", names.join(", ")))
    })
}

/// `foot.top`, or `front.seat`.
pub(crate) fn path(arg: &Arg) -> Option<String> {
    if let Value::Path(p) = &arg.value { Path::dotted(p) } else { None }
}

pub(crate) fn point(a: &mut Args) -> Read<[f64; 3]> {
    Ok([a.mm()?, a.mm()?, a.mm()?])
}

/// `x`, or `back x` for the other way: a dash belongs to numbers only.
pub(crate) fn axis(a: &mut Args) -> Read<(usize, bool)> {
    let back = a.eat("back");
    let (axis, _) = a.one_of("an axis", AXES)?;
    Ok((axis, !back))
}

/// `0.67 -0.06 -0.74`, a direction of any length that comes out as one of length 1. None if no number stands there.
pub(crate) fn askew(a: &mut Args) -> Read<Option<[f64; 3]>> {
    let Some(at) = a.peek().filter(|x| x.num().is_some()) else { return Ok(None) };
    let mut one = || quantity(a.next("a direction of three numbers")?, Unit::One);
    let way = [one()?, one()?, one()?];
    let long = way.iter().map(|v| v * v).sum::<f64>().sqrt();
    if long < 1e-9 || !long.is_finite() {
        return Err(wrong(at, "a direction").help("`0 0 0` points nowhere"));
    }
    Ok(Some(way.map(|v| v / long)))
}

/// Pairs of sides.
fn edges(a: &mut Args, frame: &Frame) -> Read<Vec<Between>> {
    let mut out = Vec::new();
    while a.peek().is_some() {
        let mut one = || {
            let arg = a.next("the other side of the edge")?;
            let p = path(arg).ok_or_else(|| wrong(arg, "a side").help("an edge is where two sides meet: `wall.right foot.top`"))?;
            Ok(format!("{}{p}", frame.prefix))
        };
        out.push(Between(one()?, one()?));
    }
    Ok(out)
}

/// `at 10mm 10mm, 30mm 10mm`, `ring 6 across 48mm [start 30deg] [at ..]` or
/// `grid 2 x 2 by 31mm x 31mm [at ..]`: poses on the side, z outwards.
fn places(a: &mut Args, frame: &Frame, flat: &Flat) -> Read<Vec<Pose>> {
    // Offsets on the side as somebody sees it who looks at it.
    let mut pattern = vec![[0.0, 0.0]];
    if a.eat("ring") {
        let count = a.some("how many")?;
        a.expect("across")?;
        let across = a.size()?;
        let start = if a.eat("start") { quantity(a.next("an angle")?, Unit::Degree)? } else { 0.0 };
        pattern = (0..count)
            .map(|i| {
                let angle = (start + 360.0 * f64::from(i) / f64::from(count)).to_radians();
                [across / 2.0 * angle.cos_(), across / 2.0 * angle.sin_()]
            })
            .collect();
    } else if a.eat("grid") {
        let nx = a.some("how many")?;
        a.eat("x");
        let ny = a.some("how many")?;
        a.expect("by")?;
        let (dx, dy) = a.size2()?;
        let step = |i: u32, n: u32, d: f64| (f64::from(i) - f64::from(n - 1) / 2.0) * d;
        pattern = (0..ny).flat_map(|j| (0..nx).map(move |i| [step(i, nx, dx), step(j, ny, dy)])).collect();
    }
    if pattern.len() > 1000 {
        return Err(Diag::error("E021", "more than 1000 places").at_opt(a.peek().map(|p| &p.span)));
    }
    let out = flat.out;
    let normal = out.direction([0.0, 0.0, 1.0]);
    // The side of a mount has its own axes, and so has one that looks along none of the solid's.
    let straight = (0..3).find(|i| frame.depth.is_none() && normal[*i].abs() == 1.0);
    let mut middles = Vec::new();
    if a.eat("at") {
        while a.peek().is_some_and(|p| matches!(p.value, Value::Num(_))) {
            let (u, v) = (a.mm()?, a.mm()?);
            middles.push(match straight {
                Some(axis) => {
                    let mut p = [u, v, 0.0];
                    p[axis..].rotate_right(1);
                    p[axis] = out.at_mm[axis];
                    p
                }
                None => out.point([u, v, 0.0]),
            });
        }
    }
    if middles.is_empty() {
        middles.push(out.at_mm);
    }
    let face = match straight {
        Some(axis) => Pose::facing(axis, normal[axis] > 0.0),
        None => out,
    };
    Ok(middles
        .iter()
        .flat_map(|m| pattern.iter().map(|[x, y]| Pose { at_mm: Pose { at_mm: *m, ..face }.point([*x, *y, 0.0]), ..face }))
        .collect())
}
