//! What all worn items give together, and what the character has with them. The game shows no program the values of a
//! character, so everything besides the gear comes from an imported build of Path of Building.

use crate::filters::with_increase;
use crate::item::{Item, ARMOUR};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Sums by name, such as `fire` in percent or `life`.
pub type Sums = BTreeMap<String, f64>;

/// The highest resistance without anything that raises it.
const CAP: f64 = 75.0;
pub const RESISTANCES: [&str; 4] = ["fire", "cold", "lightning", "chaos"];
pub const ATTRIBUTES: [&str; 3] = ["strength", "dexterity", "intelligence"];
/// Everything else the interface shows, in its order.
const OTHERS: [&str; 7] = ["life", "mana", "energy_shield", "armour", "evasion", "spirit", "speed"];

/// What a stat adds to, by its English text.
fn kinds(refs: &str) -> &'static [&'static str] {
    match refs {
        "#% to Fire Resistance" => &["fire"],
        "#% to Cold Resistance" => &["cold"],
        "#% to Lightning Resistance" => &["lightning"],
        "#% to Chaos Resistance" => &["chaos"],
        "#% to Fire and Cold Resistances" => &["fire", "cold"],
        "#% to Fire and Lightning Resistances" => &["fire", "lightning"],
        "#% to Cold and Lightning Resistances" => &["cold", "lightning"],
        "#% to Fire and Chaos Resistances" => &["fire", "chaos"],
        "#% to Cold and Chaos Resistances" => &["cold", "chaos"],
        "#% to Lightning and Chaos Resistances" => &["lightning", "chaos"],
        "#% to all Elemental Resistances" => &["fire", "cold", "lightning"],
        "#% to Maximum Fire Resistance" => &["max_fire"],
        "#% to Maximum Cold Resistance" => &["max_cold"],
        "#% to Maximum Lightning Resistance" => &["max_lightning"],
        "#% to Maximum Chaos Resistance" => &["max_chaos"],
        "#% to all Maximum Elemental Resistances" => &["max_fire", "max_cold", "max_lightning"],
        "#% to all maximum Resistances" => &["max_fire", "max_cold", "max_lightning", "max_chaos"],
        "# to Strength" => &["strength"],
        "# to Dexterity" => &["dexterity"],
        "# to Intelligence" => &["intelligence"],
        "# to Strength and Dexterity" => &["strength", "dexterity"],
        "# to Strength and Intelligence" => &["strength", "intelligence"],
        "# to Dexterity and Intelligence" => &["dexterity", "intelligence"],
        "# to all Attributes" => &["strength", "dexterity", "intelligence"],
        "# to maximum Life" => &["life"],
        "#% increased maximum Life" => &["life_more"],
        "# to maximum Mana" => &["mana"],
        "#% increased maximum Mana" => &["mana_more"],
        "# to maximum Energy Shield" => &["energy_shield"],
        "#% increased maximum Energy Shield" => &["energy_shield_more"],
        "# to Spirit" => &["spirit"],
        "#% increased Movement Speed" => &["speed"],
        _ => &[],
    }
}

fn add(sums: &mut Sums, kind: &str, value: f64) {
    if value != 0.0 {
        *sums.entry(kind.to_owned()).or_default() += value;
    }
}

/// What one item gives, without the damage of a weapon.
pub fn of_item(item: &Item) -> Sums {
    let mut sums = Sums::new();
    let item = &item.with_values();
    let is_armour = item.in_category(ARMOUR);
    for (info, stat) in item.mods.iter().flat_map(|m| m.stats.iter().map(|stat| (&m.info, stat))) {
        let Some(roll) = stat.roll.filter(|r| r.option.is_none()).map(|r| with_increase(info, r)) else { continue };
        for kind in kinds(&stat.stat.refs) {
            // In the values of the item itself already
            let is_local = is_armour && *kind == "energy_shield" || *kind == "spirit" && item.spirit.is_some();
            if !is_local {
                add(&mut sums, kind, roll.value);
            }
        }
    }
    let own = [("armour", item.armour), ("evasion", item.evasion), ("energy_shield", item.energy_shield), ("spirit", item.spirit)];
    own.iter().for_each(|(kind, value)| add(&mut sums, kind, value.unwrap_or(0.0)));
    for (attribute, needed) in ATTRIBUTES.iter().zip(item.requires) {
        add(&mut sums, &format!("needs_{attribute}"), f64::from(needed));
    }
    sums
}

/// What all items give. Of what they need only the highest counts.
pub fn of_all<'i>(items: impl IntoIterator<Item = &'i Item>) -> Sums {
    merged(items.into_iter().map(of_item))
}

/// The same from the sums of each item.
pub fn merged(items: impl IntoIterator<Item = Sums>) -> Sums {
    let mut all = Sums::new();
    for (kind, value) in items.into_iter().flatten() {
        let entry = all.entry(kind.clone()).or_default();
        *entry = if kind.starts_with("needs_") { entry.max(value) } else { *entry + value };
    }
    all
}

/// The values of a build as Path of Building worked them out, and what they have besides the gear.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Character {
    /// By the names of Path of Building, such as `TotalDPS`.
    pub build: Sums,
    /// What the passive tree, quests and the rest give, by the names of this file.
    pub rest: Sums,
}

fn get(sums: &Sums, kind: &str) -> f64 {
    sums.get(kind).copied().unwrap_or(0.0)
}

fn with_first_upper(text: &str) -> String {
    text[..1].to_uppercase() + &text[1..]
}

/// A pool such as life: its name here, in Path of Building, and what raises it there.
const POOLS: [(&str, &str, &str); 3] =
    [("life", "Life", "Spec:LifeInc"), ("mana", "Mana", "Spec:ManaInc"), ("energy_shield", "EnergyShield", "Spec:EnergyShieldInc")];

impl Character {
    /// Takes the gear out of the values of a build, so that other gear can be put in. None for a code without values.
    pub fn of_build(build: Sums, gear: &Sums) -> Option<Self> {
        if !build.contains_key("Life") || !build.contains_key("FireResist") {
            return None;
        }
        let mut rest = Sums::new();
        for kind in RESISTANCES {
            let name = with_first_upper(kind);
            let (shown, over) = (get(&build, &format!("{name}Resist")), get(&build, &format!("{name}ResistOverCap")));
            add(&mut rest, kind, shown + over - get(gear, kind));
            if over > 0.0 {
                // Only then the shown value is the highest possible one
                add(&mut rest, &format!("max_{kind}"), shown - CAP - get(gear, &format!("max_{kind}")));
            }
        }
        for (kind, name) in ATTRIBUTES.iter().zip(["Str", "Dex", "Int"]) {
            add(&mut rest, kind, get(&build, name) - get(gear, kind));
        }
        for (kind, name, raised) in POOLS {
            let more = format!("{kind}_more");
            let raise = 1.0 + (get(&build, raised) + get(gear, &more)) / 100.0;
            add(&mut rest, kind, get(&build, name) / raise.max(0.01) - get(gear, kind));
            add(&mut rest, &more, get(&build, raised));
        }
        add(&mut rest, "spirit", get(&build, "Spirit") - get(gear, "spirit"));
        Some(Self { build, rest })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Good,
    /// Below what players aim for.
    Low,
    /// Something does not work with it, such as an item that needs more of an attribute.
    Bad,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Total {
    pub kind: &'static str,
    pub value: f64,
    /// The part from the gear.
    pub gear: f64,
    /// The highest value that counts, for resistances.
    pub cap: Option<f64>,
    /// What the gear needs of an attribute, as far as it is known.
    pub needs: Option<f64>,
    pub state: State,
}

/// All values with this gear. Without a build that is the gear alone and, for elements, the penalty of the campaign.
pub fn totals(gear: &Sums, character: Option<&Character>, penalty: f64) -> Vec<Total> {
    let none = Sums::new();
    let rest = character.map_or(&none, |c| &c.rest);
    let one = |kind: &'static str| {
        let from_gear = get(gear, kind);
        let mut total = Total { kind, value: get(rest, kind) + from_gear, gear: from_gear, cap: None, needs: None, state: State::Good };
        if RESISTANCES.contains(&kind) {
            if character.is_none() && kind != "chaos" {
                total.value += penalty;
            }
            let max = format!("max_{kind}");
            // The game allows no more than this
            let cap = (CAP + get(rest, &max) + get(gear, &max)).min(90.0);
            total.cap = Some(cap);
            let wanted = if kind == "chaos" { 0.0 } else { cap };
            total.state = if total.value < 0.0 { State::Bad } else if total.value < wanted { State::Low } else { State::Good };
        } else if ATTRIBUTES.contains(&kind) {
            // The needs of gems and of items from a build are only in its values
            let known = character.map_or(0.0, |c| get(&c.build, &format!("Req{}", &with_first_upper(kind)[..3])));
            total.needs = Some(known.max(get(gear, &format!("needs_{kind}")))).filter(|n| *n > 0.0);
            // Without a build the attributes of the class are missing here
            let is_short = character.is_some() && total.needs.is_some_and(|needs| total.value < needs);
            total.state = if is_short { State::Bad } else { State::Good };
        } else if character.is_some() && POOLS.iter().any(|p| p.0 == kind) {
            let more = format!("{kind}_more");
            total.value *= 1.0 + (get(rest, &more) + get(gear, &more)) / 100.0;
        }
        total
    };
    let all = RESISTANCES.into_iter().chain(ATTRIBUTES).chain(OTHERS).map(one);
    // Those come from the gear and its quality together with the tree, which only Path of Building works out
    all.filter(|t| t.value != 0.0 || RESISTANCES.contains(&t.kind) || t.needs.is_some()).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Change {
    pub kind: String,
    pub old: f64,
    pub new: f64,
    pub cap: Option<f64>,
    pub needs: Option<f64>,
    pub better: bool,
    /// Worked out from the values of the build, which is close and not exact.
    pub is_estimate: bool,
}

/// How large a single hit can be until the character dies, compared with the old gear.
fn hits(old: &[Total], new: &[Total], character: &Character) -> Vec<Change> {
    let find = |all: &[Total], kind: &str| all.iter().find(|t| t.kind == kind).map_or(0.0, |t| t.cap.map_or(t.value, |cap| t.value.min(cap)));
    let pool = |all: &[Total], kind: &str| {
        // Chaos damage takes twice as much of the energy shield
        find(all, "life") + find(all, "energy_shield") * if kind == "chaos" { 0.5 } else { 1.0 }
    };
    let one = |kind: &&'static str| {
        let before = get(&character.build, &format!("{}MaximumHitTaken", with_first_upper(kind)));
        let taken = |all: &[Total]| (1.0 - find(all, kind) / 100.0).max(0.1);
        let start = pool(old, kind);
        if before <= 0.0 || !before.is_finite() || start <= 0.0 {
            return None;
        }
        let after = before * pool(new, kind) / start * taken(old) / taken(new);
        Some(Change { kind: format!("hit_{kind}"), old: before, new: after, cap: None, needs: None, better: after > before, is_estimate: true })
    };
    RESISTANCES.iter().filter_map(one).filter(|c| (c.new / c.old - 1.0).abs() > 0.005).collect()
}

/// What changes for the character when `new` is worn instead of `old`.
pub fn changes(old: &Sums, new: &Sums, character: Option<&Character>, penalty: f64) -> Vec<Change> {
    let (before, after) = (totals(old, character, penalty), totals(new, character, penalty));
    let kinds = RESISTANCES.into_iter().chain(ATTRIBUTES).chain(OTHERS);
    let one = |kind: &'static str| {
        let find = |all: &[Total]| all.iter().find(|t| t.kind == kind).cloned();
        let (a, b) = (find(&before), find(&after));
        let value = |t: &Option<Total>| t.as_ref().map_or(0.0, |t| t.value);
        let (old, new) = (value(&a), value(&b));
        let is_estimate = character.is_some() && POOLS.iter().any(|p| p.0 == kind);
        let (cap, needs) = (b.as_ref().and_then(|t| t.cap), b.as_ref().and_then(|t| t.needs));
        ((old - new).abs() > 0.05).then(|| Change { kind: kind.to_owned(), old, new, cap, needs, better: new > old, is_estimate })
    };
    let mut out: Vec<Change> = kinds.filter_map(one).collect();
    if let Some(character) = character {
        out.extend(hits(&before, &after, character));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lists::TradeLists;
    use crate::parser::parse;

    fn item(class: &str, base: &str, mods: &str) -> Item {
        let text = format!("Item Class: {class}\nRarity: Rare\nRune Loop\n{base}\n--------\nItem Level: 79\n--------\n{mods}");
        parse(&text, &TradeLists::default()).unwrap()
    }

    fn ring(mods: &str) -> Item {
        let lines: Vec<String> = mods.lines().map(|line| format!("{{ Suffix Modifier \"of X\" (Tier: 1) }}\n{line}")).collect();
        item("Rings", "Prismatic Ring", &(lines.join("\n") + "\n"))
    }

    fn find(all: &[Total], kind: &str) -> Total {
        all.iter().find(|t| t.kind == kind).unwrap_or_else(|| panic!("no {kind} in {all:?}")).clone()
    }

    #[test]
    fn adds_up_the_gear() {
        let gear = [ring("+30(26-30)% to Fire Resistance\n+12(10-12)% to all Elemental Resistances\n+20(17-20) to maximum Life"), ring("+13(12-13)% to Fire and Chaos Resistances\n-5% to Cold Resistance\n+9(9-12) to Strength")];
        let sums = of_all(&gear);
        assert_eq!((sums["fire"], sums["cold"], sums["lightning"], sums["chaos"]), (55.0, 7.0, 12.0, 13.0), "{sums:?}");
        assert_eq!((sums["life"], sums["strength"]), (20.0, 9.0));
        let all = totals(&sums, None, -60.0);
        assert_eq!((find(&all, "fire").value, find(&all, "fire").state), (-5.0, State::Bad));
        assert_eq!((find(&all, "chaos").value, find(&all, "chaos").state), (13.0, State::Good));
        assert_eq!(find(&totals(&sums, None, 0.0), "fire").state, State::Low);
    }

    #[test]
    fn counts_what_a_catalyst_adds() {
        let head = |increase: &str| format!("{{ Prefix Modifier \"Virile\" (Tier: 1) — Life{increase} }}\n+100(90-109) to maximum Life\n");
        let life = |increase: &str| of_item(&item("Rings", "Prismatic Ring", &head(increase)))["life"];
        assert_eq!((life(""), life(" — 20% Increased")), (100.0, 120.0));
    }

    #[test]
    fn does_not_count_the_values_of_armour_twice() {
        let text = "Item Class: Body Armours\nRarity: Rare\nHate Pelt\nSoldier Cuirass\n--------\nArmour: 500 (augmented)\n--------\nRequires: Level 65, 121 (unmet) Str\n--------\nItem Level: 80\n--------\n{ Prefix Modifier \"Hardened\" (Tier: 1) — Defences }\n+70(70-86) to Armour\n";
        let sums = of_item(&parse(text, &TradeLists::default()).unwrap());
        assert_eq!((sums["armour"], sums["needs_strength"]), (500.0, 121.0), "{sums:?}");
    }

    #[test]
    fn counts_the_values_of_a_unique_item() {
        let text = "Item Class: Helmets\nRarity: Unique\nAtziri's Disdain\nGold Circlet\n--------\nEnergy Shield: 220 (augmented)\n--------\nItem Level: 79\n--------\n{ Unique Modifier }\n+50(40-60) to maximum Energy Shield\n";
        assert_eq!(of_item(&parse(text, &TradeLists::default()).unwrap())["energy_shield"], 220.0);
    }

    fn character(gear: &Sums) -> Character {
        let build = [("Life", 2200.0), ("Spec:LifeInc", 10.0), ("FireResist", 75.0), ("FireResistOverCap", 5.0), ("ColdResist", 40.0),
            ("LightningResist", 77.0), ("LightningResistOverCap", 1.0), ("ChaosResist", -10.0), ("Str", 100.0), ("ReqStr", 95.0),
            ("ColdMaximumHitTaken", 4000.0), ("TotalDPS", 50_000.0)];
        Character::of_build(build.map(|(name, value)| (name.to_owned(), value)).into(), gear).unwrap()
    }

    #[test]
    fn uses_the_values_of_a_build() {
        let old = ring("+30(26-30)% to Fire Resistance\n+20(17-20) to maximum Life\n+9(9-12) to Strength");
        let new = ring("+40(36-40)% to Cold Resistance\n+120(110-120) to maximum Life");
        let (old, new) = (of_item(&old), of_item(&new));
        let own = character(&old);
        let same = totals(&old, Some(&own), -60.0);
        assert_eq!((find(&same, "fire").value, find(&same, "fire").cap, find(&same, "fire").state), (80.0, Some(75.0), State::Good));
        assert_eq!((find(&same, "lightning").cap, find(&same, "cold").state, find(&same, "chaos").state), (Some(77.0), State::Low, State::Bad));
        assert!((find(&same, "life").value - 2200.0).abs() < 1e-6);
        assert_eq!((find(&same, "strength").needs, find(&same, "strength").state), (Some(95.0), State::Good));

        let changed = changes(&old, &new, Some(&own), -60.0);
        let of = |kind: &str| changed.iter().find(|c| c.kind == kind).unwrap();
        assert_eq!((of("fire").old, of("fire").new, of("fire").better), (80.0, 50.0, false));
        // 100 more life, raised by the 10 % of the tree
        assert!((of("life").new - 2310.0).abs() < 1e-6 && of("life").is_estimate);
        assert_eq!((of("strength").new, of("strength").needs), (91.0, Some(95.0)));
        // From 40 % to the cap of 75 % each hit does 25 instead of 60, and there is 5 % more life
        assert!((of("hit_cold").new - 4000.0 * 1.05 * 60.0 / 25.0).abs() < 1.0, "{changed:?}");
        assert!(changes(&old, &old, Some(&own), 0.0).is_empty());
    }

    #[test]
    fn needs_the_values_of_a_build() {
        assert_eq!(Character::of_build(Sums::new(), &Sums::new()), None);
    }
}
