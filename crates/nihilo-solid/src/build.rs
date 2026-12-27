use crate::drawn::{self, Read};
use crate::kernel::{Marked, Refusal, Shaped};
use crate::names::{self, Wanted};
use nihilo_ir::solid::{Between, Drawn, Feature, Form, Loop, Outline, Pose, SolidSpec, Work};
use nihilo_ir::{Diag, Rgb};

/// An exact solid. Millimetres.
#[derive(Clone, Debug)]
pub struct Solid {
    pub name: String,
    /// `#rrggbb`
    pub color: String,
    shape: Shape,
    /// What the reader of a file had to mend to close it.
    pub(crate) healed: Option<String>,
    volume: f64,
    area: f64,
    centre: [f64; 3],
    inertia: [[f64; 3]; 3],
}

#[derive(Clone, Debug)]
enum Shape {
    Exact(Box<Shaped>),
    /// Out of a file that has no more.
    Mesh(Mesh),
}

/// What a body weighs and how that is spread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mass {
    pub kg: f64,
    pub centre_mm: [f64; 3],
    /// xx yy zz xy xz yz about the centre, in kg m2; the last three are the elements of the
    /// tensor, minus the integral of the product.
    pub inertia: [f64; 6],
}

/// Triangles that enclose a solid, seen counter-clockwise from outside. Millimetres.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub corners: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

/// Volumes closer than this, in proportion, are the same: the feature did nothing.
const SAME: f64 = 1e-9;

/// Makes the features one after the other. An error names the one that cannot be made.
pub fn build(spec: &SolidSpec) -> Result<Solid, Diag> {
    if let Some(d) = spec.drawn() {
        return from_file(spec, d);
    }
    match make(spec, false) {
        // Something is wrong with the whole: look again after every feature, to say with which.
        Err(e) if e.subject.first() == Some(&spec.name) => make(spec, true),
        done => done,
    }
}

fn from_file(spec: &SolidSpec, d: &Drawn) -> Result<Solid, Diag> {
    // Holes beside it are in the file already.
    let own = |f: &&Feature| !matches!(f.work, Work::Cut { form: Form::Cylinder { .. } | Form::Turned { .. }, .. });
    let [feature] = spec.features.iter().filter(own).collect::<Vec<_>>()[..] else {
        return Err(Diag::error("M003", format!("{} is more than what is in {}", spec.name, d.file))
            .about(&spec.name)
            .help("a solid from a file is taken as it is: do the rest in the program that drew it"));
    };
    let (shape, healed, m) = match drawn::read(&spec.name, feature, d)? {
        Read::Mesh(mesh) => {
            let m = drawn::measure(&mesh);
            (Shape::Mesh(mesh), None, m)
        }
        Read::Exact(shaped, healed) => {
            let m = shaped.measure().map_err(|e| broken(&spec.name, &e))?;
            (Shape::Exact(shaped), healed, m)
        }
    };
    let (name, color) = (spec.name.clone(), spec.color.clone());
    Ok(Solid { name, color, shape, healed, volume: m.volume, area: m.area, centre: m.centre, inertia: m.inertia })
}

fn make(spec: &SolidSpec, careful: bool) -> Result<Solid, Diag> {
    let mut shape = Shaped::default();
    let mut volume = 0.0;
    for (i, f) in spec.features.iter().enumerate() {
        let context = Context { spec, feature: f, index: i };
        if spec.features[..i].iter().any(|g| g.name == f.name) {
            return Err(context.error("has the name of an earlier feature").help("give every feature its own name"));
        }
        if matches!(&f.work, Work::Add { places, .. } | Work::Cut { places, .. } if places.is_empty()) {
            return Err(context.error("has no place").help("say where it stands"));
        }
        if !sound(&f.work) {
            return Err(context.refused(&Refusal::Number));
        }
        let done = match &f.work {
            Work::Add { form, places } => shape.add(i, form, places),
            Work::Cut { form, places } => shape.cut(i, form, places),
            // Such a solid does not come here.
            Work::File(d) => return Err(context.error(format!("takes {} as it is", d.file))),
            Work::Round { edges, radius: size } | Work::Bevel { edges, size } => {
                if edges.is_empty() {
                    return Err(context.error("names no edges").help("say between which sides, such as `plate.side` and `plate.top`"));
                }
                let pairs = edges.iter().map(|Between(a, b)| Ok((context.wanted(a)?, context.wanted(b)?)));
                let pairs = pairs.collect::<Result<Vec<_>, Diag>>()?;
                match shape.soften(i, &pairs, *size, matches!(f.work, Work::Round { .. })) {
                    Ok(Ok(())) => Ok(()),
                    Ok(Err(pair)) => {
                        let Between(a, b) = &edges[pair];
                        return Err(context
                            .error(format!("finds no edge at which {a} meets {b}"))
                            .help("name two sides that touch; an earlier cut may have removed the edge"));
                    }
                    Err(e) => Err(e),
                }
            }
        };
        done.and_then(|()| shape.verify(careful)).map_err(|e| context.refused(&e))?;
        let now = shape.measure().map_err(|e| context.refused(&e))?.volume;
        if (now - volume).abs() <= SAME * volume.max(1.0) {
            return Err(context.error("changes nothing").help(match f.work {
                Work::Add { .. } => "it lies wholly inside of what is there already: move it, or leave it out",
                Work::Cut { .. } => "it lies wholly outside of the solid: check its place, and that its axis points into the material",
                _ => "make it larger, or leave it out",
            }));
        }
        volume = now;
    }
    if shape.is_empty() {
        return Err(Diag::error("M003", format!("{} has no features", spec.name)).about(&spec.name).help("add a first form to it"));
    }
    let fail = |e: Refusal| broken(&spec.name, &e);
    shape.verify(true).map_err(fail)?;
    let m = shape.measure().map_err(fail)?;
    let pieces = shape.pieces().map_err(fail)?;
    if pieces != 1 {
        return Err(Diag::error("M003", format!("{} falls into {pieces} pieces", spec.name))
            .about(&spec.name)
            .help("let what is added reach into the rest by a little, or make two solids of it"));
    }
    let (name, color) = (spec.name.clone(), spec.color.clone());
    Ok(Solid {
        name,
        color,
        shape: Shape::Exact(Box::new(shape)),
        healed: None,
        volume: m.volume,
        area: m.area,
        centre: m.centre,
        inertia: m.inertia,
    })
}

/// Whether every number is one, and every length above zero.
fn sound(work: &Work) -> bool {
    let above = |v: f64| v.is_finite() && v > 0.0;
    let point = |p: &[f64; 2]| p.iter().all(|v| v.is_finite());
    let closed = |l: &Loop| match l {
        Loop::Circle { centre, radius } => point(centre) && above(*radius),
        Loop::Path { start, pieces } => point(start) && pieces.iter().all(|p| point(&p.to) && p.via.as_ref().is_none_or(point)),
    };
    let outline = |o: &Outline| std::iter::once(&o.outer).chain(&o.holes).all(closed);
    match work {
        Work::Round { radius: size, .. } | Work::Bevel { size, .. } => above(*size),
        Work::File(_) => true,
        Work::Add { form, places } | Work::Cut { form, places } => {
            let form = match form {
                Form::Box { low, high } => (0..3).all(|i| above(high[i] - low[i]) && low[i].is_finite()),
                Form::Cylinder { radius, height } => above(*radius) && above(*height),
                Form::Prism { outline: o, height } => outline(o) && above(*height),
                Form::Turned { outline: o } => outline(o),
            };
            let place = |p: &Pose| p.at_mm.iter().chain(&p.quat).all(|v| v.is_finite()) && p.quat.iter().any(|v| *v != 0.0);
            form && places.iter().all(place)
        }
    }
}

fn broken(name: &str, e: &Refusal) -> Diag {
    let why = if let Refusal::Other(why) = e { why.lines().next().unwrap_or_default() } else { "it is empty" };
    Diag::error("M003", format!("{name} cannot be made: {why}"))
        .about(name)
        .help("change the last feature a little; the geometry program has no answer for exactly this")
}

/// What `plate.top` or `plate` means among these features, or what is wrong with it and what helps.
pub(crate) fn wanted(features: &[Feature], path: &str) -> Result<Wanted, (String, String)> {
    let find = |name: &str| features.iter().position(|f| f.name == name);
    // Names have dots of their own: `front.seat` is what a part called `front` asked for.
    let (feature, name, side) = match (find(path), path.rsplit_once('.')) {
        (Some(i), _) => (Some(i), path, None),
        (None, Some((name, side))) => (find(name), name, Some(side)),
        (None, None) => (None, path, None),
    };
    let Some(feature) = feature else {
        let names: Vec<&str> = features.iter().map(|f| f.name.as_str()).collect();
        let help = format!("the features before it are {}", names.join(", "));
        return Err((format!("speaks of {name}, which is no earlier feature"), help));
    };
    let form = match &features[feature].work {
        Work::Add { form, .. } | Work::Cut { form, .. } => Some(form),
        _ => None,
    };
    let which = match side {
        None => None,
        Some(s) => Some(names::side(form, s).ok_or_else(|| {
            let known = names::sides(form);
            let help = if known.is_empty() { format!("say only {name}") } else { format!("its sides are {}", known.join(", ")) };
            (format!("speaks of {path}, but {name} has no side {s}"), help)
        })?),
    };
    Ok(Wanted { feature, side: which })
}

struct Context<'a> {
    spec: &'a SolidSpec,
    feature: &'a Feature,
    index: usize,
}

impl Context<'_> {
    fn error(&self, what: impl std::fmt::Display) -> Diag {
        let path = format!("{}/{}", self.spec.name, self.feature.name);
        Diag::error("M003", format!("{path} {what}")).about(path).at_opt(self.feature.span.as_ref())
    }

    /// `plate.top`, of a feature made before this one.
    fn wanted(&self, path: &str) -> Result<Wanted, Diag> {
        wanted(&self.spec.features[..self.index], path).map_err(|(what, help)| self.error(what).help(help))
    }

    fn refused(&self, e: &Refusal) -> Diag {
        let soft = matches!(self.feature.work, Work::Round { .. } | Work::Bevel { .. });
        match e {
            Refusal::Outline(why) => {
                self.error(format!("has an outline that encloses nothing: {why}")).help("let it close without crossing or touching itself")
            }
            Refusal::Number => self.error("has a length that is not above zero").help("give radius, height and size above zero"),
            Refusal::Empty => self.error("leaves nothing of the solid").help("add a form first, and cut away less than all of it"),
            Refusal::Touching => self
                .error("only touches the solid along a line or in a point")
                .help("let it reach into the material, or keep away from it, by a tenth of a millimetre at least"),
            Refusal::TooLarge => self
                .error("does not fit between the edges next to it")
                .help("make it smaller than the distance to the next edge and than half the thickness"),
            Refusal::Corner => self
                .error("meets a corner that it has no shape for")
                .help("round all edges that meet there in one feature, or stop before the corner"),
            Refusal::Other(why) => {
                let why = why.lines().next().unwrap_or_default();
                let help = if soft {
                    "try another size, or round before cutting the holes next to it"
                } else {
                    "move or resize it by a tenth of a millimetre, so that surfaces that nearly touch do not"
                };
                self.error(format!("cannot be made: {why}")).help(help)
            }
        }
    }
}

impl Solid {
    /// Whether it has surfaces and not only triangles, as a STEP file wants them.
    pub fn is_exact(&self) -> bool {
        matches!(self.shape, Shape::Exact(_))
    }

    fn exact(&self) -> Result<&Shaped, Diag> {
        match &self.shape {
            Shape::Exact(s) => Ok(s),
            Shape::Mesh(_) => {
                Err(Diag::error("M016", format!("{} is triangles, of which no STEP file and no load can be computed", self.name))
                    .about(&self.name)
                    .help("save it as STEP in the program that drew it"))
            }
        }
    }

    pub(crate) fn marked(&self, error_mm: f64, sides: &[Vec<Wanted>]) -> Result<Marked, Diag> {
        self.exact()?.marked(error_mm, sides).map_err(|e| broken(&self.name, &e))
    }

    /// Cubic millimetres.
    pub fn volume(&self) -> f64 {
        self.volume
    }

    /// Square millimetres of all its faces.
    pub fn area(&self) -> f64 {
        self.area
    }

    pub fn centre(&self) -> [f64; 3] {
        self.centre
    }

    /// Made of something with so many grams per cubic centimetre throughout.
    pub fn mass(&self, density: f64) -> Mass {
        let kg_per_mm3 = density * 1e-6;
        let i = self.inertia;
        let tensor = [i[0][0], i[1][1], i[2][2], i[0][1], i[0][2], i[1][2]];
        Mass { kg: self.volume * kg_per_mm3, centre_mm: self.centre, inertia: tensor.map(|v| v * kg_per_mm3 * 1e-6) }
    }

    /// Lowest and highest corner of the box around it.
    pub fn bounds(&self) -> Result<([f64; 3], [f64; 3]), Diag> {
        match &self.shape {
            Shape::Exact(s) => s.bounds().map_err(|e| broken(&self.name, &e)),
            Shape::Mesh(m) => Ok(drawn::ends(m)),
        }
    }

    /// STEP, AP214, in millimetres. Equal solids give equal files.
    pub fn step(&self) -> Result<String, Diag> {
        let rgb = Rgb::parse(&self.color).map(|c| c.0.map(|part| f64::from(part) / 255.0));
        self.exact()?.step(&self.name, rgb).map_err(|e| broken(&self.name, &e))
    }

    /// Many solids in one file, in groups that have a name and a place.
    pub fn scene(name: &str, solids: &[&Solid], groups: &[Group]) -> Result<String, Diag> {
        let rgb = |s: &Solid| Rgb::parse(&s.color).map(|c| c.0.map(|part| f64::from(part) / 255.0));
        let all: Vec<_> = solids.iter().map(|s| Ok((s.exact()?, s.name.as_str(), rgb(s)))).collect::<Result<_, Diag>>()?;
        Shaped::scene(name, &all, groups).map_err(|e| broken(name, &e))
    }

    /// The same, with a number for the face that each triangle lies on and the feature that the
    /// face is from.
    pub(crate) fn faceted(&self, error_mm: f64) -> Result<(Mesh, Vec<(usize, usize)>), Diag> {
        match &self.shape {
            Shape::Exact(s) => s.faceted(error_mm).map_err(|e| broken(&self.name, &e)),
            Shape::Mesh(m) => Ok((m.clone(), (0..m.triangles.len()).map(|i| (i, 0)).collect())),
        }
    }

    /// Triangles that lie no farther than `error_mm` from it; those of a file as they are.
    pub fn mesh(&self, error_mm: f64) -> Result<Mesh, Diag> {
        match &self.shape {
            Shape::Exact(s) => s.mesh(error_mm).map_err(|e| broken(&self.name, &e)),
            Shape::Mesh(m) => Ok(m.clone()),
        }
    }
}

/// Of a scene: what it is called, where it stands, and which solids are in it, each by its index and at a place in the group.
pub type Group = (String, Pose, Vec<(usize, Pose)>);

impl Mesh {
    /// Cubic millimetres.
    pub fn volume(&self) -> f64 {
        let of = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|i| self.corners[i as usize]);
            a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])
        };
        self.triangles.iter().map(of).sum::<f64>() / 6.0
    }

    /// Binary STL.
    pub fn stl(&self, name: &str) -> Vec<u8> {
        let mut out = vec![0; 80];
        // A file that begins with "solid" is taken for text by some programs.
        for (to, from) in out.iter_mut().zip(format!("nihilo {name}").bytes()) {
            *to = from;
        }
        out.extend((self.triangles.len() as u32).to_le_bytes());
        for t in &self.triangles {
            let [a, b, c] = t.map(|i| self.corners[i as usize]);
            let (u, v) = ([0, 1, 2].map(|k| b[k] - a[k]), [0, 1, 2].map(|k| c[k] - a[k]));
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let l = n.iter().map(|v| v * v).sum::<f64>().sqrt();
            let n = if l > 0.0 { n.map(|v| v / l) } else { n };
            for v in [n, a, b, c].into_iter().flatten() {
                out.extend((v as f32).to_le_bytes());
            }
            out.extend([0, 0]);
        }
        out
    }
}
