//! Keeps the wealth up to date: the stacks the user checks in the stash, the checked items, and the sale tabs.

use super::{value_of, Cursor, Engine};
use crate::journal::now;
use crate::wealth::{Others, Spot, Stack, WealthView};
use devisio_core::exchange::Exchange;
use devisio_core::grid::{Grid, Layout};
use devisio_core::item::Item;
use devisio_core::stash::StashItem;
use std::collections::BTreeMap;

/// The stack in the stash whose price the user checked last.
pub struct Counted {
    league: String,
    name: String,
    spot: Spot,
    count: u32,
    /// What the wealth had of this currency before the stack. `None` when that does not count.
    pub before: Option<Vec<Stack>>,
}

impl Engine {
    /// What the user has in the sale tabs, without the stacks that `Wealth` has already.
    pub(super) fn for_sale(&self, league: &str) -> Vec<&StashItem> {
        let is_read = self.is_on("stash") && self.stash.read_at() > 0 && self.stash.league() == league;
        self.journal.wealth.uncounted(league, if is_read { self.stash.items() } else { &[] })
    }

    /// The prices of the exchange, if they are those of the league.
    fn price_in_league<'a>(&'a self, league: &'a str) -> impl Fn(&str) -> Option<f64> + 'a {
        let exchange: Option<&Exchange> = Some(&self.exchange).filter(|_| self.exchange_league == league);
        move |name| value_of(exchange?, name)
    }

    /// What the user has besides the counted currency.
    fn others(&self, league: &str) -> Others {
        let is_read = self.is_on("stash") && self.stash.read_at() > 0 && self.stash.league() == league;
        let is_current = self.current_exchange().is_some();
        Others {
            items: self.checked_items(league).iter().fold(0.0, |sum, i| sum + i.price.exalted),
            tabs: is_read.then(|| self.stash.worth_of(self.for_sale(league), &self.exchange, is_current)),
        }
    }

    pub(super) fn wealth(&self) -> WealthView<'_> {
        let league = self.wealth_league();
        let mut wealth = self.journal.wealth.view(league, self.price_in_league(league), self.others(league), self.journal.session(), now());
        wealth.checked = self.checked_items(league);
        wealth
    }

    pub(super) fn wealth_league(&self) -> &str {
        let league = &self.config.league;
        if league.is_empty() { self.leagues.first().map_or("", String::as_str) } else { league }
    }

    /// The user entered how many there are.
    pub(super) fn hold(&mut self, counts: BTreeMap<String, u32>) {
        let league = self.wealth_league().to_owned();
        if league.is_empty() {
            return;
        }
        self.journal.wealth.set(&league, counts, now());
        self.note_wealth();
        // The list changed, even when the history did not
        self.journal.save_wealth();
        self.show_journal();
    }

    /// The stack in the stash whose price the user checks, as its text tells it.
    pub(super) fn find_stack(&self, item: &Item, cursor: Option<Cursor>) -> Option<Counted> {
        // What has a price is for sale, by the user or by someone else. And outside of towns it is a window of the game
        let is_mine = item.is_goods() && item.note.is_none() && !item.raw_text.is_empty() && !self.is_away;
        let cursor = cursor.filter(|c| c.in_stash && is_mine && self.is_on("wealth"))?;
        let league = Some(self.wealth_league()).filter(|l| !l.is_empty())?.to_owned();
        let (count, most) = item.stack.unwrap_or((1, 1));
        let area = self.checked.as_ref().filter(|c| (c.cursor.x, c.cursor.y) == (cursor.x, cursor.y)).and_then(|c| c.seen.as_ref()?.area);
        let (x, y) = area.map_or((cursor.x, cursor.y), |a| (a.x + a.w / 2.0, a.y + a.h / 2.0));
        let x = x * cursor.aspect;
        let settings = &self.config.stash;
        let layout = self.pages.open().and_then(|p| p.sheet.layout).unwrap_or(settings.layout);
        let grid = Grid::of(cursor.aspect * 1000.0, 1000.0, Layout { quad: false, ..layout }, settings.correction);
        let cell = |at: f64, start: f64| ((at * 1000.0 - start) / grid.cell).floor() as i32;
        let spot = Spot {
            x,
            y,
            is_exact: area.is_some(),
            cell: (cell(x, grid.left), cell(y, grid.top)),
            page: self.pages.open_id(),
            is_single: count > most,
        };
        Some(Counted { league, name: item.info.ref_name.clone(), spot, count, before: None })
    }

    /// Counts the stack that the user checked last, or takes that back.
    pub(super) fn count_stack(&mut self, is_wanted: bool) {
        let Some(counted) = self.counted.as_mut().filter(|c| c.before.is_some() != is_wanted) else { return };
        let (league, name) = (&counted.league, &counted.name);
        match counted.before.take() {
            Some(before) => self.journal.wealth.restore(league, name, before),
            None => counted.before = Some(self.journal.wealth.count(league, name, counted.spot, counted.count, &self.pages.ids(), now())),
        }
        self.note_wealth();
        self.journal.save_wealth();
        self.show_journal();
    }

    /// Adds a step to the history, if there is something new.
    pub(super) fn note_wealth(&mut self) {
        if !self.is_on("wealth") || self.current_exchange().is_none() {
            return;
        }
        let league = self.wealth_league().to_owned();
        let others = self.others(&league);
        let exchange = Some(&self.exchange).filter(|_| self.exchange_league == league);
        if self.journal.wealth.note(&league, |name| value_of(exchange?, name), others, self.journal.session(), now()) {
            self.journal.save_wealth();
        }
    }
}
