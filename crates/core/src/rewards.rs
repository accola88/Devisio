//! Finds the item that a recognised line of the Expedition panel names. The rules come from Kalandra (AGPL-3.0), partly
//! from MIT licensed code by Endre Sølvberg Tønnessen, see LICENSES/MIT-Tonnessen.txt.

use crate::data::{BaseType, GameData};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// The line names none.
    None,
    /// The line names one that cannot be read.
    Unread,
    Is(u32),
}

/// A line such as `3x Divine Orb`.
#[derive(Debug, Clone, PartialEq)]
pub struct Reward {
    /// `None` when the line has no number or it cannot be read.
    pub quantity: Option<u32>,
    pub name: String,
    pub level: Level,
    /// The line names a gem, as in `Skill Level 20: Rain of Blades`.
    pub is_gem: bool,
}

/// Text recognition reads the thin digits of the game as these letters.
fn digit(letter: char) -> Option<char> {
    match letter {
        '0'..='9' => Some(letter),
        'I' | 'l' | '|' | 'i' => Some('1'),
        'O' | 'o' | 'О' | 'о' => Some('0'),
        'З' => Some('3'),
        _ => None,
    }
}

fn number(text: &str) -> Option<u32> {
    let digits: String = text.chars().map(digit).collect::<Option<_>>()?;
    if digits.starts_with('0') { None } else { digits.parse().ok() }
}

fn pattern(text: &str) -> Regex {
    Regex::new(&text.replace("DIGIT", r"[0-9Il|iOoЗОо]")).expect("the pattern is valid")
}

/// Where a line can have its quantity.
type Places<const N: usize> = LazyLock<[Regex; N]>;

/// Splits the line into the quantity and the rest. `format` is how the game writes a reward, such as `{0}x {1}`.
fn quantity<'l>(line: &'l str, format: &str) -> (Option<u32>, &'l str) {
    // The edge of a rune can look like a short word before the number. A number that cannot be read still shows where
    // the name is
    static FIRST_X: Places<3> = LazyLock::new(|| {
        [r"^(DIGIT{1,3})\s*[xX×]\s*(\S.*)$", r"^\S{1,3}\s+(DIGIT{1,3})\s*[xX×]\s*(\S.*)$", r"^(\S{1,3}[xX×])\s+(\S.*)$"].map(pattern)
    });
    static FIRST: Places<1> = LazyLock::new(|| [r"^(DIGIT{1,3})\s+(\S.*)$"].map(pattern));
    static LAST_X: Places<2> = LazyLock::new(|| [r"^(.*)\s[xX×]\s*(DIGIT{1,3})$", r"^(.*)\s([x×]\S{1,2})$"].map(pattern));
    static LAST: Places<2> = LazyLock::new(|| [r"^(.*)\(\s*(DIGIT{1,3})\s*\)$", r"^(.*)(\(\S{1,3}\))$"].map(pattern));
    let is_first = format.trim_start().starts_with("{0}");
    let places: &[Regex] = match (is_first, format.contains('x')) {
        (true, true) => &*FIRST_X,
        (true, false) => &*FIRST,
        (false, true) => &*LAST_X,
        (false, false) => &*LAST,
    };
    let Some(found) = places.iter().find_map(|place| place.captures(line)) else { return (None, line) };
    let part = |i: usize| found.get(i).map_or("", |m| m.as_str()).trim();
    let (count, rest) = if is_first { (part(1), part(2)) } else { (part(2), part(1)) };
    (number(count), rest)
}

fn is_east_asian(letter: char) -> bool {
    matches!(letter, '\u{1100}'..='\u{11ff}' | '\u{2e80}'..='\u{30ff}' | '\u{3130}'..='\u{318f}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}' | '\u{f900}'..='\u{faff}')
}

/// Reads a text such as `Level 19` or `レベル19`.
fn level(text: &str) -> Level {
    // The languages of East Asia have no space between the word and the number
    let text: String = text.chars().map(|c| if is_east_asian(c) { ' ' } else { c }).collect();
    let mut words: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        // Recognition can put a space between two digits, and the last one alone would be another level
        let is_number = |w: &str| w.chars().all(|c| digit(c).is_some());
        match words.last_mut() {
            Some(last) if is_number(last) && is_number(word) => last.push_str(word),
            _ => words.push(word.into()),
        }
    }
    let with_digit = words.iter().find(|w| w.contains(|c: char| c.is_ascii_digit()));
    let Some(word) = with_digit.or(words.last()) else { return Level::None };
    let letters = word.chars().map(char::is_alphabetic).collect::<Vec<_>>();
    match number(word) {
        Some(level) => Level::Is(level),
        // Three letters in a row are a word and no number that was read wrong
        None if letters.windows(3).any(|w| w == [true; 3]) => Level::None,
        None => Level::Unread,
    }
}

/// Splits a name such as `Thaumaturgic Flux (Level 19)`. Words in brackets without a number belong to the name.
fn split_level(text: &str) -> (&str, Level) {
    static BRACKETS: LazyLock<Regex> = LazyLock::new(|| pattern(r"[(\[{]([^()\[\]{}]*)[)\]}]?$"));
    if let Some(found) = BRACKETS.captures(text) {
        let read = level(&found[1]);
        if read != Level::None {
            return (text[..found.get(0).map_or(0, |m| m.start())].trim(), read);
        }
    }
    (text, Level::None)
}

/// The full-width letters and spaces of East Asia as normal ones.
fn narrow(text: &str) -> String {
    let one = |c: char| match c {
        '\u{ff01}'..='\u{ff5e}' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
        '\u{3000}' | '\u{a0}' => ' ',
        _ => c,
    };
    text.chars().map(one).collect()
}

/// Reads a line of the panel.
pub fn parse(line: &str, format: &str) -> Reward {
    let line = narrow(line);
    let (quantity, rest) = quantity(line.trim(), format);
    if let Some((before, name)) = rest.split_once(':') {
        return Reward { quantity, name: name.trim().into(), level: level(before), is_gem: true };
    }
    let (name, level) = split_level(rest);
    Reward { quantity, name: name.into(), level, is_gem: false }
}

fn letters(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

fn long_words(name: &str) -> impl Iterator<Item = String> + '_ {
    name.split_whitespace().map(letters).filter(|word| word.chars().count() >= 4)
}

/// How many letters to add, remove or change to turn one text into the other.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut current = vec![i + 1];
        for (j, y) in b.iter().enumerate() {
            current.push((previous[j + 1] + 1).min(current[j] + 1).min(previous[j] + usize::from(x != y)));
        }
        previous = current;
    }
    previous[b.len()]
}

struct Entry {
    space: &'static str,
    /// The name as the data has it.
    name: String,
    level: Option<u32>,
}

/// All names of items, uniques and gems by their letters, and every longer word in them.
pub struct Index {
    names: HashMap<String, Vec<Entry>>,
    words: HashSet<String>,
}

const SPACES: [&str; 3] = ["ITEM", "UNIQUE", "GEM"];

impl Index {
    fn build<'n>(names: impl Iterator<Item = (&'static str, &'n str)>) -> Self {
        let mut index = Self { names: HashMap::new(), words: HashSet::new() };
        let mut seen = HashSet::new();
        for (space, name) in names.filter(|name| seen.insert(*name)) {
            let narrow = narrow(name);
            let (short, level) = split_level(&narrow);
            index.words.extend(long_words(short));
            let level = if let Level::Is(level) = level { Some(level) } else { None };
            index.names.entry(letters(short)).or_default().push(Entry { space, name: name.into(), level });
        }
        index
    }

    pub fn of(data: &GameData) -> Self {
        let all = data.items().iter();
        Self::build(all.filter_map(|item| Some((*SPACES.iter().find(|s| **s == item.namespace)?, item.name.as_str()))))
    }

    /// The most similar name, unless two are equally similar.
    fn similar(&self, key: &str) -> Option<&str> {
        let key: Vec<char> = key.chars().collect();
        if key.len() < 6 {
            return None;
        }
        let (mut best, mut most, mut is_tied) = (None, 0.84, false);
        for candidate in self.names.keys() {
            let other: Vec<char> = candidate.chars().collect();
            if other.len().abs_diff(key.len()) > 3 {
                continue;
            }
            let similarity = 1.0 - distance(&key, &other) as f64 / key.len().max(other.len()) as f64;
            if similarity > most {
                (best, most, is_tied) = (Some(candidate.as_str()), similarity, false);
            } else if similarity == most && best.is_some() {
                is_tied = true;
            }
        }
        best.filter(|_| !is_tied)
    }

    /// The namespace and the name of the reward. A level must be equal, because the price of one says nothing about
    /// the next.
    fn find(&self, reward: &Reward) -> Option<(&'static str, &str)> {
        let key = letters(&reward.name);
        let least = if key.contains(is_east_asian) { 2 } else { 4 };
        if key.chars().count() < least || reward.level == Level::Unread {
            return None;
        }
        let found = if self.names.contains_key(&key) { key.as_str() } else { self.similar(&key)? };
        // A word of the game was read right, so a name without it is another one, such as a lesser and a greater rune
        let has_other_word = || long_words(&reward.name).any(|word| self.words.contains(&word) && !found.contains(&word));
        if found != key && has_other_word() {
            return None;
        }
        let entries: Vec<&Entry> = self.names[found].iter().filter(|e| !reward.is_gem || e.space == "GEM").collect();
        let leveled = entries.iter().find(|e| e.level.is_some_and(|level| Level::Is(level) == reward.level));
        let entry = leveled.or_else(|| entries.iter().find(|e| e.level.is_none()))?;
        Some((entry.space, &entry.name))
    }

    /// The item of the reward. `None` also when two items have its name.
    pub fn item<'d>(&self, data: &'d GameData, reward: &Reward) -> Option<&'d BaseType> {
        let (space, name) = self.find(reward)?;
        let found = data.find_items(space, name);
        let first = *found.first()?;
        found.iter().all(|item| item.ref_name == first.ref_name).then_some(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::{by_language, english, languages};

    fn index() -> Index {
        let items = [
            "Chaos Orb",
            "Greater Chaos Orb",
            "Orb of Annulment",
            "Mystic Alloy",
            "Uncut Skill Gem",
            "Thaumaturgic Flux (Level 16)",
            "Thaumaturgic Flux (Level 19)",
            "Lesser Aaaa Rune",
            "Lesser Bbaa Rune",
        ];
        let others = [("UNIQUE", "Kolr's Hunt"), ("GEM", "Healing Runes"), ("GEM", "Refutation")];
        Index::build(items.map(|name| ("ITEM", name)).into_iter().chain(others))
    }

    fn read(line: &str) -> (Option<u32>, Option<String>) {
        let reward = parse(line, "{0}x {1}");
        (reward.quantity, index().find(&reward).map(|found| found.1.to_owned()))
    }

    #[test]
    fn reads_what_text_recognition_makes_of_a_line() {
        for (line, quantity, name) in [
            ("3x Chaos Orb", Some(3), "Chaos Orb"),
            ("IX Greater Chaos Orb", Some(1), "Greater Chaos Orb"),
            ("lx Kolr•s Hunt", Some(1), "Kolr's Hunt"),
            ("IOx Chaos Orb", Some(10), "Chaos Orb"),
            ("II lx Chaos Orb", Some(1), "Chaos Orb"),
            ("2x Orb of Annultnent", Some(2), "Orb of Annulment"),
            ("IX Mystic Allov", Some(1), "Mystic Alloy"),
            ("DIX Chaos Orb", None, "Chaos Orb"),
            ("'x Chaos Orb", None, "Chaos Orb"),
            ("Chaos Orb", None, "Chaos Orb"),
            ("IX Uncut Skill Gem (Level 19)", Some(1), "Uncut Skill Gem"),
            ("IX Thaumaturgic Flux (Level 19)", Some(1), "Thaumaturgic Flux (Level 19)"),
            ("IX Thaumaturgic Flux (Level I6)", Some(1), "Thaumaturgic Flux (Level 16)"),
            ("Support: Healing Runes", None, "Healing Runes"),
            ("Skill Level 20: Refutation", None, "Refutation"),
        ] {
            assert_eq!(read(line), (quantity, Some(name.into())), "{line}");
        }
    }

    #[test]
    fn finds_no_name_that_is_not_sure() {
        for line in [
            "1x Thaumaturgic Flux (Level 17)",
            "1x Thaumaturgic Flux (Level ?)",
            "1x Thaumaturgic Flux",
            "5x Random Currency",
            "1x Lesser Baaa Rune",
            "1x Orc",
            "Skill: Chaos Orb",
            "",
        ] {
            assert_eq!(read(line).1, None, "{line}");
        }
    }

    #[test]
    fn reads_the_quantity_in_every_language() {
        for (format, line, quantity, name) in [
            ("{0} {1}", "3 Orbe Divino", Some(3), "Orbe Divino"),
            ("{0} {1}", "I Orbe Divino", Some(1), "Orbe Divino"),
            ("{0} {1}", "Orbe Divino", None, "Orbe Divino"),
            ("{1} x{0} ", "Orbe divino x3", Some(3), "Orbe divino"),
            ("{1} x{0} ", "Orbe divino XI", Some(1), "Orbe divino"),
            ("{1} x{0} ", "Orbe divino x?", None, "Orbe divino"),
            ("{1} x{0} ", "Sangre de Xoph", None, "Sangre de Xoph"),
            ("{1} ({0})", "Божественная сфера (3)", Some(3), "Божественная сфера"),
            ("{1} ({0})", "Божественная сфера (З)", Some(3), "Божественная сфера"),
            ("{1} ({0})", "Божественная сфера (?)", None, "Божественная сфера"),
            ("{0}x {1}", "3 x 神 聖 石", Some(3), "神 聖 石"),
        ] {
            assert_eq!(parse(line, format), Reward { quantity, name: name.into(), level: Level::None, is_gem: false }, "{line}");
        }
        for (format, line, level) in [
            ("{1} ({0})", "Чародейский расплав (Уровень 16) (2)", Level::Is(16)),
            ("{0}x {1}", "2x 奇術熔劑（等級16）", Level::Is(16)),
            ("{0}x {1}", "2x ソーマタージ・フラックス (レベル I 6)", Level::Is(16)),
            ("{0}x {1}", "2x 마석학 유동체 (16레벨)", Level::Is(16)),
            ("{0}x {1}", "2x 마석학 유동체 (?레벨)", Level::Unread),
        ] {
            let read = parse(line, format);
            assert_eq!((read.quantity, read.level), (Some(2), level), "{line}");
        }
    }

    #[test]
    fn reads_the_level_of_a_gem() {
        for (line, level) in [
            ("Skill Level 20: Refutation", Level::Is(20)),
            ("Skill Level 2O: Refutation", Level::Is(20)),
            ("Skill Level ??: Refutation", Level::Unread),
            ("Skill: Refutation", Level::None),
            ("Gemme de soutien : Runes", Level::None),
            ("スキルレベル 20：雷", Level::Is(20)),
        ] {
            let read = parse(line, "{0}x {1}");
            assert_eq!((read.level, read.is_gem), (level, true), "{line}");
        }
    }

    #[test]
    fn does_not_take_a_word_of_the_game_for_a_misread_one() {
        let names = ["Rune de Charge majeure", "Rune corporelle mineure", "カオスオーブ", "カオスオーブ (上級)"];
        let index = Index::build(names.into_iter().map(|name| ("ITEM", name)));
        let find = |line: &str| index.find(&parse(line, "{0}x {1}")).map(|found| found.1);
        assert_eq!(find("1x Rune de Charge mineure"), None);
        assert_eq!(find("1x Rune de Charge majeurc"), Some("Rune de Charge majeure"));
        assert_eq!(find("1x カオスオーブ (上級)"), Some("カオスオーブ (上級)"));
    }

    #[test]
    fn finds_goods_in_every_language() {
        for lang in languages() {
            let data = by_language(lang);
            let index = Index::of(data);
            let format = data.strings.get("EXPEDITION_REWARD");
            let (mut found, mut count) = (0, 0);
            for item in data.goods().filter(|item| item.namespace == "ITEM") {
                let line = format.replace("{0}", "3").replace("{1}", &item.name);
                let reward = parse(&line, format);
                assert_eq!(reward.quantity, Some(3), "{line}");
                count += 1;
                if let Some(other) = index.item(data, &reward) {
                    assert_eq!(other.ref_name, item.ref_name, "{line}");
                    found += 1;
                }
            }
            println!("{lang}: {found} of {count}");
            assert!(found * 100 >= count * 95, "{lang}: {found} of {count}");
        }
        assert!(Index::of(english()).names.len() > 2000);
    }
}
