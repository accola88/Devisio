//! What the user sold and bought. The game tells other programs nothing about sales, so they are worked out: an item
//! with a price that is no longer in the public tabs was sold, or its owner took it out. Only the user knows which.

use crate::stash::{Asked, StashItem};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// When a tab with so many items is gone as a whole, the user made it private or removed it.
const WHOLE_TAB: usize = 4;
/// The oldest entries go when there are more.
const MOST: usize = 2000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sale {
    pub league: String,
    /// When Devisio noticed it, and when the item was still there.
    pub time: u64,
    pub after: u64,
    pub name: String,
    pub rarity: String,
    pub count: u32,
    /// For all of them.
    pub price: Asked,
    /// The price in Exalted Orbs at that time, if it was known.
    pub exalted: Option<f64>,
    /// What a Divine Orb was worth then.
    pub divine: Option<f64>,
    pub is_purchase: bool,
    /// The listing on the trade site. Empty for what the user entered.
    pub id: String,
    /// The item as the game copies it, if Devisio could read it.
    pub text: String,
}

/// The items with a price that were in the tabs before and are not any more.
pub fn vanished(before: &[StashItem], now: &[StashItem]) -> Vec<StashItem> {
    let ids: HashSet<&str> = now.iter().map(|i| i.id.as_str()).collect();
    let known: HashSet<&str> = before.iter().map(|i| i.id.as_str()).collect();
    let mut tabs: BTreeMap<&str, (usize, bool)> = BTreeMap::new();
    for item in before {
        let tab = tabs.entry(&item.tab).or_default();
        (tab.0, tab.1) = (tab.0 + 1, tab.1 || ids.contains(item.id.as_str()));
    }
    let is_hidden = |tab: &str| tabs.get(tab).is_some_and(|(count, any_left)| *count >= WHOLE_TAB && !any_left) && !now.iter().any(|i| i.tab == tab);
    // An equal item that is new is the same one in another place
    let mut new: Vec<&StashItem> = now.iter().filter(|i| !known.contains(i.id.as_str())).collect();
    let mut was_moved = |item: &StashItem| {
        let is_same = |other: &&StashItem| (&other.name, &other.text, other.count) == (&item.name, &item.text, item.count);
        new.iter().position(is_same).map(|at| new.swap_remove(at)).is_some()
    };
    let gone = before.iter().filter(|i| !ids.contains(i.id.as_str()));
    gone.filter(|i| !was_moved(i) && i.asked.as_ref().is_some_and(|a| a.amount > 0.0) && !is_hidden(&i.tab)).cloned().collect()
}

/// Adds new entries. `rate` tells what a currency is worth in Exalted Orbs.
pub fn add(sales: &mut Vec<Sale>, gone: &[StashItem], league: &str, (after, time): (u64, u64), rate: impl Fn(&str) -> Option<f64>) {
    for item in gone {
        let Some(price) = item.asked.clone().filter(|_| !sales.iter().any(|s| s.id == item.id)) else { continue };
        sales.push(Sale {
            league: league.into(),
            time,
            after,
            name: item.name.clone(),
            rarity: item.rarity.clone(),
            count: item.count,
            exalted: rate(&price.currency).map(|rate| rate * price.amount),
            price,
            divine: rate("divine"),
            is_purchase: false,
            id: item.id.clone(),
            text: item.text.clone(),
        });
    }
    let too_many = sales.len().saturating_sub(MOST);
    sales.drain(..too_many);
}

/// Takes back what is in the tabs again. Returns whether there was something.
pub fn take_back(sales: &mut Vec<Sale>, now: &[StashItem]) -> bool {
    let ids: HashSet<&str> = now.iter().map(|i| i.id.as_str()).collect();
    let count = sales.len();
    sales.retain(|s| s.id.is_empty() || !ids.contains(s.id.as_str()));
    sales.len() != count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, tab: &str, price: Option<f64>) -> StashItem {
        let asked = price.map(|amount| Asked { amount, currency: "divine".into() });
        StashItem { id: id.into(), tab: tab.into(), name: format!("Name {id}"), text: format!("Text {id}"), count: 1, asked, ..StashItem::default() }
    }

    fn ids(items: &[StashItem]) -> Vec<&str> {
        items.iter().map(|i| i.id.as_str()).collect()
    }

    #[test]
    fn finds_what_is_gone_and_had_a_price() {
        let before = [item("a", "t", Some(2.0)), item("b", "t", None), item("c", "t", Some(1.0)), item("d", "t", Some(0.0))];
        assert_eq!(ids(&vanished(&before, &before[2..3])), ["a"]);
        assert!(vanished(&before, &before).is_empty() && vanished(&[], &before).is_empty());
        // Another price or another tab is the same item
        let changed = StashItem { tab: "other".into(), ..item("a", "t", Some(9.0)) };
        assert!(vanished(&before[..1], &[changed]).is_empty());
    }

    #[test]
    fn a_moved_item_is_not_sold() {
        let twin = |id: &str| StashItem { name: "Ring".into(), text: "Ring".into(), ..item(id, "t", Some(2.0)) };
        assert!(vanished(&[twin("a")], &[twin("new")]).is_empty());
        // Of two equal ones only one is back
        assert_eq!(vanished(&[twin("a"), twin("b")], &[twin("new")]).len(), 1);
    }

    #[test]
    fn a_hidden_tab_is_not_sold_out() {
        let tab: Vec<StashItem> = ["a", "b", "c", "d"].map(|id| item(id, "shop", Some(1.0))).to_vec();
        let mut before = tab.clone();
        before.push(item("x", "other", Some(5.0)));
        assert!(vanished(&before, &before[4..]).is_empty());
        assert_eq!(vanished(&before, &tab[..1]).len(), 4);
        // Few items can be sold at once
        assert_eq!(vanished(&tab[..3], &before[4..]).len(), 3);
        // As can be all of them, when new ones are in the tab
        assert_eq!(vanished(&tab, &[item("new", "shop", None)]).len(), 4);
    }

    #[test]
    fn keeps_each_sale_once_and_takes_back_what_returns() {
        let gone = [item("a", "t", Some(2.0)), item("b", "t", Some(1.0))];
        let mut sales = Vec::new();
        let rate = |currency: &str| (currency == "divine").then_some(400.0);
        add(&mut sales, &gone, "L", (100, 200), rate);
        add(&mut sales, &gone, "L", (200, 300), rate);
        assert_eq!(sales.len(), 2);
        assert_eq!((sales[0].exalted, sales[0].after, sales[0].time), (Some(800.0), 100, 200));
        assert_eq!(sales[0].text, "Text a");
        sales.push(Sale { name: "by hand".into(), ..Sale::default() });
        assert!(take_back(&mut sales, &gone[..1]) && !take_back(&mut sales, &gone[..1]));
        assert_eq!(sales.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Name b", "by hand"]);
        let many: Vec<StashItem> = (0..MOST).map(|n| item(&format!("n{n}"), "t", Some(1.0))).collect();
        add(&mut sales, &many, "L", (0, 1), |_| None);
        assert_eq!((sales.len(), sales[0].exalted), (MOST, None));
    }
}
