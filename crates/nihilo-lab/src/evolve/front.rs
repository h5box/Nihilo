//! Which variants are better than others, and by how much.

use nihilo_ir::Sense;

/// What counts of one variant, a number for each goal.
#[derive(Clone, Debug, PartialEq)]
pub struct Rated {
    /// Turned round so that less is better.
    pub scores: Vec<f64>,
    /// How far each score may lie from its nominal value because real parts differ
    /// from theirs, to either side.
    pub blur: Vec<f64>,
    /// How many parts are not what the source says now.
    pub changes: usize,
}

impl Rated {
    /// -1 when `self` is better in this goal, 1 when `other` is, 0 when real parts
    /// cannot tell them apart.
    fn compare(&self, other: &Rated, goal: usize) -> i32 {
        let gap = self.scores[goal] - other.scores[goal];
        let blur = self.blur[goal] + other.blur[goal];
        if gap < -blur { -1 } else { (gap > blur) as i32 }
    }

    /// No worse in any goal, better in one.
    pub fn beats(&self, other: &Rated) -> bool {
        let all = || (0..self.scores.len()).map(|g| self.compare(other, g));
        all().all(|c| c <= 0) && all().any(|c| c < 0)
    }

    pub fn ties(&self, other: &Rated) -> bool {
        (0..self.scores.len()).all(|g| self.compare(other, g) == 0)
    }

    fn before(&self, other: &Rated) -> std::cmp::Ordering {
        let pairs = self.scores.iter().zip(&other.scores);
        pairs.map(|(a, b)| a.total_cmp(b)).find(|o| o.is_ne()).unwrap_or(self.changes.cmp(&other.changes))
    }
}

/// Indices of the variants no other beats, best first in the order of the goals. Of
/// variants that real parts cannot tell apart, the one with the fewest changes
/// stands for all. Every variant left out is beaten by another, or as good as one of
/// the front.
pub fn front(all: &[Rated]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by(|&a, &b| all[a].before(&all[b]).then(a.cmp(&b)));
    // By anybody, also by one that another stands for.
    let beaten = |i: &usize| all.iter().any(|o| o.beats(&all[*i]));
    let (beaten, unbeaten): (Vec<usize>, Vec<usize>) = order.into_iter().partition(beaten);
    let mut front: Vec<usize> = Vec::new();
    let mut left = unbeaten.clone();
    while let Some(&first) = left.first() {
        let equals = left.iter().filter(|&&i| all[i].ties(&all[first]));
        let best = equals.min_by_key(|&&i| all[i].changes).copied().unwrap_or(first);
        left.retain(|&i| i != first && !all[best].ties(&all[i]));
        front.push(best);
    }
    front.extend(circles(all, unbeaten, beaten, &front));
    front.sort_by(|&a, &b| all[a].before(&all[b]).then(a.cmp(&b)));
    front
}

/// Blurred comparison is not transitive. In a circle everybody is beaten, and unless
/// somebody outside beats one of them, one has to stand for all.
fn circles(all: &[Rated], mut known: Vec<usize>, mut beaten: Vec<usize>, front: &[usize]) -> Vec<usize> {
    let mut found: Vec<usize> = Vec::new();
    let mut k = 0;
    loop {
        // Whoever is beaten by somebody accounted for is accounted for.
        while let Some(&by) = known.get(k) {
            let (lost, others) = beaten.into_iter().partition(|&i| all[by].beats(&all[i]));
            (beaten, k) = (others, k + 1);
            known.extend::<Vec<usize>>(lost);
        }
        if beaten.is_empty() {
            return found;
        }
        let first = beaten.remove(0);
        known.push(first);
        found.retain(|&i| !all[first].beats(&all[i]));
        if !front.iter().chain(&found).any(|&i| all[i].ties(&all[first])) {
            found.push(first);
        }
    }
}

/// Less is better, whatever the goal.
pub fn turned(sense: &Sense, score: f64) -> f64 {
    if *sense == Sense::Maximize { -score } else { score }
}

/// Volume between the reference and the points, all coordinates counted downwards
/// from it. Points beyond the reference add nothing.
pub fn hypervolume(points: &[Vec<f64>], reference: &[f64]) -> f64 {
    let inside = |p: &&Vec<f64>| p.iter().zip(reference).all(|(x, r)| x < r);
    let points: Vec<&[f64]> = points.iter().filter(inside).map(Vec::as_slice).collect();
    volume(points, reference)
}

/// Cuts along the last coordinate and adds up the slices.
fn volume(mut points: Vec<&[f64]>, reference: &[f64]) -> f64 {
    let Some(last) = reference.len().checked_sub(1) else { return 0.0 };
    if last == 0 {
        return points.iter().map(|p| reference[0] - p[0]).fold(0.0, f64::max);
    }
    points.sort_by(|a, b| a[last].total_cmp(&b[last]));
    let mut sum = 0.0;
    for (i, p) in points.iter().enumerate() {
        let top = points.get(i + 1).map_or(reference[last], |next| next[last]);
        if top > p[last] {
            sum += (top - p[last]) * volume(points[..=i].iter().map(|p| &p[..last]).collect(), &reference[..last]);
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rated(scores: &[f64], blur: f64, changes: usize) -> Rated {
        Rated { scores: scores.to_vec(), blur: vec![blur; scores.len()], changes }
    }

    fn sharp(points: &[[f64; 2]]) -> Vec<Rated> {
        points.iter().map(|p| rated(p, 0.0, 1)).collect()
    }

    #[test]
    fn without_blur_the_front_is_the_usual_one() {
        let all = sharp(&[[3.0, 1.0], [1.0, 3.0], [2.0, 2.0], [2.0, 3.0], [3.0, 3.0], [1.0, 4.0]]);
        assert_eq!(front(&all), [1, 2, 0]);
        assert_eq!(front(&[]), [0; 0]);
    }

    /// 1000 clouds of points against the definition.
    #[test]
    fn what_a_front_promises() {
        let mut x = 7u64;
        let mut random = move |n: u64| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x % n
        };
        for round in 0..1000 {
            let goals = 1 + round % 3;
            let blur = [0.0, 0.3, 1.0, 2.5][round / 3 % 4];
            let all: Vec<Rated> = (0..random(30))
                .map(|_| {
                    let scores = (0..goals).map(|_| random(12) as f64 / 2.0).collect();
                    let blur = (0..goals).map(|g| if g == 0 { 0.0 } else { blur * random(3) as f64 / 2.0 }).collect();
                    Rated { scores, blur, changes: random(3) as usize }
                })
                .collect();
            let f = front(&all);
            let beats = |a: usize, b: usize| all[a].beats(&all[b]);
            // Who beats whom, also by way of others.
            let mut above: Vec<Vec<bool>> = (0..all.len()).map(|a| (0..all.len()).map(|b| beats(a, b)).collect()).collect();
            for k in 0..all.len() {
                for a in 0..all.len() {
                    for b in 0..all.len() {
                        above[a][b] |= above[a][k] && above[k][b];
                    }
                }
            }
            for &a in &f {
                let beaten = (0..all.len()).any(|b| beats(b, a));
                assert!(!beaten || above[a][a], "{a} is beaten and in no circle: {all:?} {f:?}");
                assert!(f.iter().all(|&b| !beats(b, a) && (a == b || !all[b].ties(&all[a]))), "{all:?} {f:?}");
            }
            for i in 0..all.len() {
                let gone = (0..all.len()).any(|b| beats(b, i)) || f.iter().any(|&a| all[a].ties(&all[i]));
                assert!(gone || f.contains(&i), "{i} of {all:?} {f:?}");
            }
            assert_eq!(f.is_empty(), all.is_empty());
        }
    }

    /// The second beats the third. The first stands for the second, but does not beat
    /// the third, which stays beaten all the same.
    #[test]
    fn who_stands_for_others_hides_nothing() {
        let all = [rated(&[1.0, 1.2], 0.5, 0), rated(&[1.0, 0.9], 0.5, 1), rated(&[2.1, 0.0], 0.5, 1)];
        assert!(all[1].beats(&all[2]) && !all[0].beats(&all[2]) && all[0].ties(&all[1]));
        assert_eq!(front(&all), [0]);
    }

    /// Each beats the next in one goal and is a little worse in the two others.
    #[test]
    fn in_a_circle_somebody_is_left() {
        let all = [rated(&[0.0, 0.8, 1.6], 0.5, 1), rated(&[1.6, 0.0, 0.8], 0.5, 1), rated(&[0.8, 1.6, 0.0], 0.5, 1)];
        let beats = |a: usize, b: usize| all[a].beats(&all[b]);
        assert!([(0, 1), (1, 2), (2, 0)].iter().filter(|(a, b)| beats(*a, *b)).count() == 3, "{all:?}");
        assert_eq!(front(&all).len(), 1);
    }

    #[test]
    fn small_differences_are_none() {
        // The second is cheaper by nothing that matters, the third really is.
        let all = [rated(&[10.0, 1.0], 0.2, 0), rated(&[9.8, 1.0], 0.2, 2), rated(&[9.0, 1.0], 0.2, 2)];
        assert_eq!(front(&all[..2]), [0]);
        assert_eq!(front(&all), [2]);
    }

    #[test]
    fn volumes() {
        let r = [4.0, 4.0];
        assert_eq!(hypervolume(&[vec![1.0, 1.0]], &r), 9.0);
        assert_eq!(hypervolume(&[vec![1.0, 3.0], vec![3.0, 1.0], vec![2.0, 2.0], vec![3.0, 3.0], vec![5.0, 0.0]], &r), 6.0);
        // Two boxes that share an edge region: 2*2*1 + 1*1*2 - 1*1*1.
        assert_eq!(hypervolume(&[vec![0.0, 0.0, 1.0], vec![1.0, 1.0, 0.0]], &[2.0, 2.0, 2.0]), 4.0 + 2.0 - 1.0);
        assert_eq!(hypervolume(&[vec![1.0], vec![3.0]], &[4.0]), 3.0);
        assert_eq!(hypervolume(&[], &r), 0.0);
    }
}
