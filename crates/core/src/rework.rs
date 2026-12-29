//! What an item becomes with other runes, more quality or a catalyst, before anything is spent on it. The rules follow
//! the item editor of Kalandra (AGPL-3.0).

use crate::data::{by_language, english, BaseType, GameData};
use crate::filters::{matcher_for, max_sockets, rebuild, with_sign};
use crate::item::{is_weapon, Item, ModInfo, ModType, Modifier, ParsedStat, Rarity, ARMOUR};
use crate::lists::TradeLists;
use crate::stats::{parse_lines, Context};
use serde::{Deserialize, Serialize};

/// What the user wants to do. A missing part stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Change {
    pub quality: Option<i32>,
    /// The English name of a catalyst.
    pub catalyst: Option<String>,
    /// The English names of the runes, one for each socket, empty for an empty one. They replace all that are in it.
    pub runes: Option<Vec<String>>,
}

/// A rune or a catalyst that fits the item.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub effect: String,
    /// It stays in the item for good.
    pub bound: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choices {
    /// The amounts of quality to choose from.
    pub quality: Vec<i32>,
    pub catalysts: Vec<Choice>,
    pub runes: Vec<Choice>,
    /// The runes it has now, one for each used socket. Empty when nobody can tell which they are.
    pub fitted: Vec<String>,
    /// How many sockets it has, and how many it can have.
    pub sockets: u32,
    pub most_sockets: u32,
}

/// The kinds of modifiers that a catalyst makes stronger, as the texts of the game name them.
const CATALYSTS: &[(&str, &[&str])] = &[
    ("life_catalyst", &["LIFE_TAG"]),
    ("mana_catalyst", &["MANA_TAG"]),
    ("defences_catalyst", &["ARMOUR_TAG", "EVASION_TAG", "ENERGY_SHIELD_TAG"]),
    ("physical_catalyst", &["PHYSICAL_TAG"]),
    ("fire_catalyst", &["FIRE_TAG"]),
    ("cold_catalyst", &["COLD_TAG"]),
    ("lightning_catalyst", &["LIGHTNING_TAG"]),
    ("chaos_catalyst", &["CHAOS_TAG"]),
    ("attack_catalyst", &["ATTACK_TAG"]),
    ("caster_catalyst", &["CASTER_TAG"]),
    ("speed_catalyst", &["SPEED_TAG"]),
    ("attribute_catalyst", &["ATTRIBUTE_TAG"]),
    ("minion_catalyst", &["MINION_TAG"]),
];

fn takes_catalysts(item: &Item) -> bool {
    item.in_category(&["Ring", "Amulet", "Jewel"])
}

fn takes_runes(item: &Item) -> bool {
    item.in_category(ARMOUR) || item.category.as_deref().is_some_and(is_weapon)
}

fn tags_of(catalyst: &BaseType, data: &'static GameData) -> Vec<&'static str> {
    let kinds = CATALYSTS.iter().filter(|(kind, _)| catalyst.tags.iter().any(|tag| tag == kind));
    kinds.flat_map(|(_, keys)| keys.iter().map(|key| data.strings.get(key))).collect()
}

/// The lines that a rune adds to an item of the category, in English.
fn effect(rune: &BaseType, category: &str) -> Vec<String> {
    // The data names the largest shields in its own way
    let is_here = |c: &String| c == category || (c == "TowerShield" && category == "Shield");
    let lines: Vec<_> = rune.augment.iter().filter(|e| e.categories.iter().any(is_here)).collect();
    let mut next = 0;
    let mut out = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let mut text = line.string.clone();
        while text.contains('#') {
            // A number that only this line has belongs to it, and the others are in order
            let is_own = |at: &usize| lines.iter().enumerate().all(|(i, other)| i == index || other.values.get(*at) != line.values.get(*at));
            let at = (next..line.values.len()).find(is_own).unwrap_or(next);
            next = at + 1;
            text = text.replacen('#', &line.values.get(at).copied().unwrap_or(0.0).to_string(), 1);
        }
        out.push(text);
    }
    out
}

fn is_bound(rune: &BaseType, category: &str) -> bool {
    rune.augment.iter().any(|e| e.socket_bound && e.categories.iter().any(|c| c == category))
}

/// The modifier that a rune adds, in the language of the item.
fn modifier(item: &Item, rune: &BaseType) -> Option<Modifier> {
    let lines: Vec<String> = effect(rune, item.category.as_deref()?).iter().flat_map(|l| l.split('\n').map(str::to_owned).collect::<Vec<_>>()).collect();
    if lines.is_empty() {
        return None;
    }
    let lists = TradeLists::default();
    let (stats, unknown) = parse_lines(&Context { data: english(), lists: &lists, item }, &lines, ModType::Augment);
    if !unknown.is_empty() {
        log::warn!("unknown effect of {}: {unknown:?}", rune.ref_name);
    }
    let data = by_language(item.lang);
    let local = |own: ParsedStat| {
        let Some(stat) = data.stat_by_ref(&own.stat.refs, Some("rune")) else { return own };
        let matcher = matcher_for(&stat, own.roll.as_ref()).cloned();
        ParsedStat { matcher: matcher.unwrap_or(own.matcher), roll: own.roll, stat }
    };
    Some(Modifier { info: ModInfo::of(ModType::Augment), stats: stats.into_iter().map(local).collect() })
}

/// The effect of a modifier as the game writes it in the language of the item.
fn text_of(modifier: &Modifier) -> String {
    let line = |s: &ParsedStat| {
        let value = s.roll.map_or(0.0, |r| r.value);
        let mut text = s.matcher.string.clone();
        // Of `# to #` only the mean is known here
        if text.matches('#').count() == 1 {
            let value = if s.matcher.negate { -value } else { value };
            text = with_sign(&s.stat.refs, &text, value).replace('#', &value.abs().to_string());
        } else if text.contains('#') {
            text += &format!(" (⌀ {value})");
        }
        text
    };
    modifier.stats.iter().map(line).collect::<Vec<_>>().join("\n")
}

fn named(name: &str) -> Option<&'static BaseType> {
    english().items_by_ref("ITEM", name).first().copied()
}

/// A rune that is in the item.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Rune {
    /// Its English name.
    pub id: String,
    pub count: u32,
    /// What one of them does.
    pub effect: String,
    /// No other runes give the same numbers.
    pub is_sure: bool,
}

/// What is in the sockets. The text of an item only tells what all runes do together.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Fitted {
    pub runes: Vec<Rune>,
    /// Effects of runes that no known ones give, such as on an item that makes them stronger.
    pub unnamed: Vec<String>,
    /// How many sockets are empty, if that is sure.
    pub free: Option<u32>,
}

impl Fitted {
    /// The English name of the rune in each used socket.
    fn each(&self) -> Vec<String> {
        self.runes.iter().flat_map(|r| std::iter::repeat_n(r.id.clone(), r.count as usize)).collect()
    }
}

type Amounts = Vec<(String, f64)>;

fn amounts<'s>(stats: impl IntoIterator<Item = &'s ParsedStat>) -> Amounts {
    let mut out = Amounts::new();
    for stat in stats {
        // An effect without a number is there or not
        let value = stat.roll.map_or(1.0, |r| r.value);
        match out.iter_mut().find(|(refs, _)| *refs == stat.stat.refs) {
            Some((_, sum)) => *sum += value,
            None => out.push((stat.stat.refs.clone(), value)),
        }
    }
    out
}

/// No item needs more tries than this, and more answers would not tell more.
const MOST_ANSWERS: usize = 300;
const TINY: f64 = 0.01;

/// All ways to reach the amounts with at most `most` of the runes, each as the numbers of its runes in order.
fn ways(left: &Amounts, runes: &[(usize, Amounts)], most: u32, used: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    if left.iter().all(|(_, value)| value.abs() < TINY) {
        return out.push(used.clone());
    }
    if most == 0 {
        return;
    }
    for (at, (rune, gives)) in runes.iter().enumerate() {
        if out.len() >= MOST_ANSWERS {
            return;
        }
        let mut rest = left.clone();
        let fits = gives.iter().all(|(refs, value)| {
            let Some((_, amount)) = rest.iter_mut().find(|(known, _)| known == refs) else { return false };
            let is_enough = amount.signum() == value.signum() && amount.abs() + TINY > value.abs();
            *amount -= value;
            is_enough
        });
        if fits {
            used.push(*rune);
            ways(&rest, &runes[at..], most - 1, used, out);
            used.pop();
        }
    }
}

fn count(way: &[usize], rune: usize) -> u32 {
    way.iter().filter(|r| **r == rune).count() as u32
}

/// Which runes are in the item. `None` when it has no sockets.
pub fn fitted(item: &Item) -> Option<Fitted> {
    let sockets = item.sockets.filter(|n| *n > 0);
    let stats: Vec<&ParsedStat> = item.mods.iter().filter(|m| m.info.kind == ModType::Augment).flat_map(|m| &m.stats).collect();
    if stats.is_empty() {
        return sockets.map(|_| Fitted { free: sockets.filter(|_| item.unknown.is_empty()), ..Fitted::default() });
    }
    let most = sockets.unwrap_or_else(|| max_sockets(item).max(1));
    let wanted = amounts(stats.iter().copied());
    let mut names: Vec<&str> = Vec::new();
    let mut known: Vec<(usize, Modifier, Amounts)> = Vec::new();
    for base in english().items().iter().filter(|i| !i.augment.is_empty()) {
        if names.contains(&base.ref_name.as_str()) {
            continue;
        }
        let Some(modifier) = modifier(item, base).filter(|m| !m.stats.is_empty()) else { continue };
        let gives = amounts(&modifier.stats);
        if gives.iter().all(|(refs, _)| wanted.iter().any(|(other, _)| other == refs)) {
            known.push((names.len(), modifier, gives));
            names.push(&base.ref_name);
        }
    }
    let runes: Vec<(usize, Amounts)> = known.iter().map(|(rune, _, gives)| (*rune, gives.clone())).collect();
    let solve = |wanted: &Amounts, most: u32| {
        let mut out = Vec::new();
        ways(wanted, &runes, most, &mut Vec::new(), &mut out);
        out
    };
    // Usually there are several of the same kind
    let simplest = |ways: &[Vec<usize>]| {
        let kinds = |way: &Vec<usize>| way.iter().enumerate().filter(|(i, r)| *i == 0 || way[i - 1] != **r).count();
        ways.iter().min_by_key(|way| (kinds(way), way.len())).cloned()
    };
    let to_runes = |way: &[usize], ways: &[Vec<usize>]| {
        let mut kinds = way.to_vec();
        kinds.dedup();
        let rune = |rune: usize| Rune {
            id: names[rune].to_owned(),
            count: count(way, rune),
            effect: text_of(&known[rune].1),
            is_sure: ways.iter().all(|other| count(other, rune) == count(way, rune)),
        };
        kinds.into_iter().map(rune).collect::<Vec<_>>()
    };
    let all = solve(&wanted, most);
    if let Some(way) = simplest(&all) {
        let used = way.len() as u32;
        let is_known = item.unknown.is_empty() && all.iter().all(|other| other.len() == way.len());
        let free = sockets.filter(|_| is_known).map(|n| n.saturating_sub(used));
        return Some(Fitted { runes: to_runes(&way, &all), unnamed: Vec::new(), free });
    }
    // One effect without a known rune hides none of the others
    let (mut out, mut left) = (Fitted::default(), most);
    for part in wanted {
        let part = vec![part];
        let ways = solve(&part, left);
        if let Some(way) = simplest(&ways) {
            left -= way.len() as u32;
            out.runes.extend(to_runes(&way, &ways));
        } else {
            let own = stats.iter().filter(|s| s.stat.refs == part[0].0).map(|s| (*s).clone()).collect();
            out.unnamed.push(text_of(&Modifier { info: ModInfo::of(ModType::Augment), stats: own }));
        }
    }
    Some(out)
}

/// What can be done with the item. `None` when nothing can.
pub fn choices(item: &Item) -> Option<Choices> {
    let is_fine = item.is_modifiable() && item.rarity.is_some_and(|r| r != Rarity::Unique) && !item.unidentified;
    if !is_fine || !(takes_catalysts(item) || takes_runes(item)) {
        return None;
    }
    let data = by_language(item.lang);
    let local = |base: &BaseType| data.items_by_ref("ITEM", &base.ref_name).first().map_or_else(|| base.ref_name.clone(), |b| b.name.clone());
    if takes_catalysts(item) {
        let is_jewel = item.has_category("Jewel");
        let kind = if is_jewel { "jewel_catalyst" } else { "catalyst" };
        let fits = english().items().iter().filter(|i| i.trade_tag.is_some() && i.tags.iter().any(|tag| tag == kind));
        let catalysts = fits.map(|base| {
            let tags = tags_of(base, data);
            Choice { id: base.ref_name.clone(), name: local(base), effect: tags.join(", "), bound: false }
        });
        let quality = if is_jewel { vec![0, 20] } else { vec![0, 20, 30, 40, 50] };
        return Some(Choices { quality, catalysts: catalysts.collect(), runes: Vec::new(), fitted: Vec::new(), sockets: 0, most_sockets: 0 });
    }
    let category = item.category.clone().unwrap_or_default();
    let mut runes: Vec<Choice> = Vec::new();
    for base in english().items().iter().filter(|i| i.trade_tag.is_some() && !i.augment.is_empty()) {
        if runes.iter().any(|r| r.id == base.ref_name) {
            continue;
        }
        if let Some(modifier) = modifier(item, base).filter(|m| !m.stats.is_empty()) {
            runes.push(Choice { id: base.ref_name.clone(), name: local(base), effect: text_of(&modifier), bound: is_bound(base, &category) });
        }
    }
    let now = item.quality.unwrap_or(0);
    let mut quality = vec![0, 20];
    if !quality.contains(&now) {
        quality.push(now);
        quality.sort_unstable();
    }
    let sockets = item.sockets.unwrap_or(0);
    let fitted = fitted(item).filter(|f| f.unnamed.is_empty()).map_or(Vec::new(), |f| f.each());
    Some(Choices { quality, catalysts: Vec::new(), runes, fitted, sockets, most_sockets: sockets.max(max_sockets(item)) })
}

/// The item after the change.
pub fn apply(item: &Item, change: &Change) -> Item {
    let mut new = item.clone();
    if takes_catalysts(item) {
        if let Some(base) = change.catalyst.as_deref().and_then(named) {
            let tags = tags_of(base, by_language(item.lang));
            let quality = change.quality.unwrap_or(20);
            for info in new.mods.iter_mut().map(|m| &mut m.info).filter(|i| i.kind != ModType::Augment) {
                // Another catalyst takes the place of the one before
                let own = info.roll_incr.unwrap_or(0.0) - if info.roll_incr.is_some() { f64::from(item.quality.unwrap_or(0)) } else { 0.0 };
                let added = if info.tags.iter().any(|tag| tags.contains(&tag.as_str())) { f64::from(quality) } else { 0.0 };
                info.roll_incr = Some(own.max(0.0) + added).filter(|percent| *percent != 0.0);
            }
            new.quality = Some(quality);
        }
        return new;
    }
    if !takes_runes(item) {
        return new;
    }
    new.quality = change.quality.or(item.quality);
    if let Some(runes) = &change.runes {
        new.mods.retain(|m| m.info.kind != ModType::Augment);
        new.mods.extend(runes.iter().filter_map(|name| modifier(item, named(name)?)));
        new.sockets = Some(item.sockets.unwrap_or(0).max(runes.len() as u32));
    }
    rebuild(item, &mut new);
    new
}

/// What the change uses up, by the English name. For quality this is the most it can take, one piece for each percent.
pub fn costs(item: &Item, change: &Change) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = Vec::new();
    let mut add = |name: &str, count: u32| match out.iter_mut().find(|(known, _)| known == name) {
        Some((_, sum)) => *sum += count,
        None if count > 0 && !name.is_empty() => out.push((name.to_owned(), count)),
        None => {}
    };
    let missing = |from: i32| change.quality.map_or(0, |wanted| (wanted - from).max(0) as u32);
    if takes_catalysts(item) {
        if let Some(name) = &change.catalyst {
            // Quality of another kind is lost
            add(name, if change.quality.is_none() { 20 } else { missing(0) });
        }
        return out;
    }
    let polish = if item.in_category(ARMOUR) { "Armourer's Scrap" } else if item.in_category(crate::item::CASTER_WEAPON) { "Arcanist's Etcher" } else { "Blacksmith's Whetstone" };
    add(polish, missing(item.quality.unwrap_or(0)));
    if let Some(runes) = &change.runes {
        // The ones that stay cost nothing
        let mut there = fitted(item).map_or(Vec::new(), |f| f.each());
        for name in runes {
            match there.iter().position(|known| known == name) {
                Some(at) => drop(there.swap_remove(at)),
                None => add(name, 1),
            }
        }
        add("Artificer's Orb", (runes.len() as u32).saturating_sub(item.sockets.unwrap_or(0)));
    }
    out
}

/// A number that the item shows, by the key of its text in the interface.
pub fn properties(item: &Item) -> Vec<(&'static str, f64)> {
    let dps = |damage: Option<f64>| damage.zip(item.attack_speed).map(|(damage, speed)| damage * speed);
    let sum = [item.physical, item.elemental, item.chaos].into_iter().flatten().sum::<f64>();
    let all = [
        ("p_armour", item.armour),
        ("p_evasion", item.evasion),
        ("p_energy_shield", item.energy_shield),
        ("p_ward", item.ward),
        ("p_block", item.block),
        ("p_dps", dps(Some(sum).filter(|sum| *sum > 0.0))),
        ("p_physical", dps(item.physical)),
        ("p_elemental", dps(item.elemental)),
        ("p_speed", item.attack_speed),
        ("p_crit", item.crit),
        ("p_spirit", item.spirit),
    ];
    all.into_iter().filter_map(|(key, value)| Some((key, value?))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filters::stat_filters;
    use crate::parser::parse;

    const HELMET: &str = "Item Class: Helmets
Rarity: Rare
Doom Veil
Ancestral Tiara
--------
Energy Shield: 130 (augmented)
--------
Requires: Level 78, 124 Int
--------
Sockets: S 
--------
Item Level: 81
--------
{ Prefix Modifier \"Shimmering\" (Tier: 5) — Energy Shield }
30(27-32)% increased Energy Shield
{ Suffix Modifier \"of the Salamander\" (Tier: 7) — Elemental, Fire, Resistance }
+13(11-15)% to Fire Resistance";

    const BOW: &str = "Item Class: Bows
Rarity: Rare
Doom Bow
Shortbow
--------
Physical Damage: 20-30
Critical Hit Chance: 5.00%
Attacks per Second: 1.25
--------
Item Level: 60
--------
{ Suffix Modifier \"of Skill\" (Tier: 8) — Attack, Speed }
5(5-7)% increased Attack Speed";

    const RING: &str = "Item Class: Rings
Rarity: Rare
Doom Knot
Iron Ring
--------
Item Level: 60
--------
{ Prefix Modifier \"Healthy\" (Tier: 7) — Life }
+40(30-49) to maximum Life
{ Suffix Modifier \"of the Salamander\" (Tier: 7) — Elemental, Fire, Resistance }
+10(8-12)% to Fire Resistance";

    fn item(text: &str) -> Item {
        parse(text, &TradeLists::default()).unwrap()
    }

    fn runes(names: &[&str]) -> Change {
        Change { runes: Some(names.iter().map(|n| (*n).to_owned()).collect()), ..Change::default() }
    }

    fn total(item: &Item, refs: &str) -> Option<f64> {
        stat_filters(item, 0.0, false).iter().find(|f| f.refs == refs).and_then(|f| Some(f.range.as_ref()?.value))
    }

    #[test]
    fn a_rune_changes_the_property_and_the_totals() {
        let helmet = item(HELMET);
        assert_eq!(apply(&helmet, &Change::default()).energy_shield, Some(130.0));
        // 130 at 30 % is a base of 100
        let iron = apply(&helmet, &runes(&["Iron Rune"]));
        assert_eq!(iron.energy_shield, Some(146.0));
        let better = apply(&iron, &Change { quality: Some(20), ..Change::default() });
        assert_eq!(better.energy_shield, Some(175.0));
        // Another rune takes the place of the first, so everything goes back
        let fire = apply(&iron, &runes(&["Desert Rune"]));
        assert_eq!(fire.energy_shield, Some(130.0));
        assert_eq!(total(&fire, "#% total Elemental Resistance"), Some(27.0));
        assert_eq!(apply(&iron, &runes(&[""])).energy_shield, Some(130.0));
        assert_eq!(costs(&helmet, &runes(&["Iron Rune"])), [("Iron Rune".to_owned(), 1)]);
    }

    #[test]
    fn a_weapon_gets_damage_of_another_kind() {
        let bow = item(BOW);
        let fire = apply(&bow, &runes(&["Desert Rune", "Iron Rune"]));
        assert_eq!((fire.physical, fire.elemental, fire.attack_speed), (Some(29.0), Some(9.0), Some(1.25)));
        let shown = properties(&fire);
        assert!(shown.contains(&("p_dps", 47.5)) && shown.contains(&("p_physical", 36.25)), "{shown:?}");
        // The bow has no sockets yet
        let costs = costs(&bow, &Change { quality: Some(20), ..runes(&["Iron Rune", "Iron Rune"]) });
        assert_eq!(costs, [("Blacksmith's Whetstone".to_owned(), 20), ("Iron Rune".to_owned(), 2), ("Artificer's Orb".to_owned(), 2)]);
    }

    #[test]
    fn a_catalyst_raises_its_kind_of_modifiers() {
        let ring = item(RING);
        let with = |name: &str, quality| apply(&ring, &Change { catalyst: Some(name.into()), quality: Some(quality), ..Change::default() });
        let life = with("Flesh Catalyst", 20);
        assert_eq!(total(&life, "+# total maximum Life"), Some(48.0));
        assert_eq!(total(&life, "#% total Elemental Resistance"), Some(10.0));
        // The next one takes its place
        let fire = apply(&life, &Change { catalyst: Some("Xoph's Catalyst".into()), quality: Some(30), ..Change::default() });
        assert_eq!((total(&fire, "+# total maximum Life"), total(&fire, "#% total Elemental Resistance")), (Some(40.0), Some(13.0)));
        let choices = choices(&ring).unwrap();
        assert_eq!((choices.catalysts.len(), choices.runes.len()), (13, 0));
        assert_eq!(choices.catalysts.iter().find(|c| c.id == "Flesh Catalyst").unwrap().effect, "Life");
    }

    #[test]
    fn offers_what_fits_and_only_where_it_can_be_done() {
        let helmet = item(HELMET);
        let found = choices(&helmet).unwrap();
        assert_eq!((found.sockets, found.most_sockets), (1, 1));
        assert!(found.runes.len() > 60, "{}", found.runes.len());
        let iron = found.runes.iter().find(|r| r.id == "Iron Rune").unwrap();
        assert_eq!(iron.effect, "16% increased Armour, Evasion and Energy Shield");
        let adept = found.runes.iter().find(|r| r.id == "Adept Rune").unwrap();
        assert_eq!(adept.effect, "+9 to Dexterity");
        assert!(found.runes.iter().all(|r| !r.effect.contains('#') || r.effect.contains('⌀')));
        assert_eq!(choices(&Item { corrupted: true, ..helmet.clone() }), None);
        assert_eq!(choices(&Item { rarity: Some(Rarity::Unique), ..helmet }), None);
    }

    #[test]
    fn every_rune_can_be_read() {
        for (category, base) in [("Helmet", HELMET), ("Bow", BOW)] {
            let item = item(base);
            for rune in english().items().iter().filter(|i| i.augment.iter().any(|e| e.categories.iter().any(|c| c == category))) {
                let modifier = modifier(&item, rune).unwrap();
                assert!(!modifier.stats.is_empty(), "{}: {:?}", rune.ref_name, effect(rune, category));
            }
        }
    }

    fn names(item: &Item) -> Vec<(String, u32, bool)> {
        fitted(item).unwrap().runes.into_iter().map(|r| (r.id, r.count, r.is_sure)).collect()
    }

    fn with(item: &str, sockets: &str, runes: &str) -> Item {
        let text = item.replacen("--------\nItem Level", &format!("--------\nSockets: {sockets}\n--------\nItem Level"), 1);
        let text = text.replacen("--------\n{", &format!("--------\n{runes}\n--------\n{{"), 1);
        parse(&text, &TradeLists::default()).unwrap()
    }

    #[test]
    fn tells_which_runes_are_in_the_item() {
        let bow = with(BOW, "S S", "36% increased Physical Damage (rune)");
        // 20 and 16 give as much, but two of a kind are more usual
        assert_eq!(names(&bow), [("Greater Iron Rune".to_owned(), 2, false)]);
        let bow = with(BOW, "S S", "40% increased Physical Damage (rune)");
        assert_eq!(names(&bow), [("Perfect Iron Rune".to_owned(), 2, true)]);
        assert_eq!(fitted(&bow).unwrap().free, Some(0));
        let bow = with(BOW, "S S", "16% increased Physical Damage (rune)");
        assert_eq!((names(&bow), fitted(&bow).unwrap().free), (vec![("Iron Rune".to_owned(), 1, true)], Some(1)));
        assert_eq!(fitted(&bow).unwrap().runes[0].effect, "16% increased Physical Damage");
    }

    #[test]
    fn tells_empty_sockets_and_unknown_effects() {
        let text = BOW.replacen("--------\nItem Level", "--------\nSockets: S S\n--------\nItem Level", 1);
        let empty = fitted(&parse(&text, &TradeLists::default()).unwrap()).unwrap();
        assert_eq!((empty.runes.len(), empty.free), (0, Some(2)));
        assert_eq!(fitted(&parse(BOW, &TradeLists::default()).unwrap()), None);
        let odd = fitted(&with(BOW, "S S", "17% increased Physical Damage (rune)\nLeeches 6% of Physical Damage as Life (rune)")).unwrap();
        assert_eq!(odd.unnamed, ["17% increased Physical Damage"]);
        assert_eq!((odd.runes[0].id.as_str(), odd.free), ("Body Rune", None));
    }

    #[test]
    fn runes_that_stay_cost_nothing() {
        let bow = with(BOW, "S S", "40% increased Physical Damage (rune)");
        assert_eq!(choices(&bow).unwrap().fitted, ["Perfect Iron Rune", "Perfect Iron Rune"]);
        assert_eq!(costs(&bow, &runes(&["Perfect Iron Rune", "Body Rune"])), [("Body Rune".to_owned(), 1)]);
    }

    #[test]
    fn knows_the_runes_of_real_items() {
        let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!("../tests/fixtures/reference-items.json")).unwrap();
        let texts = cases.iter().filter_map(|c| c["text"].as_str()).filter(|t| t.contains("(rune)"));
        let mut count = 0;
        for text in texts {
            let item = parse(text, &TradeLists::default()).unwrap();
            let found = fitted(&item).unwrap();
            println!("{:?} {found:?}", item.info.ref_name);
            // The data does not know this one in a body armour yet
            assert!(found.unnamed.is_empty() || found.unnamed == ["Iron Reflexes"], "{found:?}");
            count += found.runes.len();
        }
        assert!(count >= 11, "{count}");
    }
}
