//! Prices the user saw before, and where they are going.

use crate::item::{Item, Rarity, GEM};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const HOUR: u64 = 3600;
/// Checks of the same item within this time add nothing.
const SPACING: u64 = 10 * 60;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// Seconds since 1970.
    pub time: u64,
    pub league: String,
    pub key: String,
    /// In Exalted Orbs.
    pub fair: f64,
    pub sellers: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Trend {
    /// The change in percent.
    pub change: f64,
    /// How many hours ago the price was the one it is compared with.
    pub hours: u64,
    /// All known prices, oldest first, as time and price.
    pub points: Vec<(u64, f64)>,
}

/// Names what can have a price history. Two rare items are never the same, so they have none. The search is part of the
/// name, since a unique with better rolls, or a gem with more quality, has another price.
pub fn key(item: &Item, query: &Value) -> Option<String> {
    let name = &item.info.ref_name;
    // FNV-1a, which stays the same in all versions
    let hash = || query.to_string().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    if let Some(tag) = item.info.trade_tag.as_ref().filter(|_| item.is_goods()) {
        Some(format!("goods:{tag}"))
    } else if item.rarity == Some(Rarity::Unique) && !item.unidentified {
        Some(format!("unique:{name}:{:016x}", hash()))
    } else if item.in_category(GEM) {
        Some(format!("gem:{name}:{:016x}", hash()))
    } else {
        None
    }
}

#[derive(Default)]
pub struct History {
    points: Vec<Point>,
}

impl History {
    pub fn new(points: Vec<Point>) -> Self {
        Self { points }
    }

    fn of<'a>(&'a self, league: &'a str, key: &'a str) -> impl DoubleEndedIterator<Item = &'a Point> {
        self.points.iter().filter(move |p| p.league == league && p.key == key)
    }

    /// Adds a price. Returns false when the last one is too fresh to add another. One from the future does not count.
    pub fn add(&mut self, point: &Point) -> bool {
        let is_new = self.of(&point.league, &point.key).next_back().is_none_or(|last| last.time > point.time || last.time + SPACING <= point.time);
        if is_new {
            self.points.push(point.clone());
        }
        is_new
    }

    pub fn trend(&self, league: &str, key: &str) -> Option<Trend> {
        trend(self.of(league, key).map(|p| (p.time, p.fair)).collect())
    }
}

/// Compares the newest price with the one about a day before, or with the oldest if that is younger.
pub fn trend(points: Vec<(u64, f64)>) -> Option<Trend> {
    let &(now, price) = points.last()?;
    let age = |time: u64| now.saturating_sub(time);
    let before = points.iter().filter(|(time, _)| age(*time) >= HOUR).min_by_key(|(time, _)| age(*time).abs_diff(24 * HOUR));
    let &(time, old) = before?;
    Some(Trend { change: (price / old - 1.0) * 100.0, hours: age(time) / HOUR, points })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(hours: u64, fair: f64) -> Point {
        Point { time: 1_000_000 + hours * HOUR, league: "L".into(), key: "goods:divine".into(), fair, sellers: 9 }
    }

    #[test]
    fn compares_with_the_day_before() {
        let mut history = History::default();
        assert!(history.add(&point(0, 100.0)));
        assert!(!history.add(&Point { time: 1_000_060, ..point(0, 500.0) }));
        assert_eq!(history.trend("L", "goods:divine"), None);
        for (hours, price) in [(20, 200.0), (47, 290.0), (48, 300.0)] {
            assert!(history.add(&point(hours, price)));
        }
        let trend = history.trend("L", "goods:divine").unwrap();
        assert_eq!((trend.change.round(), trend.hours, trend.points.len()), (50.0, 28, 4));
        assert_eq!(history.trend("Other", "goods:divine"), None);
        // After a clock that was ahead
        assert!(history.add(&point(9000, 300.0)));
        assert!(history.add(&point(60, 310.0)));
    }
}
