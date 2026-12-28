#!/usr/bin/env bash
# SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
# SPDX-License-Identifier: GPL-3.0-or-later

# Builds the nwn-bake command for older Linux systems in Docker, as the releases do: in manylinux_2_28 (glibc 2.28, a current
# compiler), so it runs on Debian 10, Ubuntu 20.04 and newer. Output: ./nwn-bake-linux (in the folder you run it from).
#
# Needs Docker. Cargo's downloads and the build are kept in two Docker volumes (nwn-bake-cargo, nwn-bake-target-2.28), so a
# second build is quicker.
set -euo pipefail
# The workspace: the folder above this script.
here=$(cd "$(dirname "$0")/.." && pwd)
# The commit, for the manifests' `renderer.commit` (git does not run inside the container).
commit=${NWN_BAKE_COMMIT:-$(git -C "$here" rev-parse --short=7 HEAD 2>/dev/null || true)}
docker run --rm -v "$here":/src -v nwn-bake-cargo:/root/.cargo/registry -v nwn-bake-target-2.28:/target \
  -e CARGO_TARGET_DIR=/target -e NWN_BAKE_COMMIT="$commit" -w /src quay.io/pypa/manylinux_2_28_x86_64 bash -euo pipefail -c '
  curl -fsSL --retry 5 https://sh.rustup.rs | sh -s -- -yq --profile minimal
  . /root/.cargo/env
  cargo build --release --locked -p nwn-bake-cli
  # The promise: glibc 2.28 and the libstdc++ of Debian 10 (GCC 8, GLIBCXX_3.4.25).
  symbols=$(objdump -T /target/release/nwn-bake)
  for limit in GLIBC_2.28 GLIBCXX_3.4.25; do
    newest=$({ grep -oE "\b${limit%%_*}_[0-9.]+" <<< "$symbols"; echo "$limit"; } | sort -V | tail -n 1)
    [ "$newest" = "$limit" ] || { echo "nwn-bake needs $newest, newer than $limit" >&2; exit 1; }
  done
  cp /target/release/nwn-bake /src/nwn-bake-linux
  chown "$(stat -c %u:%g /src)" /src/nwn-bake-linux'
[ "$here" -ef . ] || mv "$here/nwn-bake-linux" ./nwn-bake-linux
ls -la ./nwn-bake-linux
