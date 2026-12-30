# Everything that builds Devisio for Windows on Linux: Rust, the MinGW compiler and Qt for Windows.
FROM registry.fedoraproject.org/fedora:45
RUN dnf -y install --setopt=install_weak_deps=False \
      rust cargo rust-std-static-x86_64-pc-windows-gnu \
      mingw64-gcc-c++ mingw64-qt6-qtbase mingw64-qt6-qtdeclarative mingw64-qt6-qtsvg \
      qt6-qtbase-devel qt6-qtdeclarative-devel gcc gcc-c++ cmake nasm perl zip findutils mingw32-nsis \
 && dnf clean all
# The Qt for Windows here is built without zstd, which this tool would pack the pictures and QML files with
RUN rcc=$(readlink -f /usr/lib64/qt6/libexec/rcc) && mv "$rcc" "$rcc.real" \
 && printf '#!/bin/sh\nexec "%s.real" --no-zstd "$@"\n' "$rcc" > "$rcc" && chmod +x "$rcc"
