//! Linux: talks to the X server that the game runs on.
//!
//! PoE 2 runs through Proton as an X11 program, in the X server of gamescope or in that of the desktop. The link checks
//! every X server of the user for the game window, so it does not depend on how gamescope was started, and the desktop
//! can neither take the hotkey nor get the copy command by mistake.

mod gamescope;
mod picture;
mod sandbox;
mod servers;
mod system;
mod x11;

pub use sandbox::runtime_folder;
pub use system::{overlay, system};

use crate::{vdf, Action, Chord, GameEvent, Typing, Watch};
use rustix::event::{eventfd, EventfdFlags};
use std::os::fd::OwnedFd;
use std::os::unix::fs::MetadataExt;
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

/// Starts Devisio with the desktop, or no longer does. An entry that another program or the user wrote stays.
pub fn set_autostart(on: bool) -> std::io::Result<()> {
    const MARK: &str = "X-Devisio-Autostart=true";
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).ok_or(std::io::ErrorKind::NotFound)?;
    let sandbox = sandbox::id();
    // In a Flatpak the usual name leads to its own folder, where the desktop does not look
    let config = std::env::var_os(if sandbox.is_some() { "HOST_XDG_CONFIG_HOME" } else { "XDG_CONFIG_HOME" });
    let folder = config.map_or_else(|| home.join(".config"), std::path::PathBuf::from).join("autostart");
    let file = folder.join("devisio.desktop");
    let old = std::fs::read_to_string(&file).ok();
    if old.as_ref().is_some_and(|text| !text.contains(MARK)) {
        return Ok(());
    }
    if !on {
        return if old.is_some() { std::fs::remove_file(file) } else { Ok(()) };
    }
    let quoted = |text: String| format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%"));
    let (program, icon) = match sandbox {
        Some(id) => (format!("flatpak run {id}"), id),
        None => (quoted(std::env::current_exe()?.display().to_string()), "devisio".to_owned()),
    };
    let text = format!("[Desktop Entry]\nType=Application\nName=Devisio\nIcon={icon}\nExec={program}\n{MARK}\n");
    if old.as_ref() == Some(&text) {
        return Ok(());
    }
    std::fs::create_dir_all(folder)?;
    std::fs::write(file, text)
}

const LOOK_EVERY: Duration = Duration::from_secs(2);

pub(crate) enum Command {
    Hotkeys(Vec<(Action, Chord)>),
    Picture,
    Copy(String),
    Type(Typing),
    Watch(Watch),
    Wheel(bool),
}

/// Changes the running link. The link ends when this is dropped.
pub struct Link {
    // Goes first, so that the thread finds it closed when the bell rings for the last time
    commands: Sender<Command>,
    bell: Bell,
}

/// Wakes the thread of the link, which sleeps until something happens.
struct Bell(Arc<OwnedFd>);

impl Bell {
    fn ring(&self) {
        let _ = rustix::io::write(&self.0, &1u64.to_ne_bytes());
    }
}

impl Drop for Bell {
    fn drop(&mut self) {
        self.ring();
    }
}

impl Link {
    fn send(&self, command: Command) {
        let _ = self.commands.send(command);
        self.bell.ring();
    }

    pub fn set_hotkeys(&self, hotkeys: Vec<(Action, Chord)>) {
        self.send(Command::Hotkeys(hotkeys));
    }

    /// Tells with `GameEvent::Touched` when the user goes on playing. Prices that lie on something in the game need it,
    /// since the game does not tell when that is gone.
    pub fn watch(&self, what: Watch) {
        self.send(Command::Watch(what));
    }

    /// Takes one picture of the game. The rules of Grinding Gear Games allow one for each key press, so nothing but the
    /// hotkey may lead here.
    /// `GameEvent::Picture` brings it.
    pub fn take_picture(&self) {
        self.send(Command::Picture);
    }

    /// Puts a text into the clipboard of the game, where the user can paste it. Without a game nothing happens.
    pub fn copy(&self, text: String) {
        self.send(Command::Copy(text));
    }

    /// Types a text into the chat or the search field of the game, for a key or a click of the user. `GameEvent::Typed`
    /// tells whether it worked.
    pub fn type_text(&self, typing: Typing) {
        self.send(Command::Type(typing));
    }

    /// Changes the tab of the stash with Ctrl and the wheel, also beside the stash. Each notch presses one arrow key.
    pub fn set_wheel(&self, on: bool) {
        self.send(Command::Wheel(on));
    }
}

pub fn start(hotkeys: Vec<(Action, Chord)>, on_event: impl Fn(GameEvent) + Send + 'static) -> Link {
    let (commands, receiver) = channel();
    let bell = Arc::new(eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK).expect("the system has room for one more file"));
    let heard = bell.clone();
    std::thread::Builder::new()
        .name("game-link".into())
        .spawn(move || run(hotkeys, receiver, &heard, &on_event))
        .expect("the system can start a thread");
    Link { commands, bell: Bell(bell) }
}

fn run(mut hotkeys: Vec<(Action, Chord)>, commands: Receiver<Command>, bell: &OwnedFd, on_event: &dyn Fn(GameEvent)) {
    let mut wheel = false;
    let mut servers = servers::Servers::default();
    loop {
        if let Some(mut game) = displays(&mut servers).iter().find_map(|d| x11::Game::find(d)) {
            on_event(GameEvent::Connected { link: game.describe() });
            match game.serve(&mut hotkeys, &mut wheel, &commands, bell, on_event) {
                x11::End::Stopped => return,
                x11::End::GameClosed => on_event(GameEvent::Lost),
            }
        }
        std::thread::sleep(LOOK_EVERY);
        loop {
            match commands.try_recv() {
                Ok(Command::Hotkeys(new)) => hotkeys = new,
                Ok(Command::Wheel(on)) => wheel = on,
                Ok(Command::Type(_)) => on_event(GameEvent::Typed(false)),
                Ok(Command::Picture | Command::Copy(_) | Command::Watch(_)) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
    }
}

/// Every X server of the system that answers, the newest first, since gamescope starts its own after the desktop's.
/// `DEVISIO_DISPLAY` limits the search to one, which the tests use.
fn displays(servers: &mut servers::Servers) -> Vec<String> {
    if let Ok(only) = std::env::var("DEVISIO_DISPLAY") {
        return vec![only];
    }
    let own = std::fs::metadata("/proc/self").map(|m| m.uid()).unwrap_or(0);
    let number = |entry: std::fs::DirEntry| {
        // Everyone can put a socket there, and a false server could pretend to be the game
        let is_trusted = entry.metadata().is_ok_and(|m| m.uid() == own || m.uid() == 0);
        entry.file_name().to_str()?.strip_prefix('X')?.parse().ok().filter(|_| is_trusted)
    };
    let mut numbers: Vec<u32> =
        std::fs::read_dir("/tmp/.X11-unix").map(|dir| dir.flatten().filter_map(number).collect()).unwrap_or_default();
    if sandbox::id().is_some() {
        numbers.extend(sandbox::displays());
    }
    numbers.sort_unstable_by(|a, b| b.cmp(a));
    numbers.dedup();
    numbers.into_iter().filter(|&n| servers.answers(n)).map(|n| format!(":{n}")).collect()
}
