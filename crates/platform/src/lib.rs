//! The link to the running game: hotkeys, item copies and the place of the cursor.
//!
//! Each hotkey press sends the game at most one copy command or one text of the user. Nothing here reads the game's memory or plays for the user.

mod chord;
mod game_keys;
mod log_file;
pub mod program;
mod typing;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(target_os = "linux", windows, test))]
mod vdf;
// The tests of its pure parts run everywhere
#[cfg(any(windows, test))]
mod windows;

pub use chord::{Chord, ChordError};
pub use log_file::{follow, Follower};
pub use typing::Typing;

/// What a hotkey does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    PriceCheck,
    /// Copies the item as well, to tell how dangerous a waystone is.
    MapCheck,
    ToggleOverlay,
    Overview,
    /// Shows the prices of what the game shows, such as a stash tab, or hides them.
    Prices,
    /// Shows or hides the picture the user chose.
    Picture,
    /// Starts or stops the stopwatch.
    Stopwatch,
    ResetStopwatch,
    /// Opens the texts for the search fields of the game.
    Texts,
    /// Ticks the next step of the guide.
    GuideStep,
    Widgets,
    /// Shows or hides the widget with this number.
    OneWidget(u8),
    /// Types the text with this number into the game.
    Type(u8),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Copied {
    /// The hotkey that asked for it.
    pub action: Action,
    pub text: String,
    /// Where the cursor was over the game, from 0 to 1 on each axis.
    pub cursor: (f64, f64),
    /// The size of the game window in its own pixels.
    pub size: (u16, u16),
}

/// What the game shows, three bytes for each pixel.
#[derive(Clone, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Picture({}x{})", self.width, self.height)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum GameEvent {
    /// The game window was found. The text says how it is connected.
    Connected { link: String },
    Lost,
    /// The user pressed the price check hotkey, and the game copied this text.
    Item(Copied),
    /// The price check hotkey was pressed, but the game copied nothing.
    NothingCopied,
    /// Another hotkey was pressed. The game got nothing from it.
    Pressed(Action),
    /// The answer to `Link::take_picture`, and the size of the game window. Without a picture there was no way to take one.
    Picture { picture: Option<Picture>, size: (u16, u16) },
    /// The user went on playing, as far as `Link::watch` asks for it.
    Touched(Touch),
    /// The answer to `Link::type_text`: whether the game took the text.
    Typed(bool),
    /// Another program in the same session already uses this hotkey.
    HotkeyTaken(Action),
}

/// What the user did in the game. The places are parts of the width and height of the game.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Touch {
    Click { at: (f64, f64), size: (u16, u16) },
    Wheel { at: (f64, f64), size: (u16, u16), with_ctrl: bool },
    /// The left or right arrow key, which changes the tab of the stash.
    Arrow,
    /// Which other key it was stays unknown.
    Key,
}

/// What `GameEvent::Touched` tells of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Watch {
    #[default]
    Off,
    /// The mouse only.
    Mouse,
    All,
}

/// How the price window can lie over the game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    /// The layer shell of Wayland: KDE Plasma, Hyprland, Sway and others.
    Layer,
    /// A window that the window manager leaves alone, for X11 sessions and, through Xwayland, for GNOME.
    X11,
    /// Only a normal window, which cannot lie over a game in fullscreen.
    Window,
}

/// What Devisio found out about the computer by itself.
#[derive(Debug, Clone)]
pub struct System {
    pub desktop: String,
    pub session: &'static str,
    pub overlay: Overlay,
    pub game: Option<Install>,
    /// From the running program, or else from the launch options in Steam.
    pub gamescope: Option<Gamescope>,
}

/// The options of gamescope that change where the picture of the game is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gamescope {
    pub output: Option<(u32, u32)>,
    /// The resolution the game gets.
    pub game: Option<(u32, u32)>,
    /// `fullscreen`, `borderless` or `windowed`.
    pub mode: &'static str,
    pub scaler: Option<String>,
    pub filter: Option<String>,
}

impl Default for Gamescope {
    fn default() -> Self {
        Self { output: None, game: None, mode: "windowed", scaler: None, filter: None }
    }
}

/// The game in the library of Steam.
#[derive(Debug, Clone)]
pub struct Install {
    pub folder: std::path::PathBuf,
    pub proton: Option<String>,
    pub launch_options: Option<String>,
    /// `fullscreen`, `borderless` or `windowed`.
    pub display: Option<&'static str>,
    pub resolution: Option<String>,
    pub language: Option<String>,
    /// The keys the game uses, such as `Ctrl+Q`, each with the name of its action in the settings of the game.
    pub used_keys: Vec<(String, String)>,
}

#[cfg(target_os = "linux")]
pub use linux::{overlay, runtime_folder, set_autostart, system};

/// Starts a thread that looks for the game, keeps the link to it and calls `on_event` for everything that happens.
#[cfg(target_os = "linux")]
pub fn start(hotkeys: Vec<(Action, Chord)>, on_event: impl Fn(GameEvent) + Send + 'static) -> Link {
    linux::start(hotkeys, on_event)
}

#[cfg(target_os = "linux")]
pub use linux::Link;

#[cfg(windows)]
pub use windows::{game_window, language, let_others_to_front, overlay, runtime_folder, set_autostart, start, system, Link};
