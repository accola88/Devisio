//! Compares an item with the one the user wears.

use crate::filters::{stat_filters, Range, StatFilter};
use crate::item::{Item, Rarity};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Equipped {
    pub category: String,
    pub name: String,
    /// The text the game copied.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Difference {
    pub text: String,
    pub new: f64,
    pub old: f64,
    /// Whether the new item is better here.
    pub better: bool,
}

/// How many items of a category a character wears.
fn slots(category: &str) -> usize {
    match category {
        "Ring" => 2,
        "Charm" => 3,
        "Jewel" => 12,
        _ => 1,
    }
}

/// Puts an item on. The oldest one of the same kind goes when all places are taken.
pub fn equip(worn: &mut Vec<Equipped>, item: &Item) {
    let Some(category) = item.category.clone() else { return };
    worn.retain(|w| w.text != item.raw_text);
    while worn.iter().filter(|w| w.category == category).count() >= slots(&category) {
        let oldest = worn.iter().position(|w| w.category == category).expect("the count is above zero");
        worn.remove(oldest);
    }
    worn.push(Equipped { category, name: item.name.clone(), text: item.raw_text.clone() });
}

/// The values stand beside the text, so it needs no place for them.
fn without_place(text: &str) -> String {
    ["+#% ", "+# ", "#% ", "# "].iter().fold(text.to_owned(), |text, place| text.replacen(place, "", 1)).trim_end().to_owned()
}

/// What changes when the new item replaces the old one, the largest change first.
pub fn compare(new: &Item, old: &Item) -> Vec<Difference> {
    let filters = |item: &Item| {
        let mut item = item.with_values();
        if item.rarity == Some(Rarity::Unique) {
            // Its filters have no totals, and its values are without the quality it can get, unlike those of a rare one
            item.rarity = Some(Rarity::Rare);
            item.info.craftable = item.info.craftable.or_else(|| Some(Default::default()));
        }
        stat_filters(&item, 0.0, false)
    };
    compare_filters(&filters(new), &filters(old))
}

fn compare_filters(new: &[StatFilter], old: &[StatFilter]) -> Vec<Difference> {
    type Value<'a> = (&'a StatFilter, &'a Range);
    // Hidden filters repeat parts of the shown ones
    fn values(filters: &[StatFilter]) -> Vec<Value<'_>> {
        let shown = filters.iter().filter(|f| !f.hidden && !f.not);
        shown.filter_map(|f| Some((f, f.range.as_ref()?))).collect()
    }
    let (new, old) = (values(new), values(old));
    // The base and a modifier can have the same stat, each with a filter of its own
    let find = |list: &[Value], refs: &str| list.iter().filter(|(f, _)| f.refs == refs).fold(0.0, |sum, (_, r)| sum + r.signed);
    let mut known = HashSet::new();
    let mut out: Vec<Difference> = new
        .iter()
        .chain(&old)
        .filter(|(f, _)| known.insert(f.refs.as_str()))
        .map(|(filter, range)| {
            let (new, old) = (find(&new, &filter.refs), find(&old, &filter.refs));
            // The text can say `reduced` for a negative roll. Then the other value has to fit to that
            let sign = if range.value == range.signed { 1.0 } else { -1.0 };
            let better = (new > old) != range.lower_is_better;
            Difference { text: without_place(&filter.text), new: new * sign, old: old * sign, better }
        })
        .filter(|d| (d.new - d.old).abs() > 1e-6)
        .collect();
    let share = |d: &Difference| (d.new - d.old).abs() / d.new.abs().max(d.old.abs());
    out.sort_by(|a, b| share(b).total_cmp(&share(a)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filters::stat_filters;
    use crate::lists::TradeLists;
    use crate::parser::parse;

    fn ring(cold: u32, extra: &str) -> Item {
        let text = format!("Item Class: Rings\nRarity: Rare\nRune Loop\nPrismatic Ring\n--------\nItem Level: 79\n--------\n{{ Suffix Modifier \"of the Penguin\" (Tier: 7) — Elemental, Cold, Resistance }}\n+{cold}(11-45)% to Cold Resistance\n{extra}");
        parse(&text, &TradeLists::default()).unwrap()
    }

    #[test]
    fn lists_what_changes() {
        let life = "{ Prefix Modifier \"Hale\" (Tier: 9) — Life }\n+15(10-19) to maximum Life\n";
        let found = compare(&ring(30, ""), &ring(20, life));
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found.iter().any(|d| d.new == 30.0 && d.old == 20.0 && d.better));
        assert!(found.iter().any(|d| d.new == 0.0 && d.old == 15.0 && !d.better));
        assert!(compare(&ring(30, ""), &ring(30, "")).is_empty());
    }

    #[test]
    fn adds_up_the_base_and_the_modifiers() {
        let ring = |base: u32, own: u32| {
            let own = if own > 0 { format!("{{ Suffix Modifier \"of Raiding\" (Tier: 1) }}\n{own}(15-18)% increased Rarity of Items found\n") } else { String::new() };
            let text = format!("Item Class: Rings\nRarity: Rare\nRune Loop\nGold Ring\n--------\nItem Level: 79\n--------\n{{ Implicit Modifier }}\n{base}(6-15)% increased Rarity of Items found\n--------\n{own}{{ Suffix Modifier \"of the Penguin\" (Tier: 7) }}\n+15(11-19)% to Cold Resistance\n");
            parse(&text, &TradeLists::default()).unwrap()
        };
        let values = |new: &Item, old: &Item| compare(new, old).iter().map(|d| (d.new, d.old, d.better)).collect::<Vec<_>>();
        assert_eq!(values(&ring(8, 18), &ring(8, 15)), [(26.0, 23.0, true)]);
        assert_eq!(values(&ring(8, 18), &ring(15, 0)), [(26.0, 15.0, true)]);
    }

    #[test]
    fn compares_a_unique_with_a_rare() {
        let helmet = |rarity: &str, name: &str, life: u32| {
            let kind = if rarity == "Unique" { "{ Unique Modifier }" } else { "{ Prefix Modifier \"Virile\" (Tier: 1) }" };
            let text = format!("Item Class: Helmets\nRarity: {rarity}\n{name}\n--------\nEnergy Shield: 220 (augmented)\n--------\nItem Level: 79\n--------\n{kind}\n+{life}(60-120) to maximum Life\n");
            parse(&text, &TradeLists::default()).unwrap()
        };
        let (unique, rare) = (helmet("Unique", "Atziri's Disdain\nGold Circlet", 80), helmet("Rare", "Doom Veil\nGold Circlet", 100));
        assert_eq!(unique.energy_shield, None);
        let found = compare(&rare, &unique);
        assert_eq!(found.iter().map(|d| (d.new, d.old, d.better)).collect::<Vec<_>>(), [(100.0, 80.0, true)], "{found:?}");
    }

    #[test]
    fn knows_where_less_is_better() {
        let item = |mods: &str| {
            let text = format!("Item Class: Boots\nRarity: Rare\nRune Loop\nRough Greaves\n--------\nItem Level: 79\n--------\n{mods}");
            stat_filters(&parse(&text, &TradeLists::default()).unwrap(), 10.0, false)
        };
        let needs = |percent: i32, word: &str| item(&format!("{{ Suffix Modifier \"of X\" (Tier: 1) }}\n{percent}% {word} Attribute Requirements\n"));
        let one = |new: &[StatFilter], old: &[StatFilter]| {
            let found = compare_filters(new, old);
            assert_eq!(found.len(), 1, "{found:?}");
            (found[0].new, found[0].old, found[0].better)
        };
        assert_eq!(one(&needs(35, "reduced"), &needs(20, "reduced")), (35.0, 20.0, true));
        assert_eq!(one(&needs(20, "reduced"), &needs(20, "increased")), (20.0, -20.0, true));
        assert_eq!(one(&needs(20, "increased"), &needs(20, "reduced")), (20.0, -20.0, false));
        assert_eq!(one(&needs(20, "increased"), &item("{ Suffix Modifier \"of X\" (Tier: 1) }\n")), (20.0, 0.0, false));
    }

    #[test]
    fn wears_two_rings() {
        let mut worn = Vec::new();
        for cold in [11, 12, 12, 13] {
            equip(&mut worn, &ring(cold, ""));
        }
        assert_eq!(worn.len(), 2);
        assert!(worn[0].text.contains("+12(") && worn[1].text.contains("+13("));
    }
}
