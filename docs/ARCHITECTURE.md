# Architecture

| Crate | Content | Knows about |
| --- | --- | --- |
| `devisio-core` | item texts, search filters, trade site, price estimate, settings | no operating system, no interface |
| `devisio-platform` | the link to the running game: hotkeys, copying, cursor | the operating system |
| `devisio-app` | the engine that connects both, and the Qt interface | everything |

## One price check

1. `platform/src/linux` finds the X server the game runs on and holds the hotkeys there.
2. On the hotkey it sends the game one `Ctrl+C` and reads the text the game puts on the clipboard.
3. `core/src/parser.rs` turns the text into an `Item`, and `filters.rs` turns that into search filters.
4. `trade.rs` sends the search. `ratelimit.rs` reads the limits from each answer and delays requests that would break them.
5. `estimate.rs` works out the prices. `pricing.rs` puts steps 3 to 5 together for the overlay, the AI and the MCP server.
6. `app/src/engine.rs` sends events as JSON to `app/qml/Main.qml`, which shows them.

## Where the data comes from

| What | From | How often |
| --- | --- | --- |
| Prices of single items | search of the official trade site | once per key press or click |
| Prices of goods | public history of the currency exchange, one file per hour (`exchange.rs`) | once per hour, then from the cache |
| Items in the stash | public listings of the account the user enters (`stash.rs`) | on demand, else at most every 10 minutes |
| Goods, modifiers and the bases they fit | `data/goods.json` and `data/mods.json`, made by `tools/update-data.py` | with a new version of the game |
| Areas, deaths, levels | `Client.txt`, only if the user allows it (`log_file.rs`, `session.rs`) | while the game writes it |
| Build | a Path of Building code the user pastes (`build.rs`) | on import |
| Pictures of the ten currencies in prices | web.poecdn.com, kept in the cache folder | once, by `icons.rs` |
| Prints of icons, to read the currency tab | `data/icons.bin`, made by `tools/update-icons.py` from the pictures on web.poecdn.com | with a new version of the game |
| Bosses | `data/bosses.json`, written from public guides, with names and areas from poe2db.tw | with a new version of the game |
| Newest version | the releases on GitHub (`update.rs`) | once a day, unless the user switched it off |
| Keys of the game | its settings file (`game_keys.rs`), only to warn about hotkeys it uses too | with the settings |
| Campaign | `data/campaign.json`, written by hand from public guides: maxroll.gg, poe2db.tw for the German names, games.gg, raiddex.com, wikily.gg and poe-vault.com | with a new version of the game |

The price of goods is that of their main market: the currency most of the value is paid with, if there are enough deals. The
same rune often sells for 16 Exalted Orbs' worth of Chaos Orbs and for 2 Exalted Orbs, so a mix would be a price no one pays.
Deals far from the median are mistakes of buyers and do not count.

For a rare item without at least three comparable sellers Devisio searches again with rolls 20 % lower, then without the
weakest modifier. The window then says that these are prices of slightly worse items.

A search for a rare item that finds more than 250 gets narrower: `wants.rs` has an order of modifiers for each type of item, and
`pricing::find` adds the next ones until 100 or fewer are left. `filters.rs` leaves weak modifiers out beside two good ones. `learned.rs` changes this order with the offers of the user's own
searches. It compares only offers of one search, moves a modifier only when its worth is clear, and keeps sums in `learned.json`.

Exchange prices count as current for three hours after the start of their hour. Without current ones, for example right
after a long break, Devisio asks the trade site instead and shows the exchange price as soon as it arrives.

`app/src/journal.rs` keeps what the user collects in `~/.local/share/devisio`: lists that only grow as `.ndjson`, the rest
as `.json`.

`app/src/wealth.rs` works out what the user owns, each league on its own (`wealth.json`). The game tells no program what is
in the stash, so a stack counts from its text when the user checks its price there (`engine/fortune.rs`). The place tells
stacks apart: the middle of the cell and the tab where a picture showed them, and otherwise the cursor. When a stack grew by
as much as another one had that was counted long before, that one was probably put onto it. What has a price note is for sale
and counts with the public tabs. A stack without a price in a public tab counts once, by its number. Checked items are known
again there by `Item::identity`, which is the same in every language. Checked items count for seven days. A step of the history needs prices of the
exchange. The change over a day or a week only compares currency that was counted at both times, so entering more is no gain.

The tab for currency has no lines like the others, so `currency_tab.rs` reads it by its icons. Most cells belong to one
currency, and their places are fixed. `data/icons.bin` has a print of 16×16 fields of each icon, which finds the tab, tells an
empty cell from one that something covers, and names what lies in the free cells. `data/digits.txt` has the digits as the game
draws them. A number counts only when each digit is clear and surely nothing follows the last one, since a wrong number is
worse than none. The places and digits come from one real picture at a height of 2160, and the 0 from another one at half that
size. The tests check smaller and wider screens with the same picture. A press of the hotkey takes the amounts over once
(`Engine::count_tab`, `Wealth::take_tab`), and what was in the tab before and is not there any more counts as gone only when
every cell was read.

The danger score (`danger.rs`) uses fixed weights and is a judgement, not a measurement. The share of experience
uses the formula of Exiled Exchange 2, which players measured up to area level 70 only.

## Gear, guide and plugins

`totals.rs` adds up what the worn items give. An export of Path of Building also has the values of the whole character. What the
gear does not explain comes from the passive tree and the rest, and stays the same when the user changes an item. Life and energy
shield keep the increases of the build. The largest hits are the ones of the export, scaled with the pool and the resistance. All
these are marked as estimates.

`guide.rs` reads guides and decides which steps to show now: the open ones of this area, or else the next one of the way.
A guide with only optional steps, such as the bosses, is a collection without a way through it.
`engine/guides.rs` ticks them when the log tells a new area. [GUIDES.md](GUIDES.md) describes the format.

`app/src/plugins.rs` runs plugins as processes of their own, so that a broken one cannot stop Devisio. Threads read and write their
lines, and `engine/addons.rs` decides what they get to know. [PLUGINS.md](PLUGINS.md) describes the lines.

## Prices on the items in the stash

The trade site lists all items in public tabs with their place in the tab, also those without a price. `core/src/stash.rs`
reads up to 400 of them, and `app/src/stash.rs` searches one price every 15 seconds. A search of the user makes this wait.
Both use what the site allows for all of Devisio together.

On the hotkey `platform/src/linux/picture.rs` takes one picture: from gamescope with `gamescopectl`, else from the X server.
gamescope writes a raw picture several times faster than a PNG. That file tells neither its size nor its layout, and it has the
resolution of the output, not of the game. So `read_raw` only takes one that fits the window of the game exactly, and otherwise a
PNG follows.
It only stays in memory, except for the moment gamescope needs to hand it over. `core/src/grid.rs` finds the lines between
the cells and compares the occupied cells with each tab. Without a picture the settings tell where the grid is. The places,
thresholds and test pictures come from Kalandra.

**One press, one picture.** The [rules](https://www.pathofexile.com/developer/docs) of Grinding Gear Games, read on 2026-12-28,
allow one reading of the screen or the clipboard for each manual key press, and threaten the accounts of authors and users
otherwise. So `Link::take_picture` has one caller, the hotkey in `Engine::toggle_marks`, and a test counts them. No timer, no
click and no line of the log leads to a picture. The X server repeats a key that is held, which counts as one press. The price
check reads the clipboard, so it takes no picture either. `GameEvent::Touched` hides what lies on the game as soon as the user
does anything but click on an item.

## Prices that stay on items

`engine/tags.rs` remembers the price, the place and the look of each checked item. The look is a cell-sized part of the picture
around the cursor, reduced to 10 by 10 mean colours (`core/src/looks.rs`). It comes from the one picture of the hotkey for the
prices. That can be older than the check: the picture stays in memory until the user clicks or presses a key. It can also be
newer: checked items wait for a picture just as long. Whoever checks items and never presses that key sees the price once, and
it is not kept.

`engine/waystones.rs` marks the checked waystones by their danger. Waystones of a tier look the same, so no picture could tell
later which one it was. The marks are therefore never stored, and each click, key or tab change takes away those that may no
longer fit. The cells of the inventory come from `grid::inventory_cell`.

With each picture `looks.rs` compares the places of all known prices with it, by the light of the fields without their hue,
because the ground behind an item changes its colour below the cursor. Two items with the same art in the same place of
different tabs cannot be told apart. A moved item needs a new check.

Only items in the stash get such a price, not what the character wears or carries (`grid::is_in_stash`). `ritual::items` finds the
cells of the item, so that the price can lie at the bottom centre or the top right, as the user wants (`stash.spot`). Where the
picture does not tell them, such as in a tab for currency, the price goes to one cell around the cursor.

## Sales

The game keeps a list of sales at its merchant, but no interface for programs shows it. `core/src/sales.rs` therefore compares each
reading of the public tabs with the one before. An item with a price that is missing, and that the trade site reports as gone,
counts as probably sold for its price. Equal items in a new place, and whole tabs of four or more items that are gone at once, do
not count. What returns is taken off the list. The list is in `sales.json` with the rest of the journal.

## Prices and stash tabs

The rules of Grinding Gear Games allow one picture for each key press, so nothing looks at the game after a click.
`engine/pages.rs` keeps the outlines and prices of each tab that a picture showed, together with the place where the user
clicked to open it. A click at that place shows them again, as long as the stash is surely open. Keys and clicks in the world
may close the stash, so after them nothing is shown until the next picture, or until the user checks an item whose price is
known. The arrows of the row, `Ctrl` with the wheel and the arrow keys can move the tabs, so the places are forgotten then.
Two pictures show the same tab when at least half of their items are equal. A price without a known outline waits for a picture.

## Prices at an Expedition and a Ritual

The hotkey for prices looks for a stash tab first, then for the Favours window of a Ritual (`ritual.rs`), then for the Runeshape
Combinations of an Expedition (`panel.rs`). `app/src/ocr.rs` hands the cut-out lines to `tesseract` over a pipe, without a file,
and `rewards.rs` finds the item each line names. A line it is not sure of stays without a price.

A picture cannot tell the modifiers of a Ritual item. The user copies each one with the price check key, and
`engine/spots.rs` puts the price on the cell under the cursor instead of opening the window.

`app/src/quotes.rs` prices such lists: goods from the exchange, the others by search, 6 with 2 seconds between them and then
one every 45 seconds. The search tab, the candidates for an unidentified unique and the items from the same source use it too.

## Looks

`PriceWindow.qml` holds the search and its state. `ItemCard.qml`, `PriceBox.qml`, `Offers.qml` and `Comparison.qml` draw its parts and
get the window as `win`. `engine/recent.rs` keeps the last 20 checked items in the cache, without goods, since opening a stack again
would count it twice in the wealth.

`Theme.qml` has the colours of all three looks by their role, and only `Frame.qml` and `WindowFrame.qml` draw anything different
for one of them. `tools/draw-theme.py` draws the pictures of the epic look from noise and shapes, so none comes from the game.

## Names, languages and changes to an item

`lookup.rs` finds everything that has a name (`related.json` tells what comes from the same source). `rework.rs` works out an item
with other runes, quality or a catalyst: it takes the base values back out of the numbers shown and puts the new ones in.
`fitted` finds out which runes are in an item: the text only has their sum, so it looks for the runes that give exactly these
numbers. When several sets do, it takes the one with the fewest kinds and says that it is a guess.
The data of the seven languages besides English and German is packed in `data/more` and unpacked when an item needs it.
The texts of the interface are in `crates/app/texts`, one file for each language with the same keys. `texts.rs` checks that none
lacks a text or a place for a value. `tools/pack-languages.mjs` makes the files in `data/more` from the data of Kalandra. `import.rs` reads the settings of Exiled Exchange 2 and
Kalandra and never writes to them.

## AI

`core/src/advice.rs` writes the question, defines the shape of the answer and checks it. `app/src/ai.rs` brings it to the
provider. The answer only names modifiers by their number, so a wrong or manipulated answer can at worst lead to a poor search.
`pricing.rs` then searches: first with all modifiers the AI chose, and with fewer than five sellers only with the required ones.

`app/src/mcp.rs` is the server behind `devisio mcp`. The AI program starts it as its own process, which reads the same settings,
gear and exchange prices as the overlay. It looks at the switch in the settings on each call. Both processes keep the request
limits of the trade site in one locked file, `~/.cache/devisio/limits.json`, since the site counts them together. A refusal without
named limits holds for every request, also for the lists of leagues and items. The site also blocks everything for ten minutes, which it
does not announce, after some 27 to 37 requests of a client that forgets its session. With the session kept, 60 requests in four
minutes and 78 in eight passed. `RateLimiter::whole` stays below that, with 55 in five minutes and 75 in ten, and searches in the
background leave half of them to the user. After such a block the log says how many requests came before it. A price check takes
one request for the search and one for each ten listings. When the first ten sellers ask nearly the same, it does without the rest.
The client keeps the anonymous session that the site gives it in memory, as a browser does.

## Why the game's own X server

Path of Exile 2 runs through Proton as an X11 program. Under gamescope that X server is private, and a Wayland desktop
does not pass its keys to other programs. Devisio connects to that server itself, so it does not matter how gamescope was
started, and no permission of the desktop is needed. gamescope's SDL backend sends keys without modifiers. For that case
the link looks at the held keys whenever the X server tells that one went down. It sleeps otherwise, until a key, a command or
the check every two seconds whether the game still runs.

## What it finds out by itself

| What | From |
| --- | --- |
| Folder of the game, Proton, launch options, display mode | files of Steam and of the game (`platform/src/linux/system.rs`) |
| Options of the running gamescope | its command line (`gamescope.rs`) |
| Overlay method | the protocols of the compositor: layer shell, else X11, else a normal window |
| Monitor and place of the game window | a small script in KWin (`app/cpp/desktop.cpp`), elsewhere the active monitor |
| Language | the language of the system |

`DEVISIO_OVERLAY` set to `layer`, `x11` or `window` overrides the overlay method.

## Keyboard

KWin gives the keyboard to every new layer surface that accepts it, which would stop the character in the game. So the
price window accepts none until the user clicks a number field, and it opens again afterwards to give it back.

## Monitors and scaling

The price window is a layer surface. A layer surface stays on the monitor it was opened on, so `app/cpp/desktop.cpp` opens
it again to move it. Qt draws at the real scale of the monitor. On top of that, each monitor has its own interface size,
which fits the height of the monitor until the user changes it.

## Flatpak

`platform/src/linux/sandbox.rs` holds what differs there: the X server of gamescope is found by its abstract name, and checked to
belong to the user. The control socket and the script for KWin lie in the one runtime folder that all starts and the desktop share.

## Starting with the game

`devisio run -- %command%` starts Devisio without the libraries Steam adds for games, then the game, and passes on its exit
code. Devisio ends with the game, also when Steam ends everything at once (`app/src/run.rs`).

## Updates

`app/src/update.rs` asks GitHub for the newest release. It takes a file only from the releases of this project, over https, and
only when it has the size and the SHA-256 checksum that GitHub tells. That guards against a damaged or exchanged file, but not
against someone who controls the account of the project, since the checksum comes from the same place. The new program lies
beside the old one first and has to answer `--version`, because it can need a newer Qt. Then it takes the place of the old one
in a single step, and Devisio goes on as the new program in the same process, so that Steam and systemd still know it.
`packaging/release.sh` makes such a release.

## Tests

- `cargo test --workspace` runs the unit tests and compares the item reader with the results of Kalandra for 64 items.
- `queries.rs` compares the complete search of each of these items with `fixtures/queries.txt`. After a wanted change
  `UPDATE=1 cargo test --test queries` writes that file again. Read its difference before you keep it.
- `damaged_items.rs` cuts and mixes item texts in thousands of ways, and nothing may break.
- `DEVISIO_DISPLAY` limits the search for the game to one X server.
- `DEVISIO_TRADE_SITE` replaces the address of the trade site and of the exchange history. Use it for interface tests, so that they do not use up the
  request limits.
- `cargo run -p devisio-core --example check -- item.txt` checks one item on the real trade site.
- `cargo run -p devisio-core --example sources -- LEAGUE [Client.txt]` reads the exchange and a log, and prints counts only.
- The example `track` follows single listings by their id and shows at which prices, compared with the suggested ones, they
  sell: `track start FILE item.txt "Headhunter|Heavy Belt"`, `track follow FILE 15,60`, `track judge FILE`.
- `sold` compares the prices of Devisio with what items sold for: `sold watch FILE` writes some new offers, and
  `sold price FILE MINUTES COUNT` prices those that are gone later. `learn FILE` tells from such a file how much single modifiers
  add. Keep the rounds small, since they use the request limits.
- `reference` compares the item reader, the filters and the estimate with results of Kalandra for the same input.
- `advise` is an example too. It prices an item with and without the answer of an AI, to compare both with real sales.
