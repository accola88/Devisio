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

    /// The same picture smaller or larger, without mixing pixels.
    pub fn scaled(&self, scale: f64) -> Self {
        let (width, height) = ((self.width as f64 * scale) as usize, (self.height as f64 * scale) as usize);
        let from = |at: usize, most: usize| (((at as f64 + 0.5) / scale) as usize).min(most - 1);
        let at = |x: usize, y: usize| (from(y, self.height) * self.width + from(x, self.width)) * 3;
        let rgb = (0..height).flat_map(|y| (0..width).flat_map(move |x| (0..3).map(move |c| (x, y, c))));
        Self { width, height, rgb: rgb.map(|(x, y, c)| self.rgb[at(x, y) + c]).collect() }
    }
}
