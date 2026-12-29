//! Finds the Favours window of a Ritual in a picture of the game, and the items in it. The places, the ornaments and
//! the thresholds come from Kalandra (AGPL-3.0), which took them from screenshots.

use crate::grid::{best_place, kind, Cells, Grid, Kind, Picture};

/// Columns and rows of cells.
type Size = (u32, u32);
const SIZE: Size = (12, 10);
/// As shares of the height of the game.
const CELL: f64 = 54.84 / 1124.0;
const KEYBOARD: (f64, f64) = (319.6 / 1124.0, 278.0 / 1124.0);
const CONTROLLER: (f64, f64) = (233.0 / 1124.0, 321.6 / 1124.0);

/// The layout of the interface, and whether the window is placed from the middle of the screen or from its left.
/// On a 16:9 screen both are the same place.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    controller: bool,
    from_middle: bool,
}

const PLACES: [Place; 4] = [
    Place { controller: false, from_middle: true },
    Place { controller: true, from_middle: true },
    Place { controller: false, from_middle: false },
    Place { controller: true, from_middle: false },
];

fn grid_at((width, height): (f64, f64), place: Place) -> Grid {
    let (left, top) = if place.controller { CONTROLLER } else { KEYBOARD };
    let left = if place.from_middle { width / 2.0 - (8.0 / 9.0 - left) * height } else { left * height };
    Grid { left, top: top * height, cell: CELL * height }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Filled,
    Empty,
    Unknown,
}

fn light([r, g, b]: [i32; 3]) -> f64 {
    0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b)
}

fn color(picture: &Picture, x: f64, y: f64) -> [i32; 3] {
    picture.pixel(x, y).unwrap_or_default()
}

/// The grid moved onto the lines of the picture. One pixel beside them, the art of an item seems to touch the next.
fn on_the_lines(picture: &Picture, grid: Grid, (columns, rows): Size) -> Grid {
    let drift = |down: bool| {
        let reach = (0.08 * grid.cell * 2.0).ceil() as i32;
        let (lines, cells) = if down { (rows, columns) } else { (columns, rows) };
        let light_at = |offset: f64| -> f64 {
            let places = (1..lines).flat_map(|line| (0..cells).flat_map(move |cell| [0.1, 0.2, 0.8, 0.9].map(|along| (line, f64::from(cell) + along))));
            let one = |(line, along): (u32, f64)| {
                let (across, along) = (f64::from(line) * grid.cell + offset, along * grid.cell);
                let (x, y) = if down { (along, across) } else { (across, along) };
                // Bright art must not outweigh the lines
                light(color(picture, grid.left + x, grid.top + y)).min(60.0)
            };
            places.map(one).sum()
        };
        let mut steps: Vec<i32> = (-reach..=reach).collect();
        steps.sort_by_key(|step| step.abs());
        let mut best = (-1.0, 0.0);
        for offset in steps.into_iter().map(|step| f64::from(step) / 2.0) {
            let light = light_at(offset);
            if light > best.0 {
                best = (light, offset);
            }
        }
        best.1
    };
    Grid { left: grid.left + drift(false), top: grid.top + drift(true), cell: grid.cell }
}

/// The state of each cell by its four corners, row by row.
fn states(picture: &Picture, grid: Grid, near: f64, (columns, rows): Size) -> Vec<State> {
    let cell = |at: u32| {
        let (x, y) = (f64::from(at % columns), f64::from(at / columns));
        let corner = |dx: f64, dy: f64| {
            picture.pixel(grid.left + (x + dx) * grid.cell, grid.top + (y + dy) * grid.cell).map_or(Kind::Other, kind)
        };
        let far = 1.0 - near;
        let kinds = [corner(near, near), corner(far, near), corner(near, far), corner(far, far)];
        let count = |wanted: Kind| kinds.iter().filter(|k| **k == wanted).count();
        match (count(Kind::Item), count(Kind::Empty)) {
            (2.., _) => State::Filled,
            (0, 3..) => State::Empty,
            _ => State::Unknown,
        }
    };
    (0..columns * rows).map(cell).collect()
}

/// At how many places art crosses the line between a cell and the next one, to its right or under it.
fn crossings(picture: &Picture, grid: Grid, (x, y): (u32, u32), down: bool) -> usize {
    let (x, y) = (f64::from(x), f64::from(y));
    let is_art = |across: f64, along: f64| {
        let (column, row) = if down { (x + along, y + 1.0 + across) } else { (x + 1.0 + across, y + along) };
        let (column, row) = (grid.left + column * grid.cell, grid.top + row * grid.cell);
        light(color(picture, column, row)) >= 22.0 && picture.pixel(column, row).map_or(Kind::Other, kind) != Kind::Item
    };
    let along = (0..).map(|step| 0.06 + f64::from(step) / 32.0).take_while(|along| *along <= 0.94);
    along.filter(|along| [0.03, 0.06, 0.09].iter().all(|far| is_art(-far, *along) && is_art(*far, *along))).count()
}

fn covers(big: &Cells, small: &Cells) -> bool {
    let holds = big.x <= small.x && big.y <= small.y && big.x + big.w >= small.x + small.w && big.y + big.h >= small.y + small.h;
    big != small && holds
}

fn around(cells: &[usize], columns: u32) -> Cells {
    let (across, down) = (cells.iter().map(|c| *c as u32 % columns), cells.iter().map(|c| *c as u32 / columns));
    let (x, y) = (across.clone().min().unwrap_or(0), down.clone().min().unwrap_or(0));
    Cells { x, y, w: across.max().unwrap_or(0) - x + 1, h: down.max().unwrap_or(0) - y + 1 }
}

/// No item is wider than two or higher than four cells.
fn can_be_item(place: &Cells) -> bool {
    place.w <= 2 && place.h <= 4
}

/// The items whose art crosses the lines between their cells.
fn items_by_art(picture: &Picture, grid: Grid, states: &[State], (columns, rows): Size) -> Vec<Cells> {
    // The first cell of the group that each cell is in
    let mut groups: Vec<Vec<usize>> = (0..states.len()).map(|at| vec![at]).collect();
    let mut group_of: Vec<Option<usize>> = states.iter().enumerate().map(|(at, s)| (*s != State::Empty).then_some(at)).collect();
    let mut links = Vec::new();
    for from in 0..states.len() {
        let (x, y) = (from as u32 % columns, from as u32 / columns);
        for (to, down, is_in) in [(from + 1, false, x + 1 < columns), (from + columns as usize, true, y + 1 < rows)] {
            if is_in && group_of[from].is_some() && group_of[to].is_some() {
                links.push((crossings(picture, grid, (x, y), down), from, to));
            }
        }
    }
    links.retain(|link| link.0 > 0);
    // The strongest first: where the art of two items meets, it does so at fewer places than inside an item
    links.sort_by_key(|link| std::cmp::Reverse(link.0));
    for (_, from, to) in links {
        let (Some(a), Some(b)) = (group_of[from], group_of[to]) else { continue };
        if a == b {
            continue;
        }
        let place = around(&[&groups[a][..], &groups[b][..]].concat(), columns);
        // A cell of another item inside the place would be cut off from it
        let is_cut = (0..states.len()).any(|at| {
            let is_other = group_of[at].is_some_and(|g| g != a && g != b && groups[g].len() > 1);
            is_other && covers(&place, &around(&[at], columns))
        });
        if !can_be_item(&place) || is_cut {
            continue;
        }
        let moved = std::mem::take(&mut groups[b]);
        moved.iter().for_each(|at| group_of[*at] = Some(a));
        groups[a].extend(moved);
    }
    // Something over the window, such as the description of an item, has no background of an item
    let is_item = |(at, group): &(usize, &Vec<usize>)| group_of[*at].is_some() && group.iter().any(|cell| states[*cell] == State::Filled);
    let places: Vec<Cells> = groups.iter().enumerate().filter(is_item).map(|(_, group)| around(group, columns)).collect();
    places.iter().filter(|place| !places.iter().any(|other| covers(other, place))).copied().collect()
}

/// The part of a cell with an ornament, from its corner, and the samples on each side of that part.
const NEAREST: f64 = 0.03;
const FARTHEST: f64 = 0.33;
const SAMPLES: usize = 8;
type Ornament = [i32; SAMPLES * SAMPLES];

/// What the game draws in the corners of an item larger than one cell, read from the corner inwards.
#[rustfmt::skip]
const TOP_LEFT: Ornament = [
    43, 35, 27, 26, 14, 3, -2, 0,
    24, 18, 19, 17, 14, -9, -10, -9,
    13, 9, 1, 17, 6, -9, -10, -10,
    2, 9, 8, 7, 5, -10, -11, -10,
    -1, -6, -4, -1, -2, -9, -10, -10,
    -1, -9, -9, -8, -7, -10, -9, -9,
    -4, -9, -10, -9, -9, -8, -8, -8,
    -5, -10, -9, -9, -8, -6, -4, -5,
];
#[rustfmt::skip]
const BOTTOM_RIGHT: Ornament = [
    2, 3, 14, 0, 1, 0, -3, -5,
    5, -5, 16, 5, -7, -11, -11, -11,
    19, 12, 19, 17, -3, -12, -12, -12,
    21, 31, 28, 28, 2, -11, -13, -12,
    23, 3, 13, 13, -2, -10, -10, -9,
    13, -11, -14, -10, -9, -9, -10, -4,
    16, -12, -14, -11, -9, -7, -3, -4,
    26, -8, -14, -9, -8, -5, 0, -3,
];

/// How alike a corner of a cell and an ornament are, from -1 to 1, whatever their brightness and contrast.
fn likeness(picture: &Picture, grid: Grid, (x, y): (u32, u32), ornament: &Ornament, is_end: bool) -> f64 {
    let (x, y) = (f64::from(x), f64::from(y));
    let place = |sample: usize, offset: f64| {
        let from = NEAREST + (sample as f64 + 0.5) * (FARTHEST - NEAREST) / SAMPLES as f64;
        (if is_end { 1.0 - from } else { from }) + offset
    };
    let mut seen = [0.0; SAMPLES * SAMPLES];
    for (at, sum) in seen.iter_mut().enumerate() {
        for (right, down) in [(-0.008, -0.008), (-0.008, 0.008), (0.008, -0.008), (0.008, 0.008)] {
            let (dx, dy) = (place(at % SAMPLES, right), place(at / SAMPLES, down));
            let [r, g, _] = color(picture, grid.left + (x + dx) * grid.cell, grid.top + (y + dy) * grid.cell);
            *sum += f64::from(r.max(g));
        }
    }
    let ornament = ornament.map(f64::from);
    let centered = |values: [f64; SAMPLES * SAMPLES]| {
        let mean = values.iter().sum::<f64>() / values.len() as f64;
        values.map(|v| v - mean)
    };
    let (a, b) = (centered(seen), centered(ornament));
    let product = |x: &[f64], y: &[f64]| x.iter().zip(y).map(|(x, y)| x * y).sum::<f64>();
    let size = (product(&a, &a) * product(&b, &b)).sqrt();
    if size == 0.0 { 0.0 } else { product(&a, &b) / size }
}

/// The items in a window with cells, row by row: those with ornaments by their corners, and the others by their art.
pub fn items(picture: &Picture, placed: Grid, size: (u32, u32)) -> Vec<Cells> {
    let (columns, rows) = size;
    let grid = on_the_lines(picture, placed, size);
    // The frame of the selected item covers its corners, so those are also read farther inside
    let inside = states(picture, grid, 0.14, size);
    let mut states = states(picture, grid, 0.1, size);
    states.iter_mut().zip(inside).filter(|(state, _)| **state == State::Unknown).for_each(|(state, inside)| *state = inside);
    let like = |ornament: &Ornament, is_end: bool| -> Vec<f64> {
        let one = |(at, state): (usize, &State)| if *state == State::Empty { 0.0 } else { likeness(picture, grid, (at as u32 % columns, at as u32 / columns), ornament, is_end) };
        states.iter().enumerate().map(one).collect()
    };
    let (starts, ends) = (like(&TOP_LEFT, false), like(&BOTTOM_RIGHT, true));
    // Real corners had 0.95 or more there, and other cells 0.45 or less
    let is_start = |at: usize| starts[at] >= 0.7;
    let mut found = Vec::new();
    for start in (0..states.len()).filter(|at| is_start(*at)) {
        let (x, y) = (start as u32 % columns, start as u32 / columns);
        let mut best = (Cells { x, y, w: 1, h: 1 }, 0.0);
        for (w, h) in (1..=2).flat_map(|w| (1..=4).map(move |h| (w, h))).filter(|(w, h)| x + w <= columns && y + h <= rows) {
            let mut cells = (0..w * h).map(|n| ((y + n / w) * columns + x + n % w) as usize);
            let is_whole = cells.clone().all(|at| states[at] != State::Empty && (at == start || !is_start(at)));
            let end = cells.next_back().map_or(0.0, |at| ends[at]);
            if is_whole && end > best.1 {
                best = (Cells { x, y, w, h }, end);
            }
        }
        found.push(best.0);
    }
    for place in &found {
        for n in 0..place.w * place.h {
            states[((place.y + n / place.w) * columns + place.x + n % place.w) as usize] = State::Empty;
        }
    }
    found.extend(items_by_art(picture, grid, &states, size));
    found.sort_by_key(|place| (place.y, place.x));
    found
}

/// The open window with its items. `None` without one, or when too much of it is covered.
pub fn find(picture: &Picture) -> Option<(Grid, Vec<Cells>)> {
    find_with(picture, |place| grid_at((picture.width as f64, picture.height as f64), place))
}

fn find_with(picture: &Picture, grid_of: impl Fn(Place) -> Grid) -> Option<(Grid, Vec<Cells>)> {
    let half = |place| {
        let grid = grid_of(place);
        Grid { cell: grid.cell / 2.0, ..grid }
    };
    let (place, _) = best_place(picture, &PLACES, half, (2 * SIZE.0, 2 * SIZE.1))?;
    let grid = grid_of(place);
    Some((grid, items(picture, grid, SIZE)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{self, Image};
    use crate::grid::{find_layout, Correction};

    const VIEW: (f64, f64) = (2000.0, 1124.0);
    const WITH_TRIBUTE: &[&str] = &["0,0 1x1", "1,0 1x1", "2,0 1x4", "0,1 2x3", "0,4 1x1", "0,5 2x3", "0,8 1x1", "0,9 1x1"];
    const WITHOUT_TRIBUTE: &[&str] = &["0,0 1x1", "1,0 1x1", "0,1 1x1", "0,2 2x2", "0,4 1x4", "1,4 2x3", "0,8 2x2"];

    /// The left part of the window in a real screenshot, and where that part was.
    fn real(name: &str) -> (Image, f64, f64) {
        let (left, top) = if name.starts_with("controller") { (225.0, 314.0) } else { (312.0, 270.0) };
        (fixtures::color(&format!("grid/{name}-1124")), left, top)
    }

    fn moved(grid: Grid, left: f64, top: f64, scale: f64) -> Grid {
        Grid { left: (grid.left - left) * scale, top: (grid.top - top) * scale, cell: grid.cell * scale }
    }

    /// The items of a full stash tab that are whole in the picture, without a thin wand, which counts as single cells.
    #[test]
    fn finds_the_items_of_a_stash_tab() {
        let real = ["1,0 1x1", "2,0 1x1", "1,1 1x1", "3,0 2x4", "5,2 1x1", "6,2 1x2", "3,4 2x2", "6,4 1x2", "2,7 2x1", "4,6 2x2", "0,7 1x1"];
        let tab = fixtures::color("grid/full-tab-2160");
        for height in [720.0, 800.0, 900.0, 1080.0, 1200.0, 1440.0, 1600.0, 2160.0, 2880.0] {
            let scale = height / 1080.0;
            let image = tab.smooth(scale);
            let grid = Grid { left: 0.0, top: 0.0, cell: image.width as f64 / 7.0 };
            let found: Vec<String> = items(&image.picture(), grid, (7, 8)).iter().map(|c| format!("{},{} {}x{}", c.x, c.y, c.w, c.h)).collect();
            for item in real {
                assert!(found.iter().any(|f| f == item), "{item} at {height}: {found:?}");
            }
        }
    }

    #[test]
    fn finds_the_items_in_real_screenshots() {
        for (name, items) in [("ritual", WITH_TRIBUTE), ("controller-ritual", WITH_TRIBUTE), ("ritual-no-tribute", WITHOUT_TRIBUTE)] {
            let (image, left, top) = real(name);
            for height in [720.0, 800.0, 900.0, 1080.0, 1124.0, 1200.0, 1440.0, 1600.0, 2160.0, 2880.0] {
                let scale = height / 1124.0;
                let image = image.smooth(scale);
                let (grid, found) = find_with(&image.picture(), |place| moved(grid_at(VIEW, place), left, top, scale)).unwrap();
                let found: Vec<String> = found.iter().map(|c| format!("{},{} {}x{}", c.x, c.y, c.w, c.h)).collect();
                assert_eq!(found, items, "{name} at {height}");
                let place = Place { controller: name.starts_with("controller"), from_middle: true };
                // The places with a mouse and with a controller are less than a pixel apart
                let wanted = moved(grid_at(VIEW, place), left, top, scale);
                assert!((grid.left - wanted.left).abs() < scale && (grid.top - wanted.top).abs() < scale, "{name} at {height}: {grid:?}");
                let (_, raw) = find_with(&image.as_raw().picture(), |place| moved(grid_at(VIEW, place), left, top, scale)).unwrap();
                let raw: Vec<String> = raw.iter().map(|c| format!("{},{} {}x{}", c.x, c.y, c.w, c.h)).collect();
                assert_eq!(raw, items, "{name} raw at {height}");
            }
        }
    }

    #[test]
    fn tells_the_window_from_a_stash_tab() {
        for name in ["ritual", "controller-ritual"] {
            let (image, left, top) = real(name);
            let grid_of = |layout| moved(Grid::of(VIEW.0, VIEW.1, layout, Correction::default()), left, top, 1.0);
            assert_eq!(find_layout(&image.picture(), grid_of), None);
        }
        for (name, left, top) in [("normal-folder", 20.0, 171.0), ("controller-normal-folder", 230.0, 165.0)] {
            let image = fixtures::color(&format!("grid/{name}-1125"));
            assert!(find_with(&image.picture(), |place| moved(grid_at((2000.0, 1125.0), place), left, top, 1.0)).is_none());
        }
        assert!(find(&Picture { width: 0, height: 0, rgb: &[] }).is_none());
    }

    #[test]
    fn follows_the_middle_of_a_wide_screen() {
        let left = |width: f64, from_middle| grid_at((width, 1080.0), Place { controller: false, from_middle }).left;
        assert!((left(1920.0, true) - left(1920.0, false)).abs() < 1e-9);
        assert!((left(2560.0, true) - left(2560.0, false) - 320.0).abs() < 1e-9);
    }
}
