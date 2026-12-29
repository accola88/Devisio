//! How dangerous a waystone is. The weights are a judgement, and the user can overrule each modifier.

use crate::data::GameData;
use crate::item::Item;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rating {
    /// What the user looks for in a waystone. It takes no danger away.
    Good,
    Fine,
    Careful,
    Avoid,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Threat {
    /// The English text, which names the modifier in the settings.
    pub refs: String,
    pub text: String,
    pub rating: Rating,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Danger {
    /// From 0 to 100.
    pub score: u32,
    pub rating: Rating,
    /// The worst first.
    pub threats: Vec<Threat>,
}

/// The modifiers with their weight at a usual roll.
const WEIGHTS: &[(&str, f64, f64)] = &[
    ("Players and their Minions deal no damage for 3 out of every 10 seconds", 32.0, 0.0),
    ("Players have #% less Recovery Rate of Life and Energy Shield", 26.0, 40.0),
    ("#% maximum Player Resistances", 26.0, 10.0),
    ("Monsters have #% increased Attack, Cast and Movement Speed", 22.0, 25.0),
    ("Monsters have #% increased Critical Hit Chance", 14.0, 200.0),
    ("Monsters have #% Critical Damage Bonus", 12.0, 30.0),
    ("Monsters deal #% of Damage as Extra Chaos", 20.0, 25.0),
    ("Monsters deal #% of Damage as Extra Cold", 15.0, 30.0),
    ("Monsters deal #% of Damage as Extra Fire", 15.0, 30.0),
    ("Monsters deal #% of Damage as Extra Lightning", 17.0, 30.0),
    ("Rare Monsters deal #% increased Damage", 14.0, 30.0),
    ("Monsters fire # additional Projectiles", 16.0, 2.0),
    ("Area has patches of Mana Siphoning Ground", 18.0, 0.0),
    ("Area has patches of Shocked Ground", 13.0, 0.0),
    ("Area has patches of Ignited Ground", 8.0, 0.0),
    ("Area has patches of Chilled Ground", 8.0, 0.0),
    ("Players are Cursed with Elemental Weakness", 14.0, 0.0),
    ("Players are Cursed with Temporal Chains", 15.0, 0.0),
    ("Players are Cursed with Enfeeble", 9.0, 0.0),
    ("Players are periodically Cursed with Elemental Weakness", 11.0, 0.0),
    ("Players are periodically Cursed with Temporal Chains", 12.0, 0.0),
    ("Players are periodically Cursed with Enfeeble", 7.0, 0.0),
    ("Players gain #% reduced Flask Charges", 11.0, 40.0),
    ("Players have #% more Cooldown Recovery Rate", 7.0, 25.0),
    ("Players have #% more Recovery Rate of Life, Mana and Energy Shield", 22.0, 40.0),
    ("Monsters have #% chance to inflict Bleeding on Hit", 8.0, 20.0),
    ("Monsters have #% chance to Poison on Hit", 9.0, 30.0),
    ("Monsters Break Armour equal to #% of Physical Damage dealt", 8.0, 30.0),
    ("Monsters have #% chance to steal Power, Frenzy and Endurance charges on Hit", 5.0, 40.0),
    ("Monsters have #% increased Area of Effect", 6.0, 50.0),
    ("Monsters gain #% of maximum Life as Extra maximum Energy Shield", 5.0, 40.0),
    ("Monsters have #% increased Shock Chance", 6.0, 60.0),
    ("Monsters have #% increased Freeze Buildup", 8.0, 60.0),
    ("Monsters have #% increased Stun Buildup", 6.0, 60.0),
    ("Players in Area are #% Delirious", 18.0, 30.0),
    ("Rare Monsters have # additional Modifier", 9.0, 1.0),
    ("Unique Monsters have # additional Rare Modifier", 9.0, 1.0),
];

/// Modifiers that make a waystone better. None is good by itself, since that depends on what the user farms.
const REWARDS: &[&str] = &[
    "#% increased Gold found in this Area", "#% increased Experience gain", "#% increased number of Monster Packs",
    "#% increased Magic Pack Size", "Area has #% chance to contain a Strongbox", "Area contains # additional packs of Beasts",
    "Area contains # additional packs of Undead", "Area contains # additional packs of Vaal Monsters",
    "Area contains # additional packs of Ezomyte Monsters",
];

/// The modifiers that the user can always rate, as their English texts. Any other one can be rated on a waystone that has it.
pub fn known() -> impl Iterator<Item = &'static str> {
    WEIGHTS.iter().map(|w| w.0).chain(REWARDS.iter().copied())
}

/// The modifier in a language. On waystones the player always gets less, never more.
pub fn text(data: &GameData, refs: &str) -> String {
    let stat = data.stat_by_ref(refs, None);
    let matcher = stat.as_ref().and_then(|s| s.matchers.iter().find(|m| m.negate && refs.starts_with("Players ")).or(s.matchers.first()));
    matcher.map_or(refs, |m| &m.string).to_owned()
}

/// What a modifier counts as at a usual roll, without a rating of the user.
pub fn usual(refs: &str) -> Rating {
    match WEIGHTS.iter().find(|w| w.0 == refs) {
        Some((_, weight, _)) if *weight >= AVOID => Rating::Avoid,
        Some((_, weight, _)) if *weight >= CAREFUL => Rating::Careful,
        _ => Rating::Fine,
    }
}

/// Weights at which one modifier alone gets a rating.
const AVOID: f64 = 24.0;
const CAREFUL: f64 = 12.0;

/// None for anything but a waystone with modifiers.
pub fn danger(item: &Item, own: &BTreeMap<String, Rating>) -> Option<Danger> {
    if !item.has_category("Map") || item.mods.is_empty() {
        return None;
    }
    let mut score = 0.0;
    let mut threats = Vec::new();
    for stat in item.mods.iter().flat_map(|m| &m.stats) {
        let refs = &stat.stat.refs;
        let value = stat.roll.map(|r| r.value.abs());
        let known = WEIGHTS.iter().find(|(name, ..)| name == refs);
        let judged = known.map_or(0.0, |(_, weight, usual)| match value {
            Some(value) if *usual > 0.0 => weight * (value / usual).clamp(0.5, 1.6),
            _ => *weight,
        });
        let (weight, rating) = match own.get(refs) {
            Some(Rating::Avoid) => (judged.max(50.0), Rating::Avoid),
            Some(Rating::Careful) => (judged.clamp(CAREFUL, AVOID), Rating::Careful),
            // Wanted, but no less dangerous
            Some(Rating::Good) => (judged, Rating::Good),
            Some(own) => (0.0, *own),
            None if judged >= AVOID => (judged, Rating::Avoid),
            None if judged >= CAREFUL => (judged, Rating::Careful),
            None => (judged, Rating::Fine),
        };
        score += weight;
        let text = match value.filter(|_| stat.matcher.string.matches('#').count() == 1) {
            Some(value) => stat.matcher.string.replace('#', &value.to_string()),
            None => stat.matcher.string.clone(),
        };
        threats.push((weight, Threat { refs: refs.clone(), text, rating }));
    }
    // What the user looks for stands before the many lines that do not matter
    let place = |rating: Rating| match rating {
        Rating::Avoid => 0,
        Rating::Careful => 1,
        Rating::Good => 2,
        Rating::Fine => 3,
    };
    threats.sort_by(|a, b| place(a.1.rating).cmp(&place(b.1.rating)).then(b.0.total_cmp(&a.0)));
    let score = f64::min(score, 100.0).round() as u32;
    let worst = threats.first().map_or(Rating::Fine, |t| t.1.rating);
    let total = match score {
        70.. => Rating::Avoid,
        35.. => Rating::Careful,
        _ => Rating::Fine,
    };
    Some(Danger { score, rating: worst.max(total), threats: threats.into_iter().map(|t| t.1).collect() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lists::TradeLists;
    use crate::parser::parse;

    #[test]
    fn knows_every_weighted_modifier() {
        for name in known() {
            assert!(crate::data::english().stat_by_ref(name, None).is_some(), "{name}");
        }
    }

    #[test]
    fn a_player_never_gets_more() {
        let texts: Vec<String> = known().map(|refs| text(crate::data::english(), refs)).collect();
        let good = |t: &&String| t.starts_with("Players ") && ["% more", "% increased"].iter().any(|word| t.contains(word));
        assert_eq!(texts.iter().find(good), None);
        let german = text(crate::data::by_language("de"), "Players have #% less Recovery Rate of Life and Energy Shield");
        assert!(german.contains("weniger"), "{german}");
    }

    #[test]
    fn follows_the_ratings_of_the_user() {
        let text = "Item Class: Waystones\nRarity: Rare\nTranquil Progression\nWaystone (Tier 15)\n--------\nItem Level: 81\n--------\n{ Prefix Modifier \"Puncturing\" (Tier: 1) }\nMonsters have 18(15-20)% chance to inflict Bleeding on Hit\n{ Suffix Modifier \"of Shocking\" (Tier: 1) }\nArea has patches of Shocked Ground — Unscalable Value\n";
        let item = parse(text, &TradeLists::default()).unwrap();
        let found = danger(&item, &BTreeMap::new()).unwrap();
        assert_eq!((found.rating, found.threats.len()), (Rating::Careful, 2), "{found:?}");
        assert_eq!(found.threats[0].text, "Area has patches of Shocked Ground");

        let own = BTreeMap::from([("Monsters have #% chance to inflict Bleeding on Hit".to_owned(), Rating::Avoid)]);
        let strict = danger(&item, &own).unwrap();
        assert_eq!(strict.rating, Rating::Avoid);
        assert!(strict.threats[0].text.contains("18%") && strict.score > found.score);
    }

    #[test]
    fn a_wanted_modifier_takes_no_danger_away() {
        let read = |modifiers: &[&str]| {
            let lines: String = modifiers.iter().map(|m| format!("{{ Prefix Modifier \"A\" (Tier: 1) }}\n{m}\n")).collect();
            parse(&format!("Item Class: Waystones\nRarity: Rare\nA\nWaystone (Tier 15)\n--------\nItem Level: 81\n--------\n{lines}"), &TradeLists::default()).unwrap()
        };
        let (packs, chaos) = ("Area contains 8 additional packs of Vaal Monsters", "Monsters deal 39% of Damage as Extra Chaos");
        let own = BTreeMap::from([("Area contains # additional packs of Vaal Monsters".to_owned(), Rating::Good)]);
        let both = danger(&read(&[packs, "Monsters have 30% increased Stun Buildup", chaos]), &own).unwrap();
        assert_eq!(both.threats.iter().map(|t| t.rating).collect::<Vec<_>>(), [Rating::Avoid, Rating::Good, Rating::Fine]);
        assert_eq!(both.rating, Rating::Avoid);
        let more = "Rare Monsters have 1 additional Modifier";
        let wanted = BTreeMap::from([("Rare Monsters have # additional Modifier".to_owned(), Rating::Good)]);
        let score = |own: &BTreeMap<String, Rating>| danger(&read(&[more, chaos]), own).unwrap().score;
        assert_eq!(score(&wanted), score(&BTreeMap::new()));
        // Good is no rating of a whole waystone
        assert_eq!(danger(&read(&[packs]), &own).unwrap().rating, Rating::Fine);
    }
}
