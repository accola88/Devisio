//! The prices of things in a list, such as the rewards of an Expedition. Goods get theirs from the exchange, the others
//! by one search after the other, slowly enough that the user can still search.

use crate::engine::value_of;
use crate::journal::now;
use devisio_core::exchange::Exchange;
use devisio_core::lookup::Subject;
use devisio_core::pricing::{price_in, reliability_name, Price};
use devisio_core::stash::Worth;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

/// So many searches come soon after each other, so that a list of the usual length is done at once.
const FAST: usize = 6;
const FAST_GAP: Duration = Duration::from_secs(2);
/// The background may send 27 requests in this time, and a search takes up to three.
const WINDOW: Duration = Duration::from_secs(300);
const SLOW_GAP: Duration = Duration::from_secs(45);
/// After a problem with the site, unless that says how long.
const AFTER_PROBLEM: Duration = Duration::from_secs(60);
/// An older price gets a new search when someone asks for it.
const AGE: u64 = 30 * 60;
/// How many things are remembered.
const MOST: usize = 500;

#[derive(Debug, Clone, PartialEq)]
pub enum Thing {
    Named(Subject),
    /// The text of an item that the game copied.
    Copied(String),
}

impl Thing {
    pub fn id(&self) -> String {
        match self {
            Thing::Named(subject) => subject.id(),
            Thing::Copied(text) => {
                let mut hasher = DefaultHasher::new();
                text.hash(&mut hasher);
                format!("TEXT::{:x}", hasher.finish())
            }
        }
    }

    fn goods(&self) -> Option<&str> {
        match self {
            Thing::Named(subject) if subject.is_goods() => Some(&subject.name),
            _ => None,
        }
    }
}

#[derive(Debug)]
struct Quote {
    thing: Thing,
    /// The worth and when it was found. Without a worth there was too little to compare with.
    found: Option<(u64, Option<Worth>)>,
}

/// The price of one piece.
#[derive(Debug, Serialize)]
pub struct QuoteView {
    /// `priced`, `waiting`, `pricing`, or `none` without enough to compare with.
    state: &'static str,
    price: Option<Price>,
    reliability: Option<String>,
    sellers: usize,
    /// Players paid this on the exchange. The others are what sellers ask.
    paid: bool,
}

#[derive(Default)]
pub struct Quotes {
    known: BTreeMap<String, Quote>,
    queue: VecDeque<String>,
    busy: Option<String>,
    /// The search is for the league before.
    is_late: bool,
    /// No search starts before this.
    pause: Option<Instant>,
    searches: VecDeque<Instant>,
    league: String,
}

impl Quotes {
    /// Prices of another league say nothing. Right after the start the league can be unknown.
    pub fn belong_to(&mut self, league: &str) {
        if self.league != league {
            let was_unknown = self.league.is_empty();
            self.league = league.to_owned();
            if was_unknown {
                return;
            }
            self.known.clear();
            self.queue.clear();
            self.is_late = self.busy.is_some();
        }
    }

    /// Asks for prices and returns the ids of what needs a new one. The things of one list come in its order, before older ones.
    pub fn ask(&mut self, things: impl IntoIterator<Item = Thing>) -> Vec<String> {
        let (mut ids, mut asked) = (Vec::new(), Vec::new());
        for thing in things {
            let id = thing.id();
            asked.push(id.clone());
            let quote = self.known.entry(id.clone()).or_insert(Quote { thing, found: None });
            let is_old = quote.found.as_ref().is_none_or(|(at, _)| now().saturating_sub(*at) > AGE);
            if is_old && (self.is_late || self.busy.as_ref() != Some(&id)) && !ids.contains(&id) {
                quote.found = None;
                ids.push(id.clone());
            }
        }
        self.queue.retain(|old| !ids.contains(old));
        ids.iter().rev().for_each(|id| self.queue.push_front(id.clone()));
        if self.known.len() > MOST {
            let (queue, busy) = (&self.queue, &self.busy);
            self.known.retain(|id, _| queue.contains(id) || busy.as_ref() == Some(id) || asked.contains(id));
        }
        ids
    }

    /// Forgets which of these are not searched yet, when the user no longer looks at them.
    pub fn drop_waiting(&mut self, ids: &[String]) {
        let known = &mut self.known;
        self.queue.retain(|id| !ids.contains(id) || known.remove(id).is_none());
    }

    /// Goods whose price the exchange knows need no search.
    fn price_goods(&mut self, exchange: Option<&Exchange>) {
        let known = &self.known;
        self.queue.retain(|id| {
            let goods = known.get(id).and_then(|q| q.thing.goods());
            goods.zip(exchange).and_then(|(name, exchange)| value_of(exchange, name)).is_none()
        });
    }

    /// How long the next search has to wait.
    fn left(&self) -> Duration {
        let recent = self.searches.iter().filter(|at| at.elapsed() < WINDOW).count();
        let gap = if recent < FAST { FAST_GAP } else { SLOW_GAP };
        let next = self.searches.back().map(|last| *last + gap);
        next.max(self.pause).map_or(Duration::ZERO, |at| at.saturating_duration_since(Instant::now()))
    }

    fn is_ready(&self, id: &str, is_loading: bool) -> bool {
        !is_loading || self.known.get(id).is_some_and(|q| q.thing.goods().is_none())
    }

    /// The next thing to search, which then counts as searched. `is_loading` tells that the exchange may still get its
    /// prices, so goods wait.
    pub fn next(&mut self, exchange: Option<&Exchange>, is_loading: bool) -> Option<Thing> {
        self.price_goods(exchange);
        if self.busy.is_some() || !self.left().is_zero() {
            return None;
        }
        let ready = self.queue.iter().position(|id| self.is_ready(id, is_loading))?;
        let id = self.queue.remove(ready)?;
        let thing = self.known.get(&id)?.thing.clone();
        self.busy = Some(id);
        self.searches.push_back(Instant::now());
        if self.searches.len() > 64 {
            self.searches.pop_front();
        }
        Some(thing)
    }

    /// How long nothing is to do, when something is to do at all.
    pub fn wait(&self, is_loading: bool) -> Option<Duration> {
        let can_start = self.queue.iter().any(|id| self.is_ready(id, is_loading));
        (self.busy.is_none() && can_start).then(|| self.left())
    }

    pub fn is_idle(&self) -> bool {
        self.busy.is_none() && self.queue.is_empty()
    }

    /// Ends the search, and tells whether its answer counts.
    fn is_done(&mut self, id: &str) -> bool {
        self.busy.take_if(|busy| busy == id).is_some() && !std::mem::take(&mut self.is_late)
    }

    pub fn was_priced(&mut self, id: &str, worth: Option<Worth>) {
        if self.is_done(id) {
            if let Some(quote) = self.known.get_mut(id) {
                quote.found = Some((now(), worth));
            }
        }
    }

    /// The search did not work, so it comes again after the pause.
    pub fn failed(&mut self, id: &str, pause: Option<Duration>) {
        if self.is_done(id) {
            // Without a wait that the site asked for, the thing itself can be the reason. So the others come first
            if pause.is_some() {
                self.queue.push_front(id.to_owned());
            } else {
                self.queue.push_back(id.to_owned());
            }
            self.pause = Some(Instant::now() + pause.unwrap_or(AFTER_PROBLEM));
        }
    }

    /// Goods get their price from the exchange. `exchange` is `None` without current prices.
    pub fn view(&self, exchange: Option<&Exchange>, divine: Option<f64>) -> HashMap<&str, QuoteView> {
        let view = |(id, quote): (&'_ String, &'_ Quote)| {
            let traded = quote.thing.goods().zip(exchange).and_then(|(name, exchange)| {
                let is_unit = name == "Exalted Orb";
                let reliability = exchange.price(name).map_or("high", |t| reliability_name(t.reliability));
                value_of(exchange, name).map(|price| (price, if is_unit { "high" } else { reliability }, name))
            });
            if let Some((price, reliability, name)) = traded {
                let price = price_in(price, divine.filter(|_| name != "Divine Orb"));
                return QuoteView { state: "priced", price: Some(price), reliability: Some(reliability.into()), sellers: 0, paid: true };
            }
            let (state, worth) = match &quote.found {
                Some((_, Some(worth))) => ("priced", Some(worth)),
                Some((_, None)) => ("none", None),
                None if self.busy.as_ref() == Some(id) => ("pricing", None),
                None => ("waiting", None),
            };
            QuoteView {
                state,
                price: worth.map(|w| price_in(w.fair, divine)),
                reliability: worth.map(|w| w.reliability.clone()),
                sellers: worth.map_or(0, |w| w.sellers),
                paid: false,
            }
        };
        self.known.iter().map(|entry| (entry.0.as_str(), view(entry))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique(name: &str) -> Thing {
        Thing::Named(Subject { space: "UNIQUE".into(), name: name.into(), ..Subject::default() })
    }

    fn goods(name: &str) -> Thing {
        Thing::Named(Subject { space: "ITEM".into(), name: name.into(), ..Subject::default() })
    }

    fn worth(fair: f64) -> Option<Worth> {
        Some(Worth { quick: fair, fair, high: fair, reliability: "medium".into(), sellers: 7 })
    }

    /// As if the last search was long ago.
    fn rest(quotes: &mut Quotes) {
        quotes.searches.clear();
        quotes.pause = None;
    }

    #[test]
    fn keeps_what_is_still_looked_at() {
        let mut quotes = Quotes::default();
        // The prices of a list, and those of a panel in the game
        let list = quotes.ask([unique("A"), unique("B")]);
        let panel = quotes.ask([unique("C"), unique("D")]);
        quotes.drop_waiting(&panel);
        assert_eq!(quotes.queue, list);
        // A list that is asked for again stays, however many things are known
        quotes.next(None, false);
        quotes.was_priced(&list[0], worth(5.0));
        for number in 0..MOST {
            quotes.known.insert(number.to_string(), Quote { thing: unique("old"), found: Some((now(), None)) });
        }
        quotes.ask([unique("A")]);
        assert_eq!(quotes.view(None, None)[list[0].as_str()].state, "priced");
        assert!(quotes.known.len() < MOST);
    }

    #[test]
    fn a_broken_thing_does_not_hold_up_the_others() {
        let mut quotes = Quotes::default();
        let ids = quotes.ask([unique("A"), unique("B")]);
        quotes.next(None, false);
        quotes.failed(&ids[0], None);
        rest(&mut quotes);
        assert_eq!(quotes.next(None, false), Some(unique("B")));
        quotes.failed(&ids[1], Some(Duration::from_secs(5)));
        rest(&mut quotes);
        // The site asked for a wait, so its turn is still the next
        assert_eq!(quotes.next(None, false), Some(unique("B")));
    }

    #[test]
    fn prices_one_thing_after_the_other() {
        let mut quotes = Quotes::default();
        assert!(quotes.is_idle() && quotes.wait(false).is_none());
        let ids = quotes.ask([unique("A"), unique("B"), unique("A")]);
        assert_eq!(quotes.next(None, false), Some(unique("A")));
        assert_eq!(quotes.view(None, None)[ids[0].as_str()].state, "pricing");
        assert_eq!(quotes.next(None, false), None);
        quotes.was_priced(&ids[0], worth(5.0));
        // The gap between two searches
        assert_eq!(quotes.next(None, false), None);
        assert!(quotes.wait(false).unwrap() <= FAST_GAP);
        let view = quotes.view(None, Some(2.0));
        assert_eq!(view[ids[0].as_str()].price.unwrap().divine, Some(2.5));
        assert_eq!(view[ids[1].as_str()].state, "waiting");
        rest(&mut quotes);
        assert_eq!(quotes.next(None, false), Some(unique("B")));
        quotes.was_priced(&unique("B").id(), None);
        assert_eq!(quotes.view(None, None)[unique("B").id().as_str()].state, "none");
        // Known ones need no other search
        assert!(quotes.ask([unique("A"), unique("B")]).is_empty() && quotes.is_idle());
    }

    #[test]
    fn slows_down_after_some_searches() {
        let mut quotes = Quotes::default();
        quotes.searches = std::iter::repeat_n(Instant::now(), FAST).collect();
        quotes.ask([unique("A")]);
        assert!(quotes.wait(false).unwrap() > FAST_GAP * 2);
    }

    #[test]
    fn tries_again_after_a_problem() {
        let mut quotes = Quotes::default();
        let ids = quotes.ask([unique("A"), unique("B")]);
        quotes.next(None, false).unwrap();
        quotes.failed(&ids[0], Some(Duration::from_secs(40)));
        assert!(quotes.wait(false).unwrap() > Duration::from_secs(30));
        rest(&mut quotes);
        assert_eq!(quotes.next(None, false), Some(unique("A")));
    }

    #[test]
    fn forgets_the_prices_of_another_league() {
        let mut quotes = Quotes::default();
        let ids = quotes.ask([unique("A")]);
        quotes.next(None, false).unwrap();
        // The search itself found out the league
        quotes.belong_to("One");
        assert!(!quotes.is_idle());
        quotes.belong_to("Two");
        quotes.was_priced(&ids[0], worth(5.0));
        assert!(quotes.view(None, None).is_empty() && quotes.is_idle());

        // The same thing again, before the old answer comes
        quotes.searches.clear();
        quotes.ask([unique("A")]);
        quotes.next(None, false).unwrap();
        quotes.belong_to("Three");
        assert_eq!(quotes.ask([unique("A")]).len(), 1);
        quotes.was_priced(&ids[0], worth(5.0));
        assert_eq!(quotes.view(None, None)[ids[0].as_str()].state, "waiting");
        quotes.searches.clear();
        quotes.next(None, false).unwrap();
        quotes.was_priced(&ids[0], worth(7.0));
        assert_eq!(quotes.view(None, None)[ids[0].as_str()].state, "priced");
    }

    #[test]
    fn goods_wait_for_the_exchange() {
        let mut quotes = Quotes::default();
        quotes.ask([goods("Chaos Orb"), unique("A")]);
        assert_eq!(quotes.next(None, true), Some(unique("A")));
        quotes.was_priced(&unique("A").id(), None);
        rest(&mut quotes);
        assert_eq!(quotes.next(None, true), None);
        // The unit needs no trades at all
        quotes.ask([goods("Exalted Orb")]);
        assert_eq!(quotes.next(Some(&Exchange::default()), false), Some(goods("Chaos Orb")));
        assert!(quotes.queue.is_empty());
        assert_eq!(quotes.view(Some(&Exchange::default()), None)[goods("Exalted Orb").id().as_str()].price.unwrap().exalted, 1.0);
    }

    #[test]
    fn new_wishes_come_first_and_old_ones_can_go() {
        let mut quotes = Quotes::default();
        quotes.ask([unique("A"), unique("B")]);
        quotes.ask([unique("C"), unique("B")]);
        assert_eq!(quotes.queue, [unique("C").id(), unique("B").id(), unique("A").id()]);
        quotes.drop_waiting(&[unique("A").id(), unique("B").id(), unique("C").id()]);
        assert!(quotes.is_idle() && quotes.known.is_empty());
    }

    #[test]
    fn equal_texts_have_one_id() {
        assert_eq!(Thing::Copied("a".into()).id(), Thing::Copied("a".into()).id());
        assert_ne!(Thing::Copied("a".into()).id(), Thing::Copied("b".into()).id());
    }
}
