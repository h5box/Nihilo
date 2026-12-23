//! Preferred-number series (IEC 60063).

pub const E12: [f64; 12] = [1.0, 1.2, 1.5, 1.8, 2.2, 2.7, 3.3, 3.9, 4.7, 5.6, 6.8, 8.2];
pub const E24: [f64; 24] = [
    1.0, 1.1, 1.2, 1.3, 1.5, 1.6, 1.8, 2.0, 2.2, 2.4, 2.7, 3.0, 3.3, 3.6, 3.9, 4.3, 4.7, 5.1, 5.6, 6.2, 6.8, 7.5, 8.2,
    9.1,
];

/// The candidate closest to `target` on a logarithmic scale.
pub fn nearest(target: f64, candidates: impl IntoIterator<Item = f64>) -> Option<f64> {
    candidates
        .into_iter()
        .filter(|c| *c > 0.0)
        .min_by(|a, b| (a / target).ln().abs().total_cmp(&(b / target).ln().abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_is_logarithmic() {
        // 2.0 is 1.0 away from 3 and 1.0 away from 1, but closer to 3 as a ratio.
        assert_eq!(nearest(2.0, [1.0, 3.0]), Some(3.0));
        assert_eq!(nearest(5.0, [0.0]), None);
    }
}
