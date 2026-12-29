//! A guide in steps, such as the way through the campaign. The log of the game tells which area the player enters, and
//! with that the guide follows along. Users can write their own guides in the same format.

use crate::session::is_safe;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

/// More than any guide needs, so that a wrong file cannot stop the program.
const MOST_STEPS: usize = 2000;
const LONGEST: usize = 1000;
/// In each list of a step.
const MOST_LINES: usize = 50;

/// A text in both languages of the interface, or the same one for both.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Words {
    One(String),
    Both { de: String, en: String },
}

impl Default for Words {
    fn default() -> Self {
        Self::One(String::new())
    }
}

impl Words {
    pub fn get(&self, language: &str) -> &str {
        match self {
            Self::One(text) => text,
            Self::Both { de, .. } if language == "de" => de,
            Self::Both { en, .. } => en,
        }
    }

    fn longest(&self) -> usize {
        match self {
            Self::One(text) => text.len(),
            Self::Both { de, en } => de.len().max(en.len()),
        }
    }
}

/// What a boss does, and what the player does then.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Move {
    pub sign: Words,
    pub answer: Words,
}

/// What the damage of a boss is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Damage {
    Physical,
    Fire,
    Cold,
    Lightning,
    Chaos,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// Names the step for the progress. Without one it is its number.
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub act: u32,
    /// The id of the area as in the log of the game, such as `G1_1`. Empty for none.
    #[serde(default)]
    pub area: String,
    /// Who waits there alone. The fights in this area are counted under the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub boss: Option<Words>,
    /// The name of a boss without an area of its own, whose fights nobody can count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<Words>,
    /// The name of the place.
    #[serde(default)]
    pub place: Words,
    pub text: Words,
    /// The most frequent first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub damage: Vec<Damage>,
    /// How to get there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub way: Vec<Words>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moves: Vec<Move>,
    /// What can drop.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loot: Vec<Words>,
    /// What the character keeps for good.
    #[serde(default)]
    pub reward: Option<Words>,
    /// The way goes on without it.
    #[serde(default)]
    pub optional: bool,
}

impl Step {
    /// All its texts.
    fn words(&self) -> impl Iterator<Item = &Words> {
        let moves = self.moves.iter().flat_map(|m| [&m.sign, &m.answer]);
        [&self.place, &self.text].into_iter().chain(&self.reward).chain(&self.boss).chain(&self.title).chain(&self.way).chain(&self.loot).chain(moves)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Guide {
    pub name: Words,
    /// Such as the version of the game it was written for.
    #[serde(default)]
    pub about: Words,
    pub steps: Vec<Step>,
}

#[derive(Debug, thiserror::Error)]
pub enum GuideError {
    #[error("{0}")]
    Format(#[from] serde_json::Error),
    #[error("no steps")]
    Empty,
    #[error("too long")]
    TooLong,
    #[error("two steps have the id {0}")]
    Twice(String),
}

/// What the player did, by the name of the guide.
pub type AllProgress = BTreeMap<String, Progress>;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub done: BTreeSet<String>,
    pub visited: BTreeSet<String>,
}

const OWN: &str = include_str!("../../../data/campaign.json");
const BOSSES: &str = include_str!("../../../data/bosses.json");

/// The guide that comes with Devisio.
pub fn campaign() -> &'static Guide {
    static GUIDE: LazyLock<Guide> = LazyLock::new(|| Guide::read(OWN).expect("the data is checked by the tests"));
    &GUIDE
}

/// The guides that come with Devisio, by their name in the settings. Files of the user end with `.json`, so no name is one.
pub fn built_in(name: &str) -> Option<&'static Guide> {
    static GUIDE: LazyLock<Guide> = LazyLock::new(|| Guide::read(BOSSES).expect("the data is checked by the tests"));
    match name {
        "" => Some(campaign()),
        "bosses" => Some(&GUIDE),
        _ => None,
    }
}

impl Guide {
    /// A collection without a way through it, such as the bosses. There, nothing counts as optional.
    pub fn is_collection(&self) -> bool {
        self.steps.iter().all(|s| s.optional)
    }

    pub fn read(text: &str) -> Result<Self, GuideError> {
        let mut guide: Self = serde_json::from_str(text)?;
        if guide.steps.is_empty() {
            return Err(GuideError::Empty);
        }
        let is_long = |s: &Step| s.id.len() > LONGEST || s.area.len() > LONGEST || s.words().any(|words| words.longest() > LONGEST)
            || [s.way.len(), s.moves.len(), s.loot.len()].iter().any(|count| *count > MOST_LINES);
        if guide.steps.len() > MOST_STEPS || guide.steps.iter().any(is_long) || guide.name.longest() > LONGEST || guide.about.longest() > LONGEST {
            return Err(GuideError::TooLong);
        }
        let mut known = BTreeSet::new();
        for (number, step) in guide.steps.iter_mut().enumerate() {
            if step.id.is_empty() {
                step.id = (number + 1).to_string();
            }
            if !known.insert(step.id.clone()) {
                return Err(GuideError::Twice(step.id.clone()));
            }
        }
        Ok(guide)
    }

    /// What to do now: the open steps of this area as long as they belong together, or else the next one of the way.
    pub fn now(&self, progress: &Progress, area: &str, with_optional: bool) -> Vec<&Step> {
        let is_open = |s: &Step| !progress.done.contains(&s.id) && (with_optional || !s.optional);
        let first = self.steps.iter().position(|s| !area.is_empty() && s.area == area && is_open(s)).filter(|at| {
            // Players go to town all the time, so its step only counts once they have been everywhere before it
            !is_safe(area) || self.steps[..*at].iter().all(|s| s.optional || !is_open(s) || progress.visited.contains(&s.area))
        });
        if let Some(first) = first {
            let together = self.steps[first..].iter().take_while(|s| s.area == area || s.optional);
            return together.filter(|s| s.area == area && is_open(s)).collect();
        }
        let open = || self.steps.iter().filter(|s| is_open(s));
        open().find(|s| !s.optional).or_else(|| open().next()).into_iter().collect()
    }
}

impl Progress {
    /// The player enters an area. In a new one that belongs to the guide, the steps of the areas before it are done, except
    /// those that one can leave out. Whoever goes another way keeps the steps of areas they were not in.
    pub fn enter(&mut self, guide: &Guide, area: &str) -> bool {
        let Some(at) = guide.steps.iter().position(|s| s.area == area && !self.done.contains(&s.id)) else { return false };
        if !self.visited.insert(area.to_owned()) {
            return false;
        }
        let before = guide.steps[..at].iter().filter(|s| !s.optional && s.area != area && (s.area.is_empty() || self.visited.contains(&s.area)));
        let ids: Vec<String> = before.map(|s| s.id.clone()).collect();
        self.done.extend(ids);
        true
    }

    /// Everything before a step is done, for players who start in the middle.
    pub fn up_to(&mut self, guide: &Guide, id: &str) {
        let Some(at) = guide.steps.iter().position(|s| s.id == id) else { return };
        self.done.extend(guide.steps[..at].iter().map(|s| s.id.clone()));
        self.visited.extend(guide.steps[..at].iter().map(|s| s.area.clone()).filter(|a| !a.is_empty()));
    }

    pub fn set(&mut self, id: &str, is_done: bool) {
        if is_done {
            self.done.insert(id.to_owned());
        } else {
            self.done.remove(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guide() -> Guide {
        Guide::read(r#"{"name":"Test","steps":[
            {"id":"a","area":"G1_1","text":"one"},
            {"id":"b","area":"G1_town","text":{"de":"zwei","en":"two"}},
            {"id":"c","area":"G1_2","text":"three"},
            {"id":"d","area":"G1_2","text":"extra","reward":"+10","optional":true},
            {"id":"e","area":"G1_3","text":"other way"},
            {"id":"f","area":"G1_4","text":"four"}]}"#).unwrap()
    }

    #[test]
    fn the_example_in_the_docs_works() {
        let docs = include_str!("../../../docs/GUIDES.md");
        let guide = Guide::read(docs.split("```json").nth(1).unwrap().split("```").next().unwrap()).unwrap();
        assert_eq!((guide.steps.len(), guide.steps[1].id.as_str(), guide.steps[1].optional), (2, "2", true));
    }

    #[test]
    fn follows_the_player() {
        let (guide, mut at) = (guide(), Progress::default());
        let next = |at: &Progress, area: &str| guide.now(at, area, true).iter().map(|s| s.id.as_str()).collect::<String>();
        assert_eq!(next(&at, ""), "a");
        assert!(at.enter(&guide, "G1_1"));
        assert_eq!(next(&at, "G1_1"), "a");
        at.enter(&guide, "G1_town");
        assert_eq!(next(&at, "G1_town"), "b");
        at.enter(&guide, "G1_2");
        assert_eq!(next(&at, "G1_2"), "cd");
        // Back in town to sell something, the step in the area is still open
        assert!(!at.enter(&guide, "G1_town"));
        assert_eq!(next(&at, "G1_town"), "c");
        // Another way than that of the guide
        at.enter(&guide, "G1_4");
        assert_eq!(next(&at, "G1_4"), "f");
        at.set("f", true);
        // The area without a reward stays open, and in the end what one can leave out
        assert_eq!(next(&at, "G1_4"), "e");
        at.set("e", true);
        assert_eq!((next(&at, ""), guide.now(&at, "", false).len()), ("d".into(), 0));
        at.set("e", false);
        at.set("f", false);
        assert_eq!(next(&at, "G1_4"), "f");
        assert!(!at.enter(&guide, "HideoutShoreline"));
    }

    #[test]
    fn knows_when_the_town_matters() {
        let (guide, mut at) = (campaign(), Progress::default());
        let mut go = |area: &str| {
            at.enter(guide, area);
            guide.now(&at, area, true).iter().map(|s| s.id.as_str()).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(go("G1_1"), "G1_1-1 G1_1-2");
        // The first time in town, its step still waits for three areas
        assert_eq!(go("G1_town"), "G1_2-1");
        assert_eq!(go("G1_2"), "G1_2-1 G1_2-2");
        assert_eq!(go("G1_4"), "G1_4-1");
        assert_eq!(go("G1_town"), "G1_4-1");
        assert_eq!(go("G1_5"), "G1_5-1");
        assert_eq!(go("G1_town"), "G1_town-1");
        assert_eq!(go("G1_5"), "G1_5-1");
        assert_eq!(go("G1_4"), "G1_4-2");
        assert_eq!(go("G1_6"), "G1_6-1");
        assert_eq!(go("G1_town"), "G1_6-1");
    }

    #[test]
    fn starts_in_the_middle() {
        let (guide, mut at) = (guide(), Progress::default());
        at.up_to(&guide, "e");
        assert_eq!(guide.now(&at, "", true)[0].id, "e");
        assert_eq!(guide.steps[1].text.get("de"), "zwei");
        assert_eq!(guide.steps[0].text.get("de"), "one");
    }

    #[test]
    fn the_boss_guide_shows_the_fight_in_its_arena() {
        let guide = built_in("bosses").unwrap();
        assert!(guide.is_collection() && !campaign().is_collection());
        for step in &guide.steps {
            assert!(step.words().all(|words| matches!(words, Words::Both { de, en } if !de.is_empty() && !en.is_empty())), "{step:?}");
            assert!(step.boss.is_some() != step.title.is_some() && (step.boss.is_none() || !step.area.is_empty()), "{step:?}");
            assert!(!step.damage.is_empty() && !step.way.is_empty() && !step.moves.is_empty() && !step.loot.is_empty(), "{step:?}");
        }
        let mut at = Progress::default();
        assert!(at.enter(guide, "MapUberBoss_Monolith") && at.done.is_empty());
        assert_eq!(guide.now(&at, "MapUberBoss_Monolith", true).iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["ash"]);
    }

    #[test]
    fn refuses_wrong_files() {
        let error = |text: &str| Guide::read(text).unwrap_err().to_string();
        assert_eq!(error(r#"{"name":"x","steps":[]}"#), "no steps");
        assert_eq!(error(r#"{"name":"x","steps":[{"id":"1","text":"a"},{"id":"1","text":"b"}]}"#), "two steps have the id 1");
        assert_eq!(error(&format!(r#"{{"name":"x","steps":[{{"text":"{}"}}]}}"#, "a".repeat(1001))), "too long");
        assert!(error("7").contains("invalid type"));
        assert_eq!(Guide::read(r#"{"name":"x","steps":[{"text":"a"},{"text":"b"}]}"#).unwrap().steps[1].id, "2");
    }

    #[test]
    fn the_own_guide_is_complete() {
        let guide = campaign();
        for step in &guide.steps {
            assert!(step.words().all(|words| matches!(words, Words::Both { de, en } if !de.is_empty() && !en.is_empty())), "{step:?}");
            assert!((1..=9).contains(&step.act) && step.area.starts_with('G'), "{step:?}");
        }
        assert!(guide.steps.windows(2).all(|w| w[0].act <= w[1].act));
    }
}
