#!/bin/bash
# SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
# SPDX-License-Identifier: GPL-3.0-or-later
#
# The browser build's proof (docs/serve.md, "One request a run"): one area_iso request (KIND=area_3d: an area_3d request) run by
# the native build, by the WASI build under wasmtime and in headless Chromium (run.mjs), then every file written compared byte
# for byte (pictures or .glb, floor, textures, manifests) and the answers but for their timings. Each run's time is printed.
#
# Usage: tests/wasi-browser/prove.sh WORK MODULE AREA [nwn-bake arguments: --root DIR, --user DIR...]
# Needs: target/release/nwn-bake (cargo build --release), target/wasm32-wasip1/wasm/nwn-bake.wasm (scripts/build-wasm.sh),
# WASMTIME (the wasmtime binary), and for Chromium SHIM (browser_wasi_shim 0.4.2's dist/) with playwright-core on NODE_PATH;
# PICK is the folder the page picks (default: the module's), which must hold every other path given.
# Every path given must be absolute: the WASI runs see the same paths, so that their manifests can be compared.
set -u
here=$(cd "$(dirname "$0")" && pwd)
top=$(cd "$here/../.." && pwd)
work=$1 module=$2 area=$3
shift 3
mkdir -p "$work"
dirs=()
for a in "$work" "$module" "$@"; do
    case "$a" in /*) dirs+=(--dir "$(dirname "$a")::$(dirname "$a")") ;; esac
done
run_one() { # name, command...
    local name=$1
    shift
    if [ "${KIND:-area_iso}" = area_3d ]; then
        echo "{\"area_3d\": {\"module\": \"$module\", \"areas\": [\"$area\"], \"out\": \"$work/out\", \"cache\": \"$work/cache-$name\"}}"
    else
        echo "{\"area_iso\": {\"module\": \"$module\", \"area\": \"$area\", \"views\": \"all,top\", \"out\": \"$work/out\", \"cache\": \"$work/cache-$name\"}}"
    fi > "$work/$name.request.json"
    local t0 t1
    t0=$(date +%s.%N)
    "$@" || echo "$name: exit $?"
    t1=$(date +%s.%N)
    printf '%s: %.2f s\n' "$name" "$(echo "$t1 - $t0" | bc)"
    if [ -d "$work/out" ]; then mv "$work/out" "$work/$name.out"; fi
}
for v in NWN_BAKE_USER NWN_HOME NWN_ROOT NWN_BAKE_TLK NWN_BAKE_COMMIT; do unset "$v"; done
rm -rf "${work:?}"/*.out
run_one native "$top/target/release/nwn-bake" wasi-request "$work/native.request.json" "$work/native.answer.json" "$@"
run_one wasi "$WASMTIME" run "${dirs[@]}" "$top/target/wasm32-wasip1/wasm/nwn-bake.wasm" wasi-request "$work/wasi.request.json" \
    "$work/wasi.answer.json" "$@"
if [ -n "${SHIM:-}" ]; then
    run_one chromium node "$here/run.mjs" --wasm "$top/target/wasm32-wasip1/wasm/nwn-bake.wasm" --shim "$SHIM" \
        --pick "${PICK:-$(dirname "$module")}" --mount "${PICK:-$(dirname "$module")}" --request "$work/chromium.request.json" --out "$work/chromium" -- "$@"
    mv "$work/chromium/answer.json" "$work/chromium.answer.json"
    mv "$work/chromium/files$work/out" "$work/chromium.out"
fi
# (browser_wasi_shim 0.4.2 gives every file the time 0, and the quick key holds the game files' times: in Chromium it may differ.)
python3 - "$work" ${SHIM:+chromium} <<'PY'
import json, os, sys
work, names = sys.argv[1], ['wasi'] + sys.argv[2:]
def plain(v, name):
    if isinstance(v, dict):
        return {k: plain(x, name) for k, x in v.items() if k not in ('seconds', 'timings')}
    if isinstance(v, list):
        return [plain(x, name) for x in v]
    return v.replace(f'cache-{name}', 'cache') if isinstance(v, str) else v
def load(name):
    return plain(json.load(open(f'{work}/{name}.answer.json')), name)
native = sorted(os.path.relpath(os.path.join(d, f), f'{work}/native.out') for d, _, fs in os.walk(f'{work}/native.out') for f in fs)
status = 0
for name in names:
    loose = {'quick_key'} if name == 'chromium' else set()
    differ = []
    for f in native:
        a, b = (open(f'{work}/{n}.out/{f}', 'rb').read() if os.path.exists(f'{work}/{n}.out/{f}') else None for n in ('native', name))
        if a != b and f.endswith('.json') and b is not None:
            a, b = ({k: v for k, v in json.loads(x).items() if k not in loose} for x in (a, b))
        if a != b:
            differ.append(f)
    na, nb = load('native'), load(name)
    quick = na.get('quick_key') == nb.get('quick_key')
    same = {k: v for k, v in na.items() if k not in loose} == {k: v for k, v in nb.items() if k not in loose}
    print(f"{name}: {len(native) - len(differ)} of {len(native)} files the same as native{', differ: ' + ' '.join(differ) if differ else ''}; "
          f"answer {'the same' if same else 'differs'} (timings aside); quick key {'the same' if quick else 'differs'}")
    status |= bool(differ) or not same
sys.exit(status)
PY
