"""An example for a plugin of Devisio. It keeps the prices of this session and tells how an item ranks among them."""

import json
import sys

names, prices, areas = {}, {}, 0


def show(kind, **what):
    print(json.dumps({"show": kind, **what}), flush=True)


for line in sys.stdin:
    event = json.loads(line)
    kind = event["event"]
    if kind == "hello":
        show("tab", rows=[{"left": "No prices yet", "color": "dim"}])
    elif kind == "area":
        areas += 1
    elif kind == "item":
        names[event["number"]] = event["name"]
    elif kind == "prices" and event["fair"] is not None:
        number = event["number"]
        prices[number] = event["fair"]
        ranking = sorted(prices, key=prices.get, reverse=True)
        place = ranking.index(number) + 1
        color = "good" if place == 1 else "dim"
        show("item", number=number, rows=[{"left": "Rank in this session", "right": f"{place} of {len(ranking)}", "color": color}])
        best = [{"left": names.get(n, "?"), "right": f"{prices[n]:.0f} ex"} for n in ranking[:10]]
        show("tab", rows=[{"left": "Areas entered", "right": str(areas)}, *best])
