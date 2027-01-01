//! What a terminal, an agent or a browser can look at.

use nihilo_ir::{Frame, Picture, Rgb, Wave, base64};

/// Pixels a picture has to have to be one; below that it is a light.
const PICTURE: u32 = 64;

pub fn is_picture(f: &Frame) -> bool {
    f.width * f.height >= PICTURE
}

/// How many pixels are not black, as `expect lit` counts them, and how many there are.
pub fn lit(f: &Frame) -> (usize, usize) {
    let channels = usize::from(f.channels).max(1);
    let lit = f.bytes().map_or(0, |pixels| pixels.chunks(channels).filter(|p| p.iter().any(|v| *v != 0)).count());
    (lit, f.width as usize * f.height as usize)
}

/// The frame as a file, each pixel `scale` times as large.
pub fn png(f: &Frame, scale: u32) -> Option<Vec<u8>> {
    let (pixels, channels, scale) = (f.bytes()?, usize::from(f.channels), scale as usize);
    let row = f.width as usize * channels;
    let mut data = Vec::with_capacity(pixels.len() * scale * scale);
    for line in pixels.chunks(row.max(1)) {
        for _ in 0..scale {
            data.extend(line.chunks(channels).flat_map(|p| p.repeat(scale)));
        }
    }
    let mut out = Vec::new();
    let mut e = png::Encoder::new(&mut out, f.width * scale as u32, f.height * scale as u32);
    e.set_color(if channels == 1 { png::ColorType::Grayscale } else { png::ColorType::Rgb });
    e.set_depth(png::BitDepth::Eight);
    let mut writer = e.write_header().ok()?;
    writer.write_image_data(&data).ok()?;
    writer.finish().ok()?;
    Some(out)
}

/// Where a display does not show what it should: the wanted picture at a quarter of its light, and in it red what should be brighter, blue
/// what should be darker. `None` if the two have not the same size.
pub fn difference(wanted: &Picture, f: &Frame) -> Option<Frame> {
    let differing = wanted.differing(f)?;
    let (is, mut pixels) = (f.bytes()?, base64::decode(&wanted.pixels)?);
    let (channels, light) = (usize::from(f.channels), |p: &[u8]| p.iter().max().copied().map_or(0, u32::from));
    let (most, full) = (light(&is).max(1), light(&pixels).max(1));
    let missing: Vec<bool> =
        differing.iter().map(|i| light(&pixels[3 * i..3 * i + 3]) * most >= light(&is[channels * i..channels * (i + 1)]) * full).collect();
    pixels.iter_mut().for_each(|v| *v /= 4);
    for (i, missing) in differing.iter().zip(missing) {
        pixels[3 * i..3 * i + 3].copy_from_slice(if missing { &[255, 0, 0] } else { &[0, 96, 255] });
    }
    Some(Frame { channels: 3, pixels: base64::encode(&pixels), ..f.clone() })
}

/// The frame in characters of 2 x 4 dots. A dot is what has more than half the light of
/// the brightest, since displays can be dimmed.
pub fn braille(f: &Frame) -> Option<String> {
    let (pixels, channels, w, h) = (f.bytes()?, usize::from(f.channels), f.width as usize, f.height as usize);
    let half = pixels.iter().max().copied().unwrap_or(0) / 2;
    let bright = |x: usize, y: usize| {
        let at = (y * w + x) * channels;
        x < w && y < h && pixels[at..at + channels].iter().any(|v| *v > half)
    };
    const DOTS: [(usize, usize); 8] = [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (0, 3), (1, 3)];
    let cell = |cx: usize, cy: usize| {
        let bits = (0..8).filter(|&i| bright(2 * cx + DOTS[i].0, 4 * cy + DOTS[i].1)).fold(0u32, |b, i| b | 1 << i);
        char::from_u32(0x2800 + bits).expect("a braille pattern")
    };
    let lines = (0..h.div_ceil(4)).map(|cy| (0..w.div_ceil(2)).map(|cx| cell(cx, cy)).collect::<String>());
    Some(lines.collect::<Vec<_>>().join("\n"))
}

/// How much of red, green and blue a light gives, each up to 255.
pub fn light(f: &Frame) -> Option<Rgb> {
    let pixels = f.bytes()?;
    match pixels[..] {
        [g] => Some(Rgb([g; 3])),
        [r, g, b, ..] => Some(Rgb([r, g, b])),
        _ => None,
    }
}

/// `#40ff00`, for a light.
pub fn colour(f: &Frame) -> Option<String> {
    light(f).map(|c| c.to_string())
}

/// The course of a voltage in one line of text, and the range it covers.
pub fn sketch(w: &Wave, columns: usize) -> Option<(String, f64, f64)> {
    const STEPS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let (first, last) = (w.points.first()?, w.points.last()?);
    let (low, high) = w.points.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let span = (last.0 - first.0).max(f64::MIN_POSITIVE);
    // Mean over the time of each column: a tone looks half as high as a level.
    let mut sums = vec![(0.0, 0.0); columns];
    let mut add = |t0: f64, v0: f64, t1: f64, v1: f64| {
        let place = |t: f64| (t - first.0) / span * columns as f64;
        let (from, to) = (place(t0), place(t1));
        for (c, s) in sums.iter_mut().enumerate().take(columns.min(to as usize + 1)).skip(from as usize) {
            let (a, b) = (from.max(c as f64), to.min(c as f64 + 1.0));
            if b > a {
                let at = |x: f64| v0 + (v1 - v0) * (x - from) / (to - from);
                s.0 += (b - a) * (at(a) + at(b)) / 2.0;
                s.1 += b - a;
            }
        }
    };
    for p in w.points.windows(2) {
        add(p[0].0, p[0].1, p[1].0, p[1].1);
    }
    let level = |(sum, width): &(f64, f64)| {
        let v = if *width > 0.0 { sum / width } else { low };
        STEPS[(((v - low) / (high - low).max(1e-3)) * 7.0).round().clamp(0.0, 7.0) as usize]
    };
    Some((sums.iter().map(level).collect(), low, high))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32, channels: u8, pixels: &[u8]) -> Frame {
        Frame { part: 0, at: 0.0, width, height, channels, pixels: base64::encode(pixels) }
    }

    #[test]
    fn dots() {
        // A diagonal, then the last column of five rows.
        let f = frame(3, 5, 1, &[255, 0, 9, 0, 255, 0, 0, 0, 255, 0, 0, 255, 0, 0, 255]);
        assert_eq!(braille(&f).unwrap(), "⠑⡄\n⠀⠁");
        let dimmed = frame(3, 5, 1, &[40, 0, 1, 0, 40, 0, 0, 0, 40, 0, 0, 40, 0, 0, 40]);
        assert_eq!(braille(&dimmed), braille(&f));
        assert!(lit(&frame(2, 1, 1, &[0, 0])) == (0, 2) && lit(&dimmed).0 > 0);
        assert_eq!(braille(&frame(2, 4, 1, &[0; 8])).unwrap(), "\u{2800}");
        assert_eq!(braille(&frame(3, 5, 1, &[0; 14])), None);
    }

    #[test]
    fn files_read_back() {
        let f = frame(2, 1, 3, &[1, 2, 3, 250, 0, 9]);
        let file = png(&f, 2).unwrap();
        let mut r = png::Decoder::new(std::io::Cursor::new(file)).read_info().unwrap();
        let mut data = vec![0; r.output_buffer_size().unwrap()];
        let info = r.next_frame(&mut data).unwrap();
        assert_eq!((info.width, info.height, info.color_type), (4, 2, png::ColorType::Rgb));
        let line = [1, 2, 3, 1, 2, 3, 250, 0, 9, 250, 0, 9];
        assert_eq!(data, [line, line].concat());
        assert_eq!(colour(&frame(1, 1, 3, &[255, 16, 0])).unwrap(), "#ff1000");
    }

    #[test]
    fn what_differs() {
        let wanted = |pixels: &[u8]| Picture { file: String::new(), width: 2, height: 2, pixels: base64::encode(pixels) };
        // On top as it should be; below one is missing and one is too much.
        let w = wanted(&[200, 100, 0, 0, 0, 0, 200, 200, 200, 0, 0, 0]);
        let red_and_blue = [50, 25, 0, 0, 0, 0, 255, 0, 0, 0, 96, 255];
        let grey = difference(&w, &frame(2, 2, 1, &[90, 0, 0, 90])).unwrap();
        assert_eq!((grey.channels, grey.bytes().unwrap()), (3, red_and_blue.to_vec()));
        let dimmed = difference(&w, &frame(2, 2, 3, &[100, 50, 0, 0, 0, 0, 0, 0, 0, 100, 0, 0])).unwrap();
        assert_eq!(dimmed.bytes().unwrap(), red_and_blue);
        assert_eq!(difference(&w, &frame(4, 1, 1, &[0; 4])), None);
    }

    #[test]
    fn courses() {
        let wave = |points: &[(f64, f64)]| Wave::new(0, points.to_vec());
        let ramp = sketch(&wave(&[(0.0, 0.0), (8.0, 3.3)]), 8).unwrap();
        assert_eq!(ramp, ("▁▂▃▄▅▆▇█".to_string(), 0.0, 3.3));
        let step = sketch(&wave(&[(1.0, 0.0), (2.0, 0.0), (2.0, 5.0), (3.0, 5.0)]), 6).unwrap();
        assert_eq!(step.0, "▁▁▁███");
        assert_eq!(sketch(&wave(&[(0.0, 3.3), (1.0, 3.3)]), 4).unwrap().0, "▁▁▁▁");
        assert_eq!(sketch(&wave(&[]), 4), None);
    }
}
