//! Units that are alike, in rows and columns.

use super::alike::{Alike, Order};
use super::model::{Item, Pose};
use super::random::Random;
use super::room::Block;
use nihilo_geom::Point;

/// Millimetres of track that a missing unit in the last row is worth, and every
/// row after the first: what repeats is easiest to follow in one line.
const RAGGED: f64 = 5.0;
const ROW: f64 = 6.0;
/// Per millimetre by which units reach into each other, and by which they are
/// farther apart than looks good.
const ENTANGLED: f64 = 4.0;
const SPREAD: f64 = 1.0;
const SPREAD_FROM_MM: f64 = 2.5;
/// How far a part may move within its unit in one step.
const WITHIN_MM: f64 = 5.0;

#[derive(Clone, Debug)]
pub struct Array {
    /// Items by unit and role.
    units: Vec<Vec<usize>>,
    order: Order,
    /// The middle, and quarter turns of the whole.
    at: Pose,
    columns: usize,
    pitch: (f64, f64),
    /// Every other row runs back.
    winding: bool,
    /// Where the parts of a unit stand, seen from its place.
    roles: Vec<Pose>,
    /// The unit in every place.
    places: Vec<usize>,
    /// Around the courtyard of every role in its four orientations.
    yards: Vec<[Block; 4]>,
}

/// What can be changed.
pub struct Reach {
    pub range: f64,
    /// Positions per millimetre.
    pub raster: f64,
    pub board: (f64, f64),
}

impl Array {
    /// Tightly packed, in rows that fit on the board, somewhere.
    pub fn new(a: &Alike, items: &[Item], board: (f64, f64), r: &mut Random) -> Array {
        let main = &items[a.units[0][0]].stances[0].hull;
        let size = main.width().max(main.height()) + 1.0;
        let role = |k: usize| match k {
            0 => Pose { x: 0.0, y: 0.0, turn: 0 },
            _ => Pose { x: 0.0, y: (size / 2.0 + k as f64).round(), turn: 0 },
        };
        let mut array = Array {
            units: a.units.clone(),
            order: a.order,
            at: Pose { x: 0.0, y: 0.0, turn: r.below(4) },
            columns: a.units.len(),
            pitch: (0.0, 0.0),
            winding: a.order == Order::Chain,
            roles: (0..a.units[0].len()).map(role).collect(),
            places: (0..a.units.len()).collect(),
            yards: a.units[0].iter().map(|i| yard(&items[*i])).collect(),
        };
        array.pack();
        let fits = |a: &Array| a.hull().width() <= board.0 && a.hull().height() <= board.1;
        let shapes: Vec<usize> = (1..=a.units.len()).filter(|c| fits(&Array { columns: *c, ..array.clone() })).collect();
        if !shapes.is_empty() {
            array.columns = shapes[r.below(shapes.len())];
        }
        array.at = Pose { x: (r.share() * board.0).round(), y: (r.share() * board.1).round(), ..array.at };
        array.number();
        array.onto(board);
        array
    }

    /// Gives every place its unit if people count them: the first of several
    /// buttons stands on the left or on top, whichever way the whole is turned.
    fn number(&mut self) {
        if self.order != Order::Reading {
            return;
        }
        let on_board = |place: usize| {
            let (row, column) = ((place / self.columns) as i32, (place % self.columns) as i32);
            // To the right and down.
            [(column, row), (row, -column), (-column, -row), (-row, column)][self.at.turn]
        };
        let mut places: Vec<usize> = (0..self.units.len()).collect();
        places.sort_by_key(|p| {
            let (right, down) = on_board(*p);
            (down, right)
        });
        for (unit, place) in places.into_iter().enumerate() {
            self.places[place] = unit;
        }
    }

    /// Around a unit whose place is the origin.
    fn unit(&self) -> Block {
        let yards = self.roles.iter().zip(&self.yards).map(|(p, y)| y[p.turn].shifted(p.x, p.y));
        yards.reduce(Block::around).expect("a unit has a part")
    }

    fn rows(&self) -> usize {
        self.units.len().div_ceil(self.columns)
    }

    /// The least distances at which units do not reach into each other.
    fn closest(&self) -> (f64, f64) {
        let unit = self.unit();
        // Where every other row is turned, the same sides meet.
        let rows = if self.winding { 2.0 * unit.y1.max(-unit.y0) } else { unit.height() };
        (unit.width(), rows)
    }

    /// Puts the units as close together as they can stand.
    fn pack(&mut self) {
        let up = |v: f64| (v * 4.0).ceil() / 4.0;
        let (x, y) = self.closest();
        self.pitch = (up(x), up(y));
    }

    /// Around the whole, seen from its middle, turned as on the board.
    fn hull(&self) -> Block {
        let unit = self.unit();
        let (x, y) = ((self.columns - 1) as f64 * self.pitch.0 / 2.0, (self.rows() - 1) as f64 * self.pitch.1 / 2.0);
        let mut b = Block { x0: unit.x0 - x, y0: unit.y0 - y, x1: unit.x1 + x, y1: unit.y1 + y, round: 0.0 };
        if self.winding && self.rows() > 1 {
            let (w, h) = (b.x1.max(-b.x0), b.y1.max(-b.y0));
            b = Block { x0: -w, y0: -h, x1: w, y1: h, round: 0.0 };
        }
        let (p, q) = (turned((b.x0, b.y0), self.at.turn), turned((b.x1, b.y1), self.at.turn));
        Block { x0: p.0.min(q.0), y0: p.1.min(q.1), x1: p.0.max(q.0), y1: p.1.max(q.1), round: 0.0 }
    }

    /// Moves it until it does not reach over the edge of the board, or on both
    /// sides if it is too large.
    fn onto(&mut self, board: (f64, f64)) {
        let hull = self.hull();
        let inside = |v: f64, low: f64, high: f64, most: f64| {
            let (from, to) = (-low, most - high);
            if from <= to { v.clamp(from, to) } else { (from + to) / 2.0 }
        };
        self.at.x = inside(self.at.x, hull.x0, hull.x1, board.0);
        self.at.y = inside(self.at.y, hull.y0, hull.y1, board.1);
    }

    pub fn items(&self) -> impl Iterator<Item = usize> + '_ {
        self.units.iter().flatten().copied()
    }

    /// How many things about it can be changed.
    pub fn freedom(&self) -> usize {
        self.roles.len() + 2
    }

    pub fn middle(&self) -> Pose {
        self.at
    }

    pub fn moved(&self, to: Pose) -> Array {
        Array { at: to, ..self.clone() }
    }

    /// Where its items stand.
    pub fn poses(&self) -> impl Iterator<Item = (usize, Pose)> + '_ {
        let rows = self.rows();
        let middle = |n: usize| (n as f64 - 1.0) / 2.0;
        self.places.iter().enumerate().flat_map(move |(place, unit)| {
            let (row, mut column) = (place / self.columns, place % self.columns);
            let back = self.winding && row % 2 == 1;
            if back {
                column = self.columns - 1 - column;
            }
            let x = (column as f64 - middle(self.columns)) * self.pitch.0;
            let y = (middle(rows) - row as f64) * self.pitch.1;
            let half = if back { 2 } else { 0 };
            self.units[*unit].iter().zip(&self.roles).map(move |(item, role)| {
                let (dx, dy) = turned((role.x, role.y), half);
                let (dx, dy) = turned((x + dx, y + dy), self.at.turn);
                (*item, Pose { x: self.at.x + dx, y: self.at.y + dy, turn: (self.at.turn + half + role.turn) % 4 })
            })
        })
    }

    /// Millimetres of track that it looks worse than it could.
    pub fn cost(&self) -> f64 {
        let missing = self.columns * self.rows() - self.units.len();
        RAGGED * missing as f64 + ROW * (self.rows().min(self.columns) - 1) as f64 + self.untidy()
    }

    /// What it costs that units are entangled, or far from each other.
    fn untidy(&self) -> f64 {
        let cost = |gap: f64, count: usize| (ENTANGLED * -gap).max(SPREAD * (gap - SPREAD_FROM_MM)).max(0.0) * count as f64;
        let (x, y) = self.closest();
        cost(self.pitch.0 - x, self.columns - 1) + cost(self.pitch.1 - y, self.rows() - 1)
    }

    /// A neighbour of this arrangement.
    pub fn changed(&self, r: &mut Random, reach: &Reach) -> Array {
        let mut a = self.clone();
        let snap = |v: f64| (v * reach.raster).round() / reach.raster;
        let within = reach.range.min(WITHIN_MM);
        match r.below(100) {
            0..30 => a.shift(r, reach.range, &snap),
            30..34 => {
                (a.at.x, a.at.y) = (snap(r.share() * reach.board.0), snap(r.share() * reach.board.1));
                a.at.turn = r.below(4);
            }
            34..39 => a.at.turn = (a.at.turn + 1 + r.below(3)) % 4,
            39..46 => {
                a.columns = 1 + r.below(a.units.len());
                a.winding = a.order == Order::Chain && r.below(3) > 0;
                a.pack();
            }
            46..58 => {
                let by = snap(r.about(within.min(2.0)));
                let pitch = if r.below(2) == 0 { &mut a.pitch.0 } else { &mut a.pitch.1 };
                *pitch = (*pitch + by).max(0.0);
            }
            58..60 => a.pack(),
            60..65 if a.order == Order::Any => {
                let (i, j) = (r.below(a.places.len()), r.below(a.places.len()));
                a.places.swap(i, j);
            }
            60..70 => {
                let k = r.below(a.roles.len());
                a.roles[k].turn = (a.roles[k].turn + 1 + r.below(3)) % 4;
            }
            _ if a.roles.len() == 1 => a.shift(r, within, &snap),
            70..74 if a.roles.len() > 2 => {
                let (i, j) = (1 + r.below(a.roles.len() - 1), 1 + r.below(a.roles.len() - 1));
                (a.roles[i], a.roles[j]) = (a.roles[j], a.roles[i]);
            }
            74..82 => {
                let k = 1 + r.below(a.roles.len() - 1);
                let far = a.reach();
                a.roles[k] = Pose { x: snap(r.about(far)), y: snap(r.about(far)), turn: r.below(4) };
            }
            _ => {
                // The first role stands in the middle, so that rows align.
                let k = 1 + r.below(a.roles.len() - 1);
                a.roles[k].x = snap(a.roles[k].x + r.about(within));
                a.roles[k].y = snap(a.roles[k].y + r.about(within));
            }
        }
        a.number();
        a.onto(reach.board);
        a
    }

    /// How far from the first role others may be, along each axis.
    fn reach(&self) -> f64 {
        let main = &self.yards[0][0];
        main.width().max(main.height()) / 2.0 + 2.0
    }

    /// This array with one of its roles everywhere around the first, on a raster
    /// of `step`, or close to where it stands.
    pub fn with_role(&self, role: usize, step: f64, close: bool, board: (f64, f64)) -> impl Iterator<Item = Array> + '_ {
        let was = self.roles[role];
        let (middle, far) = if close { ((was.x, was.y), 10.0 * step) } else { ((0.0, 0.0), self.reach()) };
        let count = (far / step) as i32;
        let steps = move || (-count..=count).map(move |k| f64::from(k) * step);
        let poses =
            (0..4).flat_map(move |turn| steps().flat_map(move |y| steps().map(move |x| Pose { x: middle.0 + x, y: middle.1 + y, turn })));
        poses.map(move |pose| {
            let mut a = self.clone();
            a.roles[role] = pose;
            // Units need as much room as before, or more.
            let (x, y) = a.closest();
            a.pitch = (a.pitch.0.max(x), a.pitch.1.max(y));
            a.onto(board);
            a
        })
    }

    pub fn roles(&self) -> usize {
        self.roles.len()
    }

    fn shift(&mut self, r: &mut Random, range: f64, snap: &dyn Fn(f64) -> f64) {
        self.at.x = snap(self.at.x + r.about(range));
        self.at.y = snap(self.at.y + r.about(range));
    }
}

fn yard(item: &Item) -> [Block; 4] {
    [0, 1, 2, 3].map(|turn| item.stances[turn].yard.iter().copied().reduce(Block::around).expect("a part has a courtyard"))
}

fn turned(p: Point, quarters: usize) -> Point {
    match quarters % 4 {
        0 => p,
        1 => (-p.1, p.0),
        2 => (-p.0, -p.1),
        _ => (p.1, -p.0),
    }
}
