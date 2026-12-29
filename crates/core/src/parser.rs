//! Reads the text that the game copies for an item.

use crate::data::{self, BaseType, Craftable, GameData, Strings, UniqueInfo};
use crate::item::*;
use crate::lists::TradeLists;
use crate::stats::{parse_lines, Context};

#[derive(Debug, thiserror::Error, PartialEq, Clone)]
pub enum ParseError {
    #[error("not an item text")]
    NotAnItem,
    #[error("unknown item: {0}")]
    UnknownItem(String),
    #[error("the text lacks the modifier details in braces, which the game copies and the trade site leaves out")]
    NoDetails,
}

type Section = Vec<String>;

/// The game writes far shorter ones. Longer texts would only cost time and memory.
const LONGEST_TEXT: usize = 20_000;
const LONGEST_LINE: usize = 1000;
const LONGEST_NAME: usize = 150;

/// Skills that every base of a category grants, which say nothing about the item.
const BUILT_IN_SKILLS: &[&str] = &[
    "Grants Skill: Parry",
    "Grants Skill: Raise Shield",
    "Grants Skill: Shrapnel Trap",
    "Grants Skill: Spear Throw",
];

const LINE_ENDINGS: &[(&str, ModType)] = &[
    (" (enchant)", ModType::Enchant),
    (" (implicit)", ModType::Implicit),
    (" (fractured)", ModType::Fractured),
    (" (crafted)", ModType::Crafted),
    (" (rune)", ModType::Augment),
    (" (desecrated)", ModType::Desecrated),
];

/// Characters without a width, which some texts of the game contain.
pub const INVISIBLE: [char; 4] = ['\u{200b}', '\u{200c}', '\u{200d}', '\u{feff}'];

/// Reads the text of an item. The lists fill in for what the bundled data lacks, and can be empty.
pub fn parse(text: &str, lists: &TradeLists) -> Result<Item, ParseError> {
    if text.len() > LONGEST_TEXT || text.lines().any(|line| line.len() > LONGEST_LINE) {
        return Err(ParseError::NotAnItem);
    }
    let data = data::for_item_text(text).ok_or(ParseError::NotAnItem)?;
    parse_with(data, lists, text)
}

fn sections(text: &str) -> Vec<Section> {
    let mut out = vec![Vec::new()];
    for line in text.trim_end().lines() {
        if line == "--------" {
            out.push(Vec::new());
        } else {
            out.last_mut().expect("never empty").push(line.to_owned());
        }
    }
    out.retain(|s| !s.is_empty());
    out
}

fn parse_with(data: &GameData, lists: &TradeLists, text: &str) -> Result<Item, ParseError> {
    let s = &data.strings;
    let clean = text.replace(INVISIBLE, "");
    let mut sections = sections(&clean);
    if sections.is_empty() {
        return Err(ParseError::NotAnItem);
    }
    if sections[0].get(2).is_some_and(|l| s.is("CANNOT_USE_ITEM", l)) && sections.len() > 1 {
        let mut head = sections.remove(0);
        head.pop();
        head.append(&mut sections[0]);
        sections[0] = head;
    }

    let mut item = name_plate(s, sections.remove(0), &clean)?;
    item.lang = data.lang;
    take(&mut sections, |sec| {
        let Some(found) = s.re("UNIDENTIFIED").and_then(|re| re.captures(&sec[0])) else { return false };
        item.unidentified = true;
        item.unidentified_tier = found.name("tier").and_then(|tier| tier.as_str().parse().ok());
        true
    });
    normalize_name(data, lists, &mut item);
    let base = find_base(data, &item).cloned().or_else(|| listed_base(lists, &item));
    item.info = base.ok_or_else(|| ParseError::UnknownItem(item.name.clone()))?;
    set_category(data, &mut item);

    properties(s, &mut sections, &mut item);
    for _ in 0..5 {
        modifiers(data, lists, &mut sections, &mut item);
    }
    // Without the headers no modifier can be read, and a search without them finds any item of the kind
    let has_modifiers = matches!(item.rarity, Some(Rarity::Magic | Rarity::Rare | Rarity::Unique)) && !item.unidentified;
    // Megalomaniac has nothing but passives, which the game writes without a header
    let is_varied = item.info.unique.as_ref().and_then(|u| u.fixed_stats.as_ref()).is_some_and(|fixed| fixed.is_empty());
    let has_passives = is_varied && item.has_category("Jewel") && item.mods.iter().flat_map(|m| &m.stats).any(|s| s.stat.refs == "Allocates #");
    if has_modifiers && !has_passives && !clean.lines().any(is_mod_header) {
        return Err(ParseError::NoDetails);
    }
    if item.rarity == Some(Rarity::Unique) {
        // The rolls of a unique say more than its totals
        item.armour = None;
        item.evasion = None;
        item.energy_shield = None;
        item.ward = None;
        item.block = None;
        item.physical = None;
        item.elemental = None;
        item.chaos = None;
        item.attack_speed = None;
        item.crit = None;
        item.reload = None;
        item.spirit = None;
    }
    Ok(item)
}

/// Removes the first section that `parse` accepts.
fn take(sections: &mut Vec<Section>, mut parse: impl FnMut(&Section) -> bool) {
    if let Some(idx) = sections.iter().position(&mut parse) {
        sections.remove(idx);
    }
}

fn name_plate(s: &Strings, section: Section, raw: &str) -> Result<Item, ParseError> {
    let mut lines = section.into_iter().peekable();
    // The game copies some meta gems without the class line
    let has_class = lines.next_if(|l| s.after("ITEM_CLASS", l).is_some()).is_some();
    let rarity = lines.next_if(|l| s.after("RARITY", l).is_some());
    if !has_class && rarity.is_none() {
        return Err(ParseError::NotAnItem);
    }
    let rarity = rarity.as_deref().and_then(|l| s.after("RARITY", l)).unwrap_or("").to_owned();
    let name = without_markup(&lines.next().ok_or(ParseError::NotAnItem)?);
    if name.len() > LONGEST_NAME {
        return Err(ParseError::NotAnItem);
    }
    let mut item = Item {
        name,
        base_type: lines.next().map(|l| without_markup(&l)),
        raw_text: raw.to_owned(),
        ..Item::default()
    };
    if s.is("RARITY_CURRENCY", &rarity) {
        item.category = Some("Currency".into());
    } else if s.is("RARITY_DIVCARD", &rarity) {
        item.category = Some("Divination Card".into());
    } else if s.is("RARITY_GEM", &rarity) || !has_class {
        item.category = Some("Gem".into());
    } else if s.is("RARITY_NORMAL", &rarity) || s.is("RARITY_QUEST", &rarity) {
        item.rarity = Some(Rarity::Normal);
    } else if s.is("RARITY_MAGIC", &rarity) {
        item.rarity = Some(Rarity::Magic);
    } else if s.is("RARITY_RARE", &rarity) {
        item.rarity = Some(Rarity::Rare);
    } else if s.is("RARITY_UNIQUE", &rarity) {
        item.rarity = Some(Rarity::Unique);
    }
    Ok(item)
}

/// Removes `<<set:..>>` and keeps the first variant of `<if:..>{..}`, which some languages have in names.
fn without_markup(text: &str) -> String {
    use std::sync::OnceLock;
    static SET: OnceLock<regex::Regex> = OnceLock::new();
    static IF: OnceLock<regex::Regex> = OnceLock::new();
    if !text.contains('<') {
        return text.to_owned();
    }
    let set = SET.get_or_init(|| regex::Regex::new("<<set:.+?>>").expect("valid pattern"));
    let cond = IF.get_or_init(|| regex::Regex::new(r"<(if:.+?|elif:.+?|else)>\{(.+?)\}").expect("valid pattern"));
    let text = set.replace_all(text, "");
    cond.replace_all(&text, |c: &regex::Captures| if c[1].starts_with("if:") { c[2].to_owned() } else { String::new() })
        .into_owned()
}

fn normalize_name(data: &GameData, lists: &TradeLists, item: &mut Item) {
    if item.rarity == Some(Rarity::Normal) || (item.rarity.is_some() && item.unidentified) {
        for key in ["ITEM_SUPERIOR", "ITEM_EXCEPTIONAL"] {
            for strings in [&data::english().strings, &data.strings] {
                if let Some(c) = strings.re(key).and_then(|re| re.captures(&item.name)) {
                    item.name = c[1].to_owned();
                    break;
                }
            }
        }
    }
    if item.rarity == Some(Rarity::Magic) {
        if let Some(base) = magic_base(data, lists, &item.name) {
            item.name = base;
        }
    }
}

/// The longest run of words in a magic item's name that is a base type, in the bundled data first.
fn magic_base(data: &GameData, lists: &TradeLists, name: &str) -> Option<String> {
    let words: Vec<&str> = name.split(' ').collect();
    let runs = (0..words.len()).flat_map(|start| (start + 1..=words.len()).map(move |end| (start, end)));
    let runs: Vec<String> = runs.map(|(start, end)| words[start..end].join(" ")).collect();
    let longest = |is_base: &dyn Fn(&str) -> bool| {
        // Of two equally long runs the first wins
        runs.iter().rev().filter(|run| is_base(run)).max_by_key(|run| run.chars().count()).cloned()
    };
    longest(&|run| data.find_items("ITEM", run).first().is_some_and(|b| b.craftable.is_some()))
        .or_else(|| longest(&|run| lists.has_item(run)))
}

/// A base type that only the trade site's list has.
fn listed_base(lists: &TradeLists, item: &Item) -> Option<BaseType> {
    let base_type = item.base_type.as_deref();
    let of = |name: &str, namespace: &str| BaseType {
        name: name.to_owned(),
        ref_name: name.to_owned(),
        namespace: namespace.to_owned(),
        ..BaseType::default()
    };
    let unknown = |category: &str| Some(Craftable { category: category.to_owned() });
    if item.in_category(GEM) {
        return lists.has_item(&item.name).then(|| of(&item.name, "GEM"));
    }
    if item.rarity == Some(Rarity::Unique) && !item.unidentified {
        let base = base_type?;
        let unique = UniqueInfo { base: base.to_owned(), fixed_stats: None };
        let is_listed = lists.has_item(&format!("{} {base}", item.name));
        return is_listed.then(|| BaseType { unique: Some(unique), ..of(&item.name, "UNIQUE") });
    }
    match base_type {
        Some(base) => lists.has_item(base).then(|| BaseType { craftable: unknown("Unknown"), ..of(base, "ITEM") }),
        None => lists.has_item(&item.name).then(|| BaseType {
            craftable: item.category.as_deref().and_then(unknown),
            ..of(&item.name, "ITEM")
        }),
    }
}

fn find_base<'d>(data: &'d GameData, item: &Item) -> Option<&'d BaseType> {
    let base_or_name = item.base_type.as_deref().unwrap_or(&item.name);
    let (ns, name) = if item.has_category("Divination Card") {
        ("DIVINATION_CARD", item.name.as_str())
    } else if item.in_category(GEM) {
        ("GEM", item.name.as_str())
    } else if item.rarity == Some(Rarity::Unique) && !item.unidentified {
        ("UNIQUE", item.name.as_str())
    } else {
        ("ITEM", base_or_name)
    };
    let found = data.find_items(ns, name);
    let first = *found.first()?;
    let matching = if first.unique.is_some() {
        let base = item.base_type.as_deref().unwrap_or("");
        let refs: Vec<_> = data.find_items("ITEM", base).iter().map(|b| b.ref_name.as_str()).collect();
        let on_base = |r: &&&BaseType| {
            r.unique.as_ref().is_some_and(|u| u.base == base || refs.contains(&u.base.as_str()))
        };
        found.iter().find(on_base).copied()
    } else if found.iter().any(|r| r.ref_name != first.ref_name) {
        // Bases that share a translated name differ in their defences
        let shows = |key| item.raw_text.lines().any(|l| data.strings.after(key, l).is_some());
        let shown = [shows("ARMOUR"), shows("EVASION"), shows("ENERGY_SHIELD")];
        found.iter().copied().find(|r| {
            let a = r.armour.clone().unwrap_or_default();
            [a.ar.is_some(), a.ev.is_some(), a.es.is_some()] == shown
        })
    } else {
        None
    };
    Some(matching.unwrap_or(first))
}

fn set_category(data: &GameData, item: &mut Item) {
    if item.category.is_some() && item.info.craftable.as_ref().is_none_or(|c| c.category != "BrequelFruit") {
        return;
    }
    if let Some(craftable) = &item.info.craftable {
        item.category = Some(craftable.category.clone());
    } else if let Some(unique) = &item.info.unique {
        let base = data.items_by_ref("ITEM", &unique.base);
        let category = base.first().and_then(|b| b.craftable.as_ref()).map(|c| c.category.clone());
        item.category = Some(category.unwrap_or_else(|| "Unknown".into()));
    }
}

/// The whole number at the start of the text. Accepts separators between groups of three digits.
fn int(text: &str) -> Option<f64> {
    let text = text.trim_start();
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(text)),
    };
    let chars: Vec<char> = rest.chars().collect();
    let mut digits = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            digits.push(chars[i]);
        } else {
            let next = chars[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
            let is_separator = matches!(chars[i], ',' | '.' | '\u{a0}' | '\u{202f}');
            if digits.is_empty() || !is_separator || next != 3 {
                break;
            }
        }
        i += 1;
    }
    digits.parse::<f64>().ok().map(|n| n * sign)
}

fn decimal(text: &str) -> Option<f64> {
    let end = text.find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',').unwrap_or(text.len());
    text[..end].replace(',', ".").parse().ok()
}

/// The average of each damage range in the text, such as `27-36 (fire), 9-13 (cold)`, added up.
fn damage(s: &Strings, text: &str) -> f64 {
    let hyphen = Some(s.get("HYPHEN")).filter(|h| !h.is_empty()).unwrap_or("-");
    let range = |part: &str| {
        let ends: Vec<f64> = part
            .split(hyphen)
            .filter_map(|n| n.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok())
            .collect();
        ends.iter().sum::<f64>() / ends.len().max(1) as f64
    };
    text.split(", ").map(range).sum()
}

fn quality(s: &Strings, section: &Section, item: &mut Item) {
    if let Some(q) = section.iter().find_map(|l| int(s.after("QUALITY", l)?)) {
        item.quality = Some(q as i32);
    }
}

fn properties(s: &Strings, sections: &mut Vec<Section>, item: &mut Item) {
    take(sections, |sec| {
        let level = sec.iter().find_map(|l| int(s.after("ITEM_LEVEL", l)?));
        item.item_level = level.map(|n| n as u32);
        level.is_some()
    });
    let is_gem = item.in_category(GEM);
    if !is_gem {
        take(sections, |sec| {
            if s.after("REQUIRES", &sec[0]).is_none() {
                return false;
            }
            // The pattern for German wants a space after the dexterity
            let line = format!("{} ", sec[0]);
            let found = s.re("REQUIRES_LINE").and_then(|re| re.captures(&sec[0]).or_else(|| re.captures(&line)));
            let number = |name| found.as_ref().and_then(|c| c.name(name)?.as_str().parse().ok());
            item.required_level = number("level");
            item.requires = ["str", "dex", "int"].map(|name| number(name).unwrap_or(0));
            true
        });
    } else {
        take(sections, |sec| {
            let Some(level) = sec.get(1).and_then(|l| int(s.after("GEM_LEVEL", l)?)) else { return false };
            item.gem_level = Some(level as u32);
            quality(s, sec, item);
            true
        });
    }
    take(sections, |sec| {
        let mut found = false;
        for line in sec {
            let mut set = |key: &str, field: &mut Option<f64>| {
                if let Some(value) = s.after(key, line).and_then(int) {
                    *field = Some(value);
                    found = true;
                }
            };
            set("ARMOUR", &mut item.armour);
            set("EVASION", &mut item.evasion);
            set("ENERGY_SHIELD", &mut item.energy_shield);
            set("BLOCK_CHANCE", &mut item.block);
            set("RUNIC_WARD", &mut item.ward);
        }
        if found {
            quality(s, sec, item);
        }
        found
    });
    take(sections, |sec| {
        let mut found = false;
        for line in sec {
            if let Some(rest) = s.after("PHYSICAL_DAMAGE", line) {
                item.physical = Some(damage(s, rest));
            } else if let Some(rest) = ["ELEMENTAL_DAMAGE", "FIRE_DAMAGE", "COLD_DAMAGE", "LIGHTNING_DAMAGE"]
                .iter()
                .find_map(|key| s.after(key, line))
            {
                item.elemental = Some(item.elemental.unwrap_or(0.0) + damage(s, rest));
            } else if let Some(rest) = s.after("CHAOS_DAMAGE", line) {
                item.chaos = Some(damage(s, rest));
            } else if let Some(rest) = s.after("CRIT_CHANCE", line) {
                item.crit = decimal(rest);
            } else if let Some(rest) = s.after("ATTACK_SPEED", line) {
                item.attack_speed = decimal(rest);
            } else if let Some(rest) = s.after("RELOAD_SPEED", line) {
                item.reload = decimal(rest);
            } else if let Some(rest) = s.after("BASE_SPIRIT", line) {
                item.spirit = int(rest);
            } else {
                continue;
            }
            found = true;
        }
        if found {
            quality(s, sec, item);
        }
        found
    });
    take(sections, |sec| {
        let is_flask = sec.iter().any(|l| s.re("FLASK_CHARGES").is_some_and(|re| re.is_match(l)));
        let is_caster = item.in_category(CASTER_WEAPON) && sec.len() == 1 && s.after("QUALITY", &sec[0]).is_some();
        if is_flask || is_caster {
            quality(s, sec, item);
        }
        is_flask || is_caster
    });
    if item.in_category(&["Amulet", "Ring", "Belt", "Jewel"]) {
        jewellery_quality(s, sections, item);
    }
    take(sections, |sec| {
        let note = sec.iter().find_map(|l| s.after("PRICE_NOTE", l));
        item.note = note.map(str::to_owned);
        note.is_some()
    });
    for (category, key) in [("Belt", "CHARM_SLOTS"), ("Jewel", "TIMELESS_RADIUS")] {
        if item.has_category(category) {
            take(sections, |sec| sec.iter().any(|l| s.after(key, l).is_some()));
        }
    }
    take(sections, |sec| {
        let Some(rest) = s.after("STACK_SIZE", &sec[0]) else { return false };
        let digits: String = rest.chars().filter(|c| c.is_ascii_digit() || *c == '/').collect();
        let mut parts = digits.split('/').filter_map(|n| n.parse().ok());
        item.stack = parts.next().zip(parts.next());
        true
    });
    take(sections, |sec| {
        let line = sec[0].trim();
        let is_unmodifiable = s.is("UNMODIFIABLE", line);
        let found = s.is("CORRUPTED", line) || s.is("DOUBLE_CORRUPTED", line) || is_unmodifiable;
        item.corrupted |= found;
        item.unmodifiable |= is_unmodifiable;
        found
    });
    take(sections, |sec| {
        let found = item.rarity == Some(Rarity::Unique) && s.is("FOIL_UNIQUE", &sec[0]);
        item.foil |= found;
        found
    });
    if let Some(tier) = item.info.map.as_ref().and_then(|m| m.tier) {
        waystone(s, sections, item, tier);
    }
    take(sections, |sec| {
        let Some(rest) = s.after("SOCKETS", &sec[0]) else { return false };
        // An item writes `S S`, a gem one letter for each socket
        item.sockets = Some(rest.chars().filter(|c| c.is_alphabetic()).count() as u32);
        true
    });
    take(sections, |sec| {
        let level = sec.iter().find_map(|l| int(s.after("AREA_LEVEL", l)?));
        item.area_level = level.map(|n| n as u32);
        level.is_some()
    });
    take(sections, |sec| {
        let found = sec.len() == 1 && s.is("MIRRORED", &sec[0]);
        item.mirrored |= found;
        found
    });
    take(sections, |sec| {
        let found = sec.len() == 1 && s.is("SANCTIFIED", &sec[0]);
        item.sanctified |= found;
        found
    });
}

/// Reads lines such as `Quality (Attribute Modifiers): +20% (augmented)`.
fn jewellery_quality(s: &Strings, sections: &mut Vec<Section>, item: &mut Item) {
    let text = s.get("QUALITY");
    let Some((label, separator)) = text.find(':').map(|i| text.split_at(i)) else { return };
    take(sections, |sec| {
        let value = sec.iter().find_map(|l| int(l.strip_prefix(label)?.split_once(separator)?.1));
        if let Some(q) = value {
            item.quality = Some(q as i32);
        }
        value.is_some()
    });
}

const WAYSTONE_LINES: &[(&str, &str, &str)] = &[
    ("WAYSTONE_REVIVES", "map_revives", "Revives Available: #"),
    ("WAYSTONE_PACK_SIZE", "map_packsize", "Monster Pack Size: #"),
    ("WAYSTONE_MAGIC_MONSTERS", "map_magic_monsters", "Magic Monsters: #"),
    ("WAYSTONE_RARE_MONSTERS", "map_rare_monsters", "Rare Monsters: #"),
    ("WAYSTONE_DROP_CHANCE", "map_bonus", "Waystone Drop Chance: #%"),
    ("WAYSTONE_RARITY", "map_iir", "Map Item Rarity: #%"),
    // The trade site kept the ids of the older lines for these two
    ("WAYSTONE_MONSTER_RARITY", "map_rare_monsters", "Monster Rarity: #%"),
    ("WAYSTONE_EFFECTIVENESS", "map_magic_monsters", "Monster Effectiveness: #%"),
];

fn waystone(s: &Strings, sections: &mut Vec<Section>, item: &mut Item, tier: u32) {
    take(sections, |sec| {
        let is_props = ["WAYSTONE_MONSTER_LEVEL", "WAYSTONE_REVIVES"].iter().any(|k| s.after(k, &sec[0]).is_some());
        if !is_props {
            return false;
        }
        item.map_tier = Some(tier);
        for line in sec {
            for &(key, id, text) in WAYSTONE_LINES {
                if let Some(value) = s.after(key, line).and_then(int).filter(|v| *v != 0.0) {
                    item.map_props.push(MapProp { id, text, value, line: line.split(" (").next().unwrap_or(line).to_owned() });
                }
            }
        }
        true
    });
}

fn is_mod_header(line: &str) -> bool {
    line.starts_with('{') && line.ends_with('}')
}

/// Reads one section of modifiers, if there is one left.
fn modifiers(data: &GameData, lists: &TradeLists, sections: &mut Vec<Section>, item: &mut Item) {
    if item.rarity.is_none() {
        return;
    }
    let s = &data.strings;
    let found = sections.iter().position(|sec| {
        let known = sec.iter().find(|l| {
            l.ends_with(" (enchant)") || l.ends_with(" (rune)") || s.after("GRANTS_SKILL", l).is_some() || is_mod_header(l)
        });
        known.is_some_and(|l| !is_mod_header(l) || is_mod_header(&sec[0]))
    });
    let Some(section) = found.map(|idx| sections.remove(idx)) else { return };

    if !is_mod_header(&section[0]) {
        let kind = if section.iter().any(|l| l.ends_with(" (enchant)")) {
            ModType::Enchant
        } else if section.iter().any(|l| l.ends_with(" (rune)")) {
            ModType::Augment
        } else {
            ModType::Skill
        };
        let (_, lines) = line_type(s, &section);
        add_modifier(data, lists, item, ModInfo::of(kind), &lines);
        return;
    }
    let mut start = 0;
    while start < section.len() {
        let next = section[start + 1..].iter().position(|l| is_mod_header(l));
        let end = next.map_or(section.len(), |n| start + 1 + n);
        let (kind, lines) = line_type(s, &section[start + 1..end]);
        let mut info = mod_header(s, &section[start], kind);
        if item.has_category("Relic") && info.kind == ModType::Explicit {
            info.kind = ModType::Sanctum;
        }
        item.veiled |= kind == ModType::Veiled;
        add_modifier(data, lists, item, info, &lines);
        start = end;
    }
}

fn add_modifier(data: &GameData, lists: &TradeLists, item: &mut Item, info: ModInfo, lines: &[String]) {
    if info.kind == ModType::Veiled {
        item.mods.push(Modifier { info, stats: Vec::new() });
        return;
    }
    let (mut stats, unknown) = parse_lines(&Context { data, lists, item }, lines, info.kind);
    stats.retain(|p| !BUILT_IN_SKILLS.contains(&p.stat.refs.as_str()));
    item.unknown.extend(unknown);
    item.mods.push(Modifier { info, stats });
}

fn line_type(s: &Strings, lines: &[String]) -> (ModType, Vec<String>) {
    if lines.first().is_some_and(|l| s.is("VEILED_PREFIX", l) || s.is("VEILED_SUFFIX", l)) {
        return (ModType::Veiled, lines.to_vec());
    }
    for (ending, kind) in LINE_ENDINGS {
        if lines.iter().any(|l| l.ends_with(ending)) {
            let strip = |l: &String| l.strip_suffix(ending).unwrap_or(l).to_owned();
            return (*kind, lines.iter().map(strip).collect());
        }
    }
    (ModType::Explicit, lines.to_vec())
}

/// The first part of a modifier header, such as `Fractured Prefix Modifier "Icy" (Tier: 8)`.
struct Head {
    label: String,
    /// Spanish has the word for a fractured modifier here.
    after_name: String,
    name: Option<String>,
    tier: Option<u32>,
    rank: Option<u32>,
}

fn read_head(s: &Strings, text: &str) -> Option<Head> {
    let c = s.re("MODIFIER_LINE")?.captures(text)?;
    let part = |key| c.name(key).map(|m| m.as_str().trim().to_owned());
    let number = |key| part(key).and_then(|n| n.parse().ok());
    let label = part("type").unwrap_or_default();
    // The French pattern takes all of `Préfixe : « Sain » (Palier : 1)` as the label
    french_head(&label).or(Some(Head {
        label,
        after_name: part("type2").unwrap_or_default(),
        name: part("name"),
        tier: number("tier"),
        rank: number("rank"),
    }))
}

/// Its label ends with the first quote, as in the texts of the game, and the first number after the name is the tier.
fn french_head(text: &str) -> Option<Head> {
    let (label, rest) = text.split_once('«')?;
    let (name, rest) = rest.split_once('»')?;
    let (after_name, numbers) = rest.split_once('(').unwrap_or((rest, ""));
    let tier: String = numbers.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    Some(Head {
        label: format!("{label}«"),
        after_name: after_name.trim().to_owned(),
        name: Some(name.trim().to_owned()),
        tier: tier.parse().ok(),
        rank: None,
    })
}

/// Reads a line such as `{ Prefix Modifier "Icy" (Tier: 8) — Damage, Cold — 20% Increased }`.
fn mod_header(s: &Strings, line: &str, kind: ModType) -> ModInfo {
    let mut info = ModInfo::of(kind);
    let mut parts = line[1..line.len() - 1].split('\u{2014}').map(str::trim);
    let head = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();
    let increase = |text: &str| {
        let c = s.re("MODIFIER_INCREASED")?.captures(text)?;
        c.get(1)?.as_str().trim_start_matches('+').parse().ok()
    };
    info.roll_incr = rest.last().and_then(|t| increase(t));
    if let Some(tags) = rest.first().filter(|t| rest.len() > 1 || increase(t).is_none()) {
        info.tags = tags.split(", ").map(str::to_owned).collect();
    }

    let Some(Head { mut label, after_name, name, tier, rank }) = read_head(s, head) else {
        log::warn!("cannot read the modifier header: {line}");
        return info;
    };
    let marks = [
        ("FRACTURED_MODIFIER", ModType::Fractured),
        ("DESECRATED_MODIFIER", ModType::Desecrated),
        ("CRAFTED_MODIFIER", ModType::Crafted),
    ];
    for (key, mark) in marks {
        let rest = s.after(key, &label).map(|rest| rest.trim().to_owned());
        if (rest.is_some() || s.after(key, &after_name).is_some()) && info.kind != ModType::Fractured {
            info.kind = mark;
        }
        label = rest.unwrap_or(label);
    }
    if s.is("PREFIX_MODIFIER", &label) {
        info.generation = Some(Generation::Prefix);
    } else if s.is("SUFFIX_MODIFIER", &label) {
        info.generation = Some(Generation::Suffix);
    } else if s.is("CORRUPTED_MODIFIER", &label) || s.is("CORRUPTED_IMPLICIT", &label) {
        info.generation = Some(Generation::Corrupted);
        info.kind = ModType::Enchant;
    } else if s.is("IMPLICIT_MODIFIER", &label) {
        info.kind = ModType::Implicit;
    } else if s.is("ENCHANT_MODIFIER", &label) {
        info.kind = ModType::Enchant;
    } else if s.is("VAAL_UNIQUE_MODIFIER", &label) {
        info.generation = Some(Generation::Mutated);
    }
    info.name = name.filter(|n| !n.is_empty());
    (info.tier, info.rank) = (tier, rank);
    info
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a header line says in a language.
    fn header(lang: &str, line: &str) -> (ModType, Option<Generation>, Option<String>, Option<u32>) {
        let info = mod_header(&crate::data::by_language(lang).strings, line, ModType::Explicit);
        (info.kind, info.generation, info.name, info.tier)
    }

    #[test]
    fn reads_headers_with_french_quotes() {
        let sound = |kind| (kind, Some(Generation::Prefix), Some("Sain".to_owned()), Some(1));
        assert_eq!(header("fr", "{ Préfixe : « Sain » (Palier : 1) — Vie }"), sound(ModType::Explicit));
        assert_eq!(header("fr", "{ Fissuré Préfixe : « Sain » (Palier : 1) — Vie }"), sound(ModType::Fractured));
        assert_eq!(header("fr", "{ Suffixe : « du Loup » }"), (ModType::Explicit, Some(Generation::Suffix), Some("du Loup".into()), None));
        assert_eq!(header("fr", "{ Modificateur Implicite }").0, ModType::Implicit);
    }

    #[test]
    fn reads_what_follows_a_spanish_name() {
        let sound = |kind| (kind, Some(Generation::Prefix), Some("Sano".to_owned()), Some(1));
        assert_eq!(header("es", "{ Mod. de prefijo \"Sano\" (Grado: 1) — Vida }"), sound(ModType::Explicit));
        assert_eq!(header("es", "{ Mod. de prefijo \"Sano\" fracturado (Grado: 1) — Vida }"), sound(ModType::Fractured));
        assert_eq!(header("es", "{ Mod. de prefijo \"Sano\" profanado (Grado: 1) — Vida }"), sound(ModType::Desecrated));
    }
}
