//! The items in the user's own public stash tabs, as the trade site lists them. Anyone can see them there, so this
//! needs no sign-in. The searches follow Kalandra (AGPL-3.0).

use crate::estimate::Reliability;
use crate::filters::stat_filters;
use crate::grid::{self, Cells, Correction, Grid, Layout, Match, Picture};
use crate::item::{Item, Rarity};
use crate::listing_text::item_text;
use crate::lists::TradeLists;
use crate::parser::parse;
use crate::pricing::{find, reliability_name, Fit};
use crate::sales::vanished;
use crate::trade::{without_links, Search, Sellers, TradeClient, TradeError, PER_FETCH};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

/// They take 40 requests and the searches for them, more than the background may send in five minutes. The next readings
/// then go on with the ones that are new.
const MOST_ITEMS: usize = 400;
/// An account with more items than one search returns needs more searches.
const MOST_SEARCHES: usize = 12;
/// So many missing items are looked up after one reading.
const MOST_CHECKS: usize = 50;
/// No item has a higher level.
const HIGHEST_LEVEL: u32 = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StashItem {
    pub id: String,
    pub tab: String,
    pub cells: Cells,
    pub name: String,
    pub rarity: String,
    pub count: u32,
    /// As the game copies it. Empty when Devisio cannot read such an item.
    pub text: String,
    /// The English name of goods from the currency exchange, which need no search.
    pub goods: Option<String>,
    /// What the user asks for it.
    pub asked: Option<Asked>,
    /// The `Item::identity`, or 0 when Devisio cannot read the item.
    pub same: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Asked {
    pub amount: f64,
    pub currency: String,
}

#[derive(Debug, Clone, Default)]
pub struct Found {
    pub items: Vec<StashItem>,
    /// How many the site has.
    pub total: usize,
    /// Items with a price that were there the last time.
    pub gone: Vec<StashItem>,
    /// The last search, which the site wants to know with each listing.
    pub search: String,
    /// The reading stopped early, so items that are not here can still be in the stash.
    pub is_partial: bool,
}

impl Found {
    /// All items of the stash. After a reading that stopped early these are also the ones known `before`, but not what is
    /// gone or where another item is now.
    pub fn merged(self, before: Vec<StashItem>) -> Vec<StashItem> {
        let Self { mut items, gone, is_partial, .. } = self;
        if !is_partial {
            return items;
        }
        let ids: HashSet<&str> = items.iter().chain(&gone).map(|i| i.id.as_str()).collect();
        let has_place = |old: &StashItem| !items.iter().any(|i| i.tab == old.tab && overlap(&i.cells, &old.cells));
        let kept: Vec<StashItem> = before.iter().filter(|i| !ids.contains(i.id.as_str()) && has_place(i)).cloned().collect();
        items.extend(kept);
        items
    }
}

/// What an item is worth, in Exalted Orbs for one of a stack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Worth {
    pub quick: f64,
    pub fair: f64,
    pub high: f64,
    pub reliability: String,
    pub sellers: usize,
}

/// Whether an account name can be right, such as `Name#1234`.
pub fn is_account(name: &str) -> bool {
    let number = name.trim().rsplit_once('#').filter(|(name, _)| !name.is_empty());
    number.is_some_and(|(_, number)| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
}

/// Finds the listings of an account. The site returns those without a price only when asked for them.
pub fn query(account: &str, has_price: bool, levels: Option<(u32, u32)>, oldest_first: bool) -> Value {
    let mut trade = json!({ "account": { "input": account.trim() } });
    if !has_price {
        trade["sale_type"] = json!({ "option": "unpriced" });
    }
    let mut filters = json!({ "trade_filters": { "filters": trade } });
    if let Some((min, max)) = levels {
        filters["type_filters"] = json!({ "filters": { "ilvl": { "min": min, "max": max } } });
    }
    json!({
        "query": { "status": { "option": "any" }, "filters": filters },
        "sort": { "indexed": if oldest_first { "asc" } else { "desc" } },
    })
}

/// Reads one listing. `None` for one that is sold or lacks what a mark needs.
pub fn read(listing: &Value, lists: &TradeLists) -> Option<StashItem> {
    let (item, stash) = (&listing["item"], &listing["listing"]["stash"]);
    if listing["gone"] == true {
        return None;
    }
    let number = |value: &Value| value.as_u64().filter(|n| *n < 100).map(|n| n as u32);
    let cells = Cells { x: number(&stash["x"])?, y: number(&stash["y"])?, w: number(&item["w"])?, h: number(&item["h"])? };
    let word = |value: &Value| without_links(value.as_str().unwrap_or_default());
    let name = [word(&item["name"]), word(&item["typeLine"])].into_iter().filter(|n| !n.is_empty()).collect::<Vec<_>>();
    let text = item_text(item);
    let parsed = text.as_deref().and_then(|t| parse(t, lists).ok()).filter(|i| i.unknown.is_empty());
    let price = &listing["listing"]["price"];
    let asked = price["amount"].as_f64().zip(price["currency"].as_str());
    Some(StashItem {
        id: listing["id"].as_str()?.to_owned(),
        tab: stash["name"].as_str()?.to_owned(),
        cells,
        name: name.join(" "),
        rarity: item["rarity"].as_str().unwrap_or_default().to_owned(),
        count: item["stackSize"].as_u64().unwrap_or(1).clamp(1, 1_000_000) as u32,
        same: parsed.as_ref().map_or(0, Item::identity),
        goods: parsed.as_ref().filter(|i| i.is_goods()).map(|i| i.info.ref_name.clone()),
        text: text.filter(|_| parsed.is_some()).unwrap_or_default(),
        asked: asked.map(|(amount, currency)| Asked { amount, currency: currency.to_owned() }),
    })
}

type Page = (String, Vec<String>, usize);

fn overlap(a: &Cells, b: &Cells) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

fn item_level(text: &str) -> Option<u32> {
    text.lines().find_map(|line| line.strip_prefix("Item Level: ")?.parse().ok())
}

/// Collects the items of an account: the newest, the oldest, and with more of them those of each part of the item levels.
/// After an error it returns what it has, if that is anything. Those known `before` come last, so that several readings
/// that stop early still get to know every item.
pub fn collect(
    account: &str,
    lists: &TradeLists,
    before: &[StashItem],
    mut search: impl FnMut(&Value) -> Result<Page, TradeError>,
    mut fetch: impl FnMut(&str, &[String]) -> Result<Vec<Value>, TradeError>,
) -> Result<Found, TradeError> {
    let mut found = Found::default();
    let known: HashMap<&str, &StashItem> = before.iter().map(|i| (i.id.as_str(), i)).collect();
    let (mut seen, mut later) = (HashSet::new(), Vec::new());
    let mut levels: Vec<u32> = Vec::new();
    let mut take = |query: &Value, found: &mut Found, levels: &mut Vec<u32>| -> Result<(usize, usize), TradeError> {
        let (id, ids, total) = search(query)?;
        found.search.clone_from(&id);
        let count = ids.len();
        let listed = ids.into_iter().filter(|id| seen.len() < MOST_ITEMS && seen.insert(id.clone()));
        let (old, new): (Vec<String>, Vec<String>) = listed.partition(|id| known.contains_key(id.as_str()));
        levels.extend(old.iter().filter_map(|id| item_level(&known[id.as_str()].text)));
        later.extend(old);
        for part in new.chunks(PER_FETCH) {
            for listing in fetch(&id, part)? {
                levels.extend(listing["item"]["ilvl"].as_u64().map(|level| level as u32));
                found.items.extend(read(&listing, lists));
            }
        }
        Ok((count, total))
    };
    let mut work = |found: &mut Found| -> Result<(), TradeError> {
        for has_price in [false, true] {
            levels.clear();
            let (count, total) = take(&query(account, has_price, None, false), found, &mut levels)?;
            found.total += total;
            if total <= count {
                continue;
            }
            take(&query(account, has_price, None, true), found, &mut levels)?;
            if count == 0 || total <= 2 * count {
                continue;
            }
            // The levels seen so far tell where to split, so that each part fits into one search
            levels.sort_unstable();
            let parts = (total * 4 / 3 / count + 1).min(MOST_SEARCHES);
            let mut ends: Vec<u32> = (1..parts).filter_map(|n| levels.get(levels.len() * n / parts).copied()).collect();
            ends.push(HIGHEST_LEVEL);
            ends.dedup();
            let mut start = 0;
            for end in ends {
                let part = Some((start, end));
                let (count, total) = take(&query(account, has_price, part, false), found, &mut Vec::new())?;
                if total > count {
                    take(&query(account, has_price, part, true), found, &mut Vec::new())?;
                }
                start = end + 1;
            }
        }
        Ok(())
    };
    let mut result = work(&mut found);
    found.is_partial = result.is_err();
    let mut left = later.as_slice();
    while result.is_ok() && !left.is_empty() {
        let (part, rest) = left.split_at(left.len().min(PER_FETCH));
        match fetch(&found.search, part) {
            Ok(listings) => {
                found.items.extend(listings.iter().filter_map(|l| read(l, lists)));
                left = rest;
            }
            Err(e) => result = Err(e),
        }
    }
    if let Err(e) = result {
        if found.items.is_empty() {
            return Err(e);
        }
        log::warn!("only {} items of the stash: {e}", found.items.len());
        // The search has these, so they are still there
        found.items.extend(left.iter().map(|id| known[id.as_str()].clone()));
        found.total = found.total.max(found.items.len() + usize::from(found.is_partial));
    }
    Ok(found)
}

/// Reads the public stash tabs of an account. `before` is what was in them the last time.
pub fn load(client: &TradeClient, league: &str, account: &str, lists: &TradeLists, before: &[StashItem]) -> Result<Found, TradeError> {
    let mut found = collect(account, lists, before, |query| client.account_search(league, query), |id, ids| client.account_fetch(id, ids))?;
    let missing = vanished(before, &found.items);
    found.gone = confirm(missing, |ids| client.account_fetch(&found.search, ids));
    Ok(found)
}

/// Asks the site for each missing item, since a large account is not read as a whole. The rest of an answer that fails
/// counts as still there, so a sale can be missing but none is made up.
fn confirm(mut missing: Vec<StashItem>, mut fetch: impl FnMut(&[String]) -> Result<Vec<Value>, TradeError>) -> Vec<StashItem> {
    missing.truncate(MOST_CHECKS);
    let mut gone = Vec::new();
    for part in missing.chunks(PER_FETCH) {
        let ids: Vec<String> = part.iter().map(|i| i.id.clone()).collect();
        match fetch(&ids) {
            Ok(listings) => {
                let is_there = |item: &&StashItem| !listings.iter().any(|l| l["id"] == item.id.as_str() && l["gone"] != true);
                gone.extend(part.iter().filter(is_there).cloned());
            }
            Err(e) => {
                log::warn!("sales stay unknown: {e}");
                break;
            }
        }
    }
    gone
}

/// Searches what an item is worth, as the price check does before the user changes anything. `None` when there is too
/// little to compare with.
pub fn price(
    client: &TradeClient,
    league: &str,
    text: &str,
    lists: &TradeLists,
    sellers: Sellers,
    tolerance: f64,
) -> Result<Option<Worth>, TradeError> {
    match parse(text, lists) {
        Ok(item) => worth(client, league, &item, sellers, tolerance),
        Err(_) => Ok(None),
    }
}

/// The same for an item that is already read.
pub fn worth(client: &TradeClient, league: &str, item: &Item, sellers: Sellers, tolerance: f64) -> Result<Option<Worth>, TradeError> {
    let search = Search { sellers, ..Search::for_item(item) };
    // One with rolls that no other has is still worth as much as the usual ones
    let fit = if item.rarity == Some(Rarity::Unique) { Fit::Wider } else { Fit::Narrower };
    let results = find(client, league, item, &search, &stat_filters(item, tolerance, true), fit)?;
    let prices = results.quick.zip(results.fair).zip(results.high);
    Ok(prices.map(|((quick, fair), high)| Worth {
        quick: quick.exalted,
        fair: fair.exalted,
        high: high.exalted,
        reliability: results.reliability.to_owned(),
        sellers: results.sellers,
    }))
}

/// What sets the order of the searches: first the items that are more often worth something.
pub fn urgency(item: &StashItem) -> u8 {
    match item.rarity.as_str() {
        r if r == Rarity::Unique.as_str() => 0,
        r if r == Rarity::Rare.as_str() => 1,
        r if r == Rarity::Magic.as_str() => 2,
        _ => 3,
    }
}

/// The price of goods from the exchange, which players really paid.
pub fn goods_worth(price: f64, reliability: Reliability) -> Worth {
    Worth { quick: price, fair: price, high: price, reliability: reliability_name(reliability).to_owned(), sellers: 0 }
}

/// Which tab the game shows and where.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shown {
    pub tab: String,
    pub layout: Layout,
    /// In parts of the height of the game.
    pub grid: Grid,
    /// Not all items are where the trade site has them, so something was moved since then.
    pub is_old: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotShown {
    NoStash,
    /// The items fit none of the public tabs.
    OtherTab,
}

fn tabs(items: &[StashItem]) -> BTreeMap<&str, Vec<Cells>> {
    let mut tabs: BTreeMap<&str, Vec<Cells>> = BTreeMap::new();
    items.iter().for_each(|i| tabs.entry(&i.tab).or_default().push(i.cells));
    tabs
}

fn in_heights(grid: Grid, height: f64) -> Grid {
    Grid { left: grid.left / height, top: grid.top / height, cell: grid.cell / height }
}

/// Finds the open stash tab in a picture of the game.
pub fn find_shown(picture: &Picture, items: &[StashItem], correction: Correction) -> Result<Shown, NotShown> {
    let (width, height) = (picture.width as f64, picture.height as f64);
    let grid_of = |layout| Grid::of(width, height, layout, correction);
    let layout = grid::find_layout(picture, grid_of).ok_or(NotShown::NoStash)?;
    let fits = tabs(items).into_iter().filter(|(_, cells)| layout.quad || !grid::needs_quad(cells)).map(|(tab, cells)| {
        (tab, grid::compare(picture, grid_of(layout), layout.side(), &cells))
    });
    let is_near = |m: &Match| m.items >= 0.7 && m.cells >= 0.7;
    let (tab, best) = fits
        .filter(|(_, m)| m.is_this_tab() || is_near(m))
        .max_by(|(_, a), (_, b)| (a.is_this_tab(), a.items + a.cells).partial_cmp(&(b.is_this_tab(), b.items + b.cells)).expect("shares are numbers"))
        .ok_or(NotShown::OtherTab)?;
    let is_old = best.items < 1.0 || best.cells < 0.97;
    Ok(Shown { tab: tab.to_owned(), layout, grid: in_heights(grid_of(layout), height), is_old })
}

/// The place of a tab without a picture, by the settings of the user.
pub fn assume_shown(size: (f64, f64), items: &[StashItem], tab: &str, layout: Layout, correction: Correction) -> Option<Shown> {
    let tabs = tabs(items);
    let (tab, cells) = tabs.get_key_value(tab).or_else(|| tabs.first_key_value())?;
    let layout = Layout { quad: layout.quad || grid::needs_quad(cells), ..layout };
    let grid = in_heights(Grid::of(size.0, size.1, layout, correction), size.1);
    Some(Shown { tab: (*tab).to_owned(), layout, grid, is_old: false })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listing(id: usize, level: u32) -> Value {
        json!({
            "id": format!("id{id}"),
            "listing": { "stash": { "name": "Verkauf", "x": id % 12, "y": id / 12 % 12 } },
            "item": { "w": 1, "h": 1, "rarity": "Rare", "name": "Doom Knot", "typeLine": "Iron Ring", "baseType": "Iron Ring",
                      "ilvl": level, "identified": true, "frameType": 2, "properties": [{ "name": "[Ring]", "values": [], "displayMode": 0 }],
                      "explicitMods": ["+12 to maximum Life"] },
        })
    }

    /// A site with `count` items without a price that returns 100 for each search.
    fn site(count: usize) -> (impl FnMut(&Value) -> Result<Page, TradeError>, impl FnMut(&str, &[String]) -> Result<Vec<Value>, TradeError>) {
        let level = |id: usize| (id * 7 % 83) as u32 + 1;
        let search = move |q: &Value| {
            let trade = &q["query"]["filters"]["trade_filters"]["filters"];
            assert_eq!(trade["account"]["input"], "Me#1234");
            if trade["sale_type"].is_null() {
                return Ok(("priced".to_owned(), Vec::new(), 0));
            }
            let range = &q["query"]["filters"]["type_filters"]["filters"]["ilvl"];
            let fits = |id: &usize| range.is_null() || (range["min"].as_u64().unwrap()..=range["max"].as_u64().unwrap()).contains(&u64::from(level(*id)));
            let mut all: Vec<usize> = (0..count).filter(fits).collect();
            if q["sort"]["indexed"] == "asc" {
                all.reverse();
            }
            Ok(("unpriced".to_owned(), all.iter().take(100).map(|id| format!("id{id}")).collect(), all.len()))
        };
        let fetch = move |_: &str, ids: &[String]| {
            assert!(ids.len() <= PER_FETCH);
            Ok(ids.iter().map(|id| id[2..].parse().unwrap()).map(|id| listing(id, level(id))).collect())
        };
        (search, fetch)
    }

    #[test]
    fn collects_accounts_of_every_size() {
        for (count, searches) in [(0, 2), (99, 2), (180, 3), (330, 9), (780, 20)] {
            let (mut search, fetch) = site(count);
            let mut sent = 0;
            let search = |q: &Value| {
                sent += 1;
                search(q)
            };
            let found = collect(" Me#1234 ", &TradeLists::default(), &[], search, fetch).unwrap();
            assert_eq!((found.items.len(), found.total), (count.min(MOST_ITEMS), count));
            assert!(sent <= searches, "{sent} searches for {count} items");
            let ids: HashSet<_> = found.items.iter().map(|i| &i.id).collect();
            assert_eq!(ids.len(), found.items.len());
        }
    }

    #[test]
    fn keeps_what_it_has_after_an_error() {
        let (mut search, fetch) = site(180);
        let mut sent = 0;
        let mut limited = |q: &Value| {
            sent += 1;
            if sent == 2 { Err(TradeError::Limited(60)) } else { search(q) }
        };
        let found = collect("Me#1234", &TradeLists::default(), &[], &mut limited, fetch).unwrap();
        assert_eq!((found.items.len(), found.total, found.is_partial), (100, 180, true));
        let (_, fetch) = site(1);
        assert!(collect("Me#1234", &TradeLists::default(), &[], |_| Err(TradeError::Limited(60)), fetch).is_err());
    }

    #[test]
    fn several_short_readings_get_to_know_every_item() {
        // As many requests as the background may send in one go
        let read = |before: &[StashItem], room: usize| {
            let (mut search, mut fetch) = site(330);
            let left = std::cell::Cell::new(room);
            let send = || left.replace(left.get().saturating_sub(1)) > 0;
            let search = |q: &Value| if send() { search(q) } else { Err(TradeError::Limited(200)) };
            let fetch = |id: &str, ids: &[String]| if send() { fetch(id, ids) } else { Err(TradeError::Limited(200)) };
            collect("Me#1234", &TradeLists::default(), before, search, fetch).unwrap()
        };
        let first = read(&[], 27);
        assert!(first.is_partial && first.items.len() < 330);
        assert!(crate::sales::vanished(&[], &first.items).is_empty());
        let known = first.merged(Vec::new());
        let second = read(&known, 27);
        assert_eq!((second.items.len(), second.is_partial), (330, false));
        // Nothing is asked twice when there is time for all
        let third = read(&second.items, 50);
        assert_eq!((third.items.len(), third.is_partial, third.total), (330, false, 330));
        assert!(collect("Me#1234", &TradeLists::default(), &known, |_| Err(TradeError::Limited(9)), |_, _| Ok(Vec::new())).is_err());
    }

    #[test]
    fn a_partial_reading_keeps_what_it_did_not_see() {
        let item = |id: &str, x: u32| {
            StashItem { id: id.into(), tab: "a".into(), cells: Cells { x, y: 0, w: 2, h: 1 }, count: 1, ..StashItem::default() }
        };
        let before = vec![item("same", 0), item("unseen", 2), item("sold", 4), item("replaced", 6)];
        let changed = StashItem { count: 7, ..item("same", 0) };
        let found = Found { items: vec![changed, item("new", 7)], gone: vec![item("sold", 4)], is_partial: true, ..Found::default() };
        let ids = |items: Vec<StashItem>| items.into_iter().map(|i| (i.id, i.count)).collect::<Vec<_>>();
        let all = ids(found.clone().merged(before.clone()));
        assert_eq!(all, [("same", 7), ("new", 1), ("unseen", 1)].map(|(id, count)| (id.to_owned(), count)));
        // After a whole reading only that counts
        assert_eq!(ids(Found { is_partial: false, ..found }.merged(before)).len(), 2);
    }

    #[test]
    fn asks_the_site_about_missing_items() {
        let missing: Vec<StashItem> = (0..25).map(|n| StashItem { id: format!("id{n}"), ..StashItem::default() }).collect();
        // The first is still there, the second is marked, and the site forgot the others
        let answer = |ids: &[String]| {
            let one = |id: &String| match id.as_str() {
                "id0" => json!({ "id": id }),
                "id1" => json!({ "id": id, "gone": true }),
                _ => Value::Null,
            };
            Ok(ids.iter().map(one).collect())
        };
        let gone = confirm(missing.clone(), answer);
        assert_eq!((gone.len(), gone[0].id.as_str()), (24, "id1"));
        let mut sent = 0;
        let limited = |ids: &[String]| {
            sent += 1;
            if sent > 1 { Err(TradeError::Limited(9)) } else { answer(ids) }
        };
        assert_eq!(confirm(missing, limited).len(), 9);
        assert!(confirm(Vec::new(), |_| panic!("nothing to ask")).is_empty());
    }

    #[test]
    fn reads_a_listing() {
        let item = read(&listing(27, 70), &TradeLists::default()).unwrap();
        assert_eq!((item.tab.as_str(), item.name.as_str(), item.count), ("Verkauf", "Doom Knot Iron Ring", 1));
        assert_eq!(item.cells, Cells { x: 3, y: 2, w: 1, h: 1 });
        assert!(item.text.contains("+12 to maximum Life") && item.goods.is_none() && item.asked.is_none());

        let all: Vec<Value> = serde_json::from_str(include_str!("../tests/fixtures/listings.json")).unwrap();
        let saved = read(&all[0], &TradeLists::default()).unwrap();
        assert_eq!(saved.asked, Some(Asked { amount: 2.0, currency: "regal".into() }));

        let mut sold = listing(1, 1);
        sold["gone"] = true.into();
        assert!(read(&sold, &TradeLists::default()).is_none());
        let mut damaged = listing(1, 1);
        damaged["listing"]["stash"] = Value::Null;
        assert!(read(&damaged, &TradeLists::default()).is_none());
        // One it cannot read still has a place in the tab
        let mut odd = listing(1, 1);
        odd["item"]["baseType"] = "Unknown Thing".into();
        odd["item"]["typeLine"] = "Unknown Thing".into();
        assert_eq!(read(&odd, &TradeLists::default()).unwrap().text, "");
    }

    #[test]
    fn knows_account_names() {
        for (name, fits) in [("Me#1234", true), (" Jürgen Ö#0001 ", true), ("Me", false), ("#1234", false), ("Me#", false), ("Me#12a", false), ("", false)] {
            assert_eq!(is_account(name), fits, "{name}");
        }
    }

    #[test]
    fn assumes_a_place_without_a_picture() {
        let item = |tab: &str, x: u32| StashItem { tab: tab.into(), cells: Cells { x, y: 0, w: 1, h: 1 }, ..StashItem::default() };
        let items = [item("a", 0), item("b", 20)];
        let of = |tab: &str| assume_shown((1920.0, 1080.0), &items, tab, Layout::default(), Correction::default()).unwrap();
        assert_eq!((of("a").layout.quad, of("b").layout.quad, of("gone").tab.as_str()), (false, true, "a"));
        assert!((of("a").grid.cell - 52.5 / 1080.0).abs() < 1e-9);
        assert!(assume_shown((1920.0, 1080.0), &[], "a", Layout::default(), Correction::default()).is_none());
    }
}
