#!/usr/bin/env bash
# Run inside Xen's development shell with the Android NDK installed.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(cargo metadata --locked --no-deps --format-version 1 | jq -er '.packages[] | select(.name == "xen").version')
if [[ "$version" != "$(jq -er '.version' nsh.json)" ]]; then
  echo "Cargo.toml and nsh.json must specify the same version" >&2
  exit 1
fi
runtime=$(cargo metadata --locked --format-version 1 --filter-platform aarch64-linux-android |
  jq -er '.packages[] | select(.name == "nsh-platform-android").version')
cli=$(nsh --version | cut -d' ' -f2)
if [[ "$cli" != "$runtime" ]]; then
  echo "Native Shell CLI $cli must match the Android runtime $runtime. Update flake.nix and Cargo.toml together." >&2
  exit 1
fi

cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
./scripts/test-script-cache.sh
./scripts/test-video.sh
nsh check

# Host Clippy skips the Android-only WebView, bitmap and keystore modules.
bin="${ANDROID_NDK_HOME:?Android NDK required}/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CC_aarch64_linux_android="$bin/aarch64-linux-android26-clang"
export AR_aarch64_linux_android="$bin/llvm-ar"
cargo clippy --locked --target aarch64-linux-android --lib -- -D warnings
