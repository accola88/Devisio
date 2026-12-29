//! Finds out where the game is, how it starts, and what the desktop can do.

use crate::game_keys::used_keys;
use super::vdf::Block;
use crate::{Gamescope, Install, Overlay, System};
use std::path::{Path, PathBuf};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry::{Event, WlRegistry};
use wayland_client::{Connection, Dispatch, QueueHandle};

const APP: &str = "2694490";

pub fn system() -> System {
    let is_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|d| !d.is_empty());
    // For example `ubuntu:GNOME`, where the last one is the desktop itself
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let game = home().and_then(|home| install(&home));
    let options = || Gamescope::read(game.as_ref()?.launch_options.as_deref()?.split_whitespace());
    System {
        gamescope: super::gamescope::running().or_else(options),
        desktop: desktop.rsplit(':').next().unwrap_or_default().to_owned(),
        session: if is_wayland { "Wayland" } else { "X11" },
        overlay: overlay(),
        game,
    }
}

/// The best way to draw over the game here. `DEVISIO_OVERLAY` set to `layer`, `x11` or `window` overrides it.
pub fn overlay() -> Overlay {
    match std::env::var("DEVISIO_OVERLAY").as_deref() {
        Ok("layer") => return Overlay::Layer,
        Ok("x11") => return Overlay::X11,
        Ok("window") => return Overlay::Window,
        _ => {}
    }
    if has_layer_shell() {
        Overlay::Layer
    } else if std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty()) {
        Overlay::X11
    } else {
        Overlay::Window
    }
}

struct Globals;

impl Dispatch<WlRegistry, GlobalListContents> for Globals {
    fn event(_: &mut Self, _: &WlRegistry, _: Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}

/// Asks the compositor itself, since a name of a desktop says little about its version and settings.
fn has_layer_shell() -> bool {
    let Ok(connection) = Connection::connect_to_env() else { return false };
    let Ok((globals, _queue)) = registry_queue_init::<Globals>(&connection) else { return false };
    globals.contents().with_list(|list| list.iter().any(|g| g.interface == "zwlr_layer_shell_v1"))
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn read(path: &Path) -> Option<Block> {
    Some(Block::read(&String::from_utf8_lossy(&std::fs::read(path).ok()?)))
}

/// Looks through the libraries of every Steam: the normal one, the Flatpak and the Snap.
fn install(home: &Path) -> Option<Install> {
    let places = [
        ".local/share/Steam",
        ".steam/steam",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
        "snap/steam/common/.local/share/Steam",
    ];
    places.iter().map(|place| home.join(place)).find_map(|steam| install_in(&steam))
}

fn install_in(steam: &Path) -> Option<Install> {
    let libraries = read(&steam.join("steamapps/libraryfolders.vdf"))?;
    let folders = libraries.block(&["libraryfolders"])?.blocks().filter_map(|b| b.text("path")).map(PathBuf::from);
    let (apps, name) = folders.chain([steam.to_owned()]).find_map(|library| {
        let apps = library.join("steamapps");
        let manifest = read(&apps.join(format!("appmanifest_{APP}.acf")))?;
        let name = manifest.block(&["AppState"])?.text("installdir")?.to_owned();
        Some((apps, name))
    })?;
    let settings = apps.join(format!(
        "compatdata/{APP}/pfx/drive_c/users/steamuser/Documents/My Games/Path of Exile 2/poe2_production_Config.ini"
    ));
    let settings = std::fs::read(settings).map(|s| String::from_utf8_lossy(&s).into_owned()).unwrap_or_default();
    let setting = |key: &str| settings.lines().find_map(|l| l.trim().strip_prefix(key)?.strip_prefix('=')).map(str::to_owned);
    let is_on = |key: &str| setting(key).as_deref() == Some("true");
    Some(Install {
        folder: apps.join("common").join(name),
        proton: proton(steam),
        launch_options: launch_options(steam),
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
        used_keys: used_keys(&settings),
    })
}

fn proton(steam: &Path) -> Option<String> {
    let config = read(&steam.join("config/config.vdf"))?;
    let tools = config.block(&["InstallConfigStore", "Software", "Valve", "Steam", "CompatToolMapping"])?;
    // Entry 0 is the default for all games
    [APP, "0"].iter().filter_map(|app| tools.block(&[app])?.text("name")).find(|n| !n.is_empty()).map(str::to_owned)
}

/// The launch options of the account that was used last.
fn launch_options(steam: &Path) -> Option<String> {
    let accounts = std::fs::read_dir(steam.join("userdata")).ok()?;
    let mut files: Vec<PathBuf> = accounts.flatten().map(|a| a.path().join("config/localconfig.vdf")).filter(|f| f.exists()).collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.metadata().and_then(|m| m.modified()).ok()));
    files.iter().find_map(|file| {
        let config = read(file)?;
        let app = config.block(&["UserLocalConfigStore", "Software", "Valve", "Steam", "apps", APP])?;
        app.text("LaunchOptions").filter(|o| !o.is_empty()).map(str::to_owned)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_game_in_a_second_library() {
        let home = std::env::temp_dir().join(format!("devisio-steam-{}", std::process::id()));
        let steam = home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam");
        let library = home.join("games lib");
        let prefix = library.join("steamapps/compatdata/2694490/pfx/drive_c/users/steamuser/Documents/My Games/Path of Exile 2");
        let write = |path: PathBuf, text: String| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        assert!(install(&home).is_none());
        write(
            steam.join("steamapps/libraryfolders.vdf"),
            format!("\"libraryfolders\" {{ \"0\" {{ \"path\" \"/gone\" }} \"1\" {{ \"path\" \"{}\" }} }}", library.display()),
        );
        assert!(install(&home).is_none());
        write(library.join("steamapps/appmanifest_2694490.acf"), "\"AppState\" { \"installdir\" \"Path of Exile 2\" }".into());
        write(prefix.join("poe2_production_Config.ini"), "[DISPLAY]\r\nresolution_width=1920\r\nresolution_height=1080\r\nfullscreen=false\r\nborderless_windowed_fullscreen=true\r\n[LANGUAGE]\r\nlanguage=de\r\n".into());
        write(
            steam.join("userdata/1/config/localconfig.vdf"),
            "\"UserLocalConfigStore\" { \"Software\" { \"Valve\" { \"Steam\" { \"Apps\" { \"2694490\" { \"LaunchOptions\" \"gamescope -f -- %command%\" } } } } } }".into(),
        );
        let found = install(&home).unwrap();
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(found.folder, library.join("steamapps/common/Path of Exile 2"));
        assert_eq!((found.display, found.resolution.as_deref(), found.language.as_deref()), (Some("borderless"), Some("1920×1080"), Some("de")));
        assert_eq!((found.launch_options.as_deref(), found.proton), (Some("gamescope -f -- %command%"), None));
    }
}
