"""Writes packaging/flatpak/cargo-sources.json from Cargo.lock, since a Flatpak is built without the internet.

Run it after each change of Cargo.lock: python3 tools/cargo-sources.py
"""

import json
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONFIG = """[source.vendored-sources]
directory = "cargo/vendor"

[source.crates-io]
replace-with = "vendored-sources"
"""

sources = []
for package in tomllib.loads((ROOT / "Cargo.lock").read_text())["package"]:
    source = package.get("source")
    if source is None:
        continue  # A part of Devisio
    if not source.startswith("registry+"):
        raise SystemExit(f"{package['name']} comes from {source}, which this script does not know")
    name = f"{package['name']}-{package['version']}"
    checksum = package["checksum"]
    sources.append({
        "type": "archive",
        "archive-type": "tar-gzip",
        "url": f"https://static.crates.io/crates/{package['name']}/{name}.crate",
        "sha256": checksum,
        "dest": f"cargo/vendor/{name}",
    })
    sources.append({
        "type": "inline",
        "contents": json.dumps({"package": checksum, "files": {}}),
        "dest": f"cargo/vendor/{name}",
        "dest-filename": ".cargo-checksum.json",
    })
sources.append({"type": "inline", "contents": CONFIG, "dest": "cargo", "dest-filename": "config.toml"})
target = ROOT / "packaging/flatpak/cargo-sources.json"
target.write_text(json.dumps(sources, indent=1) + "\n")
print(f"{len(sources) // 2} crates in {target.relative_to(ROOT)}")
