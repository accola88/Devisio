//! Remembers which tabs of the stash the user looked at, and where they clicked to open each one. So the prices of a tab
//! come back with the click that opens it again, without another picture of the game.
//!
//! What a tab holds comes from the picture of the hotkey for the prices. After that only clicks count. As soon as it is
//! not sure any more which tab is open, none is, because a price on the wrong item is worse than none.

use crate::journal::now;
use devisio_core::grid::{self, Area, Correction, Grid, Layout, SIDE};
use devisio_core::looks::Look;
use devisio_core::stash::Shown;
use std::time::{Duration, Instant};

/// How near two clicks on the same tab are, in parts of the height of the game.
const SAME_TAB: f64 = 0.02;
/// A click so near to the end of a row can be on the arrow that moves the tabs.
const ARROW: f64 = 0.02;
/// The upper edge of the row with the tabs.
const TABS_TOP: f64 = 0.078;
/// The lower edge of the stash and the inventory.
const PANEL_BOTTOM: f64 = 0.9;
/// How wide the list with all tabs beside the stash can be.
const LIST: f64 = 0.35;
/// Items are sold or moved in the meantime, so after this time only a new picture tells what a tab holds.
const KEEP: Duration = Duration::from_secs(3600);
/// A click on a tab counts for the next picture so long, when it was not sure that the stash was open.
const PENDING: Duration = Duration::from_secs(20);
const MOST: usize = 60;
/// The user can have moved some items since the last picture of a tab, but hardly half of them.
const ALIKE: f64 = 0.5;

/// What the user clicked on. The places are from the left edge of the stash, in parts of the height of the game.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    /// The items of the open tab.
    Cells,
    /// The row with the tabs and folders.
    Upper(f64),
    /// The row with the tabs of a folder.
    Lower(f64),
    /// The arrows at the ends of these rows, or the list with all tabs. Either can move the tabs.
    Moving,
    /// The inventory and the search field. The open tab stays.
    Beside,
    /// The world, which closes the stash, or the button for that.
    Away,
}

/// What lies at a place in the game. `folder` tells whether the open tab is in a folder, if that is known.
pub fn spot((x, y): (f64, f64), aspect: f64, folder: Option<bool>, correction: Correction) -> Spot {
    // A grid is at least a pixel wide, so it is measured in a game of this height
    let height = 1000.0;
    let measure = |folder| Grid::of(aspect * height, height, Layout { folder, ..Layout::default() }, correction);
    let (flat, low) = (measure(false), measure(true));
    let (left, side) = (flat.left / height, f64::from(SIDE) * flat.cell / height);
    let margin = 0.4 * flat.cell / height;
    let (upper_end, lower_end) = (flat.top / height, low.top / height);
    let across = x * aspect - left;
    if !(TABS_TOP..PANEL_BOTTOM).contains(&y) {
        return Spot::Away;
    }
    // The inventory is as wide as the stash, at the other side
    if x * aspect > aspect - left - side - margin {
        return Spot::Beside;
    }
    if !(-margin..side + margin).contains(&across) {
        return if (0.0..side + margin + LIST).contains(&across) { Spot::Moving } else { Spot::Away };
    }
    let is_arrow = !(ARROW..side - ARROW).contains(&across);
    if y < upper_end {
        return if is_arrow { Spot::Moving } else { Spot::Upper(across) };
    }
    if y < lower_end && folder != Some(false) {
        return if is_arrow { Spot::Moving } else { Spot::Lower(across) };
    }
    let layout = Layout { folder: folder == Some(true), ..Layout::default() };
    if grid::is_on_cells(x, y, aspect, layout, correction) { Spot::Cells } else { Spot::Beside }
}

/// Where the user clicked to open a tab: in the upper row, and for the tab of a folder in the lower one too.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Door {
    upper: Option<f64>,
    lower: Option<f64>,
}

/// An item of a tab as the picture showed it.
#[derive(Debug, Clone)]
pub struct Seen {
    /// The place whose look this is, in parts of the width and height of the game.
    pub x: f64,
    pub y: f64,
    pub look: Look,
    pub area: Area,
}

/// What a picture showed.
#[derive(Debug, Default)]
pub struct Sheet {
    pub layout: Option<Layout>,
    pub items: Vec<Seen>,
    /// The prices on items, by their numbers.
    pub tags: Vec<u64>,
    /// The tab from the trade site.
    pub shown: Option<Shown>,
}

#[derive(Debug)]
pub struct Page {
    id: u64,
    doors: Vec<Door>,
    pub sheet: Sheet,
    at: Instant,
}

#[derive(Debug, Default)]
pub struct Pages {
    pages: Vec<Page>,
    open: Option<u64>,
    /// Surely the stash is open. Otherwise a click where its tabs were can be one in the world.
    is_open: bool,
    /// Where the open tab was clicked, as far as that is known.
    door: Door,
    /// A click on a tab while it was not sure that the stash was open.
    pending: Option<(Door, Instant)>,
    /// Which tab was the last open one in each folder, by the place of the folder.
    last_in: Vec<(f64, Option<u64>)>,
    last_id: u64,
}

fn is_near(a: f64, b: f64) -> bool {
    (a - b).abs() < SAME_TAB
}

fn is_same_door(a: Door, b: Door) -> bool {
    let is_same = |a: Option<f64>, b: Option<f64>| match (a, b) {
        (Some(a), Some(b)) => is_near(a, b),
        (None, None) => true,
        _ => false,
    };
    a.upper.is_some() && is_same(a.upper, b.upper) && is_same(a.lower, b.lower)
}

fn is_same_place(a: &Area, b: &Area) -> bool {
    const NEAR: f64 = 0.004;
    [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)].iter().all(|(a, b)| (a - b).abs() < NEAR)
}

/// How much of two pictures is equal, from 0 to 1. One equal item proves nothing, since the same waystone or currency can
/// lie at the same place of two tabs.
fn likeness(a: &Sheet, b: &Sheet) -> f64 {
    if a.layout != b.layout {
        return 0.0;
    }
    let telling = |sheet: &Sheet| sheet.items.iter().filter(|i| i.look.is_telling()).cloned().collect::<Vec<_>>();
    let (a_items, b_items) = (telling(a), telling(b));
    let most = a_items.len().max(b_items.len());
    if most == 0 {
        // A tab without cells is known by its prices alone
        return f64::from(a.tags.iter().any(|t| b.tags.contains(t)));
    }
    let is_there = |item: &&Seen| b_items.iter().any(|b| is_same_place(&item.area, &b.area) && item.look.is_same(&b.look));
    a_items.iter().filter(is_there).count() as f64 / most as f64
}

impl Pages {
    pub fn open(&self) -> Option<&Page> {
        self.pages.iter().find(|p| self.is_open && Some(p.id) == self.open)
    }

    /// The number of the open tab, for `add_tag`.
    pub fn open_id(&self) -> Option<u64> {
        self.open().map(|p| p.id)
    }

    /// Notes which tab is open in the folder that was clicked last.
    fn note(&mut self) {
        if let Some(upper) = self.door.upper {
            self.last_in.retain(|(at, _)| !is_near(*at, upper));
            self.last_in.push((upper, self.open));
        }
    }

    /// The user clicked on a tab or a folder. The tab that opens may be unknown.
    pub fn click(&mut self, spot: Spot, at: Instant) {
        let door = match spot {
            Spot::Upper(upper) => Door { upper: Some(upper), lower: None },
            Spot::Lower(lower) => Door { lower: Some(lower), ..self.pending.map_or(self.door, |(door, _)| door) },
            _ => return,
        };
        if !self.is_open {
            // Nobody knows whether the tab that was open before still is
            self.door = Door::default();
            self.pending = Some((door, at));
            return;
        }
        self.pages.retain(|p| at.saturating_duration_since(p.at) < KEEP);
        self.door = door;
        self.open = match spot {
            // A folder shows the tab that was open in it before
            Spot::Upper(upper) => self.last_in.iter().find(|(at, _)| is_near(*at, upper)).and_then(|(_, page)| *page),
            _ => self.pages.iter().find(|p| p.doors.iter().any(|d| is_same_door(*d, door))).map(|p| p.id),
        };
        self.note();
    }

    /// The tabs moved, or the user changed the tab without a click on it.
    pub fn lose_doors(&mut self) {
        self.pages.iter_mut().for_each(|p| p.doors.clear());
        self.last_in.clear();
        (self.door, self.pending) = (Door::default(), None);
    }

    /// The stash may be closed. Until something proves which tab is open, nobody knows that either.
    pub fn leave(&mut self) {
        (self.is_open, self.open, self.pending, self.door) = (false, None, None, Door::default());
        // Until the stash is seen again, the user can open another tab in each folder
        let pages = &self.pages;
        let is_flat = |id: u64| pages.iter().any(|p| p.id == id && p.sheet.layout.is_some_and(|l| !l.folder));
        self.last_in.retain(|(_, page)| page.is_some_and(is_flat));
    }

    /// The tab from the trade site that the picture showed.
    pub fn set_shown(&mut self, shown: Option<Shown>) {
        if let Some(page) = self.pages.iter_mut().find(|p| self.is_open && Some(p.id) == self.open) {
            page.sheet.shown = shown;
        }
    }

    /// An item of the open tab may lie somewhere else after a click.
    pub fn touch(&mut self, holds: impl Fn(&Area) -> bool, tags: impl Fn(u64) -> bool) {
        if let Some(page) = self.pages.iter_mut().find(|p| self.is_open && Some(p.id) == self.open) {
            page.sheet.items.retain(|i| !holds(&i.area));
            page.sheet.tags.retain(|id| !tags(*id));
        }
    }

    /// A picture shows a tab.
    pub fn see(&mut self, sheet: Sheet, at: Instant) {
        self.pages.retain(|p| at.saturating_duration_since(p.at) < KEEP);
        let expected = self.open().map(|p| (p.id, p.sheet.tags.is_empty()));
        if let Some((door, _)) = self.pending.take().filter(|(_, since)| at.saturating_duration_since(*since) < PENDING) {
            self.door = door;
        }
        // The items tell best which tab it is
        let alike = self.pages.iter().map(|p| (likeness(&p.sheet, &sheet), p.id)).filter(|(share, _)| *share >= ALIKE);
        let proven = alike.max_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, id)| id);
        if let (Some(proven), Some((expected, _))) = (proven, expected) {
            if proven != expected {
                // The clicks led to another tab, so the tabs moved
                let door = self.door;
                self.lose_doors();
                self.door = door;
            }
        }
        // A tab whose items are all gone looks like any other
        let id = proven.or(expected.filter(|(_, is_empty)| *is_empty).map(|(id, _)| id)).unwrap_or_else(|| {
            // The wealth keeps these numbers, so the next start needs others
            self.last_id = (self.last_id + 1).max(now() * 1000);
            self.last_id
        });
        if sheet.layout.is_some_and(|l| !l.folder) {
            self.door.lower = None;
        }
        // A folder without a click on one of its tabs opens another one the next time
        let door = Some(self.door).filter(|d| d.upper.is_some());
        let old = self.pages.iter().position(|p| p.id == id).map(|at| self.pages.remove(at));
        let mut doors = old.map_or(Vec::new(), |p| p.doors);
        if door.is_none() {
            // The next click can be on another tab of the same folder
            self.door = doors.last().copied().unwrap_or_default();
        }
        if let Some(door) = door {
            self.pages.iter_mut().for_each(|p| p.doors.retain(|d| !is_same_door(*d, door)));
            doors.retain(|d| !is_same_door(*d, door));
            doors.push(door);
        }
        self.pages.push(Page { id, doors, sheet, at });
        let extra = self.pages.len().saturating_sub(MOST);
        self.pages.drain(..extra);
        (self.is_open, self.open) = (true, Some(id));
        self.note();
    }

    /// The user copied an item whose price is known, so the tab with it is open again. Returns whether there is one.
    pub fn open_with(&mut self, tag: u64) -> bool {
        let mut with_it = self.pages.iter().filter(|p| p.sheet.tags.contains(&tag));
        // Equal items can lie at the same place of two tabs
        let (Some(page), None) = (with_it.next(), with_it.next()) else { return false };
        self.door = page.doors.last().copied().unwrap_or_default();
        (self.is_open, self.open) = (true, Some(page.id));
        self.note();
        true
    }

    /// Adds a price to a tab, and takes away the ones it replaces.
    pub fn add_tag(&mut self, page: u64, tag: u64, is_kept: impl Fn(u64) -> bool) {
        if let Some(page) = self.pages.iter_mut().find(|p| p.id == page) {
            page.sheet.tags.retain(|t| is_kept(*t));
            page.sheet.tags.push(tag);
        }
    }

    /// The numbers of all tabs that are still known.
    pub fn ids(&self) -> Vec<u64> {
        self.pages.iter().map(|p| p.id).collect()
    }

    pub fn tags_of(&self, page: u64) -> &[u64] {
        self.pages.iter().find(|p| p.id == page).map_or(&[], |p| &p.sheet.tags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: f64 = 16.0 / 9.0;

    fn at(x: f64, y: f64, folder: Option<bool>) -> Spot {
        spot((x / 1920.0, y / 1080.0), WIDE, folder, Correction::default())
    }

    fn sheet(tags: &[u64], folder: bool) -> Sheet {
        Sheet { layout: Some(Layout { folder, ..Layout::default() }), tags: tags.to_vec(), ..Sheet::default() }
    }

    fn tags(pages: &Pages) -> Option<Vec<u64>> {
        pages.open().map(|p| p.sheet.tags.clone())
    }

    #[test]
    fn knows_what_a_click_hits() {
        assert!(matches!(at(200.0, 105.0, Some(true)), Spot::Upper(x) if (x - 183.0 / 1080.0).abs() < 1e-6));
        assert!(matches!(at(200.0, 140.0, Some(true)), Spot::Lower(_)));
        assert!(matches!(at(200.0, 140.0, None), Spot::Lower(_)));
        assert_eq!(at(200.0, 140.0, Some(false)), Spot::Cells);
        assert_eq!(at(200.0, 400.0, Some(true)), Spot::Cells);
        assert_eq!(at(20.0, 105.0, Some(true)), Spot::Moving);
        assert_eq!(at(640.0, 105.0, Some(true)), Spot::Moving);
        assert_eq!(at(800.0, 300.0, Some(true)), Spot::Moving);
        assert_eq!(at(1100.0, 500.0, Some(true)), Spot::Away);
        assert_eq!(at(1500.0, 700.0, Some(true)), Spot::Beside);
        assert_eq!(at(300.0, 850.0, Some(true)), Spot::Beside);
        assert_eq!(at(640.0, 30.0, Some(true)), Spot::Away);
        // The same places in a wide window
        assert_eq!(spot((200.0 / 2560.0, 400.0 / 1080.0), 64.0 / 27.0, Some(true), Correction::default()), Spot::Cells);
        assert_eq!(spot((2200.0 / 2560.0, 700.0 / 1080.0), 64.0 / 27.0, Some(true), Correction::default()), Spot::Beside);
    }

    #[test]
    fn opens_a_tab_again_with_a_click() {
        let now = Instant::now();
        let mut pages = Pages::default();
        pages.see(sheet(&[1, 2], false), now);
        pages.click(Spot::Upper(0.3), now);
        assert_eq!(tags(&pages), None, "a tab without a picture");
        pages.see(sheet(&[3], false), now);
        pages.click(Spot::Upper(0.1), now);
        assert_eq!(tags(&pages), None, "the first tab was open without a click");
        pages.see(sheet(&[1, 2], false), now);
        pages.click(Spot::Upper(0.31), now);
        assert_eq!(tags(&pages), Some(vec![3]));
        pages.click(Spot::Upper(0.095), now);
        assert_eq!(tags(&pages), Some(vec![1, 2]));
        pages.click(Spot::Upper(0.2), now);
        assert_eq!(tags(&pages), None);
        pages.click(Spot::Upper(0.3), now + KEEP);
        assert_eq!(tags(&pages), None, "too long ago");
    }

    #[test]
    fn a_folder_opens_its_last_tab() {
        let now = Instant::now();
        let mut pages = Pages::default();
        pages.see(sheet(&[9], false), now);
        let mut visit = |upper: Option<f64>, lower: Option<f64>, see: Option<u64>| {
            upper.into_iter().for_each(|x| pages.click(Spot::Upper(x), now));
            lower.into_iter().for_each(|x| pages.click(Spot::Lower(x), now));
            see.into_iter().for_each(|tag| pages.see(sheet(&[tag], true), now));
            tags(&pages)
        };
        visit(Some(0.1), Some(0.2), Some(1));
        visit(None, Some(0.3), Some(2));
        visit(Some(0.4), Some(0.2), Some(3));
        assert_eq!(visit(Some(0.1), None, None), Some(vec![2]), "the last one of the first folder");
        assert_eq!(visit(None, Some(0.2), None), Some(vec![1]), "and not the one at the same place in the other folder");
        assert_eq!(visit(Some(0.4), None, None), Some(vec![3]));
        assert_eq!(visit(Some(0.1), None, None), Some(vec![1]));
        assert_eq!(visit(None, Some(0.5), None), None);
        visit(Some(0.4), None, None);
        assert_eq!(visit(Some(0.1), None, None), None, "an unknown tab was the last one there");
        // An item proves which tab is open. In the other folder there can be another one by now
        assert_eq!(visit(Some(0.4), None, None), Some(vec![3]));
        pages.leave();
        assert!(pages.open_with(2));
        pages.click(Spot::Upper(0.4), now);
        assert_eq!(tags(&pages), None);
        pages.click(Spot::Upper(0.1), now);
        assert_eq!(tags(&pages), Some(vec![2]));
    }

    #[test]
    fn shows_nothing_when_the_stash_can_be_closed() {
        let now = Instant::now();
        let mut pages = Pages::default();
        pages.see(sheet(&[5], false), now);
        pages.click(Spot::Upper(0.1), now);
        pages.see(sheet(&[1], false), now);
        pages.leave();
        assert_eq!(tags(&pages), None);
        // This can be a click in the world
        pages.click(Spot::Upper(0.1), now);
        assert_eq!(tags(&pages), None);
        // An item of the tab proves that it is open
        assert!(pages.open_with(1) && !pages.open_with(77));
        assert_eq!(tags(&pages), Some(vec![1]));
        // The user opens another tab with the keyboard, which nobody saw. That tab has not the place of the first one
        pages.leave();
        pages.see(sheet(&[6], false), now);
        pages.click(Spot::Upper(0.1), now);
        assert_eq!(tags(&pages), Some(vec![1]));
        // After the picture the click counts
        pages.leave();
        pages.click(Spot::Upper(0.4), now);
        pages.see(sheet(&[5], false), now);
        pages.click(Spot::Upper(0.1), now);
        assert_eq!(tags(&pages), Some(vec![1]));
        pages.click(Spot::Upper(0.4), now);
        assert_eq!(tags(&pages), Some(vec![5]));
        // The arrow keys can move the tabs
        pages.lose_doors();
        pages.click(Spot::Upper(0.1), now);
        assert_eq!(tags(&pages), None);
    }

    /// A picture with items that look like these numbers, at cells in a row.
    fn with_items(looks: &[usize], tags: &[u64]) -> Sheet {
        let (width, height) = (looks.len() * 40, 40);
        let rgb: Vec<u8> = (0..width * height)
            .flat_map(|i| {
                let (x, y) = (i % width, i / width);
                let light = (x % 40 / 5 * (looks[x / 40] + 3) + y / 5 * (looks[x / 40] * 7 + 1)) * 37 % 256;
                [light as u8; 3]
            })
            .collect();
        let view = devisio_core::grid::Picture { width, height, rgb: &rgb };
        let share = 1.0 / looks.len() as f64;
        let item = |i: usize| {
            let area = Area { x: i as f64 * share, y: 0.0, w: share, h: 1.0 };
            Seen { x: area.x + share / 2.0, y: 0.5, look: Look::at(&view, area.x + share / 2.0, 0.5), area }
        };
        Sheet { items: (0..looks.len()).map(item).collect(), ..sheet(tags, false) }
    }

    #[test]
    fn one_equal_item_does_not_make_two_tabs_one() {
        let now = Instant::now();
        let mut pages = Pages::default();
        pages.see(sheet(&[], false), now);
        pages.click(Spot::Upper(0.1), now);
        pages.see(with_items(&[1, 2, 3, 4], &[1, 2]), now);
        pages.click(Spot::Upper(0.2), now);
        // The first item is at the same place in both, so its price is in sight in both
        pages.see(with_items(&[1, 5, 6, 7], &[1]), now);
        pages.click(Spot::Upper(0.1), now);
        assert_eq!(tags(&pages), Some(vec![1, 2]));
        pages.click(Spot::Upper(0.2), now);
        assert_eq!(tags(&pages), Some(vec![1]));
        pages.leave();
        assert!(!pages.open_with(1) && pages.open_with(2));
        // One item was sold, and it is still the same tab
        pages.see(with_items(&[1, 2, 3, 8], &[1, 2]), now);
        assert_eq!(pages.pages.len(), 3);
        pages.click(Spot::Upper(0.2), now);
        pages.click(Spot::Upper(0.1), now);
        assert_eq!(pages.open().unwrap().sheet.items.len(), 4);
        assert!(pages.open().unwrap().sheet.items[3].look.is_same(&with_items(&[1, 2, 3, 8], &[]).items[3].look));
    }

    #[test]
    fn forgets_the_places_when_the_tabs_moved() {
        let now = Instant::now();
        let mut pages = Pages::default();
        pages.see(sheet(&[], false), now);
        for (x, tag) in [(0.1, 1), (0.2, 2), (0.3, 3)] {
            pages.click(Spot::Upper(x), now);
            pages.see(sheet(&[tag], false), now);
        }
        pages.click(Spot::Upper(0.1), now);
        assert_eq!(tags(&pages), Some(vec![1]));
        pages.see(sheet(&[2], false), now);
        pages.click(Spot::Upper(0.3), now);
        assert_eq!(tags(&pages), None, "that place is old");
        pages.click(Spot::Upper(0.1), now);
        assert_eq!(tags(&pages), Some(vec![2]));
        // The last item of a tab is gone, so nothing tells which tab it is
        pages.see(sheet(&[], false), now);
        assert_eq!(tags(&pages), Some(vec![]));
        assert!(pages.pages.iter().any(|p| p.sheet.tags == [2]));
    }
}
