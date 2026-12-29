//! Finds the cells of a stash tab in a picture of the game, by the lines between them. The places and the thresholds
//! come from Kalandra (AGPL-3.0), which measured them in screenshots.

use serde::{Deserialize, Serialize};

/// A picture of the game, three bytes for each pixel.
pub struct Picture<'a> {
    pub width: usize,
    pub height: usize,
    pub rgb: &'a [u8],
}

/// What decides where the cells are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Layout {
    /// 24 cells on each side instead of 12, in the same place.
    pub quad: bool,
    /// The row with the tabs of a folder moves the cells down.
    pub folder: bool,
    /// The game shows its interface for controllers.
    pub controller: bool,
}

/// The upper left corner of the cells and the side of one.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Grid {
    pub left: f64,
    pub top: f64,
    pub cell: f64,
}

/// What the user adds to the places, in percent of the height of the game.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Correction {
    pub left: f64,
    pub top: f64,
    pub cell: f64,
}

/// The cells of an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Cells {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

/// The cells on each side of a normal tab.
pub const SIDE: u32 = 12;
/// A wider window gets black bars on both sides.
pub(crate) const WIDEST: f64 = 2.4;
const PLACES: [(bool, bool); 4] = [(false, true), (false, false), (true, true), (true, false)];

impl Layout {
    pub fn side(self) -> u32 {
        if self.quad { 2 * SIDE } else { SIDE }
    }
}

impl Grid {
    /// The grid in a window of this size, in its pixels.
    pub fn of(width: f64, height: f64, layout: Layout, correction: Correction) -> Self {
        let bar = ((width - WIDEST * height) / 2.0).max(0.0);
        let (left, top, cell, row) = if layout.controller {
            let wider = (width - 2.0 * bar) / height - 16.0 / 9.0;
            (311.0 / 1440.0 + 0.43 * wider, 229.0 / 1440.0, 72.0 / 1440.0, 5.0 / 1440.0)
        } else {
            (17.0 / 1080.0, 161.0 / 1080.0, 52.5 / 1080.0, 47.0 / 1440.0)
        };
        let share = |percent: f64| if percent.is_finite() { percent / 100.0 } else { 0.0 };
        let top = if layout.folder { top } else { top - row };
        let cell = (height * (cell + share(correction.cell))).max(1.0);
        Self {
            left: bar + height * (left + share(correction.left)),
            top: height * (top + share(correction.top)),
            cell: if layout.quad { cell / 2.0 } else { cell },
        }
    }
}

/// Whether a place is in the stash and not over the character or the world. The place is a part of the width and of the
/// height of the game. Tabs without cells, such as the one for currency, lie in the same part of the picture.
pub fn is_in_stash(x: f64, y: f64, aspect: f64, controller: bool, correction: Correction) -> bool {
    let layout = Layout { controller, ..Layout::default() };
    // Large enough that no side of a cell is below a pixel
    let height = 1000.0;
    let grid = Grid::of(aspect * height, height, layout, correction);
    let right = grid.left + (f64::from(SIDE) + 0.4) * grid.cell;
    (grid.left - 0.4 * grid.cell..right).contains(&(x * aspect * height)) && (0.08..0.85).contains(&y)
}

/// Whether a click there hits the cells of the open tab, and so changes one item at most. Above them are the tabs.
pub fn is_on_cells(x: f64, y: f64, aspect: f64, layout: Layout, correction: Correction) -> bool {
    let grid = Grid::of(aspect * 1000.0, 1000.0, Layout { quad: false, ..layout }, correction);
    let side = f64::from(SIDE) * grid.cell;
    (grid.left..grid.left + side).contains(&(x * aspect * 1000.0)) && (grid.top..grid.top + side).contains(&(y * 1000.0))
}

/// The cell of the inventory at a place, measured in a picture of the game. `None` beside its cells.
pub fn inventory_cell(x: f64, y: f64, aspect: f64) -> Option<Area> {
    const ROWS: f64 = 5.0;
    const CELL: f64 = 52.6 / 1080.0;
    const TOP: f64 = 589.0 / 1080.0;
    /// From the right edge of the game to the left edge of the cells.
    const START: f64 = 648.0 / 1080.0;
    let bar = ((aspect - WIDEST) / 2.0).max(0.0);
    let left = aspect - bar - START;
    let (column, row) = (((x * aspect - left) / CELL).floor(), ((y - TOP) / CELL).floor());
    ((0.0..f64::from(SIDE)).contains(&column) && (0.0..ROWS).contains(&row)).then(|| Area {
        x: (left + column * CELL) / aspect,
        y: TOP + row * CELL,
        w: CELL / aspect,
        h: CELL,
    })
}

/// The left upper corner of an item and its size, in parts of the width and of the height of the game.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Area {
    /// The cells of a tab that this outline of an item covers. An outline from a picture is a bit off, and stays as it is
    /// when it fits no cells, as in a tab for currency.
    pub fn on_cells(self, aspect: f64, controller: bool, correction: Correction) -> Self {
        let height = 1000.0;
        let width = aspect * height;
        // Most tabs are normal ones, whose lines a quad tab has too
        let layouts = [(false, false), (false, true), (true, false), (true, true)].map(|(quad, folder)| Layout { quad, folder, controller });
        for layout in layouts {
            let grid = Grid::of(width, height, layout, correction);
            let lines = |from: f64, to: f64, start: f64| {
                let (from, to) = ((from - start) / grid.cell, (to - start) / grid.cell);
                let is_near = |at: f64| (at - at.round()).abs() <= if layout.quad { 0.25 } else { 0.15 };
                let is_inside = from.round() >= 0.0 && to.round() <= f64::from(layout.side()) && to.round() > from.round();
                (is_near(from) && is_near(to) && is_inside).then(|| (start + from.round() * grid.cell, start + to.round() * grid.cell))
            };
            let columns = lines(self.x * width, (self.x + self.w) * width, grid.left);
            let rows = lines(self.y * height, (self.y + self.h) * height, grid.top);
            if let (Some((left, right)), Some((top, bottom))) = (columns, rows) {
                return Self { x: left / width, y: top / height, w: (right - left) / width, h: (bottom - top) / height };
            }
        }
        self
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The background that the game draws behind an item.
    Item,
    Empty,
    /// The art of an item, a tooltip or the world.
    Other,
}

impl Picture<'_> {
    pub(crate) fn pixel(&self, x: f64, y: f64) -> Option<[i32; 3]> {
        let (x, y) = (x.floor(), y.floor());
        if x < 0.0 || y < 0.0 || x >= self.width as f64 || y >= self.height as f64 {
            return None;
        }
        let at = (y as usize * self.width + x as usize) * 3;
        self.rgb.get(at..at + 3).map(|p| [p[0].into(), p[1].into(), p[2].into()])
    }
}

pub(crate) fn kind([r, g, b]: [i32; 3]) -> Kind {
    let is_blue = b - r.max(g) >= 18;
    // The character cannot use the item
    let is_red = r - g.max(b) >= 25;
    // The cursor is on the item
    let is_green = r.max(b) <= 20 && g - r.max(b) >= 18;
    if is_blue || is_red || is_green {
        return Kind::Item;
    }
    let brightest = r.max(g).max(b);
    if brightest <= 40 && brightest - r.min(g).min(b) <= 10 { Kind::Empty } else { Kind::Other }
}

/// Where along the side of a cell its line is read, away from the lines that cross it.
const ALONG: [f64; 4] = [0.15, 0.3, 0.7, 0.85];

/// Whether one side of a cell has a line, or `None` when the cells beside it cannot be read.
fn has_line(picture: &Picture, grid: Grid, is_column: bool, line: u32, cell: u32) -> Option<bool> {
    let (line_start, cell_start) = if is_column { (grid.left, grid.top) } else { (grid.top, grid.left) };
    let brightness = |offset: f64, is_cell: bool| -> Option<f64> {
        let place = line_start + (f64::from(line) + offset) * grid.cell;
        let mut sum = 0;
        for along in ALONG {
            let other = cell_start + (f64::from(cell) + along) * grid.cell;
            let pixel = if is_column { picture.pixel(place, other) } else { picture.pixel(other, place) }?;
            if is_cell && kind(pixel) == Kind::Other {
                return None;
            }
            sum += pixel.iter().sum::<i32>();
        }
        Some(f64::from(sum) / 3.0 / ALONG.len() as f64)
    };
    let beside = brightness(-0.15, true)?.max(brightness(0.15, true)?);
    let reach = (0.08 * grid.cell).round().max(1.0) as i32;
    let brightest = (-reach..=reach).filter_map(|px| brightness(f64::from(px) / grid.cell, false)).fold(0.0, f64::max);
    Some(brightest - beside >= 10.0)
}

/// The share of the sides that have a line, in a grid of half cells. With `between`, only those that a grid of whole
/// cells does not have. `None` when too few can be read.
fn lines(picture: &Picture, grid: Grid, is_column: bool, between: bool, (columns, rows): (u32, u32)) -> Option<f64> {
    let (across, along) = if is_column { (columns, rows) } else { (rows, columns) };
    let first = if between { 1 } else { 2 };
    let sides: Vec<bool> = (first..across)
        .step_by(2)
        .flat_map(|line| (0..along).filter_map(move |cell| has_line(picture, grid, is_column, line, cell)))
        .collect();
    (sides.len() >= 12).then(|| sides.iter().filter(|s| **s).count() as f64 / sides.len() as f64)
}

/// The place whose lines the picture shows best, with its grid of half cells.
pub(crate) fn best_place<P: Copy>(picture: &Picture, places: &[P], grid_of: impl Fn(P) -> Grid, size: (u32, u32)) -> Option<(P, Grid)> {
    let mut best: Option<(P, Grid, f64)> = None;
    for &place in places {
        let grid = grid_of(place);
        let share = |is_column| lines(picture, grid, is_column, false, size).unwrap_or(0.0);
        let (down, across) = (share(false), share(true));
        if down >= 0.5 && across >= 0.15 && best.is_none_or(|(.., most)| down + across > most) {
            best = Some((place, grid, down + across));
        }
    }
    best.map(|(place, grid, _)| (place, grid))
}

/// The layout of the tab in the picture. `None` without one, or when too much of it is covered.
pub fn find_layout(picture: &Picture, grid_of: impl Fn(Layout) -> Grid) -> Option<Layout> {
    let size = (2 * SIDE, 2 * SIDE);
    let ((controller, folder), grid) =
        best_place(picture, &PLACES, |(controller, folder)| grid_of(Layout { quad: true, folder, controller }), size)?;
    let between: Vec<f64> = [true, false].iter().filter_map(|c| lines(picture, grid, *c, true, size)).collect();
    if between.is_empty() {
        None
    } else if between.iter().all(|share| *share >= 0.5) {
        Some(Layout { quad: true, folder, controller })
    } else {
        between.iter().all(|share| *share <= 0.2).then_some(Layout { quad: false, folder, controller })
    }
}

/// How well the cells in a picture fit the items of a tab.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Match {
    /// The share of the cells with an item that look like one.
    pub items: f64,
    /// The share of all cells that look as they should.
    pub cells: f64,
    count: usize,
}

impl Match {
    pub fn is_this_tab(self) -> bool {
        // Other tabs can be nearly as empty as one with few items
        self.items >= 0.9 && self.cells >= if self.count < 3 { 0.99 } else { 0.9 }
    }
}

/// Compares the picture with the items of a tab.
pub fn compare(picture: &Picture, grid: Grid, side: u32, items: &[Cells]) -> Match {
    let has_item = |x: u32, y: u32| items.iter().any(|i| (i.x..i.x + i.w).contains(&x) && (i.y..i.y + i.h).contains(&y));
    let (mut count, mut seen, mut fitting) = (0, 0, 0);
    for y in 0..side {
        for x in 0..side {
            let corner = |dx: f64, dy: f64| {
                let place = (grid.left + (f64::from(x) + dx) * grid.cell, grid.top + (f64::from(y) + dy) * grid.cell);
                picture.pixel(place.0, place.1).map_or(Kind::Other, kind)
            };
            // The art of an item is in the middle of its cells
            let kinds = [corner(0.1, 0.1), corner(0.9, 0.1), corner(0.1, 0.9), corner(0.9, 0.9)];
            let of = |wanted: Kind| kinds.iter().filter(|k| **k == wanted).count();
            let (is_filled, is_empty) = (of(Kind::Item) >= 2, of(Kind::Item) == 0 && of(Kind::Empty) >= 3);
            let should = has_item(x, y);
            count += usize::from(should);
            seen += usize::from(should && is_filled);
            fitting += usize::from(if should { is_filled } else { is_empty });
        }
    }
    let items = if count == 0 { 0.0 } else { seen as f64 / count as f64 };
    Match { items, cells: fitting as f64 / f64::from(side * side), count }
}

/// Whether the items need a tab with four times the cells.
pub fn needs_quad(items: &[Cells]) -> bool {
    items.iter().any(|i| i.x + i.w > SIDE || i.y + i.h > SIDE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{self, Image};

    #[test]
    fn finds_the_cells_of_the_inventory() {
        // The lines of the grid in a game of 3840 x 2160: from 2544 and 1178 on, every 105.2 pixels
        let cell = |x: f64, y: f64| inventory_cell(x / 3840.0, y / 2160.0, 16.0 / 9.0).map(|a| ((a.x * 3840.0).round(), (a.y * 2160.0).round()));
        assert_eq!(cell(2560.0, 1200.0), Some((2544.0, 1178.0)));
        assert_eq!(cell(2660.0, 1300.0), Some((2649.0, 1283.0)));
        assert_eq!(cell(3800.0, 1690.0), Some((3701.0, 1599.0)));
        assert_eq!([cell(2500.0, 1200.0), cell(3000.0, 1100.0), cell(3000.0, 1720.0), cell(3820.0, 1200.0)], [None; 4]);
        // The same at the right edge of a wider game, and beside the black bars of the widest
        assert!((inventory_cell(0.99, 0.6, 21.0 / 9.0).unwrap().x - 0.963).abs() < 0.01);
        assert!(inventory_cell(0.99, 0.6, 32.0 / 9.0).is_none() && inventory_cell(0.8, 0.6, 32.0 / 9.0).is_some());
    }

    #[test]
    fn puts_an_outline_on_the_cells() {
        let aspect = 16.0 / 9.0;
        let of = |area: Area| {
            let on = area.on_cells(aspect, false, Correction::default());
            [on.x * 3840.0, on.y * 2160.0, on.w * 3840.0, on.h * 2160.0].map(|n| (n * 2.0).round() / 2.0)
        };
        // Outlines from the real game at 3840 x 2160
        let two_by_two = Area { x: 0.28369140625, y: 0.6050347222222222, w: 0.05240885416666668, h: 0.09317129629629631 };
        let two_by_four = Area { x: 0.14729817708333331, y: 0.3137152777777778, w: 0.05240885416666668, h: 0.19039351851851852 };
        assert_eq!(of(two_by_two), [1084.0, 1301.5, 210.0, 210.0]);
        assert_eq!(of(two_by_four), [559.0, 671.5, 210.0, 420.0]);
        // In a quad tab with folders, at an odd column
        let small = Area { x: (34.0 + 52.5 * 3.0 + 4.0) / 3840.0, y: (322.0 + 52.5 * 4.0 + 4.0) / 2160.0, w: 46.0 / 3840.0, h: 98.0 / 2160.0 };
        assert_eq!(of(small), [191.5, 532.0, 52.5, 105.0]);
        // Between the cells
        let free = Area { x: (34.0 + 40.0) / 3840.0, y: (322.0 + 18.0) / 2160.0, w: 88.0 / 3840.0, h: 88.0 / 2160.0 };
        assert_eq!(free.on_cells(aspect, false, Correction::default()), free);
    }

    fn layouts() -> impl Iterator<Item = Layout> {
        (0..8).map(|n| Layout { quad: n & 1 != 0, folder: n & 2 != 0, controller: n & 4 != 0 })
    }

    /// A part of a real screenshot of the layout, and where that part was.
    fn real(layout: Layout) -> (Image, f64, f64) {
        let name = format!(
            "{}{}-{}-1125",
            if layout.controller { "controller-" } else { "" },
            if layout.quad { "quad" } else { "normal" },
            if layout.folder { "folder" } else { "no-folder" }
        );
        let top = if layout.controller { 165.0 } else if layout.folder { 171.0 } else { 135.0 };
        (fixtures::color(&format!("grid/{name}")), if layout.controller { 230.0 } else { 20.0 }, top)
    }

    fn moved(grid: Grid, left: f64, top: f64, scale: f64) -> Grid {
        Grid { left: (grid.left - left) * scale, top: (grid.top - top) * scale, cell: grid.cell * scale }
    }

    #[test]
    fn tells_every_layout_in_real_screenshots() {
        for layout in layouts() {
            let (image, left, top) = real(layout);
            // Below that the lines of small cells are too faint in a part of the layouts
            for height in [900.0, 1080.0, 1125.0, 1200.0, 1440.0, 1600.0, 2160.0, 2880.0] {
                let scale = height / 1125.0;
                let image = image.smooth(scale);
                let grid_of = |other| moved(Grid::of(2000.0, 1125.0, other, Correction::default()), left, top, scale);
                assert_eq!(find_layout(&image.picture(), grid_of), Some(layout), "at {height}");
                assert_eq!(find_layout(&image.as_raw().picture(), grid_of), Some(layout), "raw at {height}");
            }
        }
    }

    #[test]
    fn is_not_fooled_by_a_grid_in_another_place() {
        for layout in layouts() {
            let (image, left, top) = real(layout);
            let off = |by: f64| move |other| moved(Grid::of(2000.0, 1125.0, other, Correction::default()), left - by, top - by, 1.0);
            assert_eq!(find_layout(&image.picture(), off(1.0)), Some(layout));
            assert_eq!(find_layout(&image.picture(), off(7.0)), None);
        }
    }

    #[test]
    fn reads_bright_lines_and_a_full_tab() {
        let hdr = fixtures::color("grid/controller-quad-no-folder-hdr-1440");
        let grid_of = |layout| moved(Grid::of(2560.0, 1440.0, layout, Correction::default()), 300.0, 214.0, 1.0);
        assert_eq!(find_layout(&hdr.picture(), grid_of), Some(Layout { quad: true, folder: false, controller: true }));

        let full = fixtures::color("grid/full-tab-2160");
        let grid_of = |layout: Layout| {
            let cell = 105.0 / 2.0;
            let rows = if layout.folder { 4.0 } else { 4.0 + 47.0 / 1440.0 * 1080.0 / 52.5 };
            let left = if layout.controller { 1000.0 } else { 0.0 };
            Grid { left, top: -rows * cell, cell: if layout.quad { cell / 2.0 } else { cell } }
        };
        assert_eq!(find_layout(&full.picture(), grid_of), Some(Layout { quad: false, folder: true, controller: false }));
    }

    #[test]
    fn finds_nothing_where_no_stash_is() {
        let mut seed = 1u32;
        let mut noise = |most: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) as u8 % most as u8
        };
        for most in [1, 40, 255] {
            let rgb: Vec<u8> = (0..900 * 830 * 3).map(|_| noise(most)).collect();
            let picture = Picture { width: 900, height: 830, rgb: &rgb };
            assert_eq!(find_layout(&picture, |l| Grid::of(1920.0, 1080.0, l, Correction::default())), None, "{most}");
        }
        assert_eq!(find_layout(&Picture { width: 0, height: 0, rgb: &[] }, |l| Grid::of(1.0, 1.0, l, Correction::default())), None);
    }

    #[test]
    fn recognises_a_tab_by_its_items() {
        let layout = Layout { quad: false, folder: true, controller: false };
        let grid = Grid::of(1920.0, 1080.0, layout, Correction::default());
        let (width, height) = (900, 830);
        let items = [Cells { x: 0, y: 0, w: 2, h: 3 }, Cells { x: 5, y: 2, w: 1, h: 1 }, Cells { x: 10, y: 8, w: 2, h: 4 }];
        let mut rgb = vec![8u8; width * height * 3];
        for (at, pixel) in rgb.chunks_exact_mut(3).enumerate() {
            let (x, y) = ((at % width) as f64, (at / width) as f64);
            let (x, y) = ((x - grid.left) / grid.cell, (y - grid.top) / grid.cell);
            let is_inside = |i: &Cells| x >= f64::from(i.x) && x < f64::from(i.x + i.w) && y >= f64::from(i.y) && y < f64::from(i.y + i.h);
            if items.iter().any(is_inside) {
                pixel.copy_from_slice(&[4, 4, 42]);
            }
        }
        let picture = Picture { width, height, rgb: &rgb };
        assert!(compare(&picture, grid, 12, &items).is_this_tab());
        let other = [Cells { x: 0, y: 0, w: 2, h: 2 }, Cells { x: 7, y: 7, w: 2, h: 4 }];
        assert!(!compare(&picture, grid, 12, &other).is_this_tab());
        // Two new items since the last look change little
        assert!(compare(&picture, grid, 12, &items[..2]).is_this_tab());
        assert!(!compare(&picture, grid, 12, &[]).is_this_tab());
        assert!(!needs_quad(&items) && needs_quad(&[Cells { x: 12, y: 0, w: 1, h: 1 }]));
    }

    #[test]
    fn tells_the_stash_from_the_character() {
        let is_in = |x, y, aspect, controller| is_in_stash(x, y, aspect, controller, Correction::default());
        // Places of real items at 16:9: three in the stash, four on the character
        for (x, y) in [(0.313, 0.293), (0.17, 0.428), (0.311, 0.556)] {
            assert!(is_in(x, y, 16.0 / 9.0, false), "{x} {y}");
        }
        for (x, y) in [(0.776, 0.4), (0.738, 0.275), (0.833, 0.32), (0.677, 0.191), (0.5, 0.5)] {
            assert!(!is_in(x, y, 16.0 / 9.0, false), "{x} {y}");
        }
        assert!(is_in(0.4, 0.5, 16.0 / 9.0, true) && !is_in(0.7, 0.5, 16.0 / 9.0, true));
        let on_cells = |x, y| is_on_cells(x, y, 16.0 / 9.0, Layout { folder: true, ..Layout::default() }, Correction::default());
        assert!(on_cells(0.17, 0.428) && on_cells(0.311, 0.556));
        assert!(!on_cells(0.17, 0.12) && !on_cells(0.31, 0.07) && !on_cells(0.5, 0.5), "a tab, the cross and the world");
        // On a wide monitor the stash keeps its size, and a still wider one gets black bars
        assert!(is_in(0.25, 0.5, 3.55, false) && !is_in(0.4, 0.5, 3.55, false) && !is_in(0.1, 0.5, 3.55, false));
    }

    #[test]
    fn leaves_room_for_black_bars() {
        let of = |width: f64| Grid::of(width, 1440.0, Layout::default(), Correction::default());
        assert_eq!(of(2560.0), of(3440.0));
        assert_eq!(of(5120.0).left - of(3440.0).left, (5120.0 - 3456.0) / 2.0);
        let wide = Grid::of(2560.0, 1440.0, Layout::default(), Correction { left: 1.0, top: f64::NAN, cell: -100.0 });
        assert_eq!((wide.left.round(), wide.cell), (37.0, 1.0));
    }
}
