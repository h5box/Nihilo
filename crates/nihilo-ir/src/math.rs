//! Mathematics with the same result everywhere, to the last bit.
//!
//! `f64::sin` and the like ask the library of the system, and each system has another one. A digit
//! at the end is enough to choose another way for a trace, so that the same source would give
//! another board on another computer. These are computed here, by `libm`, which is Rust all through.
//! The names end in `_` because a method of `f64` itself would come before one of a trait;
//! `clippy.toml` forbids those. What IEEE 754 defines exactly (`sqrt`, `floor`, `mul_add`) is the same
//! everywhere anyway.

/// `use nihilo_ir::math::Exact as _;`
pub trait Exact: Sized {
    fn sin_(self) -> Self;
    fn cos_(self) -> Self;
    fn sin_cos_(self) -> (Self, Self);
    fn tan_(self) -> Self;
    fn asin_(self) -> Self;
    fn acos_(self) -> Self;
    fn atan_(self) -> Self;
    fn atan2_(self, x: Self) -> Self;
    fn sinh_(self) -> Self;
    fn cosh_(self) -> Self;
    fn tanh_(self) -> Self;
    fn asinh_(self) -> Self;
    fn acosh_(self) -> Self;
    fn atanh_(self) -> Self;
    fn exp_(self) -> Self;
    fn exp2_(self) -> Self;
    fn exp_m1_(self) -> Self;
    fn ln_(self) -> Self;
    fn ln_1p_(self) -> Self;
    fn log10_(self) -> Self;
    fn log2_(self) -> Self;
    fn powf_(self, by: Self) -> Self;
    fn powi_(self, by: i32) -> Self;
    fn cbrt_(self) -> Self;
    /// The root of the sum of the squares, which is faster than what a library does and overflows
    /// beyond 1e154, where nothing here has a length.
    fn hypot_(self, y: Self) -> Self;
}

macro_rules! by_libm {
    ($($name:ident $of:ident)*) => { $(#[inline] fn $name(self) -> f64 { libm::$of(self) })* };
}

impl Exact for f64 {
    by_libm! {
        sin_ sin cos_ cos tan_ tan asin_ asin acos_ acos atan_ atan sinh_ sinh cosh_ cosh tanh_ tanh
        asinh_ asinh acosh_ acosh atanh_ atanh exp_ exp exp2_ exp2 exp_m1_ expm1 ln_ log ln_1p_ log1p
        log10_ log10 log2_ log2 cbrt_ cbrt
    }
    #[inline]
    fn sin_cos_(self) -> (f64, f64) {
        libm::sincos(self)
    }
    #[inline]
    fn atan2_(self, x: f64) -> f64 {
        libm::atan2(self, x)
    }
    #[inline]
    fn powf_(self, by: f64) -> f64 {
        libm::pow(self, by)
    }
    #[inline]
    fn powi_(self, by: i32) -> f64 {
        let (mut left, mut square, mut product) = (by.unsigned_abs(), self, 1.0);
        while left > 0 {
            if left & 1 == 1 {
                product *= square;
            }
            left >>= 1;
            square *= square;
        }
        if by < 0 { 1.0 / product } else { product }
    }
    #[inline]
    fn hypot_(self, y: f64) -> f64 {
        (self * self + y * y).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::Exact as _;

    const X: f64 = 0.7371;

    /// Against mpmath with 200 bits, rounded to the nearest `f64`.
    #[test]
    fn close_to_the_truth() {
        #[rustfmt::skip]
        let all: &[(&str, f64, f64)] = &[
            ("sin", X.sin_(), 0.6721435204308983),
            ("cos", X.cos_(), 0.7404208856743295),
            ("tan", X.tan_(), 0.9077857384030322),
            ("asin", X.asin_(), 0.8287689405978608),
            ("acos", X.acos_(), 0.7420273861970359),
            ("atan", X.atan_(), 0.6351938602276017),
            ("sinh", X.sinh_(), 0.8056832761584292),
            ("cosh", X.cosh_(), 1.2841828302392848),
            ("tanh", X.tanh_(), 0.6273898522753995),
            ("asinh", X.asinh_(), 0.6827952162156459),
            ("atanh", X.atanh_(), 0.9440993016860211),
            ("exp", X.exp_(), 2.089866106397714),
            ("exp2", X.exp2_(), 1.6668219456075906),
            ("exp_m1", X.exp_m1_(), 1.089866106397714),
            ("ln", X.ln_(), -0.30503171078689395),
            ("ln_1p", X.ln_1p_(), 0.5522170561257407),
            ("log10", X.log10_(), -0.13247358880025667),
            ("log2", X.log2_(), -0.44006773646612846),
            ("cbrt", X.cbrt_(), 0.9033210633022735),
            ("acosh", (1.0 + X).acosh_(), 1.1497783734082618),
            ("atan2", X.atan2_(-0.21), 1.8483432573008485),
            ("powf", X.powf_(-3.3), 2.7362945348609578),
            ("powi", X.powi_(-7), 8.458923972426252),
            ("hypot", X.hypot_(-0.21), 0.7664309557944537),
            ("far", 1e5_f64.sin_(), 0.03574879797201651),
        ];
        for &(name, value, truth) in all {
            let apart = value.to_bits().abs_diff(truth.to_bits());
            // Each of the products of `powi` is rounded.
            assert!(apart <= if name == "powi" { 4 } else { 1 }, "{name}: {value:e} is {apart} steps from {truth:e}");
        }
    }

    /// The number is what came out on Linux with an x86-64 processor.
    #[test]
    fn the_same_bits_everywhere() {
        let mut sum = 0xcbf2_9ce4_8422_2325_u64;
        for i in 1..2000 {
            let x = f64::from(i) * 0.000_917;
            let (sin, cos) = x.sin_cos_();
            let each = [
                sin,
                cos,
                x.sin_(),
                x.cos_(),
                x.tan_(),
                x.atan_(),
                x.sinh_(),
                x.cosh_(),
                x.tanh_(),
                x.asinh_(),
                (1.0 + x).acosh_(),
                (x / 2.0).asin_(),
                (x / 2.0).acos_(),
                (x / 2.0).atanh_(),
                x.exp_(),
                x.exp2_(),
                x.exp_m1_(),
                x.ln_(),
                x.ln_1p_(),
                x.log10_(),
                x.log2_(),
                x.cbrt_(),
                x.atan2_(-0.3),
                x.powf_(1.7),
                x.powi_(-3),
                x.hypot_(0.3),
                (1e4 * x).sin_(),
            ];
            for v in each {
                sum = (sum ^ v.to_bits()).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        assert_eq!(sum, 15_836_666_025_175_326_039);
    }
}
