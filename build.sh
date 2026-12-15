#!/bin/bash
# Release build using rustup's toolchain (not Homebrew's rustc).
# Pass --clean to wipe target/ first (only needed when switching toolchains).
set -euo pipefail

export PATH="$HOME/.cargo/bin:$PATH"

echo "Using Rust from: $(which rustc)"
echo "Rust version: $(rustc --version)"

if [[ "${1:-}" == "--clean" ]]; then
    cargo clean
fi

cargo build --release
