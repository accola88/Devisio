#!/bin/sh
# Builds Devisio and installs it for the current user.
set -eu
cd "$(dirname "$0")/.."
cargo build --release --locked -p devisio-app
target="${PREFIX:-$HOME/.local}"
install -Dm755 target/release/devisio "$target/bin/devisio"
install -Dm644 crates/app/icons/devisio.png "$target/share/icons/hicolor/256x256/apps/devisio.png"
install -Dm644 packaging/devisio.desktop "$target/share/applications/devisio.desktop"
# The menu does not always have ~/.local/bin in its path
sed -i "s|^Exec=.*|Exec=$target/bin/devisio|" "$target/share/applications/devisio.desktop"
echo "Installed to $target/bin/devisio"
