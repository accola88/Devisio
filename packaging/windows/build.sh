#!/bin/sh
# Builds Devisio for Windows in a container: a folder that runs without an installation, as a zip file, and an
# installer.
# `--test` also builds the tests, to run them on Windows.
set -eu
cd "$(dirname "$0")/../.."
docker build -q -t devisio-windows packaging/windows >/dev/null
mkdir -p target/windows
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/src:ro" -v "$PWD/target/windows:/out" -w /src devisio-windows sh packaging/windows/inside.sh "$@"
