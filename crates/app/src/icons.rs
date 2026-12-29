//! The pictures of the currencies that prices are told in. They belong to Grinding Gear Games, so Devisio does not bring them
//! along but loads each once from the picture server of the game and keeps it in the cache folder.

use crate::update::get;
use devisio_core::data::english;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The names of the trade site for what sellers ask for.
const KINDS: &[&str] = &["exalted", "divine", "chaos", "annul", "vaal", "regal", "alch", "aug", "transmute", "mirror"];
const SERVER: &str = "https://web.poecdn.com/gen/image/";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
/// They have some 10 KB.
const LARGEST: u64 = 200 << 10;
const PATIENCE: Duration = Duration::from_secs(15);

fn address(kind: &str) -> Option<&'static str> {
    let base = english().goods().find(|base| base.trade_tag.as_deref() == Some(kind))?;
    Some(base.icon.as_str()).filter(|icon| icon.starts_with(SERVER))
}

/// Whether the network failed stands beside the message.
fn load(kind: &str, place: &Path) -> Result<(), (String, bool)> {
    let failed = |e: &dyn std::fmt::Display| (e.to_string(), false);
    let url = address(kind).ok_or_else(|| failed(&"no address"))?;
    let mut answer = get(url, PATIENCE).map_err(|e| (e.to_string(), true))?;
    if answer.status().as_u16() != 200 {
        return Err(failed(&format!("status {}", answer.status())));
    }
    let picture = answer.body_mut().with_config().limit(LARGEST).read_to_vec().map_err(|e| failed(&e))?;
    if !picture.starts_with(PNG) {
        return Err(failed(&"not a picture"));
    }
    // Never a half one under the final name
    let part = place.with_extension("part");
    std::fs::write(&part, picture).and_then(|()| std::fs::rename(&part, place)).map_err(|e| failed(&e))
}

/// The files with the pictures by the kind of currency, and whether all are there. Asks the server only for missing ones.
pub fn files(cache: &Path) -> (BTreeMap<&'static str, PathBuf>, bool) {
    let folder = cache.join("icons");
    if let Err(e) = std::fs::create_dir_all(&folder) {
        log::warn!("no folder for the pictures of currencies: {e}");
    }
    let mut found = BTreeMap::new();
    for kind in KINDS {
        let place = folder.join(format!("{kind}.png"));
        if !place.is_file() {
            if let Err((e, is_offline)) = load(kind, &place) {
                log::warn!("no picture of the currency {kind}: {e}");
                // Without a network the others fail too
                if is_offline {
                    break;
                }
                continue;
            }
        }
        found.insert(*kind, place);
    }
    let is_complete = found.len() == KINDS.len();
    (found, is_complete)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_where_the_picture_of_each_currency_is() {
        for kind in KINDS {
            assert!(address(kind).is_some(), "{kind}");
        }
    }
}
