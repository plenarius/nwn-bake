#!/bin/sh
# SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Builds the command for the browser (docs/DESIGN-app.md, decision 6; docs/serve.md, "One request a run"): WASI (wasm32-wasip1),
# without the `creature` feature (no wgpu), the `wasm` profile, with Moonglow's patched copy (scripts/wasm/patches.toml), as the
# area editor builds its engine. The C and C++ in it (libwebp, zstd, and Moonglow's) builds with wasi-sdk: WASI_SDK names its folder, else it is
# downloaded into target/wasi-sdk.
# Output: target/wasm32-wasip1/wasm/nwn-bake.wasm.
set -eu
cd "$(dirname "$0")/.."
version=34
sdk=${WASI_SDK:-target/wasi-sdk/wasi-sdk-$version.0-x86_64-linux}
if [ ! -x "$sdk/bin/clang" ]; then
    mkdir -p target/wasi-sdk
    # (To a file, then unpacked: a retried download never reaches tar half-written.)
    curl -sSfL --retry 5 --retry-all-errors --retry-delay 5 -o target/wasi-sdk/sdk.tar.gz \
        "https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-$version/wasi-sdk-$version.0-x86_64-linux.tar.gz"
    tar -xzf target/wasi-sdk/sdk.tar.gz -C target/wasi-sdk && rm target/wasi-sdk/sdk.tar.gz
fi
sdk=$(cd "$sdk" && pwd)
rustup target add wasm32-wasip1 > /dev/null
export CC_wasm32_wasip1="$sdk/bin/clang" CXX_wasm32_wasip1="$sdk/bin/clang++" AR_wasm32_wasip1="$sdk/bin/llvm-ar"
export CFLAGS_wasm32_wasip1="--sysroot=$sdk/share/wasi-sysroot"
# (No C++ exceptions: WASI has none to unwind. Moonglow's NWScript compiler and glslang come in through its crates, unused here.)
export CXXFLAGS_wasm32_wasip1="--sysroot=$sdk/share/wasi-sysroot -fno-exceptions"
export CARGO_TARGET_WASM32_WASIP1_RUSTFLAGS="-L native=$sdk/share/wasi-sysroot/lib/wasm32-wasip1/noeh -l static=c++abi"
# The patches change Cargo.lock's sources: the browser build locks into a copy, so the native lock stays as it is.
cp Cargo.lock target/Cargo.lock.native
trap 'cp target/Cargo.lock.native Cargo.lock' EXIT
cargo build -p nwn-bake-cli --target wasm32-wasip1 --profile wasm --no-default-features --config scripts/wasm/patches.toml "$@"
ls -l target/wasm32-wasip1/wasm/nwn-bake.wasm
