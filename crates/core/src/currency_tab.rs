//! Reads the stash tab for currency in a picture of the game: what lies in each cell, and how many.
//!
//! Most cells of that tab belong to one currency, and their icons tell the tab from all others. The cells in the two rows
//! at the bottom take what the user puts there, so the icon tells what it is. The numbers are compared with those of the
//! game digit by digit. Whatever is not clear stays unread, since a wrong number is worse than none.

use crate::grid::{Correction, Grid, Layout, Picture};
use std::io::Read;

/// Pixels of a cell at a height of 2160. All places here are in them, from the upper left corner of the cells of a normal tab.
const CELL: f64 = 105.0;
/// Between two cells of a group.
const STEP: f64 = 121.5;
/// Fields on each side of the print of an icon, which covers this many pixels.
const SIDE: usize = 16;
const FIELD: f64 = 103.5 / SIDE as f64;

/// The first cell of a row, the step to the next one, and what lies there.
type Row = ((f64, f64), f64, &'static [&'static str]);
const ROWS: &[Row] = &[
    ((39.0, 56.0), STEP, &["Orb of Transmutation", "Greater Orb of Transmutation", "Perfect Orb of Transmutation"]),
    ((39.0, 191.0), STEP, &["Orb of Augmentation", "Greater Orb of Augmentation", "Perfect Orb of Augmentation"]),
    ((39.0, 326.0), STEP, &["Regal Orb", "Greater Regal Orb", "Perfect Regal Orb"]),
    ((39.0, 461.0), STEP, &["Exalted Orb", "Greater Exalted Orb", "Perfect Exalted Orb"]),
    ((39.0, 596.0), STEP, &["Chaos Orb", "Greater Chaos Orb", "Perfect Chaos Orb"]),
    ((444.0, 56.0), 135.0, &["Orb of Alchemy", "Vaal Orb", "Orb of Annulment"]),
    ((444.0, 191.0), 135.0, &["Orb of Chance", "Fracturing Orb", "Divine Orb"]),
    ((511.5, 326.0), 135.0, &["Mirror of Kalandra", "Hinekora's Lock"]),
    ((876.0, 56.0), STEP, &["Lesser Jeweller's Orb", "Greater Jeweller's Orb", "Perfect Jeweller's Orb"]),
    ((1119.0, 191.0), STEP, &["Artificer's Orb"]),
    ((849.0, 365.0), 135.0, &["Arcanist's Etcher", "Armourer's Scrap", "Blacksmith's Whetstone"]),
    ((984.0, 500.0), 135.0, &["Glassblower's Bauble", "Gemcutter's Prism"]),
    ((1119.0, 677.0), STEP, &["Scroll of Wisdom"]),
    ((376.5, 852.0), 135.0, &["Transmutation Shard", "Regal Shard", "Chance Shard", "Artificer's Shard"]),
];
/// The rows for anything.
const FREE: [(f64, f64); 2] = [(215.0, 1001.0), (215.0, 1122.5)];
const FREE_CELLS: usize = 7;

/// How far the tab may lie from where it should, and the steps of the search.
const REACH: i32 = 12;
const COARSE: i32 = 3;
/// How well the icon of a cell with an own currency must fit, and the faint one while that is empty. In a real tab they reach
/// 0.88 and 0.76, and in others 0.57. Something else, such as a window of the game, lies over a cell that fits less.
const LEAST_ICON: f64 = 0.8;
const LEAST_FAINT: f64 = 0.7;
/// The part of these cells that must fit.
const LEAST_CELLS: f64 = 0.5;
/// No field of an empty free cell is as bright as this.
const DARK: f64 = 45.0;
/// The same for a free cell, whose icon can be any, and how much better than all others it must fit.
const LEAST_FREE: f64 = 0.9;
const LEAST_LEAD: f64 = 0.03;
/// How well a digit must fit, and how much better than all others. In a real tab they reach 0.95 and lead by 0.22, and at a
/// height of 1080 it is 0.81 and 0.15.
const LEAST_DIGIT: f64 = 0.76;
const LEAST_DIGIT_LEAD: f64 = 0.15;
/// How much brighter a digit must be than its line, for each of its nine steps. That is 28 at the most, and less than 8 in a soft picture.
const LEAST_CONTRAST: f64 = 5.0;
/// The same in parts of the digit before it, as all of a number are equally bright. The art behind them is not.
const LEAST_CONTRAST_BEHIND: f64 = 0.4;
/// What fits less is surely no digit. There it reaches 0.5, and 0.6 at a height of 1080.
const MOST_NOTHING: f64 = 0.62;
/// In a smaller picture the digits are not clear enough for that, so more cells stay unread there.
const SMALL: f64 = 0.48;
const MOST_NOTHING_SMALL: f64 = 0.42;
/// The same behind a digit that was read: a number that loses its end is worse than one that is not read.
const MOST_NOTHING_BEHIND: f64 = 0.5;
/// Below this part of its light an icon only marks an empty cell.
const DIM: f64 = 0.5;

/// What the icon of a cell tells.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Full,
    Empty,
    Other,
}

/// What a cell holds.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    /// The English name. `None` for an icon that is not known, or not for sure.
    pub name: Option<String>,
    /// `None` when the number cannot be read.
    pub count: Option<u32>,
    /// The middle, in parts of the width and of the height of the picture.
    pub x: f64,
    pub y: f64,
}

struct Icon {
    names: Vec<String>,
    /// Red, green, blue and alpha of each field.
    fields: Vec<[f64; 4]>,
}

fn icons() -> Vec<Icon> {
    let mut data = Vec::new();
    flate2::read::ZlibDecoder::new(&include_bytes!("../../../data/icons.bin")[..]).read_to_end(&mut data).expect("bundled");
    let size = u32::from_le_bytes(data[..4].try_into().expect("four bytes")) as usize;
    let (names, prints) = data[4..].split_at(size);
    let names = std::str::from_utf8(names).expect("bundled");
    let read = |(names, print): (&str, &[u8])| Icon {
        names: names.split('\t').map(str::to_owned).collect(),
        fields: print.chunks_exact(4).map(|p| [0, 1, 2, 3].map(|c| f64::from(p[c]))).collect(),
    };
    names.lines().zip(prints.chunks_exact(SIDE * SIDE * 4)).map(read).collect()
}

/// A digit as the game draws it. The numbers are its light, and none is where the picture behind it shows.
struct Digit {
    value: u32,
    /// How far the drawn part is from the left and right edge.
    ink: (usize, usize),
    /// The place of each field that counts, and its light.
    fields: Vec<(usize, usize, f64)>,
}

/// The rows of the picture that a digit can cover, below the edge of its cell.
const DIGIT_TOP: f64 = 5.0;
const DIGIT_ROWS: usize = 26;
/// Where the numbers begin, from the edge of the cell.
const DIGIT_LEFT: f64 = 10.0;

/// The digits as they look when a pixel of the picture is this large in pixels at a height of 2160.
fn digits(scale: f64) -> Vec<Digit> {
    // A smaller picture mixes what lies side by side, and once more where a value is taken between its pixels
    let size = 1.0 / scale;
    let spread = if size > 1.05 { (size * size - 1.0) / 12.0 + size * size / 8.0 } else { 0.0 };
    let reach = if spread > 0.0 { (3.0 * spread.sqrt()).ceil() as i32 } else { 0 };
    let weight = |by: i32| if by == 0 { 1.0 } else { (-f64::from(by * by) / (2.0 * spread)).exp() };
    let all: f64 = (-reach..=reach).map(weight).sum();
    let text = include_str!("../../../data/digits.txt");
    let read = |part: &str| {
        let mut lines = part.lines();
        let value = lines.next()?.trim().parse().ok()?;
        let rows: Vec<Vec<f64>> = lines.map(|line| line.bytes().map(|b| if b == b'.' { 0.0 } else { f64::from(b - b'0') }).collect()).collect();
        let width = rows.first()?.len();
        let at = |x: usize, y: usize| rows.get(y).and_then(|row| row.get(x)).copied().unwrap_or(0.0);
        let mixed = |x: usize, y: usize| {
            let part = |right: i32, down: i32| match (usize::try_from(x as i32 + right), usize::try_from(y as i32 + down)) {
                (Ok(x), Ok(y)) => at(x, y) * weight(right) * weight(down),
                _ => 0.0,
            };
            (-reach..=reach).flat_map(|down| (-reach..=reach).map(move |right| (right, down))).map(|(right, down)| part(right, down)).sum::<f64>() / (all * all)
        };
        let has_ink = |x: &usize| (0..rows.len()).any(|y| at(*x, y) >= 5.0);
        // The game draws a thin dark line around each digit, which tells it from bright art
        let is_near = |x: usize, y: usize| (x.saturating_sub(1)..=x + 1).any(|x| (y.saturating_sub(1)..=y + 1).any(|y| at(x, y) >= 5.0));
        let fields = (0..rows.len()).flat_map(|y| (0..width).map(move |x| (x, y))).filter(|&(x, y)| is_near(x, y)).map(|(x, y)| (x, y, mixed(x, y)));
        Some(Digit { value, ink: ((0..width).find(has_ink)?, (0..width).rfind(has_ink)?), fields: fields.collect() })
    };
    text.split("= ").skip(1).filter_map(read).collect()
}

/// How alike two rows of numbers are, from -1 to 1, whatever their brightness and contrast. The second is how much one
/// grows with the other.
fn likeness(pairs: impl Iterator<Item = (f64, f64)>) -> (f64, f64) {
    let (mut count, mut a, mut b, mut aa, mut bb, mut ab) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for (x, y) in pairs {
        count += 1.0;
        a += x;
        b += y;
        aa += x * x;
        bb += y * y;
        ab += x * y;
    }
    let (spread_a, spread_b, both) = (aa * count - a * a, bb * count - b * b, ab * count - a * b);
    if spread_a <= 0.0 || spread_b <= 0.0 { (0.0, 0.0) } else { (both / (spread_a * spread_b).sqrt(), both / spread_a) }
}

/// A part of the picture with the sums of all colours from its corner, which give the mean of any field at once.
struct Sums {
    width: usize,
    height: usize,
    sums: Vec<[u32; 3]>,
}

impl Sums {
    fn of(picture: &Picture, width: usize, height: usize) -> Self {
        let (width, height) = (width.min(picture.width), height.min(picture.height));
        let mut sums = vec![[0u32; 3]; (width + 1) * (height + 1)];
        for y in 0..height {
            let mut row = [0u32; 3];
            for x in 0..width {
                let at = (y * picture.width + x) * 3;
                // `mean` only needs differences, so the sums of a very large picture may wrap
                (0..3).for_each(|c| row[c] = row[c].wrapping_add(u32::from(picture.rgb[at + c])));
                let above = sums[y * (width + 1) + x + 1];
                sums[(y + 1) * (width + 1) + x + 1] = [0, 1, 2].map(|c| above[c].wrapping_add(row[c]));
            }
        }
        Self { width, height, sums }
    }

    fn mean(&self, left: f64, top: f64, side: f64) -> [f64; 3] {
        let edge = |at: f64, most: usize| (at.round().max(0.0) as usize).min(most);
        let (x0, x1) = (edge(left, self.width), edge(left + side, self.width));
        let (y0, y1) = (edge(top, self.height), edge(top + side, self.height));
        let count = ((x1 - x0) * (y1 - y0)).max(1) as f64;
        let at = |x: usize, y: usize| self.sums[y * (self.width + 1) + x];
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        [0, 1, 2].map(|n| f64::from(d[n].wrapping_sub(b[n]).wrapping_sub(c[n]).wrapping_add(a[n])) / count)
    }
}

/// The tab in a picture: the corner of its cells and the size of a pixel at a height of 2160.
struct Tab<'a> {
    picture: &'a Picture<'a>,
    sums: &'a Sums,
    left: f64,
    top: f64,
    scale: f64,
}

impl Tab<'_> {
    fn icon_at(&self, (x, y): (f64, f64)) -> Vec<[f64; 3]> {
        let place = |at: f64, field: usize| at + field as f64 * FIELD;
        let field = |n: usize| {
            let (x, y) = (place(x - 0.5, n % SIDE), place(y - 1.5, n / SIDE));
            self.sums.mean(self.left + x * self.scale, self.top + y * self.scale, FIELD * self.scale)
        };
        (0..SIDE * SIDE).map(field).collect()
    }

    /// How well an icon fits what is in a cell, and how bright that is in comparison.
    fn fit(seen: &[[f64; 3]], icon: &Icon) -> (f64, f64) {
        // The cells are of a dark blue. In the corner lies the number
        const GROUND: [f64; 3] = [3.0, 3.0, 35.0];
        let is_free = |n: &usize| n / SIDE >= 5 || n % SIDE >= 9;
        let pair = |n: usize| {
            let [.., alpha] = icon.fields[n];
            [0, 1, 2].map(|c| (icon.fields[n][c] * alpha / 255.0 + GROUND[c] * (1.0 - alpha / 255.0), seen[n][c]))
        };
        likeness((0..SIDE * SIDE).filter(is_free).flat_map(pair))
    }

    /// How well the faint icon of an empty cell fits, which has lost most of its colour.
    fn faint_fit(seen: &[[f64; 3]], icon: &Icon) -> f64 {
        let is_inside = |n: &usize| (2..SIDE - 2).contains(&(n / SIDE)) && (2..SIDE - 2).contains(&(n % SIDE));
        let gray = |c: &[f64]| c[..3].iter().sum::<f64>();
        likeness((0..SIDE * SIDE).filter(is_inside).map(|n| (gray(&icon.fields[n]) * icon.fields[n][3] / 255.0, gray(&seen[n])))).0
    }

    /// How well a cell with an own currency fits, and what that tells.
    fn look(&self, place: (f64, f64), icon: &Icon) -> (f64, Look) {
        let seen = self.icon_at(place);
        let ((like, grows), faint) = (Self::fit(&seen, icon), Self::faint_fit(&seen, icon));
        match grows >= DIM {
            true => (like, if like >= LEAST_ICON { Look::Full } else { Look::Other }),
            false => (like.max(faint), if faint >= LEAST_FAINT && grows > 0.0 { Look::Empty } else { Look::Other }),
        }
    }

    /// The light of a pixel of the game at a height of 2160. The digits are white, and the art behind them has a colour.
    fn light(&self, x: f64, y: f64) -> f64 {
        let (x, y) = (self.left + (x + 0.5) * self.scale - 0.5, self.top + (y + 0.5) * self.scale - 0.5);
        let pixel = |x: f64, y: f64| {
            let at = (y.clamp(0.0, self.picture.height as f64 - 1.0) as usize * self.picture.width + x.clamp(0.0, self.picture.width as f64 - 1.0) as usize) * 3;
            f64::from(*self.picture.rgb[at..at + 3].iter().min().expect("three colours"))
        };
        let (right, down) = (x - x.floor(), y - y.floor());
        let row = |y: f64| pixel(x.floor(), y) * (1.0 - right) + pixel(x.floor() + 1.0, y) * right;
        row(y.floor()) * (1.0 - down) + row(y.floor() + 1.0) * down
    }

    /// The number in the corner of a cell. `Err` when something is there that cannot be read, with how well the two best digits
    /// fit it, and `Ok(None)` when nothing is.
    fn number_at(&self, (x, y): (f64, f64), digits: &[Digit]) -> Result<Option<u32>, (f64, f64)> {
        const COLUMNS: usize = 80;
        const MARGIN: i32 = 3;
        let rows = DIGIT_ROWS as i32 + 2 * MARGIN;
        // The text can begin between two pixels
        let sample = |(right, down): (f64, f64)| -> Vec<f64> {
            let places = (0..rows).flat_map(|row| (0..COLUMNS).map(move |column| (column as f64 + right, f64::from(row - MARGIN) + down)));
            places.map(|(column, row)| self.light(x + column, y + DIGIT_TOP + row)).collect()
        };
        let samples = [(0.0, 0.0), (0.5, 0.0), (0.0, 0.5), (0.5, 0.5)].map(sample);
        let fit = |digit: &Digit, ink: usize, down: i32| {
            let left = ink as i32 - digit.ink.0 as i32;
            let place = |x: usize, y: usize| (y as i32 + down + MARGIN) as usize * COLUMNS + ((left + x as i32).max(0) as usize).min(COLUMNS - 1);
            let like = |light: &Vec<f64>| likeness(digit.fields.iter().map(|&(x, y, level)| (level, light[place(x, y)])));
            samples.iter().map(like).max_by(|a, b| a.0.total_cmp(&b.0)).expect("there are four")
        };
        let (mut number, mut count, mut from, mut downs) = (0, 0, DIGIT_LEFT as usize..=DIGIT_LEFT as usize + 6, -MARGIN..=MARGIN);
        let mut contrast = LEAST_CONTRAST;
        loop {
            let mut found: Vec<((f64, f64), usize, i32, &Digit)> = Vec::new();
            for digit in digits {
                let places = from.clone().flat_map(|ink| downs.clone().map(move |down| (ink, down)));
                let best = places.map(|(ink, down)| (fit(digit, ink, down), ink, down)).filter(|((_, grows), ..)| *grows > contrast);
                found.extend(best.map(|(fit, ink, down)| (fit, ink, down, digit)).max_by(|a, b| a.0 .0.total_cmp(&b.0 .0)));
            }
            found.sort_by(|a, b| b.0 .0.total_cmp(&a.0 .0));
            let [best, next] = [0, 1].map(|n| found.get(n).map_or(0.0, |f| f.0 .0));
            log::trace!("{x} {y}: {:?}", found.iter().take(3).map(|f| (f.3.value, (f.0 .0 * 100.0).round(), f.1, f.2)).collect::<Vec<_>>());
            if best < LEAST_DIGIT {
                // Something that is nearly a digit may be one
                let most = match count {
                    _ if self.scale < SMALL => MOST_NOTHING_SMALL,
                    0 => MOST_NOTHING,
                    _ => MOST_NOTHING_BEHIND,
                };
                return if best > most { Err((best, next)) } else { Ok((count > 0).then_some(number)) };
            }
            let ((_, grows), ink, down, digit) = found[0];
            if best - next < LEAST_DIGIT_LEAD || count == 5 {
                return Err((best, next));
            }
            number = number * 10 + digit.value;
            count += 1;
            contrast = grows * LEAST_CONTRAST_BEHIND;
            let end = ink + digit.ink.1 - digit.ink.0;
            from = end + 1..=end + 6;
            downs = down.max(1 - MARGIN) - 1..=down.min(MARGIN - 1) + 1;
        }
    }
}

/// The cells of the tab with something in them, or `None` when the picture does not show that tab.
pub fn read(picture: &Picture, correction: Correction) -> Option<Vec<Cell>> {
    let (width, height) = (picture.width as f64, picture.height as f64);
    if picture.width < 64 || picture.height < 64 {
        return None;
    }
    let icons = icons();
    let icon_of = |name: &str| icons.iter().find(|i| i.names.iter().any(|n| n == name));
    let own: Vec<((f64, f64), &str, &Icon)> = ROWS
        .iter()
        .flat_map(|(start, step, names)| names.iter().enumerate().map(move |(n, name)| ((start.0 + n as f64 * step, start.1), *name)))
        .map(|(place, name)| (place, name, icon_of(name).expect("the bundled icons have all of them")))
        .collect();

    let sums = Sums::of(picture, picture.width, picture.height);
    let layouts = [(false, false), (true, false), (false, true), (true, true)].map(|(folder, controller)| Layout { quad: false, folder, controller });
    let tab_at = |(left, top, scale): (f64, f64, f64)| Tab { picture, sums: &sums, left, top, scale };
    let score = |place: (f64, f64, f64)| {
        let tab = tab_at(place);
        own.iter().map(|(at, _, icon)| tab.look(*at, icon).0).sum::<f64>() / own.len() as f64
    };
    let around = |(left, top, scale): (f64, f64, f64), reach: i32, step: i32| {
        let steps = move || (-reach..=reach).step_by(step as usize).map(move |by| f64::from(by) * scale);
        let places = steps().flat_map(|right| steps().map(move |down| (left + right, top + down, scale)));
        places.map(|place| (score(place), place)).max_by(|a, b| a.0.total_cmp(&b.0))
    };
    let start = |layout| {
        let grid = Grid::of(width, height, layout, correction);
        around((grid.left, grid.top, grid.cell / CELL), REACH, COARSE)
    };
    let (_, near) = layouts.into_iter().filter_map(start).max_by(|a, b| a.0.total_cmp(&b.0))?;
    let (likeness, place) = around(near, COARSE - 1, 1)?;
    let tab = tab_at(place);
    let looks: Vec<(f64, Look)> = own.iter().map(|(at, _, icon)| tab.look(*at, icon)).collect();
    let share = looks.iter().filter(|(_, look)| *look != Look::Other).count() as f64 / looks.len() as f64;
    log::debug!("currency tab: {likeness:.2} at {place:?}, {:.0} % of the icons fit", share * 100.0);
    if share < LEAST_CELLS {
        return None;
    }

    let digits = digits(tab.scale);
    let cell = |(x, y): (f64, f64), name: Option<String>, count| {
        let middle = |start: f64, at: f64| start + (at + CELL / 2.0) * tab.scale;
        Cell { name, count, x: middle(tab.left, x) / width, y: middle(tab.top, y) / height }
    };
    let mut cells = Vec::new();
    let mut fits = Vec::new();
    for ((at, name, _), (like, look)) in own.iter().zip(&looks) {
        let number = tab.number_at(*at, &digits);
        log::trace!("{name}: {like:.2}, {number:?}");
        let count = match (look, number) {
            // In a dark picture a full cell can look as faint as an empty one, but only a full one has a number
            (Look::Full | Look::Empty, Ok(Some(count))) => Some(count),
            (Look::Empty, Ok(None)) => Some(0),
            _ => None,
        };
        if count.is_none() {
            fits.push((*like, number.err()));
        }
        cells.push(cell(*at, Some((*name).to_owned()), count));
    }
    for (x, y) in FREE {
        for at in (0..FREE_CELLS).map(|n| (x + n as f64 * STEP, y)) {
            let seen = tab.icon_at(at);
            let number = tab.number_at(at, &digits);
            let mut found: Vec<(f64, &Icon)> = icons.iter().map(|icon| (Tab::fit(&seen, icon).0, icon)).collect();
            found.sort_by(|a, b| b.0.total_cmp(&a.0));
            log::trace!("free: {:?}, {number:?}", found.iter().take(3).map(|(like, icon)| ((like * 100.0).round(), &icon.names)).collect::<Vec<_>>());
            if number == Ok(None) && seen.iter().flatten().all(|light| *light < DARK) {
                // Nothing lies there
                continue;
            }
            let is_sure = found[0].0 >= LEAST_FREE && found[0].0 - found[1].0 >= LEAST_LEAD;
            let name = Some(&found[0].1.names).filter(|names| is_sure && names.len() == 1).map(|names| names[0].clone());
            if !matches!(number, Ok(Some(_))) {
                fits.push((found[0].0, number.err()));
            }
            cells.push(cell(at, name, number.ok().flatten()));
        }
    }
    if cells.iter().all(|cell| cell.count.is_none_or(|count| count == 0)) {
        // Too dark for any number, or a tab without anything. Both look the same
        cells.iter_mut().for_each(|cell| cell.count = None);
    }
    if !fits.is_empty() {
        // Tells what is wrong with a picture without telling the amounts
        let digit = |fit: Option<(f64, f64)>| fit.map_or("none".to_owned(), |(best, next)| format!("{best:.2} {next:.2}"));
        let fits: Vec<String> = fits.iter().map(|(icon, fit)| format!("{icon:.2}: {}", digit(*fit))).collect();
        log::info!("currency tab: {width}×{height} at {place:.2?}, icons {likeness:.2}, numbers not read (icon: two best digits): {}", fits.join(", "));
    }
    Some(cells)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{self, Image};

    /// A picture of the game with a part of a real one at this place.
    fn place(part: &Image, (left, top): (usize, usize)) -> Image {
        let (width, height) = (3840, 2160);
        let mut rgb = vec![6; width * height * 3];
        for (y, line) in part.rgb.chunks_exact(part.width * 3).enumerate().take(height - top) {
            rgb[((top + y) * width + left) * 3..][..line.len()].copy_from_slice(line);
        }
        Image { width, height, rgb }
    }

    fn game(corner: (usize, usize)) -> Image {
        place(&fixtures::color("grid/currency-tab-2160"), corner)
    }

    /// The amounts in the picture, which are made up and drawn with the digits of the game, in the order of `ROWS` and then of the free cells.
    const OWN: [u32; 37] = [
        145, 11, 5, 106, 23, 7, 12, 0, 0, 281, 9, 0, 25, 1, 5, 45, 9, 3, 5, 0, 6, 0, 0, 52, 4, 5, 55, 9, 439, 861, 1, 3, 162, 0, 4, 3, 6,
    ];
    const FREE_ONES: [(&str, u32); 14] = [
        ("Crimson Iron", 6),
        ("Vermilion Gold", 9),
        ("Verisium", 448),
        ("Gnawed Jawbone", 6),
        ("Gnawed Collarbone", 7),
        ("Scarlet Hide", 1),
        ("Sanguine Iron", 8),
        ("Owl Idol", 7),
        ("Preserved Jawbone", 7),
        ("Breach Splinter", 117),
        ("Sovereign Iron", 7),
        ("Uul-Netol's Catalyst", 52),
        ("Flesh Catalyst", 8),
        ("Omen of Sinistral Exaltation", 3),
    ];

    type Reading = (Option<String>, Option<u32>);

    fn wanted() -> Vec<(String, u32)> {
        let names = ROWS.iter().flat_map(|row| row.2).map(|name| (*name).to_owned());
        names.zip(OWN).chain(FREE_ONES.map(|(name, count)| (name.to_owned(), count))).collect()
    }

    fn read_all(image: &Image) -> Vec<Reading> {
        read(&image.picture(), Correction::default()).expect("the tab is open").into_iter().map(|c| (c.name, c.count)).collect()
    }

    /// Everything that was read is right. Returns how many cells were not.
    fn unread(image: &Image, what: &str) -> usize {
        let cells = read_all(image);
        assert_eq!(cells.len(), 51, "{what}");
        let check = |((name, count), wanted): (&Reading, &(String, u32))| {
            assert!(name.as_ref().is_none_or(|n| *n == wanted.0), "{what}: {name:?} is {wanted:?}");
            assert!(count.is_none_or(|c| c == wanted.1), "{what}: {count:?} is {wanted:?}");
            name.is_none() || count.is_none()
        };
        cells.iter().zip(&wanted()).map(check).filter(|is_unread| *is_unread).count()
    }

    #[test]
    fn reads_every_cell_of_a_real_tab() {
        let game = game((31, 146));
        assert_eq!(unread(&game, "as it is"), 0);
        assert_eq!(unread(&game.as_raw(), "raw"), 0);
        let cells = read(&game.picture(), Correction::default()).unwrap();
        // The middle of the first one
        assert!((cells[0].x * 3840.0 - 125.5).abs() < 3.0 && (cells[0].y * 2160.0 - 360.5).abs() < 3.0, "{:?}", cells[0]);
    }

    #[test]
    fn finds_the_tab_where_it_can_be() {
        // Moved a bit, and below the row with the tabs of a folder
        for corner in [(39, 141), (22, 155), (31, 216)] {
            assert_eq!(unread(&game(corner), &format!("{corner:?}")), 0);
        }
    }

    /// The picture as it is when something between the game and Devisio has softened it.
    fn soften(image: &mut Image) {
        for step in [3, image.width * 3] {
            let before = image.rgb.clone();
            for n in step..before.len() - step {
                image.rgb[n] = ((u32::from(before[n - step]) + 2 * u32::from(before[n]) + u32::from(before[n + step]) + 2) / 4) as u8;
            }
        }
    }

    /// `unread` also checks that no number loses its end, such as 28 for 281.
    #[test]
    fn a_soft_picture_gives_no_wrong_number() {
        let mut game = game((31, 146));
        for (step, most) in [0, 2, 4, 14, 40, 51].into_iter().enumerate() {
            soften(&mut game);
            let missing = unread(&game, &format!("softened {} times", step + 1));
            println!("softened {} times: {missing} unread", step + 1);
            assert!(missing <= most, "softened {} times: {missing} unread", step + 1);
        }
    }

    /// The light of the picture depends on the monitor, above all with HDR. A full cell must never count as an empty one.
    #[test]
    fn a_dark_picture_gives_no_wrong_number() {
        for (light, most) in [(60, 0), (40, 2), (30, 2), (20, 2), (10, 51), (3, 51)] {
            let mut game = game((31, 146));
            game.rgb.iter_mut().for_each(|c| *c = (u32::from(*c) * light / 100) as u8);
            let Some(cells) = read(&game.picture(), Correction::default()) else { continue };
            let is_right = |cell: &&Cell, wanted: u32| cell.count.is_none_or(|count| count == wanted);
            let wrong = cells.iter().zip(OWN).filter(|(cell, wanted)| !is_right(cell, *wanted)).count();
            let missing = cells.iter().filter(|cell| cell.count.is_none()).count();
            println!("{light} %: {wrong} wrong, {missing} unread");
            assert!(wrong == 0 && missing <= most, "{light} %: {wrong} wrong, {missing} unread");
        }
    }

    /// Each height in pixels of the game, and how many cells may stay unread there.
    #[test]
    fn reads_the_tab_at_any_height() {
        for (height, most) in [(720, 51), (800, 51), (900, 51), (1080, 2), (1200, 1), (1440, 0), (1600, 0), (2880, 0)] {
            let missing = unread(&game((31, 146)).smooth(f64::from(height) / 2160.0), &height.to_string());
            assert!(missing <= most, "{height}: {missing} unread");
        }
    }

    /// The width of the screen moves the tab, as it does all others.
    #[test]
    fn reads_the_tab_on_any_screen() {
        let part = fixtures::color("grid/currency-tab-2160");
        for width in [2880, 3456, 5120, 7680] {
            let left = |width: usize| Grid::of(width as f64, 2160.0, Layout::default(), Correction::default()).left;
            let corner = 31.0 + left(width) - left(3840);
            let mut rgb = vec![6; width * 2160 * 3];
            for (y, line) in part.rgb.chunks_exact(part.width * 3).enumerate() {
                rgb[((146 + y) * width + corner as usize) * 3..][..line.len()].copy_from_slice(line);
            }
            assert_eq!(unread(&Image { width, height: 2160, rgb }, &width.to_string()), 0, "{width}");
        }
    }

    /// The numbers in another real tab, which is there at half the size. It has the only 0.
    #[test]
    fn reads_the_numbers_of_other_items() {
        let image = fixtures::color("grid/full-tab-2160");
        let picture = image.picture();
        let sums = Sums::of(&picture, 1, 1);
        let cell = image.width as f64 / 7.0;
        let number = |(x, y): (f64, f64)| {
            // In a normal tab the numbers lie a bit lower
            let tab = Tab { picture: &picture, sums: &sums, left: x * cell, top: y * cell + 1.0, scale: cell / CELL };
            tab.number_at((0.0, 0.0), &digits(tab.scale))
        };
        assert_eq!(number((2.0, 4.0)), Ok(Some(20)));
        for (place, count) in [((2.0, 0.0), 15), ((2.0, 1.0), 2), ((0.0, 6.0), 55)] {
            assert!(number(place).is_err() || number(place) == Ok(Some(count)), "{count}: {:?}", number(place));
        }
    }

    /// Paints a cell of the picture, which gets the place in the cell and the colour there.
    fn paint(game: &mut Image, (x, y): (f64, f64), color: impl Fn(usize, usize) -> [u8; 3]) {
        for down in 0..CELL as usize {
            for right in 0..CELL as usize {
                let at = ((251 + y as usize + down) * game.width + 34 + x as usize + right) * 3;
                game.rgb[at..at + 3].copy_from_slice(&color(right, down));
            }
        }
    }

    /// Someone who just began has little of all that, and the free cells are empty.
    #[test]
    fn reads_a_tab_that_is_nearly_empty() {
        let mut game = game((31, 146));
        let icons = icons();
        let places = ROWS.iter().flat_map(|(start, step, names)| names.iter().enumerate().map(move |(n, name)| ((start.0 + n as f64 * step, start.1), *name)));
        for (_, ((place, name), _)) in places.zip(OWN).enumerate().filter(|(n, (_, count))| n % 9 != 0 && *count > 0) {
            let icon = icons.iter().find(|i| i.names.iter().any(|n| n == name)).unwrap();
            let field = |at: usize| ((at as f64 / FIELD) as usize).min(SIDE - 1);
            paint(&mut game, place, |x, y| {
                let [r, g, b, alpha] = icon.fields[field(y) * SIDE + field(x)];
                let faint = 8.0 + (r + g + b) / 3.0 * alpha / 255.0 * 0.15;
                [faint as u8, (faint * 0.9) as u8, (faint * 0.7) as u8]
            });
        }
        for (x, y) in FREE {
            (0..FREE_CELLS).for_each(|n| paint(&mut game, (x + n as f64 * STEP, y), |_, _| [9, 9, 12]));
        }
        for image in [game.smooth(0.5), game] {
            let cells = read_all(&image);
            assert_eq!(cells.len(), 37);
            for (n, ((name, count), (_, own))) in cells.iter().zip(wanted()).enumerate() {
                assert_eq!(*count, Some(if n % 9 == 0 { own } else { 0 }), "{name:?}");
            }
        }
    }

    /// A window of the game with text lies over some of the cells. What is below must not count as empty.
    #[test]
    fn a_covered_cell_stays_unread() {
        let wanted = wanted();
        for (left, top) in [(300, 100), (90, 300), (430, 640), (0, 900), (700, 80), (260, 1000), (85, 0)] {
            let mut game = game((31, 146));
            for y in 0..420 {
                for x in 0..500 {
                    let is_text = y % 40 > 14 && y % 40 < 32 && (x / 5 * 7 + y / 40) % 5 < 2;
                    let at = ((251 + top + y) * game.width + 34 + left + x) * 3;
                    game.rgb[at..at + 3].copy_from_slice(&if is_text { [136, 136, 255] } else { [5, 5, 7] });
                }
            }
            let cells = read_all(&game);
            let is_known = cells.iter().filter(|(name, count)| name.is_some() && count.is_some()).count();
            assert!((20..51).contains(&is_known), "{left} {top}: {is_known}");
            for (name, count) in cells {
                let Some((name, count)) = name.zip(count) else { continue };
                assert!(wanted.contains(&(name.clone(), count)), "{left} {top}: {count} {name}");
            }
        }
    }

    /// Any number over any art. The digits are drawn here, since no picture has all of them.
    #[test]
    fn reads_any_number() {
        let game = game((31, 146));
        let digits = digits(1.0);
        let mut state = 7u32;
        let mut random = |most: u32| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (state >> 8) % most
        };
        let (mut missing, mut all) = (0, 0);
        for round in 0..400 {
            // The lower right part of a cell shows art without a number
            let (x, y) = (31 + 39 + 45 + random(20) as usize, 146 + [56, 191, 596][random(3) as usize] + 40 + random(20) as usize);
            let mut patch = Image { width: 90, height: 40, rgb: Vec::new() };
            for row in 0..40 {
                patch.rgb.extend_from_slice(&game.rgb[((y + row) * game.width + x) * 3..][..90 * 3]);
            }
            let number = random([10, 100, 1000, 5001][round % 4]).max(1);
            let mut ink = 12;
            for digit in number.to_string().bytes().map(|b| &digits[usize::from(b - b'0')]) {
                for &(x, y, level) in &digit.fields {
                    let at = ((y + 5) * 90 + ink + x - digit.ink.0) * 3;
                    patch.rgb[at..at + 3].fill((level * 25.0) as u8 + random(20) as u8);
                }
                ink += digit.ink.1 - digit.ink.0 + 3;
            }
            let picture = patch.picture();
            let sums = Sums::of(&picture, 1, 1);
            let tab = Tab { picture: &picture, sums: &sums, left: 0.0, top: 0.0, scale: 1.0 };
            let found = tab.number_at((0.0, 0.0), &digits);
            assert!(found.is_err() || found == Ok(Some(number)), "{number}: {found:?}");
            missing += usize::from(found.is_err());
            all += 1;
        }
        assert_eq!((missing, all), (0, 400));
    }

    #[test]
    fn is_not_fooled_by_other_tabs() {
        for name in ["full-tab-2160", "normal-folder-1125", "quad-no-folder-1125", "controller-normal-folder-1125", "ritual-1124"] {
            let part = fixtures::color(&format!("grid/{name}"));
            let part = if name.ends_with("2160") { part.scaled(2.0) } else { part.scaled(2160.0 / 1125.0) };
            assert_eq!(read(&place(&part, (34, 251)).picture(), Correction::default()), None, "{name}");
        }
        assert_eq!(read(&Image { width: 640, height: 360, rgb: vec![0; 640 * 360 * 3] }.picture(), Correction::default()), None);
        assert_eq!(read(&Picture { width: 0, height: 0, rgb: &[] }, Correction::default()), None);
    }
}
