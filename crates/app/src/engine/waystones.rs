//! Tells how dangerous a waystone is, and keeps that on the checked ones in the game.
//!
//! Waystones of a tier look the same, so no picture could tell later which one it was. The marks stay only as long as the
//! user surely did not move anything there, and nothing of them is stored.

use super::{Cursor, Engine, Event, MapView};
use devisio_core::danger::{danger, Rating};
use devisio_core::grid::{self, Area};
use devisio_core::item::Item;
use devisio_core::parser::parse;
use devisio_platform::Touch;
use serde::Serialize;
use std::collections::BTreeMap;

/// A side of a cell, in parts of the height of the game.
const CELL: f64 = 52.6 / 1080.0;

/// A checked waystone and the part of the picture it covers.
#[derive(Debug)]
pub struct Waystone {
    item: Item,
    area: Area,
    aspect: f64,
    in_stash: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct DangerMark {
    area: Area,
    aspect: f64,
    rating: Rating,
}

fn holds(area: &Area, (x, y): (f64, f64)) -> bool {
    (area.x..area.x + area.w).contains(&x) && (area.y..area.y + area.h).contains(&y)
}

fn overlaps(a: &Area, b: &Area) -> bool {
    // Outlines from a picture can be a pixel too large
    let is_over = |a: f64, a_size: f64, b: f64, b_size: f64| (a + a_size).min(b + b_size) - a.max(b) > 0.3 * a_size.min(b_size);
    is_over(a.x, a.w, b.x, b.w) && is_over(a.y, a.h, b.y, b.h)
}

/// Leaves only what surely still lies where it was. Returns whether something is gone.
fn go_on(marks: &mut Vec<Waystone>, touch: Touch, in_stash: impl Fn((f64, f64), f64) -> bool) -> bool {
    let before = marks.len();
    match touch {
        // The tab stays below the wheel, unless Ctrl turns it to another one
        Touch::Wheel { with_ctrl: false, .. } => {}
        Touch::Wheel { .. } | Touch::Arrow => marks.retain(|m| !m.in_stash),
        // It can be the key that closes the inventory
        Touch::Key => marks.clear(),
        Touch::Click { at, size } => {
            let aspect = f64::from(size.0) / f64::from(size.1.max(1));
            if grid::inventory_cell(at.0, at.1, aspect).is_some() || marks.iter().any(|m| holds(&m.area, at)) {
                marks.retain(|m| !holds(&m.area, at));
            } else if in_stash(at, aspect) {
                // Another tab, or another tier in the tab for waystones
                marks.retain(|m| !m.in_stash);
            } else {
                // The world or a button of the game
                marks.clear();
            }
        }
    }
    marks.len() != before
}

impl Engine {
    /// Tells how dangerous the waystone is. Returns false for anything else, which can only have a price.
    pub(super) fn check_map(&mut self, text: &str, cursor: Cursor) -> bool {
        self.map = parse(text, &self.lists).ok().filter(|item| danger(item, &BTreeMap::new()).is_some()).map(|item| (item, cursor));
        self.show_map(true);
        if let Some((item, _)) = self.map.clone() {
            self.mark_waystone(item, cursor);
        }
        self.map.is_some()
    }

    pub(super) fn show_map(&self, is_new: bool) {
        let Some((map, cursor)) = &self.map else { return };
        let Some(danger) = danger(map, &self.config.map_ratings) else { return };
        let props = map.map_props.iter().map(|p| p.line.clone()).collect();
        (self.emit)(Event::Map(Box::new(MapView { name: map.name.clone(), tier: map.map_tier, props, unknown: map.unknown.clone(), danger, cursor: *cursor, is_new })));
    }

    /// Anything else on that place takes its mark away.
    pub(super) fn mark_waystone(&mut self, item: Item, Cursor { x, y, aspect, in_stash, .. }: Cursor) {
        let around = Area { x: x - CELL / aspect / 2.0, y: y - CELL / 2.0, w: CELL / aspect, h: CELL };
        let in_tab = || self.pages.open().and_then(|p| p.sheet.items.iter().map(|i| i.area).find(|area| holds(area, (x, y))));
        let area = if in_stash { in_tab() } else { grid::inventory_cell(x, y, aspect) };
        let area = area.unwrap_or(around);
        let before = self.waystones.len();
        self.waystones.retain(|m| !holds(&m.area, (x, y)) && !overlaps(&m.area, &area));
        let is_waystone = danger(&item, &self.config.map_ratings).is_some();
        if is_waystone {
            self.waystones.push(Waystone { item, area, aspect, in_stash });
        }
        if is_waystone || self.waystones.len() != before {
            self.show_waystones();
        }
    }

    /// Shows the marks with the ratings of now.
    pub(super) fn show_waystones(&self) {
        let mark = |m: &Waystone| Some(DangerMark { area: m.area, aspect: m.aspect, rating: danger(&m.item, &self.config.map_ratings)?.rating });
        (self.emit)(Event::Waystones { marks: self.waystones.iter().filter_map(mark).collect() });
    }

    pub(super) fn touched_waystones(&mut self, touch: Touch) {
        let mut marks = std::mem::take(&mut self.waystones);
        let is_changed = go_on(&mut marks, touch, |(x, y), aspect| self.is_in_stash(x, y, aspect));
        self.waystones = marks;
        if is_changed {
            self.show_waystones();
        }
    }

    pub(super) fn hide_waystones(&mut self) {
        if !std::mem::take(&mut self.waystones).is_empty() {
            self.show_waystones();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use devisio_core::lists::TradeLists;

    const ASPECT: f64 = 16.0 / 9.0;

    fn waystone(x: f64, y: f64, in_stash: bool) -> Waystone {
        let text = "Item Class: Waystones\nRarity: Normal\nWaystone (Tier 15)\n--------\nItem Level: 81\n";
        let area = grid::inventory_cell(x, y, ASPECT).unwrap_or(Area { x, y, w: 0.02, h: 0.04 });
        Waystone { item: parse(text, &TradeLists::default()).unwrap(), area, aspect: ASPECT, in_stash }
    }

    fn left(touch: Touch) -> Vec<bool> {
        // Two in the inventory and one in the stash
        let mut marks = vec![waystone(0.67, 0.56, false), waystone(0.70, 0.56, false), waystone(0.2, 0.3, true)];
        let places: Vec<Area> = marks.iter().map(|m| m.area).collect();
        let is_changed = go_on(&mut marks, touch, |(x, y), aspect| grid::is_in_stash(x, y, aspect, false, grid::Correction::default()));
        assert_eq!(is_changed, marks.len() < 3);
        places.iter().map(|area| marks.iter().any(|m| m.area == *area)).collect()
    }

    #[test]
    fn a_mark_stays_only_on_its_waystone() {
        let size = (3840, 2160);
        let click = |x, y| left(Touch::Click { at: (x, y), size });
        assert_eq!(click(0.671, 0.561), [false, true, true], "the first one was taken");
        assert_eq!(click(0.21, 0.31), [true, true, false], "the one in the stash");
        assert_eq!(click(0.9, 0.7), [true, true, true], "an empty cell of the inventory");
        assert_eq!(click(0.2, 0.09), [true, true, false], "another tab");
        assert_eq!(click(0.5, 0.5), [false, false, false], "the world");
        assert_eq!(left(Touch::Key), [false, false, false]);
        assert_eq!(left(Touch::Arrow), [true, true, false]);
        assert_eq!(left(Touch::Wheel { at: (0.2, 0.3), size, with_ctrl: false }), [true, true, true]);
        assert_eq!(left(Touch::Wheel { at: (0.2, 0.3), size, with_ctrl: true }), [true, true, false]);
    }

    #[test]
    fn knows_the_same_cell_again() {
        let area = |x: f64| Area { x, y: 0.3, w: 0.03, h: 0.05 };
        assert!(overlaps(&area(0.2), &area(0.21)) && !overlaps(&area(0.2), &area(0.2295)));
    }
}
