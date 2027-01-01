//! The game window on one X server.

use super::{picture, Command};
use crate::typing::{is_over_stash, Key, Tap};
use crate::{Action, Chord, Copied, GameEvent, Touch, Typing, Watch};
use std::cell::Cell;
use std::os::fd::OwnedFd;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};
use x11rb::connection::{Connection, RequestConnection};
use x11rb::errors::{ConnectionError, ReplyError};
use x11rb::protocol::xfixes::{self, ConnectionExt as _, SelectionEventMask};
use x11rb::protocol::xinput::{self, ConnectionExt as _, Device, XIEventMask};
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const STEAM_CLASS: &str = "steam_app_2694490";
const TITLE: &str = "Path of Exile 2";
/// The game reads its keys once per frame, so a press must last longer than a frame.
const KEY_HOLD: Duration = Duration::from_millis(35);
const COPY_TIMEOUT: Duration = Duration::from_millis(700);
/// How long to wait until Proton or the game asks for the text to paste.
const PASTE_TIMEOUT: Duration = Duration::from_millis(400);
/// Proton asks for each kind of content on its own. After this long without a question it has all.
const QUIET: Duration = Duration::from_millis(60);
/// How often the link looks at the held keys while a hotkey is down, or always where the X server does not tell about
/// presses. Shorter than any real key press.
const POLL: Duration = Duration::from_millis(30);
/// The wait before the second look that confirms the first.
const CONFIRM: Duration = Duration::from_millis(8);
/// How often the link checks that the game window still exists.
const ALIVE_EVERY: Duration = Duration::from_secs(2);

x11rb::atom_manager! {
    pub Atoms: AtomsCookie { CLIPBOARD, TARGETS, UTF8_STRING, _NET_WM_NAME, DEVISIO_CLIP, GAMESCOPE_XWAYLAND_SERVER_ID, }
}

pub enum End {
    GameClosed,
    Stopped,
}

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error(transparent)]
    Connection(#[from] ConnectionError),
    #[error(transparent)]
    Reply(#[from] ReplyError),
}

type Result<T> = std::result::Result<T, Error>;

pub struct Game {
    conn: RustConnection,
    display: String,
    root: Window,
    window: Window,
    /// Receives the clipboard text, and offers one.
    helper: Window,
    /// What the clipboard has, while it is a text of the user from here.
    offered: Option<String>,
    /// The game, or Proton for it, took that text.
    is_taken: Cell<bool>,
    atoms: Atoms,
    keys: Keymap,
    grabs: Vec<(Action, Keycode, KeyButMask)>,
    /// The hotkey that ran last, while the user holds it. The X server repeats it, but one press is one action.
    down: Option<Keycode>,
    /// Tell when the user goes on playing.
    watching: Watch,
    /// Change the tab of the stash with Ctrl and the wheel.
    wheel: bool,
    /// The X server tells about each key and button that goes down, whichever window gets it.
    tells_presses: bool,
    /// The size of the game window for which gamescope gave no usable raw picture.
    refused_raw: Option<((u16, u16), u8)>,
}

/// Places in the X modifier map.
const SHIFT: usize = 0;
const CONTROL: usize = 2;
const ALT: usize = 3;
const SUPER: usize = 6;
const ALT_GR: usize = 7;

struct Keymap {
    first: Keycode,
    per_code: usize,
    symbols: Vec<Keysym>,
    /// The key codes of each modifier, in the order of the X modifier map.
    modifiers: [Vec<Keycode>; 8],
}

/// The keys that are down, one bit for each key code.
struct Held([u8; 32]);

impl Held {
    fn has(&self, code: Keycode) -> bool {
        self.0[usize::from(code / 8)] & (1 << (code % 8)) != 0
    }

    fn any(&self, codes: &[Keycode]) -> bool {
        codes.iter().any(|&code| self.has(code))
    }
}

impl Keymap {
    fn load(conn: &RustConnection) -> Result<Self> {
        let first = conn.setup().min_keycode;
        let count = conn.setup().max_keycode.saturating_sub(first).saturating_add(1);
        let map = conn.get_keyboard_mapping(first, count)?.reply()?;
        let mods = conn.get_modifier_mapping()?.reply()?;
        let per = mods.keycodes_per_modifier() as usize;
        let mut modifiers: [Vec<Keycode>; 8] = Default::default();
        for (idx, code) in mods.keycodes.iter().enumerate().filter(|(_, &c)| c != 0) {
            modifiers[idx / per].push(*code);
        }
        Ok(Self { first, per_code: usize::from(map.keysyms_per_keycode).max(1), symbols: map.keysyms, modifiers })
    }

    fn code(&self, symbol: Keysym) -> Option<Keycode> {
        let found = self.symbols.chunks(self.per_code).position(|c| c.first() == Some(&symbol));
        // A layout without Latin letters has them further back
        let idx = found.or_else(|| self.symbols.chunks(self.per_code).position(|c| c.contains(&symbol)))?;
        Some(self.first + idx as u8)
    }
}

fn keysym(key: &str) -> Option<Keysym> {
    Some(match key {
        "Space" => 0x20,
        "Tab" => 0xff09,
        "Home" => 0xff50,
        "End" => 0xff57,
        "Insert" => 0xff63,
        "Delete" => 0xffff,
        "PageUp" => 0xff55,
        "PageDown" => 0xff56,
        _ => match key.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
            Some(n) => 0xffbd + n,
            None => key.chars().next()?.to_ascii_lowercase() as u32,
        },
    })
}

impl Game {
    /// Connects to the X server and returns the game, when it runs there.
    pub fn find(display: &str) -> Option<Self> {
        let (conn, screen) = match RustConnection::connect(Some(display)) {
            Ok(server) => server,
            Err(e) => {
                log::trace!("cannot reach the X server {display}: {e}");
                return None;
            }
        };
        let root = conn.setup().roots.get(screen)?.root;
        match Self::open(conn, display, root) {
            Ok(game) => game,
            Err(e) => {
                log::debug!("cannot look for the game on {display}: {e}");
                None
            }
        }
    }

    fn open(conn: RustConnection, display: &str, root: Window) -> Result<Option<Self>> {
        let atoms = Atoms::new(&conn)?.reply()?;
        let Some(window) = find_window(&conn, &atoms, root, 0)? else { return Ok(None) };
        for name in [x11rb::protocol::xtest::X11_EXTENSION_NAME, xfixes::X11_EXTENSION_NAME] {
            if conn.extension_information(name)?.is_none() {
                log::error!("the X server {display} lacks the extension {name}");
                return Ok(None);
            }
        }
        conn.xfixes_query_version(5, 0)?.reply()?;
        conn.xtest_get_version(2, 2)?.reply()?;
        let helper = conn.generate_id().map_err(|_| ConnectionError::UnknownError)?;
        conn.create_window(0, helper, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new())?;
        conn.xfixes_select_selection_input(helper, atoms.CLIPBOARD, SelectionEventMask::SET_SELECTION_OWNER)?;
        let keys = Keymap::load(&conn)?;
        conn.flush()?;
        Ok(Some(Self {
            conn,
            display: display.to_owned(),
            root,
            window,
            helper,
            offered: None,
            is_taken: Cell::new(false),
            atoms,
            keys,
            grabs: Vec::new(),
            down: None,
            watching: Watch::Off,
            wheel: false,
            tells_presses: false,
            refused_raw: None,
        }))
    }

    fn in_gamescope(&self) -> bool {
        let property = self.conn.get_property(false, self.root, self.atoms.GAMESCOPE_XWAYLAND_SERVER_ID, AtomEnum::ANY, 0, 1);
        property.ok().and_then(|c| c.reply().ok()).is_some_and(|r| r.type_ != 0)
    }

    pub fn describe(&self) -> String {
        let place = if self.in_gamescope() { "gamescope" } else { "Xwayland" };
        format!("{place} ({})", self.display)
    }

    /// Handles hotkeys until the game closes or the owner of the link stops it.
    pub fn serve(
        &mut self,
        hotkeys: &mut Vec<(Action, Chord)>,
        wheel: &mut bool,
        commands: &Receiver<Command>,
        bell: &OwnedFd,
        on_event: &dyn Fn(GameEvent),
    ) -> End {
        self.wheel = *wheel;
        let end = self.serve_inner(hotkeys, commands, bell, on_event);
        *wheel = self.wheel;
        match end {
            Ok(end) => end,
            Err(e) => {
                log::info!("the link to the game ended: {e}");
                End::GameClosed
            }
        }
    }

    fn serve_inner(
        &mut self,
        hotkeys: &mut Vec<(Action, Chord)>,
        commands: &Receiver<Command>,
        bell: &OwnedFd,
        on_event: &dyn Fn(GameEvent),
    ) -> Result<End> {
        self.grab(hotkeys, on_event)?;
        let mut checked = Instant::now();
        let mut next = None;
        loop {
            // Silent before the look at the commands, so that one which comes meanwhile rings again
            let _ = rustix::io::read(bell, &mut [0; 8]);
            let mut is_idle = false;
            match commands.try_recv() {
                Ok(Command::Hotkeys(new)) => {
                    *hotkeys = new;
                    self.grab(hotkeys, on_event)?;
                }
                Ok(Command::Picture) => {
                    let (_, size) = self.cursor()?;
                    let started = Instant::now();
                    let picture = if self.in_gamescope() { picture::from_gamescope(size, &mut self.refused_raw) } else { picture::from_window(&self.conn, self.window) };
                    log::debug!("picture of the game: {picture:?} in {:?}", started.elapsed());
                    on_event(GameEvent::Picture { picture, size });
                }
                Ok(Command::Copy(text)) => {
                    self.put(text)?;
                }
                Ok(Command::Type(typing)) => {
                    let is_typed = self.type_text(&typing)?;
                    // The own keys do not mean that the user goes on playing
                    self.conn.sync()?;
                    while let Some(event) = self.conn.poll_for_event()? {
                        self.pass_over(&event)?;
                    }
                    on_event(GameEvent::Typed(is_typed));
                }
                Ok(Command::Watch(what)) => {
                    self.watching = what;
                    self.listen()?;
                }
                Ok(Command::Wheel(on)) => {
                    self.wheel = on;
                    self.listen()?;
                }
                Err(TryRecvError::Disconnected) => return Ok(End::Stopped),
                Err(TryRecvError::Empty) => is_idle = true,
            }
            let mut is_key_down = false;
            while let Some(event) = next.take().map_or_else(|| self.conn.poll_for_event(), |event| Ok(Some(event)))? {
                match event {
                    Event::KeyPress(press) => self.pressed(&press, on_event)?,
                    Event::MappingNotify(_) => {
                        self.keys = Keymap::load(&self.conn)?;
                        self.grab(hotkeys, on_event)?;
                    }
                    Event::SelectionRequest(request) => self.offer(&request)?,
                    Event::SelectionClear(_) => self.offered = None,
                    Event::XinputRawButtonPress(button) => {
                        // The user works with a window of Devisio, while the game keeps the keyboard
                        if !self.is_under_cursor()? {
                            continue;
                        }
                        // From the fourth on they are the directions of the wheel
                        if matches!(button.detail, 4 | 5) {
                            self.turn_page(button.detail == 4)?;
                        }
                        if self.watching == Watch::Off {
                            continue;
                        }
                        let (at, size) = self.cursor()?;
                        on_event(GameEvent::Touched(match button.detail {
                            1..=3 => Touch::Click { at, size },
                            4..=7 => Touch::Wheel { at, size, with_ctrl: self.held()?.any(&self.keys.modifiers[CONTROL]) },
                            _ => Touch::Key,
                        }));
                    }
                    Event::XinputRawKeyPress(key) => {
                        is_key_down = true;
                        // KWin also passes on what the user types in a window of Wayland, such as a number field of Devisio
                        if self.watching == Watch::All && self.is_for_game(key.detail)? && self.is_game_focused()? {
                            let is_arrow = [0xff51, 0xff53].iter().any(|s| self.keys.code(*s).map(u32::from) == Some(key.detail));
                            on_event(GameEvent::Touched(if is_arrow { Touch::Arrow } else { Touch::Key }));
                        }
                    }
                    _ => {}
                }
            }
            if let Some(code) = self.down {
                self.down = Some(code).filter(|code| self.held().is_ok_and(|held| held.has(*code)));
            }
            if (is_key_down || !self.tells_presses) && self.down.is_none() {
                if let Some(first) = self.unreported_chord()? {
                    // Twice in a row, because the keys and the modifiers are read one after the other. A modifier that is
                    // pressed or released in between looks unreported once
                    std::thread::sleep(CONFIRM);
                    if self.unreported_chord()? == Some(first) {
                        self.run(first.0, first.1, on_event)?;
                    }
                }
            }
            if checked.elapsed() >= ALIVE_EVERY {
                checked = Instant::now();
                if self.conn.get_window_attributes(self.window)?.reply().is_err() {
                    // Proton replaces the window when the game changes its display mode
                    match find_window(&self.conn, &self.atoms, self.root, 0)? {
                        Some(window) => self.window = window,
                        None => return Ok(End::GameClosed),
                    }
                }
            }
            if is_idle {
                let is_polling = self.down.is_some() || !self.tells_presses;
                next = self.wait(if is_polling { POLL } else { ALIVE_EVERY.saturating_sub(checked.elapsed()) }, bell)?;
            }
        }
    }

    /// Asks the X server to tell when a key or a mouse button goes down, whichever window gets it.
    fn listen(&mut self) -> Result<()> {
        if self.conn.extension_information(xinput::X11_EXTENSION_NAME)?.is_none() {
            log::warn!("the X server {} does not tell when the user goes on playing", self.display);
            return Ok(());
        }
        // Before 2.1 a grab of another program hides these events
        self.conn.xinput_xi_query_version(2, 2)?.reply()?;
        let mut mask = XIEventMask::default();
        // `unreported_chord` looks for hotkeys with modifiers
        if self.watching == Watch::All || self.grabs.iter().any(|(.., held)| *held != KeyButMask::default()) {
            mask |= XIEventMask::RAW_KEY_PRESS;
        }
        if self.watching != Watch::Off || self.wheel {
            mask |= XIEventMask::RAW_BUTTON_PRESS;
        }
        let events = xinput::EventMask { deviceid: Device::ALL_MASTER.into(), mask: vec![mask] };
        self.conn.xinput_xi_select_events(self.root, &[events])?.check()?;
        self.tells_presses = true;
        Ok(())
    }

    /// Whether a key that went down is meant for the game: no modifier alone, such as Alt for the details of an item,
    /// and no hotkey of Devisio.
    fn is_for_game(&self, code: u32) -> Result<bool> {
        let Ok(code) = Keycode::try_from(code) else { return Ok(false) };
        if self.keys.modifiers.iter().flatten().any(|&m| m == code) {
            return Ok(false);
        }
        let held = self.held()?;
        Ok(!self.grabs.iter().any(|&(_, own, mask)| own == code && self.fits(mask, &held)))
    }

    /// Whether exactly the modifiers of a hotkey are held.
    fn fits(&self, mask: KeyButMask, held: &Held) -> bool {
        let wanted = [(KeyButMask::SHIFT, SHIFT), (KeyButMask::CONTROL, CONTROL), (KeyButMask::MOD1, ALT)];
        wanted.iter().all(|&(bit, place)| mask.contains(bit) == held.any(&self.keys.modifiers[place]))
    }

    /// Sleeps until the X server sends something, such as a hotkey, the bell rings for a command, or the time is over.
    fn wait(&self, time: Duration, bell: &OwnedFd) -> Result<Option<Event>> {
        use rustix::event::{poll, PollFd, PollFlags};
        self.conn.flush()?;
        // An event can have come together with an answer, and then the connection has it already
        if let Some(event) = self.conn.poll_for_event()? {
            return Ok(Some(event));
        }
        let timeout = time.try_into().expect("a few seconds fit");
        match poll(&mut [PollFd::new(self.conn.stream(), PollFlags::IN), PollFd::new(bell, PollFlags::IN)], Some(&timeout)) {
            Ok(_) | Err(rustix::io::Errno::INTR) => Ok(None),
            Err(e) => Err(ConnectionError::IoError(e.into()).into()),
        }
    }

    fn grab(&mut self, hotkeys: &[(Action, Chord)], on_event: &dyn Fn(GameEvent)) -> Result<()> {
        self.conn.ungrab_key(0u8, self.root, ModMask::ANY)?;
        self.grabs.clear();
        for (action, chord) in hotkeys {
            let Some(code) = keysym(&chord.key).and_then(|s| self.keys.code(s)) else {
                log::warn!("the keyboard has no key for {chord}");
                continue;
            };
            let mut mask = KeyButMask::default();
            for (on, bit) in [(chord.shift, KeyButMask::SHIFT), (chord.ctrl, KeyButMask::CONTROL), (chord.alt, KeyButMask::MOD1)] {
                if on {
                    mask |= bit;
                }
            }
            // Caps Lock and Num Lock count as modifiers, and the hotkey must work with both
            let locks = [KeyButMask::default(), KeyButMask::LOCK, KeyButMask::MOD2, KeyButMask::LOCK | KeyButMask::MOD2];
            let mut is_free = true;
            for lock in locks {
                let mods = ModMask::from(u16::from(mask | lock));
                // The synchronous keyboard mode allows giving the key back when another window has the focus
                let grab = self.conn.grab_key(true, self.root, mods, code, GrabMode::ASYNC, GrabMode::SYNC)?;
                is_free &= grab.check().is_ok();
            }
            log::debug!("hotkey {chord}: key code {code}, free: {is_free}");
            if is_free {
                self.grabs.push((*action, code, mask));
            } else {
                on_event(GameEvent::HotkeyTaken(*action));
            }
        }
        self.listen()
    }

    fn pressed(&mut self, press: &KeyPressEvent, on_event: &dyn Fn(GameEvent)) -> Result<()> {
        let used = KeyButMask::SHIFT | KeyButMask::CONTROL | KeyButMask::MOD1;
        let held = self.held()?;
        let reported = press.state & used;
        // gamescope can send a key without its modifiers. Then `F3` can be `Shift+F3`, which `unreported_chord` finds
        let is_other = self.grabs.iter().any(|&(_, code, mask)| code == press.detail && mask != reported && !reported.contains(mask) && self.fits(mask, &held));
        let action = self.grabs.iter().find(|(_, code, mask)| *code == press.detail && *mask == reported && !is_other);
        let action = action.map(|(action, ..)| *action);
        let is_focused = self.is_game_focused()?;
        log::debug!("key {} with {:?}: action {action:?}, game focused: {is_focused}", press.detail, press.state);
        if action.is_none() || !is_focused {
            self.conn.allow_events(Allow::REPLAY_KEYBOARD, press.time)?;
            self.conn.flush()?;
            return Ok(());
        }
        self.conn.allow_events(Allow::ASYNC_KEYBOARD, press.time)?;
        self.conn.ungrab_keyboard(press.time)?;
        self.conn.flush()?;
        match action {
            Some(action) if self.down != Some(press.detail) => self.run(action, press.detail, on_event),
            _ => Ok(()),
        }
    }

    /// The hotkey that is held down while the X server reports no modifiers for it. gamescope's SDL backend sends the
    /// keys without them, so a grab for `Ctrl+D` never fires there.
    fn unreported_chord(&self) -> Result<Option<(Action, Keycode)>> {
        let held = self.held()?;
        for &(action, code, mask) in &self.grabs {
            if mask != KeyButMask::default() && held.has(code) && self.fits(mask, &held) {
                let reported = self.conn.query_pointer(self.root)?.reply()?.mask;
                if !reported.contains(mask) && self.is_game_focused()? {
                    return Ok(Some((action, code)));
                }
            }
        }
        Ok(None)
    }

    fn held(&self) -> Result<Held> {
        Ok(Held(self.conn.query_keymap()?.reply()?.keys))
    }

    fn run(&mut self, action: Action, key: Keycode, on_event: &dyn Fn(GameEvent)) -> Result<()> {
        self.down = Some(key);
        match action {
            Action::PriceCheck | Action::MapCheck => {
                let (cursor, size) = self.cursor()?;
                let copied = self.copy_item(key)?;
                on_event(match copied {
                    Some(text) => GameEvent::Item(Copied { action, text, cursor, size }),
                    None => GameEvent::NothingCopied,
                });
            }
            other => on_event(GameEvent::Pressed(other)),
        }
        Ok(())
    }

    /// Gives another window, such as the game when the user pastes, the text in the clipboard.
    fn offer(&self, request: &SelectionRequestEvent) -> Result<()> {
        let a = &self.atoms;
        // Old programs name no property
        let property = if request.property == x11rb::NONE { request.target } else { request.property };
        let text = self.offered.as_deref().filter(|_| request.selection == a.CLIPBOARD);
        let is_given = match text {
            Some(_) if request.target == a.TARGETS => {
                self.conn.change_property32(PropMode::REPLACE, request.requestor, property, AtomEnum::ATOM, &[a.TARGETS, a.UTF8_STRING])?;
                true
            }
            Some(text) if request.target == a.UTF8_STRING => {
                log::debug!("window {:#x} takes the text of the clipboard", request.requestor);
                if !self.is_window_manager(request.requestor)? {
                    self.is_taken.set(true);
                }
                self.conn.change_property8(PropMode::REPLACE, request.requestor, property, a.UTF8_STRING, text.as_bytes())?;
                true
            }
            _ => false,
        };
        let answer = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: request.time,
            requestor: request.requestor,
            selection: request.selection,
            target: request.target,
            property: if is_given { property } else { x11rb::NONE },
        };
        self.conn.send_event(false, request.requestor, EventMask::NO_EVENT, answer)?;
        self.conn.flush()?;
        Ok(())
    }

    fn is_game_focused(&self) -> Result<bool> {
        let mut window = self.conn.get_input_focus()?.reply()?.focus;
        while window > 1 && window != self.root {
            if window == self.window || is_game(&self.conn, &self.atoms, window)? {
                return Ok(true);
            }
            window = self.conn.query_tree(window)?.reply()?.parent;
        }
        Ok(false)
    }

    /// Whether the mouse is over the game and not over another window in front of it. In gamescope there is nothing else.
    fn is_under_cursor(&self) -> Result<bool> {
        if self.in_gamescope() {
            return Ok(true);
        }
        let mut window = self.root;
        // The game can lie in a frame of the desktop
        while window != x11rb::NONE && window != self.window {
            window = self.conn.query_pointer(window)?.reply()?.child;
        }
        Ok(window == self.window)
    }

    fn cursor(&self) -> Result<((f64, f64), (u16, u16))> {
        let at = self.conn.query_pointer(self.window)?.reply()?;
        let size = self.conn.get_geometry(self.window)?.reply()?;
        let share = |at: i16, size: u16| (f64::from(at) / f64::from(size.max(1))).clamp(0.0, 1.0);
        Ok(((share(at.win_x, size.width), share(at.win_y, size.height)), (size.width, size.height)))
    }

    fn fake_key(&self, kind: u8, code: Keycode) -> Result<()> {
        self.conn.xtest_fake_input(kind, code, 0, x11rb::NONE, 0, 0, 0)?;
        Ok(())
    }

    /// Presses Ctrl+C once in the game and returns the text it copies.
    fn copy_item(&mut self, hotkey: Keycode) -> Result<Option<String>> {
        let (Some(c), Some(ctrl)) = (self.keys.code(u32::from(b'c')), self.keys.code(0xffe3)) else {
            log::error!("the keyboard has no Ctrl or C key");
            return Ok(None);
        };
        while let Some(event) = self.conn.poll_for_event()? {
            self.pass_over(&event)?;
        }

        let held = self.held()?;
        // The user still holds the hotkey, and the game copies only for Ctrl+C without other keys
        let others = [SHIFT, ALT, SUPER, ALT_GR].iter().flat_map(|&m| &self.keys.modifiers[m]).copied();
        for code in others.chain([hotkey]).filter(|&code| held.has(code)) {
            self.fake_key(KEY_RELEASE_EVENT, code)?;
        }
        let holds_ctrl = held.any(&self.keys.modifiers[CONTROL]);
        if !holds_ctrl {
            self.fake_key(KEY_PRESS_EVENT, ctrl)?;
        }
        self.fake_key(KEY_PRESS_EVENT, c)?;
        self.conn.sync()?;
        std::thread::sleep(KEY_HOLD);
        self.fake_key(KEY_RELEASE_EVENT, c)?;
        if !holds_ctrl {
            self.fake_key(KEY_RELEASE_EVENT, ctrl)?;
        }
        self.conn.flush()?;
        self.read_clipboard()
    }

    /// Puts a text into the clipboard of the game.
    fn put(&mut self, text: String) -> Result<()> {
        self.offered = Some(text);
        self.is_taken.set(false);
        self.conn.set_selection_owner(self.helper, self.atoms.CLIPBOARD, x11rb::CURRENT_TIME)?.check()?;
        Ok(())
    }

    /// Whether the window belongs to gamescope or the desktop, which also look at each new text in the clipboard.
    fn is_window_manager(&self, window: Window) -> Result<bool> {
        let program = |window: Window| window & !self.conn.setup().resource_id_mask;
        // gamescope only has the second one, which stands for who puts the windows together on the screen
        for name in [&b"WM_S0"[..], b"_NET_WM_CM_S0"] {
            let name = self.conn.intern_atom(true, name)?.reply()?.atom;
            if name == x11rb::NONE {
                continue;
            }
            let manager = self.conn.get_selection_owner(name)?.reply()?.owner;
            if manager != x11rb::NONE && program(manager) == program(window) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Gives out the text of the clipboard until the game has it, or the time is over.
    fn wait_until_taken(&self) -> Result<()> {
        let mut until = Instant::now() + PASTE_TIMEOUT;
        while Instant::now() < until {
            match self.conn.poll_for_event()? {
                Some(event) => {
                    self.pass_over(&event)?;
                    if self.is_taken.get() && matches!(event, Event::SelectionRequest(_)) {
                        until = Instant::now() + QUIET;
                    }
                }
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        Ok(())
    }

    fn tap(&self, (key, with_ctrl): Tap) -> Result<()> {
        let symbol = match key {
            Key::Enter => 0xff0d,
            Key::Escape => 0xff1b,
            Key::Home => 0xff50,
            Key::Delete => 0xffff,
            Key::Up => 0xff52,
            Key::Left => 0xff51,
            Key::Right => 0xff53,
            Key::A => u32::from(b'a'),
            Key::F => u32::from(b'f'),
            Key::V => u32::from(b'v'),
        };
        let (Some(code), Some(ctrl)) = (self.keys.code(symbol), self.keys.code(0xffe3)) else {
            log::error!("the keyboard has no key for {key:?}");
            return Ok(());
        };
        if with_ctrl {
            self.fake_key(KEY_PRESS_EVENT, ctrl)?;
        }
        self.fake_key(KEY_PRESS_EVENT, code)?;
        self.conn.sync()?;
        std::thread::sleep(KEY_HOLD);
        self.fake_key(KEY_RELEASE_EVENT, code)?;
        if with_ctrl {
            self.fake_key(KEY_RELEASE_EVENT, ctrl)?;
        }
        self.conn.sync()?;
        Ok(())
    }

    /// Types a text into the game. False when the game is not in front or did not take the text, and then nothing is sent.
    fn type_text(&mut self, typing: &Typing) -> Result<bool> {
        let Some(plan) = typing.plan() else { return Ok(false) };
        if !self.is_game_focused()? {
            return Ok(false);
        }
        self.put(plan.text)?;
        // Proton asks for a new text at once, and the game then pastes the copy that Proton has
        self.wait_until_taken()?;
        let held = self.held()?;
        let modifiers = [SHIFT, CONTROL, ALT, SUPER, ALT_GR].iter().flat_map(|&m| &self.keys.modifiers[m]).copied();
        for code in modifiers.chain(self.down).filter(|&code| held.has(code)) {
            self.fake_key(KEY_RELEASE_EVENT, code)?;
        }
        for tap in plan.paste {
            self.tap(tap)?;
        }
        if !self.is_taken.get() {
            self.wait_until_taken()?;
        }
        // The user may have changed to another window meanwhile
        let is_in_front = self.is_game_focused()?;
        let is_typed = self.is_taken.get() && is_in_front;
        if is_typed {
            std::thread::sleep(QUIET);
            for tap in plan.finish {
                self.tap(tap)?;
            }
        } else {
            log::warn!("the game did not take the text, so it is not sent");
            if is_in_front {
                self.tap((Key::Escape, false))?;
            }
        }
        Ok(is_typed)
    }

    /// Changes the tab of the stash for one notch of the wheel while Ctrl is held.
    fn turn_page(&self, is_up: bool) -> Result<()> {
        if !self.wheel || !self.held()?.any(&self.keys.modifiers[CONTROL]) || !self.is_game_focused()? {
            return Ok(());
        }
        let (at, size) = self.cursor()?;
        if !is_over_stash(at, size) {
            self.tap((if is_up { Key::Left } else { Key::Right }, false))?;
        }
        Ok(())
    }

    /// An event that comes during a copy. A hotkey does nothing then, but the keyboard stands still until its press is answered.
    fn pass_over(&self, event: &Event) -> Result<()> {
        match event {
            Event::KeyPress(press) => {
                self.conn.allow_events(Allow::ASYNC_KEYBOARD, press.time)?;
                self.conn.ungrab_keyboard(press.time)?;
                self.conn.flush()?;
                Ok(())
            }
            Event::SelectionRequest(request) => self.offer(request),
            _ => Ok(()),
        }
    }

    /// Waits until the game takes the clipboard and reads its text.
    fn read_clipboard(&self) -> Result<Option<String>> {
        let deadline = Instant::now() + COPY_TIMEOUT;
        while Instant::now() < deadline {
            match self.conn.poll_for_event()? {
                Some(Event::XfixesSelectionNotify(new)) if new.selection == self.atoms.CLIPBOARD => {
                    let a = &self.atoms;
                    self.conn.convert_selection(self.helper, a.CLIPBOARD, a.UTF8_STRING, a.DEVISIO_CLIP, new.timestamp)?;
                    self.conn.flush()?;
                }
                Some(Event::SelectionNotify(done)) if done.property != x11rb::NONE => {
                    let text = self.conn.get_property(true, self.helper, self.atoms.DEVISIO_CLIP, AtomEnum::ANY, 0, 1 << 18)?;
                    return Ok(Some(String::from_utf8_lossy(&text.reply()?.value).into_owned()));
                }
                Some(event) => self.pass_over(&event)?,
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        Ok(None)
    }
}

fn text_property(conn: &RustConnection, window: Window, property: Atom) -> Result<String> {
    let reply = conn.get_property(false, window, property, AtomEnum::ANY, 0, 256)?.reply();
    Ok(reply.map(|r| String::from_utf8_lossy(&r.value).into_owned()).unwrap_or_default())
}

fn is_game(conn: &RustConnection, atoms: &Atoms, window: Window) -> Result<bool> {
    let class = text_property(conn, window, AtomEnum::WM_CLASS.into())?;
    if class.split('\0').any(|c| c == STEAM_CLASS) {
        return Ok(true);
    }
    // The client from the official site has no Steam class. A browser tab can have the title, so the class must fit too
    let title = text_property(conn, window, atoms._NET_WM_NAME)?;
    Ok(title == TITLE && class.to_ascii_lowercase().contains("pathofexile"))
}

fn find_window(conn: &RustConnection, atoms: &Atoms, parent: Window, depth: u8) -> Result<Option<Window>> {
    let children = conn.query_tree(parent)?.reply()?.children;
    for &window in children.iter().rev() {
        let Ok(attributes) = conn.get_window_attributes(window)?.reply() else { continue };
        if attributes.map_state == MapState::VIEWABLE && is_game(conn, atoms, window)? {
            return Ok(Some(window));
        }
        if depth < 2 {
            if let Ok(Some(found)) = find_window(conn, atoms, window, depth + 1) {
                return Ok(Some(found));
            }
        }
    }
    Ok(None)
}
