# Windows

There is an early version for Windows. The first one failed its test with the real game: it slowed the game down, minimised it,
showed no pictures of currencies, and a price only after a click. The causes below are fixed. So far that is only proven under
Wine, with a stand-in for the game.

```sh
./packaging/windows/build.sh   # needs Docker, and makes the installer and a zip file in target/windows
```

## How it works

`crates/platform/src/windows` has the link to the game: hotkeys, the copy command, the cursor, a picture of the game, the search for
the installed game, and the autostart. It uses documented Windows functions only and never opens the memory of the game.

The windows of Devisio lie above the game as normal windows that never take the keyboard, except while the user types into them.
`app/cpp/layer.h` stands in for the layer shell of Wayland, so the QML files are the same.

- **Size:** a window is only as large as what it shows, and not as large as the monitor as on Linux (`Desktop.fitsWindows`).
  The mouse goes through its transparent parts by itself, so nothing is cut with a mask.
- **Drawing:** without the graphics card (`QT_QUICK_BACKEND=software`), which the game needs. Qt then uses layered windows.
- **After a change of size or of the window flags** the whole picture is given to Windows again (`giveAll` in `desktop.cpp`),
  since Qt sends only what changed and the rest would stay empty.
- **Scaling:** the one of Windows is off for Devisio, which has its own size for each monitor.
- **Settings and main window:** opened while the game is in front, they lie above it and leave it the keyboard until the user
  clicks into a text field. A game in exclusive fullscreen minimises itself when it loses the keyboard, and Devisio warns of
  that mode.
- **Place of the game:** `Desktop.watchGame` looks three times a second for the window of the game. While another program is in
  front on the same monitor, everything that lies above the game hides, and comes back with the game.
- **Widgets:** each has a window of its own, so clicks between them reach the game. A locked one lets them through as well.
- **Moving and resizing:** Windows shows a window that never takes the keyboard only at its new place once the button is up. So
  Devisio follows the mouse itself (`Mover.qml`). The large main window above the game is not maximized but only as large as the
  monitor, since Windows gives a maximized one the keyboard.

Under Wine these work: the price check with its hotkey, ticking and typing in the price window, the keyboard going back to the game,
closing with a click into the game, all pages of the settings and the main window, moving, resizing, filling the monitor, the
widgets, hiding behind another program, and `devisio quit`. The windows fit into eight sizes from 1280x720 to 5120x1440 and 4K. The
currency tab with made-up amounts is read without a fault in 1440p and 4K, and with one cell unread in 1080p. All tests run there
too, except those of the plugins, which are shell scripts.

`cargo clippy --target x86_64-pc-windows-gnu -p devisio-platform --tests` checks the link without Docker.

## Left to do

- **Signature.** Until then Windows warns about an unknown publisher.
- **Updates:** Devisio tells of a new version, but does not install it.

## To find out on a real computer

- Why the currency tab was read only in part in the first test: numbers with 3, 5, 6, 8 or 9 stayed unread. The log now tells how
  well each digit fits, without the amounts.
- Two monitors, also with the same name or another scaling.
- Whether the game takes the copy command, and whether a hotkey that is held reaches the game as a letter.
- Whether raw input tells the keys of Devisio itself from those of the user. If not, the price window closes at once.
- Whether `PrintWindow` gives a picture of the game, with HDR and in exclusive fullscreen.
- Where the version from the official site is installed. The registry key for it is a guess.
- With the game running as administrator, Devisio cannot send it anything.
- Whether the game still runs as smoothly with a price window or widgets above it.
- Half transparent parts, which Wine shows black or not at all.
