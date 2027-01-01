//! The parsed item and the item categories.

use crate::data::{BaseType, Matcher, Stat};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rarity {
    Normal,
    Magic,
    Rare,
    Unique,
}

impl Rarity {
    pub fn as_str(self) -> &'static str {
        match self {
            Rarity::Normal => "Normal",
            Rarity::Magic => "Magic",
            Rarity::Rare => "Rare",
            Rarity::Unique => "Unique",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModType {
    Pseudo,
    Explicit,
    Implicit,
    Crafted,
    Enchant,
    Veiled,
    Fractured,
    Augment,
    Sanctum,
    Desecrated,
    Skill,
}

impl ModType {
    /// The name of the type in trade ids.
    pub fn as_str(self) -> &'static str {
        match self {
            ModType::Pseudo => "pseudo",
            ModType::Explicit => "explicit",
            ModType::Implicit => "implicit",
            ModType::Crafted => "crafted",
            ModType::Enchant => "enchant",
            ModType::Veiled => "veiled",
            ModType::Fractured => "fractured",
            ModType::Augment => "rune",
            ModType::Sanctum => "sanctum",
            ModType::Desecrated => "desecrated",
            ModType::Skill => "skill",
        }
    }

    pub fn is_explicit(self) -> bool {
        use ModType::*;
        matches!(self, Explicit | Fractured | Veiled | Desecrated | Crafted | Sanctum)
    }

    /// The trade site also finds these by the explicit id of the stat.
    pub fn searched_as_explicit(self) -> bool {
        matches!(self, ModType::Fractured | ModType::Desecrated | ModType::Crafted)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Generation {
    Prefix,
    Suffix,
    Corrupted,
    Mutated,
}

impl Generation {
    pub fn as_str(self) -> &'static str {
        match self {
            Generation::Prefix => "prefix",
            Generation::Suffix => "suffix",
            Generation::Corrupted => "corrupted",
            Generation::Mutated => "mutated",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModInfo {
    pub kind: ModType,
    pub generation: Option<Generation>,
    pub name: Option<String>,
    pub tier: Option<u32>,
    pub rank: Option<u32>,
    pub tags: Vec<String>,
    /// Percent by which quality raises the rolls.
    pub roll_incr: Option<f64>,
}

impl ModInfo {
    pub fn of(kind: ModType) -> Self {
        Self { kind, generation: None, name: None, tier: None, rank: None, tags: Vec::new(), roll_incr: None }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Roll {
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub option: Option<f64>,
    pub dp: bool,
    pub unscalable: bool,
}

#[derive(Debug, Clone)]
pub struct ParsedStat {
    pub stat: Arc<Stat>,
    pub matcher: Matcher,
    pub roll: Option<Roll>,
}

#[derive(Debug, Clone)]
pub struct Modifier {
    pub info: ModInfo,
    pub stats: Vec<ParsedStat>,
}

/// A bonus line of a waystone.
#[derive(Debug, Clone)]
pub struct MapProp {
    /// The trade filter that searches it.
    pub id: &'static str,
    pub text: &'static str,
    pub value: f64,
    /// The line of the item, in its language.
    pub line: String,
}

#[derive(Debug, Clone, Default)]
pub struct Item {
    pub rarity: Option<Rarity>,
    pub category: Option<String>,
    /// The name line and the base type line of the item text.
    pub name: String,
    pub base_type: Option<String>,
    pub info: BaseType,
    pub raw_text: String,
    pub lang: &'static str,

    pub item_level: Option<u32>,
    pub required_level: Option<u32>,
    /// The strength, dexterity and intelligence it needs.
    pub requires: [u32; 3],
    pub quality: Option<i32>,
    pub gem_level: Option<u32>,
    pub stack: Option<(u32, u32)>,
    pub sockets: Option<u32>,
    pub area_level: Option<u32>,
    pub note: Option<String>,

    pub armour: Option<f64>,
    pub evasion: Option<f64>,
    pub energy_shield: Option<f64>,
    pub block: Option<f64>,
    pub ward: Option<f64>,

    pub physical: Option<f64>,
    pub elemental: Option<f64>,
    pub chaos: Option<f64>,
    pub attack_speed: Option<f64>,
    pub crit: Option<f64>,
    pub reload: Option<f64>,
    pub spirit: Option<f64>,
    /// The values above of a unique item, which has none there: a search for it goes by its rolls.
    pub values: Option<Box<Values>>,

    pub map_tier: Option<u32>,
    pub map_props: Vec<MapProp>,

    pub unidentified: bool,
    /// How good its modifiers will at least be.
    pub unidentified_tier: Option<u32>,
    pub corrupted: bool,
    pub unmodifiable: bool,
    pub mirrored: bool,
    pub sanctified: bool,
    pub foil: bool,
    pub veiled: bool,

    pub mods: Vec<Modifier>,
    pub unknown: Vec<String>,
}

/// The numbers in the upper part of the item text.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Values {
    armour: Option<f64>,
    evasion: Option<f64>,
    energy_shield: Option<f64>,
    block: Option<f64>,
    ward: Option<f64>,
    physical: Option<f64>,
    elemental: Option<f64>,
    chaos: Option<f64>,
    attack_speed: Option<f64>,
    crit: Option<f64>,
    reload: Option<f64>,
    spirit: Option<f64>,
}

impl Item {
    /// Moves the numbers away from the upper part, so that no search uses them.
    pub(crate) fn put_values_away(&mut self) {
        self.values = Some(Box::new(Values {
            armour: self.armour.take(),
            evasion: self.evasion.take(),
            energy_shield: self.energy_shield.take(),
            block: self.block.take(),
            ward: self.ward.take(),
            physical: self.physical.take(),
            elemental: self.elemental.take(),
            chaos: self.chaos.take(),
            attack_speed: self.attack_speed.take(),
            crit: self.crit.take(),
            reload: self.reload.take(),
            spirit: self.spirit.take(),
        }));
    }

    /// The item with all its numbers, also for a unique one.
    pub fn with_values(&self) -> Self {
        let mut item = self.clone();
        if let Some(values) = item.values.take() {
            item.armour = values.armour;
            item.evasion = values.evasion;
            item.energy_shield = values.energy_shield;
            item.block = values.block;
            item.ward = values.ward;
            item.physical = values.physical;
            item.elemental = values.elemental;
            item.chaos = values.chaos;
            item.attack_speed = values.attack_speed;
            item.crit = values.crit;
            item.reload = values.reload;
            item.spirit = values.spirit;
        }
        item
    }

    pub fn is_modifiable(&self) -> bool {
        self.info.craftable.is_some() && !self.corrupted && !self.mirrored && !self.sanctified
    }

    pub fn in_category(&self, set: &[&str]) -> bool {
        self.category.as_deref().is_some_and(|c| set.contains(&c))
    }

    pub fn has_category(&self, category: &str) -> bool {
        self.category.as_deref() == Some(category)
    }

    /// What the currency exchange trades. It takes no corrupted gems, and its price for logbooks is that of the lowest level.
    pub fn is_goods(&self) -> bool {
        self.info.trade_tag.is_some() && !self.corrupted && self.area_level.is_none()
    }

    /// Stands for the item in every language, and with or without runes and quality. Two rare items hardly ever have the
    /// same modifiers.
    pub fn identity(&self) -> u64 {
        let own = self.mods.iter().filter(|m| m.info.kind.is_explicit());
        let mut mods: Vec<&str> = own.flat_map(|m| &m.stats).map(|s| s.stat.refs.as_str()).collect();
        mods.sort_unstable();
        let mut hash = DefaultHasher::new();
        (&self.info.ref_name, self.rarity.map(|r| r as u8), self.item_level, self.gem_level, self.corrupted, mods).hash(&mut hash);
        hash.finish()
    }

    /// Prefixes and suffixes on the item.
    pub fn affixes(&self) -> (usize, usize) {
        let count = |g| {
            self.mods.iter().filter(|m| m.info.kind.is_explicit() && m.info.generation == Some(g)).count()
        };
        (count(Generation::Prefix), count(Generation::Suffix))
    }

    /// The most prefixes and suffixes the item can have, without the few modifiers that change the limit.
    pub fn max_affixes_per_slot(&self) -> usize {
        match self.rarity {
            Some(Rarity::Magic) => 1,
            Some(Rarity::Rare) if self.in_category(&["Jewel", "TowerAugment", "Relic"]) => 2,
            Some(Rarity::Rare) => 3,
            _ => 0,
        }
    }
}

pub const GEM: &[&str] = &["Gem", "MetaSkillGem", "Support Skill Gem"];
pub const SHIELD: &[&str] = &["Buckler", "Shield", "Targe", "CrestShield"];
pub const ARMOUR: &[&str] =
    &["Body Armour", "Boots", "Gloves", "Helmet", "Focus", "Buckler", "Shield", "Targe", "CrestShield"];
pub const MARTIAL_WEAPON: &[&str] = &[
    "Bow", "Crossbow", "TrapTool", "One Hand Axe", "One Hand Mace", "One Hand Sword", "Claw", "Dagger", "Spear",
    "Flail", "Two Hand Axe", "Two Hand Mace", "Two Hand Sword", "Warstaff", "Talisman",
];
pub const CASTER_WEAPON: &[&str] = &["Staff", "Sceptre", "Wand"];

pub fn is_weapon(category: &str) -> bool {
    MARTIAL_WEAPON.contains(&category) || CASTER_WEAPON.contains(&category)
}

/// The trade site's id of an item category.
pub fn trade_category(category: &str) -> Option<&'static str> {
    Some(match category {
        "Map" => "map",
        "Amulet" => "accessory.amulet",
        "Belt" => "accessory.belt",
        "Ring" => "accessory.ring",
        "Body Armour" => "armour.chest",
        "Boots" => "armour.boots",
        "Gloves" => "armour.gloves",
        "Helmet" => "armour.helmet",
        "Quiver" => "armour.quiver",
        "Shield" => "armour.towershield",
        "Targe" => "armour.targe",
        "CrestShield" => "armour.crestshield",
        "Focus" => "armour.focus",
        "Buckler" => "armour.buckler",
        "Bow" => "weapon.bow",
        "Claw" => "weapon.claw",
        "Dagger" => "weapon.dagger",
        "One Hand Axe" => "weapon.oneaxe",
        "One Hand Mace" => "weapon.onemace",
        "One Hand Sword" => "weapon.onesword",
        "Sceptre" => "weapon.sceptre",
        "Staff" => "weapon.staff",
        "Two Hand Axe" => "weapon.twoaxe",
        "Two Hand Mace" => "weapon.twomace",
        "Two Hand Sword" => "weapon.twosword",
        "Wand" => "weapon.wand",
        "Warstaff" => "weapon.warstaff",
        "Crossbow" => "weapon.crossbow",
        "Spear" => "weapon.spear",
        "Flail" => "weapon.flail",
        "Talisman" => "weapon.talisman",
        "TrapTool" => "weapon.trap",
        "Flask" => "flask",
        "Charm" => "flask.charm",
        "Jewel" => "jewel",
        "Active Skill Gem" => "gem.activegem",
        "Support Skill Gem" => "gem.supportgem",
        "MetaSkillGem" => "gem.metagem",
        "TowerAugment" => "map.tablet",
        "MapFragment" => "map.fragment",
        _ => return None,
    })
}
