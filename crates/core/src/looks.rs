//! How the place of an item looks, to know it again when the same item is there later. It is a small picture of about one
//! cell, taken around the cursor when the item was priced.

use crate::grid::Picture;
use serde::{Deserialize, Serialize};

/// Fields on each side of the picture.
pub const SIDE: usize = 10;
/// How much the light must differ between the fields. A plain area, such as the ground, would be found again everywhere.
const LEAST_SPREAD: f64 = 7.0;
/// How well the light of two pictures must agree. In a real stash equal items reach 0.98, and others at most 0.88 unless
/// they have nearly the same art.
const LEAST_MATCH: f64 = 0.95;
/// How much the light may differ on average, of 255.
const MOST_LIGHT: f64 = 14.0;
/// How much the hue of the bright fields may differ on average.
const MOST_HUE: f64 = 24.0;

/// The side of the picture as a part of the height of the game, which is a bit less than a cell.
const WIDE: f64 = 0.044;

/// The mean colours of the fields, row by row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Look(Vec<[u8; 3]>);

impl TryFrom<String> for Look {
    type Error = &'static str;

    /// Reads two hexadecimal digits for each colour.
    fn try_from(text: String) -> Result<Self, Self::Error> {
        if text.len() != SIDE * SIDE * 6 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("not the picture of an item");
        }
        let color = |at: usize| u8::from_str_radix(&text[at..at + 2], 16).expect("only digits");
        Ok(Self((0..SIDE * SIDE).map(|n| [color(n * 6), color(n * 6 + 2), color(n * 6 + 4)]).collect()))
    }
}

impl From<Look> for String {
    fn from(look: Look) -> Self {
        look.0.iter().flatten().map(|c| format!("{c:02x}")).collect()
    }
}

/// The light of a field without its hue. The ground behind an item is blue, red or, below the cursor, green, and all of
/// these are dark here, while the art stands out.
fn light(color: &[u8; 3]) -> f64 {
    f64::from(*color.iter().min().expect("three colours"))
}

fn mean(values: impl ExactSizeIterator<Item = f64>) -> f64 {
    let count = values.len().max(1) as f64;
    values.sum::<f64>() / count
}

impl Look {
    /// What a picture of the game shows around a place, given in parts of its width and height.
    pub fn at(picture: &Picture, x: f64, y: f64) -> Self {
        let (width, height) = (picture.width as f64, picture.height as f64);
        let field = WIDE * height / SIDE as f64;
        let edge = |middle: f64, n: usize, most: usize| ((middle + (n as f64 - SIDE as f64 / 2.0) * field).floor().max(0.0) as usize).min(most);
        let mean = |n: usize| {
            let across = edge(x * width, n % SIDE, picture.width)..edge(x * width, n % SIDE + 1, picture.width);
            let (mut sum, mut count) = ([0u32; 3], 0);
            for row in edge(y * height, n / SIDE, picture.height)..edge(y * height, n / SIDE + 1, picture.height) {
                for pixel in picture.rgb[(row * picture.width + across.start) * 3..(row * picture.width + across.end) * 3].chunks_exact(3) {
                    (0..3).for_each(|c| sum[c] += u32::from(pixel[c]));
                    count += 1;
                }
            }
            sum.map(|s| (s / count.max(1)) as u8)
        };
        Self((0..SIDE * SIDE).map(mean).collect())
    }

    /// How far each field is from the mean light.
    fn relief(&self) -> Vec<f64> {
        let middle = mean(self.0.iter().map(light));
        self.0.iter().map(|c| light(c) - middle).collect()
    }

    /// It has light and dark parts, so another item would look different.
    pub fn is_telling(&self) -> bool {
        mean(self.relief().iter().map(|d| d * d)).sqrt() >= LEAST_SPREAD
    }

    /// Whether both show the same art.
    pub fn is_same(&self, other: &Self) -> bool {
        let (a, b) = (self.relief(), other.relief());
        let sum = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let most = (sum(&a, &a) * sum(&b, &b)).sqrt();
        let pairs = || self.0.iter().zip(&other.0);
        self.is_telling()
            && other.is_telling()
            && sum(&a, &b) >= LEAST_MATCH * most
            && mean(pairs().map(|(a, b)| (light(a) - light(b)).abs())) <= MOST_LIGHT
            && Self::hue_distance(pairs()) <= MOST_HUE
    }

    /// Gems of different colours can have the same shape. Dark fields are left out, since the ground changes its hue.
    fn hue_distance<'a>(pairs: impl Iterator<Item = (&'a [u8; 3], &'a [u8; 3])>) -> f64 {
        let hue = |c: &[u8; 3]| [f64::from(c[0]) - f64::from(c[1]), f64::from(c[1]) - f64::from(c[2])];
        let is_bright = |c: &[u8; 3]| c.iter().any(|c| *c >= 90);
        let far = pairs.filter(|(a, b)| is_bright(a) && is_bright(b)).map(|(a, b)| {
            let (a, b) = (hue(a), hue(b));
            (a[0] - b[0]).abs().max((a[1] - b[1]).abs())
        });
        mean(far.collect::<Vec<_>>().into_iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{self, Image};

    /// The columns and rows of the picture of a full tab.
    const SIZE: (usize, usize) = (7, 8);

    /// How a cell of a real tab looks, as the interface would take it.
    fn cell(image: &Image, (x, y): (usize, usize)) -> Look {
        let (wide, high) = (image.width as f64 / SIZE.0 as f64, image.height as f64 / SIZE.1 as f64);
        let field = |n: usize| {
            let start = |cell: usize, side: f64, field: usize| ((cell as f64 + 0.05 + 0.09 * field as f64) * side) as usize;
            let (left, right) = (start(x, wide, n % SIDE), start(x, wide, n % SIDE + 1));
            let (top, bottom) = (start(y, high, n / SIDE), start(y, high, n / SIDE + 1));
            let (mut sum, mut count) = ([0usize; 3], 0);
            for (y, x) in (top..bottom).flat_map(|y| (left..right).map(move |x| (y, x))) {
                let at = (y * image.width + x) * 3;
                (0..3).for_each(|c| sum[c] += usize::from(image.rgb[at + c]));
                count += 1;
            }
            sum.map(|s| (s / count) as u8)
        };
        Look((0..SIDE * SIDE).map(field).collect())
    }

    fn cells() -> impl Iterator<Item = (usize, usize)> {
        (0..SIZE.1).flat_map(|y| (0..SIZE.0).map(move |x| (x, y)))
    }

    /// The same tab with the ground of all items as it is below the cursor.
    fn below_cursor(image: &Image) -> Image {
        let green = |p: &[u8]| {
            let (r, g, b) = (p[0], p[1], p[2]);
            let blue = b.saturating_sub(r.max(g));
            let red = if r < 90 { r.saturating_sub(g.max(b)) } else { 0 };
            [r - red, g.max(g.saturating_add(blue / 4 * 3)).saturating_add(red / 2), b - blue]
        };
        Image { width: image.width, height: image.height, rgb: image.rgb.chunks_exact(3).flat_map(green).collect() }
    }

    #[test]
    fn knows_real_items_again() {
        let tab = fixtures::color("grid/full-tab-2160");
        let hovered = below_cursor(&tab);
        let brighter = Image { rgb: tab.rgb.iter().map(|c| c.saturating_add(c / 16 + 2)).collect(), ..tab.scaled(1.0) };
        let mut telling = 0;
        for at in cells() {
            let priced = cell(&hovered, at);
            if priced.is_telling() {
                telling += 1;
                assert!(priced.is_same(&cell(&tab, at)) && priced.is_same(&cell(&brighter, at)), "{at:?}");
            }
        }
        // Two show the ground beside the art of a large item
        assert!(telling >= 54, "{telling}");
    }

    #[test]
    fn tells_real_items_apart() {
        let tab = fixtures::color("grid/full-tab-2160");
        // Items with the same or nearly the same art
        let twins = [[(0, 7), (1, 6), (1, 7)], [(1, 3), (1, 5), (1, 5)], [(2, 3), (2, 5), (2, 5)], [(0, 3), (1, 4), (1, 4)], [(1, 2), (6, 7), (6, 7)]];
        for a in cells() {
            for b in cells().filter(|b| *b != a && !twins.iter().any(|t| t.contains(b) && t.contains(&a))) {
                assert!(!cell(&tab, a).is_same(&cell(&tab, b)), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn reads_the_place_of_an_item_in_any_resolution() {
        let tab = fixtures::color("grid/full-tab-2160");
        // The picture shows eight rows of cells, and not the whole height of the game
        let game = Image { width: tab.width, height: tab.width / 7 * 1080 / 52, rgb: [tab.rgb.clone(), vec![0; tab.width * 3 * 4000]].concat() };
        let place = |x: usize, y: usize| ((x as f64 + 0.5) / 7.0, (y as f64 + 0.5) * (tab.width as f64 / 7.0) / game.height as f64);
        let at = |image: &Image, (x, y): (f64, f64)| Look::at(&image.picture(), x, y);
        for scale in [1.0, 2.0] {
            assert!(at(&game, place(1, 0)).is_same(&at(&game.scaled(scale), place(1, 0))));
        }
        assert!(!at(&game, place(1, 0)).is_same(&at(&game, place(2, 0))));
        // At the edge there is less to see, but nothing breaks
        at(&game, (0.0, 0.0));
        at(&game, (1.0, 1.0));
        at(&game, (-3.0, 7.0));
    }

    #[test]
    fn needs_more_than_a_plain_area() {
        for color in [[4, 4, 42], [6, 38, 8], [12, 12, 12], [90, 75, 60], [200, 200, 200]] {
            let flat = Look(vec![color; SIDE * SIDE]);
            assert!(!flat.is_telling() && !flat.is_same(&flat));
        }
    }

    #[test]
    fn tells_gems_of_other_colours_apart() {
        let gem = |bright: [u8; 3]| Look((0..SIDE * SIDE).map(|n| if n % 10 > 2 && n / 10 % 4 > 0 { bright } else { [4, 4, 42] }).collect());
        assert!(gem([200, 60, 60]).is_same(&gem([195, 62, 64])));
        assert!(!gem([200, 60, 60]).is_same(&gem([60, 60, 200])));
    }

    #[test]
    fn keeps_its_text() {
        let look = cell(&fixtures::color("grid/full-tab-2160"), (1, 0));
        assert_eq!(Look::try_from(String::from(look.clone())), Ok(look));
        assert!(Look::try_from("ff".to_owned()).is_err());
        assert!(Look::try_from("ä".repeat(300)).is_err());
    }
}
