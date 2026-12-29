//! What the user owns and how that changes: currency they counted, items they checked, and what is in their sale tabs.
//!
//! The game tells nobody what is in the stash. So a stack counts from its text, when the user checks its price, or as
//! they enter it. Each league has its own wealth, since nothing can be moved between most of them.

use crate::engine::CheckedItem;
use devisio_core::data::english;
use devisio_core::stash::StashItem;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
/// Whoever counts their tabs does so in one go, which is one step of the history.
const ONE_GO: u64 = 10 * MINUTE;
/// How long each step stays in the history, before one a day is enough.
const EACH_STEP: u64 = 2 * DAY;
/// How long the history knows what there was of each currency.
const DETAILS: u64 = 9 * DAY;
const KEEP: u64 = 365 * DAY;
/// Smaller changes, as a part of the whole, only matter once an hour.
const SMALL: f64 = 0.001;
/// How near two places are in the same cell, in parts of the height of the game. The first is for the middle of cells.
const EXACT: f64 = 0.01;
const NEAR: f64 = 0.03;
/// After this time a stack was probably put onto another one that grew by as much.
const MERGED: u64 = 30 * MINUTE;

/// Where a stack lies.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Spot {
    /// The place in the picture of the game, in parts of its height.
    pub x: f64,
    pub y: f64,
    /// It is the middle of the cell that a picture showed, and not just the cursor.
    pub is_exact: bool,
    /// The column and row of a normal tab.
    pub cell: (i32, i32),
    /// The tab, if a picture showed it.
    pub page: Option<u64>,
    /// The stack is larger than it can be in a normal cell, so it is the only one in a tab for currency.
    pub is_single: bool,
    /// It was read with the whole tab for currency, which tells when it is gone.
    #[serde(default)]
    pub in_tab: bool,
}

/// The cells with one currency in the tab for currency. The first is its own, others lie in free ones.
pub type Cells = Vec<(Spot, u32)>;

impl Spot {
    /// `pages` are the tabs that are still known. The number of another one says nothing any more.
    fn is_same(&self, new: &Self, pages: &[u64]) -> bool {
        if self.is_single && new.is_single {
            return true;
        }
        if self.page != new.page && new.page.is_some() && self.page.is_some_and(|page| pages.contains(&page)) {
            return false;
        }
        let far = (self.x - new.x).hypot(self.y - new.y);
        if self.is_exact && new.is_exact { far < EXACT } else { far < NEAR || self.cell == new.cell }
    }
}

/// A pile of one currency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stack {
    /// `None` for a number the user entered. A number of 0 tells that nothing is left, which is a loss.
    #[serde(default)]
    spot: Option<Spot>,
    count: u32,
    time: u64,
}

/// What there was at some time, in Exalted Orbs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Snapshot {
    time: u64,
    currency: f64,
    items: f64,
    tabs: f64,
    /// The count of each currency and the price of one piece.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    held: BTreeMap<String, (u64, f64)>,
}

impl Snapshot {
    fn total(&self) -> f64 {
        self.currency + self.items + self.tabs
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct League {
    held: BTreeMap<String, Vec<Stack>>,
    history: Vec<Snapshot>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Wealth {
    #[serde(default)]
    leagues: BTreeMap<String, League>,
}

/// What the user owns besides the currency they counted, in Exalted Orbs.
#[derive(Debug, Clone, Copy, Default)]
pub struct Others {
    pub items: f64,
    /// `None` when no tabs were read.
    pub tabs: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct WealthView<'a> {
    league: &'a str,
    /// `None` until the prices of the exchange are there.
    total: Option<f64>,
    currency: f64,
    items: f64,
    tabs: Option<f64>,
    day: Option<Change>,
    week: Option<Change>,
    session: Option<Change>,
    /// What the user owned over time.
    history: Vec<(u64, f64)>,
    /// The parts of the whole. Those with nothing in them are missing.
    groups: Vec<(&'static str, f64)>,
    /// The most valuable first.
    held: Vec<Held<'a>>,
    /// The items that `items` counts.
    pub checked: Vec<CheckedItem<'a>>,
}

#[derive(Debug, Serialize)]
struct Held<'a> {
    name: &'a str,
    count: u64,
    stacks: usize,
    time: u64,
    group: &'static str,
    /// Of one piece.
    price: Option<f64>,
    value: Option<f64>,
}

/// How much more the currency is worth than before. What was not counted at both times is no gain.
#[derive(Debug, PartialEq, Serialize)]
struct Change {
    since: u64,
    value: f64,
    /// The part of it that comes from other prices, and not from more or fewer pieces.
    market: f64,
    /// What changed, the largest change first.
    parts: Vec<Part>,
}

#[derive(Debug, PartialEq, Serialize)]
struct Part {
    name: String,
    before: u64,
    after: u64,
    value: f64,
}

/// Where goods belong in the overview.
fn group(name: &str) -> &'static str {
    let bases = english().items_by_ref("ITEM", name);
    let Some(base) = bases.iter().find(|b| b.trade_tag.is_some()) else { return "currency" };
    match base.craftable.as_ref().map_or("", |c| c.category.as_str()) {
        "SoulCore" => "rune",
        "Omen" => "omen",
        "UncutSkillGem" => "gem",
        "MapFragment" | "QuestItem" | "PinnacleKey" | "VaultKey" | "Breachstone" | "ExpeditionLogbook" => "fragment",
        _ if base.tags.iter().any(|tag| tag == "essence") => "essence",
        _ => "currency",
    }
}

const GROUPS: [&str; 6] = ["currency", "essence", "rune", "omen", "gem", "fragment"];

fn count_of(stacks: &[Stack]) -> u64 {
    stacks.iter().map(|s| u64::from(s.count)).sum()
}

impl League {
    /// What there is now, or `None` without the prices of the exchange. Then only the Exalted Orbs would count.
    fn now(&self, price: impl Fn(&str) -> Option<f64>, others: Others, time: u64) -> Option<Snapshot> {
        price("Divine Orb")?;
        let one = |(name, stacks): (&String, &Vec<Stack>)| Some((name.clone(), (count_of(stacks), price(name)?)));
        let held: BTreeMap<_, _> = self.held.iter().filter_map(one).collect();
        let currency = held.values().map(|(count, price)| *count as f64 * price).sum();
        Some(Snapshot { time, currency, items: others.items, tabs: others.tabs.unwrap_or(0.0), held })
    }

    /// The step that tells what there was at a time, at most `slack` seconds before it.
    fn at(&self, time: u64, slack: u64) -> Option<&Snapshot> {
        self.history.iter().rev().find(|s| s.time <= time).filter(|s| time - s.time <= slack)
    }

    fn tidy(&mut self, time: u64) {
        let age = |s: &Snapshot| time.saturating_sub(s.time);
        let days: Vec<u64> = self.history.iter().map(|s| s.time / DAY).collect();
        let mut index = 0;
        self.history.retain(|s| {
            index += 1;
            let is_last_of_day = days.get(index) != Some(&(s.time / DAY));
            age(s) < KEEP && (age(s) < EACH_STEP || is_last_of_day)
        });
        for old in self.history.iter_mut().filter(|s| age(s) > DETAILS) {
            old.held.clear();
        }
        self.held.retain(|_, stacks| stacks.iter().any(|s| s.count > 0 || time.saturating_sub(s.time) < DETAILS));
    }
}

fn change(before: &Snapshot, now: &Snapshot) -> Option<Change> {
    let both: Vec<_> = before.held.iter().filter_map(|(name, old)| Some((name, *old, *now.held.get(name)?))).collect();
    if both.is_empty() {
        return None;
    }
    let market = both.iter().map(|(_, old, new)| old.0 as f64 * (new.1 - old.1)).sum();
    let part = |(name, old, new): &(&String, (u64, f64), (u64, f64))| {
        Part { name: (*name).clone(), before: old.0, after: new.0, value: new.0 as f64 * new.1 - old.0 as f64 * old.1 }
    };
    let mut parts: Vec<Part> = both.iter().map(part).collect();
    let value = parts.iter().map(|p| p.value).sum();
    parts.retain(|p| p.before != p.after || p.value.abs() >= 0.01);
    parts.sort_by(|a, b| b.value.abs().total_cmp(&a.value.abs()));
    Some(Change { since: before.time, value, market, parts })
}

/// Removes these stacks and tells how much they were.
fn take_out(stacks: &mut Vec<Stack>, is_one: impl Fn(&Stack) -> bool) -> u32 {
    let old = stacks.iter().filter(|s| is_one(s)).map(|s| s.count).sum();
    stacks.retain(|s| !is_one(s));
    old
}

/// Where there is more than before, older stacks elsewhere were probably put there.
fn merge(stacks: &mut Vec<Stack>, old: u32, count: u32, time: u64) {
    let mut grown = if old > 0 { count.saturating_sub(old) } else { 0 };
    stacks.retain(|s| {
        let is_merged = s.count <= grown && time.saturating_sub(s.time) > MERGED;
        if is_merged {
            grown -= s.count;
        }
        !is_merged
    });
}

impl Wealth {
    /// The user entered how many of some currencies there are.
    pub fn set(&mut self, league: &str, counts: BTreeMap<String, u32>, time: u64) {
        let held = &mut self.leagues.entry(league.to_owned()).or_default().held;
        for (name, count) in counts {
            if count > 0 || held.contains_key(&name) {
                held.insert(name, vec![Stack { spot: None, count, time }]);
            }
        }
    }

    /// The user looked at a stack in the stash. `pages` are the tabs that are still known. Returns what was there before,
    /// for `restore`.
    pub fn count(&mut self, league: &str, name: &str, spot: Spot, count: u32, pages: &[u64], time: u64) -> Vec<Stack> {
        let stacks = self.leagues.entry(league.to_owned()).or_default().held.entry(name.to_owned()).or_default();
        let before = stacks.clone();
        // The number the user entered was for all of them
        stacks.retain(|s| s.spot.is_some());
        let is_here = |s: &Stack| s.spot.is_some_and(|old| old.is_same(&spot, pages));
        // It still belongs to the tab
        let in_tab = spot.in_tab || stacks.iter().any(|s| is_here(s) && s.spot.is_some_and(|old| old.in_tab));
        let old = take_out(stacks, is_here);
        merge(stacks, old, count, time);
        stacks.push(Stack { spot: Some(Spot { in_tab, ..spot }), count, time });
        before
    }

    /// The user looked at the whole tab for currency, which holds all of these. A count of 0 says that a cell is empty. With
    /// `is_all` the tab has nothing else, so what it had before is gone.
    pub fn take_tab(&mut self, league: &str, counts: &BTreeMap<String, Cells>, is_all: bool, pages: &[u64], time: u64) {
        let held = &mut self.leagues.entry(league.to_owned()).or_default().held;
        let of_tab = |s: &Stack| s.spot.is_some_and(|spot| spot.is_single || spot.in_tab);
        for (name, stacks) in held.iter_mut().filter(|(name, _)| is_all && !counts.contains_key(*name)) {
            let spot = stacks.iter().filter(|s| of_tab(s)).find_map(|s| s.spot);
            if take_out(stacks, of_tab) > 0 {
                log::debug!("no {name} left in the tab for currency");
                stacks.push(Stack { spot, count: 0, time });
            }
        }
        for (name, cells) in counts {
            let count: u32 = cells.iter().map(|(_, count)| count).sum();
            if count == 0 && held.get(name).is_none_or(|stacks| count_of(stacks) == 0) {
                continue;
            }
            let stacks = held.entry(name.clone()).or_default();
            // The number the user entered was for all of them
            stacks.retain(|s| s.spot.is_some());
            let old = take_out(stacks, |s| of_tab(s) || s.spot.is_some_and(|old| cells.iter().any(|(spot, _)| old.is_same(spot, pages))));
            merge(stacks, old, count, time);
            let filled = cells.iter().filter(|(_, cell)| *cell > 0 || count == 0).take(if count == 0 { 1 } else { cells.len() });
            stacks.extend(filled.map(|(spot, count)| Stack { spot: Some(*spot), count: *count, time }));
        }
    }

    /// The items without those that count here already: a stack with a price is for sale and never counts here, but one
    /// without can be the one with the same number that the user checked, or a part of the number they entered.
    pub fn uncounted<'a>(&self, league: &str, items: &'a [StashItem]) -> Vec<&'a StashItem> {
        let none = BTreeMap::new();
        let held = self.leagues.get(league).map_or(&none, |l| &l.held);
        let mut used: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
        let is_new = |item: &&'a StashItem| {
            let Some(name) = item.goods.as_deref().filter(|_| item.asked.is_none()) else { return true };
            let Some(stacks) = held.get(name) else { return true };
            if stacks.iter().any(|s| s.spot.is_none() && s.count > 0) {
                return false;
            }
            let left = used.entry(name).or_insert_with(|| stacks.iter().map(|s| s.count).collect());
            left.iter().position(|count| *count == item.count).map(|at| left.swap_remove(at)).is_none()
        };
        items.iter().filter(is_new).collect()
    }

    /// Takes the last count back.
    pub fn restore(&mut self, league: &str, name: &str, before: Vec<Stack>) {
        let held = &mut self.leagues.entry(league.to_owned()).or_default().held;
        if before.is_empty() {
            held.remove(name);
        } else {
            held.insert(name.to_owned(), before);
        }
    }

    /// Notes what there is for the history. Returns whether that is new. `session` is when the session began, or 0.
    pub fn note(&mut self, league: &str, price: impl Fn(&str) -> Option<f64>, others: Others, session: u64, time: u64) -> bool {
        let league = self.leagues.entry(league.to_owned()).or_default();
        let Some(mut now) = league.now(price, others, time) else { return false };
        match league.history.last_mut() {
            None if now.total() <= 0.0 => return false,
            Some(last) => {
                let is_counted = now.held.iter().map(|(n, h)| (n, h.0)).ne(last.held.iter().map(|(n, h)| (n, h.0)));
                let is_moved = (now.total() - last.total()).abs() > last.total().abs() * SMALL;
                let age = time.saturating_sub(last.time);
                if !is_counted && !is_moved && age < HOUR {
                    return false;
                }
                // What there was at the start of the session has to stay
                if age < ONE_GO && !(last.time..time).contains(&session) {
                    now.time = last.time;
                    *last = now;
                    return true;
                }
            }
            None => {}
        }
        league.history.push(now);
        league.tidy(time);
        true
    }

    /// What there was besides the counted currency at the last step of the history.
    pub fn last_others(&self, league: &str) -> Others {
        let last = self.leagues.get(league).and_then(|l| l.history.last());
        last.map_or_else(Others::default, |s| Others { items: s.items, tabs: Some(s.tabs).filter(|t| *t > 0.0) })
    }

    /// `price` tells what one piece is worth, by its English name. `session` is when the session began, or 0.
    pub fn view<'a>(&'a self, name: &'a str, price: impl Fn(&str) -> Option<f64>, others: Others, session: u64, time: u64) -> WealthView<'a> {
        let empty = WealthView {
            league: name,
            total: None,
            currency: 0.0,
            items: others.items,
            tabs: others.tabs,
            day: None,
            week: None,
            session: None,
            history: Vec::new(),
            groups: Vec::new(),
            held: Vec::new(),
            checked: Vec::new(),
        };
        let none = League::default();
        let now = self.leagues.get(name).unwrap_or(&none).now(&price, others, time);
        let total = now.as_ref().map(Snapshot::total);
        let Some(league) = self.leagues.get(name) else { return WealthView { total, ..empty } };
        let mut held: Vec<Held> = league
            .held
            .iter()
            .filter(|(_, stacks)| count_of(stacks) > 0)
            .map(|(name, stacks)| {
                let (count, price) = (count_of(stacks), price(name));
                let time = stacks.iter().map(|s| s.time).min().unwrap_or(0);
                Held { name, count, stacks: stacks.len(), time, group: group(name), price, value: price.map(|p| p * count as f64) }
            })
            .collect();
        held.sort_by(|a, b| b.value.unwrap_or(-1.0).total_cmp(&a.value.unwrap_or(-1.0)));
        let sum = |group: &str| held.iter().filter(|h| h.group == group).filter_map(|h| h.value).sum::<f64>();
        let own = GROUPS.map(|group| (group, sum(group)));
        let groups = own.into_iter().chain([("items", others.items), ("tabs", others.tabs.unwrap_or(0.0))]);
        let since = |before: Option<&Snapshot>| change(before?, now.as_ref()?);
        let first = || league.history.iter().find(|s| s.time >= session);
        WealthView {
            total,
            currency: now.as_ref().map_or(0.0, |n| n.currency),
            day: since(league.at(time.saturating_sub(DAY), DAY / 2)),
            week: since(league.at(time.saturating_sub(7 * DAY), 2 * DAY)),
            session: since((session > 0).then(|| league.at(session, DAY / 2).or_else(first)).flatten()),
            history: league.history.iter().map(|s| (s.time, s.total())).chain(total.map(|t| (time, t))).collect(),
            groups: groups.filter(|(_, value)| *value > 0.0).collect(),
            held,
            ..empty
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn price(name: &str) -> Option<f64> {
        match name {
            "Exalted Orb" => Some(1.0),
            "Divine Orb" => Some(300.0),
            "Chaos Orb" => Some(10.0),
            _ => None,
        }
    }

    fn counts(all: &[(&str, u32)]) -> BTreeMap<String, u32> {
        all.iter().map(|(name, count)| ((*name).to_owned(), *count)).collect()
    }

    fn held(wealth: &Wealth) -> Vec<(String, u64, usize)> {
        let view = wealth.view("Standard", price, Others::default(), 0, NOW);
        view.held.iter().map(|h| (h.name.to_owned(), h.count, h.stacks)).collect()
    }

    /// The cursor in a normal tab, whose cells are as large as in the game.
    fn cursor(x: f64, y: f64) -> Spot {
        const CELL: f64 = 0.0486;
        Spot { x, y, is_exact: false, cell: ((x / CELL) as i32, (y / CELL) as i32), page: None, is_single: false, in_tab: false }
    }

    fn check(wealth: &mut Wealth, spot: Spot, count: u32, time: u64) -> Vec<Stack> {
        wealth.count("Standard", "Chaos Orb", spot, count, &[1, 2], time)
    }

    fn chaos(wealth: &Wealth) -> (u64, usize) {
        held(wealth).first().map_or((0, 0), |h| (h.1, h.2))
    }

    #[test]
    fn counts_each_stack_once() {
        let mut wealth = Wealth::default();
        wealth.set("Standard", counts(&[("Chaos Orb", 99)]), NOW);
        check(&mut wealth, cursor(0.30, 0.20), 20, NOW);
        assert_eq!(chaos(&wealth), (20, 1), "the stack replaces the entered number");
        check(&mut wealth, cursor(0.31, 0.2), 25, NOW + 5);
        assert_eq!(chaos(&wealth), (25, 1), "another part of the same cell");
        let before = check(&mut wealth, cursor(0.5, 0.2), 3, NOW + 9);
        assert_eq!(chaos(&wealth), (28, 2));
        wealth.restore("Standard", "Chaos Orb", before);
        assert_eq!(chaos(&wealth), (25, 1), "taken back");
        check(&mut wealth, cursor(0.5, 0.2), 3, NOW + 9);
        // The large one grew by the small one, which is no longer at its place
        check(&mut wealth, cursor(0.30, 0.20), 28, NOW + 10 + MERGED);
        assert_eq!(chaos(&wealth), (28, 1));
        // A few more somewhere else say nothing about the large stack
        check(&mut wealth, cursor(0.7, 0.2), 2, NOW + 5 * DAY);
        assert_eq!(chaos(&wealth), (30, 2));
        wealth.set("Standard", counts(&[("Chaos Orb", 0), ("Divine Orb", 0)]), NOW);
        assert!(held(&wealth).is_empty());
    }

    #[test]
    fn counts_free_cells_of_the_tab_once() {
        let cell = |x: f64, is_single: bool| Spot { is_exact: true, is_single, in_tab: true, ..cursor(x, 0.7) };
        let tab = |all: &[(f64, u32)]| BTreeMap::from([("Chaos Orb".to_owned(), all.iter().enumerate().map(|(i, (x, count))| (cell(*x, i == 0), *count)).collect::<Cells>())]);
        let two = tab(&[(0.1, 5), (0.2, 5)]);
        // Both checked before
        let mut wealth = Wealth::default();
        check(&mut wealth, cursor(0.1, 0.7), 5, NOW);
        check(&mut wealth, cursor(0.2, 0.7), 5, NOW);
        for time in [NOW, NOW + 4 * MERGED] {
            wealth.take_tab("Standard", &two, true, &[], time);
            assert_eq!(chaos(&wealth), (10, 2));
        }
        // Each checked again after the tab
        check(&mut wealth, cursor(0.2, 0.7), 5, NOW + 4 * MERGED);
        check(&mut wealth, cursor(0.1, 0.7), 3, NOW + 4 * MERGED);
        assert_eq!(chaos(&wealth), (8, 2));
        // All used up, also what was checked since
        wealth.take_tab("Standard", &BTreeMap::new(), true, &[], NOW + 5 * MERGED);
        assert_eq!(chaos(&wealth).0, 0);
    }

    #[test]
    fn takes_over_a_whole_tab() {
        let mut wealth = Wealth::default();
        let tab = |x: f64| Spot { is_exact: true, is_single: true, in_tab: true, ..cursor(x, 0.2) };
        let counts = |all: &[(&str, f64, u32)]| all.iter().map(|(name, x, count)| ((*name).to_owned(), vec![(tab(*x), *count)])).collect::<BTreeMap<_, _>>();
        let held = |wealth: &Wealth| -> Vec<(String, u64)> { wealth.leagues["Standard"].held.iter().map(|(name, stacks)| (name.clone(), count_of(stacks))).collect() };
        let list = |all: &[(&str, u64)]| all.iter().map(|(name, count)| ((*name).to_owned(), *count)).collect::<Vec<_>>();
        // One in the inventory, one that was checked in this tab, and an entered number
        check(&mut wealth, cursor(0.8, 0.6), 4, NOW);
        check(&mut wealth, cursor(0.1, 0.2), 18, NOW);
        wealth.set("Standard", BTreeMap::from([("Regal Orb".to_owned(), 9)]), NOW);
        wealth.take_tab("Standard", &counts(&[("Chaos Orb", 0.1, 20), ("Regal Orb", 0.2, 45), ("Vaal Orb", 0.3, 0), ("Owl Idol", 0.4, 1)]), true, &[], NOW);
        assert_eq!(held(&wealth), list(&[("Chaos Orb", 24), ("Owl Idol", 1), ("Regal Orb", 45)]));
        // The same again changes nothing
        wealth.take_tab("Standard", &counts(&[("Chaos Orb", 0.1, 20), ("Regal Orb", 0.2, 45), ("Owl Idol", 0.4, 1)]), true, &[], NOW + 2 * MERGED);
        assert_eq!(held(&wealth), list(&[("Chaos Orb", 24), ("Owl Idol", 1), ("Regal Orb", 45)]));
        // Something could not be read, which can be the idol
        wealth.take_tab("Standard", &counts(&[("Chaos Orb", 0.1, 0), ("Regal Orb", 0.2, 46)]), false, &[], NOW + 2 * MERGED);
        assert_eq!(held(&wealth), list(&[("Chaos Orb", 4), ("Owl Idol", 1), ("Regal Orb", 46)]));
        wealth.take_tab("Standard", &counts(&[("Regal Orb", 0.2, 46)]), true, &[], NOW + 2 * MERGED);
        assert_eq!(held(&wealth), list(&[("Chaos Orb", 4), ("Owl Idol", 0), ("Regal Orb", 46)]));
    }

    #[test]
    fn keeps_full_stacks_side_by_side() {
        let mut wealth = Wealth::default();
        for n in 0..5 {
            check(&mut wealth, cursor(0.02 + 0.0486 * f64::from(n), 0.2), 20, NOW);
        }
        assert_eq!(chaos(&wealth), (100, 5));
        check(&mut wealth, cursor(0.02, 0.2), 20, NOW + 2 * MERGED);
        assert_eq!(chaos(&wealth), (100, 5), "looking again changes nothing");
        // Two corners of one cell
        check(&mut wealth, cursor(0.002, 0.196), 20, NOW + 2 * MERGED);
        check(&mut wealth, cursor(0.047, 0.241), 20, NOW + 2 * MERGED);
        assert_eq!(chaos(&wealth), (100, 5));
    }

    #[test]
    fn counts_no_stack_of_a_public_tab_twice() {
        let mut wealth = Wealth::default();
        check(&mut wealth, cursor(0.3, 0.2), 20, NOW);
        let asked = || Some(devisio_core::stash::Asked { amount: 1.0, currency: "divine".into() });
        let stack = |count: u32, asked| StashItem { goods: Some("Chaos Orb".into()), count, asked, ..StashItem::default() };
        let items = [stack(20, None), stack(20, None), stack(20, asked()), stack(7, None), StashItem::default()];
        let counts = |wealth: &Wealth, league| wealth.uncounted(league, &items).iter().map(|i| i.count).collect::<Vec<_>>();
        assert_eq!(counts(&wealth, "Standard"), [20, 20, 7, 0], "one of them is the checked one");
        assert_eq!(counts(&wealth, "Hardcore").len(), 5);
        wealth.set("Standard", counts_of_chaos(50), NOW);
        assert_eq!(counts(&wealth, "Standard"), [20, 0], "the entered number was for all");
    }

    fn counts_of_chaos(count: u32) -> BTreeMap<String, u32> {
        BTreeMap::from([("Chaos Orb".to_owned(), count)])
    }

    #[test]
    fn a_picture_tells_small_cells_and_tabs_apart() {
        let mut wealth = Wealth::default();
        let exact = |x: f64, page: u64| Spot { is_exact: true, page: Some(page), ..cursor(x, 0.2) };
        check(&mut wealth, exact(0.20, 1), 20, NOW);
        check(&mut wealth, exact(0.2243, 1), 20, NOW);
        check(&mut wealth, exact(0.20, 2), 20, NOW);
        check(&mut wealth, exact(0.20, 2), 20, NOW);
        assert_eq!(chaos(&wealth), (60, 3));
        // The tabs of the last start have other numbers, so the place alone counts
        wealth.set("Standard", counts(&[("Chaos Orb", 0)]), NOW);
        check(&mut wealth, exact(0.20, 77), 20, NOW);
        check(&mut wealth, exact(0.20, 1), 20, NOW);
        assert_eq!(chaos(&wealth), (20, 1));
        // The tab for currency has one place for each
        let single = |x: f64| Spot { is_single: true, ..cursor(x, 0.6) };
        check(&mut wealth, single(0.10), 600, NOW);
        check(&mut wealth, single(0.16), 650, NOW);
        assert_eq!(chaos(&wealth), (670, 2));
    }

    #[test]
    fn changing_all_of_one_currency_is_no_gain() {
        let mut wealth = Wealth::default();
        wealth.set("Standard", counts(&[("Exalted Orb", 3000), ("Divine Orb", 2)]), NOW);
        wealth.note("Standard", price, Others::default(), 0, NOW);
        wealth.set("Standard", counts(&[("Exalted Orb", 0), ("Divine Orb", 12)]), NOW + DAY);
        let view = wealth.view("Standard", price, Others::default(), 0, NOW + DAY);
        assert_eq!((view.total, view.day.unwrap().value, view.held.len()), (Some(3600.0), 0.0, 1));
        for day in 2..12 {
            wealth.note("Standard", price, Others::default(), 0, NOW + day * DAY);
        }
        assert!(!wealth.leagues["Standard"].held.contains_key("Exalted Orb"), "after a while nobody asks for it");
    }

    #[test]
    fn keeps_what_there_was_at_the_start_of_the_session() {
        let mut wealth = Wealth::default();
        wealth.set("Standard", counts(&[("Divine Orb", 2)]), NOW);
        wealth.note("Standard", price, Others::default(), 0, NOW);
        let session = NOW + 60;
        wealth.set("Standard", counts(&[("Divine Orb", 5)]), NOW + 540);
        wealth.note("Standard", price, Others::default(), session, NOW + 540);
        assert_eq!(wealth.view("Standard", price, Others::default(), session, NOW + 540).session.unwrap().value, 900.0);
    }

    #[test]
    fn keeps_leagues_apart() {
        let mut wealth = Wealth::default();
        wealth.set("Standard", counts(&[("Divine Orb", 2)]), NOW);
        wealth.set("Hardcore", counts(&[("Divine Orb", 1), ("Chaos Orb", 5)]), NOW);
        let total = |league| wealth.view(league, price, Others { items: 50.0, tabs: Some(7.0) }, 0, NOW).total;
        assert_eq!((total("Standard"), total("Hardcore"), total("New")), (Some(657.0), Some(407.0), Some(57.0)));
    }

    #[test]
    fn sorts_into_groups() {
        assert_eq!(group("Divine Orb"), "currency");
        assert_eq!(group("Adept Rune"), "rune");
        assert_eq!(group("Omen of Abyssal Echoes"), "omen");
        assert_eq!(group("Breachstone"), "fragment");
        assert_eq!(group("Uncut Skill Gem (Level 1)"), "gem");
        let essence = english().goods().find(|b| b.tags.iter().any(|t| t == "essence")).unwrap();
        assert_eq!(group(&essence.ref_name), "essence");
        let mut wealth = Wealth::default();
        wealth.set("Standard", counts(&[("Exalted Orb", 5), ("Adept Rune", 3)]), NOW);
        let view = wealth.view("Standard", price, Others { items: 0.0, tabs: Some(4.0) }, 0, NOW);
        assert_eq!(view.groups, [("currency", 5.0), ("tabs", 4.0)]);
        assert_eq!((view.held[0].name, view.held[1].value), ("Exalted Orb", None), "what has no price comes last");
    }

    #[test]
    fn a_change_is_only_what_was_known_before() {
        let mut wealth = Wealth::default();
        wealth.set("Standard", counts(&[("Divine Orb", 2)]), NOW);
        assert!(wealth.note("Standard", price, Others::default(), 0, NOW));
        // Other prices, one more orb, and a currency that was never counted before
        wealth.set("Standard", counts(&[("Divine Orb", 3), ("Chaos Orb", 1000)]), NOW + DAY);
        let later = |name: &str| if name == "Divine Orb" { Some(310.0) } else { price(name) };
        let view = wealth.view("Standard", later, Others { items: 5000.0, tabs: None }, NOW + 60, NOW + DAY);
        let expected = || Change { since: NOW, value: 330.0, market: 20.0, parts: vec![Part { name: "Divine Orb".into(), before: 2, after: 3, value: 330.0 }] };
        assert_eq!((view.day, view.session.as_ref(), view.week), (Some(expected()), Some(&expected()), None));
        assert_eq!(view.history, [(NOW, 600.0), (NOW + DAY, 15930.0)]);
        // What is from long ago says nothing about one day
        assert_eq!(wealth.view("Standard", price, Others::default(), 0, NOW + 3 * DAY).day, None);
    }

    #[test]
    fn notes_one_step_for_one_go() {
        let mut wealth = Wealth::default();
        assert!(!wealth.note("Standard", price, Others::default(), 0, NOW), "there is nothing yet");
        wealth.set("Standard", counts(&[("Exalted Orb", 100)]), NOW);
        assert!(!wealth.note("Standard", |n| (n == "Exalted Orb").then_some(1.0), Others::default(), 0, NOW), "without prices");
        assert!(wealth.note("Standard", price, Others::default(), 0, NOW));
        assert!(!wealth.note("Standard", price, Others::default(), 0, NOW + 30), "nothing is new");
        wealth.set("Standard", counts(&[("Divine Orb", 1)]), NOW + 60);
        assert!(wealth.note("Standard", price, Others::default(), 0, NOW + 60));
        let history = |w: &Wealth| w.leagues["Standard"].history.iter().map(|s| (s.time - NOW, s.total())).collect::<Vec<_>>();
        assert_eq!(history(&wealth), [(0, 400.0)]);
        assert!(wealth.note("Standard", price, Others::default(), 0, NOW + 60 + HOUR), "once an hour");
        assert_eq!(history(&wealth), [(0, 400.0), (60 + HOUR, 400.0)]);
    }

    #[test]
    fn the_history_stays_small() {
        let mut wealth = Wealth::default();
        wealth.set("Standard", counts(&[("Exalted Orb", 100)]), NOW);
        for hour in 0..24 * 400 {
            wealth.note("Standard", price, Others::default(), 0, NOW + hour * HOUR);
        }
        let history = &wealth.leagues["Standard"].history;
        assert!((360..430).contains(&history.len()), "{}", history.len());
        assert!(history.windows(2).all(|w| w[1].time - w[0].time <= DAY + HOUR));
        assert!(history[0].held.is_empty() && !history.last().unwrap().held.is_empty());
        assert!(wealth.view("Standard", price, Others::default(), 0, NOW + 400 * DAY).week.is_some());
    }
}
