//! Reads the settings of Exiled Exchange 2 and Kalandra, which share one format, and takes over what Devisio has too.
//! Their file is only read.

use crate::config::{Config, SearchText, TextKind};
use crate::danger::Rating;
use crate::data::{by_language, english, languages};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// A search text in the stash of the game may not be longer.
pub const LONGEST_TEXT: usize = 250;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub name: String,
    pub path: PathBuf,
}

/// Their settings on this computer. `folder` is the one for the settings of all programs.
pub fn sources(folder: &Path) -> Vec<Source> {
    let all = [("Exiled Exchange 2", "exiled-exchange-2"), ("Kalandra", "kalandra")];
    let found = all.map(|(name, own)| Source { name: name.into(), path: folder.join(own).join("apt-data/config.json") });
    found.into_iter().filter(|s| s.path.is_file()).collect()
}

/// What Devisio can take over. A missing part was not set there, or Devisio has nothing like it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Imported {
    pub language: Option<String>,
    pub league: Option<String>,
    pub account: Option<String>,
    pub price_check_key: Option<String>,
    pub toggle_key: Option<String>,
    pub stopwatch_key: Option<String>,
    pub stopwatch_reset_key: Option<String>,
    /// Those of each of the three profiles.
    pub ratings: [Vec<(String, Rating)>; 3],
    pub profile: usize,
    pub texts: Vec<SearchText>,
    pub notes: Vec<String>,
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned)
}

/// `Ctrl + D` as Devisio writes it.
fn key(value: &Value) -> Option<String> {
    let text = text(value)?;
    let parts: Vec<&str> = text.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
    (!parts.is_empty()).then(|| parts.join("+"))
}

/// The English text of a modifier that is saved by its text in any language.
fn ref_of(mark: &Value) -> Vec<String> {
    if let Some(refs) = text(&mark["ref"]) {
        return vec![refs];
    }
    let Some(matcher) = text(&mark["matcher"]) else { return Vec::new() };
    if english().stat_by_ref(&matcher, None).is_some() {
        return vec![matcher];
    }
    let known = std::iter::once("en").chain(languages().filter(|l| *l != "en"));
    known.map(|lang| by_language(lang).stat_matches(&matcher)).find(|found| !found.is_empty()).map_or_else(Vec::new, |found| {
        found.iter().map(|m| m.stat.refs.clone()).collect()
    })
}

fn rating(decision: &str, profile: usize) -> Option<Rating> {
    match decision {
        "danger" => return Some(Rating::Avoid),
        "warning" => return Some(Rating::Careful),
        "desirable" => return Some(Rating::Good),
        "seen" => return Some(Rating::Fine),
        _ => {}
    }
    match decision.chars().nth(profile)? {
        'd' => Some(Rating::Avoid),
        'w' => Some(Rating::Careful),
        'g' => Some(Rating::Good),
        's' => Some(Rating::Fine),
        _ => None,
    }
}

/// Reads the text of their `config.json`. `None` when it is something else.
pub fn read(contents: &str) -> Option<Imported> {
    let config: Value = serde_json::from_str(contents).ok()?;
    let widgets = config["widgets"].as_array()?;
    config["configVersion"].as_u64()?;
    let of = |kind: &'static str| widgets.iter().filter(move |w| w["wmType"] == kind);

    let price = of("price-check").next().unwrap_or(&Value::Null);
    let hold = key(&price["hotkeyHold"]);
    let price_check_key = key(&price["hotkeyLocked"]).or_else(|| Some(format!("{}+{}", hold?, key(&price["hotkey"])?)));

    let maps = of("item-check").next().map_or(&Value::Null, |w| &w["maps"]);
    let profile = maps["profile"].as_u64().unwrap_or(1).clamp(1, 3) as usize - 1;
    let is_known = |refs: &String| by_language("en").stat_by_ref(refs, None).is_some();
    let marks = maps["selectedStats"].as_array().into_iter().flatten();
    let marks: Vec<_> = marks.filter_map(|mark| Some((ref_of(mark), mark["decision"].as_str()?))).collect();
    let ratings = [0, 1, 2].map(|number| {
        let mut own: Vec<(String, Rating)> = Vec::new();
        for (refs, decision) in &marks {
            let Some(rating) = rating(decision, number) else { continue };
            for refs in refs.iter().filter(|refs| is_known(refs)) {
                if !own.iter().any(|(name, _)| name == refs) {
                    own.push((refs.clone(), rating));
                }
            }
        }
        own
    });

    let entries = of("stash-search").filter_map(|w| w["entries"].as_array()).flatten();
    let texts = entries.filter_map(|entry| {
        let body = text(&entry["text"]).filter(|t| t.chars().count() <= LONGEST_TEXT)?;
        let key = key(&entry["hotkey"]).unwrap_or_default();
        Some(SearchText { name: text(&entry["name"]).unwrap_or_default(), text: body, key, ..SearchText::default() })
    });
    let commands = config["commands"].as_array().into_iter().flatten().filter_map(|command| {
        let body = text(&command["text"]).filter(|t| t.chars().count() <= LONGEST_TEXT)?;
        let kind = if command["send"].as_bool().unwrap_or(true) { TextKind::Chat } else { TextKind::Draft };
        Some(SearchText { text: body, key: key(&command["hotkey"]).unwrap_or_default(), kind, ..SearchText::default() })
    });
    let watch = of("timer").next().unwrap_or(&Value::Null);
    Some(Imported {
        language: text(&config["language"]),
        league: text(&config["leagueId"]),
        account: text(&config["accountName"]).filter(|name| crate::stash::is_account(name)),
        price_check_key,
        toggle_key: key(&config["overlayKey"]),
        stopwatch_key: key(&watch["toggleKey"]),
        stopwatch_reset_key: key(&watch["resetKey"]),
        ratings,
        profile,
        texts: texts.chain(commands).collect(),
        notes: of("notepad").filter_map(|w| text(&w["notepadBody"])).collect(),
    })
}

/// The parts that were taken over, by the names the interface has for them, with their number.
pub type Report = Vec<(&'static str, usize)>;

/// Puts the found settings into those of Devisio. `is_key` tells whether Devisio can use a hotkey.
pub fn merge(found: &Imported, config: &mut Config, is_key: impl Fn(&str) -> bool) -> Report {
    let mut report = Report::new();
    let mut set = |name: &'static str, new: Option<String>, old: &mut String| {
        if let Some(new) = new.filter(|new| new != old) {
            *old = new;
            report.push((name, 1));
        }
    };
    let of = |key: &Option<String>| key.clone().filter(|key| is_key(key));
    set("language", found.language.clone().filter(|l| crate::data::languages().any(|known| known == l)), &mut config.language);
    set("league", found.league.clone(), &mut config.league);
    set("account", found.account.clone(), &mut config.stash.account);
    set("price_key", of(&found.price_check_key), &mut config.price_check_key);
    set("toggle_key", of(&found.toggle_key).filter(|key| *key != config.price_check_key), &mut config.toggle_key);
    set("stopwatch", of(&found.stopwatch_key), &mut config.hud.stopwatch_key);
    set("stopwatch", of(&found.stopwatch_reset_key), &mut config.hud.reset_key);
    let mut ratings = 0;
    for (own, found) in config.all_ratings().into_iter().zip(&found.ratings) {
        for (name, rating) in found {
            ratings += usize::from(own.insert(name.clone(), *rating) != Some(*rating));
        }
    }
    if ratings > 0 {
        config.map_profile = found.profile;
    }
    let mut texts = 0;
    for new in &found.texts {
        if !config.texts.iter().any(|t| t.text == new.text) {
            let is_free = is_key(&new.key) && !config.texts.iter().any(|t| t.key == new.key) && !config.own_keys().contains(&new.key.as_str());
            config.texts.push(SearchText { key: if is_free { new.key.clone() } else { String::new() }, ..new.clone() });
            texts += 1;
        }
    }
    report.extend([("ratings", ratings), ("texts", texts)].into_iter().filter(|(_, count)| *count > 0));
    report
}

/// The notes with those of the other program behind them, each only once.
pub fn merge_notes(old: &str, new: &[String]) -> Option<String> {
    let mut all = old.trim_end().to_owned();
    for note in new.iter().filter(|note| !old.contains(note.as_str())) {
        if !all.is_empty() {
            all.push_str("\n\n");
        }
        all.push_str(note);
    }
    (all != old.trim_end()).then_some(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn theirs() -> String {
        json!({
            "commands": [
                { "text": "/hideout", "hotkey": "F5", "send": true },
                { "text": "/exit", "hotkey": "Ctrl + F", "send": true },
                { "text": "@last wait", "hotkey": null, "send": false },
            ],
            "configVersion": 37, "language": "de", "leagueId": "Standard", "accountName": "Tester#1234", "overlayKey": "Alt + Home",
            "widgets": [
                { "wmType": "price-check", "hotkeyHold": "Ctrl", "hotkey": "F", "hotkeyLocked": null },
                { "wmType": "item-check", "maps": { "profile": 2, "selectedStats": [
                    { "matcher": "#% maximum Player Resistances", "decision": "wd-" },
                    { "ref": "Monsters fire # additional Projectiles", "decision": "-g-" },
                    { "matcher": "Players are Cursed with Enfeeble", "decision": "d--" },
                    { "matcher": "Something nobody knows", "decision": "ddd" },
                ] } },
                { "wmType": "stash-search", "entries": [
                    { "id": 1, "name": "Tier", "text": "\"Waystone Tier\"", "hotkey": null },
                    { "id": 2, "name": "", "text": "Currency", "hotkey": null },
                    { "id": 3, "name": "too long", "text": "x".repeat(300), "hotkey": null },
                    { "id": 4, "name": "empty", "text": " ", "hotkey": null },
                ] },
                { "wmType": "timer", "toggleKey": "Ctrl + F7", "resetKey": null },
                { "wmType": "notepad", "notepadBody": "Remember the milk" },
                { "wmType": "something new", "entries": 5 },
            ],
        })
        .to_string()
    }

    #[test]
    fn takes_over_what_devisio_has_too() {
        let found = read(&theirs()).unwrap();
        let mut config = Config { language: "en".into(), ..Config::default() };
        let report = merge(&found, &mut config, |key| !key.contains("Home"));
        assert_eq!((config.language.as_str(), config.league.as_str()), ("de", "Standard"));
        assert_eq!((config.price_check_key.as_str(), config.stash.account.as_str()), ("Ctrl+F", "Tester#1234"));
        // A hotkey Devisio cannot use leaves the old one
        assert_eq!((config.toggle_key.as_str(), config.hud.stopwatch_key.as_str()), ("Shift+F2", "Ctrl+F7"));
        let ratings: Vec<_> = config.ratings().iter().map(|(name, rating)| (name.as_str(), *rating)).collect();
        assert_eq!(ratings, [("#% maximum Player Resistances", Rating::Avoid), ("Monsters fire # additional Projectiles", Rating::Good)]);
        let first: Vec<_> = config.map_ratings.values().copied().collect();
        assert_eq!((first, config.map_ratings_3.len()), (vec![Rating::Careful, Rating::Avoid], 0));
        assert_eq!(config.texts.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(), ["\"Waystone Tier\"", "Currency", "/hideout", "/exit", "@last wait"]);
        // One key does one thing
        let keys: Vec<_> = config.texts[2..].iter().map(|t| (t.kind, t.key.as_str())).collect();
        assert_eq!(keys, [(TextKind::Chat, "F5"), (TextKind::Chat, ""), (TextKind::Draft, "")]);
        assert!(report.contains(&("texts", 5)) && report.contains(&("ratings", 4)), "{report:?}");
        // Once more changes nothing
        assert!(merge(&found, &mut config, |key| !key.contains("Home")).is_empty());
    }

    #[test]
    fn finds_ratings_in_other_languages() {
        let name = "Players are Cursed with Enfeeble";
        for lang in languages() {
            let stat = by_language(lang).stat_by_ref(name, None).unwrap();
            assert_eq!(ref_of(&json!({ "matcher": stat.matchers[0].string })), [name], "{lang}");
        }
    }

    #[test]
    fn reads_only_their_format() {
        for text in ["", "{", "[]", "{}", r#"{"widgets":[]}"#, r#"{"language":"de","off":[]}"#] {
            assert_eq!(read(text), None, "{text}");
        }
        assert_eq!(read(r#"{"configVersion":1,"widgets":[]}"#), Some(Imported::default()));
    }

    #[test]
    fn adds_notes_once() {
        let new = ["a list".to_owned()];
        assert_eq!(merge_notes("", &new).as_deref(), Some("a list"));
        assert_eq!(merge_notes("mine\n", &new).as_deref(), Some("mine\n\na list"));
        assert_eq!(merge_notes("mine\n\na list", &new), None);
    }

    #[test]
    fn finds_their_files() {
        let folder = std::env::temp_dir().join(format!("devisio-import-{}", std::process::id()));
        assert!(sources(&folder).is_empty());
        std::fs::create_dir_all(folder.join("kalandra/apt-data")).unwrap();
        std::fs::write(folder.join("kalandra/apt-data/config.json"), theirs()).unwrap();
        assert_eq!(sources(&folder).iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Kalandra"]);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
