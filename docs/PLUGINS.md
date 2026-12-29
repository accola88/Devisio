# Writing a plugin

A plugin is a program that Devisio starts and talks to with lines of JSON. It can be written in any language. It can show rows
below the price of an item, rows in the overview, and short messages. It cannot press keys, trade or change data of Devisio
through this interface.

**A plugin runs with all the rights of your user.** Devisio does not lock it in. Only switch on plugins you trust. None runs until
you switch it on, and the overview shows the command of each one before. When the command in `plugin.json` changes later,
the plugin does not start until you switch it off and on again.

## Install

Put the folder of the plugin into `~/.local/share/devisio/plugins/`, for example the one in [example-plugin](example-plugin). Then
switch on the module "Plugins" in the settings and the plugin itself in the overview under "Plugins".

## plugin.json

| Field | Meaning |
| --- | --- |
| `name` | shown to the user |
| `about` | one sentence on what it does, optional |
| `command` | the program and its arguments as a list. With a slash it is a file in the folder of the plugin. The plugin runs in its own folder |
| `events` | what it wants to know: `item`, `prices`, `area` |

## What the plugin reads

One JSON object per line on the standard input. Unknown fields and events can be added at any time, so ignore them. The input ends
when the plugin has to stop. It then has two seconds.

| `event` | Fields |
| --- | --- |
| `hello` | always first: `version` of this interface (now 1), `language` (`de` or `en`), `league`, which is `null` until Devisio knows it |
| `item` | the user checked an item: `number`, `league`, `name`, `english`, `base`, `category`, `rarity`, `text` as the game copied it |
| `prices` | the prices of the item with this `number`, in Exalted Orbs: `fair` and, from listings, `quick`, `high`, `sellers`, `reliability`. `source` is `listings` or `trades`. A price is `null` if there are too few sellers |
| `area` | the player entered an area: `id` and `level`. Only if the user allows Devisio to read the log |

`prices` comes again when the user searches the same item with other filters.

## What the plugin writes

One JSON object per line on the standard output. Write out each line at once (`flush`).

| `show` | Fields |
| --- | --- |
| `item` | `number` of the item and `rows`, shown below its price. Ignored when the user has checked another item since |
| `tab` | `rows`, shown in the overview until the next ones |
| `notice` | `text`, a short message |

A row has `left`, `right` and `color`, all optional. Colours are `good`, `warn`, `bad`, `bright` and `dim`.

```json
{"show": "item", "number": 7, "rows": [{"left": "Rank in this session", "right": "1 of 4", "color": "good"}]}
```

## Limits

- 60 rows, 300 characters per text, 64 KiB per line and 100 lines in 10 seconds. Whoever writes more is stopped.
- If a plugin does not read its input, it loses events once 32 are waiting.
- What it writes to the standard error output ends up in the log of Devisio.
- A plugin that ends stays off until the user switches it on again or Devisio starts again.

## Rules

The [terms of Grinding Gear Games](https://www.pathofexile.com/legal/terms-of-use-and-privacy-policy) hold for plugins too: do not
automate the game, do not read its memory, and keep to the request limits of its websites. poe.ninja asks programs not to use its
interface directly.
