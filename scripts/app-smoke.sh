#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Starts NWN Bake (the app) off screen, under Xvfb, and saves a picture of its window: that it starts, finds the game in its
# settings, opens a module and draws it. Linux only; needs Xvfb, dbus-run-session and ffmpeg.
#
# Usage: scripts/app-smoke.sh <nwn-bake-app> <module> <game root> <user folder or -> <seconds> <out.png> [screen]
#   screen: what NWN_BAKE_APP_SCREEN opens at once (module, atlas, area/<resref>, publish); module by default.
# The app's settings and cache go in a folder of their own, APP_SMOKE_HOME or <out>.home, kept so a second run finds its cache.
set -euo pipefail
app=$(realpath "$1") module=$2 root=$3 user=$4 wait=$5 out=$6 screen=${7:-module}
home=${APP_SMOKE_HOME:-"${out%.png}.home"}
mkdir -p "$home/config/io.github.plenarius.nwnbake" "$home/cache"
user_json=null
[[ "$user" != - ]] && user_json="\"$user\""
settings="$home/config/io.github.plenarius.nwnbake/settings.json"
if [[ ! -f "$settings" ]]; then
    printf '{"root": "%s", "user": %s, "jobs": 8, "cache_mb": 1024, "recent": []}\n' "$root" "$user_json" > "$settings"
fi
display=:$((90 + RANDOM % 100))
Xvfb "$display" -screen 0 1440x900x24 -nolisten tcp &
xvfb=$!
trap 'kill "$xvfb" 2> /dev/null || true' EXIT
sleep 1
log="${out%.png}.log"
DISPLAY=$display XDG_CONFIG_HOME="$home/config" XDG_CACHE_HOME="$home/cache" NWN_BAKE_APP_SCREEN=$screen WEBKIT_DISABLE_DMABUF_RENDERER=1 \
    dbus-run-session -- "$app" "$module" > "$log" 2>&1 &
pid=$!
sleep "$wait"
ffmpeg -loglevel error -y -f x11grab -video_size 1440x900 -i "$display" -frames:v 1 "$out"
kill "$pid" 2> /dev/null || true
wait "$pid" 2> /dev/null || true
grep -q "window: tauri://localhost/index.html" "$log" || { echo "the window didn't load its page (see $log)" >&2; exit 1; }
echo "$out ($(grep -c '' "$log") lines in $log)"
