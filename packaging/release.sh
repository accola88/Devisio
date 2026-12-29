#!/bin/sh
# Builds Devisio and publishes it as a release on GitHub, where the copies of others find it as an update.
# `--build` stops before anything is published. Raise `version` in Cargo.toml first, see README.md here.
set -eu
cd "$(dirname "$0")/.."
stop() { echo "$1" >&2; exit 1; }
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
name="devisio-linux-$(uname -m)"
out="$PWD/target/publish"

# Keeps the folders of whoever builds it out of the program
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build"
export CXXFLAGS="${CXXFLAGS:-} -ffile-prefix-map=$HOME=/build"
CARGO_TARGET_DIR="$out" cargo build --release --locked -p devisio-app
install -m755 "$out/release/devisio" "$out/$name"
[ "$("$out/$name" --version)" = "devisio $version" ] || stop "The program does not tell version $version."
if grep -qF "$HOME/" "$out/$name"; then stop "The program contains the path $HOME."; fi
sha256sum "$out/$name"
[ "${1:-}" != "--build" ] || exit 0

[ -z "$(git status --porcelain)" ] || stop "There are changes that are not committed."
git fetch -q origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || stop "Push main first."
CARGO_TARGET_DIR="$out" cargo test --release --locked --workspace
gh release create "v$version" "$out/$name" --target "$(git rev-parse HEAD)" --title "Devisio $version" --notes-file CHANGELOG.md
