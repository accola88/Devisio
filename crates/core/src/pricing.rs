//! From an item with its filters to a price. The overlay, the AI and the MCP server all use this.

use crate::advice::{choose, Advice};
use crate::estimate::{estimate, estimate_goods, Estimate, Reliability};
use crate::filters::{self, with_sign, StatFilter};
use crate::history::{key, Trend};
use crate::item::{Generation, Item, Rarity};
use crate::trade::{browser_url, query, Listing, Listings, Search, Sellers, TradeClient, TradeError};
use crate::wants::wanted;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::VecDeque;

const LISTINGS: usize = 20;
/// With fewer sellers a search the AI chose goes on without the modifiers that are only wanted.
const ENOUGH_SELLERS: usize = 5;

/// How a search may differ from the filters that it is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// Not at all.
    Exact,
    /// When there is nothing to compare with, it looks for slightly worse items.
    Wider,
    /// When it finds too many, it also looks for what else the buyers of this type of item want.
    Narrower,
    Both,
}

impl Fit {
    fn is_wider(self) -> bool {
        matches!(self, Self::Wider | Self::Both)
    }

    fn is_narrower(self) -> bool {
        matches!(self, Self::Narrower | Self::Both)
    }
}

/// Of more items than this the cheapest are much worse than the one of the user. Of 12 sold items with that many, a narrower
/// search came closer to the price each time.
const BROAD: usize = 250;
/// A narrower search goes on until it finds no more than this. To start from here instead of `BROAD` made prices of sold items
/// worse, much too high.
const ALIKE: usize = 100;
/// So many that one more modifier will not be enough.
const FAR_TOO_MANY: usize = 1000;
/// Fewer items than this make no price. A few that are really alike still come closer than the cheapest of thousands.
const FEWEST: usize = 3;
/// Between a quick and a high price of rare items. Of 97 that were sold, 8 % were off by more than 5 times up to here and with few
/// enough items found, and 38 % of the others.
const CLOSE: f64 = 2.0;
/// About two of three were sold between the price divided by this and the price times this, first for a price that counts as
/// certain enough, then for an uncertain one.
const SOLD_WITHIN: [f64; 2] = [2.0, 3.0];
/// Each step costs a request.
const STEPS: usize = 4;
/// So often a search that the site finds too complex gets simpler. Each time costs a request.
const SIMPLER: usize = 4;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterEdit {
    pub enabled: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Options {
    pub sellers: String,
    pub any_base: bool,
    /// One of `trade::CORRUPTED`, or empty for those that fit the item.
    #[serde(default)]
    pub corrupted: String,
    /// One of `trade::RARITIES`, or empty for those that fit the item.
    #[serde(default)]
    pub rarity: String,
    pub min_item_level: Option<u32>,
    pub min_quality: Option<i32>,
    pub min_gem_level: Option<u32>,
    pub min_sockets: Option<u32>,
    /// In Exalted Orbs.
    #[serde(default)]
    pub max_price: Option<f64>,
    /// Only offers that are at most this old, as `trade::LISTED` has it. Empty for all.
    #[serde(default)]
    pub listed: String,
    /// Only offers for this currency, as `trade::PAID_WITH` has it. Empty for all.
    #[serde(default)]
    pub paid_with: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Price {
    pub exalted: f64,
    /// Set when the item is worth at least one Divine Orb.
    pub divine: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct Results {
    pub league: String,
    pub total: usize,
    pub url: String,
    pub is_goods: bool,
    pub quick: Option<Price>,
    pub fair: Option<Price>,
    pub high: Option<Price>,
    /// The fair price of the whole stack.
    pub stack: Option<Price>,
    pub reliability: &'static str,
    /// About two of three rare items like it were sold for a price between these.
    pub sold_for: Option<[Price; 2]>,
    /// So many were found that the item is often worth much more.
    pub is_least: bool,
    pub sellers: usize,
    pub left_out: usize,
    /// Listings whose currency has no known rate now. With many of them there is no price.
    pub unpriced: usize,
    /// Names the item and the search in the price history.
    #[serde(skip)]
    pub key: Option<String>,
    /// Nothing like the item is for sale, so the prices are those of slightly worse ones.
    pub similar: bool,
    /// The filters that were used instead, when those of the item found too many.
    #[serde(skip)]
    pub narrowed: Option<Vec<StatFilter>>,
    /// Modifiers that the search is without, since the trade site allows only so many at once.
    pub without: Vec<String>,
    /// Only offers up to a price were searched, so they do not tell what the item is worth.
    pub limit: Option<Price>,
    pub listings: Vec<ListingView>,
    pub trend: Option<Trend>,
}

#[derive(Debug, Serialize)]
pub struct ListingView {
    pub amount: f64,
    pub currency: String,
    pub price: Option<Price>,
    pub seller: String,
    pub mine: bool,
    pub online: bool,
    pub instant: bool,
    pub age: f64,
    pub item_level: Option<u64>,
    pub quality: Option<String>,
    pub corrupted: bool,
    pub stock: Option<u64>,
    pub mods: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct FilterView {
    pub text: String,
    /// What a value of the item itself is called, as a key of the texts.
    pub name: Option<&'static str>,
    pub tag: &'static str,
    pub tier: Option<u32>,
    /// `prefix` or `suffix`.
    pub place: Option<&'static str>,
    /// The roll within its tier, from 0 to 100.
    pub roll: Option<f64>,
    pub enabled: bool,
    pub hidden: bool,
    pub not: bool,
    pub has_range: bool,
    pub value: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// How much of the value comes from runes, if any does.
    pub from_runes: Option<f64>,
}

pub fn price_in(exalted: f64, divine_rate: Option<f64>) -> Price {
    Price { exalted, divine: divine_rate.filter(|r| exalted.abs() >= *r).map(|r| exalted / r) }
}

pub fn reliability_name(reliability: Reliability) -> &'static str {
    match reliability {
        Reliability::Low => "low",
        Reliability::Medium => "medium",
        Reliability::High => "high",
    }
}

pub fn apply(filters: &mut [StatFilter], edits: &[FilterEdit]) {
    for (filter, edit) in filters.iter_mut().zip(edits) {
        filter.enabled = edit.enabled;
        if let Some(range) = &mut filter.range {
            (range.min, range.max) = (edit.min, edit.max);
        }
    }
}

pub fn read_options(options: &Options) -> Search {
    Search {
        sellers: read_sellers(&options.sellers),
        any_base: options.any_base,
        corrupted: options.corrupted.clone(),
        rarity: options.rarity.clone(),
        min_item_level: options.min_item_level,
        min_quality: options.min_quality,
        min_gem_level: options.min_gem_level,
        min_sockets: options.min_sockets,
        max_price: options.max_price.filter(|max| *max > 0.0),
        listed: options.listed.clone(),
        paid_with: options.paid_with.clone(),
    }
}

pub fn read_sellers(text: &str) -> Sellers {
    match text {
        "online" => Sellers::Online,
        "any" => Sellers::Any,
        _ => Sellers::Instant,
    }
}

/// The key of the name in the language of the user, since the texts of these filters are English.
fn property_name(filter: &StatFilter) -> Option<&'static str> {
    Some(match filter.refs.as_str().split(": #").next().filter(|_| filter.tag == "property")? {
        "Armour" => "p_armour",
        "Evasion Rating" => "p_evasion",
        "Energy Shield" => "p_energy_shield",
        "Runic Ward" => "p_ward",
        "Block" => "p_block",
        "Total DPS" => "p_dps",
        "Physical DPS" => "p_physical",
        "Elemental DPS" => "p_elemental",
        "Attacks per Second" => "p_speed",
        "Critical Hit Chance" => "p_crit",
        "Reload Time" => "p_reload",
        "Spirit" => "p_spirit",
        _ => return None,
    })
}

pub fn filter_view(filter: &StatFilter) -> FilterView {
    let range = filter.range.as_ref();
    FilterView {
        text: with_sign(&filter.refs, &filter.text, range.map_or(0.0, |r| r.signed)),
        name: property_name(filter),
        tag: filter.tag,
        tier: filter.tier,
        place: match filter.generation {
            Some(Generation::Prefix) => Some("prefix"),
            Some(Generation::Suffix) => Some("suffix"),
            _ => None,
        },
        roll: filter.quality.map(|q| (q * 100.0).round()),
        enabled: filter.enabled,
        hidden: filter.hidden,
        not: filter.not,
        has_range: range.is_some(),
        value: range.map(|r| r.value),
        min: range.and_then(|r| r.min),
        max: range.and_then(|r| r.max),
        from_runes: filter.from_runes,
    }
}

/// The trade site counts no further.
const COUNTED: usize = 10_000;

/// What the item is worth by these listings, and how many of them have no price.
fn worth_of(found: &Listings) -> (Option<Estimate>, usize) {
    let others: Vec<&Listing> = found.listings.iter().filter(|l| !l.mine).collect();
    let asks: Vec<_> = others.iter().filter_map(|l| l.ask()).collect();
    let unpriced = others.len() - asks.len();
    // The rest would be a random part: often bait for Exalted Orbs, while the real ones cost Divine Orbs
    if unpriced * 5 > others.len() {
        return (None, unpriced);
    }
    let mut worth = if found.is_exchange { estimate_goods(&asks) } else { estimate(&asks, found.total) };
    if let Some(worth) = &mut worth {
        if found.is_partial {
            worth.reliability = Reliability::Low;
        } else if unpriced > 0 && worth.reliability == Reliability::High {
            worth.reliability = Reliability::Medium;
        }
    }
    (worth, unpriced)
}

/// Whether the search leaves out what may be worth the most, such as a line that Devisio cannot read.
fn misses_worth(item: &Item, filters: &[StatFilter]) -> bool {
    !item.unknown.is_empty() || filters::misses_special(filters, item)
}

/// The prices that most items like a rare one were sold for, in Exalted Orbs. Where too many are found, no range holds them.
fn sold_for(item: &Item, found: &Listings, worth: &Estimate) -> Option<[f64; 2]> {
    let is_known = item.rarity == Some(Rarity::Rare) && !found.is_exchange && found.total <= BROAD;
    let within = SOLD_WITHIN[usize::from(worth.reliability == Reliability::Low)];
    is_known.then_some([worth.fair / within, worth.fair * within])
}

/// Whether the offers say too little about a rare item. Copies of a unique are more alike.
fn is_rough(item: &Item, found: &Listings, worth: &Estimate) -> bool {
    if found.is_exchange || item.rarity == Some(Rarity::Unique) {
        return false;
    }
    // The cheapest of so many are far below what most of them cost
    let is_rare = item.rarity == Some(Rarity::Rare);
    found.total >= if is_rare { BROAD + 1 } else { COUNTED } || (is_rare && worth.high > worth.quick * CLOSE)
}

/// Adds what else the buyers of this type of item want, until the search finds few enough items that are really like it.
/// `None` when that changes nothing. `order` tells which filters to add, `count` how many items a search finds, and `has_room` whether to ask once more.
fn narrow(
    filters: &[StatFilter],
    order: Vec<usize>,
    count: impl Fn(&[StatFilter]) -> Result<usize, TradeError>,
    has_room: impl Fn() -> bool,
) -> Result<Option<Vec<StatFilter>>, TradeError> {
    let mut left: VecDeque<usize> = order.into();
    if left.is_empty() {
        return Ok(None);
    }
    let mut total = count(filters)?;
    if total <= BROAD {
        return Ok(None);
    }
    let mut used = filters.to_vec();
    let (mut is_changed, mut one_by_one) = (false, false);
    for _ in 0..STEPS {
        if total <= ALIKE || left.is_empty() || !has_room() {
            break;
        }
        let several = if total > FAR_TOO_MANY && !one_by_one { left.len().min(2) } else { 1 };
        let mut next = used.clone();
        left.iter().take(several).for_each(|index| next[*index].enabled = true);
        match count(&next) {
            Ok(found) if found >= FEWEST => {
                (used, total, is_changed) = (next, found, true);
                left.drain(..several);
            }
            // Both together were too much
            Ok(_) if several > 1 => one_by_one = true,
            Ok(_) => {
                left.pop_front();
            }
            Err(e) => {
                log::warn!("no narrower search: {e}");
                break;
            }
        }
    }
    Ok(is_changed.then_some(used))
}

/// Turns off what a search can do without best: first all that changes nothing, then the least important modifier, whose text
/// it returns. `None` when nothing is left to turn off.
fn simpler(filters: &[StatFilter], item: &Item, search: &Search) -> Option<(Vec<StatFilter>, Option<String>)> {
    let mut fewer = filters.to_vec();
    let is_on = |filters: &[StatFilter], refs: &str| filters.iter().any(|f| f.enabled && f.refs == refs);
    let has_both = is_on(filters, "Physical DPS: #") && is_on(filters, "Elemental DPS: #");
    // Every item of the base has its implicit modifiers, and the damage per second is at least that of its parts
    let is_needless = |f: &StatFilter| f.tag == "implicit" && !search.any_base && !item.corrupted || f.refs == "Total DPS: #" && has_both;
    let needless: Vec<&mut StatFilter> = fewer.iter_mut().filter(|f| f.enabled && !f.not && is_needless(f)).collect();
    if !needless.is_empty() {
        needless.into_iter().for_each(|f| f.enabled = false);
        return Some((fewer, None));
    }
    // Without any filter the search would find the cheapest item of the kind
    if fewer.iter().filter(|f| f.enabled && !f.not).count() < 2 {
        return None;
    }
    let weight = |f: &StatFilter| (filters::makes_special(f, item), f.tag == "pseudo", Reverse(f.tier.unwrap_or(0)));
    let modifiers = fewer.iter_mut().filter(|f| f.enabled && !f.not && f.tag != "property");
    let least = modifiers.min_by_key(|f| weight(f))?;
    least.enabled = false;
    let FilterView { text, value, .. } = filter_view(least);
    let text = match value.filter(|_| text.matches('#').count() == 1) {
        Some(value) => text.replace('#', &value.to_string()),
        None => text,
    };
    Some((fewer, Some(text)))
}

/// Searches the trade site and works out what the item is worth. When the site finds the search too complex, it goes on
/// without the least important modifiers.
pub fn find(
    client: &TradeClient,
    league: &str,
    item: &Item,
    search: &Search,
    filters: &[StatFilter],
    fit: Fit,
) -> Result<Results, TradeError> {
    simplify(filters, item, search, |filters| find_with(client, league, item, search, filters, fit))
}

fn simplify(
    filters: &[StatFilter],
    item: &Item,
    search: &Search,
    find: impl Fn(&[StatFilter]) -> Result<Results, TradeError>,
) -> Result<Results, TradeError> {
    let (mut used, mut without) = (filters.to_vec(), Vec::new());
    for tries in 0.. {
        match find(&used) {
            Err(e) if e.is_too_complex() && tries < SIMPLER => {
                let Some((fewer, text)) = simpler(&used, item, search) else { return Err(e) };
                used = fewer;
                without.extend(text);
            }
            Ok(mut results) if tries > 0 => {
                results.narrowed.get_or_insert(used);
                return Ok(Results { without, ..results });
            }
            answer => return answer,
        }
    }
    unreachable!("the last try returns")
}

fn find_with(
    client: &TradeClient,
    league: &str,
    item: &Item,
    search: &Search,
    filters: &[StatFilter],
    fit: Fit,
) -> Result<Results, TradeError> {
    let narrowed = if fit.is_narrower() && search.max_price.is_none() && !item.is_goods() {
        let order = client.with_learned(|learned| wanted(filters, item, learned.map(|learned| (learned, league))));
        narrow(filters, order, |filters| client.count(league, &query(item, search, filters)), || client.has_room())?
    } else {
        None
    };
    let filters = narrowed.as_deref().unwrap_or(filters);
    let body = query(item, search, filters);
    let mut found = match item.info.trade_tag.as_ref().filter(|_| item.is_goods()) {
        Some(tag) => client.exchange(league, tag, 1)?,
        None => client.search(league, &body, LISTINGS)?,
    };
    // The price of a Divine Orb is not told in Divine Orbs
    let divine_rate = client.rate(league, "divine").filter(|_| item.info.trade_tag.as_deref() != Some("divine"));
    let price = |exalted: f64| price_in(exalted, divine_rate);
    let (mut worth, mut unpriced) = worth_of(&found);
    if let Some(max) = search.max_price {
        // The site has its own rates
        found.listings.retain(|l| l.exalted.is_none_or(|price| price <= max * 1.1));
        (worth, unpriced) = (None, 0);
    }
    let mut similar = false;
    if fit.is_wider() && search.max_price.is_none() && worth.is_none() && unpriced * 5 <= found.listings.len() && !found.is_exchange {
        for step in 0..3 {
            let wider = match item.rarity {
                Some(Rarity::Unique) => filters::widen_unique(filters, step),
                _ if step < 2 => filters::widen(filters, step),
                _ => None,
            };
            let Some(wider) = wider else { continue };
            let near = match client.search(league, &query(item, search, &wider), LISTINGS) {
                Ok(near) => near,
                Err(e) => {
                    log::warn!("no search for similar items: {e}");
                    break;
                }
            };
            if let (Some(near_worth), near_unpriced) = worth_of(&near) {
                (found, worth, unpriced, similar) = (near, Some(near_worth), near_unpriced, true);
                break;
            }
        }
    }
    // Of many more items the cheapest are those whose other modifiers are worth nothing
    if item.rarity == Some(Rarity::Rare) && found.total <= ALIKE && !found.is_exchange && search.max_price.is_none() {
        client.learn(league, item.category.as_deref().unwrap_or_default(), &found.listings);
    }
    if let Some(worth) = &mut worth {
        if similar || is_rough(item, &found, worth) || misses_worth(item, filters) {
            worth.reliability = Reliability::Low;
        }
    }
    let stack = item.stack.map(|(count, _)| count).filter(|count| *count > 1);
    Ok(Results {
        url: browser_url(league, &found.id, found.is_exchange),
        league: league.to_owned(),
        total: found.total,
        is_goods: found.is_exchange,
        quick: worth.as_ref().map(|w| price(w.quick)),
        fair: worth.as_ref().map(|w| price(w.fair)),
        high: worth.as_ref().map(|w| price(w.high)),
        stack: worth.as_ref().zip(stack).map(|(w, count)| price(w.fair * f64::from(count))),
        reliability: worth.as_ref().map_or("none", |w| reliability_name(w.reliability)),
        sold_for: worth.as_ref().filter(|_| search.max_price.is_none()).and_then(|w| sold_for(item, &found, w)).map(|range| range.map(price)),
        is_least: worth.is_some() && search.max_price.is_none() && item.rarity == Some(Rarity::Rare) && !found.is_exchange && found.total > BROAD,
        trend: None,
        limit: search.max_price.map(price),
        without: Vec::new(),
        key: key(item, &body).filter(|_| search.max_price.is_none()),
        unpriced,
        similar,
        sellers: worth.as_ref().map_or(0, |w| w.sellers),
        left_out: worth.as_ref().map_or(0, |w| w.left_out),
        listings: found
            .listings
            .into_iter()
            .take(LISTINGS)
            .map(|l| ListingView {
                price: l.exalted.map(price),
                amount: l.amount,
                currency: l.currency,
                seller: l.seller,
                mine: l.mine,
                online: l.online,
                instant: l.instant,
                age: l.age,
                item_level: l.item_level,
                quality: l.quality,
                corrupted: l.corrupted,
                stock: l.stock,
                mods: l.mods,
            })
            .collect(),
        narrowed,
    })
}

/// Searches with the modifiers the AI chose. Also returns the filters that were used, even when the search failed.
pub fn find_advised(
    client: &TradeClient,
    league: &str,
    item: &Item,
    search: &Search,
    filters: &[StatFilter],
    advice: &Advice,
) -> (Result<Results, TradeError>, Vec<StatFilter>) {
    let mut few = None;
    if !advice.wanted.is_empty() {
        let strict = choose(advice, filters, true);
        match find(client, league, item, search, &strict, Fit::Exact) {
            Ok(results) if results.sellers < ENOUGH_SELLERS => few = Some((results, strict)),
            result => return (result, strict),
        }
    }
    let filters = choose(advice, filters, false);
    match (find(client, league, item, search, &filters, Fit::Wider), few) {
        // A few equal items are better than nothing
        (Err(e), Some((results, strict))) if results.fair.is_some() => {
            log::warn!("no wider search: {e}");
            (Ok(results), strict)
        }
        (result, _) => (result, filters),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listings(prices: &[Option<f64>]) -> Listings {
        let one = |(i, exalted): (usize, &Option<f64>)| Listing {
            amount: 1.0,
            currency: "divine".into(),
            exalted: *exalted,
            seller: format!("s{i}"),
            mine: false,
            online: true,
            instant: true,
            age: 9000.0,
            item_level: None,
            quality: None,
            corrupted: false,
            stock: None,
            mods: Vec::new(),
            ..Listing::default()
        };
        let listings: Vec<Listing> = prices.iter().enumerate().map(one).collect();
        Listings { id: "a".into(), total: listings.len(), is_exchange: false, is_partial: false, listings }
    }

    #[test]
    fn the_own_listing_does_not_count() {
        let mut found = listings(&[5.0, 100.0, 100.0, 105.0].map(Some));
        let with = worth_of(&found).0.unwrap();
        found.listings[0].mine = true;
        let without = worth_of(&found).0.unwrap();
        assert_eq!((with.sellers + with.left_out, without.sellers, without.quick), (4, 3, 100.0));
        // Alone it tells nothing at all
        found.listings.truncate(1);
        assert_eq!(worth_of(&found), (None, 0));
    }

    #[test]
    fn a_line_that_cannot_be_read_may_be_worth_the_most() {
        let read = |line: &str| {
            let text = format!(
                "Item Class: Rings\nRarity: Rare\nA B\nGold Ring\n--------\nItem Level: 82\n--------\n\
                {{ Prefix Modifier \"Virile\" (Tier: 1) — Life }}\n+131(120-139) to maximum Life\n{{ Suffix Modifier \"of X\" (Tier: 1) }}\n{line}\n"
            );
            crate::parser::parse(&text, &crate::lists::TradeLists::default()).unwrap()
        };
        let misses = |item: &Item| misses_worth(item, &filters::stat_filters(item, 10.0, true));
        assert!(!misses(&read("16(15-18)% increased Rarity of Items found")));
        assert!(misses(&read("16(15-18)% increased Something of a new league")));
    }

    /// A jewel with four modifiers, of which only the first is searched for.
    fn jewel() -> (Item, Vec<StatFilter>) {
        let text = "Item Class: Jewels\nRarity: Rare\nA B\nEmerald\n--------\nItem Level: 82\n--------\n\
            { Prefix Modifier \"Kinship\" (Tier: 1) }\nCompanions deal 17(12-18)% increased Damage\n\
            { Prefix Modifier \"Kindred\" (Tier: 1) }\nCompanions have 16(12-18)% increased maximum Life\n\
            { Suffix Modifier \"of Prolonging\" (Tier: 1) }\n6(6-9)% increased Flask Effect Duration\n\
            { Suffix Modifier \"of Infection\" (Tier: 1) }\n6(6-9)% increased Poison Duration\n";
        let item = crate::parser::parse(text, &crate::lists::TradeLists::default()).unwrap();
        let filters = filters::stat_filters(&item, 10.0, true);
        assert_eq!((filters.iter().filter(|f| f.enabled).count(), wanted(&filters, &item, None).len()), (1, 3));
        (item, filters)
    }

    /// How many modifiers are searched in the end when searches for one to four of them find so many items, and how many
    /// requests that takes.
    fn narrowed(totals: [usize; 4]) -> (usize, usize) {
        let (item, filters) = jewel();
        let on = |filters: &[StatFilter]| filters.iter().filter(|f| f.enabled).count();
        let asked = std::cell::Cell::new(0);
        let count = |filters: &[StatFilter]| {
            asked.set(asked.get() + 1);
            Ok(totals[on(filters) - 1])
        };
        let used = narrow(&filters, wanted(&filters, &item, None), count, || true).unwrap();
        (used.map_or(1, |used| on(&used)), asked.get())
    }

    #[test]
    fn a_search_that_finds_too_many_gets_narrower() {
        assert_eq!(narrowed([250, 20, 9, 6]), (1, 1), "few enough at once");
        assert_eq!(narrowed([300, 150, 60, 6]), (3, 3), "once it is narrower it goes on");
        assert_eq!(narrowed([800, 60, 9, 6]), (2, 2), "one more is enough");
        assert_eq!(narrowed([10_000, 4000, 40, 6]), (3, 2), "two at once save a request");
        assert_eq!(narrowed([10_000, 4000, 400, 12]), (4, 3));
    }

    #[test]
    fn a_price_of_a_rare_item_is_rough_when_the_offers_say_little() {
        let (mut item, _) = jewel();
        let rough = |item: &Item, total: usize, high: f64| {
            let worth = Estimate { quick: 100.0, fair: 120.0, high, reliability: Reliability::Medium, sellers: 12, left_out: 0 };
            is_rough(item, &Listings { total, ..listings(&[]) }, &worth)
        };
        assert!(!rough(&item, 250, 200.0));
        assert!(rough(&item, 251, 200.0), "too many are found");
        assert!(rough(&item, 40, 210.0), "the prices lie too far apart");
        item.rarity = Some(Rarity::Unique);
        assert!(!rough(&item, 20_000, 290.0));
        item.rarity = Some(Rarity::Normal);
        assert!(!rough(&item, 9_999, 290.0) && rough(&item, 10_000, 200.0));
    }

    #[test]
    fn a_rare_item_has_the_range_that_most_were_sold_for() {
        let (mut item, _) = jewel();
        let range = |item: &Item, total: usize, reliability: Reliability| {
            let worth = Estimate { quick: 100.0, fair: 120.0, high: 150.0, reliability, sellers: 12, left_out: 0 };
            sold_for(item, &Listings { total, ..listings(&[]) }, &worth)
        };
        assert_eq!(range(&item, 40, Reliability::Medium), Some([60.0, 240.0]));
        assert_eq!(range(&item, 40, Reliability::Low), Some([40.0, 360.0]));
        assert_eq!(range(&item, 251, Reliability::Low), None);
        item.rarity = Some(Rarity::Unique);
        assert_eq!(range(&item, 40, Reliability::Medium), None);
    }

    #[test]
    fn a_narrower_search_still_finds_enough() {
        // Two at once leave nothing, so it takes one of them
        assert_eq!(narrowed([10_000, 300, 2, 0]), (2, 5));
        // What no other item has does not count
        assert_eq!(narrowed([800, 1, 1, 0]), (1, 4));
    }

    #[test]
    fn a_failed_narrower_search_keeps_the_one_before() {
        let (item, filters) = jewel();
        let asked = std::cell::Cell::new(0);
        let count = |_: &[StatFilter]| {
            asked.set(asked.get() + 1);
            if asked.get() < 3 { Ok(900) } else { Err(TradeError::Site("busy".into())) }
        };
        let used = narrow(&filters, wanted(&filters, &item, None), count, || true).unwrap().unwrap();
        assert_eq!((used.iter().filter(|f| f.enabled).count(), asked.get()), (2, 3));
        assert!(narrow(&filters, wanted(&filters, &item, None), |_| Err(TradeError::Site("down".into())), || true).is_err());
        // Without room for more it stays as it is
        assert!(narrow(&filters, wanted(&filters, &item, None), |_| Ok(9000), || false).unwrap().is_none());
    }

    #[test]
    fn a_search_that_is_too_complex_gets_simpler() {
        let text = "Item Class: Two Hand Swords\nRarity: Rare\nA B\nRegalia Longsword\n--------\nPhysical Damage: 80-166\n\
            Lightning Damage: 5-101\nCritical Hit Chance: 6.00%\nAttacks per Second: 1.25\n--------\nItem Level: 80\n--------\n\
            { Prefix Modifier \"A\" (Tier: 6) }\n+101(85-123) to Accuracy Rating\n\
            { Suffix Modifier \"of B\" (Tier: 5) }\n20(20-24)% increased Critical Hit Chance\n\
            { Suffix Modifier \"of C\" (Tier: 3) }\nLeeches 7.3(7-7.9)% of Physical Damage as Life\n\
            { Suffix Modifier \"of D\" (Tier: 3) }\nGrants 3 Life per Enemy Hit\n";
        let item = crate::parser::parse(text, &crate::lists::TradeLists::default()).unwrap();
        let mut filters = filters::stat_filters(&item, 10.0, true);
        filters.iter_mut().filter(|f| f.tag != "rune" && f.refs != "Attacks per Second: #").for_each(|f| f.enabled = true);
        let on = |filters: &[StatFilter]| filters.iter().filter(|f| f.enabled).count();
        let all = on(&filters);
        let search = Search::for_item(&item);
        let answer = |narrowed| Results {
            league: String::new(), total: 5, url: String::new(), is_goods: false, quick: None, fair: None, high: None, stack: None,
            reliability: "none", sold_for: None, is_least: false, sellers: 0, left_out: 0, unpriced: 0, key: None, similar: false,
            narrowed, without: Vec::new(), limit: None, listings: Vec::new(), trend: None,
        };
        let complex = || TradeError::Refused("Query is too complex. Please reduce the amount of filters used.".into());
        let within = |most: usize| simplify(&filters, &item, &search, |used| if on(used) > most { Err(complex()) } else { Ok(answer(None)) });
        let same = within(all).unwrap();
        assert!(same.narrowed.is_none() && same.without.is_empty());
        // What says nothing goes first, then the worst tier, and what makes the price stays
        let first = within(all - 1).unwrap();
        assert!(first.without.is_empty() && on(first.narrowed.as_deref().unwrap()) < all, "{:?}", first.without);
        let less = within(on(first.narrowed.as_deref().unwrap()) - 1).unwrap();
        assert_eq!(less.without, ["+101 to Accuracy Rating"]);
        assert!(less.narrowed.unwrap().iter().any(|f| f.enabled && f.refs == "#% increased Critical Hit Chance"));
        assert!(within(0).is_err(), "it does not try forever");
        let mut single = filters.clone();
        single.iter_mut().for_each(|f| f.enabled &= f.refs == "#% increased Critical Hit Chance");
        assert!(simpler(&single, &item, &search).is_none(), "the last filter stays");
        let other = simplify(&filters, &item, &search, |_| Err(TradeError::Limited(9)));
        assert!(matches!(other, Err(TradeError::Limited(9))));
    }

    #[test]
    fn no_price_when_the_rate_of_a_currency_is_missing() {
        // Bait for Exalted Orbs, and the real offers for Divine Orbs without a rate
        let bait = [20.0, 25.0, 30.0, 35.0].map(Some);
        let (worth, unpriced) = worth_of(&listings(&[&bait[..], &[None; 16]].concat()));
        assert_eq!((worth, unpriced), (None, 16));
        // One rare currency among them changes little
        let (worth, unpriced) = worth_of(&listings(&[&[Some(100.0); 19][..], &[None]].concat()));
        assert_eq!((worth.unwrap().reliability, unpriced), (Reliability::Medium, 1));
        let mut half = listings(&[Some(100.0); 16]);
        assert_eq!(worth_of(&half).0.unwrap().reliability, Reliability::High);
        half.is_partial = true;
        assert_eq!(worth_of(&half).0.unwrap().reliability, Reliability::Low);
    }
}
