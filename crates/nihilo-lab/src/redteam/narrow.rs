//! Which of many deviations are to blame.

use nihilo_ir::Diag;

/// The few of `all` that are enough to fail, or nothing if it takes more than `most`. All
/// together fail, or nobody would ask. What is returned has been tried.
pub fn enough<T: Clone>(all: &[T], most: usize, mut fails: impl FnMut(&[T]) -> Result<bool, Diag>) -> Result<Option<Vec<T>>, Diag> {
    let (mut found, mut rest) = (Vec::new(), all);
    while !rest.is_empty() && found.len() < most {
        // The shortest beginning that fails together with those found ends with one more.
        let (mut sound, mut broken) = (0, rest.len());
        while broken - sound > 1 {
            let half = (sound + broken) / 2;
            let some: Vec<T> = rest[..half].iter().chain(&found).cloned().collect();
            *if fails(&some)? { &mut broken } else { &mut sound } = half;
        }
        found.insert(0, rest[broken - 1].clone());
        rest = &rest[..broken - 1];
        if fails(&found)? {
            // The later ones may do without an earlier one.
            let mut i = 0;
            while found.len() > 1 && i < found.len() {
                let mut fewer = found.clone();
                fewer.remove(i);
                if fails(&fewer)? {
                    found = fewer;
                } else {
                    i += 1;
                }
            }
            return Ok(Some(found));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(all: usize, guilty: &[usize]) -> (Option<Vec<usize>>, usize) {
        let mut tries = 0;
        let fails = |some: &[usize]| {
            tries += 1;
            Ok(guilty.iter().all(|g| some.contains(g)))
        };
        let few = enough(&(0..all).collect::<Vec<_>>(), 3, fails).unwrap();
        (few, tries)
    }

    #[test]
    fn a_few_of_many() {
        for a in 0..40 {
            let (few, tries) = found(40, &[a]);
            assert!(few == Some(vec![a]) && tries <= 7, "{a}: {few:?} after {tries}");
            for b in a + 1..40 {
                let (few, tries) = found(40, &[a, b]);
                assert!(few == Some(vec![a, b]) && tries <= 16, "{a}, {b}: {few:?} after {tries}");
            }
        }
        assert_eq!(found(40, &[3, 17, 39]).0, Some(vec![3, 17, 39]));
        assert_eq!(found(1, &[0]), (Some(vec![0]), 1));
    }

    #[test]
    fn many_together() {
        let (few, tries) = found(40, &[3, 9, 17, 39]);
        assert!(few.is_none() && tries <= 21, "{few:?} after {tries}");
        assert_eq!(found(2, &[]).0, Some(vec![0]));
    }

    /// The first two make up for each other, so that a part of all breaks what a larger part
    /// does not. Whatever is found has been tried.
    #[test]
    fn deviations_against_each_other() {
        let fails = |some: &[i32]| Ok(some.iter().sum::<i32>() >= 3);
        assert_eq!(enough(&[3, -3, 1, 2], 3, fails).unwrap(), Some(vec![3]));
        assert_eq!(enough(&[3, -3, 1, 1, 1], 3, fails).unwrap(), Some(vec![3]));
        assert_eq!(enough(&[1, 1, -3, 1, 1, 1, 1], 3, fails).unwrap(), Some(vec![1, 1, 1]));
    }

    #[test]
    fn a_simulation_that_dies() {
        assert!(enough(&[1, 2, 3], 3, |_| Err(Diag::error("S021", "gone"))).is_err());
    }
}
