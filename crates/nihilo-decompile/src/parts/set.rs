//! A set of small numbers that is cheap to copy and to intersect.

/// Numbers below [`Set::SIZE`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Set([u64; 4]);

impl Set {
    pub const SIZE: usize = 256;

    fn each(self, other: Set, of: fn(u64, u64) -> u64) -> Set {
        Set(std::array::from_fn(|i| of(self.0[i], other.0[i])))
    }
    pub fn and(self, other: Set) -> Set {
        self.each(other, |a, b| a & b)
    }
    pub fn or(self, other: Set) -> Set {
        self.each(other, |a, b| a | b)
    }
    pub fn without(self, other: Set) -> Set {
        self.each(other, |a, b| a & !b)
    }
    pub fn has(self, k: usize) -> bool {
        self.0[k / 64] >> (k % 64) & 1 == 1
    }
    pub fn len(self) -> usize {
        self.0.iter().map(|w| w.count_ones() as usize).sum()
    }
    pub fn is_empty(self) -> bool {
        self.0 == [0; 4]
    }
    pub fn iter(self) -> impl Iterator<Item = usize> {
        self.0.into_iter().enumerate().flat_map(|(i, word)| {
            let next = |w: &u64| Some(w & (w - 1)).filter(|w| *w != 0);
            std::iter::successors(Some(word).filter(|w| *w != 0), next).map(move |w| 64 * i + w.trailing_zeros() as usize)
        })
    }
}

impl FromIterator<usize> for Set {
    fn from_iter<T: IntoIterator<Item = usize>>(numbers: T) -> Set {
        let mut out = Set::default();
        for k in numbers {
            out.0[k / 64] |= 1 << (k % 64);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sets() {
        let numbers = [0, 1, 63, 64, 130, 255];
        let a: Set = numbers.into_iter().collect();
        assert_eq!(a.iter().collect::<Vec<_>>(), numbers);
        assert_eq!(a.len(), 6);
        let b: Set = [1, 2, 130].into_iter().collect();
        assert_eq!(a.and(b).iter().collect::<Vec<_>>(), [1, 130]);
        assert_eq!(a.without(b).iter().collect::<Vec<_>>(), [0, 63, 64, 255]);
        assert_eq!(a.or(b).len(), 7);
        assert!(a.has(64) && !a.has(65));
        assert!(b.without(a).without(b).is_empty() && Set::default().iter().next().is_none());
    }
}
