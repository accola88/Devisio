# Devisio

A price checker and companion overlay for Path of Exile 2. It runs natively on Linux with Wayland, and there is an
[early version for Windows](#windows) to try.

Press `F3` over an item. Devisio reads the text the game copies, searches the official trade site, and shows the item with a
quick, an estimated and a high price, together with the offers behind them.

| | |
| --- | --- |
| ![The price window](docs/images/price.webp) | ![The stash, with what is asked too cheap or too expensive](docs/images/stash.webp) |
| ![The market](docs/images/market.webp) | ![The guide to the bosses](docs/images/guide.webp) |

The pictures show test data.

- Searches a rare item like buyers do: by what matters for its type, with an order that follows the offers your own price checks
  bring. It tells what most rare items like it were sold for, and says so when a price is uncertain.
- Shows the price in several currencies on a click. The limits of the search stand right beside the item, and can be folded away.
- Works with every gamescope setup we test: fullscreen, windowed, scaled, nested Wayland and SDL backends, several
  Xwayland servers. Devisio talks to the X server the game runs in, so the desktop never takes the hotkey.
- Opens over the game or on a monitor of your choice, sharp at any fractional scale, with its own size for each monitor.
- Sets itself up: it finds the game in Steam, reads the options of gamescope, follows the game window from monitor to
  monitor, allows for black bars, and picks the overlay method the desktop supports.
- The game keeps the keyboard while the price window is open, except while you type in a number field.
- Writes the prices on the items in your stash (`F6`), and marks what you sell too cheap, too expensive or not at all. This
  works for public tabs, once you enter your account name. Clicks go through the marks. Place, size and colour of the prices are
  up to you, and a list shows only what is worth selling. After one `F6` for each tab the prices come back when you change
  tabs with the mouse.
- Names the runes in an item, what they cost, how many sockets it has, and which values come from a rune.
- Takes over the whole currency tab of your stash into your wealth with one press of `F6`, and tells which cells it could not read.
- Tells on a click what a single modifier adds to the price.
- Currency, runes and other stackable goods get the real prices of the game's currency exchange, with their trend. On
  request a message tells when one reaches a price you choose.
- Shows what a waystone modifier means for your character, what can still be crafted onto an item and what the next step
  costs, and how an item compares with the one you wear.
- Writes a price beside each reward of an Expedition (`F6` with the Runeshape Combinations open), and on the items of a
  Ritual, one `F3` each.
- Shows what an item becomes with other runes, more quality or a catalyst, what that costs, and searches the price of the
  result before you spend anything.
- Lists which uniques an unidentified one can be, and what comes from the same source as an item, with prices.
- Searches as it suggests, for exactly your item, or only for its base, and opens the last 20 items you checked again.
- Finds the price of anything by its name, without having the item. For anointments it shows the three liquids in their order.
- Checks a waystone for dangers with its own key, by ratings you can change with a click. What you look for shows in green, and three
  profiles keep separate ratings. A green, yellow or red frame stays on each checked waystone in your inventory or stash until you
  move it.
- Tells your share of the experience in each area, on request as a small line over the game.
- Adds up the resistances, attributes and life of all your gear, shows what is missing, and what would change with a new item.
  With a build from Path of Building it counts the passive tree too, and the search for upgrades keeps to your budget.
- Leads through the campaign step by step, over the game if you like, with every permanent reward. A second guide has the way
  to 16 bosses of the endgame, and shows what matters in the fight when you enter the arena. You can
  [write your own guides](docs/GUIDES.md) and share them.
- Keeps searches in folders and opens them again, shows prices of goods over 30 days, and compares what your farming
  strategies bring per hour. Counts your maps by level and your fights against bosses, with deaths and times.
- Can be extended with [plugins](docs/PLUGINS.md) in any language. None runs until you switch it on.
- Keeps a list of what you probably sold and for how much: items with a price that are gone from your public tabs. The game
  tells no program about sales, so you can remove wrong entries, and add others by hand.
- Types your own search texts into the stash and your chat commands, such as `/hideout`, into the chat: one key, one text.
- Changes the tab of the stash with Ctrl and the mouse wheel anywhere on the screen.
- Shows your session: the time in maps, towns, trials and the hideout, maps per hour, deaths, loot, and what your sale tabs
  gained. Past sessions open with a click. The game writes no gold and no experience for a map into its log, so Devisio does not
  show them.
- Takes over settings from Exiled Exchange 2 and Kalandra.
- An overview window with market, search, stash, sales, watch list, session, wealth, gear, loot by area, strategies,
  the campaign, your own pictures, search texts, notes, plugins, and widgets that stay open over the game, each with its own key
  to show and hide it. Each part can be switched off.
- Warns when a hotkey is one the game uses itself.
- The tray icon switches Devisio on and off and has the most used settings. Three looks to choose from.
- Leaves out listings that look like price fixing, and says how reliable a price is.
- Reads items from the game in English, German, French, Spanish, Portuguese, Russian, Japanese, Korean and traditional
  Chinese. The interface has the same nine languages. An AI translated all but German and English, so corrections are welcome.
- If you want: an AI of your choice helps to estimate rare items, and any AI program with MCP can look things up in
  Devisio. Both are off until you switch them on.
- Looks for a new version once a day and installs it when you click, see [Updates](#updates).
- No account, no telemetry. Settings, prices and sessions stay on your computer, and so does what Devisio learns from the offers
  of your own searches: which modifiers buyers pay for. The pictures of ten currencies come once
  from the server of the game.

This is version 0.1. See the [changes](CHANGELOG.md) for what is new, the [roadmap](docs/ROADMAP.md) for what comes next and the
[architecture](docs/ARCHITECTURE.md) for how it works.

## Rules it follows

One key press copies one item, types one text of yours, or changes one tab. Devisio does not play the game, does not read its memory, and never trades for you. It
respects the request limits of the trade site and tells you when it has to wait.

The log of the game is read only after you allow it. Devisio then uses the lines about areas, deaths and levels, and
ignores the chat.

Grinding Gear Games [allows](https://www.pathofexile.com/developer/docs) one reading of the screen or the clipboard for each key
press. The price check reads the clipboard and takes no picture. The key for the prices on items takes one picture of the game.
Devisio never takes one by itself, so press the key again after you changed the tab.

For the prices in the stash the picture tells which tab is open. Devisio reads your
public tabs from the trade site and searches about one price every 15 seconds, which you can switch off.

A price you checked stays on its item until you go on playing. The same key brings it back while that item is in sight. For this
Devisio keeps a tiny picture of the item, 10 by 10 coloured fields, for a week. While prices lie on the game, Devisio gets to
know that you clicked or pressed a key, to hide them in time. It neither keeps nor shows which key that was.

The same key takes one picture for the prices at an Expedition or a Ritual. The names of Expedition rewards are read from it on
your computer with Tesseract. Up to 6 searches follow quickly, the rest one every 45 seconds.

Prices of single items come from the search behind the official trade site. Grinding Gear Games does not document that
interface for other programs, so it can change at any time. Devisio uses it the way the projects it builds on do.

## AI, only if you want it

Devisio needs no AI, and nothing is sent to one unless you ask for it.

**Estimate closer.** Choose a provider in the settings: Claude through an installed Claude Code, Claude or ChatGPT with an API
key, or a local program such as Ollama, LM Studio or llama.cpp. The price window then has one more button. On a click the text
of the item, the league and the prices found go to that provider. The AI picks the modifiers that matter to buyers, and
Devisio searches for them. The price always comes from the market, never from the AI. Keys are stored in
`~/.config/devisio/ai-keys.json`, which only you can read.

Instead of a key, the Claude API also takes the sign-in of its command line program:

```sh
ant auth login   # or set ANTHROPIC_API_KEY, ant CLI: https://platform.claude.com/docs/en/cli-sdks-libraries/cli/quickstart
```

The usual model is Claude Opus 5.6, which needs an account with 30-day data retention. When its safety filters stop a
request, the API lets another Claude model answer. You can enter any other model in the settings.

**Devisio as an MCP server.** With "Let AI programs use Devisio" switched on, every AI program that can start a local MCP server can ask for prices, crafting
options, your gear, upgrades within a budget, your public stash and your journal:

```sh
claude mcp add devisio -- ~/.local/bin/devisio mcp   # Claude Code; other programs take the command `devisio mcp`
```

Its tools only read. They cannot change your data, trade, write to players or do anything in the game. What the AI program
looks up goes to its provider, and that includes your notes if it asks for the journal.

This product isn't affiliated with or endorsed by Grinding Gear Games in any way.

## Install

### Linux

The [newest release](https://github.com/accola88/Devisio/releases/latest) has the program as a single file, for a Qt about as new as
that of Arch Linux. The way below also adds it to the application menu.

You need Rust, Qt 6 (base and declarative) and layer-shell-qt. On Arch Linux:

```sh
sudo pacman -S --needed rust qt6-base qt6-declarative qt6-svg qt6-wayland layer-shell-qt
./packaging/install.sh
```

To read the rewards of an Expedition you also need `tesseract` with the data of the language you play in, for example
`tesseract-data-eng` or `tesseract-data-deu`. Without it everything else works.

For a package instead, run `makepkg -si` in `packaging/arch`. The files for the AUR and a Flatpak are in
[packaging](packaging/README.md), but neither is published yet.

The script builds Devisio and installs it to `~/.local`. Start it from the application menu, or with `devisio`.
While it runs, these commands control it, for example from a shortcut of your desktop:

| Command | Effect |
| --- | --- |
| `devisio settings` | opens the settings |
| `devisio companion` | opens the overview with market, sessions and gear |
| `devisio toggle` | shows or hides the price window |
| `devisio preview` | checks a sample item, without the game |
| `devisio quit` | ends the program |
| `devisio run -- %command%` | for the launch options in Steam: starts and ends Devisio with the game |
| `devisio mcp` | serves AI programs over the Model Context Protocol, see above |
| `devisio --version` | tells the version |

With gamescope, `devisio run` comes first in the launch options: `devisio run -- gamescope -f -- %command%`.

### Windows

Download `Devisio-Setup-….exe` from the [newest release](https://github.com/accola88/Devisio/releases/latest), or the zip file with
a folder to unpack.

This version is early. In its first test with the real game it slowed the game down and minimised it. The causes found are fixed,
but so far that is only checked under Wine, with a stand-in for the game.

- Set the game to "Windowed Fullscreen". No other window can lie above exclusive fullscreen.
- Windows warns about an unknown publisher, since the program is not signed.
- The installer needs no administrator, updates an older version, and leaves your settings when you remove Devisio.

[More about Windows](docs/WINDOWS.md): how to build it, and what is not proven yet.

### Updates

Once a day Devisio asks GitHub for the newest [release](https://github.com/accola88/Devisio/releases), and sends nothing about
you. You can switch that off under "General" in the settings, or look for a new version there yourself. Nothing is installed
until you click "Install and restart". Devisio then loads the program over https, compares its SHA-256 checksum with the one
GitHub tells, and starts it once to see whether it runs on your computer. Only then it replaces the old one, which stays beside
it as `devisio.old`.

This works for a Devisio in your home folder, such as `~/.local/bin`. One from a package or a Flatpak only tells about the new
version, and is updated with the package manager. The one for Windows only tells about it, too. The released program needs a Qt about as new as that of Arch Linux. Where it
does not start, the old one stays, and you can build the new version from the source.

## Known limits

- The price of a rare item is an estimate from what others ask, and buyers often pay something else. Take one that is marked
  as uncertain as a hint only.
- In daily use it is only tested on KDE Plasma 6, where it follows the game window. On GNOME, Sway, labwc and Xfce the price
  check and the overview were tested with a stand-in for the game. On other desktops with the layer shell protocol, such as
  Sway, it opens on the active monitor.
- GNOME has no layer shell, so Devisio uses an X11 overlay there. In it, numbers change with the mouse wheel only,
  since typed keys go to the game.
- GNOME asks once whether to allow "remote interaction" when Devisio copies the first item. Without it, no item can be read.
- The gaming mode of the Steam Deck is not supported yet, but its desktop mode should be.
- Without gamescope, the desktop may ask for permission before Devisio can send the copy command.
- Prices in the stash work for public tabs only, and new items show up there after some minutes. Other tabs need an approval
  by Grinding Gear Games, which does not accept new applications at the moment.
- Under gamescope the prices in the stash need `gamescopectl`, which comes with it. Without it, set the tab by hand.
- Only in English and German does Devisio count deaths. Levels and areas it finds in every language.
- From area level 71 on, the share of the experience is an estimate, marked with ≈.
- The game does not publish crafting chances, so Devisio shows what is possible, not how likely it is.
- The guides through the campaign and to the bosses are put together from public guides and have not been checked in the game yet.
  Many boss attacks were described before version 1.0 of the game.
- Devisio does not work out damage by itself, apart from comparing weapons. The damage of your build is the one Path of Building
  put into the export. Life and largest hits after a change of gear are close estimates.
- Plugins run with your rights. Devisio does not lock them in.
- On Windows it is [not proven yet](docs/WINDOWS.md) that everything works in the real game. The currency tab was read only in part there.

## Licence

Devisio is free software under the [GNU Affero General Public License v3.0](LICENSE).

It is built on the work of [Kalandra](https://github.com/davidcristian/Kalandra) by davidcristian (AGPL-3.0),
[Exiled Exchange 2](https://github.com/Kvan7/Exiled-Exchange-2) by Kvan7 and
[Awakened PoE Trade](https://github.com/SnosMe/awakened-poe-trade) by SnosMe (both
[MIT](LICENSES/MIT-Awakened-PoE-Trade.txt)). The item data and the rules for reading items come from there.
The names of Expedition rewards are matched with rules and test pictures partly by
[Endre Sølvberg Tønnessen](LICENSES/MIT-Tonnessen.txt) (MIT).
The names of goods and the list of modifiers are made with [RePoE](https://github.com/repoe-fork/repoe)
([MIT](LICENSES/MIT-RePoE.txt)). The facts of the guides come from [maxroll.gg](https://maxroll.gg/poe2), [poe2db.tw](https://poe2db.tw),
[poe-vault.com](https://www.poe-vault.com/poe2), [gamertagmythras.com](https://gamertagmythras.com) and other public guides, the sentences are our own. The game data itself belongs to Grinding Gear Games.
The fonts Cinzel and Alegreya Sans are under the SIL Open Font License, and the signs are from DejaVu Sans, see `crates/app/fonts`.
