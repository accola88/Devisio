//! What the buyers of each type of rare item look for beside what `filters` always searches, the most wanted first. The same
//! modifier can be worth a lot on one type and nothing on another.
//!
//! A search that finds thousands of items tells little: its cheapest offers are those of much worse items. Of 57 rare items
//! that were sold, the price was typically off by 1.8 times with up to 100 items found, and by 11 times with more than 250.
//!
//! The order comes from what 798 offers of December 2026 cost with and without each modifier, and from what builds use.

use crate::filters::StatFilter;
use crate::learned::{number, Learned};
use crate::item::{Item, Modifier, Rarity, CASTER_WEAPON, MARTIAL_WEAPON};

/// A worse tier than this one is not what a buyer looks for.
const WORST_TIER: u32 = 5;
/// From this tier on a modifier counts before all others.
const GOOD_TIER: u32 = 3;

const MANA: &str = "+# total maximum Mana";
const STRENGTH: &str = "+# total to Strength";
const DEXTERITY: &str = "+# total to Dexterity";
const INTELLIGENCE: &str = "+# total to Intelligence";
const DEFLECTION: &str = "Gain Deflection Rating equal to #% of Evasion Rating";
const RECHARGE: &str = "#% increased Energy Shield Recharge Rate";
const MANA_REGENERATION: &str = "#% increased Mana Regeneration Rate";
const REGENERATION: &str = "# Life Regeneration per second";
const AUGMENTS: &str = "#% increased effect of Socketed Augment Items";
const MORE_SPELL_DAMAGE: &str = "#% more Spell Damage";

const BOOTS: &[&str] = &["Immune to Chill", AUGMENTS, "Cannot be Frozen", DEFLECTION, MANA, INTELLIGENCE, DEXTERITY, STRENGTH, RECHARGE];
/// Attributes make no gloves dearer.
const GLOVES: &[&str] = &[
    AUGMENTS, MANA, "Leech #% of Physical Attack Damage as Life", DEFLECTION, "# to Accuracy Rating",
    "Leech #% of Physical Attack Damage as Mana", "Gain # Life per Enemy Hit with Attacks",
];
const HELMET: &[&str] = &[
    AUGMENTS, "#% increased Spirit Reservation Efficiency of Skills", MANA, INTELLIGENCE, REGENERATION, STRENGTH, DEXTERITY, DEFLECTION,
    RECHARGE, "# to Accuracy Rating",
];
const BODY: &[&str] = &[DEFLECTION, AUGMENTS, INTELLIGENCE, DEXTERITY, STRENGTH, RECHARGE, REGENERATION, "# to Stun Threshold"];
const FOCUS: &[&str] = &[MORE_SPELL_DAMAGE, "#% increased Curse Magnitudes", MANA, RECHARGE, MANA_REGENERATION, INTELLIGENCE];
const SHIELD: &[&str] = &[AUGMENTS, "Block Chance: #%", MANA, STRENGTH, DEXTERITY, INTELLIGENCE, DEFLECTION, RECHARGE];
const BELT: &[&str] = &[
    "Minions' Strikes have Melee Splash", "Minions have #% increased maximum Life", "Minions have #% increased Area of Effect",
    "Minions deal #% increased Damage with Command Skills", "On Corruption, Item gains two Enchantments",
    "Grants Skill: Purity of Lightning", "Grants Skill: Purity of Fire", "Grants Skill: Purity of Ice", "Has # Charm Slot",
    "#% increased Cast Speed during any Mana Flask Effect", "#% of Damage is taken from Mana before Life",
    "#% increased Flask Mana Recovery rate", "Flasks gain # charges per Second", STRENGTH, "#% increased Charm Effect Duration", MANA,
    "#% increased Spell Damage during any Flask Effect", "#% increased Flask Life Recovery rate", "# to Armour",
    "#% increased Charm Charges gained", "#% increased Flask Charges gained",
];
const RING: &[&str] = &[
    "#% to Maximum Quality", "+# total to all Attributes", "#% increased Curse Magnitudes", "#% increased Skill Speed", STRENGTH, MANA,
    DEXTERITY, INTELLIGENCE, "Leech #% of Physical Attack Damage as Life", MANA_REGENERATION, "# to Accuracy Rating", "# to Evasion Rating",
];
const AMULET: &[&str] = &[
    "#% to Maximum Quality", "#% increased Global Armour, Evasion and Energy Shield", "#% total increased maximum Energy Shield",
    "+# total to all Attributes", "+# total maximum Energy Shield", MANA, "#% of Damage taken Recouped as Life",
    "#% increased Evasion Rating", INTELLIGENCE, STRENGTH, DEXTERITY, "#% increased Armour", MANA_REGENERATION,
];
const QUIVER: &[&str] = &["# to Accuracy Rating", DEXTERITY, "Gain # Life per enemy killed"];
const SPELLS: &[&str] = &[
    MORE_SPELL_DAMAGE, "Allies in your Presence deal #% increased Damage", "Allies in your Presence have #% increased Cast Speed",
    "Allies in your Presence have #% increased Attack Speed", "Allies in your Presence have #% increased Critical Hit Chance",
    "Allies in your Presence have #% increased Critical Damage Bonus", "Minions have #% increased maximum Life",
    "# to maximum number of Elemental Infusions", "#% increased Exposure Effect", MANA, INTELLIGENCE, MANA_REGENERATION,
    "#% increased Presence Area of Effect",
];
const ATTACKS: &[&str] = &["Critical Hit Chance: #%", "Attacks per Second: #", "# to Accuracy Rating", DEXTERITY, STRENGTH];

fn wants(category: &str) -> &'static [&'static str] {
    match category {
        "Boots" => BOOTS,
        "Gloves" => GLOVES,
        "Helmet" => HELMET,
        "Body Armour" => BODY,
        "Focus" => FOCUS,
        "Shield" | "Buckler" | "Targe" | "CrestShield" => SHIELD,
        "Belt" => BELT,
        "Ring" => RING,
        "Amulet" => AMULET,
        "Quiver" => QUIVER,
        weapon if CASTER_WEAPON.contains(&weapon) => SPELLS,
        weapon if MARTIAL_WEAPON.contains(&weapon) => ATTACKS,
        _ => &[],
    }
}

/// The modifiers that a total adds up.
pub(crate) fn parts_of_total<'i>(refs: &str, item: &'i Item) -> Vec<&'i Modifier> {
    let end = refs.split_once("total ").map_or(refs, |(_, end)| end).trim_start_matches("increased ");
    let is_elemental = |own: &str| own.contains("Resistance") && ["Fire", "Cold", "Lightning", "all Elemental"].iter().any(|e| own.contains(e));
    let adds = |own: &str| own.ends_with(end) || (end == "Elemental Resistance" && is_elemental(own)) || (end.starts_with("to ") && own == "# to all Attributes");
    item.mods.iter().filter(|m| m.info.kind.is_explicit() && m.stats.iter().any(|s| adds(&s.stat.refs))).collect()
}

/// Whether a modifier of the item changes the value. Else it is only that of the base, which nearly every offer has too.
fn is_own(refs: &str, item: &Item) -> bool {
    let word = match refs {
        "Critical Hit Chance: #%" => "Critical Hit Chance",
        "Attacks per Second: #" => "increased Attack Speed",
        "Block Chance: #%" => "increased Block chance",
        _ => return true,
    };
    item.mods.iter().filter(|m| m.info.kind.is_explicit()).flat_map(|m| &m.stats).any(|s| s.stat.refs.contains(word))
}

/// The places of the filters that a search for the item can take in addition, the most wanted first. The offers that Devisio
/// saw in the league change the order.
pub fn wanted(filters: &[StatFilter], item: &Item, learned: Option<(&Learned, &str)>) -> Vec<usize> {
    if item.rarity != Some(Rarity::Rare) || item.veiled {
        return Vec::new();
    }
    let category = item.category.as_deref().unwrap_or_default();
    // All of the few modifiers of a jewel matter, and each has only one tier
    let is_jewel = category == "Jewel";
    let list = wants(category);
    let mut found: Vec<(bool, f64, usize)> = Vec::new();
    for (index, filter) in filters.iter().enumerate() {
        if filter.enabled || filter.hidden || filter.not || matches!(filter.tag, "rune" | "skill") {
            continue;
        }
        let place = |at: usize, all: usize| (all - at) as f64 / all as f64;
        let built_in = match list.iter().position(|refs| *refs == filter.refs.trim_end()) {
            Some(at) => Some(place(at, list.len())),
            None if is_jewel && filter.tag != "implicit" && filter.tag != "property" => Some(place(index, filters.len()) / 2.0),
            None => None,
        };
        let parts = if filter.tag == "pseudo" { parts_of_total(filter.refs.trim_end(), item) } else { Vec::new() };
        let ids = parts.iter().flat_map(|m| &m.stats).filter_map(|s| s.stat.ids("explicit")).flatten().chain(&filter.ids);
        let numbers: Vec<u64> = ids.filter_map(|id| number(id)).collect();
        let rank = match learned.filter(|_| filter.tag != "implicit" && filter.tag != "property") {
            Some((learned, league)) => learned.rank(league, category, &numbers, built_in),
            None => built_in,
        };
        let Some(rank) = rank else { continue };
        if !is_own(&filter.refs, item) {
            continue;
        }
        let tier = if filter.tag == "pseudo" { parts.iter().filter_map(|m| m.info.tier).min() } else { filter.tier };
        if tier.is_some_and(|tier| tier > WORST_TIER) {
            continue;
        }
        found.push((tier.is_some_and(|tier| tier > GOOD_TIER), rank, index));
    }
    found.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)).then(a.2.cmp(&b.2)));
    found.into_iter().map(|(_, _, index)| index).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{data, filters::stat_filters, lists::TradeLists, parser::parse};

    fn read(class: &str, base: &str, modifiers: &str) -> (Vec<StatFilter>, Item) {
        let text = format!("Item Class: {class}\nRarity: Rare\nA B\n{base}\n--------\nItem Level: 82\n--------\n{modifiers}\n");
        let item = parse(&text, &TradeLists::default()).unwrap();
        (stat_filters(&item, 10.0, true), item)
    }

    fn names(filters: &[StatFilter], item: &Item) -> Vec<String> {
        wanted(filters, item, None).into_iter().map(|i| filters[i].refs.trim_end().to_owned()).collect()
    }

    #[test]
    fn knows_every_modifier_it_looks_for() {
        let properties = ["Critical Hit Chance: #%", "Attacks per Second: #", "Block Chance: #%"];
        for list in [BOOTS, GLOVES, HELMET, BODY, FOCUS, SHIELD, BELT, RING, AMULET, QUIVER, SPELLS, ATTACKS] {
            for refs in list.iter().filter(|refs| !properties.contains(refs)) {
                assert!(data::by_language("en").stat_by_ref(refs, None).is_some(), "{refs}");
            }
        }
    }

    #[test]
    fn each_type_of_item_has_its_own_order() {
        let mana = "{ Prefix Modifier \"Blue\" (Tier: 1) }\n+164(150-164) to maximum Mana\n";
        let charge = "{ Suffix Modifier \"of X\" (Tier: 2) }\n+28(28-30) to Intelligence";
        let (filters, item) = read("Foci", "Tasalian Focus", &format!("{mana}{charge}"));
        assert_eq!(names(&filters, &item), [MANA, INTELLIGENCE]);
        let (filters, item) = read("Boots", "Sandsworn Sandals", &format!("{charge}\n{{ Suffix Modifier \"of Y\" (Tier: 2) }}\nImmune to Chill"));
        assert_eq!(names(&filters, &item), ["Immune to Chill", INTELLIGENCE]);
    }

    #[test]
    fn a_bad_tier_is_nothing_a_buyer_looks_for() {
        let line = |tier: u32| format!("{{ Prefix Modifier \"Blue\" (Tier: {tier}) }}\n+30(25-34) to maximum Mana");
        let (filters, item) = read("Foci", "Tasalian Focus", &line(9));
        assert!(names(&filters, &item).is_empty());
        let (filters, item) = read("Foci", "Tasalian Focus", &line(4));
        assert_eq!(names(&filters, &item), [MANA]);
    }

    #[test]
    fn what_only_the_base_gives_is_nothing_special() {
        let weapon = |modifiers: &str| {
            let text = format!(
                "Item Class: Quarterstaves\nRarity: Rare\nHate Spire\nHefty Quarterstaff\n--------\nPhysical Damage: 54-108\n\
                Critical Hit Chance: 10.00%\nAttacks per Second: 1.30\n--------\nItem Level: 80\n--------\n{modifiers}\n"
            );
            let item = parse(&text, &TradeLists::default()).unwrap();
            names(&stat_filters(&item, 10.0, true), &item)
        };
        let accuracy = "{ Prefix Modifier \"A\" (Tier: 1) }\n+600(551-650) to Accuracy Rating";
        assert_eq!(weapon(accuracy), ["# to Accuracy Rating"]);
        let speed = "{ Suffix Modifier \"of B\" (Tier: 2) }\n25(23-25)% increased Attack Speed";
        assert!(weapon(&format!("{accuracy}\n{speed}")).contains(&"Attacks per Second: #".to_owned()));
    }

    #[test]
    fn every_modifier_of_a_jewel_counts() {
        let modifiers = "{ Prefix Modifier \"Kinship\" (Tier: 1) }\nCompanions deal 17(12-18)% increased Damage\n\
            { Suffix Modifier \"of Prolonging\" (Tier: 1) }\n6(6-9)% increased Flask Effect Duration";
        let (filters, item) = read("Jewels", "Emerald", modifiers);
        assert_eq!(names(&filters, &item), ["#% increased Flask Effect Duration"]);
    }
}
