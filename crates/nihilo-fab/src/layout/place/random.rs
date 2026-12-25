//! Repeatable numbers. Only operations that every machine rounds alike are used,
//! so a seed means the same board everywhere.

pub struct Random(u64);

impl Random {
    pub fn new(seed: u64) -> Random {
        Random(seed)
    }

    /// SplitMix64.
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    /// From 0 up to, not including, 1.
    pub fn share(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// From `-range` to `range`, small values more often.
    pub fn about(&mut self, range: f64) -> f64 {
        range * (self.share() - self.share())
    }

    /// How many temperatures worse a step may be: exponentially distributed with
    /// mean 1. Von Neumann's way needs no logarithm.
    pub fn patience(&mut self) -> f64 {
        let mut whole = 0.0;
        loop {
            let first = self.share();
            let (mut last, mut draws) = (first, 0);
            loop {
                let next = self.share();
                draws += 1;
                if next >= last {
                    break;
                }
                last = next;
            }
            if draws % 2 == 1 {
                return whole + first;
            }
            whole += 1.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nihilo_ir::math::Exact as _;

    #[test]
    fn patience_is_exponential() {
        let mut r = Random::new(1);
        let n = 200_000;
        let all: Vec<f64> = (0..n).map(|_| r.patience()).collect();
        let mean = all.iter().sum::<f64>() / n as f64;
        assert!((mean - 1.0).abs() < 0.01, "{mean}");
        for x in [0.1f64, 0.5, 1.0, 2.0, 4.0] {
            let beyond = all.iter().filter(|p| **p > x).count() as f64 / n as f64;
            assert!((beyond - (-x).exp_()).abs() < 0.005, "{x} {beyond}");
        }
    }
}
