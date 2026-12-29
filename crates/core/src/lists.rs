//! The item and stat lists of the trade site. They cover what a game patch added after the bundled data was made.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct TradeLists {
    items: HashSet<String>,
    /// The trade ids of each English stat text, by modifier type.
    stats: HashMap<String, BTreeMap<String, Vec<String>>>,
}

#[derive(Deserialize)]
struct Answer<T> {
    result: Vec<Group<T>>,
}

#[derive(Deserialize)]
struct Group<T> {
    #[serde(default)]
    id: String,
    entries: Vec<T>,
}

#[derive(Deserialize)]
struct ItemEntry {
    r#type: Option<String>,
    text: Option<String>,
}

#[derive(Deserialize)]
struct StatEntry {
    id: String,
    text: String,
}

impl TradeLists {
    /// Reads the answers of `/api/trade2/data/items` and `/api/trade2/data/stats`.
    pub fn read(items: &str, stats: &str) -> serde_json::Result<Self> {
        let items: Answer<ItemEntry> = serde_json::from_str(items)?;
        let stats: Answer<StatEntry> = serde_json::from_str(stats)?;
        let mut out = Self::default();
        for entry in items.result.into_iter().flat_map(|g| g.entries) {
            out.items.extend(entry.r#type.into_iter().chain(entry.text));
        }
        for group in stats.result {
            for entry in group.entries {
                out.stats.entry(entry.text).or_default().entry(group.id.clone()).or_default().push(entry.id);
            }
        }
        Ok(out)
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty() || self.stats.is_empty()
    }

    pub fn has_item(&self, name: &str) -> bool {
        self.items.contains(name)
    }

    pub fn stat_ids(&self, text: &str) -> Option<&BTreeMap<String, Vec<String>>> {
        self.stats.get(text)
    }
}
