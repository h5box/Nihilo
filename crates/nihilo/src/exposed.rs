//! What a picture of a scene loses in a camera: it is as bright as the light there and the time allow, and no two are the same.
//!
//! A camera chooses for how long it looks and then by how much it amplifies, so that a picture becomes `TARGET` bright in the mean. The order in
//! which it takes time and gain, and the target, are those of the mode `normal` that libcamera has for the sensor IMX708
//! (src/ipa/rpi/vc4/data/imx708.json of github.com/raspberrypi/libcamera, BSD-2-Clause). It needs some pictures to get there when the light
//! changes, which is left out: here each picture has the exposure that it would settle at.

use crate::brush::linear;
use nihilo_ir::Sensitivity;
use nihilo_ir::math::Exact as _;
use std::sync::LazyLock;

/// Of a full pixel, the mean of a picture.
const TARGET: f64 = 0.16;
/// Seconds and gain up to which it goes, one after the other: first longer, then more gain, and so on.
const STAGES: [(f64, f64); 4] = [(0.015, 1.0), (0.030, 2.0), (0.060, 4.0), (0.066_666, 16.0)];
const SHORTEST: f64 = 100e-6;

/// How somebody wants a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exposing {
    /// On something white, lx.
    pub light: f64,
    pub noise: bool,
    /// `false`: as bright as the page, whatever the light; the noise is that of this light all the same.
    pub exposure: bool,
}

/// Seconds and gain that together are `wanted` seconds at gain 1, or as much as there is.
fn divided(wanted: f64, frame: f64, gain_max: f64) -> (f64, f64) {
    let (mut time, mut gain) = (SHORTEST.min(frame), 1.0);
    for (longest, most) in STAGES {
        if time * gain >= wanted {
            break;
        }
        time = (wanted / gain).min(longest).min(frame).max(time);
        gain = (wanted / time).clamp(gain, most.min(gain_max).max(gain));
    }
    (time, gain)
}

/// A byte of a picture as light, and back: finer than a byte needs in the dark.
static LIGHT: LazyLock<Vec<f32>> = LazyLock::new(|| (0..256).map(|v| linear(f64::from(v) / 255.0) as f32).collect());
const STEPS: usize = 1 << 16;
static BYTE: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let coded = |c: f64| if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf_(1.0 / 2.4) - 0.055 };
    (0..STEPS).map(|i| (coded(i as f64 / (STEPS - 1) as f64) * 255.0 + 0.5) as u8).collect()
});

/// Numbers that scatter as the bell curve does, each as likely as any other: 16 even bits choose one.
static BELL: LazyLock<Vec<f32>> = LazyLock::new(|| (0..STEPS).map(|i| quantile((i as f64 + 0.5) / STEPS as f64) as f32).collect());

/// Below it lies the share `p` of the bell curve: P. J. Acklam's approximation, good to 1.15e-9 of the value.
fn quantile(p: f64) -> f64 {
    const A: [f64; 6] =
        [-3.969683028665376e1, 2.209460984245205e2, -2.759285104469687e2, 1.383_577_518_672_69e2, -3.066479806614716e1, 2.506628277459239];
    const B: [f64; 5] = [-5.447609879822406e1, 1.615858368580409e2, -1.556989798598866e2, 6.680131188771972e1, -1.328068155288572e1];
    const C: [f64; 6] =
        [-7.784894002430293e-3, -3.223964580411365e-1, -2.400758277161838, -2.549732539343734, 4.374664141464968, 2.938163982698783];
    const D: [f64; 4] = [7.784695709041462e-3, 3.224671290700398e-1, 2.445134137142996, 3.754408661907416];
    let row = |c: &[f64], x: f64| c.iter().fold(0.0, |sum, c| sum * x + c);
    let tail = |p: f64| {
        let q = (-2.0 * p.ln_()).sqrt();
        row(&C, q) / (row(&D, q) * q + 1.0)
    };
    if p < 0.02425 {
        tail(p)
    } else if p > 1.0 - 0.02425 {
        -tail(1.0 - p)
    } else {
        let (q, r) = (p - 0.5, (p - 0.5) * (p - 0.5));
        row(&A, r) * q / (row(&B, r) * r + 1.0)
    }
}

/// 64 even bits of a number, SplitMix64.
fn scattered(n: u64) -> u64 {
    let z = n.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The picture as the camera gives it. `hertz` bounds the time, `seed` is another one for each picture.
pub fn exposed(pixels: &mut [u8], s: &Sensitivity, how: &Exposing, hertz: f64, seed: u64) {
    if !how.noise && !how.exposure {
        return;
    }
    let (light, byte, bell) = (&*LIGHT, &*BYTE, &*BELL);
    // As the page has it something white is full.
    let wanted = if how.exposure {
        let share = [0.299, 0.587, 0.114];
        let sum: f64 =
            pixels.as_chunks::<3>().0.iter().map(|p| (0..3).map(|k| share[k] * f64::from(light[usize::from(p[k])])).sum::<f64>()).sum();
        TARGET / (sum / (pixels.len() / 3).max(1) as f64).max(1e-6)
    } else {
        1.0
    };
    let (time, gain) = divided(wanted * s.white_lxs / how.light, 1.0 / hertz, s.gain_max);
    let scale = if how.exposure { how.light * time * gain / s.white_lxs } else { 1.0 };
    let (scale, noise) = (scale as f32, (if how.noise { s.noise * gain.sqrt() } else { 0.0 }) as f32);
    let seed = scattered(seed);
    for (i, four) in pixels.chunks_mut(4).enumerate() {
        let bits = scattered(seed.wrapping_add(i as u64));
        for (k, p) in four.iter_mut().enumerate() {
            let full = light[usize::from(*p)] * scale;
            let seen = full + noise * full.sqrt() * bell[(bits >> (16 * k)) as usize & (STEPS - 1)];
            *p = byte[(seen.clamp(0.0, 1.0) * (STEPS - 1) as f32 + 0.5) as usize];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers of the package of the Camera Module 3.
    const IMX708: Sensitivity = Sensitivity { white_lxs: 16.0, noise: 0.0098, gain_max: 16.0 };

    fn stats(pixels: &[u8]) -> (f64, f64) {
        let light: Vec<f64> = pixels.iter().map(|p| linear(f64::from(*p) / 255.0)).collect();
        let mean = light.iter().sum::<f64>() / light.len() as f64;
        (mean, (light.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / light.len() as f64).sqrt())
    }

    /// libcamera has measured this sensor: in a light of 977 lx, 10.672 ms at gain 1.12 give 8627 of 65536 for a chart, which is as bright as a grey card,
    /// 18 %, by our estimate. A pixel of its value v scatters by 2.5 v^0.5 at gain 1.
    #[test]
    fn the_numbers_of_the_package_are_those_that_were_measured() {
        let card = 977.0 * 10.672e-3 * 1.12 * 0.18 / IMX708.white_lxs;
        assert!((card / (8627.0 / 65536.0) - 1.0).abs() < 0.005, "{card}");
        let full = 2.5 * 65536f64.sqrt() / 65536.0;
        assert!((full / IMX708.noise - 1.0).abs() < 0.005, "{full}");
    }

    /// Worked out by hand from the stages: 300 lx on a wall that gives back half of it want 17 ms, a camera of 50 pictures a second has them.
    #[test]
    fn first_it_looks_longer_then_it_amplifies() {
        let close = |(t, g): (f64, f64), at: f64, by: f64| assert!((t - at).abs() < 1e-9 && (g - by).abs() < 1e-9, "{t} s, gain {g}");
        close(divided(0.010, 1.0, 16.0), 0.010, 1.0);
        close(divided(0.024, 1.0, 16.0), 0.024, 1.0);
        close(divided(0.045, 1.0, 16.0), 0.030, 1.5);
        close(divided(0.080, 1.0, 16.0), 0.040, 2.0);
        // Not longer than until the next picture.
        close(divided(0.045, 0.02, 16.0), 0.020, 2.25);
        close(divided(0.045, 0.01, 16.0), 0.010, 4.5);
        // And no more than there is.
        close(divided(9.0, 0.02, 16.0), 0.020, 16.0);
        close(divided(9.0, 0.02, 8.0), 0.020, 8.0);
        close(divided(1e-6, 0.02, 16.0), SHORTEST, 1.0);
    }

    #[test]
    fn a_wall_is_as_bright_as_the_light_allows_and_scatters_as_light_does() {
        let wall = |lux: f64, noise: bool, exposure: bool| {
            let mut p = vec![188u8; 3 * 400_000];
            exposed(&mut p, &IMX708, &Exposing { light: lux, noise, exposure }, 100.0, 7);
            stats(&p)
        };
        let half = linear(188.0 / 255.0);
        for lux in [30.0, 100.0, 300.0, 3000.0] {
            let gain = (TARGET / half * 16.0 / lux / 0.01).clamp(1.0, 16.0);
            let (mean, scatter) = wall(lux, true, true);
            let bright = if gain < 16.0 { TARGET } else { half * lux * 0.01 * 16.0 / 16.0 };
            assert!((mean / bright - 1.0).abs() < 0.01, "{lux} lx: {mean} instead of {bright}");
            // Light comes in grains: a full pixel holds as many as scatter by 0.98 %, and a gain of 4 counts a quarter of them.
            let grains = bright / gain / (0.0098 * 0.0098);
            // A step of a byte scatters besides.
            let byte = (linear((188.0 + 0.5) / 255.0) - linear((188.0 - 0.5) / 255.0)) / 12f64.sqrt();
            let all = (bright * bright / grains + byte * byte * 0.3).sqrt();
            assert!((scatter / all - 1.0).abs() < 0.04, "{lux} lx, gain {gain}: {scatter} instead of {all}");
        }
        // 5 lx are too few for a hundred pictures a second.
        assert!(wall(5.0, false, true).0 < 0.3 * TARGET);
        // Each can be left out.
        assert!((wall(300.0, true, false).0 / half - 1.0).abs() < 0.01 && wall(300.0, true, false).1 > 0.005);
        assert!(wall(300.0, false, true).1 < 1e-9);
        let mut same = vec![1, 2, 3, 250, 251, 252];
        exposed(&mut same, &IMX708, &Exposing { light: 5.0, noise: false, exposure: false }, 50.0, 7);
        assert_eq!(same, [1, 2, 3, 250, 251, 252]);
    }

    /// Against tables of the normal distribution, and the same picture twice.
    #[test]
    fn it_scatters_as_the_bell_curve() {
        for (p, at) in [(0.5, 0.0), (0.841344746, 1.0), (0.977249868, 2.0), (0.998650102, 3.0), (0.00134989803, -3.0)] {
            assert!((quantile(p) - at).abs() < 1e-6, "{p}: {}", quantile(p));
        }
        let taken = |seed| {
            let mut p = vec![100u8; 3000];
            exposed(&mut p, &IMX708, &Exposing { light: 300.0, noise: true, exposure: true }, 50.0, seed);
            p
        };
        assert!(taken(1) == taken(1) && taken(1) != taken(2));
    }
}
