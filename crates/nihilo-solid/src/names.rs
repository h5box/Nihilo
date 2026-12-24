//! What sides of a feature are called, and what somebody means by `plate.top`.

use nihilo_ir::solid::{Form, Loop};

/// A side of a feature. A feature with several places has the same sides at each.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Side {
    Bottom,
    Top,
    /// Piece of the outline, counted from 0 through the outer line and then the holes.
    Wall(usize),
    /// What rounding or bevelling leaves.
    Edge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Tag {
    /// Index into `SolidSpec::features`.
    pub feature: usize,
    pub side: Side,
}

/// `hole` is every side of the feature, `plate.top` one of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Wanted {
    pub feature: usize,
    pub side: Option<Which>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Which {
    One(Side),
    Walls,
}

impl Wanted {
    pub fn fits(self, tag: Tag) -> bool {
        self.feature == tag.feature
            && match self.side {
                None => true,
                Some(Which::One(side)) => side == tag.side,
                Some(Which::Walls) => matches!(tag.side, Side::Wall(_)),
            }
    }
}

const BOX: [(&str, usize); 4] = [("front", 0), ("right", 1), ("back", 2), ("left", 3)];

/// The names of the sides of a form, for a message.
pub(crate) fn sides(form: Option<&Form>) -> Vec<String> {
    let fixed = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
    let mut names = match form {
        None => return Vec::new(),
        Some(Form::Box { .. }) => return fixed(&["left", "right", "front", "back", "bottom", "top", "side"]),
        Some(Form::Turned { .. }) => fixed(&["side"]),
        Some(Form::Cylinder { .. } | Form::Prism { .. }) => fixed(&["bottom", "top", "side"]),
    };
    let count = form.map_or(0, walls);
    if count > 1 {
        names.extend([format!("side1 to side{count}")]);
    }
    names
}

fn walls(form: &Form) -> usize {
    let of = |l: &Loop| match l {
        Loop::Circle { .. } => 1,
        Loop::Path { pieces, .. } => pieces.len(),
    };
    match form {
        Form::Box { .. } => 4,
        Form::Cylinder { .. } => 1,
        Form::Prism { outline, .. } | Form::Turned { outline } => of(&outline.outer) + outline.holes.iter().map(of).sum::<usize>(),
    }
}

pub(crate) fn side(form: Option<&Form>, name: &str) -> Option<Which> {
    let form = form?;
    let flat = !matches!(form, Form::Turned { .. });
    match name {
        "side" => return Some(Which::Walls),
        "bottom" if flat => return Some(Which::One(Side::Bottom)),
        "top" if flat => return Some(Which::One(Side::Top)),
        _ => {}
    }
    if let Form::Box { .. } = form {
        return BOX.iter().find(|(n, _)| *n == name).map(|(_, i)| Which::One(Side::Wall(*i)));
    }
    let number: usize = name.strip_prefix("side")?.parse().ok()?;
    (1..=walls(form)).contains(&number).then(|| Which::One(Side::Wall(number - 1)))
}
