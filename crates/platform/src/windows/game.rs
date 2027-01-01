//! The game window, and everything that happens while it exists.

use super::link::Command;
use super::logic::{file_name, is_modifier, virtual_key, Notches, Released};
use super::win32::{self, Helper, Input, Window};
use crate::typing::{is_over_stash, Key, Tap};
use crate::{Action, Chord, Copied, GameEvent, Touch, Typing, Watch};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// The game reads its keys once per frame, so a press must last longer than a frame.
const KEY_HOLD: Duration = Duration::from_millis(35);
const COPY_TIMEOUT: Duration = Duration::from_millis(700);
/// How long the link waits for messages before it looks again whether the game is in front.
const POLL: Duration = Duration::from_millis(30);
/// How often the link checks that the game window still exists.
const ALIVE_EVERY: Duration = Duration::from_secs(2);
/// The longest wait that Windows offers before a held key repeats is one second.
const FIRST_REPEAT: Duration = Duration::from_millis(1100);

pub enum End {
    GameClosed,
    Stopped,
}

pub struct Game {
    window: Window,
    /// Gets the raw input, and owns the clipboard while it has a text from here.
    helper: Helper,
    /// The hotkeys belong to Devisio now. Their places in the list are their ids.
    is_registered: bool,
    /// The hotkeys that were already reported as taken.
    taken: Vec<Action>,
    watching: Watch,
    /// Change the tab of the stash with Ctrl and the wheel.
    wheel: bool,
    /// Windows sends the raw input now.
    is_listening: bool,
    released: Option<Released>,
    notches: Notches,
}

impl Game {
    /// Returns the game, when it runs.
    pub fn find() -> Option<Self> {
        let window = win32::find_game()?;
        let Some(helper) = Helper::new() else {
            log::error!("cannot make a window for the link to the game: {}", std::io::Error::last_os_error());
            return None;
        };
        Some(Self {
            window,
            helper,
            is_registered: false,
            taken: Vec::new(),
            watching: Watch::Off,
            wheel: false,
            is_listening: false,
            released: None,
            notches: Notches::default(),
        })
    }

    pub fn describe(&self) -> String {
        match win32::program_of(self.window) {
            Some(program) => format!("Windows ({})", file_name(&program)),
            None => "Windows".into(),
        }
    }

    /// Handles hotkeys until the game closes or the owner of the link stops it.
    pub fn serve(
        &mut self,
        hotkeys: &mut Vec<(Action, Chord)>,
        wheel: &mut bool,
        commands: &Receiver<Command>,
        on_event: &dyn Fn(GameEvent),
    ) -> End {
        self.try_hotkeys(hotkeys, on_event);
        let mut checked = Instant::now();
        let end = loop {
            match commands.try_recv() {
                Ok(Command::Hotkeys(new)) => {
                    self.register(false, hotkeys, on_event);
                    *hotkeys = new;
                    self.taken.clear();
                    self.try_hotkeys(hotkeys, on_event);
                }
                Ok(Command::Picture) => {
                    let (_, size) = win32::cursor(self.window).unwrap_or_default();
                    let started = Instant::now();
                    let picture = win32::picture(self.window);
                    log::debug!("picture of the game: {picture:?} in {:?}", started.elapsed());
                    on_event(GameEvent::Picture { picture, size });
                }
                Ok(Command::Copy(text)) => {
                    if !win32::set_clipboard(&self.helper, &text) {
                        log::warn!("cannot put the text into the clipboard: {}", std::io::Error::last_os_error());
                    }
                }
                Ok(Command::Type(typing)) => {
                    let is_typed = self.type_text(&typing, hotkeys);
                    on_event(GameEvent::Typed(is_typed));
                }
                Ok(Command::Watch(what)) => self.watching = what,
                Ok(Command::Wheel(on)) => *wheel = on,
                Err(TryRecvError::Disconnected) => break End::Stopped,
                Err(TryRecvError::Empty) => {}
            }
            let in_front = self.is_in_front();
            self.register(in_front, hotkeys, on_event);
            if self.released.is_some_and(|r| r.is_over(Instant::now(), win32::is_down(r.key))) {
                self.released = None;
            }
            self.wheel = *wheel;
            self.listen(self.released.is_some() || (self.watching != Watch::Off || self.wheel) && in_front);
            win32::wait(POLL);
            self.messages(hotkeys, on_event);
            if checked.elapsed() > ALIVE_EVERY {
                checked = Instant::now();
                if !win32::exists(self.window) {
                    // The game may have replaced its window
                    match win32::find_game() {
                        Some(window) => self.window = window,
                        None => break End::GameClosed,
                    }
                }
            }
        };
        self.register(false, hotkeys, on_event);
        self.listen(false);
        end
    }

    fn is_in_front(&self) -> bool {
        win32::foreground() == self.window
    }

    fn messages(&mut self, hotkeys: &[(Action, Chord)], on_event: &dyn Fn(GameEvent)) {
        // Windows gives out a hotkey before the input that waits. The input goes first, while the user still holds the
        // modifiers that belong to it
        while let Some(input) = win32::next_message(win32::INPUT) {
            self.input(&input, hotkeys, on_event);
        }
        while let Some(message) = win32::next_message(0) {
            match message.message {
                win32::HOTKEY => self.pressed(message.wParam, hotkeys, on_event),
                win32::INPUT => self.input(&message, hotkeys, on_event),
                _ => win32::dispatch(&message),
            }
        }
    }

    /// A key or a mouse button went down or up. Which one stays here.
    fn input(&mut self, message: &win32::Message, hotkeys: &[(Action, Chord)], on_event: &dyn Fn(GameEvent)) {
        let input = win32::read_input(message);
        win32::dispatch(message);
        let place = || win32::cursor(self.window).unwrap_or_default();
        let touch = match input {
            // The user works with a window of Devisio, while the game keeps the keyboard
            Some(Input::Click | Input::Wheel { .. }) if !win32::is_under_cursor(self.window) => return,
            Some(Input::Key { code, is_down }) => {
                let is_released_one = self.released.is_some_and(|r| r.key == code);
                if is_released_one && !is_down {
                    self.released = None;
                }
                if !is_down || is_released_one || is_modifier(code) || is_hotkey(code, hotkeys) {
                    return;
                }
                if [win32::LEFT, win32::RIGHT].contains(&code) { Touch::Arrow } else { Touch::Key }
            }
            Some(Input::Wheel { turned }) => {
                let Some(is_up) = self.notches.turn(turned) else { return };
                let (at, size) = place();
                let with_ctrl = win32::is_down(win32::LEFT_CTRL) || win32::is_down(win32::RIGHT_CTRL);
                self.turn_page(is_up);
                Touch::Wheel { at, size, with_ctrl }
            }
            Some(Input::Click) => {
                let (at, size) = place();
                Touch::Click { at, size }
            }
            None => return,
        };
        let is_key = matches!(touch, Touch::Arrow | Touch::Key);
        let is_wanted = self.watching == Watch::All || self.watching == Watch::Mouse && !is_key;
        if is_wanted && self.is_in_front() {
            on_event(GameEvent::Touched(touch));
        }
    }

    /// Holds the hotkeys only while the game is in front, so that other programs get these keys otherwise.
    fn register(&mut self, wanted: bool, hotkeys: &[(Action, Chord)], on_event: &dyn Fn(GameEvent)) {
        if wanted == self.is_registered {
            return;
        }
        self.is_registered = wanted;
        for (id, (action, chord)) in hotkeys.iter().enumerate() {
            if !wanted {
                win32::unregister_hotkey(id);
                continue;
            }
            let Some(key) = virtual_key(&chord.key) else {
                log::warn!("the keyboard has no key for {chord}");
                continue;
            };
            if !win32::register_hotkey(id, chord, key) && !self.taken.contains(action) {
                log::debug!("hotkey {chord}: {}", std::io::Error::last_os_error());
                self.taken.push(*action);
                on_event(GameEvent::HotkeyTaken(*action));
            }
        }
    }

    /// Takes the hotkeys for a moment, so that a taken one shows at once and not only when the game is in front.
    fn try_hotkeys(&mut self, hotkeys: &[(Action, Chord)], on_event: &dyn Fn(GameEvent)) {
        self.register(true, hotkeys, on_event);
        self.register(false, hotkeys, on_event);
    }

    fn listen(&mut self, on: bool) {
        if on == self.is_listening {
            return;
        }
        if win32::listen(&self.helper, on) {
            self.is_listening = on;
        } else {
            log::warn!("Windows does not tell when the user goes on playing: {}", std::io::Error::last_os_error());
        }
    }

    fn pressed(&mut self, id: usize, hotkeys: &[(Action, Chord)], on_event: &dyn Fn(GameEvent)) {
        let Some((action, chord)) = hotkeys.get(id) else { return };
        // The game may have left the front since the last look
        if !self.is_in_front() {
            return;
        }
        let action = *action;
        match action {
            Action::PriceCheck | Action::MapCheck => {
                // A repeat of a key that is still held is no new press
                let Some(key) = virtual_key(&chord.key).filter(|_| self.released.is_none()) else { return };
                let (cursor, size) = win32::cursor(self.window).unwrap_or_default();
                let copied = self.copy_item(key);
                // Presses that came while the game was copying must not copy again
                while win32::next_message(win32::HOTKEY).is_some() {}
                on_event(match copied {
                    Some(text) => GameEvent::Item(Copied { action, text, cursor, size }),
                    None => GameEvent::NothingCopied,
                });
            }
            other => on_event(GameEvent::Pressed(other)),
        }
    }

    /// Presses Ctrl+C once in the game and returns the text it copies.
    fn copy_item(&mut self, hotkey: u16) -> Option<String> {
        // Before the keys are looked at, so that no release of the hotkey is missed
        self.listen(true);
        let holds_ctrl = win32::is_down(win32::LEFT_CTRL) || win32::is_down(win32::RIGHT_CTRL);
        let mut keys = Vec::new();
        // Ctrl goes down first, so that letting go of Alt alone does not open the menu of the window
        if !holds_ctrl {
            keys.push((win32::LEFT_CTRL, true));
        }
        // The user still holds the hotkey, and the game copies only for Ctrl+C without other keys. A hotkey does not fire
        // with the Windows key, and letting go of that one opens the Start menu
        if win32::is_down(hotkey) {
            self.released = Some(Released { key: hotkey, repeats_by: Instant::now() + FIRST_REPEAT });
        }
        let others = win32::SHIFT_AND_ALT.into_iter().chain([hotkey]);
        keys.extend(others.filter(|&key| win32::is_down(key)).map(|key| (key, false)));
        keys.push((win32::C, true));
        let before = win32::clipboard_change();
        if !win32::send_keys(self.window, &keys) {
            log::warn!("cannot send Ctrl+C: {}", std::io::Error::last_os_error());
        }
        std::thread::sleep(KEY_HOLD);
        let mut keys = vec![(win32::C, false)];
        if !holds_ctrl {
            keys.push((win32::LEFT_CTRL, false));
        }
        win32::send_keys(self.window, &keys);
        self.read_clipboard(before)
    }

    fn tap(&self, (key, with_ctrl): Tap) {
        let code = match key {
            Key::Enter => 0x0d,
            Key::Escape => 0x1b,
            Key::Home => 0x24,
            Key::Delete => 0x2e,
            Key::Up => 0x26,
            Key::Left => 0x25,
            Key::Right => 0x27,
            Key::A => u16::from(b'A'),
            Key::F => u16::from(b'F'),
            Key::V => u16::from(b'V'),
        };
        let ctrl = with_ctrl.then_some(win32::LEFT_CTRL);
        let down: Vec<_> = ctrl.into_iter().chain([code]).map(|key| (key, true)).collect();
        win32::send_keys(self.window, &down);
        std::thread::sleep(KEY_HOLD);
        let up: Vec<_> = [code].into_iter().chain(ctrl).map(|key| (key, false)).collect();
        win32::send_keys(self.window, &up);
    }

    /// Types a text into the game. False when the game is not in front or the clipboard did not take the text, and then
    /// nothing is sent.
    fn type_text(&mut self, typing: &Typing, hotkeys: &[(Action, Chord)]) -> bool {
        let Some(plan) = typing.plan().filter(|_| self.is_in_front()) else { return false };
        if !win32::set_clipboard(&self.helper, &plan.text) {
            return false;
        }
        let change = win32::clipboard_change();
        // A hotkey that is still held would repeat and write its letter into the chat
        let hotkey = hotkeys.iter().filter_map(|(_, chord)| virtual_key(&chord.key)).find(|&key| win32::is_down(key));
        if let Some(key) = hotkey {
            self.listen(true);
            self.released = Some(Released { key, repeats_by: Instant::now() + FIRST_REPEAT });
        }
        let held = win32::SHIFT_AND_ALT.into_iter().chain([win32::LEFT_CTRL, win32::RIGHT_CTRL]).filter(|&key| win32::is_down(key)).chain(hotkey);
        win32::send_keys(self.window, &held.map(|key| (key, false)).collect::<Vec<_>>());
        for tap in plan.paste {
            self.tap(tap);
        }
        // While the clipboard has a text from here, the game can only take it when this thread answers
        win32::answer_sent_messages();
        std::thread::sleep(KEY_HOLD);
        let is_typed = win32::clipboard_change() == change && self.is_in_front();
        if is_typed {
            plan.finish.into_iter().for_each(|tap| self.tap(tap));
        } else if self.is_in_front() {
            self.tap((Key::Escape, false));
        }
        is_typed
    }

    /// Changes the tab of the stash for one notch of the wheel while Ctrl is held.
    fn turn_page(&self, is_up: bool) {
        let holds_ctrl = win32::is_down(win32::LEFT_CTRL) || win32::is_down(win32::RIGHT_CTRL);
        if !self.wheel || !holds_ctrl || !self.is_in_front() {
            return;
        }
        let (at, size) = win32::cursor(self.window).unwrap_or_default();
        if !is_over_stash(at, size) {
            self.tap((if is_up { Key::Left } else { Key::Right }, false));
        }
    }

    /// Waits until the game changes the clipboard and reads its text.
    fn read_clipboard(&self, before: u32) -> Option<String> {
        let deadline = Instant::now() + COPY_TIMEOUT;
        while Instant::now() < deadline {
            // While the clipboard has a text from here, the game can only take it when this thread answers
            win32::answer_sent_messages();
            if win32::clipboard_change() != before {
                if let Some(text) = win32::clipboard_text(&self.helper) {
                    return Some(text);
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        None
    }
}

/// Whether a key that went down is one of Devisio's hotkeys.
fn is_hotkey(code: u16, hotkeys: &[(Action, Chord)]) -> bool {
    hotkeys.iter().any(|(_, chord)| {
        let modifiers = [(chord.ctrl, win32::CTRL), (chord.alt, win32::ALT), (chord.shift, win32::SHIFT)];
        virtual_key(&chord.key) == Some(code) && modifiers.iter().all(|&(on, key)| on == win32::is_down(key))
    })
}
