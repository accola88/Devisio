# Roadmap

Every feature is a module that can be turned off. All data stays on the computer of the user, and an account is only
needed where the game's own interface asks for one.

## What every module must respect

- No automation of the game, no reading of its memory, no trades without the user.
- The request limits of the trade site, with a clear message when a request has to wait.
- Prices of items come from the trade site, prices of goods from the public history of the currency exchange. poe.ninja
  asks apps not to use its interface directly, so Devisio does not.

## Modules

| Module | Works | Missing |
| --- | --- | --- |
| Price | quick, estimated and high price, price fixing filter, reliability, searches by what buyers of each type of item want, what rare items like it were sold for, value of single modifiers, search by name, candidates for unidentified uniques, items from the same source | |
| Stash | prices on the items of public tabs, asked price too low or too high, what is worth selling, sum, list of probable sales | tabs that are not public, see below |
| Market | exchange prices, volume, history over 30 days, stack prices, saved searches in folders, message at a wished price | live search, which needs a login |
| Vision | finds the open stash tab and the items of a Ritual in a picture of the game, reads the rewards of an Expedition; a checked price stays on its item and comes back when the stash opens again | |
| Craft | affix tiers, open slots, possible modifiers, anointments by passive or liquid, cost per step, craft or sell, price with other runes, quality or catalyst | chances, see below |
| Wealth | net worth for each league from the whole currency tab in one picture, checked stacks, checked items, public tabs and entries by hand; value over time, gain without newly entered currency, parts of the whole, session profit | |
| Atlas | waystone warnings, danger score with a key of its own, profit per map, loot by area and level, maps by level, fights against bosses with deaths and times, comparison of strategies | |
| Build | import from Path of Building, comparison, resistances, attributes and life of all gear with what is missing, largest hits after a change, upgrade finder with a budget | damage with a new item, see below |
| Guide | campaign with permanent rewards, 16 bosses of the endgame, own guides, notes, widgets over the game, own pictures, search texts, share of the experience by area, stopwatch | a check of both guides in the game |
| Plugins | programs in any language show rows at items and in the overview | |
| AI | closer estimate with an AI of the user's choice, MCP server for selling, build and crafting | |
| Session | time by place, maps per hour, map history, gain of the sale tabs, past sessions with their best drop | |
| Chat and search | own texts typed with a key or from a list, stash tabs with Ctrl and the wheel | a check with Proton |

## Versions

| Version | Content | State |
| --- | --- | --- |
| 0.1 | Wayland, gamescope, automatic setup, tray menu, and everything in the column "Works" above | in testing |
| 0.2 | Windows, of which an [early version](WINDOWS.md) can be built and is being tested; publish the packages for the AUR and as Flatpak, whose files are ready | next |
| 0.3 | Damage with a new item | |
| 1.0 | Stable release for Linux | |

## Open questions

- **Tabs that are not public** need the official account interface. Grinding Gear Games has to approve every application
  for it, and says that it cannot process new ones at the moment.
- **Damage with a new item** depends on every skill, gem and passive. Only Path of Building works that out, and its program has no
  interface for others. Until then Devisio shows its result for the imported build and compares weapons.
- **Expedition and Ritual** are tested with real screenshots of others in English, German and Russian. The other languages
  still need some.
- **Crafting chances** are not published by the game. The data only tells whether a modifier can appear, so Devisio shows
  no chances.
- **GNOME** has no layer shell. The X11 overlay works there with a stand-in for the game, but nobody has played with it yet.
- **The Steam Deck's gaming mode** needs its own way to draw over the game.
- **Prices of rare items** stay rough, since only offers are public and not what was paid. Devisio learns from the offers of the
  user's own price checks which modifiers count, and sends no requests for that.
