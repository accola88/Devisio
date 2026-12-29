//! Finds the rewards of the Runeshape Combinations panel of an Expedition in a picture of the game, and cuts out their
//! text. The measures and thresholds come from Kalandra (AGPL-3.0), which took them from screenshots.

use crate::grid::{Picture, WIDEST};
use std::ops::Range;

/// Pixels of one byte, from black to white.
#[derive(Debug, Clone, PartialEq)]
pub struct Gray {
    pub width: usize,
    pub height: usize,
    pub levels: Vec<u8>,
}

/// A row of the panel in pixels of the picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    /// The name of the reward is on a second line, under the runes.
    pub wrapped: bool,
}

// The panel grows with the height of the game, so these are shares of it
const ROW_WIDTH: f64 = 0.456;
const ROW_HEIGHT: f64 = 0.037;
const WRAPPED_HEIGHT: f64 = 0.068;
const TOLERANCE: f64 = 0.007;
const LARGEST_GAP: f64 = 0.016;
/// The border that the controller draws around its row is lower than this.
const BORDER: f64 = 0.008;
/// The part of the picture that can show the panel.
const AREA: (f64, f64) = (0.62, 0.8);
/// The line between the two bands of a wrapped row keeps this share of the brightness, the gap between two rows less.
const DIVIDER: f64 = 0.68;
const DARKEST_PAPER: f64 = 90.0;
/// How bright a row is at least, next to the brightest ones. The share that finds the most of the list counts.
const PAPER: [f64; 4] = [0.68, 0.72, 0.76, 0.8];
/// The height in which the rows are looked for.
const SEARCH_HEIGHT: f64 = 720.0;

impl Gray {
    /// The upper part of the picture from a column on, not larger than `area`. Pixels are left out and not mixed when
    /// it gets smaller, because the lines between the rows are thin.
    fn of(picture: &Picture, left: f64, area: (f64, f64), scale: f64) -> Self {
        let most = ((picture.width as f64 - left).max(0.0), picture.height as f64);
        let (width, height) = ((area.0.min(most.0) * scale).round() as usize, (area.1.min(most.1) * scale).round() as usize);
        let from = |at: usize, end: usize| (((at as f64 + 0.5) / scale) as usize).min(end.saturating_sub(1));
        let level = |x: usize, y: usize| {
            let at = (from(y, picture.height) * picture.width + (left as usize + from(x, picture.width)).min(picture.width - 1)) * 3;
            picture.rgb.get(at..at + 3).map_or(0, |p| (3 * u32::from(p[0]) + 6 * u32::from(p[1]) + u32::from(p[2])) / 10)
        };
        let levels = (0..width * height).map(|at| level(at % width, at / width) as u8).collect();
        Self { width, height, levels }
    }

    /// Removes what touches the edges of the box but is no letter: the line above a name and the torn edge of the paper.
    fn clean(&mut self, (columns, lines): (Lines, Lines)) {
        let is_edge = |x: usize, y: usize| x == columns.start || x + 1 == columns.end || y == lines.start || y + 1 == lines.end;
        let mut seen = vec![false; self.levels.len()];
        for (x, y) in lines.clone().flat_map(|y| columns.clone().map(move |x| (x, y))).filter(|(x, y)| is_edge(*x, *y)) {
            let mut spot = Vec::new();
            let mut open = vec![(x, y)];
            while let Some((x, y)) = open.pop() {
                let at = y * self.width + x;
                if columns.contains(&x) && lines.contains(&y) && self.levels[at] < 235 && !std::mem::replace(&mut seen[at], true) {
                    spot.push((x, y));
                    open.extend((0..9).map(|n| (x + n % 3 - 1, y + n / 3 - 1)));
                }
            }
            // The box has room beside the text, but letters can reach its top and bottom
            let is_beside = spot.iter().any(|(x, _)| *x == columns.start || x + 1 == columns.end);
            let (top, bottom) = (spot.iter().map(|s| s.1).min(), spot.iter().map(|s| s.1).max());
            if is_beside || 5 * (bottom.unwrap_or(0) - top.unwrap_or(0)) < lines.len() {
                spot.into_iter().for_each(|(x, y)| self.levels[y * self.width + x] = 255);
            }
        }
    }

    /// The image as a file of the format PGM.
    pub fn pgm(&self) -> Vec<u8> {
        let mut file = format!("P5\n{} {}\n255\n", self.width, self.height).into_bytes();
        file.extend_from_slice(&self.levels);
        file
    }

    fn at(&self, x: usize, y: usize) -> f64 {
        f64::from(self.levels[y * self.width + x])
    }
}

type Lines = Range<usize>;

/// How bright each line is between two edges.
struct Levels {
    left: Vec<f64>,
    right: Vec<f64>,
    /// The brighter half of each line, because the border of a rune darkens only one.
    both: Vec<f64>,
    brightest: f64,
}

fn mean(levels: &[f64], lines: &Lines) -> f64 {
    levels[lines.clone()].iter().sum::<f64>() / lines.len() as f64
}

impl Levels {
    fn of(image: &Gray, sums: &[u32], left: usize, width: usize) -> Self {
        let half = width / 2;
        let share = |y: usize, from: usize, to: usize| {
            let line = y * (image.width + 1);
            f64::from(sums[line + to] - sums[line + from]) / (to - from) as f64
        };
        let halves = |from, to| (0..image.height).map(|y| share(y, from, to)).collect::<Vec<_>>();
        let (first, second) = (halves(left, left + half), halves(left + half, left + width));
        let both: Vec<f64> = first.iter().zip(&second).map(|(a, b)| a.max(*b)).collect();
        let mut sorted = both.clone();
        sorted.sort_by(f64::total_cmp);
        let brightest = sorted[((sorted.len() - 1) as f64 * 0.97) as usize];
        Self { left: first, right: second, both, brightest }
    }

    /// Whether two spans are the bands of one row whose name is under its runes.
    fn is_one_row(&self, upper: &Lines, lower: &Lines, window: f64) -> bool {
        if (lower.end - upper.start) as f64 > (WRAPPED_HEIGHT + TOLERANCE) * window {
            return false;
        }
        let paper = mean(&self.both, upper).max(mean(&self.both, lower));
        self.both[upper.end..lower.start].iter().all(|level| *level >= DIVIDER * paper)
    }

    /// The lines whose two halves are both as bright as paper.
    fn paper(&self, share: f64, window: f64) -> Vec<Lines> {
        if self.brightest < DARKEST_PAPER {
            return Vec::new();
        }
        let least = self.brightest * share;
        let mut spans: Vec<Lines> = Vec::new();
        let mut start = None;
        for y in 0..=self.both.len() {
            let is_paper = self.both.get(y).is_some_and(|level| *level >= least);
            match (is_paper, start) {
                (true, None) => start = Some(y),
                (false, Some(from)) => {
                    start = None;
                    match spans.last_mut() {
                        Some(last) if self.is_one_row(last, &(from..y), window) => last.end = y,
                        _ => spans.push(from..y),
                    }
                }
                _ => {}
            }
        }
        spans.retain(|span| mean(&self.left, span) >= least && mean(&self.right, span) >= least);
        spans
    }
}

/// The longest list of spans that are as high as a row and follow each other as closely as those of the panel.
fn longest_list(spans: &[Lines], window: f64) -> Vec<Lines> {
    let is_row = |height: f64| [ROW_HEIGHT, WRAPPED_HEIGHT].iter().any(|h| (height / window - h).abs() <= TOLERANCE);
    let (mut best, mut list): (Vec<Lines>, Vec<Lines>) = Default::default();
    for span in spans.iter().filter(|s| s.len() as f64 > BORDER * window) {
        if !is_row(span.len() as f64) {
            list.clear();
            continue;
        }
        if list.last().is_some_and(|last| (span.start - last.end) as f64 > LARGEST_GAP * window) {
            list.clear();
        }
        list.push(span.clone());
        if list.len() > best.len() {
            best.clone_from(&list);
        }
    }
    best
}

/// How much brighter the rows are inside their left and right edges than outside.
fn contrast(image: &Gray, rows: &[Lines], left: usize, width: usize) -> f64 {
    let at = |x: usize, y: usize| image.at(x.min(image.width - 1), y);
    let lines: Vec<usize> = rows.iter().flat_map(Clone::clone).collect();
    let edges = |y: usize| at(left + 2, y) - at(left.saturating_sub(3), y) + at(left + width - 3, y) - at(left + width + 2, y);
    lines.iter().map(|y| edges(*y)).sum::<f64>() / lines.len().max(1) as f64
}

struct Found {
    left: usize,
    rows: Vec<Lines>,
    contrast: f64,
}

impl Found {
    fn lines(&self) -> usize {
        self.rows.iter().map(ExactSizeIterator::len).sum()
    }
}

/// The rows in an image in which the game is `window` pixels high.
fn rows_in(image: &Gray, window: f64) -> Option<Found> {
    let width = (ROW_WIDTH * window).round() as usize;
    if image.width < width || image.height == 0 {
        return None;
    }
    let mut sums = Vec::with_capacity((image.width + 1) * image.height);
    for line in image.levels.chunks_exact(image.width) {
        let mut sum = 0;
        sums.push(0);
        sums.extend(line.iter().map(|level| {
            sum += u32::from(*level);
            sum
        }));
    }
    let mut found: [Option<Found>; PAPER.len()] = Default::default();
    for left in (0..=image.width - width).step_by(2) {
        let levels = Levels::of(image, &sums, left, width);
        for (best, share) in found.iter_mut().zip(PAPER) {
            let rows = longest_list(&levels.paper(share, window), window);
            if rows.is_empty() {
                continue;
            }
            let contrast = contrast(image, &rows, left, width);
            if best.as_ref().is_none_or(|best| contrast > best.contrast) {
                *best = Some(Found { left, rows, contrast });
            }
        }
    }
    // Lists that differ by less than a part of a row are the same, and the clearest edges are the right ones
    let most = found.iter().flatten().map(Found::lines).max()? as f64;
    let enough = most - 0.25 * ROW_HEIGHT * window;
    let same = found.into_iter().flatten().filter(|f| f.lines() as f64 >= enough);
    same.reduce(|best, other| if other.contrast > best.contrast { other } else { best })
}

/// The whole rows of an open panel from top to bottom, and none without one.
pub fn find_rows(picture: &Picture) -> Vec<Row> {
    let height = picture.height as f64;
    if picture.width == 0 || height < 1.0 {
        return Vec::new();
    }
    let bar = ((picture.width as f64 - WIDEST * height) / 2.0).max(0.0);
    let scale = (SEARCH_HEIGHT / height).min(1.0);
    let image = Gray::of(picture, bar, (AREA.0 * height, AREA.1 * height), scale);
    let window = height * scale;
    let Some(Found { left, rows, .. }) = rows_in(&image, window) else { return Vec::new() };
    let row = |lines: Lines| Row {
        left: bar + left as f64 / scale,
        top: lines.start as f64 / scale,
        width: ROW_WIDTH * height,
        height: lines.len() as f64 / scale,
        wrapped: lines.len() as f64 / window > (ROW_HEIGHT + WRAPPED_HEIGHT) / 2.0,
    };
    rows.into_iter().map(row).collect()
}

/// The text of a row's reward alone, black on white, or `None` when the row has none.
pub fn text_of(picture: &Picture, row: &Row) -> Option<Gray> {
    const MARGIN: usize = 20;
    let window = picture.height as f64;
    let image = Gray::of(picture, row.left, (row.width, row.top + row.height), 1.0);
    // Without the torn paper at the edges, and only the lower band of a wrapped row
    let (from, to) = if row.wrapped { (0.54, 0.985) } else { (0.12, 0.97) };
    let (top, bottom) = ((row.top + row.height * from).round() as usize, (row.top + row.height * to).round() as usize);
    let bottom = bottom.min(image.height);
    let right = image.width.checked_sub((0.005 * window).round() as usize)?;
    if top >= bottom || right == 0 {
        return None;
    }
    let paper = (top..bottom).flat_map(|y| (0..right).step_by(4).map(move |x| (x, y))).map(|(x, y)| image.at(x, y));
    let paper = paper.clone().sum::<f64>() / paper.count() as f64;
    let has_ink = |x: usize| (top..bottom).any(|y| image.at(x, y) < paper / 2.0);
    // The text ends at the right, and the runes are farther from it than its widest space
    let last = (0..right).rev().find(|x| has_ink(*x))?;
    let mut first = last;
    for x in (0..last).rev() {
        if has_ink(x) {
            first = x;
        } else if (first - x) as f64 > 0.0105 * window {
            break;
        }
    }
    let padding = (0.006 * window).round() as usize;
    let (first, last) = (first.saturating_sub(padding), (last + 1 + padding).min(image.width));
    let (width, height) = (last - first + 2 * MARGIN, bottom - top + 2 * MARGIN);
    let mut levels = vec![255; width * height];
    for y in top..bottom {
        for x in first..last {
            // Darkens the thin strokes, which are gray in small windows, and hides the stains of the paper
            let share = (image.at(x, y) / (paper * 0.88)).min(1.0);
            levels[(y - top + MARGIN) * width + x - first + MARGIN] = (share.powi(3) * 255.0) as u8;
        }
    }
    let mut text = Gray { width, height, levels };
    text.clean((MARGIN..width - MARGIN, MARGIN..height - MARGIN));
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{self, Image};

    /// A 16:9 game of random dark colors, with a real capture of the panel at a place.
    fn game(height: usize, panel: Option<(&Image, usize, usize)>) -> Image {
        let width = (height as f64 * 16.0 / 9.0).round() as usize;
        let mut seed = 7u32;
        let mut dark = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345) % (1 << 31);
            (seed >> 8) as u8 & 127
        };
        let mut rgb: Vec<u8> = (0..width * height).flat_map(|_| [dark(); 3]).collect();
        if let Some((panel, left, top)) = panel {
            for (y, line) in panel.rgb.chunks_exact(panel.width * 3).enumerate() {
                let at = ((top + y) * width + left) * 3;
                rgb[at..at + line.len()].copy_from_slice(line);
            }
        }
        Image { width, height, rgb }
    }

    fn panel(name: &str) -> Image {
        fixtures::gray(&format!("panel/panel-{name}"))
    }

    fn rows(game: &Image) -> Vec<Row> {
        find_rows(&game.picture())
    }

    fn is_near(a: f64, b: f64, by: f64) {
        assert!((a - b).abs() < by, "{a} is not {b}");
    }

    #[test]
    fn finds_names_beside_the_runes() {
        let found = rows(&game(998, Some((&panel("998"), 30, 120))));
        assert_eq!(found.len(), 5);
        for (row, top) in found.iter().zip([131.0, 175.0, 219.0, 263.0, 307.0]) {
            assert!(!row.wrapped);
            is_near(row.top, top, 4.0);
            is_near(row.left, 36.0, 4.0);
            is_near(row.width, 455.0, 3.0);
        }
    }

    #[test]
    fn finds_names_under_the_runes_without_the_row_that_is_cut_off() {
        let found = rows(&game(2160, Some((&panel("2160"), 60, 250))));
        assert_eq!(found.iter().map(|r| r.wrapped).collect::<Vec<_>>(), [true, true, true, true, false, false, false, false]);
    }

    #[test]
    fn finds_a_short_list_over_bright_paper() {
        for (left, top) in [(0, 90), (1, 90), (0, 91), (1, 91)] {
            let found = rows(&game(1125, Some((&panel("1125"), left, top))));
            assert_eq!(found.len(), 2);
            for (row, at) in found.iter().zip([159.0, 208.0]) {
                is_near(row.top - top as f64 + 90.0, at, 5.0);
                is_near(row.left - left as f64, 52.0, 5.0);
            }
        }
    }

    #[test]
    fn finds_the_controllers_rows_in_every_light() {
        let dark = panel("1124");
        for lit in 0..4 {
            for light in [1.0, 1.06, 1.12, 1.18] {
                let level = |(at, level): (usize, &u8)| {
                    let row = (at / 3 / dark.width).checked_sub(16).map(|y| (y as f64 / 84.3) as usize);
                    if row == Some(lit) { (f64::from(*level) * light) as u8 } else { *level }
                };
                let rgb = dark.rgb.iter().enumerate().map(level).collect();
                let found = rows(&game(1124, Some((&Image { rgb, ..dark }, 36, 262))));
                assert_eq!(found.len(), 4);
                for (i, row) in found.iter().enumerate() {
                    assert!(row.wrapped);
                    is_near(row.top, 278.0 + i as f64 * 84.3, 5.0);
                }
            }
        }
    }

    #[test]
    fn leaves_out_the_border_of_the_selected_row() {
        for top in [632, 633] {
            let found = rows(&game(1440, Some((&panel("1440"), 50, top))));
            assert_eq!(found.len(), 4);
            for (row, at) in found.iter().zip([643.0, 752.0, 860.0, 968.0]) {
                assert!(row.wrapped && row.height < 102.0);
                is_near(row.top - top as f64 + 632.0, at, 5.0);
            }
        }
    }

    #[test]
    fn skips_the_black_bars_of_a_very_wide_window() {
        let game = game(998, Some((&panel("998"), 30, 120)));
        let (width, bar) = (3549, 577);
        let mut rgb = vec![0; width * game.height * 3];
        for (y, line) in game.rgb.chunks_exact(game.width * 3).enumerate() {
            let at = (y * width + bar) * 3;
            rgb[at..at + line.len()].copy_from_slice(line);
        }
        let found = rows(&Image { width, height: game.height, rgb });
        assert_eq!(found.len(), 5);
        is_near(found[0].left, 36.0 + 577.0, 4.0);
    }

    #[test]
    fn finds_nothing_without_the_panel() {
        let flat = |level| Image { width: 1280, height: 720, rgb: vec![level; 1280 * 720 * 3] };
        for image in [game(998, None), flat(0), flat(255), Image { width: 100, height: 576, rgb: vec![170; 172_800] }] {
            assert_eq!(rows(&image), []);
        }
        assert_eq!(rows(&Image { width: 0, height: 0, rgb: vec![] }), []);
        // Bright bars as other panels have them
        for (width, height, count) in [(328, 27, true), (328, 38, false), (328, 12, false), (160, 27, false)] {
            let mut image = game(720, None);
            for top in (100..400).step_by(height + 6) {
                for y in top..top + height {
                    image.rgb[(y * 1280 + 20) * 3..(y * 1280 + 20 + width) * 3].fill(170);
                }
            }
            assert_eq!(!rows(&image).is_empty(), count, "{width} x {height}");
        }
    }

    /// Writes the texts of all captures into a folder, to try text recognition with them.
    #[test]
    #[ignore = "needs the variable OCR with a folder"]
    fn writes_the_texts() {
        let folder = std::env::var("OCR").unwrap();
        for (name, height) in [("998", 998), ("1124", 1124), ("1125", 1125), ("1440", 1440), ("2160", 2160), ("german", 1124)] {
            let game = game(height, Some((&panel(name), 30, 120)));
            for (i, row) in rows(&game).iter().enumerate() {
                let text = text_of(&game.picture(), row).unwrap();
                std::fs::write(format!("{folder}/{name}-{i}.pgm"), text.pgm()).unwrap();
            }
        }
    }

    #[test]
    fn cuts_out_only_the_text() {
        let game = game(998, Some((&panel("998"), 30, 120)));
        for row in rows(&game) {
            let text = text_of(&game.picture(), &row).unwrap();
            // The runes end at 224 pixels, the text is between 233 and 492
            assert!(text.width < 492 - 226 + 40, "{}", text.width);
            assert!(text.levels.iter().filter(|l| **l < 100).count() > 200);
            let is_white = |x: usize| (0..text.height).all(|y| text.levels[y * text.width + x] == 255);
            assert!(is_white(0) && is_white(text.width - 1));
        }
        let empty = Row { left: 700.0, top: 5000.0, width: 455.0, height: 37.0, wrapped: false };
        assert_eq!(text_of(&game.picture(), &empty), None);
    }
}
