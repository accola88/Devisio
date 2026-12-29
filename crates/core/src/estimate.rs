//! Works out what an item is worth from the asking prices of similar items.

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub seller: String,
    /// In Exalted Orbs.
    pub price: f64,
    /// Seconds since the item was listed at this price.
    pub age: f64,
    /// The buyer gets it without the seller, so the price is real.
    pub instant: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reliability {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Estimate {
    /// Undercuts nearly everyone, for a quick sale.
    pub quick: f64,
    pub fair: f64,
    /// For sellers with patience.
    pub high: f64,
    pub reliability: Reliability,
    pub sellers: usize,
    /// Sellers left out as likely price fixing.
    pub left_out: usize,
}

const MIN_SELLERS: usize = 3;
/// An ask below this share of the median that no one can buy at once is likely price fixing.
const FIXING_SHARE: f64 = 0.4;
/// One seller far below the next is a mistake or bait: such an item is gone or never for sale.
const GAP: f64 = 0.5;
/// More matches than this mean a broad search, whose cheapest items are often worse than the user's.
const BROAD: usize = 1000;
const HOUR: f64 = 3600.0;

/// `matched` is how many listings the search found, of which `asks` are the cheapest.
pub fn estimate(asks: &[Ask], matched: usize) -> Option<Estimate> {
    let mut found = weigh(asks, matched)?;
    // Who has to answer first can ask for anything, and with enough of them the bait is the median
    if asks.iter().filter(|a| a.instant).count() * 2 < asks.len() {
        found.reliability = found.reliability.min(Reliability::Medium);
        let mut prices: Vec<f64> = asks.iter().map(|a| a.price).filter(|p| *p >= found.quick && p.is_finite()).collect();
        prices.sort_by(f64::total_cmp);
        if prices.windows(2).any(|p| p[0] < p[1] * FIXING_SHARE) {
            found.reliability = Reliability::Low;
        }
    }
    Some(found)
}

fn weigh(asks: &[Ask], matched: usize) -> Option<Estimate> {
    let mut cheapest: HashMap<&str, &Ask> = HashMap::new();
    for ask in asks.iter().filter(|a| a.price > 0.0 && a.price.is_finite()) {
        let best = cheapest.entry(&ask.seller).or_insert(ask);
        if ask.price < best.price {
            *best = ask;
        }
    }
    let mut sellers: Vec<&Ask> = cheapest.into_values().collect();
    sellers.sort_by(|a, b| a.price.total_cmp(&b.price).then_with(|| a.seller.cmp(&b.seller)));
    let all = sellers.len();
    let median = sellers.get(all / 2)?.price;
    sellers.retain(|a| a.instant || a.price >= median * FIXING_SHARE);
    if sellers.len() > MIN_SELLERS && sellers[0].price < sellers[1].price * GAP {
        sellers.remove(0);
    }
    if sellers.len() < MIN_SELLERS {
        return None;
    }

    // An older ask counts more, since no one bought at its price. What is old depends on how fast the item sells
    let mut ages: Vec<f64> = sellers.iter().map(|a| a.age.max(0.0)).collect();
    ages.sort_by(f64::total_cmp);
    let half = ages[ages.len() / 2].clamp(HOUR / 4.0, 12.0 * HOUR);
    let weights: Vec<f64> = sellers.iter().map(|a| a.age.max(0.0) / (a.age.max(0.0) + half)).collect();
    let total: f64 = weights.iter().sum();
    let price_at = |share: f64| {
        let mut sum = 0.0;
        let hit = weights.iter().position(|w| {
            sum += w;
            sum >= total * share
        });
        sellers[hit.unwrap_or(0)].price
    };
    // Never the cheapest seller alone
    let fair = price_at(0.25).max(sellers[1].price);
    // Of three sellers none is left out, but one far below the others still says nothing
    let quick = if sellers[0].price < sellers[1].price * GAP { fair } else { price_at(0.1).min(fair) };
    let high = price_at(0.5).max(fair);
    let spread = high / quick;
    // With more sellers behind them, even a few who ask nearly the same tell the price
    let is_clear = sellers.len() >= 8 && asks.len() < matched && sellers[sellers.len() - 1].price <= sellers[0].price * 1.1;
    let reliability = if (sellers.len() >= 15 && spread <= 1.25 || is_clear) && matched <= BROAD {
        Reliability::High
    } else if sellers.len() >= 8 && spread <= 3.0 {
        Reliability::Medium
    } else {
        Reliability::Low
    };
    Some(Estimate { quick, fair, high, reliability, sellers: sellers.len(), left_out: all - sellers.len() })
}

/// The going rate of a currency from the offers of the exchange: the middle of the price range on which most of the
/// cheap offers agree. A rarely traded currency often has more bait and joke offers than real ones.
pub fn exchange_rate(mut rates: Vec<f64>) -> Option<f64> {
    rates.retain(|r| r.is_finite() && *r > 0.0);
    rates.sort_by(f64::total_cmp);
    rates.truncate(15);
    let mut best: &[f64] = &[];
    for (start, low) in rates.iter().enumerate() {
        let near = rates[start..].partition_point(|r| *r <= low * 1.5);
        if near > best.len() {
            best = &rates[start..start + near];
        }
    }
    best.get(best.len() / 2).copied()
}

/// Like `estimate`, for goods of the exchange. The answer has every offer there, not only the cheapest.
pub fn estimate_goods(asks: &[Ask]) -> Option<Estimate> {
    let rate = exchange_rate(asks.iter().map(|a| a.price).collect())?;
    let serious: Vec<Ask> = asks.iter().filter(|a| (rate * 0.5..=rate * 3.0).contains(&a.price)).cloned().collect();
    let cheap = asks.iter().filter(|a| a.price < rate * 0.5).count();
    let mut found = weigh(&serious, serious.len())?;
    found.left_out += cheap;
    // So many cheap offers may be the real price after all
    if found.left_out * 3 > found.sellers {
        found.reliability = Reliability::Low;
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asks(prices: &[f64]) -> Vec<Ask> {
        let ask = |(i, p): (usize, &f64)| Ask { seller: format!("s{i}"), price: *p, age: 5.0 * HOUR, instant: false };
        prices.iter().enumerate().map(ask).collect()
    }

    #[test]
    fn needs_three_sellers() {
        assert_eq!(estimate(&asks(&[10.0, 11.0]), 2), None);
        let same: Vec<Ask> = asks(&[10.0; 9]).into_iter().map(|a| Ask { seller: "one".into(), ..a }).collect();
        assert_eq!(estimate(&same, 9), None);
    }

    #[test]
    fn leaves_out_price_fixing() {
        let e = estimate(&asks(&[1.0, 1.0, 50.0, 52.0, 55.0, 55.0, 60.0, 60.0, 65.0, 70.0]), 10).unwrap();
        assert_eq!(e.left_out, 2);
        assert!(e.quick >= 50.0 && e.quick <= e.fair && e.fair <= e.high, "{e:?}");
    }

    #[test]
    fn leaves_out_one_seller_far_below_the_rest() {
        let mut list = asks(&[20.0, 45.0, 46.0, 48.0, 50.0]);
        list[0].instant = true;
        let e = estimate(&list, 5).unwrap();
        assert_eq!((e.left_out, e.quick), (1, 45.0));
        let mut few = asks(&[1.0, 50.0, 55.0]);
        few.iter_mut().for_each(|a| a.instant = true);
        assert_eq!(estimate(&few, 3).unwrap().quick, 50.0);
    }

    #[test]
    fn rates_how_reliable_the_price_is() {
        let asks = |prices: &[f64]| asks(prices).into_iter().map(|a| Ask { instant: true, ..a }).collect::<Vec<_>>();
        assert_eq!(estimate(&asks(&[10.0; 16]), 40).unwrap().reliability, Reliability::High);
        assert_eq!(estimate(&asks(&[10.0; 16]), 5000).unwrap().reliability, Reliability::Medium);
        assert_eq!(estimate(&asks(&[10.0; 4]), 4).unwrap().reliability, Reliability::Low);
        // Ten who agree are as good as twenty, but not when they are all there is
        assert_eq!(estimate(&asks(&[10.0; 10]), 40).unwrap().reliability, Reliability::High);
        assert_eq!(estimate(&asks(&[10.0; 10]), 10).unwrap().reliability, Reliability::Medium);
    }

    #[test]
    fn doubts_sellers_who_have_to_answer_first() {
        assert_eq!(estimate(&asks(&[10.0; 16]), 40).unwrap().reliability, Reliability::Medium);
        let fixed = [[1.0; 11].as_slice(), &[50.0; 9]].concat();
        assert_eq!(estimate(&asks(&fixed), 200).unwrap().reliability, Reliability::Low);
        let fewer = [[1.0; 8].as_slice(), &[50.0; 12]].concat();
        let e = estimate(&asks(&fewer), 200).unwrap();
        assert_eq!((e.fair, e.reliability), (50.0, Reliability::Medium));
    }

    #[test]
    fn rate_ignores_the_expensive_end() {
        let rate = exchange_rate(vec![20.0, 24.0, 24.0, 25.0, 25.0, 26.0, 500.0]).unwrap();
        assert_eq!(rate, 25.0);
        assert_eq!(exchange_rate(vec![]), None);
    }

    /// The real offers for an Orb of Alchemy on a day with little trade.
    const THIN: &[f64] = &[1.0, 1.0, 2.0, 5.0, 20.0, 50.0, 250.0, 5555.0, 5555.0, 9999.0, 9_999_999.0, 99_999_999.0];

    #[test]
    fn ignores_joke_offers_of_a_thin_market() {
        assert_eq!(exchange_rate(THIN.to_vec()), Some(1.0));
        let e = estimate_goods(&asks(THIN)).unwrap();
        assert_eq!((e.sellers, e.left_out), (3, 0));
        assert!(e.high <= 2.0, "{e:?}");
    }

    #[test]
    fn ignores_bait_below_the_going_rate() {
        let offers = [100.0, 120.0, 398.0, 400.0, 400.0, 401.0, 402.0, 405.0, 410.0];
        assert_eq!(exchange_rate(offers.to_vec()), Some(401.0));
        assert_eq!(estimate_goods(&asks(&offers)).unwrap().left_out, 2);

        let split = [1.0, 1.0, 2.0, 5.0, 7.4, 9.0, 18.0, 18.0, 18.0, 18.5, 18.5, 20.0, 20.0, 36.0];
        assert_eq!(estimate_goods(&asks(&split)).unwrap().reliability, Reliability::Low);
    }
}
