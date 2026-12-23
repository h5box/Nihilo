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
/// stands for all. Every variant left out is beaten by one of the front, or as good
/// as one; within the front nobody beats anybody.
pub fn front(all: &[Rated]) -> Vec<usize> {
    let mut left: Vec<usize> = (0..all.len()).collect();
    left.sort_by(|&a, &b| all[a].before(&all[b]).then(a.cmp(&b)));
    let mut front: Vec<usize> = Vec::new();
    while !left.is_empty() {
        // Blurred comparison is not transitive: in a circle nobody is unbeaten.
        let unbeaten = |i: &&usize| !left.iter().any(|&j| all[j].beats(&all[**i]));
        let first = *left.iter().find(unbeaten).unwrap_or(&left[0]);
        let equals = left.iter().filter(|&&i| all[i].ties(&all[first])).filter(unbeaten);
        let best = equals.min_by_key(|&&i| all[i].changes).copied().unwrap_or(first);
        left.retain(|&i| i != best && !all[best].beats(&all[i]) && !all[best].ties(&all[i]));
        // One that came later may beat an earlier one, in a circle.
        front.retain(|&i| !all[best].beats(&all[i]));
        front.push(best);
    }
    front.sort_by(|&a, &b| all[a].before(&all[b]));
    front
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
            for &a in &f {
                assert!(!f.iter().any(|&b| all[b].beats(&all[a])), "{all:?} {f:?}");
                assert!(f.iter().filter(|&&b| all[b].ties(&all[a])).count() == 1, "{all:?} {f:?}");
            }
            for i in 0..all.len() {
                assert!(f.iter().any(|&a| a == i || all[a].beats(&all[i]) || all[a].ties(&all[i])), "{i} of {all:?} {f:?}");
            }
        }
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
