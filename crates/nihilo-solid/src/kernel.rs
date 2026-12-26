//! The only place that knows the geometry kernel. Everything goes in as plain numbers and
//! comes out as such; every face remembers which side of which feature it belongs to.

use crate::names::{Side, Tag, Wanted};
use crate::{Group, Mesh};
use arris::check::{Level, check};
use arris::geom::{Profile, ProfileLoop, ProfileSegment, Surface};
use arris::io::step::{self, Occurrence, ProductTree};
use arris::math::{Axis, Control, Frame, Isometry, Point2, Point3, Vec3};
use arris::mesh::tessellate;
use arris::ops::{self, BlendReason, BooleanReason, InputReason, OpError, Reason, measure, query};
use arris::topo::entity::BodyKind;
use arris::topo::provenance::{Role, SweepPart};
use arris::topo::{Body, Edge, EntityId, FaceId, Model, Orientation, Provenance, Shape};
use nihilo_ir::solid::{Form, Loop, Outline, Pose};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

/// Why the kernel did not make something.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Refusal {
    /// The outline crosses itself, does not close or encloses nothing.
    Outline(String),
    /// Something is not a number, or a length is not positive.
    Number,
    /// Nothing is left.
    Empty,
    /// Two things only touch along a line or in a point.
    Touching,
    TooLarge,
    Corner,
    /// It has no formula for this, or doubts its own result.
    Other(String),
}

impl From<OpError> for Refusal {
    fn from(e: OpError) -> Refusal {
        match e {
            OpError::Profile(p) => Refusal::Outline(p.to_string()),
            OpError::Degenerate { reason: Reason::Input(InputReason::NonManifold), .. } => Refusal::Touching,
            OpError::Degenerate { reason: Reason::Input(_), .. } => Refusal::Number,
            OpError::Degenerate { reason: Reason::Boolean(BooleanReason::Empty), .. } => Refusal::Empty,
            OpError::Degenerate { reason: Reason::Boolean(BooleanReason::TangentContact), .. } => Refusal::Touching,
            OpError::Degenerate { reason: Reason::Blend(BlendReason::TooLarge), .. } => Refusal::TooLarge,
            OpError::Degenerate { reason: Reason::Blend(BlendReason::VertexBlend | BlendReason::TangentChain), .. } => Refusal::Corner,
            other => Refusal::Other(other.to_string()),
        }
    }
}

type Made<T> = Result<T, Refusal>;
const RUN: Control<'static> = Control::NONE;

/// Of the reader of STEP: a few seconds. Solids of planes and round faces need a thousandth of it; one free form within another
/// it would not finish in minutes.
const READ_STEPS: u64 = 300_000;
/// Of the triangles by which free forms are measured: a sheet of 2 mm comes out a quarter of a percent off at most.
const FREE_MM: f64 = 0.005;

/// A solid and what its faces are called.
#[derive(Clone, Debug, Default)]
pub(crate) struct Shaped {
    model: Model,
    body: Option<Body>,
    tags: BTreeMap<FaceId, BTreeSet<Tag>>,
}

pub(crate) struct Measured {
    pub volume: f64,
    pub area: f64,
    pub centre: [f64; 3],
    /// About the centre, of density 1.
    pub inertia: [[f64; 3]; 3],
}

fn vector(v: [f64; 3]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}

fn frame(origin: [f64; 3], z: [f64; 3], x: [f64; 3]) -> Made<Frame> {
    Frame::new(Point3::from(vector(origin)), vector(z), vector(x)).map_err(|_| Refusal::Number)
}

fn profile(plane: Frame, outline: &Outline) -> Profile {
    let point = |p: [f64; 2]| Point2::new(p[0], p[1]);
    let line = |l: &Loop| match l {
        Loop::Circle { centre, radius } => ProfileLoop::Circle { center: point(*centre), radius: *radius },
        Loop::Path { start, pieces } => ProfileLoop::Path {
            start: point(*start),
            segments: (pieces.iter())
                .map(|p| match p.via {
                    None => ProfileSegment::LineTo(point(p.to)),
                    Some(via) => ProfileSegment::ArcTo { to: point(p.to), via: point(via) },
                })
                .collect(),
        },
    };
    Profile { plane, outer: line(&outline.outer), holes: outline.holes.iter().map(line).collect() }
}

/// Triangles, the face of each, and for each list of sides whether a face is one of them.
pub(crate) type Marked = (Mesh, Vec<usize>, Vec<Vec<bool>>);

impl Shaped {
    /// The one solid of a STEP file, and what had to be mended in it.
    pub fn read(text: &str) -> Result<(Shaped, Option<String>), String> {
        let mut model = Model::default();
        // The first line: a report of the checker has many.
        let short = |e: &dyn std::fmt::Display| e.to_string().lines().next().unwrap_or_default().to_string();
        let read = step::read(&mut model, text, &step::ReadOptions::default(), &Control::budget(READ_STEPS)).map_err(|e| match e {
            step::ReadError::Interrupted(_) => "its free forms are more than this reader works out".into(),
            e => short(&e),
        })?;
        let mut all = Vec::new();
        for s in read.solids {
            all.push(s.result.map_err(|e| short(&e))?);
        }
        let [one] = &all[..] else {
            return Err(if all.is_empty() { "there is no solid in it".into() } else { format!("there are {} solids in it", all.len()) });
        };
        if model.body(one.body.id).is_ok_and(|b| b.kind() != BodyKind::Solid) {
            return Err("what is in it is a surface, and no solid".into());
        }
        let gap = one.healing.grown.first().map(|g| format!("edges that miss each other by up to {:.4} mm", g.gap));
        let turned = (!one.healing.turned.is_empty()).then(|| format!("{} faces that looked the wrong way", one.healing.turned.len()));
        let healed: Vec<String> = gap.into_iter().chain(turned).collect();
        let healed = (!healed.is_empty()).then(|| healed.join(" and "));
        Ok((Shaped { body: Some(one.body), model, tags: BTreeMap::new() }, healed))
    }

    pub fn is_empty(&self) -> bool {
        self.body.is_none()
    }

    /// One form at one place, and the names of its faces.
    fn form(&mut self, feature: usize, form: &Form, place: &Pose) -> Made<Body> {
        let at = |z: f64| place.point([0.0, 0.0, z]);
        let (z, x) = (place.direction([0.0, 0.0, 1.0]), place.direction([1.0, 0.0, 0.0]));
        let (outline, low, height) = match form {
            Form::Turned { outline } => {
                // Radius to the right and z up, seen against y.
                let plane = frame(place.at_mm, place.direction([0.0, -1.0, 0.0]), x)?;
                let axis = Axis::new(Point3::from(vector(place.at_mm)), vector(z)).map_err(|_| Refusal::Number)?;
                let (body, how) = ops::revolve(&mut self.model, &profile(plane, outline), axis, TAU, &RUN)?;
                self.name(feature, outline, &how);
                return Ok(body);
            }
            Form::Box { low, high } => (Outline::from(Loop::rect([low[0], low[1]], [high[0], high[1]])), low[2], high[2] - low[2]),
            Form::Cylinder { radius, height } => (Loop::circle([0.0; 2], *radius).into(), 0.0, *height),
            Form::Prism { outline, height } => (outline.clone(), 0.0, *height),
        };
        let (body, how) = ops::extrude(&mut self.model, &profile(frame(at(low), z, x)?, &outline), vector(z), height, &RUN)?;
        self.name(feature, &outline, &how);
        Ok(body)
    }

    /// Remembers what the faces of a new form are called.
    fn name(&mut self, feature: usize, outline: &Outline, how: &Provenance) {
        let mut before = vec![0];
        for l in std::iter::once(&outline.outer).chain(&outline.holes) {
            let pieces = if let Loop::Path { pieces, .. } = l { pieces.len() } else { 1 };
            before.push(before[before.len() - 1] + pieces);
        }
        for origin in how.origins_recorded() {
            let arris::topo::Origin::Role(role) = origin else { continue };
            let side = match role {
                Role::Extrude(SweepPart::StartCap) => Side::Bottom,
                Role::Extrude(SweepPart::EndCap) => Side::Top,
                Role::Extrude(SweepPart::Side { loop_index, segment }) | Role::Revolve(SweepPart::Side { loop_index, segment }) => {
                    Side::Wall(before[loop_index] + segment)
                }
                _ => continue,
            };
            for shape in how.generated_from(role) {
                if let EntityId::Face(f) = shape.id {
                    self.tags.entry(f).or_default().insert(Tag { feature, side });
                }
            }
        }
    }

    /// Carries the names of the faces over an operation. What is new and not made from a face
    /// that has a name belongs to `new`.
    fn follow(&mut self, body: Body, how: &Provenance, new: Option<Tag>) -> Made<()> {
        let mut tags = BTreeMap::new();
        for face in self.model.faces(body).map_err(|e| Refusal::Other(e.to_string()))? {
            let mut mine: BTreeSet<Tag> = self.tags.get(&face.id).cloned().unwrap_or_default();
            // What was cut away left faces that are turned round, and is recorded as such.
            let both = [Orientation::Forward, Orientation::Reversed].map(|o| Shape::new(face.id, o));
            for (_, origin) in both.into_iter().flat_map(|shape| how.origins(shape)) {
                if let arris::topo::Origin::Entity(Shape { id: EntityId::Face(f), .. }) = origin {
                    mine.extend(self.tags.get(&f).into_iter().flatten());
                }
            }
            if mine.is_empty() {
                mine.insert(new.ok_or_else(|| Refusal::Other(format!("{} comes from nowhere", face.id)))?);
            }
            tags.insert(face.id, mine);
        }
        self.tags = tags;
        self.body = Some(body);
        Ok(())
    }

    pub fn add(&mut self, feature: usize, form: &Form, places: &[Pose]) -> Made<()> {
        let mut bodies: Vec<Body> = self.body.into_iter().collect();
        for place in places {
            bodies.push(self.form(feature, form, place)?);
        }
        let (body, how) = match bodies[..] {
            [] => return Err(Refusal::Empty),
            [one] => (one, Provenance::new()),
            _ => ops::fuse_many(&mut self.model, &bodies, &RUN)?,
        };
        self.follow(body, &how, None)
    }

    pub fn cut(&mut self, feature: usize, form: &Form, places: &[Pose]) -> Made<()> {
        let Some(old) = self.body else { return Err(Refusal::Empty) };
        let tools = places.iter().map(|p| self.form(feature, form, p)).collect::<Made<Vec<_>>>()?;
        let (body, how) = ops::cut_many(&mut self.model, old, &tools, &RUN)?;
        self.follow(body, &how, None)
    }

    /// Edges at which a face that fits the one meets a face that fits the other.
    fn edges(&self, a: Wanted, b: Wanted) -> Made<Vec<Edge>> {
        let lost = |e: arris::topo::NotFound| Refusal::Other(e.to_string());
        let Some(body) = self.body else { return Ok(Vec::new()) };
        let fits = |f: FaceId, w: Wanted| self.tags.get(&f).is_some_and(|t| t.iter().any(|t| w.fits(*t)));
        let mut found = Vec::new();
        for edge in self.model.edges(body).map_err(lost)? {
            let uses = self.model.edge_uses(edge.id).map_err(lost)?;
            // Older bodies in the model may share the edge.
            let faces: Vec<FaceId> = uses.iter().map(|u| u.face).filter(|f| self.tags.contains_key(f)).collect();
            let [f, g] = faces[..] else { continue };
            if f != g && (fits(f, a) && fits(g, b) || fits(f, b) && fits(g, a)) {
                found.push(edge);
            }
        }
        Ok(found)
    }

    /// Whether anything was found to round or bevel for each of the pairs.
    pub fn soften(&mut self, feature: usize, pairs: &[(Wanted, Wanted)], size: f64, round: bool) -> Made<Result<(), usize>> {
        let Some(old) = self.body else { return Err(Refusal::Empty) };
        let mut edges: Vec<Edge> = Vec::new();
        for (i, (a, b)) in pairs.iter().enumerate() {
            let found = self.edges(*a, *b)?;
            if found.is_empty() {
                return Ok(Err(i));
            }
            for e in found {
                if !edges.iter().any(|known| known.id == e.id) {
                    edges.push(e);
                }
            }
        }
        let blend = if round { ops::fillet } else { ops::chamfer };
        let (body, how) = blend(&mut self.model, old, &edges, size, &RUN)?;
        self.follow(body, &how, Some(Tag { feature, side: Side::Edge }))?;
        Ok(Ok(()))
    }

    /// What the kernel can say against its own result: in full, which takes most of the time of
    /// a solid, or only whether everything hangs together.
    pub fn verify(&self, full: bool) -> Made<()> {
        let Some(body) = self.body else { return Err(Refusal::Empty) };
        let report = check(&self.model, body, if full { Level::Full } else { Level::Fast });
        if report.is_ok() { Ok(()) } else { Err(Refusal::Other(report.to_string())) }
    }

    pub fn measure(&self) -> Made<Measured> {
        let Some(body) = self.body else { return Err(Refusal::Empty) };
        if self.is_free(body)? {
            // To the last digit it would take seconds for each of them.
            return Ok(crate::drawn::measure(&self.mesh(FREE_MM)?));
        }
        let m = measure::mass_properties(&self.model, body, &RUN)?;
        let i = m.inertia;
        Ok(Measured {
            volume: m.volume,
            area: m.area,
            centre: [m.centroid.x, m.centroid.y, m.centroid.z],
            inertia: [0, 1, 2].map(|r| [0, 1, 2].map(|c| i[(r, c)])),
        })
    }

    /// Whether a face of it has no formula. Only files bring such.
    fn is_free(&self, body: Body) -> Made<bool> {
        let other = |e: &dyn std::fmt::Display| Refusal::Other(e.to_string());
        for face in self.model.faces(body).map_err(|e| other(&e))? {
            let surface = self.model.face(face.id).and_then(|f| self.model.surface(f.surface())).map_err(|e| other(&e))?;
            if matches!(surface, Surface::Nurbs { .. }) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn bounds(&self) -> Made<([f64; 3], [f64; 3])> {
        let Some(body) = self.body else { return Err(Refusal::Empty) };
        let b = query::tight_bounds(&self.model, EntityId::Body(body.id), &RUN)?.ok_or(Refusal::Empty)?;
        Ok((b.min, b.max))
    }

    /// Number of separate pieces.
    pub fn pieces(&self) -> Made<usize> {
        let Some(body) = self.body else { return Ok(0) };
        arris::check::lumps(&self.model, body).map(|l| l.len()).map_err(|e| Refusal::Other(e.to_string()))
    }

    pub fn step(&self, name: &str, rgb: Option<[f64; 3]>) -> Made<String> {
        let Some(body) = self.body else { return Err(Refusal::Empty) };
        let part = Occurrence {
            product: None,
            name: name.into(),
            placement: Ok(Isometry::identity()),
            colour: rgb.map(step::Rgb),
            solids: vec![0],
            children: Vec::new(),
        };
        let tree = ProductTree { roots: vec![part], faces: Vec::new() };
        step::write_products(&self.model, &[body], &tree, &RUN).map_err(|e| Refusal::Other(e.to_string()))
    }

    fn occurrence(name: &str, pose: &Pose) -> Made<Occurrence> {
        let placement = frame(pose.at_mm, pose.direction([0.0, 0.0, 1.0]), pose.direction([1.0, 0.0, 0.0]))?.as_isometry();
        Ok(Occurrence {
            product: None,
            name: name.into(),
            placement: Ok(placement),
            colour: None,
            solids: Vec::new(),
            children: Vec::new(),
        })
    }

    /// Several in one file, each written once however often it stands in the groups: `(name, pose, [(which, pose in the group)])`.
    pub fn scene(name: &str, solids: &[(&Shaped, &str, Option<[f64; 3]>)], groups: &[Group]) -> Made<String> {
        let (mut model, mut bodies, mut index) = (Model::default(), Vec::new(), BTreeMap::new());
        let mut root = Shaped::occurrence(name, &Pose::default())?;
        for (group, pose, holds) in groups {
            let mut link = Shaped::occurrence(group, pose)?;
            for (which, at) in holds {
                let (shaped, solid, rgb) = solids[*which];
                let i = match index.get(which) {
                    Some(i) => *i,
                    None => {
                        let Some(body) = shaped.body else { return Err(Refusal::Empty) };
                        let (copy, _) = model.import(&shaped.model, body).map_err(|e| Refusal::Other(e.to_string()))?;
                        bodies.push(copy);
                        index.insert(*which, bodies.len() - 1);
                        bodies.len() - 1
                    }
                };
                let one = Shaped::occurrence(solid, at)?;
                link.children.push(Occurrence { product: Some(i as u64 + 1), colour: rgb.map(step::Rgb), solids: vec![i], ..one });
            }
            root.children.push(link);
        }
        let tree = ProductTree { roots: vec![root], faces: Vec::new() };
        step::write_products(&model, &bodies, &tree, &RUN).map_err(|e| Refusal::Other(e.to_string()))
    }

    /// Corners and triangles, no farther than `error` from the solid, closed and turned outward.
    pub fn mesh(&self, error: f64) -> Made<Mesh> {
        self.faceted(error).map(|(mesh, _)| mesh)
    }

    /// The same, with a number for the face that each triangle lies on and the feature that the
    /// face is from.
    pub fn faceted(&self, error: f64) -> Made<(Mesh, Vec<(usize, usize)>)> {
        let (mesh, on, faces) = self.triangles(error)?;
        // Of two that share a face the later one shaped it last.
        let feature = |f: &FaceId| self.tags.get(f).and_then(|t| t.last()).map_or(0, |t| t.feature);
        Ok((mesh, on.into_iter().map(|i| (i, feature(&faces[i]))).collect()))
    }

    /// The same, with the number of the face, and for each list of sides which faces it means.
    pub fn marked(&self, error: f64, sides: &[Vec<Wanted>]) -> Made<Marked> {
        let (mesh, on, faces) = self.triangles(error)?;
        let fits = |f: &FaceId, any: &[Wanted]| self.tags.get(f).is_some_and(|t| t.iter().any(|t| any.iter().any(|w| w.fits(*t))));
        Ok((mesh, on, sides.iter().map(|any| faces.iter().map(|f| fits(f, any)).collect()).collect()))
    }

    fn triangles(&self, error: f64) -> Made<(Mesh, Vec<usize>, Vec<FaceId>)> {
        let Some(body) = self.body else { return Err(Refusal::Empty) };
        let mesh = tessellate(&self.model, body, error, &RUN).map_err(|e| Refusal::Other(e.to_string()))?;
        if !mesh.is_closed() {
            return Err(Refusal::Other("the triangles do not close".into()));
        }
        let (mut triangles, mut on, mut faces) = (Vec::new(), Vec::new(), Vec::new());
        for (i, face) in mesh.faces().iter().enumerate() {
            let mine = mesh.face_triangles(face.face).unwrap_or_default();
            triangles.extend_from_slice(mine);
            on.extend(mine.iter().map(|_| i));
            faces.push(face.face);
        }
        Ok((Mesh { corners: mesh.positions().to_vec(), triangles }, on, faces))
    }
}
