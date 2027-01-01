//! The calls to Windows, each behind a safe function.

use super::logic::{is_click, WHEEL, is_game, rgb, share, TITLE};
use crate::{Chord, Picture};
use std::ffi::OsString;
use std::io;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::time::Duration;
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::Xps::{PrintWindow, PW_CLIENTONLY};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Input::*;
use windows_sys::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub type Window = HWND;
pub type Message = MSG;

pub const HOTKEY: u32 = WM_HOTKEY;
pub const INPUT: u32 = WM_INPUT;
pub const SHIFT: u16 = VK_SHIFT;
pub const CTRL: u16 = VK_CONTROL;
pub const ALT: u16 = VK_MENU;
pub const LEFT_CTRL: u16 = VK_LCONTROL;
pub const RIGHT_CTRL: u16 = VK_RCONTROL;
pub const C: u16 = VK_C;
pub const LEFT: u16 = VK_LEFT;
pub const RIGHT: u16 = VK_RIGHT;
pub const SHIFT_AND_ALT: [u16; 4] = [VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU];

/// Marks the keys that Devisio sends, so that they do not count as the user's.
const OWN: u32 = 0x4456_5349;
/// The most that is read from the clipboard. An item is far shorter.
const LONGEST_TEXT: usize = 1 << 19;

/// What the raw input tells, as far as Devisio looks at it.
pub enum Input {
    Key { code: u16, is_down: bool },
    /// How far it turned, where `NOTCH` is one step of a usual wheel. Above 0 for up.
    Wheel { turned: i32 },
    Click,
}

/// Lets this thread see places and pictures in the real pixels of the display.
pub fn use_real_pixels() {
    // SAFETY: takes one of the constants of Windows and changes only this thread
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A window that is never shown. Raw input and the clipboard need one.
pub struct Helper(HWND);

impl Helper {
    pub fn new() -> Option<Self> {
        let class = wide("STATIC");
        // SAFETY: the class is one that Windows has, and `class` ends with a zero and lives until the call returns
        let window = unsafe {
            CreateWindowExW(0, class.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), null_mut(), null())
        };
        (!window.is_null()).then_some(Self(window))
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // SAFETY: the window was made by this thread, since a `Helper` cannot go to another one
        unsafe { DestroyWindow(self.0) };
    }
}

/// Any process may put a window to the front next.
pub fn let_others_to_front() {
    // SAFETY: takes a constant, and only fails when this process may not do so itself
    unsafe { AllowSetForegroundWindow(ASFW_ANY) };
}

/// The language and country of the user, such as `de-DE`.
pub fn language() -> Option<String> {
    let mut name = [0u16; 85];
    // SAFETY: the buffer is as long as the call is told
    let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    // The length counts the zero at the end
    let name = String::from_utf16_lossy(&name[..usize::try_from(length - 1).ok()?]);
    (!name.is_empty()).then_some(name)
}

/// The visible window of the game.
pub fn find_game() -> Option<HWND> {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: takes any handle
        if unsafe { IsWindowVisible(window) } == 0 || !is_game_window(window) {
            return 1;
        }
        // SAFETY: `found` is the pointer that `find_game` passed, which lives while `EnumWindows` runs
        unsafe { *(found as *mut HWND) = window };
        0
    }
    let mut found: HWND = null_mut();
    // SAFETY: `look` gets the pointer to `found` only during this call
    unsafe { EnumWindows(Some(look), (&raw mut found) as LPARAM) };
    (!found.is_null()).then_some(found)
}

fn process_of(window: HWND) -> u32 {
    let mut process = 0u32;
    // SAFETY: `process` lives until the call returns
    unsafe { GetWindowThreadProcessId(window, &raw mut process) };
    process
}

fn is_game_window(window: HWND) -> bool {
    // Asking a window of Devisio for its title would wait for the thread that draws it
    // SAFETY: takes nothing
    if process_of(window) == unsafe { GetCurrentProcessId() } {
        return false;
    }
    let mut title = [0u16; 64];
    // SAFETY: the buffer is as long as the call is told
    let length = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
    let title = String::from_utf16_lossy(&title[..usize::try_from(length).unwrap_or(0)]);
    let mut class = [0u16; 64];
    // SAFETY: the buffer is as long as the call is told
    let length = unsafe { GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) };
    let class = String::from_utf16_lossy(&class[..usize::try_from(length).unwrap_or(0)]);
    // Only a window with the right title makes Windows look for its program
    title == TITLE && is_game(&title, &class, program_of(window).as_deref())
}

/// The path of the program that made the window. Asks only for its name, which gives no access to its memory.
pub fn program_of(window: HWND) -> Option<String> {
    // SAFETY: takes any number, and the handle is closed below
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_of(window)) };
    if handle.is_null() {
        return None;
    }
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: `length` holds the size of `path`
    let is_known = unsafe { QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &raw mut length) } != 0;
    // SAFETY: the handle is from `OpenProcess` and not used afterwards
    unsafe { CloseHandle(handle) };
    is_known.then(|| String::from_utf16_lossy(&path[..length as usize]))
}

pub fn exists(window: HWND) -> bool {
    // SAFETY: takes any handle
    unsafe { IsWindow(window) != 0 }
}

pub fn foreground() -> HWND {
    // SAFETY: takes nothing
    unsafe { GetForegroundWindow() }
}

/// The size of the part of the window that the game draws.
fn client_size(window: HWND) -> Option<(i32, i32)> {
    let mut area = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: `area` lives until the call returns
    let is_known = unsafe { GetClientRect(window, &raw mut area) } != 0;
    is_known.then_some((area.right - area.left, area.bottom - area.top))
}

/// Where the cursor is over the game, from 0 to 1 on each axis, and the size of the game.
pub fn cursor(window: HWND) -> Option<((f64, f64), (u16, u16))> {
    let (width, height) = client_size(window)?;
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` lives until both calls return
    if unsafe { GetCursorPos(&raw mut at) == 0 || ScreenToClient(window, &raw mut at) == 0 } {
        return None;
    }
    let size = |n: i32| u16::try_from(n).unwrap_or(0);
    Some(((share(at.x, width), share(at.y, height)), (size(width), size(height))))
}

/// Whether the mouse acts on this window, and not on one that lies above it, such as the price window.
pub fn is_under_cursor(window: HWND) -> bool {
    let mut at = POINT { x: 0, y: 0 };
    // SAFETY: `at` lives until the call returns, and the other two take any place and handle
    unsafe { GetCursorPos(&raw mut at) != 0 && GetAncestor(WindowFromPoint(at), GA_ROOT) == window }
}

/// What the window shows. A game in exclusive fullscreen may give a black picture or none.
pub fn picture(window: HWND) -> Option<Picture> {
    let (width, height) = client_size(window).filter(|&(w, h)| w > 0 && h > 0)?;
    // SAFETY: a zeroed header is valid, and the fields that matter are set below
    let mut info: BITMAPINFO = unsafe { zeroed() };
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = width;
    // Negative for the top row first
    info.bmiHeader.biHeight = -height;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    // SAFETY: without a model the context fits the screen
    let context = unsafe { CreateCompatibleDC(null_mut()) };
    if context.is_null() {
        return None;
    }
    let mut bits = null_mut();
    // SAFETY: `info` describes the bitmap, and `bits` gets the address of its pixels
    let bitmap = unsafe { CreateDIBSection(context, &raw const info, DIB_RGB_COLORS, &raw mut bits, null_mut(), 0) };
    let mut picture = None;
    if !bitmap.is_null() && !bits.is_null() {
        // SAFETY: both handles were just made
        let before = unsafe { SelectObject(context, bitmap) };
        // SAFETY: Windows draws into the bitmap of `context`. Nothing is put into the game
        if unsafe { PrintWindow(window, context, PW_CLIENTONLY | PW_RENDERFULLCONTENT) } != 0 {
            // SAFETY: the bitmap has four bytes for each pixel, and lives until it is deleted below
            let pixels = unsafe {
                GdiFlush();
                std::slice::from_raw_parts(bits.cast::<u8>(), width as usize * height as usize * 4)
            };
            picture = Some(Picture { width: width as usize, height: height as usize, rgb: rgb(pixels) });
        }
        // SAFETY: puts back what the context had, so that the bitmap can be deleted
        unsafe { SelectObject(context, before) };
    }
    // SAFETY: neither handle is used afterwards, and deleting no bitmap does nothing
    unsafe {
        DeleteObject(bitmap);
        DeleteDC(context);
    }
    picture
}

/// Whether a key is held now.
pub fn is_down(key: u16) -> bool {
    // SAFETY: takes any number
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

/// Presses and releases keys as one group, with the layout of the game. False when Windows did not take all of them.
pub fn send_keys(game: HWND, keys: &[(u16, bool)]) -> bool {
    // SAFETY: both take any value, and a null pointer says that the process is not wanted
    let layout = unsafe { GetKeyboardLayout(GetWindowThreadProcessId(game, null_mut())) };
    let input = |&(key, is_down): &(u16, bool)| {
        // SAFETY: takes any value
        let scan = unsafe { MapVirtualKeyExW(u32::from(key), MAPVK_VK_TO_VSC, layout) } as u16;
        let mut flags = if is_down { 0 } else { KEYEVENTF_KEYUP };
        // Right Ctrl, right Alt, the arrows and the block above them share their scan codes with other keys
        if matches!(key, VK_RCONTROL | VK_RMENU | 0x21..=0x28 | 0x2d | 0x2e) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        let key = KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: OWN as usize };
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: key } }
    };
    let inputs: Vec<INPUT> = keys.iter().map(input).collect();
    // SAFETY: the pointer, count and size describe `inputs`
    let sent = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    sent as usize == inputs.len()
}

/// Takes a hotkey for this thread. False when another program has it.
pub fn register_hotkey(id: usize, chord: &Chord, key: u16) -> bool {
    let mut held = MOD_NOREPEAT;
    for (on, modifier) in [(chord.ctrl, MOD_CONTROL), (chord.alt, MOD_ALT), (chord.shift, MOD_SHIFT)] {
        if on {
            held |= modifier;
        }
    }
    // SAFETY: without a window the hotkey goes to this thread
    unsafe { RegisterHotKey(null_mut(), id as i32, held, u32::from(key)) != 0 }
}

pub fn unregister_hotkey(id: usize) {
    // SAFETY: takes any number, and fails for one that was not registered
    unsafe { UnregisterHotKey(null_mut(), id as i32) };
}

/// Sleeps until a hotkey or another message arrives, or the time is over. Raw input does not end it, since a moving
/// mouse sends it all the time.
pub fn wait(time: Duration) {
    let wanted = QS_HOTKEY | QS_POSTMESSAGE | QS_SENDMESSAGE;
    // SAFETY: waits for no handles
    unsafe { MsgWaitForMultipleObjectsEx(0, null(), time.as_millis() as u32, wanted, MWMO_INPUTAVAILABLE) };
}

/// Takes the next message of this thread, of one kind or with 0 of any.
pub fn next_message(kind: u32) -> Option<MSG> {
    // SAFETY: a zeroed message is valid
    let mut message: MSG = unsafe { zeroed() };
    // SAFETY: `message` lives until the call returns
    let is_there = unsafe { PeekMessageW(&raw mut message, null_mut(), kind, kind, PM_REMOVE) } != 0;
    is_there.then_some(message)
}

pub fn dispatch(message: &MSG) {
    // SAFETY: the message is one that `next_message` gave
    unsafe { DispatchMessageW(message) };
}

/// Lets other programs that wait for an answer of this thread go on, and takes no message.
pub fn answer_sent_messages() {
    // SAFETY: a zeroed message is valid
    let mut message: MSG = unsafe { zeroed() };
    // SAFETY: `message` lives until the call returns
    unsafe { PeekMessageW(&raw mut message, null_mut(), 0, 0, PM_NOREMOVE) };
}

/// Asks to be told of every key and mouse button, or no longer does.
pub fn listen(helper: &Helper, on: bool) -> bool {
    let (flags, target) = if on { (RIDEV_INPUTSINK, helper.0) } else { (RIDEV_REMOVE, null_mut()) };
    // Page 1 is for the devices of a desktop, where 2 is the mouse and 6 the keyboard
    let devices = [2, 6].map(|usage| RAWINPUTDEVICE { usUsagePage: 1, usUsage: usage, dwFlags: flags, hwndTarget: target });
    // SAFETY: the count and size describe `devices`
    unsafe { RegisterRawInputDevices(devices.as_ptr(), devices.len() as u32, size_of::<RAWINPUTDEVICE>() as u32) != 0 }
}

/// The input of a `WM_INPUT` message, unless Devisio sent it itself or it is only a move of the mouse.
pub fn read_input(message: &MSG) -> Option<Input> {
    // SAFETY: a zeroed value is valid
    let mut raw: RAWINPUT = unsafe { zeroed() };
    let mut size = size_of::<RAWINPUT>() as u32;
    let header = size_of::<RAWINPUTHEADER>() as u32;
    // SAFETY: `size` is that of `raw`, and the call writes no more
    let read = unsafe {
        GetRawInputData(message.lParam as HRAWINPUT, RID_INPUT, (&raw mut raw).cast(), &raw mut size, header)
    };
    if read == u32::MAX {
        return None;
    }
    match raw.header.dwType {
        RIM_TYPEKEYBOARD => {
            // SAFETY: the type says which part of the union is filled
            let key = unsafe { raw.data.keyboard };
            let is_down = u32::from(key.Flags) & RI_KEY_BREAK == 0;
            (key.ExtraInformation != OWN).then_some(Input::Key { code: key.VKey, is_down })
        }
        RIM_TYPEMOUSE => {
            // SAFETY: the type says which part of the union is filled, and its two views cover the same bytes
            let flags = unsafe { raw.data.mouse.Anonymous.Anonymous.usButtonFlags };
            // SAFETY: as above. For the wheel this is the way it turned
            let turned = unsafe { raw.data.mouse.Anonymous.Anonymous.usButtonData } as i16;
            if flags & WHEEL != 0 {
                return Some(Input::Wheel { turned: i32::from(turned) });
            }
            is_click(flags).then_some(Input::Click)
        }
        _ => None,
    }
}

/// A number that changes whenever the clipboard does.
pub fn clipboard_change() -> u32 {
    // SAFETY: takes nothing
    unsafe { GetClipboardSequenceNumber() }
}

/// The open clipboard, which closes when this is dropped.
struct Clipboard;

impl Clipboard {
    fn open(helper: &Helper) -> Option<Self> {
        // SAFETY: the window of `helper` exists as long as it does
        (unsafe { OpenClipboard(helper.0) } != 0).then_some(Self)
    }

    /// Tries again while another program has it open, which takes only a moment.
    fn open_soon(helper: &Helper) -> Option<Self> {
        (0..20).find_map(|tries| {
            if tries > 0 {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Self::open(helper)
        })
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: this thread has the clipboard open
        unsafe { CloseClipboard() };
    }
}

/// The text in the clipboard. None also while another program has it open.
pub fn clipboard_text(helper: &Helper) -> Option<String> {
    let _open = Clipboard::open(helper)?;
    // SAFETY: the clipboard is open, and the handle stays valid until it is closed
    let data = unsafe { GetClipboardData(u32::from(CF_UNICODETEXT)) };
    if data.is_null() {
        return None;
    }
    // SAFETY: `data` is global memory of the clipboard
    let start = unsafe { GlobalLock(data) }.cast::<u16>();
    if start.is_null() {
        return None;
    }
    // SAFETY: the locked memory has at least this many bytes
    let units = unsafe { std::slice::from_raw_parts(start, (GlobalSize(data) / 2).min(LONGEST_TEXT)) };
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    let text = String::from_utf16_lossy(&units[..end]);
    // SAFETY: locked above, and `units` is not used afterwards
    unsafe { GlobalUnlock(data) };
    Some(text)
}

pub fn set_clipboard(helper: &Helper, text: &str) -> bool {
    let units = wide(text);
    let Some(_open) = Clipboard::open_soon(helper) else { return false };
    // SAFETY: the clipboard is open
    if unsafe { EmptyClipboard() } == 0 {
        return false;
    }
    // SAFETY: asks for movable memory, as the clipboard needs it
    let data = unsafe { GlobalAlloc(GMEM_MOVEABLE, units.len() * 2) };
    if data.is_null() {
        return false;
    }
    // SAFETY: `data` was just made
    let to = unsafe { GlobalLock(data) }.cast::<u16>();
    // SAFETY: `to` has room for all of `units`. The clipboard owns `data` once it takes it, and else it is freed here
    unsafe {
        if !to.is_null() {
            std::ptr::copy_nonoverlapping(units.as_ptr(), to, units.len());
            GlobalUnlock(data);
            if !SetClipboardData(u32::from(CF_UNICODETEXT), data).is_null() {
                return true;
            }
        }
        GlobalFree(data);
    }
    false
}

/// The folder for documents, which OneDrive may have moved.
pub fn documents() -> Option<PathBuf> {
    let mut path = null_mut();
    // SAFETY: `path` gets memory of Windows, which is freed below
    let result = unsafe { SHGetKnownFolderPath(&FOLDERID_Documents, 0, null_mut(), &raw mut path) };
    let folder = (result >= 0 && !path.is_null()).then(|| {
        // SAFETY: Windows ends the text with a zero
        let units = unsafe {
            let length = (0..).take_while(|&i| *path.add(i) != 0).count();
            std::slice::from_raw_parts(path, length)
        };
        PathBuf::from(OsString::from_wide(units))
    });
    // SAFETY: must be freed also when the call failed, and nothing points into it any more
    unsafe { CoTaskMemFree(path.cast()) };
    folder
}

fn check(status: u32) -> io::Result<()> {
    if status == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(status as i32)) }
}

/// A text in the part of the registry that belongs to the user.
pub fn user_setting(key: &str, name: &str) -> io::Result<Option<String>> {
    let (key, name) = (wide(key), wide(name));
    let read = |data: *mut u16, size: &mut u32| {
        // SAFETY: `key` and `name` end with a zero, and `size` is that of the room at `data`, or `data` is null
        unsafe {
            RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, null_mut(), data.cast(), size)
        }
    };
    let mut size = 0;
    let status = read(null_mut(), &mut size);
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    check(status)?;
    let mut units = vec![0u16; size as usize / 2 + 1];
    size = (units.len() * 2) as u32;
    check(read(units.as_mut_ptr(), &mut size))?;
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    Ok(Some(String::from_utf16_lossy(&units[..end])))
}

pub fn set_user_setting(key: &str, name: &str, value: &str) -> io::Result<()> {
    let (key, name, value) = (wide(key), wide(name), wide(value));
    let size = (value.len() * 2) as u32;
    // SAFETY: all three end with a zero, and `size` is that of `value` in bytes
    check(unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), size) })
}

pub fn remove_user_setting(key: &str, name: &str) -> io::Result<()> {
    let (key, name) = (wide(key), wide(name));
    // SAFETY: both end with a zero
    check(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) })
}
