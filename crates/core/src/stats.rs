//! Finds the stat of a modifier line and reads its rolls.

use crate::data::{GameData, Matcher, Stat, StatMatch, StatTrade};
use crate::lists::TradeLists;
use crate::item::{is_weapon, Item, ModType, ParsedStat, Roll, ARMOUR};
use fancy_regex::{Captures, Regex};
use std::sync::{Arc, OnceLock};

#[derive(Debug, Clone)]
struct Number {
    roll: f64,
    text: String,
    decimal: bool,
    bounds: Option<(f64, f64)>,
}

/// No stat has more lines.
const MOST_LINES: usize = 4;

/// Which numbers of a line stay as written, by how many numbers it has. The others become `#`.
const KEPT_NUMBERS: [&[&[usize]]; 5] = [
    &[&[]],
    &[&[0], &[]],
    &[&[0, 1], &[0], &[1], &[]],
    &[&[0, 1, 2], &[1, 2], &[0, 2], &[0, 1], &[2], &[1], &[0], &[]],
    &[
        &[0, 1, 2, 3], &[1, 2, 3], &[0, 2, 3], &[0, 1, 3], &[0, 1, 2], &[2, 3], &[1, 3], &[1, 2], &[0, 3], &[0, 2],
        &[0, 1], &[3], &[2], &[1], &[0], &[],
    ],
];

fn number_pattern() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"((?<![\d)])[+-]?\d+(?:\.\d+)?)(?:\((.[^)-]*)(?:-([^)]+))?\))?").expect("valid pattern")
    })
}

/// Every reading of the line: its text with `#` for the rolls, and the rolls.
fn readings(line: &str) -> Vec<(String, Vec<Number>)> {
    let clean = line.replace("()", "").replace("(...)", "");
    let mut numbers: Vec<Number> = Vec::new();
    let replaced = number_pattern().try_replacen(&clean, 0, |c: &Captures| {
        let text = c[1].to_owned();
        let min = c.get(2).map(|m| m.as_str());
        let max = c.get(3).map(|m| m.as_str()).or(min);
        let parsed = min.zip(max).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)));
        numbers.push(Number {
            roll: text.parse().unwrap_or(0.0),
            decimal: [Some(text.as_str()), min, max].iter().flatten().any(|t| t.contains('.')),
            bounds: parsed,
            text,
        });
        match (min, max, parsed) {
            // A range of names, such as the keystones a jewel can have, stays in the text
            (Some(min), Some(max), None) => format!("#({min}-{max})"),
            _ => "#".to_owned(),
        }
    });
    // The pattern gives up on texts that no item has
    let Ok(template) = replaced else { return Vec::new() };

    let mut out = Vec::new();
    if let Some(choices) = KEPT_NUMBERS.get(numbers.len()) {
        for kept in *choices {
            let mut text = String::with_capacity(template.len());
            let mut idx = 0;
            for ch in template.chars() {
                if ch == '#' {
                    match numbers.get(idx) {
                        Some(n) if kept.contains(&idx) => text.push_str(&n.text),
                        _ => text.push('#'),
                    }
                    idx += 1;
                } else {
                    text.push(ch);
                }
            }
            let rolls = numbers.iter().enumerate().filter(|(i, _)| !kept.contains(i));
            out.push((text, rolls.map(|(_, n)| n.clone()).collect()));
        }
    }
    out.push((line.to_owned(), Vec::new()));
    out
}

fn fits(found: &StatMatch, kind: ModType) -> bool {
    let Some(ids) = &found.stat.trade.ids else {
        return found.stat.refs.starts_with("Grants Skill: ");
    };
    if ids.contains_key(kind.as_str()) {
        return true;
    }
    found.stat.refs.starts_with("Grants Skill: ") && kind.searched_as_explicit() && ids.contains_key("explicit")
}

fn merged(found: &[StatMatch]) -> StatMatch {
    let mut first = found[0].clone();
    let mut stat = (*first.stat).clone();
    let ids = stat.trade.ids.get_or_insert_with(Default::default);
    for other in &found[1..] {
        for (kind, more) in other.stat.trade.ids.iter().flatten() {
            let list = ids.entry(kind.clone()).or_default();
            for id in more {
                if !list.contains(id) {
                    list.push(id.clone());
                }
            }
        }
    }
    first.stat = Arc::new(stat);
    first
}

fn resolve(data: &GameData, group: usize, found: Vec<StatMatch>, kind: ModType, item: &Item) -> Vec<StatMatch> {
    if found.len() < 2 {
        return found;
    }
    let group = &data.groups[group];
    if group.strat == "trivial-merge" {
        return vec![merged(&found)];
    }
    let test_of = |m: &StatMatch| m.group.and_then(|(_, place)| group.test.get(place));
    let passing = |passes: &dyn Fn(&str) -> bool| -> Vec<StatMatch> {
        let ok = |m: &&StatMatch| {
            let test = test_of(m);
            let expected = test.and_then(|t| t.as_str().or_else(|| t.get(kind.as_str())?.as_str()));
            expected.is_some_and(passes)
        };
        found.iter().filter(ok).cloned().collect()
    };
    let by_name = |e: &str| e == item.info.ref_name;
    let by_category = |e: &str| match (e, item.category.as_deref()) {
        (_, None) => false,
        ("WEAPON", Some(c)) => is_weapon(c),
        ("ARMOUR", Some(c)) => ARMOUR.contains(&c),
        (e, Some(c)) => e == c,
    };
    let by_rarity = |e: &str| item.rarity.is_some_and(|r| r.as_str() == e);
    let tries: Vec<Vec<StatMatch>> = if group.strat == "with-ref" {
        vec![passing(&by_name)]
    } else {
        vec![passing(&by_category), passing(&by_rarity), passing(&by_name)]
    };
    tries.into_iter().find(|t| !t.is_empty()).unwrap_or_else(|| {
        found.iter().filter(|m| test_of(m).is_some_and(|t| t.is_null())).cloned().collect()
    })
}

fn pick(data: &GameData, text: &str, kind: ModType, item: &Item) -> Option<StatMatch> {
    let all = data.stat_matches(text);
    let fitting: Vec<_> = all.iter().filter(|m| fits(m, kind)).cloned().collect();
    let pool = if fitting.is_empty() { all.to_vec() } else { fitting };

    let mut done = Vec::new();
    let mut resolved = Vec::new();
    for m in &pool {
        match m.group {
            None => resolved.push(m.clone()),
            Some((group, _)) if !done.contains(&group) => {
                done.push(group);
                let members = pool.iter().filter(|o| o.group.map(|g| g.0) == Some(group)).cloned().collect();
                resolved.extend(resolve(data, group, members, kind, item));
            }
            Some(_) => {}
        }
    }
    let exact = resolved.iter().find(|m| m.matcher.advanced.as_deref().is_none_or(|a| a == text));
    exact.or(resolved.first()).cloned()
}

fn average(values: impl Iterator<Item = f64>) -> f64 {
    let v: Vec<f64> = values.collect();
    match v.len() {
        2 | 4 => v.iter().sum::<f64>() / v.len() as f64,
        _ => v.first().copied().unwrap_or(0.0),
    }
}

fn read_roll(found: &StatMatch, mut numbers: Vec<Number>, unscalable: bool) -> Option<Roll> {
    for n in &mut numbers {
        if found.matcher.negate {
            n.roll = -n.roll;
            n.bounds = n.bounds.map(|(a, b)| (-a, -b));
        }
        if found.stat.refs == "# uses remaining" {
            n.bounds = Some((1.0, n.bounds.map_or(n.roll, |b| b.1)));
        }
        if let Some((a, b)) = n.bounds {
            // A legacy roll can be outside of the range that the text shows
            n.bounds = Some((a.min(b).min(n.roll), a.max(b).max(n.roll)));
        }
    }
    if numbers.is_empty() {
        // A text that stands for a roll of 0 has no roll to search for
        let value = found.matcher.value.filter(|v| *v != 0.0)?;
        numbers.push(Number { roll: value, text: String::new(), decimal: false, bounds: Some((value, value)) });
    }
    Some(Roll {
        value: average(numbers.iter().map(|n| n.roll)),
        min: average(numbers.iter().map(|n| n.bounds.map_or(n.roll, |b| b.0))),
        max: average(numbers.iter().map(|n| n.bounds.map_or(n.roll, |b| b.1))),
        option: found.matcher.value,
        dp: found.stat.dp.is_some() || numbers.iter().any(|n| n.decimal),
        unscalable,
    })
}

/// Where a line is looked up and for which item.
pub struct Context<'a> {
    pub data: &'a GameData,
    pub lists: &'a TradeLists,
    pub item: &'a Item,
}

/// The site lists a stat with one sign, and the game writes the other one with these words.
const OPPOSITES: [(&str, &str); 4] =
    [(" reduced ", " increased "), (" less ", " more "), (" verringert", " erhöht"), (" weniger ", " mehr ")];

/// A stat of the trade site that the bundled data lacks.
fn listed(lists: &TradeLists, text: &str, kind: ModType) -> Option<StatMatch> {
    let find = |refs: &str| {
        let ids = lists.stat_ids(refs)?;
        let fits = ids.contains_key(kind.as_str()) || (kind.searched_as_explicit() && ids.contains_key("explicit"));
        fits.then(|| ids.clone())
    };
    let opposite = || OPPOSITES.iter().filter(|(own, _)| text.contains(own)).find_map(|(own, other)| {
        let refs = text.replacen(own, other, 1);
        Some((find(&refs)?, refs))
    });
    let (ids, refs) = find(text).map(|ids| (ids, text.to_owned())).or_else(opposite)?;
    let negate = refs != text;
    let plain = Matcher { string: refs.clone(), advanced: None, negate: false, value: None, oils: Vec::new() };
    let matcher = Matcher { string: text.to_owned(), negate, ..plain.clone() };
    let matchers = if negate { vec![plain, matcher.clone()] } else { vec![plain] };
    let trade = StatTrade { ids: Some(ids), ..StatTrade::default() };
    let stat = Stat { refs, dp: None, better: 1, matchers, trade };
    Some(StatMatch { stat: Arc::new(stat), matcher, group: None })
}

fn parse_line(ctx: &Context, line: &str, unscalable: bool, kind: ModType) -> Option<ParsedStat> {
    let readings = readings(line);
    let bundled = readings.iter().find_map(|(text, numbers)| {
        let found = pick(ctx.data, text, kind, ctx.item).filter(|m| fits(m, kind))?;
        Some((found, numbers))
    });
    let (found, numbers) = bundled.or_else(|| {
        readings.iter().find_map(|(text, numbers)| Some((listed(ctx.lists, text, kind)?, numbers)))
    })?;
    let roll = read_roll(&found, numbers.clone(), unscalable);
    Some(ParsedStat { stat: found.stat, matcher: found.matcher, roll })
}

/// Reads the stats of a modifier's lines, and returns the lines that no stat has.
pub fn parse_lines(ctx: &Context, lines: &[String], kind: ModType) -> (Vec<ParsedStat>, Vec<String>) {
    let suffix = ctx.data.strings.get("UNSCALABLE_VALUE");
    let (mut stats, mut unknown) = (Vec::new(), Vec::new());
    let mut in_reminder = false;
    let mut start = 0;
    while start < lines.len() {
        let line = lines[start].trim();
        in_reminder |= line.starts_with(['(', '（']);
        if in_reminder {
            in_reminder = !line.ends_with([')', '）']);
            start += 1;
            continue;
        }
        let hit = (start..lines.len().min(start + MOST_LINES)).find_map(|end| {
            let text = lines[start..=end].join("\n");
            let scaled = text.strip_suffix(suffix).filter(|_| !suffix.is_empty());
            let stat = parse_line(ctx, scaled.unwrap_or(&text).trim_end(), scaled.is_some(), kind)?;
            Some((end, stat))
        });
        match hit {
            Some((end, stat)) => {
                stats.push(stat);
                start = end + 1;
            }
            None => {
                if !lines[start].is_empty() {
                    unknown.push(lines[start].clone());
                }
                start += 1;
            }
        }
    }
    (stats, unknown)
}

#[cfg(test)]
mod tests {
    use crate::lists::TradeLists;
    use crate::parser::parse;

    #[test]
    fn finds_a_listed_stat_by_its_opposite() {
        let lists = TradeLists::read(
            include_str!("../tests/fixtures/trade-items.json"),
            include_str!("../tests/fixtures/trade-stats.json"),
        )
        .unwrap();
        let text = "Item Class: Relic\nRarity: Magic\nVase Relic\n--------\nItem Level: 81\n--------\n\
                    { Prefix Modifier \"Doom\" (Tier: 1) }\nMonsters deal 7(7-8)% reduced Damage";
        let item = parse(text, &lists).unwrap();
        assert!(item.unknown.is_empty(), "{:?}", item.unknown);
        let stat = &item.mods[0].stats[0];
        assert_eq!(stat.stat.refs, "Monsters deal #% increased Damage");
        let roll = stat.roll.unwrap();
        assert_eq!((roll.value, roll.min, roll.max), (-7.0, -8.0, -7.0));
    }

    #[test]
    fn a_text_without_a_number_has_no_roll() {
        let text = "Item Class: Rings\nRarity: Rare\nDoom Knot\nIron Ring\n--------\nItem Level: 81\n--------\n\
                    { Suffix Modifier \"Doom\" (Tier: 1) }\nAllocates Inherited Strength \n\
                    { Suffix Modifier \"Doom\" (Tier: 1) }\nYou take Fire Damage instead of Physical Damage from Bleeding";
        let item = parse(text, &TradeLists::default()).unwrap();
        assert!(item.unknown.is_empty(), "{:?}", item.unknown);
        assert!(item.mods[1].stats[0].roll.is_none());
    }
}
