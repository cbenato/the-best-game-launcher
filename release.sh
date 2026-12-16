#!/usr/bin/env bash
# Builds the Linux (.AppImage and .deb) or macOS (.dmg) packages without recording this computer's paths in them.
# With --test, first runs the Rust tests with the same options, which reuses the compiled dependencies.
set -euo pipefail
cd "$(dirname "$0")"
root=$PWD
cargo=${CARGO_HOME:-$HOME/.cargo}
rustup=${RUSTUP_HOME:-$HOME/.rustup}
export PATH="$cargo/bin:$PATH"
# The separator allows paths with spaces. The last matching rule wins: from the most general to the most specific.
sep=$'\x1f'
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/user${sep}--remap-path-prefix=$rustup=/rustup${sep}--remap-path-prefix=$cargo=/cargo${sep}--remap-path-prefix=$root=/project"

if [ "$(uname)" = Darwin ]; then
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  host=$(rustc -vV | sed -n 's/^host: //p')
  tests=(--target "$host")
  build=(--target universal-apple-darwin --bundles app,dmg)
  out=target/universal-apple-darwin/release
else
  tests=()
  build=(--bundles deb,appimage)
  out=target/release
fi

if [ "${1:-}" = --test ]; then
  cargo test --workspace --release --locked ${tests[@]+"${tests[@]}"}
fi
node scripts/notices.mjs
ui/node_modules/.bin/tauri build "${build[@]}"

for private in "$HOME" "$root" "$cargo" "$rustup"; do
  if LC_ALL=C grep -aqF "$private/" "$out/clauncher"; then
    echo "The program still contains the path $private" >&2
    exit 1
  fi
done
echo "Packages ready in $out/bundle, without this computer's paths."
