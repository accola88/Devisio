//! Windows: talks to the desktop that the game runs on.
//!
//! The hotkeys belong to Devisio only while the game is in front, so every other program gets these keys. A price check
//! sends the game one Ctrl+C and reads the clipboard. Nothing is put into the game's process and its memory is not read.

#[cfg(windows)]
mod game;
#[cfg(windows)]
mod link;
mod logic;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod win32;

#[cfg(windows)]
pub use link::{start, Link};
#[cfg(windows)]
pub use system::{game_window, language, let_others_to_front, overlay, runtime_folder, set_autostart, system};
