//! Numbers that look random and are the same every time.

use nihilo_ir::math::Exact as _;
/// SplitMix64. It is seeded with a name besides the number, so what one attack
/// draws does not depend on which others run.
pub struct Random(u64);

impl Random {
    pub fn new(seed: u64, name: &str) -> Random {
        // FNV-1a.
        let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
        Random(hash ^ seed.wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// 0 to 1, without 1.
    pub fn share(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn between(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.share()
    }

    /// Between two lengths of time or the like, all orders of magnitude alike.
    pub fn magnitude(&mut self, low: f64, high: f64) -> f64 {
        low * (high / low).powf_(self.share())
    }

    pub fn byte(&mut self) -> u8 {
        (self.next() >> 56) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depends_on_name_and_seed_only() {
        let draw = |seed, name| (0..4).map(|_| 0).scan(Random::new(seed, name), |r, _| Some(r.next())).collect::<Vec<_>>();
        assert_eq!(draw(1, "a"), draw(1, "a"));
        assert_ne!(draw(1, "a"), draw(2, "a"));
        assert_ne!(draw(1, "a"), draw(1, "b"));
    }

    #[test]
    fn spreads_evenly() {
        let mut r = Random::new(7, "spread");
        let mean = (0..10_000).map(|_| r.between(-1.0, 3.0)).sum::<f64>() / 10_000.0;
        assert!((mean - 1.0).abs() < 0.05, "{mean}");
        let below = (0..10_000).filter(|_| r.magnitude(1e-6, 1.0) < 1e-3).count();
        assert!((4_800..5_200).contains(&below), "{below}");
    }
}
