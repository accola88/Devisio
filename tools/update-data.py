#!/usr/bin/env python3
"""Rebuilds data/goods.json and data/mods.json after a new version of the game.

The files come from https://github.com/repoe-fork/repoe-fork.github.io (MIT), which reads them out of the game's own
data. Run it as `python3 tools/update-data.py`, or with a folder that already has the downloads.
"""

import json
import re
import sys
import tempfile
import urllib.request
from pathlib import Path

SOURCE = "https://repoe-fork.github.io/poe2/"
DATA = Path(__file__).resolve().parent.parent / "data"
EQUIPMENT_DOMAINS = {"item", "misc"}


def load(folder: Path, name: str):
    path = folder / name.replace("/", "-")
    if not path.exists():
        request = urllib.request.Request(SOURCE + name, headers={"User-Agent": "Devisio-data/1"})
        with urllib.request.urlopen(request, timeout=60) as answer:
            path.write_bytes(answer.read())
    return json.loads(path.read_text(encoding="utf-8"))


def plain(text: str) -> str:
    """The game writes `[Resistances|Cold Resistance]` for text with an explanation."""
    return re.sub(r"\[(?:[^\]|]*\|)?([^\]]*)\]", r"\1", text or "")


def write(name: str, value) -> None:
    text = json.dumps(value, ensure_ascii=False, separators=(",", ":"), sort_keys=True)
    (DATA / name).write_text(text + "\n", encoding="utf-8")
    print(f"{name}: {len(text) // 1024} KB")


def main(folder: Path) -> None:
    bases = load(folder, "base_items.min.json")
    mods = load(folder, "mods.min.json")
    german = load(folder, "German/mods.min.json")

    wearable = {k: b for k, b in bases.items() if b["domain"] in EQUIPMENT_DOMAINS and b["release_state"] != "unreleased"}
    goods = {k.removeprefix("Metadata/Items/"): b["name"] for k, b in bases.items() if b["name"] and k not in wearable}
    write("goods.json", goods)

    affixes = []
    for key, mod in mods.items():
        weights = [[w["tag"], w["weight"]] for w in mod["spawn_weights"]]
        is_affix = mod["domain"] in EQUIPMENT_DOMAINS and mod["generation_type"] in ("prefix", "suffix")
        if not is_affix or not mod.get("text") or not any(w for _, w in weights):
            continue
        other = german.get(key, {})
        affixes.append({
            "prefix": mod["generation_type"] == "prefix",
            "group": mod["groups"][0] if mod["groups"] else mod["type"],
            "level": mod["required_level"],
            "tags": weights,
            "text": [plain(mod["text"]), plain(other.get("text"))],
        })
    affixes.sort(key=lambda m: (not m["prefix"], m["group"], m["level"], m["text"]))
    used = {tag for mod in affixes for tag, _ in mod["tags"]}
    tags = {b["name"]: [t for t in b["tags"] if t in used] for b in wearable.values() if b["name"]}
    write("mods.json", {"affixes": affixes, "bases": tags})


if __name__ == "__main__":
    if len(sys.argv) > 1:
        main(Path(sys.argv[1]))
    else:
        with tempfile.TemporaryDirectory() as folder:
            main(Path(folder))
