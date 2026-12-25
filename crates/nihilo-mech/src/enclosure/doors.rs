//! Doors over what is changed without opening the case, such as cells: a plate that closes level with the outside, with a
//! tab at both ends that a screw pulls against a boss.
//!
//! Base and lid are printed on their outer face, so nothing may reach over the hole of a door but short bridges: only the
//! tabs, which are narrow, lie on something.

use super::screws::{GRIP, HEAD_AIR_MM, LENGTHS_MM, MOUTH_MM, PILOT, TIP_MM, head};
use super::{AIR_MM, Case, Reason, Screws, Trouble};
use crate::Solid;
use crate::device::{Block, meets, show, tenth};
use crate::half::Half;
use crate::print::{self, NARROWING_MM, WALL_MM};
use nihilo_geom::Point;
use nihilo_geom::exact::{self, Area, circle, rounded_rect};
use nihilo_ir::{Design, Door, EnclosureSpec, Face};

/// Between a door and the case all around.
const GAP_MM: f64 = 0.2;

/// Sizes of what holds a door, the same for all of a case. Depths count from the outer face inwards.
#[derive(Clone, Copy)]
struct Hold {
    thread: f64,
    /// Radius of the hole for the head, of a tab, of the room for the tab and of the boss.
    head: f64,
    tab: f64,
    room: f64,
    boss: f64,
    /// Where the head bears, how thick a tab is, how long the screw and how deep the boss.
    seat: f64,
    thick: f64,
    length: f64,
    top: f64,
}

impl Hold {
    fn new(thread: f64, length: f64) -> Hold {
        let (wide, seat) = head(thread);
        let head = wide / 2.0 + HEAD_AIR_MM;
        let (tab, thick) = (head + WALL_MM, seat + NARROWING_MM + WALL_MM);
        let room = tab + GAP_MM;
        Hold { thread, head, tab, room, boss: room + WALL_MM, seat, thick, length, top: seat + length + TIP_MM + WALL_MM }
    }

    /// Diameters of thread in the boss. Where its hole narrows down over the tab there is none.
    fn grip(&self) -> f64 {
        (self.seat + self.length - self.thick - NARROWING_MM - MOUTH_MM) / self.thread
    }
}

/// From the outer face to the surface of the board, or as good as.
fn deep(d: &Design, s: &EnclosureSpec, face: Face) -> f64 {
    let inside = nihilo_geom::plunger::inside(d, face == Face::Bottom).expect("there is an enclosure");
    inside + s.wall_mm - AIR_MM
}

/// The screws are the ones of the case, but for their length, so that one screwdriver opens both.
fn hold(d: &Design, s: &EnclosureSpec) -> Option<Hold> {
    let thread = d.board.holes.first()?.thread_mm;
    let room = s.doors.iter().map(|x| deep(d, s, x.face)).reduce(f64::min)?;
    let all = || LENGTHS_MM.map(|l| Hold::new(thread, l)).into_iter().filter(|h| h.grip() >= GRIP.1);
    let fits = || all().filter(|h| h.top <= room + 1e-9);
    fits().find(|h| h.grip() >= GRIP.0).or(fits().next_back()).or(all().next())
}

fn called(x: &Door) -> String {
    format!("the door at {}", show((x.x_mm, x.y_mm)))
}

pub(super) fn troubles(d: &Design, s: &EnclosureSpec) -> Vec<Trouble> {
    let Some(h) = hold(d, s) else { return Vec::new() };
    let mut out = Vec::new();
    for x in &s.doors {
        let mut trouble = |message, help| out.push(Trouble { reason: Reason::Other, message, help });
        let least = 2.0 * h.boss;
        let short = x.wide_mm.min(x.high_mm);
        if short < least - 1e-9 {
            let message = format!("{} opens {short} mm, and the tabs with its M{} screws are wider", called(x), h.thread);
            trouble(message, format!("make it {}mm wide and high at least", tenth(least)));
        }
        let (word, now) = if x.face == Face::Bottom { ("below", s.below_mm) } else { ("above", s.above_mm) };
        let over = h.top - deep(d, s, x.face);
        if over > 1e-9 {
            let message = format!("the screws of {} reach {:.1} mm into the case, that is into the board", called(x), h.top);
            trouble(message, format!("write `{word} {}mm` in `enclosure`", tenth(now + over)));
        }
    }
    out
}

/// Seen from above: the plate, its two tabs, and the middles of these.
struct Plan {
    plate: Area,
    necks: [Area; 2],
    screws: [Point; 2],
    /// Straight along the opening, because a wall that bridges the way of a tab has to be: strands run from side to side.
    bosses: [Vec<Area>; 2],
    /// Room for the tabs in them.
    rooms: [Vec<Area>; 2],
}

fn plan(x: &Door, h: &Hold, gap: f64) -> Plan {
    let (a, b) = (x.wide_mm / 2.0, x.high_mm / 2.0);
    let flat = a >= b;
    let half = if flat { a } else { b };
    // The boss begins where the opening ends.
    let far = half + h.boss;
    let at = |along: f64, across: f64| if flat { (x.x_mm + along, x.y_mm + across) } else { (x.x_mm + across, x.y_mm + along) };
    let rect = |p: Point, q: Point| rounded_rect((p.0.min(q.0), p.1.min(q.1)), (p.0.max(q.0), p.1.max(q.1)), 0.0);
    let wide = h.room - gap;
    let neck = |way: f64| rect(at(way * (half - 1.0), -wide), at(way * far, wide));
    let straight = |way: f64, r: f64, to: f64| exact::union(&[circle(at(way * far, 0.0), r)], &[rect(at(way * far, -r), at(way * to, r))]);
    let (boss, room) = (|way: f64| straight(way, h.boss, half), |way: f64| straight(way, h.room, half + WALL_MM));
    Plan {
        plate: rect((x.x_mm - a + gap, x.y_mm - b + gap), (x.x_mm + a - gap, x.y_mm + b - gap)),
        necks: [neck(-1.0), neck(1.0)],
        screws: [at(-far, 0.0), at(far, 0.0)],
        bosses: [boss(-1.0), boss(1.0)],
        rooms: [room(-1.0), room(1.0)],
    }
}

fn joined(areas: impl IntoIterator<Item = Area>) -> Vec<Area> {
    areas.into_iter().fold(Vec::new(), |all, a| exact::union(&all, &[a]))
}

impl Case<'_> {
    pub(super) fn doors(&mut self) -> (Vec<Solid>, Option<Screws>) {
        let Some(h) = hold(self.d, self.spec) else { return (Vec::new(), None) };
        let doors: Vec<Solid> = self.spec.doors.iter().enumerate().filter_map(|(i, x)| self.door(i, x, &h)).collect();
        let screws = Screws { count: 2 * doors.len() as u32, thread_mm: h.thread, length_mm: h.length };
        (doors, Some(screws))
    }

    fn door(&mut self, i: usize, x: &Door, h: &Hold) -> Option<Solid> {
        let (name, plate) = (called(x), if x.face == Face::Bottom { "base" } else { "lid" });
        let hole = plan(x, h, 0.0);
        let bosses = hole.bosses.concat();
        let open = joined([hole.plate.clone(), hole.necks[0].clone(), hole.necks[1].clone()]);
        // What needs a whole plate, with a wall around it.
        let margin = Door { wide_mm: x.wide_mm + 2.0 * WALL_MM, high_mm: x.high_mm + 2.0 * WALL_MM, ..*x };
        let around = joined([plan(&margin, h, 0.0).plate].into_iter().chain(bosses.iter().cloned()));
        let half = self.half(x.face);
        let top = half.outside - h.top;
        let (low, high) = half.span(top, half.inside);
        // Neither may the hole go through to a wall or a standoff.
        let behind = [&bosses[..], std::slice::from_ref(&hole.plate)].concat();
        let clash = meets(&half.solid, &Block { plan: behind, low, high });
        if let Some(there) = self.leaves(x.face, &around).or(clash) {
            let message = format!("{name} runs into an opening, a screw or the edge of the {plate} at {}", show(there));
            self.refuse(None, message, "put it `at` another place, or make it smaller".into());
            return None;
        }
        let mut room = Solid::new("room", "");
        room.add(low - AIR_MM, high + AIR_MM, &bosses);
        if let Some(part) = self.items.iter().find(|i| i.blocks(AIR_MM).iter().any(|b| meets(&room, b).is_some())).map(|i| i.part) {
            let message = format!("{} stands where the screws of {name} go", self.d.parts[part].path);
            self.refuse(Some(part), message, "move the part, or the door".into());
            return None;
        }

        let number = if i == 0 { String::new() } else { format!("-{}", i + 1) };
        let solid = Solid::new(&format!("{plate}-door{number}"), &self.spec.color);
        let half = self.half(x.face);
        half.add(top, half.inside, &bosses);
        half.cut(half.inside, half.outside, &open);
        let (outer, inner) = (half.outside, half.inside);
        let end = |depth: f64| outer - depth;
        half.cut(end(h.thick), outer, &hole.rooms.concat());
        half.cut(end(h.top - WALL_MM), end(h.thick), &hole.screws.map(|c| circle(c, PILOT * h.thread / 2.0)));
        let own = plan(x, h, GAP_MM);
        let mut door = Half { solid, ..*half };
        door.add(inner, outer, &joined([own.plate.clone(), own.necks[0].clone(), own.necks[1].clone()]));
        door.add(end(h.thick), outer, &own.screws.map(|c| circle(c, h.tab)));
        door.cut(end(h.seat), outer, &own.screws.map(|c| circle(c, h.head)));
        for c in hole.screws {
            let [seat, thick, narrow] = [h.seat, h.thick, h.thick + NARROWING_MM + MOUTH_MM].map(|depth| half.z(end(depth)));
            // Burrs of the first turn find room where the hole gets narrow.
            print::narrow(&mut half.solid, c, h.room, PILOT * h.thread / 2.0, (thick, narrow));
            print::narrow(&mut door.solid, c, h.head, h.thread / 2.0 + 0.1, (seat, thick));
        }
        if let Some(f) = print::fault(&door.solid, door.bed()) {
            let what = f.about(&door.solid.name);
            self.refuse(None, what, "make the door a little wider or higher, or `wall` in `enclosure` thicker".into());
            return None;
        }
        Some(door.solid)
    }
}
