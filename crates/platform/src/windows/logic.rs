//! The parts of the Windows side that need nothing from Windows, so their tests run everywhere.

// Outside of Windows only the tests use them
#![cfg_attr(not(windows), allow(dead_code))]

use crate::game_keys::used_keys;
use crate::vdf::Block;
use crate::Install;
use std::path::{Path, PathBuf};
use std::time::Instant;

const APP: &str = "2694490";
pub const TITLE: &str = "Path of Exile 2";

/// Windows' number for the key of a `Chord`.
pub fn virtual_key(key: &str) -> Option<u16> {
    Some(match key {
        "Space" => 0x20,
        "Tab" => 0x09,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "End" => 0x23,
        "Home" => 0x24,
        "Insert" => 0x2d,
        "Delete" => 0x2e,
        _ => match key.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
            Some(n @ 1..=24) => 0x6f + n,
            Some(_) => return None,
            // Letters and digits have the number of their character
            None => match key.as_bytes() {
                [c] if c.is_ascii_alphanumeric() => u16::from(c.to_ascii_uppercase()),
                _ => return None,
            },
        },
    })
}

/// Shift, Ctrl, Alt, the Windows keys and the locks, and the number Windows uses for no real key.
pub fn is_modifier(code: u16) -> bool {
    matches!(code, 0x10..=0x12 | 0x14 | 0x5b | 0x5c | 0x90 | 0xa0..=0xa5 | 0xff)
}

/// The flag of a raw mouse input for the wheel.
pub const WHEEL: u16 = 0x0400;

/// One step of a usual wheel.
const NOTCH: i32 = 120;

/// Adds up the small parts that fine wheels send, so that one notch counts once as on any other mouse.
#[derive(Debug, Default)]
pub struct Notches(i32);

impl Notches {
    /// Whether a notch is complete now, and whether it goes up.
    pub fn turn(&mut self, by: i32) -> Option<bool> {
        if self.0.signum() * by.signum() < 0 {
            self.0 = 0;
        }
        self.0 += by;
        if self.0.abs() < NOTCH {
            return None;
        }
        // A fast turn can send several at once, and it is still one input
        let is_up = self.0 > 0;
        self.0 %= NOTCH;
        Some(is_up)
    }
}

/// Whether the flags of a raw mouse input tell of a button or the wheel, and not only of a move.
pub fn is_click(flags: u16) -> bool {
    // The down flags of the five buttons, then both wheels
    flags & (0x0001 | 0x0004 | 0x0010 | 0x0040 | 0x0100 | 0x0400 | 0x0800) != 0
}

/// The part after the last folder of a Windows path.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// A folder window or a browser can have the title of the game, so the program must fit too. When Windows does not name
/// the program, the class of the game window has to.
pub fn is_game(title: &str, class: &str, program: Option<&str>) -> bool {
    title == TITLE
        && match program {
            Some(program) => file_name(program).to_ascii_lowercase().starts_with("pathofexile"),
            None => class == "POEWindowClass",
        }
}

/// Where a place in pixels is, from 0 to 1.
pub fn share(at: i32, size: i32) -> f64 {
    (f64::from(at) / f64::from(size.max(1))).clamp(0.0, 1.0)
}

/// Three bytes for each pixel from the four of a Windows bitmap.
pub fn rgb(bgrx: &[u8]) -> Vec<u8> {
    bgrx.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect()
}

/// The hotkey that Devisio let go of for the copy command while the user still held it. Until it is really up, its
/// repeats would look like new presses, and each one would copy again.
#[derive(Debug, Clone, Copy)]
pub struct Released {
    pub key: u16,
    /// When the keyboard has repeated a held key at the latest.
    pub repeats_by: Instant,
}

impl Released {
    /// Whether the key is up, in case Windows did not report its release: no repeat brought it down again.
    pub fn is_over(&self, now: Instant, is_down: bool) -> bool {
        now >= self.repeats_by && !is_down
    }
}

/// Whether an autostart entry is one that Devisio wrote: only its own program, quoted and without options.
pub fn is_own_entry(value: &str, program: &str) -> bool {
    let path = value.strip_prefix('"').and_then(|v| v.strip_suffix('"'));
    path.is_some_and(|path| !path.contains('"') && file_name(path).eq_ignore_ascii_case(program))
}

/// Windows programs write such files as UTF-8 or UTF-16, with or without a mark at the start.
pub fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        let units: Vec<u16> = rest.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
        return String::from_utf16_lossy(&units);
    }
    String::from_utf8_lossy(bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes)).into_owned()
}

fn read(path: PathBuf) -> Option<Block> {
    Some(Block::read(&String::from_utf8_lossy(&std::fs::read(path).ok()?)))
}

/// The folder of the game in one of the libraries of Steam.
pub fn steam_game(steam: &Path) -> Option<PathBuf> {
    let libraries = read(steam.join("steamapps/libraryfolders.vdf"));
    let listed = libraries.as_ref().and_then(|l| l.block(&["libraryfolders"])).into_iter().flat_map(Block::blocks);
    let mut folders: Vec<PathBuf> = listed.filter_map(|b| b.text("path")).map(PathBuf::from).collect();
    folders.push(steam.to_owned());
    folders.into_iter().find_map(|library| {
        let apps = library.join("steamapps");
        let manifest = read(apps.join(format!("appmanifest_{APP}.acf")))?;
        Some(apps.join("common").join(manifest.block(&["AppState"])?.text("installdir")?))
    })
}

/// The game in `folder`, with what its settings file says.
pub fn install(folder: PathBuf, settings: &str) -> Install {
    let setting = |key: &str| settings.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('=')).map(str::to_owned);
    let is_on = |key: &str| setting(key).as_deref() == Some("true");
    Install {
        folder,
        proton: None,
        launch_options: None,
        display: if settings.is_empty() {
            None
        } else if is_on("fullscreen") {
            Some("fullscreen")
        } else if is_on("borderless_windowed_fullscreen") {
            Some("borderless")
        } else {
            Some("windowed")
        },
        resolution: setting("resolution_width").zip(setting("resolution_height")).map(|(w, h)| format!("{w}×{h}")),
        language: setting("language"),
        used_keys: used_keys(settings),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Chord;
    use std::time::Duration;

    #[test]
    fn one_notch_of_any_wheel_counts_once() {
        let mut usual = Notches::default();
        assert_eq!([120, 120, -120].map(|by| usual.turn(by)), [Some(true), Some(true), Some(false)]);
        let mut fine = Notches::default();
        assert_eq!((0..8).filter_map(|_| fine.turn(30)).collect::<Vec<_>>(), [true, true]);
        // Back again before the notch was complete
        assert_eq!([90, -60, -60].map(|by| fine.turn(by)), [None, None, Some(false)]);
        assert_eq!(fine.turn(360), Some(true));
    }

    #[test]
    fn numbers_the_keys_of_chords() {
        let of = |text: &str| virtual_key(&text.parse::<Chord>().unwrap().key);
        for (text, number) in [("Ctrl+D", 0x44), ("Alt+5", 0x35), ("Ctrl+F", 0x46), ("F1", 0x70), ("F24", 0x87)] {
            assert_eq!(of(text), Some(number), "{text}");
        }
        for (text, number) in [("Ctrl+Space", 0x20), ("Home", 0x24), ("PageDown", 0x22), ("Delete", 0x2e)] {
            assert_eq!(of(text), Some(number), "{text}");
        }
        assert_eq!((virtual_key("F25"), virtual_key("Esc"), virtual_key("+")), (None, None, None));
    }

    #[test]
    fn tells_keys_and_clicks_apart() {
        assert!(is_modifier(0x11) && is_modifier(0xa4) && is_modifier(0x5b) && !is_modifier(0x44));
        // A move has no flag, and a release is no click
        assert!(is_click(0x0001) && is_click(0x0400) && !is_click(0) && !is_click(0x0002));
    }

    #[test]
    fn knows_the_game_window() {
        let program = Some(r"C:\Games\Path of Exile 2\PathOfExileSteam.exe");
        assert!(is_game("Path of Exile 2", "", program));
        assert!(is_game("Path of Exile 2", "POEWindowClass", None));
        assert!(!is_game("Path of Exile 2", "CabinetWClass", Some(r"C:\Windows\explorer.exe")));
        assert!(!is_game("Path of Exile 2 - Wiki", "", program));
        assert!(!is_game("Path of Exile 2", "CabinetWClass", None));
    }

    #[test]
    fn places_and_colors() {
        assert_eq!((share(960, 1920), share(-5, 1920), share(2000, 1920), share(3, 0)), (0.5, 0.0, 1.0, 1.0));
        assert_eq!(rgb(&[3, 2, 1, 0, 6, 5, 4, 255]), [1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn holds_back_repeats_of_a_released_key() {
        let now = Instant::now();
        let released = Released { key: 0x44, repeats_by: now + Duration::from_secs(1) };
        assert!(!released.is_over(now, false));
        assert!(!released.is_over(now + Duration::from_secs(2), true));
        assert!(released.is_over(now + Duration::from_secs(2), false));
    }

    #[test]
    fn leaves_the_autostart_of_others_alone() {
        assert!(is_own_entry("\"C:\\Program Files\\Devisio\\Devisio.exe\"", "devisio.exe"));
        for other in ["C:\\devisio.exe", "\"C:\\devisio.exe\" --hidden", "\"C:\\other.exe\"", "\""] {
            assert!(!is_own_entry(other, "devisio.exe"), "{other}");
        }
    }

    #[test]
    fn reads_the_settings_of_the_game() {
        let text = "[DISPLAY]\r\nresolution_width=2560\r\nresolution_height=1440\r\nfullscreen=true\r\n\
            [LANGUAGE]\r\nlanguage=de\r\n";
        let utf16: Vec<u8> = [0xff, 0xfe].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let utf8: Vec<u8> = [0xef, 0xbb, 0xbf].into_iter().chain(text.bytes()).collect();
        assert_eq!((decode(&utf16).as_str(), decode(&utf8).as_str(), decode(text.as_bytes()).as_str()), (text, text, text));
        let found = install("game".into(), text);
        assert_eq!((found.display, found.language.as_deref()), (Some("fullscreen"), Some("de")));
        assert_eq!(found.resolution.as_deref(), Some("2560×1440"));
        assert_eq!(install("game".into(), "").display, None);
    }

    #[test]
    fn finds_the_game_in_a_second_library() {
        let steam = std::env::temp_dir().join(format!("devisio-win-steam-{}", std::process::id()));
        let library = steam.join("games lib");
        let write = |path: PathBuf, text: String| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        assert_eq!(steam_game(&steam), None);
        // Steam on Windows writes each backslash twice
        let path = library.display().to_string().replace('\\', "\\\\");
        write(steam.join("steamapps/libraryfolders.vdf"), format!("\"libraryfolders\" {{ \"0\" {{ \"path\" \"{path}\" }} }}"));
        assert_eq!(steam_game(&steam), None);
        write(library.join("steamapps/appmanifest_2694490.acf"), "\"AppState\" { \"installdir\" \"Path of Exile 2\" }".into());
        let found = steam_game(&steam);
        std::fs::remove_dir_all(&steam).unwrap();
        assert_eq!(found, Some(library.join("steamapps/common/Path of Exile 2")));
    }
}
