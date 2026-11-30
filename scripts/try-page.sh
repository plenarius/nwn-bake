#!/bin/sh
# SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Makes the handbook site's /try/ page: NWN Bake in the browser (docs/app.md, "In a browser"), the app's page with nwn-bake for
# WASI beside it. No release carries nwn-bake.wasm yet, so it is built here (scripts/build-wasm.sh). The page uses no threads,
# so it needs no cross-origin isolation headers, which GitHub Pages can't send.
# Usage: scripts/try-page.sh OUT     (OUT: the folder to make, such as site/try after `mkdocs build`)
set -eu
[ $# -eq 1 ] || { sed -n '/^# Usage/p' "$0" >&2; exit 2; }
cd "$(dirname "$0")/.."
scripts/build-wasm.sh
scripts/pack-browser.sh "$1"
