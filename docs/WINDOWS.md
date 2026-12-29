# Windows

Devisio does not run on Windows yet. This is what exists, and what is left.

## Written, but never run on Windows

`crates/platform/src/windows` has the link to the game: hotkeys, the copy command, the cursor, a picture of the game, the search for
the installed game, and the autostart. It uses documented Windows functions only and never opens the memory of the game.
`crates/core`, the command line and the control of a running Devisio are ready too.

It can be checked from Linux:

```sh
rustup target add x86_64-pc-windows-gnu
cargo clippy --target x86_64-pc-windows-gnu -p devisio-platform --tests
```

## Left to do

- **Interface:** `app/cpp/desktop.cpp` uses LayerShellQt, D-Bus and KWin. On Windows these parts have to be left out. The
  frameless window that stays on top, which it uses without a layer shell, should fit. Five QML files import
  `org.kde.layershell` and need a stand-in for it.
- **Installer** with the Qt libraries.

## To find out on a real computer

- Whether the game takes the copy command, and whether a hotkey that is held reaches the game as a letter.
- Whether raw input tells the keys of Devisio itself from those of the user. If not, the price window closes at once.
- Whether `PrintWindow` gives a picture of the game, with HDR and in exclusive fullscreen.
- Where the version from the official site is installed. The registry key for it is a guess.
- With the game running as administrator, Devisio cannot send it anything.
