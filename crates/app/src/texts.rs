//! The texts of the interface, one file for each language. English is complete, and stands in for what another one lacks.

macro_rules! texts {
    ($($lang:literal),*) => {
        #[cfg(test)]
        const LANGUAGES: &[&str] = &[$($lang),*];

        /// The texts of a language as the JSON of its file. Empty for one that Devisio does not have.
        pub fn of(lang: &str) -> &'static str {
            match lang {
                $($lang => include_str!(concat!("../texts/", $lang, ".json")),)*
                _ => "{}",
            }
        }
    };
}

texts!("en", "de", "fr", "es", "pt", "ru", "ja", "ko", "cmn-Hant");

#[cfg(test)]
mod tests {
    use super::*;
    use regex::Regex;
    use std::collections::{BTreeMap, BTreeSet};

    fn read(lang: &str) -> BTreeMap<String, String> {
        serde_json::from_str(of(lang)).unwrap_or_else(|e| panic!("{lang}: {e}"))
    }

    /// The parts that a translation must keep: places for values, and signs that lay out a text.
    fn parts(text: &str) -> Vec<String> {
        let mut parts: Vec<String> = Regex::new(r"%\d|\n").unwrap().find_iter(text).map(|m| m.as_str().to_owned()).collect();
        parts.sort();
        parts
    }

    #[test]
    fn has_every_text_in_every_language() {
        let english = read("en");
        for lang in LANGUAGES {
            let own = read(lang);
            assert_eq!(own.keys().collect::<Vec<_>>(), english.keys().collect::<Vec<_>>(), "{lang}");
            for (key, text) in &own {
                assert!(!text.trim().is_empty(), "{lang} {key}");
                assert_eq!(parts(text), parts(&english[key]), "{lang} {key}: {text}");
            }
            let same = own.iter().filter(|(key, text)| text.len() > 25 && **text == english[*key]).count();
            assert!(*lang == "en" || same < 5, "{lang} has {same} long texts in English");
        }
        assert_eq!(LANGUAGES.iter().copied().collect::<BTreeSet<_>>(), devisio_core::data::languages().collect());
        assert_eq!(of("tlh"), "{}");
    }

    #[test]
    fn has_every_text_that_the_interface_asks_for() {
        let (english, mut used) = (read("en"), 0);
        let asked = Regex::new(r#"Texts\.t\("(\w+)"[,)]"#).unwrap();
        for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/qml")).unwrap() {
            let path = file.unwrap().path();
            let Ok(code) = std::fs::read_to_string(&path) else { continue };
            for key in asked.captures_iter(&code) {
                assert!(english.contains_key(&key[1]), "{} asks for {}", path.display(), &key[1]);
                used += 1;
            }
        }
        assert!(used > 300, "only {used}");
    }
}
