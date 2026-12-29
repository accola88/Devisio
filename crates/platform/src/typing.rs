//! What Devisio types into the game for a hotkey: a chat message, or a text in the search field of the stash.
//!
//! One key press leads to one action in the game, as Grinding Gear Games wants it. The text goes through the clipboard,
//! and the key that sends it follows only when the game took the text. Otherwise the game would send what was in the
//! clipboard before to everybody in the chat.

/// The text goes into the answer to the last whisper, or its name behind the text.
const LAST: &str = "@last";
/// With these the chat of the game drops the channel it had before.
const CHANNELS: [char; 6] = ['#', '%', '@', '$', '&', '/'];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typing {
    Chat { text: String, send: bool },
    /// Into the search field of the stash, the shop or the passive tree, whichever is open.
    Search { text: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Key {
    Enter,
    Escape,
    Home,
    Delete,
    Up,
    Left,
    Right,
    A,
    F,
    V,
}

/// A key, and whether Ctrl is held with it.
pub(crate) type Tap = (Key, bool);

pub(crate) struct Plan {
    pub text: String,
    /// Opens the field and pastes the text.
    pub paste: Vec<Tap>,
    /// Only when the game took the text.
    pub finish: Vec<Tap>,
}

impl Typing {
    /// `None` for a text that says nothing.
    pub(crate) fn plan(&self) -> Option<Plan> {
        let (Typing::Chat { text, .. } | Typing::Search { text }) = self;
        // A second line would be a second message
        let line = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
        let paste = (Key::V, true);
        let (text, open, finish) = match self {
            Typing::Search { .. } => (line, vec![(Key::F, true)], vec![(Key::Enter, false)]),
            Typing::Chat { send, .. } => {
                let answer = line.strip_prefix(LAST).filter(|rest| rest.is_empty() || rest.starts_with(' '));
                let (text, open) = if let Some(rest) = answer {
                    (rest.trim_start().to_owned(), vec![(Key::Enter, true)])
                } else if let Some(front) = line.strip_suffix(LAST) {
                    // The game writes `@Name `. Without the first character the name is left behind the text
                    let open = vec![(Key::Enter, true), (Key::Home, false), (Key::Home, false), (Key::Delete, false)];
                    (front.to_owned(), open)
                } else if line.starts_with(CHANNELS) {
                    (line, vec![(Key::Enter, false)])
                } else {
                    (line, vec![(Key::Enter, false), (Key::A, true)])
                };
                // The last four bring back the channel that the chat had before
                let send_it = [Key::Enter, Key::Enter, Key::Up, Key::Up, Key::Escape].map(|key| (key, false));
                // Someone who only wants the text there goes on typing right behind a name
                let text = if !send && text.starts_with('@') && !text.contains(' ') { text + " " } else { text };
                (text, open, if *send { send_it.to_vec() } else { Vec::new() })
            }
        };
        (!text.trim().is_empty()).then(|| Plan { text, paste: open.into_iter().chain([paste]).collect(), finish })
    }
}

/// Whether the game turns the pages of the stash itself for Ctrl and the wheel there. `at` are parts of the width and height.
pub(crate) fn is_over_stash((x, y): (f64, f64), (width, height): (u16, u16)) -> bool {
    let wide = 0.616 * f64::from(height) / f64::from(width.max(1));
    x < wide && (154.0 / 1600.0..1192.0 / 1600.0).contains(&y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(text: &str, send: bool) -> Plan {
        Typing::Chat { text: text.into(), send }.plan().unwrap()
    }

    #[test]
    fn sends_one_message() {
        let hideout = plan("/hideout", true);
        assert_eq!((hideout.text.as_str(), hideout.paste.as_slice()), ("/hideout", &[(Key::Enter, false), (Key::V, true)][..]));
        // The first one sends, the second opens the empty chat again
        assert_eq!(hideout.finish.iter().map(|(key, _)| *key).collect::<Vec<_>>(), [Key::Enter, Key::Enter, Key::Up, Key::Up, Key::Escape]);
        assert_eq!(plan("one\n/two\r\n\n three", true).text, "one /two three");
        assert!(plan("hello", true).paste.contains(&(Key::A, true)));
        assert!(plan("hello", false).finish.is_empty());
        assert!(Typing::Chat { text: " \n ".into(), send: true }.plan().is_none());
    }

    #[test]
    fn answers_the_last_whisper() {
        let thanks = plan("@last thank you", true);
        assert_eq!((thanks.text.as_str(), thanks.paste[0]), ("thank you", (Key::Enter, true)));
        let invite = plan("/invite @last", true);
        assert_eq!((invite.text.as_str(), invite.paste.len()), ("/invite ", 5));
        assert_eq!(plan("@lastone hello", true).text, "@lastone hello");
        assert!(Typing::Chat { text: "@last".into(), send: true }.plan().is_none());
        assert_eq!(plan("@Somebody", false).text, "@Somebody ");
    }

    #[test]
    fn searches_in_the_stash() {
        let search = Typing::Search { text: "\"Waystone Tier\"".into() }.plan().unwrap();
        assert_eq!((search.paste.as_slice(), search.finish.as_slice()), (&[(Key::F, true), (Key::V, true)][..], &[(Key::Enter, false)][..]));
    }

    #[test]
    fn leaves_the_wheel_over_the_stash_to_the_game() {
        let size = (3840, 2160);
        assert!(is_over_stash((0.2, 0.5), size) && !is_over_stash((0.5, 0.5), size));
        assert!(!is_over_stash((0.2, 0.05), size) && !is_over_stash((0.2, 0.9), size));
    }
}
