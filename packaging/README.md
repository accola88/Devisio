# Packages

| Folder | For | State |
| --- | --- | --- |
| `install.sh` | the current user, into `~/.local` | tested |
| `release.sh` | a release on GitHub, which running copies find as an update | builds, nothing published yet |
| `arch` | Arch Linux, from the source this folder lies in: `makepkg -si` | tested |
| `aur` | the AUR | builds from a local archive, not published |
| `flatpak` | all distributions | never built with `flatpak-builder` yet, see below |

## Release on GitHub

1. Raise `version` in `Cargo.toml` and `pkgver` in both `PKGBUILD` files, run `cargo check`, commit and push.
2. Run `./packaging/release.sh --build` to see whether it builds, then `./packaging/release.sh` to publish. It needs `gh`.

A copy only updates to a higher version.

## AUR

Before the first release, set `url` in `aur/PKGBUILD` to the place of the public source. With each release:

1. Raise `version` in `Cargo.toml` and `pkgver` in both `PKGBUILD` files, and publish the tag `v0.1.0`.
2. In `packaging/aur` run `updpkgsums`, then `makepkg --printsrcinfo > .SRCINFO`.
3. Build it once with `makepkg`, then push `PKGBUILD` and `.SRCINFO` to the AUR.

## Flatpak

```sh
flatpak install flathub org.flatpak.Builder org.kde.Sdk//6.12 org.kde.Platform//6.12 org.freedesktop.Sdk.Extension.rust-stable//26.08
python3 tools/cargo-sources.py   # after each change of Cargo.lock
cd packaging/flatpak
flatpak run org.flatpak.Builder --user --install --force-clean /tmp/devisio-build org.devisio.Devisio.yml
```

Flathub wants an id that belongs to the project, such as `io.github.NAME.Devisio`. The id is in the manifest, the name of the
manifest and the metadata, which also needs a homepage then.

What is different in the sandbox:

- The game is found through the abstract name of gamescope's X server, which needs access to the network of the system.
- A game in another Steam library needs one more permission:
  `flatpak override --user --filesystem=/path/to/SteamLibrary:ro org.devisio.Devisio`
- The options of the running gamescope cannot be seen, only those in the launch options of Steam.
- `devisio run -- %command%`, prices on the items in the stash under gamescope (`gamescopectl`), prices beside the rewards of an
  Expedition (`tesseract`) and an installed Claude Code are not available. Grid and tab of the stash can be set by hand.
- Plugins run inside the sandbox too, with the programs of the KDE runtime.
