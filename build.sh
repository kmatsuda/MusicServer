#!/bin/bash
# Ensure rustup's rust is used instead of Homebrew's
export PATH="$HOME/.cargo/bin:$PATH"

echo "Using Rust from: $(which rustc)"
echo "Rust version: $(rustc --version)"

cargo clean
cargo build --release
