//! Remembers the prices of checked items with their places, and shows them again when the same item is there.
//!
//! Grinding Gear Games allows one reading of the screen or the clipboard for each key press. The price check reads the
//! clipboard, so it takes no picture. How an item looks comes from the one picture of the hotkey for the prices, before
//! or after the check, as long as the same tab is open.

use super::pages::{Pages, Seen, Sheet, Spot};
use super::{Cursor, Engine, Event};
use crate::journal::now;
use devisio_core::item::Item;
use devisio_core::grid::{self, is_in_stash, Area, Correction, Grid, Layout};
use devisio_core::looks::Look;
use devisio_core::pricing::Price;
use devisio_core::ritual;
use devisio_core::stash::StashItem;
use devisio_platform::{Picture, Touch, Watch};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

const FILE: &str = "tags.json";
/// Older prices tell nothing any more.
const KEEP: u64 = 7 * 24 * 3600;
/// A price this old is shown as such.
const OLD: u64 = 24 * 3600;
const MOST: usize = 400;
/// How near two places are in the same cell, in parts of the height of the game.
const NEAR: f64 = 0.03;
/// The game can also change without the keyboard and the mouse, so after this time a picture tells nothing any more.
const FRESH: Duration = Duration::from_secs(60);
/// How many checked items wait for a picture.
const MOST_WAITING: usize = 60;
/// How far apart two places can be on the same large item.
const LARGE: f64 = 0.2;
/// A click so near to the place of a checked item can have moved it.
const TOUCHED: f64 = 0.1;

/// What an item is worth.
#[derive(Debug, Clone, Copy)]
pub struct Value {
    pub price: Price,
    /// There was little to compare with.
    pub is_rough: bool,
}

/// The price of an item and where it lay. The place is a part of the picture of the game.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Tag {
    id: u64,
    league: String,
    x: f64,
    y: f64,
    aspect: f64,
    price: Price,
    #[serde(default)]
    is_rough: bool,
    time: u64,
    look: Look,
    /// Stands for the text of the item.
    text: u64,
    /// The whole item, where the picture showed it.
    #[serde(default)]
    area: Option<Area>,
    /// Empty for what does not count for the wealth, such as goods, which count by their stacks.
    #[serde(default)]
    name: String,
    /// The `Item::identity`.
    #[serde(default)]
    same: u64,
}

/// An item with a price, for the wealth.
#[derive(Debug, Serialize)]
pub struct CheckedItem<'a> {
    pub id: u64,
    pub name: &'a str,
    pub price: Price,
    is_rough: bool,
    is_old: bool,
    time: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Tags {
    tags: Vec<Tag>,
    /// The number of the next one. A tab can still know the number of one that is gone.
    #[serde(default)]
    next: u64,
    /// The ones whose items were in sight at the last look.
    #[serde(skip)]
    in_sight: Vec<u64>,
}

/// What the interface knows of a tag.
#[derive(Debug, Serialize)]
pub struct TagView {
    id: u64,
    x: f64,
    y: f64,
    aspect: f64,
    price: Price,
    is_rough: bool,
    is_old: bool,
    area: Option<Area>,
}

/// A price for the item at a place.
#[derive(Debug, Clone)]
struct Found {
    x: f64,
    y: f64,
    aspect: f64,
    price: Price,
    is_rough: bool,
    look: Look,
    area: Option<Area>,
    name: String,
    same: u64,
}

/// The item that was copied last.
#[derive(Debug)]
pub struct Checked {
    pub cursor: Cursor,
    /// Stands for its text.
    text: u64,
    /// What the last picture shows there, and which tab that was.
    pub seen: Option<Place>,
}

/// An item in a picture. The place is the one whose look it has.
#[derive(Debug, Clone)]
pub struct Place {
    x: f64,
    y: f64,
    look: Look,
    pub area: Option<Area>,
    page: Option<u64>,
}

/// An item with a price whose look is still unknown.
#[derive(Debug)]
struct Waiting {
    cursor: Cursor,
    text: u64,
    value: Value,
    name: String,
    same: u64,
}

/// What the game showed at the last press of the hotkey for the prices, until the user goes on playing.
#[derive(Default)]
pub struct Sight {
    picture: Option<(Picture, Instant)>,
    waiting: Vec<Waiting>,
}

impl Sight {
    /// Whether the user did nothing since the last picture.
    pub fn is_there(&self) -> bool {
        self.picture.is_some()
    }
}

/// The name as the trade site tells it, so that both can be compared.
fn full_name(item: &Item) -> String {
    let base = item.base_type.as_deref().filter(|base| !item.name.contains(base));
    base.map_or_else(|| item.name.clone(), |base| format!("{} {base}", item.name))
}

fn is_aspect(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.01
}

/// All items in the cells that a picture shows. Without cells, as in the tab for currency, there are none.
fn read_items(view: &grid::Picture, layout: Option<Layout>, correction: Correction) -> Vec<Seen> {
    let Some(layout) = layout else { return Vec::new() };
    let (width, height) = (view.width as f64, view.height as f64);
    let (grid, side) = (Grid::of(width, height, layout, correction), layout.side());
    let item = |c: grid::Cells| {
        let area = Area {
            x: (grid.left + f64::from(c.x) * grid.cell) / width,
            y: (grid.top + f64::from(c.y) * grid.cell) / height,
            w: f64::from(c.w) * grid.cell / width,
            h: f64::from(c.h) * grid.cell / height,
        };
        let (x, y) = (area.x + area.w / 2.0, area.y + area.h / 2.0);
        Seen { x, y, look: Look::at(view, x, y), area }
    };
    ritual::items(view, grid, (side, side)).into_iter().map(item).collect()
}

fn holds(area: &Area, x: f64, y: f64) -> bool {
    (area.x..area.x + area.w).contains(&x) && (area.y..area.y + area.h).contains(&y)
}

fn is_near_tag(tag: &Tag, x: f64, y: f64) -> bool {
    ((tag.x - x) * tag.aspect).hypot(tag.y - y) < NEAR
}

impl Tags {
    /// Returns its number, if the item can be known again.
    fn add(&mut self, found: Found, text: u64, league: &str, time: u64) -> Option<u64> {
        if !found.look.is_telling() || ![found.x, found.y, found.aspect, found.price.exalted].iter().all(|n| n.is_finite()) {
            return None;
        }
        let in_sight = std::mem::take(&mut self.in_sight);
        let is_replaced = |t: &Tag| {
            let far = ((t.x - found.x) * found.aspect).hypot(t.y - found.y);
            // Items of other tabs can have the same place, so only the same item loses its old price
            let is_seen = in_sight.contains(&t.id);
            // Equal items can lie side by side, so the outline counts where it is known
            let is_on_it = t.area.map_or(far < LARGE && t.text == text, |area| holds(&area, found.x, found.y));
            t.league == league && (far < NEAR && (is_seen || t.look.is_same(&found.look)) || is_seen && is_on_it)
        };
        self.tags.retain(|t| time.saturating_sub(t.time) < KEEP && !is_replaced(t));
        let id = self.tags.iter().map(|t| t.id + 1).fold(self.next.max(1), u64::max);
        self.next = id + 1;
        let Found { x, y, aspect, price, is_rough, look, area, name, same } = found;
        let area = area.filter(|a| [a.x, a.y, a.w, a.h].iter().all(|n| n.is_finite()));
        self.tags.push(Tag { id, league: league.to_owned(), x, y, aspect, price, is_rough, time, look, text, area, name, same });
        let extra = self.tags.len().saturating_sub(MOST);
        self.tags.drain(..extra);
        Some(id)
    }

    /// Each item once, though it can have been at several places. The most valuable come first.
    /// Those that `is_known` already elsewhere are missing.
    fn items(&self, league: &str, time: u64, is_known: impl Fn(u64) -> bool) -> Vec<CheckedItem<'_>> {
        let current = |t: &&Tag| t.league == league && time.saturating_sub(t.time) < KEEP && !t.name.is_empty() && !is_known(t.same);
        let is_newest = |t: &&Tag| !self.tags.iter().any(|o| o.league == t.league && o.text == t.text && (o.time, o.id) > (t.time, t.id));
        let item = |t| {
            let &Tag { id, ref name, price, is_rough, time: at, .. } = t;
            CheckedItem { id, name, price, is_rough, is_old: time.saturating_sub(at) >= OLD, time: at }
        };
        let mut items: Vec<_> = self.tags.iter().filter(current).filter(is_newest).map(item).collect();
        items.sort_by(|a, b| b.price.exalted.total_cmp(&a.price.exalted));
        items
    }

    fn view(&self, league: &str, time: u64, is_shown: impl Fn(&Tag) -> bool) -> Vec<TagView> {
        let current = self.tags.iter().filter(|t| t.league == league && time.saturating_sub(t.time) < KEEP && is_shown(t));
        current
            .map(|t| {
                let is_old = time.saturating_sub(t.time) >= OLD;
                TagView { id: t.id, x: t.x, y: t.y, aspect: t.aspect, price: t.price, is_rough: t.is_rough, is_old, area: t.area }
            })
            .collect()
    }

    /// Those whose item is where it was. `look` tells how the place of a tag looks now.
    fn seen(&mut self, look: impl Fn(&Tag) -> Option<Look>, league: &str, time: u64) -> Vec<TagView> {
        let shown = self.view(league, time, |t| look(t).is_some_and(|look| look.is_same(&t.look)));
        self.in_sight = shown.iter().map(|t| t.id).collect();
        shown
    }
}

impl Engine {
    pub(super) fn load_tags(&mut self) {
        let mut tags: Tags = self.data.load(FILE);
        // Only the stash gets them, and not what the character wears
        tags.tags.retain(|t| self.is_in_stash(t.x, t.y, t.aspect));
        let stash = &self.config.stash;
        for tag in &mut tags.tags {
            tag.area = tag.area.map(|area| area.on_cells(tag.aspect, stash.layout.controller, stash.correction));
        }
        self.tags = tags;
    }

    pub(super) fn is_in_stash(&self, x: f64, y: f64, aspect: f64) -> bool {
        is_in_stash(x, y, aspect, self.config.stash.layout.controller, self.config.stash.correction)
    }

    pub(super) fn keeps_prices(&self) -> bool {
        self.is_on("stash") && self.config.stash.marks
    }

    /// The user copied an item from the game.
    pub(super) fn checked(&mut self, text: &str, cursor: Cursor) {
        let mut hash = DefaultHasher::new();
        text.hash(&mut hash);
        let text = hash.finish();
        let is_wanted = cursor.in_stash && self.keeps_prices();
        let seen = is_wanted.then(|| self.find_place(cursor, text)).flatten();
        self.checked = Some(Checked { cursor, text, seen });
    }

    /// Where the item below the cursor lies, as far as a picture told.
    fn find_place(&mut self, Cursor { x, y, aspect, .. }: Cursor, text: u64) -> Option<Place> {
        if self.pages.open().is_none() {
            // The item proves that its tab is open
            let mut tags = self.tags.tags.iter().rev().filter(|t| t.text == text && is_aspect(t.aspect, aspect));
            let tag = tags.find(|t| t.area.is_some_and(|area| holds(&area, x, y))).map(|t| t.id);
            if tag.is_some_and(|tag| self.pages.open_with(tag)) {
                self.show_page();
            }
        }
        let page = self.pages.open_id();
        let items = self.pages.open().map_or(&[][..], |p| &p.sheet.items);
        if let Some(Seen { x, y, look, area }) = items.iter().find(|i| holds(&i.area, x, y)).cloned() {
            return Some(Place { x, y, look, area: Some(area), page });
        }
        let (picture, _) = self.sight.picture.as_ref().filter(|(_, at)| at.elapsed() < FRESH)?;
        let view = grid::Picture { width: picture.width, height: picture.height, rgb: &picture.rgb };
        Some(Place { x, y, look: Look::at(&view, x, y), area: None, page })
    }

    /// The price of the item that was copied last, unless that was one at another place.
    pub(super) fn remember(&mut self, (x, y): (f64, f64), value: Value) {
        let Some(checked) = self.checked.as_ref().filter(|c| c.cursor.in_stash && (c.cursor.x, c.cursor.y) == (x, y)) else { return };
        if !self.keeps_prices() {
            return;
        }
        let (cursor, text) = (checked.cursor, checked.text);
        // What has a price is for sale, by the user or by someone else. And outside of towns it is a window of the game
        let is_mine = |item: &&Item| !item.is_goods() && item.note.is_none() && !item.raw_text.is_empty() && !self.is_away;
        let (name, same) = self.original.as_ref().filter(is_mine).map_or((String::new(), 0), |item| (full_name(item), item.identity()));
        match checked.seen.clone() {
            Some(seen) => {
                self.add_tag(cursor.aspect, text, value, (name, same), seen);
                self.store_tags();
                self.note_wealth();
                self.show_journal();
                if self.sight.is_there() && self.pages.open().is_none() {
                    // A tab without cells, whose first price this is
                    self.show_tags();
                    self.see_page(Vec::new());
                } else {
                    self.show_page();
                }
            }
            // The next picture shows it, if the user does nothing else until then
            None if cursor.round == self.round => {
                self.sight.waiting.retain(|w| (w.cursor.x, w.cursor.y) != (x, y));
                self.sight.waiting.push(Waiting { cursor, text, value, name, same });
                let extra = self.sight.waiting.len().saturating_sub(MOST_WAITING);
                self.sight.waiting.drain(..extra);
                if !std::mem::replace(&mut self.asked_for_picture, true) {
                    self.show_note("marks_press", cursor.aspect);
                }
            }
            None => {}
        }
    }

    fn add_tag(&mut self, aspect: f64, text: u64, Value { price, is_rough }: Value, (name, same): (String, u64), Place { x, y, look, area, page }: Place) {
        let Some(league) = self.league() else { return };
        if let Some(page) = page {
            self.tags.in_sight = self.pages.tags_of(page).to_vec();
        }
        let Some(id) = self.tags.add(Found { x, y, aspect, price, is_rough, look, area, name, same }, text, &league, now()) else {
            return log::debug!("too little of the item is visible to know it again");
        };
        if let Some(page) = page {
            let tags = &self.tags.tags;
            self.pages.add_tag(page, id, |old| tags.iter().any(|t| t.id == old));
        }
    }

    /// Takes the picture for the hotkey, and shows the known prices of the items in it. Returns how many there are.
    pub(super) fn sees(&mut self, picture: Picture) -> usize {
        let waiting = std::mem::take(&mut self.sight.waiting);
        if !self.keeps_prices() {
            return 0;
        }
        let (width, height) = (picture.width as f64, picture.height.max(1) as f64);
        let aspect = width / height;
        let view = grid::Picture { width: picture.width, height: picture.height, rgb: &picture.rgb };
        self.layout = grid::find_layout(&view, |layout| Grid::of(width, height, layout, self.config.stash.correction));
        let items = read_items(&view, self.layout, self.config.stash.correction);
        let is_new = !waiting.is_empty();
        for Waiting { cursor: Cursor { x, y, .. }, text, value, name, same } in waiting.into_iter().filter(|w| is_aspect(w.cursor.aspect, aspect)) {
            let place = match items.iter().find(|i| holds(&i.area, x, y)).cloned() {
                Some(Seen { x, y, look, area }) => Place { x, y, look, area: Some(area), page: None },
                None => Place { x, y, look: Look::at(&view, x, y), area: None, page: None },
            };
            self.add_tag(aspect, text, value, (name, same), place);
        }
        if is_new {
            self.store_tags();
            self.note_wealth();
            self.show_journal();
        }
        self.sight.picture = Some((picture, Instant::now()));
        self.show_tags();
        self.see_page(items);
        self.shown_tags
    }

    /// Notes what the picture shows, so that it comes back with a click on its tab.
    fn see_page(&mut self, items: Vec<Seen>) {
        if self.layout.is_some() || self.shown_tags > 0 {
            self.pages.see(Sheet { layout: self.layout, items, tags: self.tags.in_sight.clone(), shown: None }, Instant::now());
        } else {
            self.pages.leave();
        }
    }

    /// Shows the known prices of the items in the last picture. Without one nothing changes.
    fn show_tags(&mut self) {
        let (Some((picture, _)), Some(league)) = (&self.sight.picture, self.league()) else { return };
        let view = grid::Picture { width: picture.width, height: picture.height, rgb: &picture.rgb };
        let aspect = view.width as f64 / view.height.max(1) as f64;
        let look = |t: &Tag| is_aspect(t.aspect, aspect).then(|| Look::at(&view, t.x, t.y));
        let tags = self.tags.seen(look, &league, now());
        self.shown_tags = tags.len();
        log::debug!("{} known prices are in sight", tags.len());
        (self.emit)(Event::Tags { tags, off: false });
    }

    /// Shows what is known of the open tab. Without one nothing is shown.
    fn show_page(&mut self) {
        let shown = self.pages.open().map(|p| (p.sheet.tags.clone(), p.sheet.shown.clone(), p.sheet.layout));
        let (ids, marks, layout) = shown.unwrap_or_default();
        let tags = self.league().map_or(Vec::new(), |league| self.tags.view(&league, now(), |t| ids.contains(&t.id)));
        self.shown_tags = tags.len();
        if layout.is_some() {
            self.layout = layout;
        }
        (self.emit)(Event::Tags { tags, off: true });
        if self.stash.shown != marks {
            self.stash.shown = marks;
            (self.emit)(Event::Marks(self.stash.marks(0.0, None)));
        }
    }

    /// The user went on playing. What lies on the game stays only where it surely still fits.
    pub(super) fn touched(&mut self, touch: Touch) {
        let correction = self.config.stash.correction;
        let place = match touch {
            Touch::Click { at, size } | Touch::Wheel { at, size, .. } => Some((at, f64::from(size.0) / f64::from(size.1.max(1)))),
            Touch::Arrow | Touch::Key => None,
        };
        let folder = self.pages.open().and_then(|p| p.sheet.layout).or(self.layout).map(|l| l.folder);
        // A tab that nobody saw yet can be in a folder or not
        let folder = folder.filter(|_| self.pages.open().is_some());
        let spot = match place {
            // The interface for controllers has its tabs somewhere else
            Some((at, aspect)) if self.layout.is_none_or(|l| !l.controller) => super::pages::spot(at, aspect, folder, correction),
            Some((at, aspect)) if grid::is_on_cells(at.0, at.1, aspect, self.layout.unwrap_or_default(), correction) => Spot::Cells,
            _ => Spot::Away,
        };
        if self.watched == Watch::Mouse {
            // Nothing lies on the game, so only a click on a tab matters
            match spot {
                Spot::Upper(_) | Spot::Lower(_) if matches!(touch, Touch::Click { .. }) => {
                    self.pages.click(spot, Instant::now());
                    // The click counts for the next picture, but not after a key that can close the stash
                    self.watch(Watch::All);
                }
                Spot::Cells | Spot::Beside => {}
                _ if matches!(touch, Touch::Wheel { with_ctrl: true, .. }) => self.pages.lose_doors(),
                _ => self.pages.leave(),
            }
            return;
        }
        log::debug!("the user touched {spot:?}");
        self.sight.picture = None;
        let is_wheel = matches!(touch, Touch::Wheel { .. });
        let stays = match (touch, spot) {
            _ if self.spots.is_some() => false,
            (Touch::Wheel { with_ctrl: true, .. }, _) => false,
            (Touch::Wheel { .. }, Spot::Upper(_) | Spot::Lower(_)) => false,
            (_, Spot::Beside) => true,
            (Touch::Wheel { .. }, Spot::Cells) => true,
            _ => false,
        };
        if stays {
            return (self.emit)(Event::Touched { at: None, stays: true });
        }
        let is_moved = is_wheel || touch == Touch::Arrow || spot == Spot::Moving;
        if is_moved {
            self.pages.lose_doors();
        }
        match spot {
            Spot::Cells if !is_wheel && self.spots.is_none() => {
                let ((x, y), aspect) = place.expect("a click has a place");
                let is_near = |c: &Cursor| ((c.x - x) * aspect).hypot(c.y - y) < TOUCHED;
                self.sight.waiting.retain(|w| !is_near(&w.cursor));
                let area_of = |c: &Checked| c.seen.as_ref().and_then(|s| s.area);
                if self.checked.as_ref().is_some_and(|c| area_of(c).map_or(is_near(&c.cursor), |area| holds(&area, x, y))) {
                    self.checked = None;
                }
                let tags = &self.tags.tags;
                let is_hit = |id| tags.iter().any(|t| t.id == id && t.area.map_or(is_near_tag(t, x, y), |area| holds(&area, x, y)));
                self.pages.touch(|area| holds(area, x, y), is_hit);
                (self.emit)(Event::Touched { at: Some((x, y)), stays: false });
            }
            Spot::Upper(_) | Spot::Lower(_) if !is_wheel && self.spots.is_none() => {
                self.go_on();
                self.pages.click(spot, Instant::now());
                (self.emit)(Event::Touched { at: None, stays: false });
                self.show_page();
            }
            _ => {
                self.hide_marks();
                (self.emit)(Event::Touched { at: None, stays: false });
                // A click on a tab counts for the next picture
                self.watch(if self.keeps_prices() { Watch::Mouse } else { Watch::Off });
            }
        }
    }

    /// Another tab can be open now, so the items without a picture stay without one.
    fn go_on(&mut self) {
        self.sight = Sight::default();
        self.round = self.round.wrapping_add(1);
    }

    pub(super) fn hide_tags(&mut self) {
        self.go_on();
        self.pages.leave();
        self.shown_tags = 0;
        (self.emit)(Event::Tags { tags: Vec::new(), off: true });
    }

    pub(super) fn forget_tags(&mut self) {
        self.tags = Tags { next: self.tags.next, ..Tags::default() };
        self.pages = Pages::default();
        self.store_tags();
        self.hide_tags();
        self.show_journal();
    }

    /// The items with a price that are not in the sale tabs, where they count already.
    pub(super) fn checked_items(&self, league: &str) -> Vec<CheckedItem<'_>> {
        let is_current = self.current_exchange().is_some();
        let has_worth = |item: &&StashItem| self.stash.worth_of([*item], &self.exchange, is_current) > 0.0;
        let for_sale: HashSet<u64> = self.for_sale(league).into_iter().filter(has_worth).map(|i| i.same).filter(|same| *same != 0).collect();
        self.tags.items(league, now(), |same| for_sale.contains(&same))
    }

    /// The user no longer has the item, so its price goes too.
    pub(super) fn forget_item_of_wealth(&mut self, id: u64) {
        let Some((league, text)) = self.tags.tags.iter().find(|t| t.id == id).map(|t| (t.league.clone(), t.text)) else { return };
        self.tags.tags.retain(|t| t.league != league || t.text != text);
        self.store_tags();
        if self.shown_tags > 0 {
            self.show_page();
        }
        self.note_wealth();
        self.show_journal();
    }

    fn store_tags(&self) {
        if let Err(e) = self.data.save_small(FILE, &self.tags) {
            log::warn!("cannot store the prices on the items: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture with stripes in this colour.
    fn look(color: &str) -> Look {
        Look::try_from((0..100).map(|n| if n % 3 == 0 { "04042a" } else { color }).collect::<String>()).unwrap()
    }

    fn found(x: f64, y: f64, exalted: f64, color: &str) -> Found {
        Found { x, y, aspect: 16.0 / 9.0, price: Price { exalted, divine: None }, is_rough: false, look: look(color), area: None, name: "Ring".into(), same: exalted as u64 }
    }

    fn prices(tags: &[TagView]) -> Vec<f64> {
        tags.iter().map(|t| t.price.exalted).collect()
    }

    #[test]
    fn shows_a_price_only_on_its_item() {
        let mut tags = Tags::default();
        assert!(tags.add(found(0.2, 0.3, 35.7, "c09040"), 1, "Standard", 100).is_some());
        assert!(tags.add(found(0.2, 0.6, 4.0, "4060a0"), 2, "Standard", 100).is_some());
        let mut seen = |first: &str, second: &str| tags.seen(|t| Some(look(if t.id == 1 { first } else { second })), "Standard", 200);
        assert_eq!(prices(&seen("c09040", "4060a0")), [35.7, 4.0]);
        assert_eq!(prices(&seen("c09040", "806040")), [35.7], "the second one was taken away");
        assert_eq!(prices(&seen("4060a0", "c09040")), [] as [f64; 0], "they were swapped");
        assert!(tags.seen(|t| (t.id == 1).then(|| look("c09040")), "Hardcore", 200).is_empty());
    }

    #[test]
    fn keeps_the_prices_of_equal_items_side_by_side() {
        let mut tags = Tags::default();
        let area = |x: f64| Some(Area { x, y: 0.3, w: 0.05, h: 0.2 });
        tags.add(Found { area: area(0.10), ..found(0.11, 0.35, 10.0, "c09040") }, 1, "Standard", 0);
        tags.seen(|t| (t.id == 1).then(|| look("c09040")), "Standard", 5);
        tags.add(Found { area: area(0.15), ..found(0.17, 0.35, 11.0, "c09040") }, 1, "Standard", 10);
        assert_eq!(prices(&tags.view("Standard", 10, |_| true)), [10.0, 11.0]);
        // Another part of the first one
        tags.seen(|t| (t.id == 1).then(|| look("c09040")), "Standard", 15);
        tags.add(Found { area: area(0.10), ..found(0.13, 0.48, 12.0, "a0a0a0") }, 1, "Standard", 20);
        assert_eq!(prices(&tags.view("Standard", 20, |_| true)), [11.0, 12.0]);
    }

    #[test]
    fn counts_each_item_once() {
        let mut tags = Tags::default();
        tags.add(found(0.2, 0.3, 10.0, "c09040"), 1, "Standard", 0);
        // The same item in another tab, another one, and currency
        tags.add(found(0.5, 0.6, 12.0, "c09040"), 1, "Standard", 10);
        tags.add(found(0.1, 0.1, 30.0, "4060a0"), 2, "Standard", 10);
        tags.add(Found { name: String::new(), ..found(0.7, 0.1, 99.0, "40a0a0") }, 3, "Standard", 10);
        tags.add(found(0.1, 0.1, 40.0, "4060a0"), 4, "Hardcore", 10);
        tags.add(found(0.4, 0.8, 77.0, "a04060"), 5, "Standard", 10);
        let items = |time| tags.items("Standard", time, |same| same == 77).iter().map(|i| i.price.exalted).collect::<Vec<_>>();
        assert_eq!(items(20), [30.0, 12.0]);
        assert!(items(20 + KEEP).is_empty());
    }

    #[test]
    fn keeps_the_last_price_of_each_item() {
        let mut tags = Tags::default();
        tags.add(found(0.2, 0.3, 10.0, "c09040"), 1, "Standard", 0);
        tags.add(found(0.205, 0.31, 12.0, "c09040"), 1, "Standard", 10);
        // In the same place of another tab
        tags.add(found(0.2, 0.3, 3.0, "4060a0"), 2, "Standard", 20);
        assert_eq!(prices(&tags.view("Standard", 30, |_| true)), [12.0, 3.0]);
        assert!(!tags.view("Standard", 30, |_| true)[0].is_old && tags.view("Standard", 10 + OLD, |_| true)[0].is_old);
        assert!(tags.view("Standard", 20 + KEEP, |_| true).is_empty());
        assert!(tags.add(found(0.5, 0.5, 1.0, "04042a"), 3, "Standard", 30).is_none(), "an empty cell");
        // The cursor is on another part of the same large item, which looks different there
        tags.seen(|t| (t.id == 3).then(|| look("4060a0")), "Standard", 30);
        tags.add(found(0.25, 0.4, 5.0, "a0a0a0"), 2, "Standard", 30);
        assert_eq!(prices(&tags.view("Standard", 30, |_| true)), [12.0, 5.0]);
        // An equal one that is not in sight can be in another tab
        tags.add(found(0.2, 0.4, 6.0, "40a0a0"), 2, "Standard", 30);
        assert_eq!(prices(&tags.view("Standard", 30, |_| true)), [12.0, 5.0, 6.0]);
        for n in 0..MOST + 5 {
            tags.add(found(0.001 * n as f64, 0.05 * (n % 19) as f64, n as f64, "c09040"), n as u64 + 4, "Standard", 40);
        }
        assert!(tags.tags.len() <= MOST);
        let last = tags.next;
        tags.tags.clear();
        assert_eq!(tags.add(found(0.2, 0.3, 1.0, "c09040"), 1, "Standard", 50), Some(last), "no number comes twice");
    }
}
