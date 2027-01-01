//! Learns from the offers of the user's own searches what the modifiers of each type of rare item are worth, so that the
//! order of `wants` follows the market, a new league and new modifiers. It sends no request and keeps no offer, only sums.
//!
//! Offers of one search are alike in what was searched for. So the difference in price between those with and those without
//! another modifier tells what it adds. Prices of different searches are never compared.
//!
//! Few offers say nothing: learned from half of 60 offers, the order of rings was no better than chance for the other half.
//! So a modifier only moves when its worth stands out clearly from chance.

use crate::trade::Listing;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};

fn hash_of(id: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    id.hash(&mut hash);
    hash.finish()
}

const DAY: f64 = 24.0 * 3600.0;
/// After so long what was learned counts half.
const HALF_LIFE: f64 = 45.0 * DAY;
/// What a new league starts with from the one before.
const CARRIED_OVER: f64 = 0.25;
const MOST_LEAGUES: usize = 3;
/// The most modifiers it keeps for a type of item. The game has fewer than 200 for each, so this only guards the memory.
const MOST_MODIFIERS: usize = 300;
const MOST_TYPES: usize = 40;
/// Fewer offers of a search with or without the modifier say nothing.
const FEWEST_EACH: usize = 3;
/// From how much evidence on it counts at all. Ten offers with the modifier and ten without it make five.
const LEAST_EVIDENCE: f64 = 10.0;
/// The built-in order weighs as much as this evidence.
const BUILT_IN: f64 = 20.0;
/// By how many standard errors the worth must differ from nothing, for a modifier of the built-in order and for a new one.
/// Of the many others some always stand out by chance.
const CLEAR: f64 = 2.0;
const CLEAR_NEW: f64 = 3.0;
/// Offers that all cost nearly the same would seem surer than they are.
const LEAST_SPREAD: f64 = 0.3;
/// The same offer is often in several searches.
const REMEMBERED: usize = 4000;

/// All in logarithms of the price, so that a modifier multiplies it.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
struct Worth {
    evidence: f64,
    /// The differences, each times its evidence.
    sum: f64,
    /// The variance of the sum.
    variance: f64,
}

impl Worth {
    fn scale(&mut self, share: f64) {
        self.evidence *= share;
        self.sum *= share;
        // Old evidence counts like fewer offers, not like surer ones
        self.variance *= share;
    }

    /// Its mean, when that is clearly not nothing.
    fn clear(&self, errors: f64) -> Option<f64> {
        let is_clear = self.evidence >= LEAST_EVIDENCE && self.sum.abs() > errors * self.variance.sqrt();
        is_clear.then(|| self.sum / self.evidence)
    }
}

/// What was learned in one league: for each type of item its modifiers by the number of the trade site.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct League {
    time: f64,
    types: BTreeMap<String, BTreeMap<u64, Worth>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Learned {
    leagues: BTreeMap<String, League>,
    #[serde(skip)]
    seen: (HashSet<u64>, VecDeque<u64>),
    /// Whether it learned something since it was last stored.
    #[serde(skip)]
    pub is_new: bool,
}

/// The number in an id such as `explicit.stat_123`, which is the same for each kind of modifier.
pub fn number(id: &str) -> Option<u64> {
    let (_, number) = id.rsplit_once("stat_")?;
    number.split('|').next()?.parse().ok()
}

impl Learned {
    /// Whether the numbers can be right. A damaged file can hold anything.
    pub fn is_sane(&self) -> bool {
        let is_sane = |w: &Worth| w.sum.is_finite() && w.evidence.is_finite() && w.evidence >= 0.0 && w.variance.is_finite() && w.variance >= 0.0;
        self.leagues.values().all(|l| l.time.is_finite() && l.types.values().flat_map(BTreeMap::values).all(is_sane))
    }

    fn remember(&mut self, id: &str) -> bool {
        let id = hash_of(id);
        let (known, order) = &mut self.seen;
        if !known.insert(id) {
            return false;
        }
        order.push_back(id);
        if order.len() > REMEMBERED {
            order.pop_front().map(|old| known.remove(&old));
        }
        true
    }

    fn league(&mut self, name: &str, now: f64) -> &mut League {
        if !self.leagues.contains_key(name) {
            let mut start = self.leagues.values().max_by(|a, b| a.time.total_cmp(&b.time)).cloned().unwrap_or_default();
            start.types.values_mut().flat_map(BTreeMap::values_mut).for_each(|w| w.scale(CARRIED_OVER));
            start.time = now;
            if self.leagues.len() >= MOST_LEAGUES {
                let oldest = self.leagues.iter().min_by(|a, b| a.1.time.total_cmp(&b.1.time)).map(|(name, _)| name.clone());
                oldest.map(|name| self.leagues.remove(&name));
            }
            self.leagues.insert(name.to_owned(), start);
        }
        let league = self.leagues.get_mut(name).expect("it was just added");
        let share = 0.5_f64.powf((now - league.time).max(0.0) / HALF_LIFE);
        league.types.values_mut().flat_map(BTreeMap::values_mut).for_each(|w| w.scale(share));
        league.time = league.time.max(now);
        league
    }

    /// Takes what the offers of one search tell. They must be nearly all that it found: of many more, the cheapest are those
    /// whose modifiers are worth little. `now` is in Unix seconds.
    pub fn learn(&mut self, league: &str, category: &str, offers: &[Listing], now: f64) {
        let mut fresh: Vec<(&Listing, f64)> = Vec::new();
        for offer in offers.iter().filter(|o| !o.mine && !o.traits.is_empty()) {
            let Some(price) = offer.exalted.filter(|p| *p > 0.0 && p.is_finite()) else { continue };
            if !self.seen.0.contains(&hash_of(&offer.id)) {
                fresh.push((offer, price.ln()));
            }
        }
        // Too few tell nothing now, and can still count with others later
        if fresh.len() < 2 * FEWEST_EACH {
            return;
        }
        fresh.retain(|(offer, _)| self.remember(&offer.id));
        let mean = |prices: &[f64]| prices.iter().sum::<f64>() / prices.len() as f64;
        let all: BTreeMap<u64, ()> = fresh.iter().flat_map(|(o, _)| &o.traits).map(|t| (t.stat, ())).collect();
        let types = &mut self.league(league, now).types;
        if types.len() >= MOST_TYPES && !types.contains_key(category) {
            return;
        }
        let types = types.entry(category.to_owned()).or_default();
        for stat in all.into_keys() {
            let has = |offer: &Listing| offer.traits.iter().find(|t| t.stat == stat).map(|t| t.is_good);
            // One with a bad tier belongs to neither side
            let with: Vec<f64> = fresh.iter().filter(|(o, _)| has(o) == Some(true)).map(|(_, price)| *price).collect();
            let without: Vec<f64> = fresh.iter().filter(|(o, _)| has(o).is_none()).map(|(_, price)| *price).collect();
            if with.len() < FEWEST_EACH || without.len() < FEWEST_EACH {
                continue;
            }
            let (high, low) = (mean(&with), mean(&without));
            let squares: f64 = with.iter().map(|p| (p - high).powi(2)).chain(without.iter().map(|p| (p - low).powi(2))).sum();
            let spread = (squares / (with.len() + without.len() - 2) as f64).max(LEAST_SPREAD.powi(2));
            let evidence = (with.len() * without.len()) as f64 / (with.len() + without.len()) as f64;
            let worth = types.entry(stat).or_default();
            worth.evidence += evidence;
            worth.sum += evidence * (high - low);
            worth.variance += evidence * spread;
        }
        while types.len() > MOST_MODIFIERS {
            let least = types.iter().min_by(|a, b| a.1.evidence.total_cmp(&b.1.evidence)).map(|(stat, _)| *stat);
            least.map(|stat| types.remove(&stat));
        }
        self.is_new = true;
    }

    /// How much buyers want a modifier, to put them in order. `built_in` is its place in the order of Devisio, from 1 for the
    /// first to nearly 0 for the last. `None` when it is not worth looking for.
    pub fn rank(&self, league: &str, category: &str, stats: &[u64], built_in: Option<f64>) -> Option<f64> {
        let known = self.leagues.get(league).and_then(|l| l.types.get(category));
        let worth = known.and_then(|types| stats.iter().filter_map(|stat| types.get(stat)).max_by(|a, b| a.evidence.total_cmp(&b.evidence)));
        let errors = if built_in.is_some() { CLEAR } else { CLEAR_NEW };
        match (worth.and_then(|w| Some((w.clear(errors)?, w.evidence))), built_in) {
            (Some((mean, evidence)), own) => {
                Some((own.unwrap_or(0.0) * BUILT_IN + mean * evidence) / (BUILT_IN + evidence)).filter(|rank| *rank > 0.0)
            }
            (None, own) => own,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::trade::Trait;

    /// Modifiers are named by a letter here.
    fn stat(name: &str) -> u64 {
        name.bytes().fold(7, |all: u64, b| all.wrapping_mul(31).wrapping_add(u64::from(b)))
    }

    fn offer(id: &str, price: f64, stats: &[(&str, bool)]) -> Listing {
        let traits = stats.iter().map(|(name, is_good)| Trait { stat: stat(name), is_good: *is_good }).collect();
        Listing { id: id.into(), exalted: Some(price), traits, ..Listing::default() }
    }

    /// Searches of 20 offers each, where the modifier `a` doubles the price and `b` changes nothing.
    fn taught(searches: usize) -> Learned {
        let mut learned = Learned::default();
        for search in 0..searches {
            let level = 10.0 * (search + 1) as f64;
            let one = |n: usize| {
                let noise = 1.0 + 0.1 * (n * 7 % 5) as f64;
                let mut stats = vec![("base", true)];
                if n.is_multiple_of(2) { stats.push(("a", true)) }
                if n % 4 < 2 { stats.push(("b", true)) }
                offer(&format!("{search}-{n}"), level * noise * if n.is_multiple_of(2) { 2.0 } else { 1.0 }, &stats)
            };
            learned.learn("L", "Ring", &(0..20).map(one).collect::<Vec<_>>(), 0.0);
        }
        learned
    }

    #[test]
    fn a_modifier_that_costs_more_moves_up() {
        let learned = taught(10);
        let rank = |name, built_in| learned.rank("L", "Ring", &[stat(name)], built_in);
        assert!(rank("a", Some(0.1)) > Some(0.4), "{:?}", rank("a", Some(0.1)));
        assert!(rank("a", None).is_some(), "one that Devisio did not know");
        assert_eq!((rank("b", Some(0.5)), rank("b", None)), (Some(0.5), None));
        // All offers have it, so they tell nothing about it
        assert_eq!(rank("base", None), None);
        // Another type of item, and another league, are something else
        assert_eq!(learned.rank("L", "Belt", &[stat("a")], None), None);
        assert_eq!(learned.rank("M", "Ring", &[stat("a")], Some(0.1)), Some(0.1));
    }

    #[test]
    fn a_few_offers_change_nothing() {
        assert_eq!(taught(1).rank("L", "Ring", &[stat("a")], Some(0.1)), Some(0.1));
        // The same offers again are no more evidence
        let mut learned = Learned::default();
        let offers: Vec<Listing> = (0..20).map(|n| offer(&n.to_string(), if n < 10 { 20.0 } else { 10.0 }, &[("base", true), ("a", true)][..if n < 10 { 2 } else { 1 }])).collect();
        (0..50).for_each(|_| learned.learn("L", "Ring", &offers, 0.0));
        assert_eq!(learned.rank("L", "Ring", &[stat("a")], None), None);
    }

    #[test]
    fn offers_of_small_searches_count_together_with_others() {
        let offers: Vec<Listing> = (0..20).map(|n| offer(&n.to_string(), if n < 10 { 20.0 } else { 10.0 }, &[("base", true), ("a", true)][..if n < 10 { 2 } else { 1 }])).collect();
        let (mut all, mut learned) = (Learned::default(), Learned::default());
        all.learn("L", "Ring", &offers, 0.0);
        offers.iter().for_each(|one| learned.learn("L", "Ring", std::slice::from_ref(one), 0.0));
        learned.learn("L", "Ring", &offers, 0.0);
        let evidence = |learned: &Learned| learned.leagues["L"].types["Ring"][&stat("a")].evidence;
        assert_eq!(evidence(&learned), evidence(&all));
    }

    #[test]
    fn a_modifier_that_makes_items_cheaper_is_no_longer_searched() {
        let mut learned = Learned::default();
        for search in 0..20 {
            let one = |n: usize| offer(&format!("{search}-{n}"), if n.is_multiple_of(2) { 5.0 } else { 10.0 + n as f64 / 10.0 }, &[("base", true), ("c", true)][..if n.is_multiple_of(2) { 2 } else { 1 }]);
            learned.learn("L", "Ring", &(0..20).map(one).collect::<Vec<_>>(), 0.0);
        }
        assert_eq!(learned.rank("L", "Ring", &[stat("c")], Some(0.2)), None);
    }

    #[test]
    fn a_new_league_and_time_make_it_forget() {
        let evidence = |learned: &Learned, league: &str| learned.leagues[league].types["Ring"][&stat("a")].evidence;
        let mut learned = taught(10);
        let before = evidence(&learned, "L");
        learned.league("L", HALF_LIFE);
        assert!((evidence(&learned, "L") - before / 2.0).abs() < 1e-6);
        learned.league("M", HALF_LIFE);
        assert!((evidence(&learned, "M") - before / 8.0).abs() < 1e-6);
        // The clock went back
        learned.league("L", 0.0);
        assert!((evidence(&learned, "L") - before / 2.0).abs() < 1e-6);
        for name in ["N", "O", "P"] {
            learned.league(name, 2.0 * HALF_LIFE);
        }
        assert_eq!(learned.leagues.len(), MOST_LEAGUES);
    }

    #[test]
    fn it_stays_small_however_much_it_sees() {
        let mut learned = Learned::default();
        for search in 0..3000 {
            let stats: Vec<String> = (0..6).map(|n| format!("stat_{}", (search * 7 + n * 131) % 5000)).collect();
            let one = |n: usize| {
                let own: Vec<(&str, bool)> = std::iter::once(("base", true)).chain(stats.iter().map(|s| (s.as_str(), true)).filter(|_| n.is_multiple_of(2))).collect();
                offer(&format!("{search}-{n}"), 10.0 + n as f64, &own)
            };
            learned.learn(&format!("L{}", search % 9), &format!("T{}", search % 90), &(0..10).map(one).collect::<Vec<_>>(), search as f64);
        }
        assert!(learned.leagues.len() <= MOST_LEAGUES && learned.seen.0.len() <= REMEMBERED && learned.seen.1.len() <= REMEMBERED);
        assert!(learned.leagues.values().all(|l| l.types.len() <= MOST_TYPES && l.types.values().all(|t| t.len() <= MOST_MODIFIERS)));
    }

    #[test]
    fn a_damaged_file_is_not_trusted() {
        let text = serde_json::to_string(&taught(3)).unwrap();
        assert!(serde_json::from_str::<Learned>(&text).unwrap().is_sane());
        let broken = text.replacen("\"evidence\":", "\"evidence\":-", 1);
        assert!(!serde_json::from_str::<Learned>(&broken).unwrap().is_sane());
    }
}
