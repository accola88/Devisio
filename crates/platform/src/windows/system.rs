//! Finds out where the game is, and starts Devisio with Windows.

use super::logic::{decode, install, is_own_entry, steam_game};
use super::win32;
use crate::{Install, Overlay, System};
use std::path::{Path, PathBuf};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const ENTRY: &str = "Devisio";

pub fn system() -> System {
    // `session` names what puts the screen together, as Wayland or X11 do on Linux
    System { desktop: "Windows".into(), session: "DWM", overlay: overlay(), game: game(), gamescope: None }
}

/// A normal window, which Windows can keep above a game that is not in exclusive fullscreen.
pub fn overlay() -> Overlay {
    Overlay::Window
}

/// The window of the game, or null.
pub fn game_window() -> *mut std::ffi::c_void {
    win32::find_game().unwrap_or(std::ptr::null_mut())
}

/// Lets the running Devisio come to the front. Only the process that the user just started may allow that.
pub fn let_others_to_front() {
    win32::let_others_to_front();
}

/// The language of the user, such as `de_DE`.
pub fn language() -> Option<String> {
    Some(win32::language()?.replace('-', "_"))
}

/// Where all processes of Devisio meet. Other users cannot get into it.
pub fn runtime_folder() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Devisio\runtime");
    std::fs::create_dir_all(&folder).ok()?;
    Some(folder)
}

/// Starts Devisio with Windows, or no longer does. An entry that another program or the user wrote stays.
pub fn set_autostart(on: bool) -> std::io::Result<()> {
    let program = std::env::current_exe()?;
    let name = program.file_name().and_then(|n| n.to_str()).ok_or(std::io::ErrorKind::NotFound)?;
    let old = win32::user_setting(RUN, ENTRY)?;
    if old.as_ref().is_some_and(|value| !is_own_entry(value, name)) {
        return Ok(());
    }
    if !on {
        return if old.is_some() { win32::remove_user_setting(RUN, ENTRY) } else { Ok(()) };
    }
    let value = format!("\"{}\"", program.display());
    if old.as_ref() == Some(&value) {
        return Ok(());
    }
    win32::set_user_setting(RUN, ENTRY, &value)
}

/// The running game is the surest sign, then the library of Steam, then the client from the official site.
fn game() -> Option<Install> {
    let folder = running().or_else(|| steam_game(&steam()?)).or_else(standalone)?;
    let settings = win32::documents().map(|d| d.join(r"My Games\Path of Exile 2\poe2_production_Config.ini"));
    let settings = settings.and_then(|file| std::fs::read(file).ok()).map(|bytes| decode(&bytes)).unwrap_or_default();
    Some(install(folder, &settings))
}

fn running() -> Option<PathBuf> {
    let program = win32::program_of(win32::find_game()?)?;
    Path::new(&program).parent().map(Path::to_owned)
}

fn steam() -> Option<PathBuf> {
    let set = win32::user_setting(r"Software\Valve\Steam", "SteamPath").ok().flatten().map(PathBuf::from);
    set.or_else(|| Some(PathBuf::from(std::env::var_os("ProgramFiles(x86)")?).join("Steam")))
}

fn standalone() -> Option<PathBuf> {
    let set = win32::user_setting(r"Software\GrindingGearGames\Path of Exile 2", "InstallLocation");
    let set = set.ok().flatten().map(PathBuf::from);
    let usual = ["ProgramFiles(x86)", "ProgramFiles"].into_iter().filter_map(|name| {
        Some(PathBuf::from(std::env::var_os(name)?).join(r"Grinding Gear Games\Path of Exile 2"))
    });
    set.into_iter().chain(usual).find(|folder| folder.join("PathOfExile.exe").exists())
}
