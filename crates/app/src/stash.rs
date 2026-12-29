//! The prices of the items in the user's public stash tabs: what is known, what comes next, and how it is shown.
//! The engine does the work, one job at a time.

use crate::engine::value_of;
use crate::journal::now;
use devisio_core::estimate::Reliability;
use devisio_core::exchange::Exchange;
use devisio_core::grid::Grid;
use devisio_core::pricing::{price_in, Price};
use devisio_core::stash::{goods_worth, urgency, Found, NotShown, Shown, StashItem, Worth};
use devisio_core::store::Store;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const FILE: &str = "stash.json";
/// The time between two searches, so that a full tab does not use up what the site allows.
const SEARCH_EVERY: Duration = Duration::from_secs(15);
/// The stash is read again by itself at most this often.
const READ_EVERY: u64 = 10 * 60;
/// After a search of the user, who may want another one soon.
const AFTER_USER: Duration = Duration::from_secs(30);
/// After a problem with the site, unless that says how long.
const AFTER_PROBLEM: Duration = Duration::from_secs(10 * 60);
/// A price that is older gets a new search.
const PRICE_AGE: u64 = 24 * 3600;

/// The result of a search. Without a worth there was too little to compare with.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Priced {
    at: u64,
    worth: Option<Worth>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    league: String,
    account: String,
    read_at: u64,
    total: usize,
    items: Vec<StashItem>,
    /// By the text of the item, so that equal items need one search.
    prices: HashMap<String, Priced>,
}

#[derive(Debug, PartialEq)]
pub enum Job {
    Read,
    /// The text of the item.
    Price(String),
}

pub struct Stash {
    known: Known,
    /// What the engine works on now.
    pub busy: Option<Job>,
    next_job: Instant,
    /// The user or the game asked for a new look at the tabs.
    wants_read: bool,
    /// The job is for the league or account before.
    is_late: bool,
    problem: Option<(&'static str, String)>,
    /// The tab that is marked in the game.
    pub shown: Option<Shown>,
}

#[derive(Debug, Serialize)]
pub struct StashView {
    ready: bool,
    reading: bool,
    read_at: u64,
    /// How many items the site has. Not all of them may be loaded.
    total: usize,
    done: usize,
    problem: Option<&'static str>,
    detail: String,
    /// In Exalted Orbs.
    sum: f64,
    /// The worth of a Divine Orb.
    divine: Option<f64>,
    items: Vec<ItemPrice>,
}

#[derive(Debug, Serialize)]
struct ItemPrice {
    tab: String,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    name: String,
    /// The English name, for goods of the exchange.
    goods: Option<String>,
    rarity: String,
    count: u32,
    /// `priced`, `waiting`, `pricing`, `none` without enough to compare with, or `unreadable`.
    state: &'static str,
    /// For the whole stack.
    price: Option<Price>,
    quick: Option<Price>,
    high: Option<Price>,
    reliability: Option<String>,
    asked: Option<Price>,
}

/// Where the marks are drawn, or why there are none.
#[derive(Debug, Serialize)]
pub struct MarksView {
    pub tab: Option<String>,
    pub grid: Option<Grid>,
    /// Cells on each side.
    pub side: u32,
    /// The width of the game divided by its height.
    pub aspect: f64,
    pub note: Option<&'static str>,
}

impl Stash {
    pub fn load(store: &Store) -> Self {
        Self {
            known: store.load(FILE),
            busy: None,
            next_job: Instant::now(),
            wants_read: false,
            is_late: false,
            problem: None,
            shown: None,
        }
    }

    pub fn save(&self, store: &Store) {
        if let Err(e) = store.save(FILE, &self.known) {
            log::warn!("cannot store the prices of the stash: {e}");
        }
    }

    pub fn league(&self) -> &str {
        &self.known.league
    }

    /// When the tabs were read, or 0.
    pub fn read_at(&self) -> u64 {
        self.known.read_at
    }

    pub fn items(&self) -> &[StashItem] {
        &self.known.items
    }

    pub fn belongs_to(&self, account: &str) -> bool {
        !account.is_empty() && self.known.account == account
    }

    /// Forgets what belongs to another account or league.
    pub fn belong_to(&mut self, league: &str, account: &str) {
        if (self.known.league.as_str(), self.known.account.as_str()) != (league, account) {
            self.known = Known { league: league.into(), account: account.into(), ..Known::default() };
            (self.shown, self.problem, self.wants_read) = (None, None, true);
            self.next_job = Instant::now();
            self.is_late = self.busy.is_some();
        }
    }

    /// Whether the answer that came is for the league or account before.
    pub fn drops_late(&mut self) -> bool {
        let is_late = std::mem::take(&mut self.is_late);
        if is_late {
            self.busy = None;
        }
        is_late
    }

    pub fn refresh(&mut self) {
        (self.wants_read, self.problem) = (true, None);
        self.next_job = Instant::now();
    }

    /// The user came to a place with a stash, or looks at it.
    pub fn visit(&mut self) {
        self.wants_read |= now().saturating_sub(self.known.read_at) >= READ_EVERY;
    }

    /// The user searches, so everything else waits.
    pub fn make_room(&mut self) {
        self.next_job = self.next_job.max(Instant::now() + AFTER_USER);
    }

    fn is_priced(&self, text: &str) -> bool {
        self.known.prices.get(text).is_some_and(|p| now().saturating_sub(p.at) < PRICE_AGE)
    }

    /// The items that still need a search, those of the tab the user looks at first.
    fn waiting(&self) -> impl Iterator<Item = &StashItem> {
        self.known.items.iter().filter(|i| i.goods.is_none() && !i.text.is_empty() && !self.is_priced(&i.text))
    }

    /// What to do now.
    pub fn next(&self, searches: bool) -> Option<Job> {
        if self.busy.is_some() || Instant::now() < self.next_job {
            return None;
        }
        if self.wants_read {
            return Some(Job::Read);
        }
        let shown = self.shown.as_ref().map(|s| s.tab.as_str());
        let first = self.waiting().filter(|_| searches).min_by_key(|i| (Some(i.tab.as_str()) != shown, urgency(i)));
        first.map(|item| Job::Price(item.text.clone()))
    }

    /// How long nothing is to do, when something is to do at all.
    pub fn wait(&self, searches: bool) -> Option<Duration> {
        let has_work = self.wants_read || (searches && self.waiting().next().is_some());
        (self.busy.is_none() && has_work).then(|| self.next_job.saturating_duration_since(Instant::now()))
    }

    pub fn failed(&mut self, problem: &'static str, detail: String, pause: Option<Duration>) {
        self.busy = None;
        self.problem = Some((problem, detail));
        self.next_job = Instant::now() + pause.unwrap_or(AFTER_PROBLEM);
    }

    pub fn was_read(&mut self, found: Found) {
        (self.busy, self.problem, self.wants_read) = (None, None, false);
        let total = found.total;
        self.known.items = found.merged(std::mem::take(&mut self.known.items));
        (self.known.total, self.known.read_at) = (total.max(self.known.items.len()), now());
        let texts: HashSet<&str> = self.known.items.iter().map(|i| i.text.as_str()).collect();
        // Old prices stay a while, since an item can come back
        self.known.prices.retain(|text, price| texts.contains(text.as_str()) || now().saturating_sub(price.at) < PRICE_AGE);
        self.next_job = self.next_job.max(Instant::now() + Duration::from_secs(1));
    }

    pub fn was_priced(&mut self, text: String, worth: Option<Worth>) {
        (self.busy, self.problem) = (None, None);
        self.known.prices.insert(text, Priced { at: now(), worth });
        self.next_job = self.next_job.max(Instant::now() + SEARCH_EVERY);
    }

    /// What some items are worth, in Exalted Orbs. Those without a price yet do not count.
    pub fn worth_of<'a>(&self, items: impl IntoIterator<Item = &'a StashItem>, exchange: &Exchange, is_current: bool) -> f64 {
        let worth = |item: &StashItem| match &item.goods {
            Some(name) => goods_of(exchange, is_current, name),
            None => self.known.prices.get(&item.text)?.worth.clone(),
        };
        items.into_iter().filter_map(|item| Some(worth(item)?.fair * f64::from(item.count))).sum()
    }

    /// The prices of goods come from the exchange, but only current ones count. Its rates are good for longer.
    pub fn view_by(&self, exchange: &Exchange, is_current: bool, local_name: impl Fn(&str) -> String) -> StashView {
        let goods = |name: &str| goods_of(exchange, is_current, name);
        let rates = exchange.rates();
        let rate = |currency: &str| if currency == "exalted" { Some(1.0) } else { rates.get(currency).copied() };
        let divine = value_of(exchange, "Divine Orb");
        self.view(goods, local_name, rate, |amount| price_in(amount, divine))
    }

    /// `goods` tells the worth of one piece from the exchange, `local_name` its name in the language of the user, and `price` writes an amount of Exalted Orbs.
    pub fn view(
        &self,
        goods: impl Fn(&str) -> Option<Worth>,
        local_name: impl Fn(&str) -> String,
        rate: impl Fn(&str) -> Option<f64>,
        price: impl Fn(f64) -> Price,
    ) -> StashView {
        let (mut done, mut sum) = (0, 0.0);
        let items = self.known.items.iter().map(|item| {
            let found = match &item.goods {
                Some(name) => goods(name).map(Some),
                None => self.known.prices.get(&item.text).map(|p| p.worth.clone()),
            };
            let state = match (&found, &self.busy) {
                _ if item.text.is_empty() => "unreadable",
                (Some(Some(_)), _) => "priced",
                (Some(None), _) => "none",
                // The exchange does not trade every kind
                _ if item.goods.is_some() => "none",
                (None, Some(Job::Price(text))) if *text == item.text => "pricing",
                _ => "waiting",
            };
            done += usize::from(!matches!(state, "waiting" | "pricing"));
            let worth = found.flatten();
            let count = f64::from(item.count);
            sum += worth.as_ref().map_or(0.0, |w| w.fair * count);
            let of = |amount: Option<f64>| amount.map(|a| price(a * count));
            ItemPrice {
                tab: item.tab.clone(),
                x: item.cells.x,
                y: item.cells.y,
                w: item.cells.w,
                h: item.cells.h,
                name: item.goods.as_deref().map_or_else(|| item.name.clone(), &local_name),
                goods: item.goods.clone(),
                rarity: item.rarity.clone(),
                count: item.count,
                state,
                price: of(worth.as_ref().map(|w| w.fair)),
                quick: of(worth.as_ref().map(|w| w.quick)),
                high: of(worth.as_ref().map(|w| w.high)),
                reliability: worth.map(|w| w.reliability),
                asked: item.asked.as_ref().and_then(|a| Some(price(a.amount * rate(&a.currency)?))),
            }
        });
        let items = items.collect();
        StashView {
            ready: !self.known.account.is_empty(),
            reading: self.busy == Some(Job::Read),
            read_at: self.known.read_at,
            total: self.known.total,
            done,
            problem: self.problem.as_ref().map(|p| p.0),
            detail: self.problem.as_ref().map(|p| p.1.clone()).unwrap_or_default(),
            sum,
            divine: rate("divine"),
            items,
        }
    }

    pub fn marks(&self, aspect: f64, problem: Option<NotShown>) -> MarksView {
        let note = match (&self.shown, problem) {
            (Some(shown), _) => shown.is_old.then_some("marks_old"),
            (None, Some(NotShown::NoStash)) => Some("marks_no_stash"),
            (None, Some(NotShown::OtherTab)) if self.known.items.is_empty() => Some("marks_empty"),
            (None, Some(NotShown::OtherTab)) => Some("marks_other_tab"),
            (None, None) => None,
        };
        let shown = self.shown.as_ref();
        MarksView {
            tab: shown.map(|s| s.tab.clone()),
            grid: shown.map(|s| s.grid),
            side: shown.map_or(0, |s| s.layout.side()),
            aspect,
            note,
        }
    }
}

/// What one piece of some goods is worth on the exchange.
fn goods_of(exchange: &Exchange, is_current: bool, name: &str) -> Option<Worth> {
    match name {
        "Exalted Orb" => Some(goods_worth(1.0, Reliability::High)),
        _ => exchange.price(name).filter(|_| is_current).map(|t| goods_worth(t.price, t.reliability)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use devisio_core::grid::{Cells, Layout};
    use devisio_core::pricing::price_in;

    fn item(tab: &str, rarity: &str, text: &str) -> StashItem {
        StashItem {
            tab: tab.into(),
            rarity: rarity.into(),
            text: text.into(),
            count: 1,
            cells: Cells { x: 0, y: 0, w: 1, h: 1 },
            ..StashItem::default()
        }
    }

    fn stash() -> Stash {
        let store = Store::new(std::env::temp_dir().join(format!("devisio-no-stash-{}", std::process::id())));
        Stash::load(&store)
    }

    fn worth(fair: f64) -> Option<Worth> {
        Some(Worth { quick: fair * 0.8, fair, high: fair * 1.5, reliability: "high".into(), sellers: 9 })
    }

    #[test]
    fn drops_the_answer_for_another_account() {
        let mut stash = stash();
        stash.belong_to("L", "Me#1");
        stash.busy = stash.next(true);
        assert!(!stash.drops_late());
        stash.belong_to("L", "Other#1");
        assert_eq!(stash.next(true), None);
        assert!(stash.drops_late());
        assert_eq!(stash.next(true), Some(Job::Read));
        assert!(!stash.drops_late());
    }

    #[test]
    fn reads_first_and_then_prices_what_matters() {
        let mut stash = stash();
        assert_eq!(stash.next(true), None);
        stash.belong_to("L", "Me#1");
        assert_eq!(stash.next(true), Some(Job::Read));
        stash.busy = Some(Job::Read);
        assert_eq!((stash.next(true), stash.wait(true)), (None, None));

        let goods = StashItem { goods: Some("Chaos Orb".into()), count: 5, ..item("a", "Currency", "c") };
        let items = vec![goods, item("a", "Magic", "m"), item("a", "Rare", "r"), item("b", "Normal", "n"), item("b", "Rare", "")];
        stash.was_read(Found { total: 5, items, ..Found::default() });
        assert!(stash.wait(true).unwrap() > Duration::ZERO);
        assert_eq!(stash.wait(false), None);
        stash.next_job = Instant::now();
        assert_eq!(stash.next(false), None);
        assert_eq!(stash.next(true), Some(Job::Price("r".into())));
        let grid = Grid { left: 0.0, top: 0.0, cell: 1.0 };
        stash.shown = Some(Shown { tab: "b".into(), layout: Layout::default(), grid, is_old: false });
        assert_eq!(stash.next(true), Some(Job::Price("n".into())));
        stash.was_priced("n".into(), None);
        stash.was_priced("r".into(), worth(3.0));
        assert!(stash.wait(true).unwrap() > Duration::from_secs(14));

        stash.busy = Some(Job::Price("m".into()));
        // Without the exchange the goods have no price
        assert_eq!(stash.worth_of(stash.items(), &Exchange::default(), false), 3.0);
        let view = stash.view(|name| (name == "Chaos Orb").then(|| worth(2.0).unwrap()), str::to_owned, |_| None, |e| price_in(e, None));
        let states: Vec<_> = view.items.iter().map(|i| i.state).collect();
        assert_eq!(states, ["priced", "pricing", "priced", "none", "unreadable"]);
        assert_eq!((view.sum, view.done, view.items[0].price.unwrap().exalted), (13.0, 4, 10.0));
    }

    #[test]
    fn a_partial_reading_does_not_forget_the_other_items() {
        let mut stash = stash();
        stash.belong_to("L", "Me#1");
        let at = |id: &str, x: u32| StashItem { id: id.into(), cells: Cells { x, y: 0, w: 1, h: 1 }, ..item("a", "Rare", id) };
        stash.was_read(Found { total: 3, items: vec![at("1", 0), at("2", 1), at("3", 2)], ..Found::default() });
        stash.was_priced("3".into(), worth(9.0));
        stash.was_read(Found { total: 2, items: vec![at("1", 0)], gone: vec![at("2", 1)], is_partial: true, ..Found::default() });
        let view = stash.view(|_| None, str::to_owned, |_| None, |e| price_in(e, None));
        assert_eq!((view.items.len(), view.total, view.sum), (2, 2, 9.0));
        stash.was_read(Found { total: 1, items: vec![at("1", 0)], ..Found::default() });
        assert_eq!(stash.known.items.len(), 1);
    }

    #[test]
    fn waits_after_problems_and_for_the_user() {
        let mut stash = stash();
        stash.belong_to("L", "Me#1");
        stash.failed("limited", String::new(), Some(Duration::from_secs(100)));
        assert!(stash.next(true).is_none() && stash.wait(true).unwrap() > Duration::from_secs(98));
        stash.refresh();
        assert_eq!(stash.next(true), Some(Job::Read));
        stash.make_room();
        assert!(stash.wait(true).unwrap() > Duration::from_secs(28));
        stash.was_read(Found::default());
        stash.visit();
        assert!(!stash.wants_read, "it was read just now");
        stash.known.read_at = 0;
        stash.visit();
        assert!(stash.wants_read);
        // Another account must not see the prices of the first
        stash.was_priced("x".into(), None);
        stash.belong_to("L", "You#2");
        assert!(stash.known.prices.is_empty());
    }
}
