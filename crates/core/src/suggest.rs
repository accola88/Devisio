//! Texts that most players find useful, for the list of the user.

use crate::config::{SearchText, TextKind};
use crate::data::by_language;

/// The searches are in the language of the game. After the stash search of Kalandra.
pub fn texts(lang: &str) -> Vec<SearchText> {
    let strings = &by_language(lang).strings;
    // The game takes words with a space between them as one only in quotes
    let quoted = |text: String| if text.contains(char::is_whitespace) { format!("\"{text}\"") } else { text };
    let searches = [
        strings.get("RARITY_CURRENCY").to_owned(),
        format!("{}{}", strings.get("RARITY"), strings.get("RARITY_NORMAL")),
        strings.get("WAYSTONE_TIER").to_owned(),
        strings.get("TRIAL_COUNT").to_owned(),
        strings.get("CORRUPTED").to_owned(),
    ];
    let commands = [("/hideout", TextKind::Chat), ("/exit", TextKind::Chat), ("@last thanks", TextKind::Chat), ("/invite @last", TextKind::Chat)];
    let search = |text: String| SearchText { text: quoted(text.trim().to_owned()), ..SearchText::default() };
    let command = |(text, kind): (&str, TextKind)| SearchText { text: text.trim().into(), kind, ..SearchText::default() };
    commands.into_iter().map(command).chain(searches.into_iter().map(search)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggests_texts_in_every_language() {
        for lang in crate::data::languages() {
            let all = texts(lang);
            assert!(all.iter().all(|t| t.text.chars().count() > 0 && t.text != "\"\""), "{lang}: {all:?}");
        }
        let german: Vec<String> = texts("de").into_iter().map(|t| t.text).collect();
        assert_eq!(german[..2], ["/hideout", "/exit"]);
        assert!(german.contains(&"\"Seltenheit: Normal\"".to_owned()) && german.contains(&"Verderbt".to_owned()));
    }
}
