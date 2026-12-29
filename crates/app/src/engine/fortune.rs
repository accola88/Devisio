//! Keeps the wealth up to date: the stacks the user checks in the stash, the checked items, and the sale tabs.

use super::{value_of, Cursor, Engine, Event};
use crate::journal::now;
use crate::wealth::{Cells, Others, Spot, Stack, WealthView};
use devisio_core::exchange::Exchange;
use devisio_core::currency_tab::{self, Cell};
use devisio_core::grid::{Grid, Layout, Picture};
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
            in_tab: false,
        };
        Some(Counted { league, name: item.info.ref_name.clone(), spot, count, before: None })
    }

    /// Takes over what lies in the tab for currency, if the picture shows it. Each press of the hotkey does that once.
    /// Returns what to tell the user.
    pub(super) fn count_tab(&mut self, picture: &Picture) -> Option<Event<'static>> {
        let league = self.wealth_league().to_owned();
        if !self.is_on("wealth") || league.is_empty() {
            return None;
        }
        let cells = currency_tab::read(picture, self.config.stash.correction)?;
        let size = (picture.width as f64, picture.height as f64);
        let grid = Grid::of(size.0, size.1, Layout { quad: false, ..self.config.stash.layout }, self.config.stash.correction);
        let spot = |cell: &Cell| {
            let place = |at: f64, start: f64| ((at - start) / grid.cell).floor() as i32;
            let (x, y) = (cell.x * size.0, cell.y * size.1);
            Spot { x: x / size.1, y: cell.y, is_exact: true, cell: (place(x, grid.left), place(y, grid.top)), page: None, is_single: false, in_tab: true }
        };
        let (counts, unread) = sum_up(&cells, spot);
        let taken = counts.values().filter(|cells| cells.iter().any(|(_, count)| *count > 0)).count();
        log::info!("currency tab: {taken} kinds taken over, not read: {unread:?}");
        self.journal.wealth.take_tab(&league, &counts, unread.is_empty(), &self.pages.ids(), now());
        // The last single stack can no longer be taken back
        self.counted = None;
        self.note_wealth();
        self.journal.save_wealth();
        self.show_journal();
        let unread = unread.iter().map(|name| name.as_ref().map(|n| self.local_name(n))).collect();
        Some(Event::TabCounted { taken, unread })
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

type Counts = BTreeMap<String, Cells>;

/// How many there are of each currency, and what could not be read. A currency can lie in its own cell and in a free one, so
/// it only counts when both are clear.
fn sum_up(cells: &[Cell], spot: impl Fn(&Cell) -> Spot) -> (Counts, Vec<Option<String>>) {
    let mut unread: Vec<Option<String>> = Vec::new();
    for cell in cells.iter().filter(|c| c.name.is_none() || c.count.is_none()) {
        if cell.name.is_none() || !unread.contains(&cell.name) {
            unread.push(cell.name.clone());
        }
    }
    let mut counts = Counts::new();
    for cell in cells.iter().filter(|c| !unread.contains(&c.name)) {
        let (Some(name), Some(count)) = (&cell.name, cell.count) else { continue };
        let cells = counts.entry(name.clone()).or_default();
        let is_single = cells.is_empty();
        cells.push((Spot { is_single, ..spot(cell) }, count));
    }
    (counts, unread)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_currency_counts_only_when_all_of_it_is_read() {
        let cell = |name: Option<&str>, count| Cell { name: name.map(str::to_owned), count, x: 0.1, y: 0.2 };
        let spot = |_: &Cell| Spot { x: 0.1, y: 0.2, is_exact: true, cell: (0, 0), page: None, is_single: false, in_tab: true };
        let cells = [
            cell(Some("Chaos Orb"), Some(5000)),
            cell(Some("Chaos Orb"), Some(12)),
            cell(Some("Vaal Orb"), Some(3)),
            cell(Some("Vaal Orb"), None),
            cell(Some("Regal Orb"), Some(0)),
            cell(None, Some(7)),
        ];
        let (counts, unread) = sum_up(&cells, spot);
        let counts: Vec<_> = counts.iter().map(|(name, cells)| (name.as_str(), cells.iter().map(|(_, count)| count).sum::<u32>())).collect();
        assert_eq!(counts, [("Chaos Orb", 5012), ("Regal Orb", 0)]);
        assert_eq!(unread, [Some("Vaal Orb".to_owned()), None]);
    }
}
