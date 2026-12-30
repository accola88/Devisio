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

Under Wine these work: the price check with its hotkey, ticking and typing in the price window, the keyboard going back to the game,
closing with a click into the game, the settings, the main window and `devisio quit`. All tests run there too, except those of the
plugins, which are shell scripts.

`cargo clippy --target x86_64-pc-windows-gnu -p devisio-platform --tests` checks the link without Docker.

## Left to do

- **Signature.** Until then Windows warns about an unknown publisher.
- **Updates:** Devisio tells of a new version, but does not install it.
- **Place of the game:** when it runs in a window, the marks on the stash are placed for the whole monitor.

## To find out on a real computer

- Whether the game takes the copy command, and whether a hotkey that is held reaches the game as a letter.
- Whether raw input tells the keys of Devisio itself from those of the user. If not, the price window closes at once.
- Whether `PrintWindow` gives a picture of the game, with HDR and in exclusive fullscreen.
- Where the version from the official site is installed. The registry key for it is a guess.
- With the game running as administrator, Devisio cannot send it anything.
- Whether the game still runs as smoothly with a price window or widgets above it.
- Half transparent parts, which Wine shows black or not at all.
