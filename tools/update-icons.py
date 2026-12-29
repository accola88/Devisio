#!/usr/bin/env python3
"""Makes `data/icons.bin`, small prints of the icons of everything that fits one cell and stacks.

Devisio compares them with the stash tab for currency. Each print has 16 x 16 fields with red, green, blue and alpha. Run it after
`update-data.py`. It needs ffmpeg and asks the picture server of the game once for each icon.
"""
import concurrent.futures
import json
import pathlib
import subprocess
import urllib.request
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
SIDE = 16
KINDS = {"Currency", "SoulCore", "Omen", "MapFragment", "PinnacleKey", "VaultKey", "TowerAugment", "BrequelFruit", "AssassinCoin",
         "Breachstone", "MiscMapItem", "Incubator", "UncutSkillGem", "ExpeditionLogbook"}


def icons():
    """The names for each icon. Greater and perfect orbs have the same one as the normal orb."""
    found = {}
    for line in (ROOT / "data/en/items.ndjson").read_text().splitlines():
        item = json.loads(line)
        kind, name, icon = (item.get("craftable") or {}).get("category"), item["refName"], item["icon"]
        if kind in KINDS and item.get("w", 1) == item.get("h", 1) == 1 and icon.startswith("https://web.poecdn.com/") and name[0] != "[":
            names = found.setdefault(icon, [])
            if name not in names:
                names.append(name)
    return found


def fields(url):
    request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(request, timeout=30) as answer:
        picture = answer.read()
    command = ["ffmpeg", "-v", "error", "-i", "-", "-vf", f"scale={SIDE}:{SIDE}:flags=area", "-f", "rawvideo", "-pix_fmt", "rgba", "-"]
    out = subprocess.run(command, input=picture, capture_output=True, check=True).stdout
    assert len(out) == SIDE * SIDE * 4, url
    return out


def main():
    found = icons()
    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        prints = list(pool.map(fields, found))
    names = "\n".join("\t".join(names) for names in found.values()).encode()
    data = len(names).to_bytes(4, "little") + names + b"".join(prints)
    (ROOT / "data/icons.bin").write_bytes(zlib.compress(data, 9))
    print(f"{len(found)} icons")


if __name__ == "__main__":
    main()
