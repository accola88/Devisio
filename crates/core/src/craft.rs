//! What crafting can still do with an item. The game says which modifiers an item can get, but not how likely each one
//! is, so nothing here names a chance.

use crate::data::{english, Matcher};
use crate::filters::with_sign;
use crate::item::{Generation, Item, Modifier, ParsedStat, Rarity, Roll};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::LazyLock;

/// All modifiers of the game that crafting can add, and the tags of the base types that decide which one fits.
#[derive(Deserialize)]
struct Pool {
    affixes: Vec<PoolAffix>,
    bases: HashMap<String, Vec<String>>,
}

#[derive(Deserialize)]
struct PoolAffix {
    prefix: bool,
    /// An item has at most one modifier of a group.
    group: String,
    level: u32,
    /// The first tag that the item has decides, and with 0 the modifier does not fit.
    tags: Vec<(String, u32)>,
    /// In English and German.
    text: [String; 2],
}

static POOL: LazyLock<Pool> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../data/mods.json")).expect("the data is checked by the tests")
});

/// A modifier the item can still get.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Possible {
    /// The best tier at the level of the item, with its range.
    pub text: String,
    pub prefix: bool,
    /// Counted from 1, the best.
    pub tier: usize,
    /// The item level the best tier needs, when the item is below it.
    pub best_from: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Affix {
    pub name: String,
    pub text: String,
    pub prefix: bool,
    pub tier: Option<u32>,
    /// How good the roll is within its tier, from 0 to 100.
    pub roll: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Craft {
    pub affixes: Vec<Affix>,
    pub open_prefixes: usize,
    pub open_suffixes: usize,
    /// The English names of the currencies that make sense next.
    pub steps: Vec<&'static str>,
    pub possible: Vec<Possible>,
}

/// None for items that cannot be crafted any more.
pub fn craft(item: &Item) -> Option<Craft> {
    if !item.is_modifiable() || item.unidentified || item.rarity == Some(Rarity::Unique) {
        return None;
    }
    // Without knowing what a modifier is, the open places are unknown too
    let is_affix = |m: &Modifier| matches!(m.info.generation, Some(Generation::Prefix | Generation::Suffix));
    if item.mods.iter().any(|m| m.info.kind.is_explicit() && !is_affix(m)) {
        return None;
    }
    let affixes: Vec<Affix> = item
        .mods
        .iter()
        .filter(|m| m.info.kind.is_explicit())
        .filter_map(|m| {
            let prefix = match m.info.generation? {
                Generation::Prefix => true,
                Generation::Suffix => false,
                _ => return None,
            };
            let rolls = m.stats.iter().filter_map(|s| Some((s.roll?, s.stat.better < 0))).filter(|(r, _)| r.max != r.min);
            let share = |(r, less_is_better): (Roll, bool)| {
                let share = ((r.value - r.min) / (r.max - r.min)).clamp(0.0, 1.0) * 100.0;
                if less_is_better { 100.0 - share } else { share }
            };
            let shares: Vec<f64> = rolls.map(share).collect();
            Some(Affix {
                name: m.info.name.clone().unwrap_or_default(),
                text: m.stats.iter().map(|s| with_value(&s.stat.refs, &s.matcher.string, s.roll.map(|r| if s.matcher.negate { -r.value } else { r.value }))).collect::<Vec<_>>().join(", "),
                prefix,
                tier: m.info.tier,
                roll: (!shares.is_empty()).then(|| (shares.iter().sum::<f64>() / shares.len() as f64).round()),
            })
        })
        .collect();
    let most = item.max_affixes_per_slot();
    let open = |prefix: bool| most.saturating_sub(affixes.iter().filter(|a| a.prefix == prefix).count());
    let (open_prefixes, open_suffixes) = (open(true), open(false));
    let has_room = open_prefixes + open_suffixes > 0;
    let steps = match item.rarity {
        Some(Rarity::Normal) => vec!["Orb of Transmutation", "Orb of Alchemy"],
        Some(Rarity::Magic) if has_room => vec!["Orb of Augmentation", "Regal Orb"],
        Some(Rarity::Magic) => vec!["Regal Orb"],
        Some(Rarity::Rare) if has_room => vec!["Exalted Orb", "Chaos Orb", "Orb of Annulment"],
        Some(Rarity::Rare) => vec!["Chaos Orb", "Orb of Annulment", "Divine Orb"],
        _ => vec![],
    };
    // A rare item has room for more than the magic one it may be now
    let becomes_rare = matches!(item.rarity, Some(Rarity::Normal | Rarity::Magic));
    let possible = possible(item, open_prefixes > 0 || becomes_rare, open_suffixes > 0 || becomes_rare);
    Some(Craft { affixes, open_prefixes, open_suffixes, steps, possible })
}

/// Makes texts comparable that differ only in their numbers.
fn without_numbers(text: &str) -> String {
    static NUMBER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[+-]?(\([^()]*\)|\d+(\.\d+)?|#)").expect("the pattern is fixed"));
    NUMBER.replace_all(text, "#").into_owned()
}

/// The line of a modifier in English, the only language besides German that the affixes have.
fn in_english(line: &ParsedStat) -> String {
    let stat = english().stat_by_ref(&line.stat.refs, None);
    let same = |m: &&Matcher| m.negate == line.matcher.negate && m.value == line.matcher.value;
    stat.and_then(|stat| stat.matchers.iter().find(same).map(|m| m.string.clone())).unwrap_or_else(|| line.stat.refs.clone())
}

fn possible(item: &Item, prefixes: bool, suffixes: bool) -> Vec<Possible> {
    let (Some(tags), Some(level)) = (POOL.bases.get(&item.info.ref_name), item.item_level) else { return Vec::new() };
    let language = usize::from(item.lang == "de");
    let fits = |affix: &&PoolAffix| {
        let deciding = affix.tags.iter().find(|(tag, _)| tag == "default" || tags.contains(tag));
        deciding.is_some_and(|(_, weight)| *weight > 0)
    };
    let all: Vec<&PoolAffix> = POOL.affixes.iter().filter(fits).collect();
    let taken: Vec<&str> = item
        .mods
        .iter()
        .filter(|m| m.info.kind.is_explicit())
        .filter_map(|m| {
            let mut lines: Vec<String> = m.stats.iter().map(|s| without_numbers(&in_english(s))).collect();
            lines.sort();
            let is_same = |affix: &&&PoolAffix| {
                let mut other: Vec<String> = without_numbers(&affix.text[0]).lines().map(str::to_owned).collect();
                other.sort();
                other == lines
            };
            all.iter().find(is_same).map(|affix| affix.group.as_str())
        })
        .collect();

    // The affixes are sorted by group and level. Jewels have different modifiers in one group, which stay apart
    let mut lines: Vec<(&str, String, Vec<&PoolAffix>)> = Vec::new();
    for affix in all.iter().filter(|a| if a.prefix { prefixes } else { suffixes }).filter(|a| !taken.contains(&a.group.as_str())) {
        let text = without_numbers(&affix.text[0]);
        match lines.iter_mut().find(|(group, kind, tiers)| *group == affix.group && *kind == text && tiers[0].prefix == affix.prefix) {
            Some((_, _, tiers)) => tiers.push(affix),
            None => lines.push((&affix.group, text, vec![affix])),
        }
    }
    let best = |(_, _, tiers): (&str, String, Vec<&PoolAffix>)| {
        let position = tiers.iter().rposition(|a| a.level <= level)?;
        let top = tiers.last().expect("each line has at least one tier").level;
        Some(Possible {
            text: tiers[position].text[language].replace('\n', ", "),
            prefix: tiers[position].prefix,
            tier: tiers.len() - position,
            best_from: (top > level).then_some(top),
        })
    };
    lines.into_iter().filter_map(best).collect()
}

fn with_value(refs: &str, text: &str, value: Option<f64>) -> String {
    match value {
        Some(value) if text.matches('#').count() == 1 => {
            let text = with_sign(refs, text, value);
            let value = (value * 100.0).round() / 100.0;
            // The sign is already in the text
            text.replace('#', &if text.contains("-#") { value.abs() } else { value }.to_string())
        }
        _ => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lists::TradeLists;
    use crate::parser::parse;

    #[test]
    fn writes_the_sign_once() {
        assert_eq!(with_value("# to Dexterity", "# to Dexterity", Some(9.0)), "+9 to Dexterity");
        assert_eq!(with_value("#% to Cold Resistance", "#% to Cold Resistance", Some(-9.5)), "-9.5% to Cold Resistance");
        assert_eq!(with_value("#% increased Armour", "#% increased Armour", Some(9.0)), "9% increased Armour");
        assert_eq!(with_value("Adds # to # Fire Damage", "Adds # to # Fire Damage", Some(9.0)), "Adds # to # Fire Damage");
    }

    #[test]
    fn finds_open_places() {
        let text = "Item Class: Rings\nRarity: Rare\nRune Loop\nPrismatic Ring\n--------\nItem Level: 79\n--------\n{ Suffix Modifier \"of the Penguin\" (Tier: 7) — Elemental, Cold, Resistance }\n+15(11-19)% to Cold Resistance\n";
        let found = craft(&parse(text, &TradeLists::default()).unwrap()).unwrap();
        assert_eq!((found.open_prefixes, found.open_suffixes), (3, 2));
        assert_eq!((found.affixes[0].roll, found.affixes[0].tier), (Some(50.0), Some(7)));
        assert_eq!(found.affixes[0].text, "+15% to Cold Resistance");
        let reduced = text.replace("+15(11-19)% to Cold Resistance", "15(11-19)% reduced Attribute Requirements");
        let found = craft(&parse(&reduced, &TradeLists::default()).unwrap()).unwrap();
        assert_eq!(found.affixes[0].text, "15% reduced Attribute Requirements");
        assert!(craft(&parse(&format!("{text}--------\nCorrupted\n"), &TradeLists::default()).unwrap()).is_none());
    }

    #[test]
    fn a_low_roll_can_be_the_best() {
        let charm = |value: u32| {
            let text = format!("Item Class: Belts\nRarity: Rare\nRune Loop\nHeavy Belt\n--------\nItem Level: 79\n--------\n{{ Suffix Modifier \"of X\" (Tier: 1) }}\n{value}(23-25)% reduced Flask Charges used\n");
            craft(&parse(&text, &TradeLists::default()).unwrap()).unwrap().affixes[0].roll
        };
        assert_eq!((charm(25), charm(23)), (Some(100.0), Some(0.0)));
    }

    #[test]
    fn lists_what_the_item_can_still_get() {
        let ring = |level: u32| {
            let text = format!("Item Class: Rings\nRarity: Rare\nRune Loop\nPrismatic Ring\n--------\nItem Level: {level}\n--------\n{{ Suffix Modifier \"of the Penguin\" (Tier: 7) — Elemental, Cold, Resistance }}\n+15(11-19)% to Cold Resistance\n");
            craft(&parse(&text, &TradeLists::default()).unwrap()).unwrap().possible
        };
        let find = |list: &[Possible], text: &str| list.iter().find(|p| p.text.contains(text)).cloned();
        let high = ring(82);
        assert_eq!(find(&high, "Cold Resistance"), None);
        // The affixes are only there in two languages
        for lang in crate::data::languages() {
            let text = "Item Class: Rings\nRarity: Rare\nRune Loop\nPrismatic Ring\n--------\nItem Level: 82\n--------\n{ Suffix Modifier \"of the Penguin\" (Tier: 7) }\n+15(11-19)% to Cold Resistance\n";
            let mut item = parse(text, &TradeLists::default()).unwrap();
            item.lang = lang;
            let line = &mut item.mods.iter_mut().find(|m| m.info.kind.is_explicit()).unwrap().stats[0];
            line.stat = crate::data::by_language(lang).stat_by_ref("#% to Cold Resistance", None).unwrap();
            line.matcher = line.stat.matchers[0].clone();
            assert_eq!(craft(&item).unwrap().possible.len(), high.len(), "{lang}");
        }
        let fire = find(&high, "Fire Resistance").unwrap();
        assert_eq!((fire.text.as_str(), fire.tier, fire.best_from, fire.prefix), ("+(41-45)% to Fire Resistance", 1, None, false));
        let fire = find(&ring(70), "Fire Resistance").unwrap();
        assert_eq!((fire.tier, fire.best_from), (3, Some(82)));
    }

    #[test]
    fn knows_the_base_types() {
        let equipment = crate::data::english().items_by_ref("ITEM", "Prismatic Ring");
        assert!(!equipment.is_empty() && POOL.bases.contains_key("Prismatic Ring"));
        assert!(POOL.affixes.iter().all(|a| a.text.iter().all(|t| !t.is_empty())));
    }
}
