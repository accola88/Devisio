//! `devisio run -- <game>` in the launch options of Steam: Devisio starts and ends with the game.

use crate::instance;
use std::process::Command;
use std::time::Duration;

/// Names the process Devisio ends with.
const WITH: &str = "DEVISIO_WITH";

/// Starts Devisio when it does not run yet, then the game, and returns the exit code of the game.
pub fn run(game: &[String]) -> i32 {
    let game = if game.first().is_some_and(|a| a == "--") { &game[1..] } else { game };
    let Some((program, args)) = game.split_first() else {
        eprintln!("Usage: devisio run -- %command%");
        return 2;
    };
    let is_own = !instance::is_running() && start();
    let status = Command::new(program).args(args).status();
    if is_own {
        instance::send("quit");
    }
    match status {
        Ok(status) => {
            #[cfg(unix)]
            let signal = std::os::unix::process::ExitStatusExt::signal(&status);
            #[cfg(not(unix))]
            let signal = None;
            status.code().unwrap_or_else(|| 128 + signal.unwrap_or(0))
        }
        Err(e) => {
            eprintln!("cannot start {program}: {e}");
            127
        }
    }
}

/// The game must start even when Devisio cannot.
fn start() -> bool {
    let Ok(own) = std::env::current_exe() else { return false };
    let mut command = Command::new(own);
    command.env(WITH, std::process::id().to_string());
    // Steam adds its own libraries and its overlay, which are for games
    command.env_remove("LD_PRELOAD");
    match std::env::var_os("SYSTEM_LD_LIBRARY_PATH").filter(|p| !p.is_empty()) {
        Some(path) => command.env("LD_LIBRARY_PATH", path),
        None => command.env_remove("LD_LIBRARY_PATH"),
    };
    // Behind `gamescope --` the displays are those of gamescope, where only the game should be
    if std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some() {
        let out = devisio_platform::program::run(Command::new("systemctl").args(["--user", "show-environment"]), Vec::new(), Duration::from_secs(3));
        let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        command.env_remove("GAMESCOPE_WAYLAND_DISPLAY").envs(displays(&text));
    }
    match command.spawn() {
        Ok(_) => true,
        Err(e) => {
            eprintln!("cannot start Devisio: {e}");
            false
        }
    }
}

/// The displays of the desktop in the environment of its services.
fn displays(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|line| line.split_once('=')).filter(|(name, _)| ["WAYLAND_DISPLAY", "DISPLAY"].contains(name))
}

/// Calls `on_end` when the game Devisio was started with is gone, also when Steam ended all of it at once. Until then
/// Steam would show the game as running.
pub fn watch(on_end: impl Fn() + Send + 'static) {
    let Ok(id) = std::env::var(WITH) else { return };
    if !cfg!(target_os = "linux") {
        return;
    }
    let process = std::path::Path::new("/proc").join(id);
    let wait = move || {
        while process.exists() {
            std::thread::sleep(Duration::from_secs(3));
        }
        on_end();
    };
    std::thread::Builder::new().name("game".into()).spawn(wait).expect("the system can start a thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_displays_of_the_desktop() {
        let text = "HOME=/home/me\nWAYLAND_DISPLAY=wayland-0\nDISPLAY=:1\nLESSOPEN=$'a=b'\n";
        assert_eq!(displays(text).collect::<Vec<_>>(), [("WAYLAND_DISPLAY", "wayland-0"), ("DISPLAY", ":1")]);
    }
}
