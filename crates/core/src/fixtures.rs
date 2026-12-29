//! Pictures of the game for the tests, from `tests/fixtures`.

use crate::grid::Picture;
use std::io::Read;

pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// Reads a PNG whose lines all store the difference to the line above.
fn read(name: &str, channels: usize) -> (usize, usize, Vec<u8>) {
    let png = std::fs::read(format!("{}/tests/fixtures/{name}.png", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let number = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
    let (width, height, size) = (number(16), number(20), number(33));
    let mut lines = Vec::new();
    flate2::read::ZlibDecoder::new(&png[41..41 + size]).read_to_end(&mut lines).unwrap();
    let mut above = vec![0u8; width * channels];
    let mut out = Vec::with_capacity(width * height * channels);
    for line in lines.chunks_exact(width * channels + 1) {
        above.iter_mut().zip(&line[1..]).for_each(|(a, b)| *a = a.wrapping_add(*b));
        out.extend_from_slice(&above);
    }
    (width, height, out)
}

pub fn color(name: &str) -> Image {
    let (width, height, rgb) = read(name, 3);
    Image { width, height, rgb }
}

pub fn gray(name: &str) -> Image {
    let (width, height, levels) = read(name, 1);
    Image { width, height, rgb: levels.into_iter().flat_map(|level| [level; 3]).collect() }
}

impl Image {
    pub fn picture(&self) -> Picture<'_> {
        Picture { width: self.width, height: self.height, rgb: &self.rgb }
    }

    /// The same picture smaller or larger, with mixed pixels.
    pub fn smooth(&self, scale: f64) -> Self {
        let (width, height) = ((self.width as f64 * scale) as usize, (self.height as f64 * scale) as usize);
        // The parts of the pixels along one side that one new pixel covers, or two neighbours when it is smaller than one
        let parts = |at: usize, most: usize| -> Vec<(usize, f64)> {
            let (middle, half) = ((at as f64 + 0.5) / scale, (0.5 / scale).max(0.5));
            let (from, to) = ((middle - half).max(0.0), (middle + half).min(most as f64));
            (from as usize..(to.ceil() as usize).min(most)).map(|n| (n, ((n + 1) as f64).min(to) - (n as f64).max(from))).collect()
        };
        let columns: Vec<_> = (0..width).map(|x| parts(x, self.width)).collect();
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            let lines = parts(y, self.height);
            for column in &columns {
                let (mut sum, mut all) = ([0.0; 3], 0.0);
                for (line, down) in &lines {
                    for (x, right) in column {
                        let at = (line * self.width + x) * 3;
                        (0..3).for_each(|c| sum[c] += f64::from(self.rgb[at + c]) * down * right);
                        all += down * right;
                    }
                }
                rgb.extend(sum.map(|s| (s / all).round() as u8));
            }
        }
        Self { width, height, rgb }
    }

    /// The picture as gamescope gives it raw: whole levels, but one colour for each four pixels.
    pub fn as_raw(&self) -> Self {
        let color = |x: usize, y: usize| {
            let at = (y.min(self.height - 1) * self.width + x.min(self.width - 1)) * 3;
            [0, 1, 2].map(|c| f64::from(self.rgb[at + c]))
        };
        let level = |c: [f64; 3]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        let pixel = |x: usize, y: usize| {
            let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(right, down)| color(x / 2 * 2 + right, y / 2 * 2 + down));
            let mean = [0, 1, 2].map(|c| four.iter().map(|p| p[c]).sum::<f64>() / 4.0);
            let (own, shared) = (level(color(x, y)), level(mean));
            [0, 1, 2].map(|c| (own + mean[c] - shared).round() as u8)
        };
        let rgb = (0..self.height).flat_map(|y| (0..self.width).flat_map(move |x| pixel(x, y))).collect();
        Self { width: self.width, height: self.height, rgb }
    }

    /// The same picture smaller or larger, without mixing pixels.
    pub fn scaled(&self, scale: f64) -> Self {
        let (width, height) = ((self.width as f64 * scale) as usize, (self.height as f64 * scale) as usize);
        let from = |at: usize, most: usize| (((at as f64 + 0.5) / scale) as usize).min(most - 1);
        let at = |x: usize, y: usize| (from(y, self.height) * self.width + from(x, self.width)) * 3;
        let rgb = (0..height).flat_map(|y| (0..width).flat_map(move |x| (0..3).map(move |c| (x, y, c))));
        Self { width, height, rgb: rgb.map(|(x, y, c)| self.rgb[at(x, y) + c]).collect() }
    }
}
