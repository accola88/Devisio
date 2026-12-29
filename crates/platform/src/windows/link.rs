//! The thread that looks for the game and keeps the link to it.

use super::game::{End, Game};
use super::win32;
use crate::{Action, Chord, GameEvent, Typing, Watch};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::time::Duration;

const LOOK_EVERY: Duration = Duration::from_secs(2);

pub(super) enum Command {
    Hotkeys(Vec<(Action, Chord)>),
    Picture,
    Copy(String),
    Type(Typing),
    Watch(Watch),
    Wheel(bool),
}

/// Changes the running link. The link ends when this is dropped.
pub struct Link {
    commands: Sender<Command>,
}

impl Link {
    pub fn set_hotkeys(&self, hotkeys: Vec<(Action, Chord)>) {
        let _ = self.commands.send(Command::Hotkeys(hotkeys));
    }

    /// Tells with `GameEvent::Touched` when the user goes on playing. Prices that lie on something in the game need it,
    /// since the game does not tell when that is gone.
    pub fn watch(&self, what: Watch) {
        let _ = self.commands.send(Command::Watch(what));
    }

    /// Takes one picture of the game. The rules of Grinding Gear Games allow one for each key press, so nothing but the
    /// hotkey may lead here. `GameEvent::Picture` brings it.
    pub fn take_picture(&self) {
        let _ = self.commands.send(Command::Picture);
    }

    /// Puts a text into the clipboard, where the user can paste it into the game. Without a game nothing happens.
    pub fn copy(&self, text: String) {
        let _ = self.commands.send(Command::Copy(text));
    }

    /// Types a text into the chat or the search field of the game, for a key or a click of the user. `GameEvent::Typed`
    /// tells whether it worked.
    pub fn type_text(&self, typing: Typing) {
        let _ = self.commands.send(Command::Type(typing));
    }

    /// Changes the tab of the stash with Ctrl and the wheel, also beside the stash. Each notch presses one arrow key.
    pub fn set_wheel(&self, on: bool) {
        let _ = self.commands.send(Command::Wheel(on));
    }
}

/// Starts a thread that looks for the game, keeps the link to it and calls `on_event` for everything that happens.
pub fn start(hotkeys: Vec<(Action, Chord)>, on_event: impl Fn(GameEvent) + Send + 'static) -> Link {
    let (commands, receiver) = channel();
    std::thread::Builder::new()
        .name("game-link".into())
        .spawn(move || run(hotkeys, receiver, &on_event))
        .expect("the system can start a thread");
    Link { commands }
}

fn run(mut hotkeys: Vec<(Action, Chord)>, commands: Receiver<Command>, on_event: &dyn Fn(GameEvent)) {
    // Without this, a scaled display gives wrong places and a blurred picture
    win32::use_real_pixels();
    let mut wheel = false;
    loop {
        if let Some(mut game) = Game::find() {
            on_event(GameEvent::Connected { link: game.describe() });
            match game.serve(&mut hotkeys, &mut wheel, &commands, on_event) {
                End::Stopped => return,
                End::GameClosed => on_event(GameEvent::Lost),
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
