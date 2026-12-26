//! One connection after the other that is still missing takes the way that it wants, and those that
//! were there look for others. It is taken back if more are missing then: so the board gets no
//! worse, while a round in which everybody pays more gains nothing once few nets are left that
//! only push each other to and fro.

use super::negotiate::Router;
use super::net::Net;
use super::search::{HARD, Path};
use crate::layout::crew::news;

/// What sharing a place costs the net that is mended, by lot. Dear: a long way around and few that
/// have to move; cheap: straight through many.
const PUSHES: [u32; 3] = [50, 200, 800];
/// In so many of a hundred cases one more missing is accepted. Without that nothing moves any more
/// where two have to make room for a third.
const BOLD: u64 = 10;
/// States that searches may look at each time that the board is mended.
const EFFORT: u64 = 40_000_000;
/// And so many pushes. Two nets that take each other's place in turn over a short way cost the
/// search next to nothing, so its effort alone would let them go on for hours. Boards that gain
/// by it need fewer than half as many.
const TRIES: u64 = 1000;
/// So many times both for who is thorough. On a board with two layers that is as good as full, half of 16 beginnings
/// ended complete that way in 150 s each, and an eighth in 50 s without; with four layers it made no difference.
const THOROUGH: u64 = 3;

/// The ways of a net.
#[derive(Clone)]
pub struct Kept {
    net: usize,
    chains: Vec<Path>,
    links: Vec<Path>,
    missing: Vec<(usize, usize)>,
}

impl Kept {
    pub fn of(net: usize, nets: &[Net]) -> Kept {
        let n = &nets[net];
        Kept { net, chains: n.chains.clone(), links: n.links.clone(), missing: n.missing.clone() }
    }
}

/// How a net is mended.
struct Push {
    /// What it pays for a place that somebody else has.
    pressure: u32,
    /// Its pieces look for each other, not only its pads.
    link: bool,
    /// The ground may change as well.
    whole: bool,
    /// So many connections may be missing afterwards.
    most: usize,
}

impl Router<'_> {
    pub fn lacking(&self) -> usize {
        self.nets.iter().map(|net| net.missing.len()).sum()
    }

    /// Tells whether fewer connections are missing than before.
    pub fn mend(&mut self, order: &[usize]) -> bool {
        self.push_in_turn(order, false).0
    }

    /// The same for the pieces of the ground as well, which count as much as any connection. Each try takes
    /// longer, for all areas are looked at again.
    pub fn mend_all(&mut self, order: &[usize]) -> bool {
        self.push_in_turn(order, true).0
    }

    /// Pieces of the ground with pads that nothing joins to the largest one, after all ways that
    /// are free have been taken.
    fn loose(&mut self) -> usize {
        let Some(n) = self.ground else { return 0 };
        self.lift(n);
        self.link(n, HARD);
        let loose = self.loose_groups(n);
        self.lay(n);
        loose
    }

    /// The same, with the number of pushes.
    fn push_in_turn(&mut self, order: &[usize], whole: bool) -> (bool, u64) {
        let mut loose = if whole { self.loose() } else { 0 };
        let start = self.lacking() + loose;
        let (more, last) = if self.thorough { (THOROUGH, self.search.most) } else { (1, self.patience) };
        let end = last.min(self.search.effort + more * EFFORT);
        // What was fought over so far says little about who needs what now.
        self.marks.copy_from_slice(&self.calm);
        let mut left = start;
        // The fewest that were missing, and the ways of all nets then, unless they are those on the board.
        let mut best: (usize, Option<Vec<Kept>>) = (start, None);
        // Not even with others in the way: something that does not move is there.
        let mut hopeless = vec![false; self.nets.len()];
        let (mut turn, mut tries) = (0, 0_u64);
        while left > 0 && self.search.effort < end && tries < more * TRIES {
            news(|| format!("{} connections without a way", best.0));
            let is_loose = |n: usize| loose > 0 && self.ground == Some(n);
            let short = |i: &usize| (!self.nets[order[*i]].missing.is_empty() || is_loose(order[*i])) && !hopeless[order[*i]];
            let Some(at) = (turn..order.len()).chain(0..turn).find(short) else { break };
            (turn, tries) = (at + 1, tries + 1);
            let was_loose = loose;
            let n = order[at];
            let bold = super::lot(7, tries) % 100 < BOLD;
            let most = if bold { left.max(best.0 + 1) } else { left };
            let push = Push { pressure: PUSHES[super::lot(3, tries) as usize % PUSHES.len()], link: is_loose(n), whole, most };
            let before = self.push_through(n, order, &push);
            hopeless[n] = !self.nets[n].missing.is_empty();
            if whole {
                loose = self.loose();
            }
            let now = self.lacking() + loose;
            if now > left && !(bold && now == best.0 + 1) {
                self.restore(before);
                loose = was_loose;
                continue;
            }
            if now <= best.0 {
                best = (now, None);
            } else if best.1.is_none() {
                let mut all: Vec<Kept> = (0..self.nets.len()).map(|n| Kept::of(n, &self.nets)).collect();
                before.iter().for_each(|k| all[k.net] = k.clone());
                best.1 = Some(all);
            }
            left = now;
            before.iter().for_each(|k| self.note_changes(k));
        }
        if let Some(all) = best.1 {
            let on_board: Vec<Kept> = (0..self.nets.len()).map(|n| Kept::of(n, &self.nets)).collect();
            self.restore(all);
            on_board.iter().for_each(|k| self.note_changes(k));
        }
        (best.0 < start, tries)
    }

    /// Lays a net without any track, and those anew that are in its way.
    pub fn push_anew(&mut self, n: usize, order: &[usize], pressure: u32, most: usize) -> Vec<Kept> {
        self.push_through(n, order, &Push { pressure, link: false, whole: false, most })
    }

    /// Lays a net where it would like to be, and those anew that are in its way. Returns how all of
    /// them lay before. Stops as soon as too much is missing, for then all is taken back.
    fn push_through(&mut self, n: usize, order: &[usize], &Push { pressure, link, whole, most }: &Push) -> Vec<Kept> {
        let mut before = vec![Kept::of(n, &self.nets)];
        if let Some(ground) = self.ground.filter(|ground| whole && *ground != n) {
            before.push(Kept::of(ground, &self.nets));
        }
        self.lift(n);
        if !link || !self.nets[n].missing.is_empty() {
            self.search.from_pockets = true;
            self.connect(n, pressure);
            self.search.from_pockets = false;
        }
        if link {
            self.link(n, pressure);
        }
        self.lay(n);
        let own = self.conflicts(n);
        self.learn(&own, pressure);
        let others = order.iter().filter(|m| **m != n).map(|m| (*m, self.conflicts(*m)));
        let moved: Vec<_> = others.filter(|(_, fought)| !fought.is_empty()).collect();
        for (m, fought) in &moved {
            if !before.iter().any(|k| k.net == *m) {
                before.push(Kept::of(*m, &self.nets));
            }
            self.lift(*m);
            self.give_up(*m, fought);
            self.lay(*m);
        }
        for (m, _) in moved {
            if self.lacking() > most {
                break;
            }
            self.lift(m);
            self.connect(m, HARD);
            self.lay(m);
        }
        before
    }

    pub fn restore(&mut self, kept: Vec<Kept>) {
        // First all go: two of them may lie in each other's way.
        kept.iter().for_each(|k| self.lift(k.net));
        for k in kept {
            let net = &mut self.nets[k.net];
            (net.chains, net.links, net.missing) = (k.chains, k.links, k.missing);
            self.lay(k.net);
        }
    }

    /// Remembers where a net lies otherwise than before.
    pub fn note_changes(&mut self, before: &Kept) {
        let old: Vec<&Path> = before.chains.iter().chain(&before.links).collect();
        let new: Vec<Path> = self.nets[before.net].paths().cloned().collect();
        old.iter().filter(|p| !new.contains(p)).for_each(|p| self.note(p));
        new.iter().filter(|p| !old.contains(p)).for_each(|p| self.note(p));
    }
}

#[cfg(test)]
mod tests {
    use super::super::Care;
    use super::super::scene::{Closed, Scene, Sheets};
    use super::super::trial::{device, pad};
    use super::*;
    use nihilo_geom::Shape;
    use nihilo_ir::Copper;

    /// A net that has to leave a pocket through a gap as wide as one track, another whose way lies
    /// across the gap. `room` says whether that one has another way. How many are missing when all is
    /// done, and whether something was gained.
    fn blocked(room: bool) -> (usize, bool) {
        with_a_pocket(room, |router, order, _| {
            let gained = router.mend(order);
            assert!(order.iter().all(|n| router.conflicts(*n).is_empty()));
            (router.lacking(), gained)
        })
    }

    /// Calls `what` with the nets in their order and the one that is shut in.
    fn with_a_pocket<T>(room: bool, what: impl Fn(&mut Router, &[usize], usize) -> T) -> T {
        let d = device();
        let mut signals = (0..d.nets.len()).filter(|n| d.nets[*n].kind == nihilo_ir::NetKind::Signal);
        let (shut_in, other) = (signals.next().expect("a signal"), signals.next().expect("another"));
        let mut scene = Scene::new(&d, &[], &Care::default());
        let small = |net, at| pad(net, at, (0.3, 0.6));
        scene.pads =
            vec![small(shut_in, (13.0, 15.0)), small(shut_in, (13.0, 10.0)), small(other, (9.0, 11.3)), small(other, (17.0, 11.3))];
        let wall = |at, size, on, vias| Closed { area: Shape::rect(at, size, 0.0, 0.0), on, tracks: true, vias, pour: true, part: None };
        let top = Sheets::one(Copper::TOP);
        scene.closed.extend([
            wall((12.6, 10.0), (0.2, 1.6), top, true),
            wall((13.4, 10.0), (0.2, 1.6), top, true),
            wall((13.0, 9.1), (1.0, 0.2), top, true),
        ]);
        if !room {
            // Nothing passes on the other side, nor around the pocket, nor around the ends of the second.
            scene.closed.push(wall((13.0, 10.5), (26.0, 21.0), Sheets::one(Copper(1)), true));
            scene.closed.extend([wall((13.0, 4.0), (0.4, 10.0), top, true), wall((13.0, 18.3), (0.4, 5.4), top, true)]);
            scene.closed.extend([wall((3.5, 11.3), (10.6, 0.2), top, true), wall((22.5, 11.3), (10.6, 0.2), top, true)]);
        }
        let mut router = Router::new(&scene, super::super::prices(1, &scene.roles), &[]);
        let order: Vec<usize> = (0..router.nets.len()).collect();
        let at = |net| router.nets.iter().position(|n| n.id == net).expect("a net with two pads");
        let (first, second) = (at(shut_in), at(other));
        for n in [second, first] {
            router.lift(n);
            router.connect(n, HARD);
            router.lay(n);
        }
        assert!(router.nets[second].missing.is_empty() && router.nets[first].missing.len() == 1);
        what(&mut router, &order, first)
    }

    /// From outside the whole board is looked at before the way in is paid for.
    #[test]
    fn who_breaks_out_begins_inside() {
        let effort = |from_pockets: bool| {
            with_a_pocket(true, |router, _, shut_in| {
                router.search.from_pockets = from_pockets;
                let before = router.search.effort;
                router.connect(shut_in, 800);
                assert!(router.nets[shut_in].missing.is_empty());
                router.search.effort - before
            })
        };
        let (outside, inside) = (effort(false), effort(true));
        assert!(10 * inside < outside, "{inside} instead of {outside}");
    }

    /// A pad of ground in a pocket whose only way out a track of another net shuts. No connection is
    /// missing, so only who counts the pieces of the ground as well finds something to do.
    #[test]
    fn the_ground_gets_out_as_well() {
        let d = device();
        let ground = d.nets.iter().position(|n| n.kind == nihilo_ir::NetKind::Ground).expect("ground");
        let other = d.nets.iter().position(|n| n.kind == nihilo_ir::NetKind::Signal).expect("a signal");
        let mut scene = Scene::new(&d, &[], &Care::default());
        scene.poured = Some(ground);
        let small = |net, at| pad(net, at, (0.3, 0.6));
        scene.pads = vec![small(ground, (13.0, 10.0)), small(ground, (13.0, 15.0)), small(other, (9.0, 11.3)), small(other, (17.0, 11.3))];
        let wall = |at, size| Closed {
            area: Shape::rect(at, size, 0.0, 0.0),
            on: Sheets::one(Copper::TOP),
            tracks: true,
            vias: true,
            pour: true,
            part: None,
        };
        scene.closed.extend([wall((12.6, 10.0), (0.2, 1.6)), wall((13.4, 10.0), (0.2, 1.6)), wall((13.0, 9.1), (1.0, 0.2))]);
        let mut router = Router::new(&scene, super::super::prices(1, &scene.roles), &[]);
        let order: Vec<usize> = (0..router.nets.len()).collect();
        let n = router.nets.iter().position(|n| n.id == other).expect("a net with two pads");
        router.lift(n);
        router.connect(n, HARD);
        router.lay(n);
        assert_eq!((router.lacking(), router.loose()), (0, 1));
        assert!(!router.mend(&order) && router.mend_all(&order));
        assert_eq!((router.lacking(), router.loose()), (0, 0));
        assert!(order.iter().all(|n| router.conflicts(*n).is_empty()));
    }

    /// Two nets with one gap that both can only pass through: either is whole as soon as the other goes.
    #[test]
    fn two_that_take_turns_come_to_an_end() {
        let d = device();
        let mut signals = (0..d.nets.len()).filter(|n| d.nets[*n].kind == nihilo_ir::NetKind::Signal);
        let nets = [signals.next().expect("a signal"), signals.next().expect("another")];
        let mut scene = Scene::new(&d, &[], &Care::default());
        let small = |net, at| pad(net, at, (0.3, 0.6));
        let (left, right) = (nets[0], nets[1]);
        scene.pads = vec![small(left, (12.5, 9.5)), small(left, (12.5, 12.5)), small(right, (13.5, 9.5)), small(right, (13.5, 12.5))];
        let wall = |at, size, on| Closed { area: Shape::rect(at, size, 0.0, 0.0), on, tracks: true, vias: true, pour: true, part: None };
        let top = Sheets::one(Copper::TOP);
        // One wall across the board, with a gap for one track, and nothing on the other side.
        scene.closed.extend([
            wall((13.0, 10.5), (26.0, 21.0), Sheets::one(Copper(1))),
            wall((6.3, 11.0), (12.8, 0.2), top),
            wall((19.7, 11.0), (12.8, 0.2), top),
            // Close around all, so that a search that finds nothing is over at once.
            wall((11.7, 11.0), (0.2, 5.0), top),
            wall((14.3, 11.0), (0.2, 5.0), top),
            wall((13.0, 8.6), (2.8, 0.2), top),
            wall((13.0, 13.4), (2.8, 0.2), top),
        ]);
        let mut router = Router::new(&scene, super::super::prices(1, &scene.roles), &[]);
        let order: Vec<usize> = (0..router.nets.len()).collect();
        let ours: Vec<usize> = nets.iter().map(|net| router.nets.iter().position(|n| n.id == *net).expect("a net with two pads")).collect();
        for n in ours {
            router.lift(n);
            router.connect(n, HARD);
            router.lay(n);
        }
        assert_eq!(router.lacking(), 1);
        let (gained, tries) = router.push_in_turn(&order, false);
        assert!(!gained && router.lacking() == 1);
        assert_eq!(tries, TRIES, "they do not take turns");
    }

    #[test]
    fn makes_room_for_what_is_missing() {
        assert_eq!(blocked(true), (0, true));
    }

    #[test]
    fn leaves_a_board_that_cannot_be_better() {
        assert_eq!(blocked(false), (1, false));
    }
}
