# Writing a guide

The guides through the campaign and to the endgame bosses are JSON files, and you can write your own in the same format: for another way, a class, or a list
of bosses. In the overview under "Guides", part "Settings and own guides":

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
| `act` | a headline for the steps with the same number |
| `area` | the id of the area as the game writes it to its log, for example in `Generating level 1 area "G1_1"`. The guide follows the player with it |
| `place` | the name of the place, only shown |
| `reward` | what the character keeps for good. Listed under "Permanent rewards" |
| `optional` | the way goes on without it. The user can hide these steps. With only such steps the guide is a collection, and none is hidden |

`name`, `about`, `place`, `text` and `reward` are a text, or `{ "de": "…", "en": "…" }` for both languages.

When the player enters an area of the guide for the first time, the steps of the areas before it are ticked, except optional ones
and those in areas the player never entered. A guide has at most 2000 steps and 1000 bytes per text.
