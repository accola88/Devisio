#!/bin/sh
# Builds Devisio for Linux and Windows and publishes it as a release on GitHub, where the copies of others find it as an update.
# `--build` stops before anything is published. Raise `version` in Cargo.toml first, see README.md here.
set -eu
cd "$(dirname "$0")/.."
stop() { echo "$1" >&2; exit 1; }
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
name="devisio-linux-$(uname -m)"
out="$PWD/target/publish"

# What gets published has to be the commit that gets the tag
commit=$(git rev-parse HEAD)
check() {
    [ -z "$(git status --porcelain)" ] || stop "There are changes that are not committed."
    [ "$(git rev-parse HEAD)" = "$commit" ] || stop "There is a new commit since the start."
    git fetch -q origin main
    [ "$commit" = "$(git rev-parse origin/main)" ] || stop "Push main first."
}
[ "${1:-}" = "--build" ] || check

# Keeps the folders of whoever builds it out of the program
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build"
export CXXFLAGS="${CXXFLAGS:-} -ffile-prefix-map=$HOME=/build"
CARGO_TARGET_DIR="$out" cargo build --release --locked -p devisio-app
install -m755 "$out/release/devisio" "$out/$name"
[ "$("$out/$name" --version)" = "devisio $version" ] || stop "The program does not tell version $version."
if grep -qF "$HOME/" "$out/$name"; then stop "The program contains the path $HOME."; fi
sha256sum "$out/$name"
./packaging/windows/build.sh
setup="target/windows/Devisio-Setup-$version.exe"
folder="target/windows/devisio-windows-x86_64"
if grep -qF "$HOME/" "$folder/devisio.exe"; then stop "The program for Windows contains the path $HOME."; fi

# What is new in this version, below what to download
notes="$out/notes.md"
sed '/^# /d' packaging/release-notes.md > "$notes"
awk -v v="$version" '/^## /{ on = index($0, "## " v " ") == 1; next } on' CHANGELOG.md >> "$notes"
grep -q '^- ' "$notes" || stop "CHANGELOG.md tells nothing about version $version."
[ "${1:-}" != "--build" ] || exit 0

CARGO_TARGET_DIR="$out" cargo test --release --locked --workspace
check
gh release create "v$version" "$out/$name" "$setup" "$folder.zip" --target "$commit" --title "Devisio $version" --notes-file "$notes"
