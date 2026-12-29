//! The items whose price the user checked last, to open them again without having them at hand.

use super::{now, Engine, Event, SAMPLE};
use devisio_core::item::{Item, Rarity};
use devisio_core::pricing::Price;
use serde::{Deserialize, Serialize};

const FILE: &str = "recent.json";
const KEPT: usize = 20;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checked {
    /// As the game copied it.
    text: String,
    name: String,
    base: String,
    rarity: String,
    time: u64,
    league: String,
    /// The fair price, once the search found one.
    price: Option<Price>,
    is_rough: bool,
}

impl Engine {
    pub(super) fn load_recent(&mut self) {
        self.recent = self.cache.load(FILE);
    }

    /// Puts the item first. Goods are left out, since the market has them all.
    pub(super) fn note_checked(&mut self, item: &Item) {
        if item.is_goods() || item.raw_text.is_empty() || item.raw_text.trim() == SAMPLE.trim() || !self.is_on("search") {
            return;
        }
        let league = self.league().unwrap_or_default();
        // Until the search has a new one
        let before = self.recent.iter().find(|checked| checked.text == item.raw_text && checked.league == league);
        let (price, is_rough) = before.map_or((None, false), |checked| (checked.price, checked.is_rough));
        self.notes_price = true;
        self.recent.retain(|checked| checked.text != item.raw_text);
        self.recent.truncate(KEPT - 1);
        let checked = Checked {
            text: item.raw_text.clone(),
            name: item.name.clone(),
            base: item.base_type.clone().unwrap_or_default(),
            rarity: item.rarity.map_or("", Rarity::as_str).into(),
            time: now(),
            league,
            price,
            is_rough,
        };
        self.recent.insert(0, checked);
        self.keep_recent();
    }

    /// The price of the item in the window, from its first search. Later ones can be about other filters.
    pub(super) fn note_price(&mut self, price: Price, is_rough: bool) {
        if !std::mem::take(&mut self.notes_price) {
            return;
        }
        let text = self.current.as_ref().map(|(item, _)| item.raw_text.as_str());
        let Some(first) = self.recent.first_mut().filter(|first| Some(first.text.as_str()) == text) else { return };
        (first.price, first.is_rough) = (Some(price), is_rough);
        self.keep_recent();
    }

    pub(super) fn forget_recent(&mut self) {
        self.recent.clear();
        self.keep_recent();
    }

    fn keep_recent(&self) {
        if let Err(e) = self.cache.save_small(FILE, &self.recent) {
            log::warn!("cannot store the last items: {e}");
        }
        self.show_recent();
    }

    pub(super) fn show_recent(&self) {
        let league = self.league().unwrap_or_default();
        // A price of another league says nothing here
        let shown = |checked: &Checked| Checked { price: checked.price.filter(|_| checked.league == league), ..checked.clone() };
        (self.emit)(Event::Recent { items: self.recent.iter().map(shown).collect() });
    }
}
