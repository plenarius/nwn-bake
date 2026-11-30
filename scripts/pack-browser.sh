#!/bin/sh
# SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Packs NWN Bake for the browser (docs/DESIGN-app.md, decision 6): the app's page (app/ui, browser_wasi_shim in it) with
# nwn-bake.wasm beside it, one folder any static host can serve as it is. Needs scripts/build-wasm.sh's output.
# Usage: scripts/pack-browser.sh [DIR] (default target/browser)
set -eu
cd "$(dirname "$0")/.."
out=${1:-target/browser}
wasm=target/wasm32-wasip1/wasm/nwn-bake.wasm
[ -f "$wasm" ] || { echo "no $wasm: run scripts/build-wasm.sh first" >&2; exit 1; }
rm -rf "$out"
mkdir -p "$out"
cp -R app/ui/. "$out/"
cp "$wasm" "$out/nwn-bake.wasm"
cp LICENSE "$out/LICENSE"
ls -l "$out" "$out/nwn-bake.wasm"
