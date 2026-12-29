//! What the user wears: the values of all of it together, what a new item changes, and the search for better ones.

use super::{can_equip, Engine, Event, Opening};
use devisio_core::build;
use devisio_core::compare::equip;
use crate::journal::Gear;
use devisio_core::item::Item;
use devisio_core::lists::TradeLists;
use devisio_core::parser::parse;
use devisio_core::totals::{changes, merged, of_item, totals, Change, Character, Sums, Total};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct GearView {
    totals: Vec<Total>,
    /// From the gear alone, without the passive tree and the rest.
    is_partial: bool,
    /// What Path of Building worked out for the gear of the build: damage per second and effective hit pool.
    dps: Option<f64>,
    ehp: Option<f64>,
    /// The user wears other gear by now.
    is_old: bool,
}

impl GearView {
    pub fn new(worn: &[Sums], gear: &Gear, penalty: f64) -> Self {
        let of_build = |names: &[&str]| {
            let values = &gear.character.as_ref()?.build;
            names.iter().filter_map(|name| values.get(*name)).copied().find(|v| *v > 0.0)
        };
        Self {
            totals: totals(&merged(worn.iter().cloned()), gear.character.as_ref(), penalty),
            is_partial: gear.character.is_none(),
            // The first one counts all skills the user chose there
            dps: of_build(&["FullDPS", "CombinedDPS", "TotalDPS"]),
            ehp: of_build(&["TotalEHP"]),
            is_old: gear.changed,
        }
    }
}

/// What each worn item gives, in the same order.
pub fn sums_of(gear: &Gear, lists: &TradeLists) -> Vec<Sums> {
    gear.worn.iter().map(|w| parse(&w.text, lists).map(|item| of_item(&item)).unwrap_or_default()).collect()
}

/// What the whole character has when it wears the item in place of the worn one with this number.
pub fn changes_with(item: &Item, place: usize, worn: &[Sums], gear: &Gear, penalty: f64) -> Vec<Change> {
    let others = |new: Option<Sums>| merged(worn.iter().enumerate().filter(|(i, _)| *i != place).map(|(_, sums)| sums.clone()).chain(new));
    changes(&others(worn.get(place).cloned()), &others(Some(of_item(item))), gear.character.as_ref(), penalty)
}

impl Engine {
    /// Reads the worn items again. The lists of the trade site can make more of them readable.
    pub(super) fn renew_gear(&mut self) {
        self.worn = sums_of(&self.journal.gear, &self.lists);
    }

    pub(super) fn show_gear(&self) {
        if self.is_on("gear") {
            (self.emit)(Event::Gear(Box::new(GearView::new(&self.worn, &self.journal.gear, self.config.gear.penalty))));
        }
    }

    fn gear_changed(&mut self) {
        self.renew_gear();
        self.journal.save_gear();
        self.show_gear();
        self.show_journal();
    }

    pub(super) fn wear(&mut self) {
        let Some((item, _)) = &self.current else { return };
        equip(&mut self.journal.gear.worn, item);
        self.journal.gear.changed = true;
        self.gear_changed();
    }

    pub(super) fn take_off(&mut self, index: usize) {
        if index < self.journal.gear.worn.len() {
            self.journal.gear.worn.remove(index);
            self.journal.gear.changed = true;
            self.gear_changed();
        }
    }

    pub(super) fn find_upgrade(&mut self, index: usize) {
        let Some(worn) = self.journal.gear.worn.get(index).cloned() else { return };
        let settings = &self.config.gear;
        let max_price = match settings.budget.filter(|b| *b > 0.0) {
            None => None,
            Some(budget) => match self.rate(&settings.budget_currency) {
                // Rounded up, so that an offer for exactly the budget still counts
                Some(rate) => Some((budget * rate).ceil()),
                None => return (self.emit)(Event::Notice { notice: "budget_no_rate", detail: String::new() }),
            },
        };
        self.check_with(&worn.text, None, Opening { max_price, ..Opening::with(0.0) });
    }

    pub(super) fn import_build(&mut self, code: &str) {
        match build::read(code, &self.lists) {
            Ok(found) => {
                let gear = &mut self.journal.gear;
                gear.worn.clear();
                found.items.iter().filter(|item| can_equip(item)).for_each(|item| equip(&mut gear.worn, item));
                gear.build = Some((found.class, found.level));
                gear.unread = found.unread;
                gear.changed = false;
                let detail = gear.worn.len().to_string();
                self.renew_gear();
                self.journal.gear.character = Character::of_build(found.values, &merged(self.worn.iter().cloned()));
                self.gear_changed();
                (self.emit)(Event::Notice { notice: "imported", detail });
            }
            Err(e) => {
                log::warn!("{e}");
                (self.emit)(Event::Notice { notice: "bad_build", detail: String::new() });
            }
        }
    }
}
