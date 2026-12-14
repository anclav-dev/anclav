#!/bin/bash
# One-time setup of a fresh checkout: git hook, guest target, patched libkrun.
set -euo pipefail
cd "$(dirname "$0")/.."
git config core.hooksPath scripts/hooks
rustup target add aarch64-unknown-linux-musl
[ -f build/libkrun/lib/libkrun.dylib ] || third_party/libkrun/build.sh
echo "setup done"
