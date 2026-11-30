#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Checks an installer of NWN Bake, the app (.github/workflows/release.yml): installs it as a person would, starts the installed app
# on the made-up fixture (its game, user folder and fx.mod, from `cargo run -p nwn-bake --example fixture`), and waits for the
# atlas job the app starts when a module opens to draw every area into the app's cache folder. So the library runs inside the
# installed, signed app. Uninstalls and removes what it wrote, whether the check passes or not.
#
#   scripts/installer-smoke.sh <installer: the NSIS .exe, the .dmg, the .deb or the .AppImage> <fixture folder> [seconds] [shot.png]
#
# With INSTALLER_SMOKE_SIGNED=1 (a version tag's build) the signatures must hold as well: Authenticode on the installer, the
# program and the uninstaller on Windows; on macOS Gatekeeper must accept the app and the .dmg, each with Apple's ticket stapled.
# On Linux it needs a display: without one it runs itself again under xvfb-run, with a session bus.
set -euo pipefail

installer=${1:?usage: installer-smoke.sh <installer> <fixture folder> [seconds] [shot.png]}
fixture=${2:?usage: installer-smoke.sh <installer> <fixture folder> [seconds] [shot.png]}
wait=${3:-180}
shot=${4:-}

if [ "$(uname -s)" = Linux ] && [ -z "${DISPLAY:-}" ]; then
    exec xvfb-run -a -s "-screen 0 1440x900x24" dbus-run-session -- "$0" "$@"
fi
abs() { case "$1" in /* | [A-Za-z]:*) echo "$1" ;; *) echo "$PWD/$1" ;; esac }
installer=$(abs "$installer")
fixture=$(abs "$fixture")
[ -f "$installer" ] || { echo "installer-smoke: no installer at $installer" >&2; exit 1; }
[ -f "$fixture/fx.mod" ] || { echo "installer-smoke: no fixture (fx.mod) in $fixture" >&2; exit 1; }

scratch=$(mktemp -d)
id=io.github.plenarius.nwnbake
# The app's settings and cache folders (Tauri's app_config_dir and app_cache_dir): in the scratch folder where the system lets
# them be moved, else the runner's own, which must not exist yet.
case "$(uname -s)" in
    Linux)
        export XDG_CONFIG_HOME="$scratch/config" XDG_CACHE_HOME="$scratch/cache"
        config="$XDG_CONFIG_HOME/$id" cache="$XDG_CACHE_HOME/$id"
        ;;
    Darwin) config="$HOME/Library/Application Support/$id" cache="$HOME/Library/Caches/$id" ;;
    *)
        config="$(cygpath -u "$APPDATA")/$id" cache="$(cygpath -u "$LOCALAPPDATA")/$id"
        # (The app reads the folders as Windows paths.)
        fixture=$(cygpath -m "$fixture")
        ;;
esac
for d in "$config" "$cache"; do [ ! -e "$d" ] || { echo "installer-smoke: $d is there already" >&2; exit 1; }; done
mkdir -p "$config"
printf '{"root": "%s", "user": "%s", "jobs": 2, "cache_mb": 512, "recent": []}\n' "$fixture/game" "$fixture/user" >"$config/settings.json"

signed=${INSTALLER_SMOKE_SIGNED:-}
log="$scratch/out.log"
pid=
uninstall=:
exe=
exe_name=
inner=

stop() {
    [ -z "$pid" ] || kill "$pid" 2>/dev/null || true
    # (On Windows with its WebView2 processes, which hold files in the cache folder until they end.)
    case "${OSTYPE:-}" in msys* | cygwin*) [ -z "$exe_name" ] || taskkill //F //T //IM "$exe_name" >/dev/null 2>&1 || true ;; esac
    [ -z "$exe_name" ] || pkill -x "$exe_name" 2>/dev/null || true
    [ -z "$pid" ] || wait "$pid" 2>/dev/null || true
}
finish() {
    status=$?
    stop
    echo "--- the app's output:"
    cat "$log" 2>/dev/null || echo "(none)"
    $uninstall || true
    for _ in 1 2 3 4 5; do rm -rf "$scratch" "$config" "$cache" 2>/dev/null && break; sleep 2; done
    rm -rf "$scratch" "$config" "$cache" || echo "installer-smoke: couldn't remove everything it wrote" >&2
    exit "$status"
}
trap finish EXIT

case "$installer" in
    *.exe)
        # Per user, with no administrator: %LOCALAPPDATA%\NWN Bake. (//S: Git's bash would turn /S into a path, and the
        # installer would wait for clicks.)
        timeout 300 "$installer" //S
        dir="$(cygpath -u "$LOCALAPPDATA")/NWN Bake"
        for f in "$dir"/*.exe; do case "$f" in *uninstall.exe) ;; *) exe=$f ;; esac; done
        uninstall() { timeout 120 "$dir/uninstall.exe" //S; }
        uninstall=uninstall
        [ -f "$dir/THIRD-PARTY-LICENSES.html" ] || { echo "installer-smoke: no THIRD-PARTY-LICENSES.html beside the program" >&2; exit 1; }
        for f in "$installer" "$exe" "$dir/uninstall.exe"; do
            status=$(powershell -NoProfile -Command "(Get-AuthenticodeSignature '$(cygpath -w "$f")').Status" | tr -d '\r')
            echo "Authenticode, $(basename "$f"): $status"
            [ -z "$signed" ] || [ "$status" = Valid ] || { echo "installer-smoke: $(basename "$f") isn't validly signed" >&2; exit 1; }
        done
        ;;
    *.dmg)
        hdiutil attach -nobrowse -readonly -mountpoint "$scratch/dmg" "$installer" >/dev/null
        ditto "$scratch/dmg/NWN Bake.app" "$scratch/Applications/NWN Bake.app"
        hdiutil detach "$scratch/dmg" >/dev/null
        app="$scratch/Applications/NWN Bake.app"
        codesign --verify --deep --strict --verbose=2 "$app"
        for f in "$app"/Contents/MacOS/*; do exe=$f; done
        lipo -info "$exe"
        [ -f "$app/Contents/Resources/THIRD-PARTY-LICENSES.html" ] || { echo "installer-smoke: no licences in the app's resources" >&2; exit 1; }
        if [ -n "$signed" ]; then
            codesign --display --verbose=2 "$app" 2>&1 | grep -E '^(Authority|TeamIdentifier|Timestamp|Runtime)'
            spctl --assess --type execute --verbose=2 "$app"
            spctl --assess --type open --context context:primary-signature --verbose=2 "$installer"
            xcrun stapler validate "$app"
            xcrun stapler validate "$installer"
        fi
        ;;
    *.deb)
        sudo apt-get install -y -qq "$installer" >/dev/null
        package=$(dpkg-deb -f "$installer" Package)
        uninstall() { sudo apt-get remove -y -qq "$package" >/dev/null; }
        uninstall=uninstall
        exe=$(dpkg -L "$package" | grep '^/usr/bin/' | head -n 1)
        dpkg -L "$package" | grep -q '/THIRD-PARTY-LICENSES.html$' || { echo "installer-smoke: no licences in the package" >&2; exit 1; }
        ;;
    *.AppImage)
        cp "$installer" "$scratch/app.AppImage"
        chmod +x "$scratch/app.AppImage"
        exe="$scratch/app.AppImage"
        # No FUSE 2 on the runner: the AppImage unpacks itself and runs from there.
        export APPIMAGE_EXTRACT_AND_RUN=1
        inner=nwn-bake-app
        ;;
    *) echo "installer-smoke: what installer is $installer?" >&2; exit 1 ;;
esac
# (The process to stop at the end: the AppImage's is the program inside it.)
[ -n "$exe" ] || { echo "installer-smoke: no program in what $(basename "$installer") installed" >&2; exit 1; }
exe_name=${inner:-$(basename "$exe")}
echo "installer-smoke: starting $exe on $fixture/fx.mod"

# (Software rendering in the webview: no GPU on the runners.)
WEBKIT_DISABLE_DMABUF_RENDERER=1 "$exe" "$fixture/fx.mod" >"$log" 2>&1 &
pid=$!
pictures() { find "$cache" -name '*.webp' 2>/dev/null | wc -l | tr -d ' '; }
started=$SECONDS
ended=
for _ in $(seq 1 "$wait"); do
    if grep -qE '^job 1: (done|failed|cancelled)' "$log" 2>/dev/null; then ended=1; break; fi
    # (No output at all: the pictures tell when it has drawn.)
    [ -s "$log" ] || [ "$(pictures)" -lt 6 ] || break
    kill -0 "$pid" 2>/dev/null || { echo "installer-smoke: the app stopped" >&2; exit 1; }
    sleep 1
done
n=$(pictures)
echo "installer-smoke: $n pictures in the app's cache after $((SECONDS - started)) s"
# The output is the log, where the system gives the app one (a Windows program's may not reach it); the pictures are the check.
if [ -s "$log" ]; then
    grep -qE '^job 1: done' "$log" || { echo "installer-smoke: the atlas job didn't end as done" >&2; exit 1; }
    grep -q '^update: ' "$log" || { echo "installer-smoke: the updater didn't check for a newer version" >&2; exit 1; }
elif [ -z "$ended" ]; then
    # No output: wait for the pictures to stop growing instead.
    sleep 10
    [ "$(pictures)" = "$n" ] || { echo "installer-smoke: still drawing after $wait s" >&2; exit 1; }
fi
# The fixture's six areas, in the atlas's view.
[ "$n" -ge 6 ] || { echo "installer-smoke: expected a picture of each of the fixture's 6 areas, found $n" >&2; exit 1; }

if [ -n "$shot" ]; then
    # Time for the atlas to show its pictures, then the screen, for a person to look at (the check doesn't read it).
    sleep 5
    case "$(uname -s)" in
        Linux) import -window root "$shot" ;;
        Darwin) screencapture -x "$shot" ;;
        *) powershell -NoProfile -Command "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds; \$i = New-Object System.Drawing.Bitmap \$b.Width, \$b.Height; [System.Drawing.Graphics]::FromImage(\$i).CopyFromScreen(\$b.Location, [System.Drawing.Point]::Empty, \$b.Size); \$i.Save('$(cygpath -w "$shot" 2>/dev/null || echo "$shot")')" ;;
    esac || echo "installer-smoke: no screenshot"
fi
echo "installer-smoke: $(basename "$installer") installs, opens the fixture and draws its $n pictures"
