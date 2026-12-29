//! Game data of one language: item bases, modifier texts and the fixed strings of the item text.

use regex::Regex;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, OnceLock};

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Matcher {
    pub string: String,
    pub advanced: Option<String>,
    #[serde(default)]
    pub negate: bool,
    pub value: Option<f64>,
    /// The liquids of an anointment.
    #[serde(default)]
    pub oils: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct StatTrade {
    pub ids: Option<BTreeMap<String, Vec<String>>>,
    #[serde(default)]
    pub inverted: bool,
    #[serde(default)]
    pub option: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Stat {
    #[serde(rename = "ref")]
    pub refs: String,
    /// How many decimals its rolls have, or -1 when that depends on their size.
    #[serde(default, deserialize_with = "decimals")]
    pub dp: Option<i32>,
    pub better: i8,
    pub matchers: Vec<Matcher>,
    pub trade: StatTrade,
}

/// The data writes `true` or a number of decimals.
fn decimals<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Option<i32>, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    Ok(value.as_i64().filter(|n| *n != 0).map(|n| n as i32).or(value.as_bool().filter(|b| *b).map(|_| -1)))
}

impl Stat {
    pub fn ids(&self, kind: &str) -> Option<&Vec<String>> {
        self.trade.ids.as_ref()?.get(kind)
    }
}

#[derive(Debug, Deserialize)]
struct Resolve {
    strat: String,
    #[serde(default)]
    test: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct GroupRecord {
    resolve: Resolve,
    stats: Vec<Stat>,
}

/// How a group of stats that share one text picks the stat of an item's line.
#[derive(Debug)]
pub struct StatGroup {
    pub strat: String,
    pub test: Vec<serde_json::Value>,
}

#[derive(Debug, Clone)]
pub struct StatMatch {
    pub stat: Arc<Stat>,
    pub matcher: Matcher,
    /// The group and the place of the stat in it.
    pub group: Option<(usize, usize)>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Craftable {
    pub category: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UniqueInfo {
    pub base: String,
    pub fixed_stats: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct MapInfo {
    pub tier: Option<u32>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Defences {
    pub ar: Option<[f64; 2]>,
    pub ev: Option<[f64; 2]>,
    pub es: Option<[f64; 2]>,
}

/// What a rune does in some kinds of items.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    pub categories: Vec<String>,
    pub string: String,
    /// The numbers of all lines that the rune has in the item.
    pub values: Vec<f64>,
    /// It cannot be taken out again.
    pub socket_bound: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaseType {
    pub name: String,
    pub ref_name: String,
    pub namespace: String,
    #[serde(default)]
    pub icon: String,
    pub trade_tag: Option<String>,
    pub craftable: Option<Craftable>,
    pub unique: Option<UniqueInfo>,
    pub map: Option<MapInfo>,
    pub armour: Option<Defences>,
    #[serde(default)]
    pub augment: Vec<Effect>,
    #[serde(default)]
    pub tags: Vec<String>,
}

/// The fixed strings of the game client. A missing key is an empty string, which no line of an item matches.
pub struct Strings {
    text: HashMap<String, String>,
    lists: HashMap<String, Vec<String>>,
    patterns: HashMap<String, Regex>,
}

impl Strings {
    fn load(raw: HashMap<String, serde_json::Value>) -> Self {
        let (mut text, mut lists, mut patterns) = (HashMap::new(), HashMap::new(), HashMap::new());
        for (key, value) in raw {
            if let Some(s) = value.as_str() {
                text.insert(key, s.to_owned());
            } else if let Some(re) = value.get("re").and_then(|v| v.as_str()) {
                match Regex::new(re) {
                    Ok(re) => {
                        patterns.insert(key, re);
                    }
                    Err(e) => log::warn!("cannot use the pattern {key}: {e}"),
                }
            } else if let Some(list) = value.as_array() {
                let list = list.iter().filter_map(|v| v.as_str().map(str::to_owned));
                lists.insert(key, list.collect());
            }
        }
        Self { text, lists, patterns }
    }

    pub fn get(&self, key: &str) -> &str {
        self.text.get(key).map_or("", String::as_str)
    }

    /// The rest of the line after the string, or None when the line starts with something else.
    pub fn after<'l>(&self, key: &str, line: &'l str) -> Option<&'l str> {
        let prefix = self.get(key);
        if prefix.is_empty() {
            return None;
        }
        line.strip_prefix(prefix)
    }

    /// Whether the line is this text. Some languages have a space at its end.
    pub fn is(&self, key: &str, line: &str) -> bool {
        let text = self.get(key).trim_end();
        !text.is_empty() && text == line.trim_end()
    }

    pub fn list(&self, key: &str) -> &[String] {
        self.lists.get(key).map_or(&[], Vec::as_slice)
    }

    pub fn re(&self, key: &str) -> Option<&Regex> {
        self.patterns.get(key)
    }
}

pub struct GameData {
    pub lang: &'static str,
    pub strings: Strings,
    items: Vec<BaseType>,
    items_by_ref: HashMap<(String, String), Vec<usize>>,
    items_by_name: HashMap<(String, String), Vec<usize>>,
    stats: Vec<Arc<Stat>>,
    stats_by_ref: HashMap<String, Vec<usize>>,
    matches: HashMap<String, Vec<StatMatch>>,
    pub groups: Vec<StatGroup>,
}

impl GameData {
    fn load(lang: &'static str, items: Vec<BaseType>, stats: &str, strings: Strings) -> Self {
        let mut data = GameData {
            lang,
            strings,
            items: Vec::new(),
            items_by_ref: HashMap::new(),
            items_by_name: HashMap::new(),
            stats: Vec::new(),
            stats_by_ref: HashMap::new(),
            matches: HashMap::new(),
            groups: Vec::new(),
        };
        for item in items {
            let idx = data.items.len();
            let ns = item.namespace.clone();
            let by_ref = (ns.clone(), item.ref_name.clone());
            data.items_by_ref.entry(by_ref).or_default().push(idx);
            data.items_by_name.entry((ns, item.name.clone())).or_default().push(idx);
            data.items.push(item);
        }
        for line in stats.lines().filter(|l| !l.is_empty()) {
            if line.contains("\"resolve\"") {
                let record: GroupRecord = serde_json::from_str(line).expect("bundled stats.ndjson is valid");
                let group = data.groups.len();
                data.groups.push(StatGroup { strat: record.resolve.strat, test: record.resolve.test });
                for (place, stat) in record.stats.into_iter().enumerate() {
                    data.add_stat(stat, Some((group, place)));
                }
            } else {
                data.add_stat(serde_json::from_str(line).expect("bundled stats.ndjson is valid"), None);
            }
        }
        data
    }

    fn add_stat(&mut self, stat: Stat, group: Option<(usize, usize)>) {
        let stat = Arc::new(stat);
        self.stats_by_ref.entry(stat.refs.clone()).or_default().push(self.stats.len());
        self.stats.push(stat.clone());
        let mut seen: Vec<&str> = Vec::new();
        for matcher in &stat.matchers {
            for text in std::iter::once(&matcher.string).chain(matcher.advanced.as_ref()) {
                // The first matcher with a text wins, as in a search from the start of the list
                if seen.contains(&text.as_str()) {
                    continue;
                }
                seen.push(text);
                // Some names end with a space, which a line of an item loses
                self.matches.entry(text.trim_end().to_owned()).or_default().push(StatMatch {
                    stat: stat.clone(),
                    matcher: matcher.clone(),
                    group,
                });
            }
        }
    }

    fn pick(&self, found: Option<&Vec<usize>>) -> Vec<&BaseType> {
        found.map(|v| v.iter().map(|&i| &self.items[i]).collect()).unwrap_or_default()
    }

    pub fn items_by_ref(&self, ns: &str, name: &str) -> Vec<&BaseType> {
        self.pick(self.items_by_ref.get(&(ns.to_owned(), name.to_owned())))
    }

    pub fn items(&self) -> &[BaseType] {
        &self.items
    }

    /// Everything that is traded on the currency exchange.
    pub fn goods(&self) -> impl Iterator<Item = &BaseType> {
        self.items.iter().filter(|base| base.trade_tag.is_some())
    }

    /// Finds items by the English name or the name in the language of the data.
    pub fn find_items(&self, ns: &str, name: &str) -> Vec<&BaseType> {
        let key = (ns.to_owned(), name.to_owned());
        self.pick(self.items_by_ref.get(&key).or_else(|| self.items_by_name.get(&key)))
    }

    pub fn stat_matches(&self, text: &str) -> &[StatMatch] {
        self.matches.get(text).map_or(&[], Vec::as_slice)
    }

    /// The first stat with this English text, preferring one with a trade id of the type.
    pub fn stat_by_ref(&self, refs: &str, kind: Option<&str>) -> Option<Arc<Stat>> {
        let found = self.stats_by_ref.get(refs)?;
        let typed = kind.and_then(|k| found.iter().find(|&&i| self.stats[i].ids(k).is_some()));
        typed.or(found.first()).map(|&i| self.stats[i].clone())
    }
}

fn read_items(lines: &str) -> Vec<BaseType> {
    let read = |line| serde_json::from_str(line).expect("bundled items.ndjson is valid");
    lines.lines().filter(|l| !l.is_empty()).map(read).collect()
}

macro_rules! bundled {
    ($lang:literal) => {{
        static DATA: OnceLock<GameData> = OnceLock::new();
        DATA.get_or_init(|| {
            GameData::load(
                $lang,
                read_items(include_str!(concat!("../../../data/", $lang, "/items.ndjson"))),
                include_str!(concat!("../../../data/", $lang, "/stats.ndjson")),
                Strings::load(serde_json::from_str(include_str!(concat!("../../../data/", $lang, "/strings.json"))).expect("bundled strings.json is valid")),
            )
        })
    }};
}

pub fn english() -> &'static GameData {
    bundled!("en")
}

pub fn german() -> &'static GameData {
    bundled!("de")
}

/// A language of `data/more`: what differs from English, in the order of the English items.
#[derive(Deserialize)]
struct Pack {
    strings: HashMap<String, serde_json::Value>,
    names: Vec<String>,
    stats: String,
}

fn unpack(lang: &'static str, packed: &[u8]) -> GameData {
    let mut text = String::new();
    std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(packed), &mut text).expect("a bundled language is whole");
    // The parser drops these invisible characters from the item too
    let pack: Pack = serde_json::from_str(&text.replace(crate::parser::INVISIBLE, "")).expect("a bundled language is valid");
    let items = english().items.iter().zip(pack.names).map(|(item, name)| BaseType { name, ..item.clone() }).collect();
    GameData::load(lang, items, &pack.stats, Strings::load(pack.strings))
}

macro_rules! packed {
    ($lang:literal) => {{
        static DATA: OnceLock<GameData> = OnceLock::new();
        DATA.get_or_init(|| unpack($lang, include_bytes!(concat!("../../../data/more/", $lang, ".json.gz"))))
    }};
}

/// The languages of the game, with the starts of the first two lines of an item.
const LANGUAGES: &[(&str, &str, &str)] = &[
    ("en", "Item Class: ", "Rarity: "),
    ("de", "Gegenstandsklasse: ", "Seltenheit: "),
    ("fr", "Classe d'objet: ", "Rareté: "),
    ("es", "Clase de objeto: ", "Rareza: "),
    ("pt", "Classe do Item: ", "Raridade: "),
    ("ru", "Класс предмета: ", "Редкость: "),
    ("ko", "아이템 종류: ", "아이템 희귀도: "),
    ("ja", "アイテムクラス: ", "レアリティ: "),
    ("cmn-Hant", "物品種類: ", "稀有度: "),
];

pub fn languages() -> impl Iterator<Item = &'static str> {
    LANGUAGES.iter().map(|(lang, ..)| *lang)
}

/// The data of a language, which is loaded on its first use. English for one that Devisio does not have.
pub fn by_language(lang: &str) -> &'static GameData {
    match lang {
        "de" => german(),
        "fr" => packed!("fr"),
        "es" => packed!("es"),
        "pt" => packed!("pt"),
        "ru" => packed!("ru"),
        "ko" => packed!("ko"),
        "ja" => packed!("ja"),
        "cmn-Hant" => packed!("cmn-Hant"),
        _ => english(),
    }
}

/// Picks the data by the first lines of the copied text, so the game language needs no setting.
pub fn for_item_text(text: &str) -> Option<&'static GameData> {
    let head: Vec<&str> = text.lines().take(4).collect();
    let fits = |start: &str| head.iter().any(|line| line.starts_with(start));
    LANGUAGES.iter().find(|(_, class, rarity)| fits(class) || fits(rarity)).map(|(lang, ..)| by_language(lang))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn has_every_language_of_the_game() {
        let count = |data: &GameData| (data.items.len(), data.stats.len() / 100, data.groups.len());
        for (lang, class, rarity) in LANGUAGES {
            let data = by_language(lang);
            assert_eq!(data.lang, *lang);
            assert_eq!((data.strings.get("ITEM_CLASS"), data.strings.get("RARITY")), (*class, *rarity));
            assert_eq!(count(data).0, count(english()).0);
            for key in ["MODIFIER_LINE", "MODIFIER_INCREASED", "REQUIRES_LINE", "UNIDENTIFIED", "FLASK_CHARGES", "ITEM_SUPERIOR"] {
                assert!(data.strings.re(key).is_some(), "{lang} {key}");
            }
            assert_ne!(data.strings.get("CHAOS_DAMAGE"), "", "{lang}");
            let orb = data.items_by_ref("ITEM", "Divine Orb")[0];
            assert_eq!(data.find_items("ITEM", &orb.name)[0].ref_name, "Divine Orb");
        }
    }
}
