//! Learns from the offers of `sold watch` what the modifiers of a rare item are worth, and tells how close it comes.
//!
//! `learn FILE...` splits the offers of each seller to one of five parts, learns from four and estimates the fifth, in turn, so
//! that it never knows the item, and no other item of the same seller either.
//!
//! All sums are in logarithms of the price, so what a modifier adds there multiplies the price.

mod common;

use devisio_core::{item::*, listing_text::item_text, lists::TradeLists, parser::parse};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

const PARTS: usize = 5;
/// A trait that fewer items have says nothing yet.
const FEWEST: usize = 5;

struct Offer {
    kind: String,
    seller: String,
    price: f64,
    /// Whether it was gone at a later look, and so probably sold for its price.
    gone: Option<bool>,
    traits: Vec<(String, f64)>,
}

/// What an item has, as numbers. A trait that is missing counts as zero.
fn traits(item: &Item) -> Vec<(String, f64)> {
    let mut out: BTreeMap<String, f64> = BTreeMap::new();
    let mut add = |name: String, value: f64| *out.entry(name).or_default() += value;
    let (mut best, mut good, mut own) = (0.0, 0.0, 0.0);
    for modifier in &item.mods {
        let (is_own, group) = match modifier.info.kind {
            ModType::Explicit | ModType::Crafted | ModType::Fractured | ModType::Desecrated => (true, ""),
            ModType::Implicit => (false, "implicit "),
            ModType::Enchant => (false, "enchant "),
            // Runes can be changed
            _ => continue,
        };
        if is_own {
            own += 1.0;
            match modifier.info.tier {
                Some(1) => best += 1.0,
                Some(2 | 3) => good += 1.0,
                _ => {}
            }
        }
        for part in &modifier.stats {
            let refs = &part.stat.refs;
            add(format!("has {group}{refs}"), 1.0);
            if let Some(roll) = &part.roll {
                add(format!("of {group}{refs}"), roll.value);
            }
            if is_own && modifier.info.tier == Some(1) {
                add(format!("best {refs}"), 1.0);
            }
            if refs.contains(" Resistance") && refs.starts_with("#% to ") {
                add("sum of resistances".into(), part.roll.as_ref().map_or(0.0, |r| r.value) * if refs.contains("all Elemental") { 3.0 } else { 1.0 });
            }
        }
    }
    let log = |v: Option<f64>| v.filter(|v| *v > 0.0).map(|v| (1.0 + v).ln());
    let speed = item.attack_speed.unwrap_or(1.0);
    let elemental = item.elemental.unwrap_or(0.0);
    let physical = item.physical.unwrap_or(0.0);
    let all = physical + elemental + item.chaos.unwrap_or(0.0);
    let numbers = [
        ("armour", log(item.armour)), ("evasion", log(item.evasion)), ("shield", log(item.energy_shield)), ("ward", log(item.ward)),
        ("physical dps", log(Some(physical * speed))), ("elemental dps", log(Some(elemental * speed))), ("dps", log(Some(all * speed))),
        ("spirit", item.spirit), ("crit", item.crit), ("speed", item.attack_speed), ("best tiers", Some(best)), ("good tiers", Some(good)),
        ("modifiers", Some(own)), ("item level", item.item_level.map(f64::from)), ("needs level", item.required_level.map(f64::from)),
        ("sockets", item.sockets.map(f64::from)), ("corrupted", item.corrupted.then_some(1.0)), ("quality", item.quality.map(f64::from)),
    ];
    numbers.into_iter().filter_map(|(name, value)| Some((name.to_owned(), value?))).for_each(|(name, value)| add(name, value));
    add(format!("base {}", item.info.ref_name), 1.0);
    out.into_iter().collect()
}

/// Reads the offers, and with them the prices in Exalted Orbs of their time.
fn offers(files: &[String]) -> Vec<Offer> {
    let lists = std::env::var("LISTS").ok().and_then(|p| std::fs::read_to_string(p).ok()).map_or_else(TradeLists::default, |t| serde_json::from_str(&t).expect("the lists"));
    let mut rates: HashMap<String, f64> = common::exchange().rates();
    rates.insert("exalted".into(), 1.0);
    let mut found: BTreeMap<String, Offer> = BTreeMap::new();
    let mut unread = 0;
    let mut take = |found: &mut BTreeMap<String, Offer>, rates: &HashMap<String, f64>, id: &Value, kind: &str, seller: &Value, amount: &Value, currency: &Value, item: &Value| {
        let price = amount.as_f64().zip(currency.as_str().and_then(|c| rates.get(c))).map(|(amount, rate)| amount * rate).filter(|p| *p > 0.0);
        let (Some(id), Some(price)) = (id.as_str(), price) else { return };
        match item_text(item).map(|text| parse(&text, &lists)) {
            Some(Ok(item)) if !item.unidentified && item.rarity == Some(Rarity::Rare) => {
                let category = item.category.clone().unwrap_or_else(|| kind.to_owned());
                found.insert(id.to_owned(), Offer { kind: category, seller: seller.to_string(), price, gone: None, traits: traits(&item) });
            }
            Some(Ok(_)) => {}
            _ => unread += 1,
        }
    };
    for file in files {
        for line in common::lines(file) {
            if let Some(new) = line["rates"].as_object() {
                rates.extend(new.iter().filter_map(|(name, rate)| Some((name.clone(), rate.as_f64()?))));
            } else if line["offer"].is_string() {
                take(&mut found, &rates, &line["offer"], line["kind"].as_str().unwrap_or_default(), &line["seller"], &line["amount"], &line["currency"], &line["item"]);
            } else if let Some(listings) = line["listings"].as_array() {
                let kind = line["kind"].as_str().unwrap_or_default();
                for l in listings.iter().filter(|_| kind.starts_with("rare")) {
                    let (price, seller) = (&l["listing"]["price"], &l["listing"]["account"]["name"]);
                    take(&mut found, &rates, &l["id"], kind, seller, &price["amount"], &price["currency"], &l["item"]);
                }
            }
            let look = if line["look"].is_string() { &line["look"] } else { &line["id"] };
            if let (Some(gone), Some(offer)) = (line["gone"].as_bool(), look.as_str().and_then(|id| found.get_mut(id))) {
                offer.gone = Some(offer.gone == Some(true) || gone);
            }
        }
    }
    eprintln!("{} offers, {unread} unread", found.len());
    found.into_values().collect()
}

/// The offers as rows of numbers, with a column for each trait that enough of them have.
struct Table {
    names: Vec<String>,
    rows: Vec<Vec<f64>>,
}

impl Table {
    fn of(offers: &[&Offer], names: Vec<String>) -> Self {
        let place: HashMap<&str, usize> = names.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
        let rows = offers.iter().map(|offer| {
            let mut row = vec![0.0; names.len()];
            offer.traits.iter().for_each(|(name, value)| if let Some(i) = place.get(name.as_str()) { row[*i] = *value });
            row
        });
        let rows = rows.collect();
        Self { rows, names }
    }

    fn names(offers: &[&Offer]) -> Vec<String> {
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        offers.iter().flat_map(|o| &o.traits).for_each(|(name, _)| *count.entry(name).or_default() += 1);
        count.into_iter().filter(|(_, n)| *n >= FEWEST).map(|(name, _)| name.to_owned()).collect()
    }
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    if values.is_empty() { 0.0 } else { values[values.len() / 2] }
}

/// One weight for each trait. Weights that few items speak for stay small.
struct Weights {
    start: f64,
    middle: Vec<f64>,
    scale: Vec<f64>,
    weights: Vec<f64>,
}

impl Weights {
    fn learn(table: &Table, prices: &[f64], hold: f64) -> Self {
        let (rows, n) = (&table.rows, table.rows.len() as f64);
        let start = prices.iter().sum::<f64>() / n;
        let columns: Vec<usize> = (0..table.names.len()).collect();
        let middle: Vec<f64> = columns.iter().map(|c| rows.iter().map(|r| r[*c]).sum::<f64>() / n).collect();
        let scale: Vec<f64> = columns.iter().map(|c| (rows.iter().map(|r| (r[*c] - middle[*c]).powi(2)).sum::<f64>() / n).sqrt().max(1e-9)).collect();
        let mut weights = vec![0.0; columns.len()];
        let mut left: Vec<f64> = prices.iter().map(|p| p - start).collect();
        for _ in 0..60 {
            for &c in &columns {
                let value = |r: &Vec<f64>| (r[c] - middle[c]) / scale[c];
                let pull: f64 = rows.iter().zip(&left).map(|(r, l)| value(r) * l).sum::<f64>() + weights[c] * n;
                let new = pull / (n + hold);
                let change = new - weights[c];
                if change.abs() > 1e-7 {
                    rows.iter().zip(&mut left).for_each(|(r, l)| *l -= change * value(r));
                    weights[c] = new;
                }
            }
        }
        Self { start, middle, scale, weights }
    }

    fn estimate(&self, row: &[f64]) -> f64 {
        self.start + (0..row.len()).map(|c| self.weights[c] * (row[c] - self.middle[c]) / self.scale[c]).sum::<f64>()
    }
}

/// Questions such as "at least 30 % movement speed?", one after the other. So a trait can count only together with another one.
enum Tree {
    Leaf(f64),
    Split { column: usize, at: f64, below: Box<Tree>, above: Box<Tree> },
}

impl Tree {
    fn estimate(&self, row: &[f64]) -> f64 {
        match self {
            Tree::Leaf(value) => *value,
            Tree::Split { column, at, below, above } => if row[*column] < *at { below.estimate(row) } else { above.estimate(row) },
        }
    }
}

/// Many small trees, each of which corrects what the ones before got wrong.
struct Trees {
    start: f64,
    trees: Vec<Tree>,
}

const STEP: f64 = 0.06;
const HOLD: f64 = 4.0;
const SMALLEST: usize = 6;

impl Trees {
    fn learn(table: &Table, prices: &[f64], count: usize, depth: usize) -> Self {
        // Sorted once: the values where a split can lie
        let cuts: Vec<Vec<f64>> = (0..table.names.len())
            .map(|c| {
                let mut all: Vec<f64> = table.rows.iter().map(|r| r[c]).collect();
                all.sort_by(f64::total_cmp);
                all.dedup();
                let step = (all.len() / 24).max(1);
                all.into_iter().skip(1).step_by(step).collect()
            })
            .collect();
        let bins: Vec<Vec<u8>> = table.rows.iter().map(|r| r.iter().zip(&cuts).map(|(v, cuts)| cuts.partition_point(|cut| cut <= v) as u8).collect()).collect();
        let start = median(prices.to_vec());
        let mut now = vec![start; prices.len()];
        let mut trees = Vec::new();
        let mut chance = 7u64;
        for _ in 0..count {
            // Each tree sees most offers and some of the traits, so that no single one leads all of them
            let mut next = || {
                chance = chance.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                (chance >> 33) as f64 / (1u64 << 31) as f64
            };
            let some: Vec<usize> = (0..prices.len()).filter(|_| next() < 0.7).collect();
            let columns: Vec<usize> = (0..cuts.len()).filter(|c| !cuts[*c].is_empty()).filter(|_| next() < 0.4).collect();
            // A price far off pulls no harder than one three times off, since odd prices are common
            let left: Vec<f64> = prices.iter().zip(&now).map(|(p, n)| (p - n).clamp(-1.1, 1.1)).collect();
            let tree = grow(&bins, &cuts, &left, &some, &columns, depth);
            now.iter_mut().zip(&table.rows).for_each(|(n, row)| *n += STEP * tree.estimate(row));
            trees.push(tree);
        }
        Self { start, trees }
    }

    fn estimate(&self, row: &[f64]) -> f64 {
        self.start + self.trees.iter().map(|t| STEP * t.estimate(row)).sum::<f64>()
    }
}

fn grow(bins: &[Vec<u8>], cuts: &[Vec<f64>], left: &[f64], some: &[usize], columns: &[usize], depth: usize) -> Tree {
    let (sum, n) = (some.iter().map(|i| left[*i]).sum::<f64>(), some.len() as f64);
    let gain = |sum: f64, n: f64| sum * sum / (n + HOLD);
    let mut best = (1e-6, None);
    if depth > 0 && some.len() >= 2 * SMALLEST {
        for &c in columns {
            let mut sums = [(0.0, 0.0); 64];
            for &i in some {
                let bin = &mut sums[usize::from(bins[i][c]).min(63)];
                *bin = (bin.0 + left[i], bin.1 + 1.0);
            }
            let (mut below, mut under) = (0.0, 0.0);
            for (cut, at) in cuts[c].iter().enumerate().take(63) {
                below += sums[cut].0;
                under += sums[cut].1;
                if under >= SMALLEST as f64 && n - under >= SMALLEST as f64 {
                    let won = gain(below, under) + gain(sum - below, n - under) - gain(sum, n);
                    if won > best.0 {
                        best = (won, Some((c, cut, *at)));
                    }
                }
            }
        }
    }
    let Some((column, cut, at)) = best.1 else { return Tree::Leaf(sum / (n + HOLD)) };
    let (under, over): (Vec<usize>, Vec<usize>) = some.iter().partition(|i| usize::from(bins[**i][column]) <= cut);
    let part = |some: &[usize]| Box::new(grow(bins, cuts, left, some, columns, depth - 1));
    Tree::Split { column, at, below: part(&under), above: part(&over) }
}

/// How far off estimates are, from pairs of the logarithms of the estimate and the price.
fn report(name: &str, pairs: &[(f64, f64)]) {
    if pairs.is_empty() {
        return println!("  {name:32} too few offers");
    }
    let off: Vec<f64> = pairs.iter().map(|(own, real)| (own - real).abs()).collect();
    let within = |times: f64| 100.0 * off.iter().filter(|o| **o <= times.ln()).count() as f64 / off.len().max(1) as f64;
    println!("  {name:32} {:5} offers   typically {:.2}x off   within 25 % {:3.0} %   within 2x {:3.0} %", pairs.len(), median(off.clone()).exp(), within(1.25), within(2.0));
}

fn part_of(seller: &str) -> usize {
    seller.bytes().fold(7usize, |sum, b| sum.wrapping_mul(31).wrapping_add(usize::from(b))) % PARTS
}

/// The estimates of each way for each offer, by the number of the offer.
fn compare(all: &[Offer]) -> BTreeMap<&'static str, Vec<(usize, f64)>> {
    let mut out: BTreeMap<&'static str, Vec<(usize, f64)>> = BTreeMap::new();
    let kinds: std::collections::BTreeSet<&str> = all.iter().map(|o| o.kind.as_str()).collect();
    for part in 0..PARTS {
        for kind in &kinds {
            let of = |is_test: bool| -> Vec<usize> { (0..all.len()).filter(|i| all[*i].kind == *kind && (part_of(&all[*i].seller) == part) == is_test).collect() };
            let (train, test) = (of(false), of(true));
            if train.len() < 30 {
                continue;
            }
            let pick = |ids: &[usize]| -> Vec<&Offer> { ids.iter().map(|i| &all[*i]).collect() };
            let prices: Vec<f64> = train.iter().map(|i| all[*i].price.ln()).collect();
            let names = Table::names(&pick(&train));
            let (known, new) = (Table::of(&pick(&train), names.clone()), Table::of(&pick(&test), names));
            let weights = Weights::learn(&known, &prices, 40.0);
            let trees = Trees::learn(&known, &prices, 250, 3);
            let middle = median(prices);
            for (i, row) in test.iter().zip(&new.rows) {
                let (w, t) = (weights.estimate(row), trees.estimate(row));
                for (name, value) in [("1 middle of the type", middle), ("2 weights", w), ("3 questions", t), ("4 weights and questions", (w + t) / 2.0)] {
                    out.entry(name).or_default().push((*i, value));
                }
            }
        }
    }
    out
}

fn main() {
    let files: Vec<String> = std::env::args().skip(1).collect();
    if files.is_empty() {
        return eprintln!("learn FILE...");
    }
    let all = offers(&files);
    let found = compare(&all);
    let pairs = |list: &[(usize, f64)], is: &dyn Fn(&Offer) -> bool| -> Vec<(f64, f64)> { list.iter().filter(|(i, _)| is(&all[*i])).map(|(i, own)| (*own, all[*i].price.ln())).collect() };
    println!("all offers");
    found.iter().for_each(|(name, list)| report(name, &pairs(list, &|_| true)));
    println!("gone, so probably sold");
    found.iter().for_each(|(name, list)| report(name, &pairs(list, &|o| o.gone == Some(true))));
    for kind in all.iter().map(|o| o.kind.as_str()).collect::<std::collections::BTreeSet<_>>() {
        report(kind, &pairs(found.get("4 weights and questions").map_or(&[], Vec::as_slice), &|o| o.kind == kind));
    }
}
