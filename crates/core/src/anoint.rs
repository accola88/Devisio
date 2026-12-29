//! Which three liquids put which passive on an amulet. Their order matters: other passives need the same ones.

use crate::data::{by_language, Matcher};
use crate::links::passive_page;
use crate::lookup::rank;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anointment {
    /// The number of the passive.
    pub id: u32,
    /// The passive, in the language of the user.
    pub name: String,
    /// Its liquids by their English names, in the order they need.
    pub liquids: Vec<String>,
    pub url: String,
    /// How well it fits the search. Less is better, and equal ones fit equally well.
    pub rank: u8,
}

/// Shorter texts fit nearly every liquid.
const LEAST_LETTERS: usize = 3;
/// The rank of those that only have such a liquid.
const BY_LIQUID: u8 = 9;

fn matchers(lang: &str) -> Vec<Matcher> {
    by_language(lang).stat_by_ref("Allocates #", None).map(|stat| stat.matchers.clone()).unwrap_or_default()
}

/// The passives of a language by their numbers, without the words around each of them, such as `Allocates`.
fn passives(lang: &str) -> HashMap<u32, String> {
    let all: Vec<(u32, String)> = matchers(lang).into_iter().filter_map(|m| Some((m.value? as u32, m.string))).collect();
    let shared = |by: &dyn Fn(&str) -> Vec<char>| {
        let mut texts = all.iter().map(|(_, text)| by(text));
        let first = texts.next().unwrap_or_default();
        texts.fold(first.len(), |n, text| first.iter().zip(&text).take(n).take_while(|(a, b)| a == b).count())
    };
    let before = shared(&|text| text.chars().collect());
    let after = shared(&|text| text.chars().rev().collect());
    let name = |text: &str| {
        let letters: Vec<char> = text.chars().collect();
        letters[before..letters.len().saturating_sub(after).max(before)].iter().collect::<String>().trim().to_owned()
    };
    all.iter().map(|(id, text)| (*id, name(text))).collect()
}

/// The anointments whose passive has such a name, or whose liquids have all of these words.
pub fn anointments(text: &str, lang: &str) -> Vec<Anointment> {
    let wanted = text.trim().to_lowercase();
    // One sign can be a whole word in Chinese, Japanese and Korean
    if wanted.is_empty() || wanted.is_ascii() && wanted.len() < LEAST_LETTERS {
        return Vec::new();
    }
    let (own, english, all) = (passives(lang), passives("en"), matchers("en"));
    let names = |liquid: &String| {
        let own = by_language(lang).items_by_ref("ITEM", liquid).first().map(|item| item.name.clone()).unwrap_or_default();
        format!("{liquid} {own}").to_lowercase()
    };
    let liquids: HashMap<&String, String> = all.iter().flat_map(|m| &m.oils).map(|liquid| (liquid, names(liquid))).collect();
    let has_liquids = |oils: &[String]| wanted.split_whitespace().all(|word| oils.iter().any(|oil| liquids[oil].contains(word)));
    let mut found = Vec::new();
    for matcher in all.iter().filter(|m| !m.oils.is_empty()) {
        let Some(id) = matcher.value.map(|v| v as u32) else { continue };
        let name = own.get(&id).unwrap_or(&english[&id]);
        let by_name = [name, &english[&id]].into_iter().filter_map(|name| rank(name, &wanted)).min();
        let Some(rank) = by_name.or_else(|| has_liquids(&matcher.oils).then_some(BY_LIQUID)) else { continue };
        found.push(Anointment { id, name: name.clone(), liquids: matcher.oils.clone(), url: passive_page(&english[&id], lang), rank });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_the_passive_in_two_languages() {
        for name in ["multi shot", "Multi Shot"] {
            let found = anointments(name, "de");
            let best = found.iter().min_by_key(|a| a.rank).unwrap();
            assert_eq!(best.liquids, ["Diluted Liquid Ire", "Concentrated Liquid Isolation", "Liquid Disgust"]);
            assert_eq!(best.url, "https://poe2db.tw/de/Multi_Shot");
        }
        let void = anointments("Leere", "de").into_iter().find(|a| a.name == "Leere").unwrap();
        assert_eq!((void.id, void.rank), (3492, 0));
        assert!(anointments("li", "en").is_empty() && anointments(" ", "en").is_empty() && anointments("xyzzy", "en").is_empty());
    }

    #[test]
    fn finds_by_the_liquids() {
        let ferocity = anointments("ferocity", "en");
        assert!(ferocity.iter().filter(|a| a.rank == BY_LIQUID).count() >= 6);
        let both = anointments("isolation disgust", "en");
        assert!(!both.is_empty());
        for a in both.iter().filter(|a| a.rank == BY_LIQUID) {
            assert!(a.liquids.iter().any(|l| l.ends_with("Isolation")) && a.liquids.iter().any(|l| l.ends_with("Disgust")), "{a:?}");
        }
    }

    #[test]
    fn every_language_has_the_bare_names() {
        for lang in ["en", "de", "fr", "es", "pt", "ru", "ko", "ja", "cmn-Hant"] {
            let all = passives(lang);
            assert!(all.len() > 900 && all.values().all(|name| !name.is_empty()), "{lang}");
            let most = all.values().map(|name| name.chars().next().unwrap()).fold(HashMap::new(), |mut n: HashMap<char, usize>, c| {
                *n.entry(c).or_default() += 1;
                n
            });
            // A word that stands before every name would be left over
            assert!(most.values().all(|n| *n < all.len() / 2), "{lang}");
        }
    }
}
