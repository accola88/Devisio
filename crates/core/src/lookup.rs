//! Finds things by their name, for prices of what the user does not have: a search, the uniques that an unidentified
//! item can be, and what comes from the same source.

use crate::data::{by_language, english, BaseType};
use crate::item::{Item, Rarity, GEM};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::OnceLock;

/// Something that can be traded, by its English names.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub struct Subject {
    /// `ITEM`, `UNIQUE` or `GEM`.
    pub space: String,
    pub name: String,
    /// The base of a unique.
    #[serde(default)]
    pub base: Option<String>,
    /// The least level of a gem.
    #[serde(default)]
    pub level: Option<u32>,
}

impl Subject {
    pub fn of(item: &BaseType) -> Self {
        let base = item.unique.as_ref().map(|u| u.base.clone());
        Self { space: item.namespace.clone(), name: item.ref_name.clone(), base, level: None }
    }

    /// Reads a text such as `UNIQUE::Berek's Grip // Two-Stone Ring`.
    fn read(text: &str) -> Option<Self> {
        let (space, name) = text.split_once("::")?;
        let (name, base) = name.split_once(" // ").map_or((name, None), |(name, base)| (name, Some(base.to_owned())));
        Some(Self { space: space.into(), name: name.into(), base, level: None })
    }

    /// The same for equal subjects only.
    pub fn id(&self) -> String {
        let base = self.base.as_ref().map(|base| format!(" // {base}")).unwrap_or_default();
        let level = self.level.map(|level| format!(" @ {level}")).unwrap_or_default();
        format!("{}::{}{base}{level}", self.space, self.name)
    }

    fn data(&self, lang: &str) -> Option<&'static BaseType> {
        let found = by_language(lang).items_by_ref(&self.space, &self.name);
        let is_base = |item: &&&BaseType| item.unique.as_ref().map(|u| &u.base) == self.base.as_ref();
        found.iter().find(is_base).or(found.first()).copied()
    }

    pub fn exists(&self) -> bool {
        self.data("en").is_some()
    }

    /// Goods have a price on the exchange.
    pub fn is_goods(&self) -> bool {
        self.data("en").is_some_and(|item| item.trade_tag.is_some())
    }

    /// The name in a language, which is English when there is no other.
    pub fn local_name(&self, lang: &str) -> String {
        self.data(lang).map_or_else(|| self.name.clone(), |item| item.name.clone())
    }

    pub fn local_base(&self, lang: &str) -> Option<String> {
        let base = self.base.as_ref()?;
        let found = by_language(lang).items_by_ref("ITEM", base);
        Some(found.first().map_or_else(|| base.clone(), |item| item.name.clone()))
    }

    /// An item that has nothing but its name, to search with.
    pub fn item(&self, lang: &str) -> Option<Item> {
        let lang = by_language(lang).lang;
        let info = self.data(lang)?.clone();
        let own = info.craftable.as_ref().map(|c| c.category.clone());
        let base = info.unique.as_ref().and_then(|u| english().items_by_ref("ITEM", &u.base).first().copied());
        let category = own.or_else(|| base.and_then(|b| b.craftable.as_ref()).map(|c| c.category.clone()));
        let is_gear = category.as_deref().and_then(crate::item::trade_category).is_some();
        let rarity = match &info.unique {
            Some(_) => Some(Rarity::Unique),
            None => (is_gear && info.trade_tag.is_none() && self.space == "ITEM").then_some(Rarity::Normal),
        };
        Some(Item {
            rarity,
            category,
            name: info.name.clone(),
            base_type: self.local_base(lang),
            gem_level: self.level.filter(|_| self.space == "GEM"),
            map_tier: info.map.as_ref().and_then(|map| map.tier),
            info,
            lang,
            ..Item::default()
        })
    }
}

pub fn is_gem(subject: &Subject) -> bool {
    subject.space == "GEM" && subject.item("en").is_some_and(|item| item.in_category(GEM) || item.has_category("Active Skill Gem"))
}

/// How well a name fits what the user typed. Less is better.
pub(crate) fn rank(name: &str, wanted: &str) -> Option<u8> {
    let name = name.to_lowercase();
    if name == wanted {
        Some(0)
    } else if name.starts_with(wanted) {
        Some(1)
    } else if name.split(|c: char| !c.is_alphanumeric()).any(|word| !word.is_empty() && wanted.starts_with(word)) && name.contains(wanted) {
        Some(2)
    } else {
        // Also words in another order, such as `orb chaos`
        wanted.split_whitespace().all(|word| name.contains(word)).then_some(3)
    }
}

/// What has such a name in one of the languages, the best first.
pub fn search(text: &str, languages: &[&str], most: usize) -> Vec<Subject> {
    let wanted = text.trim().to_lowercase();
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(u8, usize, Subject)> = Vec::new();
    let mut seen = HashSet::new();
    let sources: Vec<_> = languages.iter().map(|lang| by_language(lang).items()).collect();
    for (at, item) in english().items().iter().enumerate().filter(|(_, i)| ["ITEM", "UNIQUE", "GEM"].contains(&i.namespace.as_str())) {
        // Every language has the same items in the same order
        let names = std::iter::once(&item.ref_name).chain(sources.iter().map(|items| &items[at].name));
        let Some(rank) = names.filter_map(|name| rank(name, &wanted)).min() else { continue };
        let subject = Subject::of(item);
        if can_be_traded(item) && seen.insert(subject.clone()) {
            // Goods first, since players look them up most, and then short names
            let kind = u8::from(item.trade_tag.is_none());
            found.push((rank * 2 + kind, item.ref_name.len(), subject));
        }
    }
    found.sort_by(|a, b| (a.0, a.1, &a.2.name).cmp(&(b.0, b.1, &b.2.name)));
    found.into_iter().map(|(.., subject)| subject).take(most).collect()
}

/// Leaves out what the trade site cannot find, such as items of quests.
fn can_be_traded(item: &BaseType) -> bool {
    let category = item.craftable.as_ref().map(|c| c.category.as_str());
    item.trade_tag.is_some() || item.unique.is_some() || category.is_some_and(|c| c == "Active Skill Gem" || crate::item::trade_category(c).is_some())
}

/// The uniques that an unidentified one can be.
pub fn candidates(item: &Item) -> Vec<Subject> {
    if item.rarity != Some(Rarity::Unique) || item.info.unique.is_some() {
        return Vec::new();
    }
    let is_on_base = |i: &&BaseType| i.unique.as_ref().is_some_and(|u| u.base == item.info.ref_name);
    let mut found: Vec<Subject> = english().items().iter().filter(is_on_base).map(Subject::of).collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found.dedup();
    found
}

/// Things that belong together, such as the keys to a boss and what that boss drops.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub sources: Vec<Subject>,
    pub drops: Vec<Subject>,
}

fn groups() -> &'static [Group] {
    static GROUPS: OnceLock<Vec<Group>> = OnceLock::new();
    GROUPS.get_or_init(|| {
        let raw: Vec<[Vec<String>; 2]> = serde_json::from_str(include_str!("../../../data/related.json")).expect("bundled related.json is valid");
        let read = |names: &Vec<String>| names.iter().filter_map(|name| Subject::read(name)).filter(Subject::exists).collect();
        raw.iter().map(|[sources, drops]| Group { sources: read(sources), drops: read(drops) }).collect()
    })
}

/// The group in which the item is a source, or else the first one in which it is a drop.
pub fn related(item: &Item) -> Option<Group> {
    if item.unidentified {
        return None;
    }
    let own = Subject { level: None, ..Subject::of(&item.info) };
    let find = |part: fn(&Group) -> &Vec<Subject>| groups().iter().find(|group| part(group).contains(&own));
    let group = find(|g| &g.sources).or_else(|| find(|g| &g.drops))?;
    (group.sources.len() + group.drops.len() > 1).then(|| group.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filters::stat_filters;
    use crate::trade::{query, Search};

    fn names(text: &str, lang: &str) -> Vec<String> {
        search(text, &[lang], 8).into_iter().map(|s| s.name).collect()
    }

    #[test]
    fn finds_names_in_two_languages() {
        assert_eq!(names("divine orb", "de")[0], "Divine Orb");
        assert_eq!(names("Göttliche Sphäre", "de")[0], "Divine Orb");
        assert_eq!(names("orb chaos", "en")[0], "Chaos Orb");
        assert_eq!(names("mageblood", "en"), ["Mageblood"]);
        assert!(names("", "en").is_empty());
        assert!(names("xyzzy", "en").is_empty());
        assert_eq!(search("a", &["de"], 5).len(), 5);
    }

    #[test]
    fn every_subject_can_be_searched_on_the_site() {
        let mut count = 0;
        for item in english().items().iter().filter(|i| can_be_traded(i)) {
            let subject = Subject::of(item);
            assert!(subject.exists() && !subject.local_name("de").is_empty(), "{subject:?}");
            for lang in ["en", "de"] {
                let item = subject.item(lang).unwrap();
                let filters = stat_filters(&item, 10.0, true);
                assert!(filters.iter().all(|f| f.not || !f.enabled), "{subject:?} {filters:?}");
                let query = &query(&item, &Search::for_item(&item), &filters)["query"];
                // Everything is searched by its English name
                let name = if subject.base.is_some() { &query["name"] } else { &query["type"] };
                assert_eq!(name, &subject.name.as_str(), "{subject:?}");
            }
            count += 1;
        }
        assert!(count > 3000, "{count}");
    }

    #[test]
    fn a_gem_keeps_its_level() {
        let gem = search("lightning arrow", &["en"], 1).remove(0);
        assert_eq!((gem.space.as_str(), is_gem(&gem)), ("GEM", true));
        let gem = Subject { level: Some(20), ..gem };
        let item = gem.item("de").unwrap();
        let body = query(&item, &Search::for_item(&item), &[]);
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["gem_level"]["min"], 20);
        assert!(gem.id().ends_with(" @ 20"));
    }

    #[test]
    fn lists_what_an_unidentified_unique_can_be() {
        let of = |base: &str| {
            let info = english().items_by_ref("ITEM", base)[0].clone();
            candidates(&Item { rarity: Some(Rarity::Unique), unidentified: true, info, ..Item::default() })
        };
        assert_eq!(of("Diamond").len(), 8);
        assert!(of("Two-Stone Ring").iter().any(|s| s.name == "Berek's Grip"));
        assert!(of("Divine Orb").is_empty());
        let identified = Subject { space: "UNIQUE".into(), name: "Berek's Grip".into(), base: Some("Two-Stone Ring".into()), level: None };
        assert!(candidates(&identified.item("en").unwrap()).is_empty());
    }

    #[test]
    fn knows_what_belongs_together() {
        let find = |space: &str, name: &str| related(&Item { info: english().items_by_ref(space, name)[0].clone(), ..Item::default() });
        let fragment = find("ITEM", "Primary Calamity Fragment").unwrap();
        assert_eq!((fragment.sources.len(), fragment.drops.len()), (3, 8));
        // Also from the drop to its source
        assert_eq!(find("UNIQUE", "Sacred Flame"), Some(fragment));
        assert_eq!(find("ITEM", "Iron Ring"), None);
        for group in groups() {
            assert!(!group.sources.is_empty());
            assert!(group.sources.iter().chain(&group.drops).all(|s| s.item("de").is_some()));
        }
    }
}
