//! Writes an item of the trade site as the text that the game copies, so that the same reader takes both.
//! After `stash-prices/item-text.ts` and `mod-text.ts` of Kalandra.

use crate::trade::without_links;
use serde_json::Value;
use std::collections::HashMap;

/// Items with these lines would be read without them, and so priced wrong.
const UNREADABLE: [&str; 2] = ["logbookMods", "mutatedMods"];
/// The numbers of the trade site for kinds of properties and frames.
const MAP_TIER: u64 = 1;
const GEM: u64 = 4;

/// The start of a line, where the game writes another one than the trade site.
fn label(kind: u64) -> Option<&'static str> {
    Some(match kind {
        3 => "Item Rarity",
        4 => "Pack Size",
        5 => "Level",
        11 => "Chaos Damage",
        15 => "Block chance",
        _ => return None,
    })
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn is(item: &Value, name: &str) -> bool {
    item[name].as_bool().unwrap_or(false)
}

fn text(value: &Value) -> String {
    without_links(value.as_str().unwrap_or_default())
}

fn values(line: &Value) -> Vec<&str> {
    list(&line["values"]).filter_map(|v| v[0].as_str()).collect()
}

/// Puts the values into `{0}`, `{1}` and so on. What stands in a value stays as it is.
fn filled(name: &str, values: &[&str]) -> String {
    let mut parts = name.split('{');
    let mut text = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let value = part.split_once('}').and_then(|(number, rest)| Some((values.get(number.parse::<usize>().ok()?)?, rest)));
        match value {
            Some((value, rest)) => text.extend([value, rest]),
            None => text.extend(["{", part]),
        }
    }
    text
}

fn property(line: &Value) -> Option<String> {
    let name = line["type"].as_u64().and_then(label).map_or_else(|| text(&line["name"]), str::to_owned);
    let values = values(line);
    match line["displayMode"].as_u64().unwrap_or(0) {
        0 if values.is_empty() || name.is_empty() => Some(name + &values.join(", ")),
        0 => Some(format!("{name}: {}", values.join(", "))),
        3 => Some(filled(&name, &values)),
        // A bar, such as the experience of a gem
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Range {
    min: f64,
    max: f64,
}

/// A number as text or as a number.
fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.parse().ok())
}

/// The ranges of a modifier, only those of `hash` where the site tells them apart.
fn ranges(modifier: &Value, hash: Option<&str>) -> Vec<Range> {
    let fits = |m: &&Value| hash.is_none() || m["hash"].as_str().is_none_or(|own| Some(own) == hash);
    list(&modifier["magnitudes"]).filter(fits).filter_map(|m| Some(Range { min: number(&m["min"])?, max: number(&m["max"])? })).collect()
}

/// Several modifiers can be one line with the sum of their rolls.
fn summed(all: Vec<Vec<Range>>) -> Vec<Range> {
    let Some(first) = all.first() else { return Vec::new() };
    if all.iter().any(|other| other.len() != first.len()) {
        return Vec::new();
    }
    let sum = |i: usize| all.iter().map(|r| r[i]).fold(Range { min: 0.0, max: 0.0 }, |a, b| Range { min: a.min + b.min, max: a.max + b.max });
    (0..first.len()).map(sum).collect()
}

fn rounded(value: f64) -> String {
    ((value * 100.0).round() / 100.0).to_string()
}

/// Writes each roll as `value(min-max)` with the next range that has it.
fn with_ranges(line: &str, ranges: &[Range]) -> String {
    let mut out = String::with_capacity(line.len());
    let (mut next, mut rest) = (0, line);
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let digits = rest[start..].find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(rest.len() - start);
        let roll = rest[start..start + digits].trim_end_matches('.');
        let end = start + roll.len();
        out.push_str(&rest[..end]);
        let value: f64 = roll.parse().unwrap_or(f64::NAN);
        let found = ranges.iter().enumerate().skip(next).find_map(|(i, r)| {
            let (low, high) = (r.min.abs().min(r.max.abs()), r.min.abs().max(r.max.abs()));
            (r.min * r.max >= 0.0 && value >= low && value <= high).then_some((i, low, high))
        });
        if let Some((i, low, high)) = found {
            next = i + 1;
            if low != high {
                out.push_str(&format!("({}-{})", rounded(low), rounded(high)));
            }
        }
        rest = &rest[end..];
    }
    out + rest
}

#[derive(Debug, Default)]
struct Block {
    kind: &'static str,
    /// `P` for a prefix, `S` for a suffix.
    side: Option<char>,
    tier: Option<u32>,
    name: String,
    lines: Vec<String>,
}

impl Block {
    fn new(kind: &'static str, modifier: &Value) -> Self {
        let code = modifier["tier"].as_str().unwrap_or_default();
        let side = code.chars().next().filter(|c| ['P', 'S'].contains(c));
        let tier = side.and_then(|_| code[1..].parse().ok()).filter(|tier| *tier > 0);
        Self { kind, side, tier, name: text(&modifier["name"]), lines: Vec::new() }
    }

    fn write(&self, fallback: &str) -> Vec<String> {
        let side = self.side.map(|side| if side == 'P' { "Prefix Modifier" } else { "Suffix Modifier" });
        let kind = Some(self.kind).filter(|k| !k.is_empty());
        let mut head: String = [kind, side].into_iter().flatten().collect::<Vec<_>>().join(" ");
        if head.is_empty() {
            head = format!("{fallback} Modifier");
        } else if side.is_none() && self.kind != "Implicit Modifier" {
            head.push_str(" Modifier");
        }
        if !self.name.is_empty() && !self.name.contains(['"', '{', '}']) {
            head.push_str(&format!(" \"{}\"", self.name));
            if let Some(tier) = self.tier {
                head.push_str(&format!(" (Tier: {tier})"));
            }
        }
        std::iter::once(format!("{{ {head} }}")).chain(self.lines.iter().cloned()).collect()
    }
}

fn lines(description: &Value, ranges: &[Range]) -> Vec<String> {
    text(description).lines().map(|line| with_ranges(line.trim(), ranges)).filter(|line| !line.is_empty()).collect()
}

/// The lines of one kind, grouped by the modifier they come from.
fn blocks(item: &Value, field: &str, word: &'static str) -> Vec<Block> {
    let extended = &item["extended"];
    let key = if field == "explicit" && extended["mods"]["explicit"].is_null() { "sanctum" } else { field };
    let modifiers: Vec<&Value> = list(&extended["mods"][key]).collect();
    let hashes = &extended["hashes"][key];
    let all: Vec<&Value> = list(&item[format!("{field}Mods")]).collect();
    // Lines that are plain text have their modifiers in `extended`, the others bring them along
    let mut out: Vec<Block> = if all.iter().any(|l| l.is_string()) { modifiers.iter().map(|m| Block::new(word, m)).collect() } else { Vec::new() };
    let mut known: HashMap<String, usize> = HashMap::new();
    for (index, line) in all.into_iter().enumerate() {
        if line.is_string() {
            let hash = hashes[index][0].as_str();
            let owners: Vec<usize> = list(&hashes[index][1]).filter_map(Value::as_u64).map(|i| i as usize).filter(|i| *i < modifiers.len()).collect();
            let rolls = summed(owners.iter().map(|i| ranges(modifiers[*i], hash)).collect());
            let owner = owners.first().copied().unwrap_or_else(|| {
                out.push(Block::new(word, &Value::Null));
                out.len() - 1
            });
            out[owner].lines.extend(lines(line, &rolls));
            continue;
        }
        let flags = &line["flags"];
        let word = if is(flags, "fractured") {
            "Fractured"
        } else if is(flags, "desecrated") {
            "Desecrated"
        } else if is(flags, "crafted") {
            "Crafted"
        } else {
            word
        };
        let mut first = None;
        let owners: Vec<&Value> = list(&line["mods"]).collect();
        for modifier in &owners {
            let id = format!("{word}{}{}{}", modifier["name"], modifier["tier"], modifier["level"]);
            let place = *known.entry(id).or_insert_with(|| {
                out.push(Block::new(word, modifier));
                out.len() - 1
            });
            first.get_or_insert(place);
        }
        let place = first.unwrap_or_else(|| {
            out.push(Block::new(word, &Value::Null));
            out.len() - 1
        });
        // The ranges of several modifiers in one line come in no known order
        let rolls = if let [one] = owners.as_slice() { ranges(one, None) } else { Vec::new() };
        out[place].lines.extend(lines(&line["description"], &rolls));
    }
    out.retain(|b| !b.lines.is_empty());
    out
}

fn with_ending(lines_of: &Value, ending: &str) -> Vec<String> {
    let one = |line: &Value| lines(if line.is_string() { line } else { &line["description"] }, &[]);
    list(lines_of).flat_map(one).map(|line| line + ending).collect()
}

/// The text of the `item` of a listing, or None for one that Devisio cannot read.
pub fn item_text(item: &Value) -> Option<String> {
    let base = Some(text(&item["typeLine"])).filter(|t| !t.is_empty())?;
    if UNREADABLE.iter().any(|field| list(&item[*field]).next().is_some()) {
        return None;
    }
    let frame = item["frameType"].as_u64();
    let own = item["rarity"].as_str().filter(|r| ["Normal", "Magic", "Rare", "Unique"].contains(r));
    let rarity = own.or(match frame? {
        GEM => Some("Gem"),
        5 => Some("Currency"),
        6 => Some("Divination Card"),
        7 => Some("Quest"),
        _ => None,
    })?;
    let is_gem = frame == Some(GEM);
    let all: Vec<&Value> = list(&item["properties"]).collect();
    // The first property without a value is the class of the item, and that of a gem lists its tags
    let class = all.iter().find(|p| values(p).is_empty()).map(|p| text(&p["name"])).filter(|_| !is_gem).unwrap_or_default();
    let shown = all.iter().filter(|p| (is_gem || !values(p).is_empty()) && p["type"].as_u64() != Some(MAP_TIER));

    let requirement = |line: &Value| {
        let (name, values) = (text(&line["name"]), values(line).join(", "));
        if line["displayMode"] == 1 { format!("{values} {name}") } else { format!("{name} {values}") }
    };
    let needs: Vec<String> = list(&item["requirements"]).map(requirement).collect();
    let sockets: Vec<&str> = if is_gem { list(&item["gemSockets"]).filter_map(Value::as_str).collect() } else { list(&item["sockets"]).map(|_| "S").collect() };
    let line = |start: &str, text: String| if text.is_empty() { Vec::new() } else { vec![format!("{start}{text}")] };
    let explicit = || {
        let mut all: Vec<Block> = [("explicit", ""), ("fractured", "Fractured"), ("desecrated", "Desecrated"), ("crafted", "Crafted")]
            .iter()
            .flat_map(|(field, word)| blocks(item, field, word))
            .collect();
        all.extend(list(&item["veiledMods"]).filter_map(Value::as_str).map(|slot| {
            let is_prefix = slot.starts_with("Prefix");
            let line = if is_prefix { "Desecrated Prefix" } else { "Desecrated Suffix" };
            Block { side: Some(if is_prefix { 'P' } else { 'S' }), lines: vec![line.into()], ..Block::default() }
        }));
        all.sort_by_key(|b| match b.side {
            Some('P') => 0,
            Some(_) => 1,
            None => 2,
        });
        all
    };
    let mut states = Vec::new();
    let tier = item["unidentifiedTier"].as_u64().filter(|tier| *tier > 0);
    let unidentified = tier.map_or("Unidentified".to_owned(), |tier| format!("Unidentified (Tier {tier})"));
    if item["identified"].as_bool() == Some(false) {
        states.push(unidentified.as_str());
    }
    if is(item, "doubleCorrupted") {
        states.push("Twice Corrupted");
    } else if is(item, "corrupted") {
        states.push("Corrupted");
    }
    states.extend([("duplicated", "Mirrored"), ("sanctified", "Sanctified")].iter().filter(|(field, _)| is(item, field)).map(|(_, text)| *text));

    let mut sections = vec![
        [format!("Item Class: {class}"), format!("Rarity: {rarity}"), text(&item["name"]), base].into_iter().filter(|l| !l.is_empty()).collect(),
        shown.filter_map(|p| property(p)).collect(),
        line("Requires: ", needs.join(", ")),
        line("Sockets: ", sockets.join(" ")),
        line("Item Level: ", item["ilvl"].as_u64().filter(|l| *l > 0).map_or(String::new(), |l| l.to_string())),
        with_ending(&item["enchantMods"], " (enchant)"),
        with_ending(&item["runeMods"], " (rune)"),
        blocks(item, "implicit", "Implicit Modifier").iter().flat_map(|b| b.write("")).collect(),
        list(&item["grantedSkills"]).map(|s| format!("Grants Skill: {}", values(s).join(", "))).collect(),
        explicit().iter().flat_map(|b| if own.is_some() { b.write(rarity) } else { b.lines.clone() }).collect::<Vec<String>>(),
    ];
    sections.extend(states.iter().map(|s| vec![(*s).to_owned()]));
    sections.retain(|s| !s.is_empty());
    Some(sections.iter().map(|s| s.join("\n")).collect::<Vec<_>>().join("\n--------\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Rarity;
    use crate::lists::TradeLists;
    use crate::parser::parse;

    fn listings() -> Vec<Value> {
        serde_json::from_str(include_str!("../tests/fixtures/listings.json")).unwrap()
    }

    #[test]
    fn fills_in_each_value_once() {
        assert_eq!(filled("Lasts {0} Seconds {1} {2} {x", &["{1}{1}", "b"]), "Lasts {1}{1} Seconds b {2} {x");
    }

    #[test]
    fn reads_every_saved_listing() {
        let lists = TradeLists::read(include_str!("../tests/fixtures/trade-items.json"), include_str!("../tests/fixtures/trade-stats.json")).unwrap();
        for listing in listings() {
            let item = &listing["item"];
            let Some(text) = item_text(item) else {
                assert!(item["logbookMods"].is_array(), "{}", item["typeLine"]);
                continue;
            };
            let read = parse(&text, &lists).unwrap_or_else(|e| panic!("{e}\n{text}"));
            assert_eq!(read.rarity.map(Rarity::as_str), item["rarity"].as_str(), "{text}");
            assert!(read.unknown.is_empty(), "{:?}\n{text}", read.unknown);
            assert_eq!(read.corrupted, item["corrupted"].as_bool().unwrap_or(false));
            let affixes = ["explicitMods", "fracturedMods"].iter().map(|k| list(&item[*k]).count()).sum::<usize>();
            assert!(affixes == 0 || read.mods.iter().any(|m| m.info.kind.is_explicit()), "{text}");
        }
    }

    #[test]
    fn writes_what_the_game_copies() {
        let all = listings();
        let cap = item_text(&all[0]["item"]).unwrap();
        assert_eq!(cap, "Item Class: Helmet\nRarity: Magic\nCollector's Corsair Cap of Curvation\n--------\nEvasion Rating: 158\n--------\nRequires: Level 45, 64 Dex\n--------\nItem Level: 50\n--------\n{ Prefix Modifier \"Collector's\" (Tier: 2) }\n14(12-15)% increased Rarity of Items found\n{ Suffix Modifier \"of Curvation\" (Tier: 3) }\nGain Deflection Rating equal to 17(15-17)% of Evasion Rating");
        let item = parse(&cap, &TradeLists::default()).unwrap();
        assert_eq!((item.affixes(), item.mods[0].info.tier), ((1, 1), Some(2)));
    }

    #[test]
    fn puts_ranges_behind_rolls() {
        let range = |min, max| Range { min, max };
        assert_eq!(with_ranges("Adds 5 to 12 Damage", &[range(4.0, 6.0), range(10.0, 14.0)]), "Adds 5(4-6) to 12(10-14) Damage");
        assert_eq!(with_ranges("35% reduced", &[range(-35.0, -30.0)]), "35(30-35)% reduced");
        assert_eq!(with_ranges("+1.5% per 10 Life", &[range(1.0, 2.0), range(10.0, 10.0)]), "+1.5(1-2)% per 10 Life");
        assert_eq!(with_ranges("99 of 7.", &[range(1.0, 2.0)]), "99 of 7.");
        assert_eq!(summed(vec![vec![range(1.0, 2.0)], vec![range(3.0, 4.0)]]), [range(4.0, 6.0)]);
    }
}
