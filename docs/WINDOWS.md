# Windows

There is a first version for Windows. It was only tried under Wine so far, with a stand-in for the game.

```sh
./packaging/windows/build.sh   # needs Docker, and makes target/windows/devisio-windows-x86_64.zip
```

## How it works

`crates/platform/src/windows` has the link to the game: hotkeys, the copy command, the cursor, a picture of the game, the search for
the installed game, and the autostart. It uses documented Windows functions only and never opens the memory of the game.

The windows of Devisio lie above the game as normal windows that never take the keyboard, except while the user types into them.
`app/cpp/layer.h` stands in for the layer shell of Wayland, so the QML files are the same. A mask cuts each window to what it shows,
and the mouse goes to the game everywhere else.

Under Wine these work: the price check with its hotkey, ticking and typing in the price window, the keyboard going back to the game,
closing with a click into the game, the settings, the main window and `devisio quit`. All tests run there too, except those of the
plugins, which are shell scripts.

`cargo clippy --target x86_64-pc-windows-gnu -p devisio-platform --tests` checks the link without Docker.

## Left to do

- **Installer** and a signature. Until then Windows warns about an unknown publisher.
- **Updates:** Devisio tells of a new version, but does not install it.
- **Place of the game:** when it runs in a window, the marks on the stash are placed for the whole monitor.

## To find out on a real computer

- Whether the game takes the copy command, and whether a hotkey that is held reaches the game as a letter.
- Whether raw input tells the keys of Devisio itself from those of the user. If not, the price window closes at once.
- Whether `PrintWindow` gives a picture of the game, with HDR and in exclusive fullscreen.
- Where the version from the official site is installed. The registry key for it is a guess.
- With the game running as administrator, Devisio cannot send it anything.
- Whether the windows are transparent, which Wine does not show.
