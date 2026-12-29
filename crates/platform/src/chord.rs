//! A hotkey such as `Ctrl+D`.

use std::fmt;
use std::str::FromStr;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// An upper case letter, a digit, `F1` to `F24` or a name such as `Space`.
    pub key: String,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ChordError {
    #[error("the hotkey needs a key besides Ctrl, Alt and Shift")]
    NoKey,
    #[error("unknown key: {0}")]
    UnknownKey(String),
    #[error("a single letter or digit needs Ctrl or Alt, or it could not be typed in the game any more")]
    NeedsModifier,
    #[error("the game uses Ctrl+C itself")]
    CopyKey,
}

const NAMED: &[&str] = &["Space", "Tab", "Home", "End", "Insert", "Delete", "PageUp", "PageDown"];

impl FromStr for Chord {
    type Err = ChordError;

    fn from_str(text: &str) -> Result<Self, ChordError> {
        let mut chord = Chord { ctrl: false, alt: false, shift: false, key: String::new() };
        for part in text.split('+').map(str::trim).filter(|p| !p.is_empty()) {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "strg" => chord.ctrl = true,
                "alt" => chord.alt = true,
                "shift" | "umschalt" => chord.shift = true,
                lower => {
                    let upper = lower.to_ascii_uppercase();
                    let is_letter = upper.len() == 1 && upper.as_bytes()[0].is_ascii_alphanumeric();
                    let is_function = upper.strip_prefix('F').and_then(|n| n.parse().ok()).is_some_and(|n: u8| (1..=24).contains(&n));
                    let named = NAMED.iter().find(|n| n.eq_ignore_ascii_case(lower));
                    chord.key = match named {
                        Some(name) => (*name).to_owned(),
                        None if is_letter || is_function => upper,
                        None => return Err(ChordError::UnknownKey(part.to_owned())),
                    };
                }
            }
        }
        if chord.key.is_empty() {
            return Err(ChordError::NoKey);
        }
        if (chord.key.len() == 1 || chord.key == "Space") && !chord.ctrl && !chord.alt {
            return Err(ChordError::NeedsModifier);
        }
        if chord.key == "C" && chord.ctrl && !chord.alt && !chord.shift {
            return Err(ChordError::CopyKey);
        }
        Ok(chord)
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for (on, name) in [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+")] {
            if on {
                f.write_str(name)?;
            }
        }
        f.write_str(&self.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_chords() {
        assert_eq!("strg + d".parse::<Chord>().unwrap().to_string(), "Ctrl+D");
        assert_eq!("shift+alt+pageup".parse::<Chord>().unwrap().to_string(), "Alt+Shift+PageUp");
        assert_eq!("F5".parse::<Chord>().unwrap().to_string(), "F5");
    }

    #[test]
    fn rejects_chords_that_break_the_game() {
        assert_eq!("D".parse::<Chord>(), Err(ChordError::NeedsModifier));
        assert_eq!("Ctrl+C".parse::<Chord>(), Err(ChordError::CopyKey));
        assert_eq!("Ctrl".parse::<Chord>(), Err(ChordError::NoKey));
        assert_eq!("Ctrl+F25".parse::<Chord>(), Err(ChordError::UnknownKey("F25".into())));
    }
}
