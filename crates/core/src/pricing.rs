//! From an item with its filters to a price. The overlay, the AI and the MCP server all use this.

use crate::advice::{choose, Advice};
use crate::estimate::{estimate, estimate_goods, Estimate, Reliability};
use crate::filters::{self, with_sign, StatFilter};
use crate::history::{key, Trend};
use crate::item::{Generation, Item, Rarity};
use crate::trade::{browser_url, query, Listing, Listings, Search, Sellers, TradeClient, TradeError};
use serde::{Deserialize, Serialize};

const LISTINGS: usize = 20;
/// With fewer sellers a search the AI chose goes on without the modifiers that are only wanted.
const ENOUGH_SELLERS: usize = 5;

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
    pub sellers: usize,
    pub left_out: usize,
    /// Listings whose currency has no known rate now. With many of them there is no price.
    pub unpriced: usize,
    /// Names the item and the search in the price history.
    #[serde(skip)]
    pub key: Option<String>,
    /// Nothing like the item is for sale, so the prices are those of slightly worse ones.
    pub similar: bool,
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

/// Searches the trade site and works out what the item is worth. With `widen` it looks for slightly worse items when
/// there is nothing to compare with.
pub fn find(
    client: &TradeClient,
    league: &str,
    item: &Item,
    search: &Search,
    filters: &[StatFilter],
    widen: bool,
) -> Result<Results, TradeError> {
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
    if widen && search.max_price.is_none() && worth.is_none() && unpriced * 5 <= found.listings.len() && !found.is_exchange {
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
    if let Some(worth) = &mut worth {
        // The cheapest of so many are far below what most of them cost. Copies of a unique are more alike
        let is_lower_limit = item.rarity != Some(Rarity::Unique) && !found.is_exchange && found.total >= COUNTED;
        if similar || is_lower_limit || misses_worth(item, filters) {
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
        trend: None,
        limit: search.max_price.map(price),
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
        match find(client, league, item, search, &strict, false) {
            Ok(results) if results.sellers < ENOUGH_SELLERS => few = Some((results, strict)),
            result => return (result, strict),
        }
    }
    let filters = choose(advice, filters, false);
    match (find(client, league, item, search, &filters, true), few) {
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
