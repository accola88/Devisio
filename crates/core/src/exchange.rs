//! What players really paid on the currency exchange of the game. Grinding Gear Games publishes the trades of each hour
//! for everyone, see <https://www.pathofexile.com/developer/docs/reference#currencyexchange>.

use crate::data::english;
use crate::estimate::Reliability;
use crate::history::{trend, Trend};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::LazyLock;

const URL: &str = "https://web.poecdn.com/api/currency-exchange/poe2/";
const HOUR: u64 = 3600;
/// The ages in hours that show where a price is going, without loading every hour of a month.
const WANTED: &[u64] =
    &[0, 1, 2, 3, 6, 12, 18, 24, 36, 48, 72, 96, 120, 144, 168, 216, 264, 312, 360, 408, 456, 504, 552, 600, 648, 696];
const OLDEST: u64 = 30 * 24;
/// Before that one hour of two days is enough.
const DETAILED: u64 = 8 * 24;
/// So many hours in a row count for one price at most.
const WINDOW: u64 = 24;
/// After so many hours a deal counts half, since a price that moved must not be mixed with the one before.
const HALF_LIFE: f64 = 2.0;
/// Older prices say nothing about the market of now. The newest hour is up to two hours and some minutes old.
const CURRENT: u64 = 3 * HOUR;
/// Enough trade for a price without looking further back, as the sum of `Trades::weight`.
const ENOUGH: f64 = 30.0;
/// Fewer deals than this do not make a market.
const MARKET: f64 = 10.0;
/// When players pay so many times more or less with another currency, no price is certain. On 2026-12-29 nine of ten goods whose
/// markets agreed were within 25 % of poe2scout.com, and one of four of the others.
const DISPUTED: f64 = 2.0;
/// With trades in so many hours a single one does not have to count.
const SEVERAL: usize = 4;
/// Deals further away from the usual price than this are mistakes, such as a Divine Orb for a handful of cheap essences.
const USUAL: f64 = 1.8;

static NAMES: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../data/goods.json")).expect("the data is checked by the tests")
});

/// The trades of one item for one currency in one hour.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Trades {
    pub count: f64,
    /// What all of them cost, in Exalted Orbs.
    pub value: f64,
    /// How much they tell about the price: the smaller side of the deals, since each deal has whole numbers on both sides.
    /// One Divine Orb for 80 essences is a single deal with a rough price.
    pub weight: f64,
    pub paid_with: Currency,
}

/// The currencies nearly everything is paid with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Currency {
    Exalted,
    Chaos,
    Divine,
}

/// The trades of one hour by the English name of the item, one entry for each currency they were paid with.
pub type Hour = BTreeMap<String, Vec<Trades>>;

/// The usual price in these deals, without those that are far off.
fn usual_price(deals: &[Trades]) -> Option<f64> {
    let mut sorted: Vec<&Trades> = deals.iter().filter(|d| d.count > 0.0 && d.value > 0.0).collect();
    sorted.sort_by(|a, b| (a.value / a.count).total_cmp(&(b.value / b.count)));
    let half = sorted.iter().map(|d| d.weight).sum::<f64>() / 2.0;
    let mut sum = 0.0;
    let middle = sorted.iter().find(|d| {
        sum += d.weight;
        sum >= half
    })?;
    let middle = middle.value / middle.count;
    let (mut price, mut weight) = (0.0, 0.0);
    for deal in sorted {
        let own = deal.value / deal.count;
        if (middle / USUAL..=middle * USUAL).contains(&own) {
            price += own * deal.weight;
            weight += deal.weight;
        }
    }
    Some(price / weight)
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Traded {
    /// In Exalted Orbs.
    pub price: f64,
    pub per_hour: f64,
    #[serde(skip)]
    pub reliability: Reliability,
    /// Seconds since 1970, the start of the newest hour that counts.
    pub time: u64,
}

/// The trades of one league, by the start of the hour and the English name of the item.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Exchange {
    hours: BTreeMap<u64, Hour>,
}

/// The digest of an hour, or None while the site does not have it yet.
pub fn read_hour(answer: &Value, hour: u64, league: &str) -> Option<Hour> {
    let markets = answer["markets"].as_array()?;
    if answer["next_change_id"].as_u64()? <= hour {
        return None;
    }
    // Item, amount, currency, amount
    let mut deals: Vec<(&str, f64, &str, f64)> = Vec::new();
    for market in markets.iter().filter(|m| m["league"] == league) {
        let pair: Vec<&str> = market["market_pair"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let &[a, b] = pair.as_slice() else { continue };
        let volume = |id: &str| market["volume_traded"][id].as_f64().unwrap_or(0.0);
        let (Some(name_a), Some(name_b)) = (name(a), name(b)) else { continue };
        if volume(a) > 0.0 && volume(b) > 0.0 {
            deals.push((name_a, volume(a), name_b, volume(b)));
            deals.push((name_b, volume(b), name_a, volume(a)));
        }
    }
    // The two currencies nearly everything is paid with get their own price first
    let sum = |item: &str, with: &str| {
        let deals = deals.iter().filter(|d| d.0 == item && d.2 == with);
        deals.fold((0.0, 0.0), |sum, d| (sum.0 + d.1, sum.1 + d.3))
    };
    let rate = |item: &str, with: &str| Some(sum(item, with)).filter(|s| s.0 > 0.0).map(|s| s.1 / s.0);
    let (divine, chaos) = ("Divine Orb", "Chaos Orb");
    let exalted = "Exalted Orb";
    // How much a rate tells, which for a detour is what its thinner market does
    let weight = |item: &str, with: &str| Some(sum(item, with)).map_or(0.0, |s| s.0.min(s.1));
    let detour = |a: &str, over: &str| weight(a, over).min(weight(over, exalted));
    let best = |direct: Option<f64>, own: f64, over: Option<f64>, other: f64| {
        // One mistaken deal must not set the price of everything that is paid with the currency
        let is_thin = own < MARKET && other > own;
        let found = if is_thin { over.map(|r| (r, other)) } else { direct.map(|r| (r, own)) };
        found.or(direct.map(|r| (r, own))).or(over.map(|r| (r, other)))
    };
    let over_chaos = || Some(rate(chaos, exalted)? * rate(divine, chaos)?);
    let over_divines = || Some(rate(divine, exalted)? * rate(chaos, divine)?);
    let divine_rate = best(rate(divine, exalted), weight(divine, exalted), over_chaos(), detour(divine, chaos));
    let chaos_rate = best(rate(chaos, exalted), weight(chaos, exalted), over_divines(), detour(chaos, divine));
    let worth = |currency: &str| match currency {
        "Exalted Orb" => Some((Currency::Exalted, (1.0, f64::INFINITY))),
        "Divine Orb" => Some((Currency::Divine, divine_rate?)),
        "Chaos Orb" => Some((Currency::Chaos, chaos_rate?)),
        _ => None,
    };
    let mut out = Hour::new();
    for (item, count, currency, paid) in deals {
        // The price of an Exalted Orb in Exalted Orbs says nothing
        let Some((paid_with, (worth, known))) = worth(currency).filter(|_| item != exalted) else { continue };
        // A price is no better known than the currency it was paid with
        let weight = count.min(paid).min(known);
        out.entry(item.to_owned()).or_default().push(Trades { count, value: paid * worth, weight, paid_with });
    }
    Some(out)
}

fn name(id: &str) -> Option<&'static str> {
    NAMES.get(id.strip_prefix("Metadata/Items/")?).map(String::as_str)
}

pub fn url(hour: u64) -> String {
    format!("{URL}{hour}")
}

/// How far an hour can be from the wanted age and still stand for it.
fn slack(age: u64) -> u64 {
    if age >= 6 { (age / 6).max(1) } else { 0 }
}

impl Exchange {
    /// The hours worth loading, the most useful first. Forgets hours from the future, which only a wrong clock or a
    /// damaged file can bring.
    pub fn missing(&mut self, now: u64) -> Vec<u64> {
        // The site publishes an hour some minutes after its end
        let newest = (now.saturating_sub(5 * 60) / HOUR).saturating_sub(1);
        self.hours.retain(|hour, _| *hour <= now);
        let has = |age: &u64| {
            let slack = slack(*age);
            (age.saturating_sub(slack)..=age + slack).any(|a| self.hours.contains_key(&(newest.saturating_sub(a) * HOUR)))
        };
        WANTED.iter().filter(|age| !has(age)).map(|age| newest.saturating_sub(*age) * HOUR).collect()
    }

    /// Adds an hour, and drops what is too old or closer together than a trend needs.
    pub fn add(&mut self, hour: u64, trades: Hour) {
        self.hours.insert(hour, trades);
        let newest = *self.hours.keys().next_back().expect("an hour was just added");
        let ages: Vec<u64> = self.hours.keys().map(|time| (newest - time) / HOUR).collect();
        // What `missing` would ask for again stays
        let nearest = |wanted: &u64| ages.iter().copied().min_by_key(|age| age.abs_diff(*wanted));
        let wanted: BTreeSet<u64> = WANTED.iter().filter_map(nearest).collect();
        self.hours.retain(|time, _| {
            let age = (newest - time) / HOUR;
            age <= 48 || age <= DETAILED && (time / HOUR).is_multiple_of(6) || age <= OLDEST && ((time / HOUR).is_multiple_of(24) || wanted.contains(&age))
        });
    }

    /// The start of the newest hour.
    pub fn newest(&self) -> Option<u64> {
        self.hours.keys().next_back().copied()
    }

    /// Whether the prices are those of now, and not the ones from the last time Devisio ran.
    pub fn is_current(&self, now: u64) -> bool {
        self.newest().is_some_and(|newest| now < newest + CURRENT)
    }

    /// Everything that was traded in the hours that still count.
    pub fn names(&self) -> BTreeSet<String> {
        let from = self.newest().unwrap_or(0).saturating_sub(WINDOW * HOUR);
        self.hours.range(from..).flat_map(|(_, trades)| trades.keys().cloned()).collect()
    }

    pub fn trend(&self, item: &str) -> Option<Trend> {
        trend(self.history(item))
    }

    /// What one of each currency is worth in Exalted Orbs, by its trade id.
    pub fn rates(&self) -> HashMap<String, f64> {
        let rate = |name: &str| self.price(name).filter(|p| p.reliability != Reliability::Low).map(|p| p.price);
        english().goods().filter_map(|base| Some((base.trade_tag.clone()?, rate(&base.ref_name)?))).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.hours.is_empty()
    }

    /// The currency that most of the value is paid with. The same goods often cost much less for Exalted Orbs, where
    /// sellers in a hurry give them away one by one, so a mix of the markets would be a price that no one pays.
    ///
    /// Players also hand over riches with a deal that no price explains, such as 175 Divine Orbs for a cheap essence. So a
    /// currency only counts when it is used in at least half as many hours as the most common one, and its best hour is left
    /// out where there are enough others.
    fn main_market(&self, item: &str) -> Option<Currency> {
        #[derive(Default)]
        struct Market {
            hours: usize,
            weight: f64,
            value: f64,
            best: f64,
        }
        let mut markets: BTreeMap<Currency, Market> = BTreeMap::new();
        // Only the hours a price can come from, since goods move from one currency to the other as they rise and fall
        let from = self.newest()?.saturating_sub(WINDOW * HOUR);
        for deal in self.hours.range(from..).filter_map(|(_, trades)| trades.get(item)).flatten() {
            let market = markets.entry(deal.paid_with).or_default();
            market.hours += 1;
            market.weight += deal.weight;
            market.value += deal.value;
            market.best = market.best.max(deal.value);
        }
        let most = markets.values().map(|m| m.hours).max()?;
        let value = |m: &Market| if most >= SEVERAL { m.value - m.best } else { m.value };
        let real = markets.iter().filter(|(_, m)| m.weight >= MARKET && m.hours * 2 >= most).max_by(|a, b| value(a.1).total_cmp(&value(b.1)));
        let common = || markets.iter().max_by(|a, b| a.1.hours.cmp(&b.1.hours).then(a.1.weight.total_cmp(&b.1.weight)));
        real.or_else(common).map(|(currency, _)| *currency)
    }

    /// The English name of the currency a seller should ask for.
    pub fn paid_with(&self, item: &str) -> Option<&'static str> {
        Some(match self.main_market(item)? {
            Currency::Exalted => "Exalted Orb",
            Currency::Divine => "Divine Orb",
            Currency::Chaos => "Chaos Orb",
        })
    }

    /// The price from the newest hours that together have enough trades.
    pub fn price(&self, item: &str) -> Option<Traded> {
        self.price_at(item, self.main_market(item)?, self.newest()?)
    }

    fn price_at(&self, item: &str, market: Currency, until: u64) -> Option<Traded> {
        let (mut deals, mut others, mut weight, mut count, mut hours, mut time) = (Vec::new(), Vec::<&Trades>::new(), 0.0, 0.0, 0.0, None);
        for (hour, trades) in self.hours.range(until.saturating_sub(WINDOW * HOUR)..=until).rev() {
            hours += 1.0;
            let Some(trades) = trades.get(item) else { continue };
            count += trades.iter().map(|d| d.count).sum::<f64>();
            let before = deals.len();
            let freshness = 0.5f64.powf((until - hour) as f64 / HOUR as f64 / HALF_LIFE);
            for deal in trades.iter().filter(|d| d.paid_with == market) {
                weight += deal.weight;
                deals.push(Trades { weight: deal.weight * freshness, ..*deal });
            }
            others.extend(trades.iter().filter(|d| d.paid_with != market));
            time = time.or((deals.len() > before).then_some(*hour));
            if weight >= ENOUGH {
                break;
            }
        }
        let is_recent = deals.iter().map(|d| d.weight).sum::<f64>() >= weight / 2.0;
        let reliability = match weight {
            ENOUGH.. if is_recent => Reliability::High,
            MARKET.. => Reliability::Medium,
            _ => Reliability::Low,
        };
        let price = usual_price(&deals)?;
        let sold: f64 = deals.iter().map(|d| d.count).sum();
        let is_disputed = [Currency::Exalted, Currency::Chaos, Currency::Divine].into_iter().any(|currency| {
            let there: Vec<Trades> = others.iter().filter(|d| d.paid_with == currency).map(|d| **d).collect();
            let is_real = there.iter().map(|d| d.count).sum::<f64>() * 2.0 >= sold;
            is_real && usual_price(&there).is_some_and(|other| !(1.0 / DISPUTED..=DISPUTED).contains(&(other / price)))
        });
        let reliability = if is_disputed { reliability.min(Reliability::Medium) } else { reliability };
        Some(Traded { price, per_hour: count / hours, reliability, time: time? })
    }

    /// The items whose price changed most within a day, the largest rise first. Rarely traded ones are left out.
    pub fn movers(&self) -> Vec<(String, Traded, f64)> {
        let Some((newest, trades)) = self.hours.last_key_value() else { return Vec::new() };
        let Some((before, _)) = self.hours.range(newest.saturating_sub(30 * HOUR)..=newest.saturating_sub(20 * HOUR)).next_back() else { return Vec::new() };
        let change = |item: &String| {
            let (now, then) = (self.price(item)?, self.price_at(item, self.main_market(item)?, *before)?);
            let is_common = now.reliability == Reliability::High && then.reliability == Reliability::High;
            is_common.then(|| (item.clone(), now, (now.price / then.price - 1.0) * 100.0))
        };
        let mut found: Vec<_> = trades.keys().filter_map(change).collect();
        found.sort_by(|a, b| b.2.total_cmp(&a.2));
        found
    }

    /// The price at each known hour with trades, the oldest first.
    pub fn history(&self, item: &str) -> Vec<(u64, f64)> {
        let Some(market) = self.main_market(item) else { return Vec::new() };
        let is_traded = |trades: &Hour| trades.get(item).is_some_and(|t| t.iter().any(|d| d.paid_with == market));
        let hours = self.hours.iter().filter(|(_, trades)| is_traded(trades));
        hours.filter_map(|(time, _)| Some((*time, self.price_at(item, market, *time)?.price))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CHAOS: &str = "Metadata/Items/Currency/CurrencyRerollRare";
    const DIVINE: &str = "Metadata/Items/Currency/CurrencyModValues";
    const EXALTED: &str = "Metadata/Items/Currency/CurrencyAddModToRare";
    const HOUR_1: u64 = 1_798_444_800;

    fn market(league: &str, a: (&str, u64), b: (&str, u64)) -> Value {
        json!({ "league": league, "market_pair": [a.0, b.0], "volume_traded": { a.0: a.1, b.0: b.1 } })
    }

    #[test]
    fn a_gift_that_looks_like_a_deal_sets_no_price() {
        let essence = "Metadata/Items/Currency/CurrencyUpgradeToRare";
        let name = name(essence).unwrap();
        let mut exchange = Exchange::default();
        for i in 0..6 {
            let mut markets = vec![market("L", (DIVINE, 100), (EXALTED, 30_000)), market("L", (essence, 5), (EXALTED, 50))];
            if i == 2 {
                markets.push(market("L", (essence, 10), (DIVINE, 1750)));
            }
            let hour = HOUR_1 + i * HOUR;
            let answer = json!({ "next_change_id": hour + HOUR, "markets": markets });
            exchange.add(hour, read_hour(&answer, hour, "L").unwrap());
        }
        assert_eq!(exchange.paid_with(name), Some("Exalted Orb"));
        assert!((exchange.price(name).unwrap().price - 10.0).abs() < 1e-9);
    }

    #[test]
    fn works_out_prices_from_trades() {
        let markets = [
            market("L", (DIVINE, 10), (EXALTED, 3000)),
            market("L", (CHAOS, 200), (DIVINE, 10)),
            market("L", ("Metadata/Items/Currency/CurrencyUpgradeToRare", 40), (EXALTED, 60)),
            market("Other", (DIVINE, 10), (EXALTED, 10)),
        ];
        let answer = json!({ "next_change_id": HOUR_1 + HOUR, "markets": markets });
        let trades = read_hour(&answer, HOUR_1, "L").unwrap();
        let mut exchange = Exchange::default();
        exchange.add(HOUR_1, trades);
        // 10 for 3000 Exalted Orbs directly, and 10 more for Chaos Orbs of the same value
        assert_eq!(exchange.price("Divine Orb").unwrap().price, 300.0);
        assert_eq!(exchange.price("Chaos Orb").unwrap().price, 15.0);
        assert_eq!(exchange.price("Orb of Alchemy").unwrap().price, 1.5);
        assert_eq!(exchange.price("Exalted Orb"), None);
        // Not published yet
        assert_eq!(read_hour(&json!({ "next_change_id": HOUR_1, "markets": [] }), HOUR_1, "L"), None);
    }

    #[test]
    fn one_mistaken_deal_does_not_set_the_rate_of_a_currency() {
        const ESSENCE: &str = "Metadata/Items/Currency/CurrencyGreaterEssenceCold";
        let price = |markets: &[Value]| {
            let answer = json!({ "next_change_id": HOUR_1 + HOUR, "markets": markets });
            let mut exchange = Exchange::default();
            exchange.add(HOUR_1, read_hour(&answer, HOUR_1, "L").unwrap());
            let price = exchange.price(NAMES["Currency/CurrencyGreaterEssenceCold"].as_str()).unwrap();
            (price.price, price.reliability)
        };
        let paid = market("L", (ESSENCE, 400), (DIVINE, 40));
        let mistake = market("L", (DIVINE, 1), (EXALTED, 10));
        let real = [market("L", (DIVINE, 500), (CHAOS, 10_000)), market("L", (CHAOS, 10_000), (EXALTED, 150_000))];
        assert_eq!(price(&[paid.clone(), mistake.clone(), real[0].clone(), real[1].clone()]), (30.0, Reliability::High));
        // Without another way to the rate, nothing that hangs on it is sure
        assert_eq!(price(&[paid, mistake]), (1.0, Reliability::Low));
    }

    #[test]
    fn follows_goods_to_another_currency() {
        let trades = |count: f64, price: f64, paid_with| Trades { count, value: count * price, weight: count, paid_with };
        let mut exchange = Exchange::default();
        let mut add = |age: u64, all: Trades| exchange.add(HOUR_1 - age * HOUR, Hour::from([("X".to_owned(), vec![all])]));
        add(120, trades(5000.0, 300.0, Currency::Divine));
        add(1, trades(1000.0, 20.0, Currency::Exalted));
        add(0, trades(1000.0, 20.0, Currency::Exalted));
        assert_eq!(exchange.price("X").unwrap().price, 20.0);
        assert_eq!(exchange.paid_with("X"), Some("Exalted Orb"));
    }

    #[test]
    fn loads_little_as_time_goes_on() {
        let mut exchange = Exchange::default();
        let start = HOUR_1 + HOUR + 600;
        let mut load = |now: u64| {
            let missing = exchange.missing(now);
            missing.iter().for_each(|hour| exchange.add(*hour, Hour::new()));
            missing.len()
        };
        assert_eq!(load(start), WANTED.len());
        let loaded: usize = (1..=300).map(|hour| load(start + hour * HOUR)).sum();
        // One an hour, and few to fill gaps
        assert!((300..330).contains(&loaded), "{loaded}");
        // A clock that is set back settles at once
        for behind in 1..12 {
            load(start + (300 - behind) * HOUR);
            assert_eq!(load(start + (300 - behind) * HOUR), 0, "{behind}");
        }
        // As does one that was far ahead
        load(start + 90_000 * HOUR);
        load(start);
        assert_eq!(load(start), 0);
        assert_eq!(exchange.newest(), Some(HOUR_1));
    }

    fn deals(all: &[(f64, f64)]) -> Hour {
        let trades = |&(count, price): &(f64, f64)| Trades { count, value: count * price, weight: count, paid_with: Currency::Exalted };
        Hour::from([("X".to_owned(), all.iter().map(trades).collect())])
    }

    #[test]
    fn looks_back_when_little_was_traded() {
        let mut exchange = Exchange::default();
        exchange.add(HOUR_1, deals(&[(1000.0, 5.0)]));
        exchange.add(HOUR_1 + HOUR, deals(&[(100.0, 10.0)]));
        // Enough trade of now beats that of before
        assert_eq!(exchange.price("X").unwrap().price, 10.0);
        // One deal says little, and this one is a mistake
        exchange.add(HOUR_1 + 2 * HOUR, deals(&[(1.0, 500.0)]));
        let price = exchange.price("X").unwrap();
        assert_eq!((price.price, price.reliability, price.time), (10.0, Reliability::High, HOUR_1 + 2 * HOUR));
        assert_eq!(exchange.history("X").len(), 3);
        // A real rise shows at once
        exchange.add(HOUR_1 + 3 * HOUR, deals(&[(40.0, 25.0)]));
        assert_eq!(exchange.price("X").unwrap().price, 25.0);
    }

    /// The price after ten hours with one price and five with another, each with two deals.
    fn after_a_move(before: f64, after: f64) -> (f64, Reliability) {
        let mut exchange = Exchange::default();
        (0..15).for_each(|n| exchange.add(HOUR_1 + n * HOUR, deals(&[(2.0, if n < 10 { before } else { after })])));
        let price = exchange.price("X").unwrap();
        (price.price, price.reliability)
    }

    #[test]
    fn follows_the_price_of_goods_that_are_rarely_traded() {
        let (rise, reliability) = after_a_move(100.0, 170.0);
        assert!((150.0..170.0).contains(&rise), "{rise}");
        assert_eq!(reliability, Reliability::Medium, "most of the deals are old");
        let (fall, _) = after_a_move(200.0, 100.0);
        assert!((100.0..110.0).contains(&fall), "{fall}");
    }

    #[test]
    fn old_deals_alone_are_not_a_sure_price() {
        let mut exchange = Exchange::default();
        exchange.add(HOUR_1, deals(&[(100.0, 10.0)]));
        assert_eq!(exchange.price("X").unwrap().reliability, Reliability::High);
        exchange.add(HOUR_1 + 9 * HOUR, Hour::new());
        let price = exchange.price("X").unwrap();
        assert!((price.price - 10.0).abs() < 1e-9 && price.reliability == Reliability::Medium, "{price:?}");
    }

    #[test]
    fn leaves_out_mistakes_of_buyers() {
        // Real deals: 59 essences for 19 Exalted Orbs, and 71 for 2 Divine Orbs
        const ESSENCE: &str = "Metadata/Items/Currency/CurrencyGreaterEssenceCold";
        let markets = [
            market("L", (DIVINE, 1000), (EXALTED, 350_000)),
            market("L", (ESSENCE, 59), (EXALTED, 19)),
            market("L", (DIVINE, 2), (ESSENCE, 71)),
        ];
        let answer = json!({ "next_change_id": HOUR_1 + HOUR, "markets": markets });
        let mut exchange = Exchange::default();
        exchange.add(HOUR_1, read_hour(&answer, HOUR_1, "L").unwrap());
        let price = exchange.price("Greater Essence of Ice").unwrap().price;
        assert!((0.32..0.33).contains(&price), "{price}");
    }

    #[test]
    fn follows_the_market_with_most_of_the_value() {
        let deal = |count, price: f64, paid_with| Trades { count, value: count * price, weight: count, paid_with };
        let mut exchange = Exchange::default();
        let mut hour = |age, all: &[Trades]| exchange.add(HOUR_1 - age * HOUR, Hour::from([("X".to_owned(), all.to_vec())]));
        // Real deals with Xipocado's Soul Core of Dominion
        hour(2, &[deal(460.0, 16.0, Currency::Chaos), deal(32.0, 6.2, Currency::Exalted)]);
        hour(1, &[deal(2.0, 16.9, Currency::Chaos), deal(135.0, 1.4, Currency::Exalted)]);
        let price = exchange.price("X").unwrap();
        assert!((15.9..16.1).contains(&price.price) && price.reliability == Reliability::High, "{price:?}");
        assert_eq!(exchange.history("X").len(), 2);
        // Real deals with a Body Rune: nearly as many pay a quarter with another currency
        let mut exchange = Exchange::default();
        for age in 0..3 {
            let deals = vec![deal(40.0, 75.0, Currency::Chaos), deal(83.0, 17.8, Currency::Exalted)];
            exchange.add(HOUR_1 - age * HOUR, Hour::from([("Y".to_owned(), deals)]));
        }
        assert_eq!(exchange.price("Y").unwrap().reliability, Reliability::Medium);
    }

    #[test]
    fn loads_only_what_it_needs() {
        let mut exchange = Exchange::default();
        let now = HOUR_1 + 30 * 60;
        let first = exchange.missing(now);
        assert_eq!((first.len(), first[0]), (WANTED.len(), HOUR_1 - HOUR));
        for hour in first {
            exchange.add(hour, Hour::new());
        }
        assert!(exchange.missing(now).is_empty());
        assert!(exchange.is_current(now) && exchange.is_current(now + HOUR));
        assert!(!exchange.is_current(now + 2 * HOUR) && !Exchange::default().is_current(now));
        // An hour later the old ones still do for the trend
        assert_eq!(exchange.missing(now + HOUR), [HOUR_1]);
    }

    #[test]
    fn knows_the_names_of_the_game() {
        for (id, expected) in [(CHAOS, "Chaos Orb"), (DIVINE, "Divine Orb"), (EXALTED, "Exalted Orb")] {
            assert_eq!(name(id), Some(expected));
        }
    }
}
