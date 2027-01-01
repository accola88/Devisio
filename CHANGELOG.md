# Changes

## 0.1.2 (2027-01-01)

- A price check no longer fails when the trade site finds the search too complex, as with the exact search for a weapon with many
  modifiers. Devisio then goes on without what matters least, and tells below the price what it left out.
- After a limit of the trade site a price check goes on by itself as soon as the site allows it. Before, the item stayed without a
  price until you searched again. Once you close the window or switch Devisio off, it no longer searches.
- After a change of the league the open price window searches again. Before, the price of the old league stayed there, and could
  be noted for the new one.
- The comparison with the item you wear counts what both the base and the modifiers give, lists what the new item lacks, and
  compares uniques with rare items the right way.
- The values of uniques, such as their armour, count in the overview of an item. The roll of modifiers where less is better no
  longer stands the wrong way round.
- On X11 and on GNOME without gamescope a click or the wheel in the price window no longer closes it.
- Two starts at the same moment, or a start right after the end, leave exactly one Devisio running.
- The time of a session and the open map are kept when the computer shuts down or Devisio ends without a word.
- A start without a network recovers by itself also while the log of the game is busy, and the lists of the trade site are renewed
  while Devisio runs for days.
- Large prices have a separator for thousands, and number fields show the decimal sign of your language.
- On Windows the arrow keys and fine wheels work in the game, and Claude Code from npm is found. The installer and the uninstaller
  ask you to close a Devisio that still runs, such as the server for AI programs, instead of leaving half a program behind.

## 0.1.1 (2026-12-31)

- There is an early version for Windows to test, as an installer or as a folder to unpack. Its windows leave
  the graphics card and the keyboard to the game, and hide while another program is in front of it. That is not proven with the real
  game yet.
- The whole currency tab counts for your wealth with one key: open it in your stash and press `F6`. Devisio reads what lies in
  each cell and how many, also in the free cells at the bottom, and tells what it could not read. A cell under a window of the
  game stays as it was. It works at every resolution; below 1080p more cells stay unread.
- The price window shows the item like the game does, with the tier and the roll of each modifier, below it the estimated price in
  several currencies, and the offers as a table. Crafting, changing sockets and quality, comparing and related items have tabs.
- The fields for the limits of the search stand right beside the price window, each next to its line of the item, and fold away with
  one click. You can choose the rarity that Devisio searches.
- A click on the estimated price shows it in other currencies. After a change of the search the old price turns pale, and one button
  brings back what Devisio suggested.
- Three ways to search with one click: what sets the price, exactly this item, or only its base. You can also choose whether the
  items may be corrupted.
- The search page lists the last 20 items you checked. A click opens one again.
- The stopwatch has one place now, as a widget with its keys. It no longer stands in the line with the experience, and starting it
  with its key shows it. The session is one widget with a short and a full view.
- Prices show the currency pictures of the game. Devisio loads the ten of them once from the server of the game and keeps them.
- Less text, faster to read:
  - The guide to the endgame bosses shows one boss at a time, with the way, the fight and the loot apart. In the fight each attack
    stands beside what to do then, and in the arena only that lies over the game, whatever guide you chose.
  - The guide through the campaign shows the act you are in, area by area. Only your area is open.
  - Each page of the overview has its explanation and its keys behind a question mark.
  - The menu of the overview has four groups.
- A checked waystone keeps a green, yellow or red frame in your inventory or stash, so you can go through several and see which
  ones are too dangerous for you. The frame goes when you move the waystone or close the window. The price check does it too.
- The ratings of waystone modifiers are set with one click each. Two of them told the opposite.
- Waystone modifiers you look for can be marked as wanted, in green. Three profiles, I to III, keep ratings of their own, for example
  for each character, and change with one click. Importing from Kalandra takes over all three.
- "End session" works without maps or loot too, for example in the campaign. Sessions of a minute or more are kept, and each
  past one opens with a click or from the list at the top.
- A single odd deal on the currency exchange no longer sets the price of rarely traded goods. A cheap essence could show 175
  Divine Orbs. Where players pay very different prices with different currencies, Devisio no longer calls the price very reliable.
- Rare items are searched more like buyers do, after the newest rules of Kalandra: modifiers that no build uses together, such as
  attack damage and cast speed on one ring, are no longer searched at once. An attribute of the best tier on a ring, Mana of the
  best tier on armour with Energy Shield and the item rarity of the base now count.
- Energy Shield and Mana on Kill on jewels and the cooldown recovery of an item now count for the search. A good Sapphire could show
  a price of 1 Exalted Orb.
- When a search for a rare item finds too many, Devisio adds what else buyers want, in an order of its own for each type of item, and
  ticks it in the price window. The cheapest of thousands are much worse items: a Sapphire that sold for 2,813 Exalted Orbs showed 1.
  What you choose yourself is searched just so.
- The price of a rare item counts as uncertain when more than 250 are found or when the offers lie more than twice apart. Of 97 sold
  items, 8 % of the prices without that mark were off by more than 5 times, and 38 % of those with it.
- The price window tells what most rare items like yours were sold for. The offers lie closer together than what buyers paid: only 29 %
  of the sales were between the quick and the high price.
- A bad tier is no longer searched beside two good modifiers, since buyers do not pay for it. A Crimson Amulet that sold for 1,389
  Exalted Orbs showed 15,886, now 5,542.
- Maximum Quality on rings and amulets is ticked from the start, and one click takes it out of the search. A Gold Ring that sold
  for 36,944 Exalted Orbs showed 401.
- This order adjusts itself. From the offers that your own price checks bring anyway, Devisio learns what each modifier adds to
  the price of that type of item, so it follows the market, balance changes and new modifiers. It sends no request for that and
  keeps no offers, only sums on your computer. A modifier moves only when enough offers show it clearly, what is old counts less
  and less, and a new league starts with a quarter of the knowledge of the last one.
- A Mageblood that has the same legacy twice gets a price. A unique that no other copy equals is compared by its name at last.
- Where the trade site has 10,000 items or more like a rare one, Devisio calls the price a rough one, since the cheapest of so many
  tell little.
- On GNOME with Wayland Devisio never found the game, because it waited for a server that does not answer. When GNOME asks for
  permission to send the copy command, Devisio now says so.
- The session overview is a widget of its own.
- Each widget can have a key that shows and hides it while you play, under "Widgets" in the overview.
- Prices on the items (`F6`) come faster at high resolutions, since gamescope no longer has to pack the picture first.
- Devisio gives memory back when you close the overview or the settings.
- It sleeps while nothing happens, instead of looking at the keyboard 30 times a second.
- A warning in the settings when two things have the same hotkey.
- The pages for pictures and gear fit into the window.
- `Enter`, `Backspace` and `Escape` in a number field of the price window no longer count as keys in the game, which closed the
  window. `Enter` searches again, and the game gets none of them.
- A Megalomaniac gets a price, by its passives.
- The totals of an item, such as Energy Shield and Armour, have the words of the game in all nine languages.
- After a search that failed the window no longer shows the price of the search before, and the last checked items keep the price
  that Devisio suggested.
- What lies in the free cells of the currency tab counts once for your wealth, also after you checked its price there.
- One currency picture that does not load no longer keeps the others away.
- A long list of widgets scrolls. The keys of the stopwatch need the widgets switched on.

## 0.1.0 (2026-12-29)

The first version. The [README](README.md) lists what it does.

Last added:

- Updates: Devisio looks for a new version once a day and installs it with one click, after it checked the file. Under
  "General" in the settings you can switch that off or look yourself.
- A key for waystones (not set at first, under "Maps" or in the settings) shows how dangerous one is, without a price
  search. A click on a line changes what you think of it.
- The search finds anointments by the passive or by the liquids you have, with the order of the liquids and their price
  together. A click opens the passive on PoE2DB.
- "Atlas and bosses" under "Maps": all maps by area level and your fights against the endgame bosses, with deaths and times.
- Several note sheets, each with a name and its own widget.
- The search and your own pictures as widgets.
- Widgets: notes, stopwatch, session, wealth and your texts can stay open over the game. Drag them by the title, change the
  size at the corners, and they snap to the edges of the game. A locked widget lets the mouse through. All are off until you
  pin one, and "Widgets" in the settings switches the whole part off.
- "Paste an item" in the search checks the price of a copied item text, for example from a chat.
- Links to PoE2DB, the wiki and, for items in English, Craft of Exile in the price window.
- A click on "Session", "24 h" or "7 days" in the wealth shows which currencies became more or fewer.
- A real overview of your wealth, for each league on its own: the total, how it changed in a day, a week and this session,
  a chart, what it is made of, and lists of your currency and of the items you checked. A stack of currency counts as soon
  as you check its price in the stash, and "To wealth" in the price window takes it out again. Newly entered currency does
  not count as a gain.
- The price window names the runes in an item with their price, counts its sockets, and marks what comes from a rune. A
  modifier of a rune is always shown and never searched for by itself, since hardly any listing has the same one.
- Prices stay with their stash tab: after one press of `F6` they come back when you change tabs with the mouse, and a new
  price appears at once. They always lie at the lower edge of the whole item.
- A hotkey for the overview (`Shift+F3`).
- The units of number fields are inside the fields, so all fields of a page line up.
- The session shows where the time went (maps, towns, trials, hideout), maps per hour, the average time and loot of a map, a
  list of all maps, and what your sale tabs gained since the start. After half an hour without the game a new one starts.
- Your own chat commands and stash searches, each with a hotkey or from a list over the game. Devisio types them.
- Ctrl and the mouse wheel change the tab of the stash.
- More filters for a price: the age of the offers, the currency, and only the base.
- A first page that helps to set Devisio up, and a search field in the settings.
- A warning when the game uses the key of a hotkey itself.
- Size, colour and lowest value of the prices on items.
- Prices on items look like in Kalandra: a strip with the price at the lower edge of the item.
- Prices between 2 Chaos Orbs and 1 Divine Orb are shown in Chaos Orbs, as sellers ask for them.
- "Only what is worth selling" in the stash, with the range of the price.
- A message when a currency reaches the price you wish.
- What is in your public tabs counts for your wealth.
- A guide to 15 bosses of the endgame. In the arena it shows the fight over the game.
- The windows have a slim title bar with buttons to minimize, maximize and close.
- Two more looks besides the brown and gold one: "Epic" with stone, bronze and a golden title plate, and "Muted" in quiet greys.
- "To wealth" in the window of a currency takes over the amount of the stack.
- The settings can hide the prices on items, and delete them all.
- "+?" next to a modifier shows how much less the item would cost without it. Below the cursor it tells what the item would
  still cost, and that such amounts do not add up. Items below 5 Exalted Orbs do not offer it.
- The interface in French, Spanish, Brazilian Portuguese, Russian, Japanese, Korean and Traditional Chinese. An AI wrote
  these translations, so corrections are welcome. The guides are only in English and German.

Fixed:

- The hint to press `F6` closed the price window at the first price check of a tab.
- Unidentified magic and rare items got the price of the cheapest unidentified item of their kind. Now the base, the item
  level and a tier from 5 on count. Charms with quality are compared with such charms, magic tablets with magic ones.
- Corrupted gems and logbooks got the price of the currency exchange, which does not trade them like that.
- With sellers who are not instant, a price that many of them fake no longer counts as sure.
- Goods with hardly any trade are marked with "≈", also on the item, and ring no alarm. The watch list shows no change when
  one of the two prices came from other items.
- After the clock was set back, Devisio forgot how many requests it had sent.
- `Shift+F3` could check a price as well in some gamescope setups.
- Loading a profile no longer switches the reading of the log or the plugins on again. A plugin only starts with the command
  that the list showed when you switched it on.
- Hilda's camp counted as a map, and the time in a trial could count for the map before it.
- A resistance above its limit was labelled "Over the game" in the gear tab.
- Devisio looked at the game again and again to keep the prices on items up to date. Grinding Gear Games allows one look for
  each key press, so now only the key for the prices takes a picture, one each time. Press it again after you changed the tab.
- Prices on items stayed for a moment after a change to another tab or panel. Now they are gone with the click. The items have
  no frames any more.
- Magic items, jewels and uniques with special or corrupted modifiers could get the price of plain ones. Now these modifiers
  are searched, and when that is not possible, the price is marked as uncertain, also on the item.
- A magic item with a modifier of the best tier is compared with magic items only.
- Goods that are rarely traded followed a new price too slowly, and old trades counted as a sure price.
- What you sell yourself no longer counts in the estimate.
- The names and tiers of modifiers are read in the French game, and fractured ones in the Spanish game.
- The clock of a map stops when the game closes, and quitting Devisio keeps the open map.
- Loading a profile no longer takes back your texts and alarms. An alarm only rings for the league it was made in.
- Lists keep their place when new prices come in, and a wish price is no longer closed while you type.
- A plugin whose command changed does not start until you switch it on again. A key for an AI is only sent encrypted, or to
  this computer.
- After a start Devisio knows the league at once, also while the trade site refuses requests.
- A unique with high rolls got the price of the worst copies. Now it is compared with others that have such rolls too.
- Many price checks in a short time made the trade site block everything for ten minutes. Devisio now keeps the
  anonymous session that the site gives it, and allows 55 requests in five minutes, which is about 18 price checks.
  Prices in the background leave half of them to you.
- A price check needs one request less when the first ten sellers ask nearly the same.
- The keyboard stood still in the game after a hotkey was pressed twice quickly while the game copied nothing.
- Prices found for one league or account could end up with another after a change.
- One item the trade site refuses no longer holds up all others.
- A price that only few players paid no longer hides what sellers ask.
- The price of a change you only try no longer sticks to the real item.
- Sales are summed up in Divine Orbs with the rate of their day.
