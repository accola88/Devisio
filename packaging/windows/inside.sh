#!/bin/sh
# Runs in the container of `build.sh`.
set -eu
export HOME=/out/home CARGO_HOME=/out/cargo CARGO_TARGET_DIR=/out/build
target=x86_64-pc-windows-gnu
system=/usr/x86_64-w64-mingw32/sys-root/mingw
export QMAKE=/usr/bin/x86_64-w64-mingw32-qmake-qt6
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-g++ AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-g++
mkdir -p "$HOME"
cargo build --release --locked --target $target -p devisio-app
if [ "${1:-}" = "--test" ]; then
  cargo test --release --locked --target $target --workspace --no-run
fi

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
name="devisio-windows-x86_64"
folder="/out/$name"
rm -rf "$folder" "$folder.zip"
mkdir -p "$folder/qml/QtQuick" "$folder/platforms" "$folder/imageformats" "$folder/styles" "$folder/licenses"
cp "/out/build/$target/release/devisio.exe" LICENSE "$folder"
cp LICENSES/* crates/app/fonts/*.txt "$folder/licenses"
# The editor of older Windows versions needs its own line ends
sed 's/$/\r/' packaging/windows/README.txt > "$folder/README.txt"
qt="$system/lib/qt6"
cp "$qt/plugins/platforms/qwindows.dll" "$folder/platforms"
# Without it the menu of the tray looks like that of Windows 95
cp "$qt/plugins/styles/qmodernwindowsstyle.dll" "$folder/styles"
for kind in qgif qico qjpeg qsvg; do cp "$qt/plugins/imageformats/$kind.dll" "$folder/imageformats"; done
# Only the parts of Qt Quick that Devisio imports
cp -r "$qt/qml/QtQml" "$folder/qml"
cp "$qt"/qml/QtQuick/qmldir "$qt"/qml/QtQuick/*.dll "$folder/qml/QtQuick"
for part in Controls Layouts Templates Window; do cp -r "$qt/qml/QtQuick/$part" "$folder/qml/QtQuick"; done
for style in Fusion Imagine Material Universal FluentWinUI3 Windows; do rm -rf "$folder/qml/QtQuick/Controls/$style"; done
find "$folder/qml" \( -name '*.qmltypes' -o -name '*.debug' -o -name '*.a' \) -delete

# All libraries that these need, and what those need
needs() { x86_64-w64-mingw32-objdump -p "$1" | sed -n 's/^\tDLL Name: //p'; }
while :; do
  added=0
  for file in $(find "$folder" -name '*.exe' -o -name '*.dll'); do
    for need in $(needs "$file"); do
      if [ -e "$system/bin/$need" ] && [ ! -e "$folder/$need" ]; then
        cp "$system/bin/$need" "$folder"
        added=1
      fi
    done
  done
  [ $added = 1 ] || break
done
# What these libraries are, where their source is, and their licences
list="$folder/licenses/LIBRARIES.txt"
printf 'The libraries beside devisio.exe are unchanged builds of Fedora. You may replace them by your own.\nThe source of each: https://src.fedoraproject.org/rpms/ and the name, and https://koji.fedoraproject.org for the version.\n\n' > "$list"
for file in $(find "$folder" -name '*.dll'); do
  own=$(find "$system" -name "$(basename "$file")" -type f 2>/dev/null | head -n 1)
  rpm -qf --qf '%{NAME}\n' "$own"
done | sort -u | while read -r package; do
  rpm -q --qf '%{SOURCERPM}: %{LICENSE}\n' "$package" >> "$list"
  { rpm -qL "$package"; rpm -qd "$package" | grep -iE 'licen[sc]e|copying'; } | sort -u | while read -r text; do
    [ -f "$text" ] || continue
    mkdir -p "$folder/licenses/$package"
    cp "$text" "$folder/licenses/$package"
  done
done
# These packages come without the text, which the ones for Linux have, and zlib its header
mkdir -p "$folder/licenses/mingw64-openssl" "$folder/licenses/mingw64-bzip2" "$folder/licenses/mingw64-zlib"
cp /usr/share/licenses/openssl-libs/* "$folder/licenses/mingw64-openssl"
cp /usr/share/licenses/bzip2-libs/* "$folder/licenses/mingw64-bzip2"
sed -n '1,/^\*\/$/p' "$system/include/zlib.h" > "$folder/licenses/mingw64-zlib/zlib.h.txt"
{ head -n 3 "$list"; tail -n +4 "$list" | sort -u; } > "$list.new"
mv "$list.new" "$list"
printf '[Paths]\nPrefix = .\nPlugins = .\nQmlImports = qml\n' > "$folder/qt.conf"
setup="/out/Devisio-Setup-$version.exe"
rm -f /out/Devisio-Setup-*.exe
makensis -V2 -NOCD -DVERSION="$version" -DFOLDER="$folder" -DOUT="$setup" packaging/windows/installer.nsi
(cd /out && zip -qr "$name.zip" "$name")
echo "Devisio $version for Windows: target/windows/$name.zip, $(du -sh "$folder.zip" | cut -f1)"
echo "The same as one file to install: target/windows/$(basename "$setup"), $(du -sh "$setup" | cut -f1)"
sha256sum "$folder.zip" "$setup"
