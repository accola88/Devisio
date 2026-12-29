# Writing a guide

The guides through the campaign and to the endgame bosses are JSON files, and you can write your own in the same format: for another way, a class, or a list
of bosses. In the overview under "Guides", behind the ⚙:

- "Save as a template" writes the chosen guide of Devisio to `~/.local/share/devisio/guides/campaign.json` or `bosses.json`. It never replaces a file.
- "Import" copies a guide of someone else into that folder and switches to it.
- To give yours to others, send them the file. Your progress is not in it.

```json
{
  "name": "My way",
  "about": "For version 1.0",
  "steps": [
    { "act": 1, "area": "G1_1", "place": "The Riverbank", "text": "Kill the Bloated Miller." },
    { "act": 1, "area": "G1_2", "text": "Kill Beira.", "reward": "+10% to Cold Resistance", "optional": true }
  ]
}
```

| Field | Meaning |
| --- | --- |
| `text` | what to do. The only field a step needs |
| `id` | names the step for the progress. Without one it is its number, so give ids if you change the guide later |
| `act` | the steps with the same number form a part of the way |
| `area` | the id of the area as the game writes it to its log, for example in `Generating level 1 area "G1_1"`. The guide follows the player with it |
| `place` | the name of the place. Steps of the same place one after another open and close together |
| `reward` | what the character keeps for good. Listed under "Rewards" |
| `boss` | the name of the boss who waits alone in `area`. With both, Devisio counts the fights there |
| `title` | the name of a boss without an area of its own |
| `damage` | what the boss deals, the most frequent first: `physical`, `fire`, `cold`, `lightning`, `chaos` |
| `way` | a list of texts: how to get to the boss |
| `moves` | a list of `{ "sign": "Charge", "answer": "Roll sideways" }`: what the boss does, and what to do then |
| `loot` | a list of texts: what can drop |
| `optional` | the way goes on without it. The user can hide these steps. With only such steps the guide is a collection, and none is hidden |

A guide with `moves` shows one boss at a time instead of a way. In its `area` the moves stand over the game, short enough to read in
a fight.

Each text is a text, or `{ "de": "…", "en": "…" }` for both languages.

When the player enters an area of the guide for the first time, the steps of the areas before it are ticked, except optional ones
and those in areas the player never entered. A guide has at most 2000 steps, 50 lines in each list and 1000 bytes per text.
