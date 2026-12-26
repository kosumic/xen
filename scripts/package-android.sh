#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

# NSH accumulates repeated --abi options, so keep the APK's ABI fixed here.
for arg in "$@"; do
  case "$arg" in
    --abi|--abi=*)
      echo "Xen builds only for arm64-v8a. Omit --abi." >&2
      exit 2
      ;;
  esac
done

# Cargo tracks option_env! so changing the public ID rebuilds the Rust crate.
if [[ -n ${X_CLIENT_ID:-} && ! $X_CLIENT_ID =~ ^[A-Za-z0-9._~=-]+$ ]]; then
  echo "X_CLIENT_ID must contain only a public Native App client ID." >&2
  exit 2
fi
# NSH copies the runtime's permissions along with its dex. A Nix runtime
# leaves this generated copy read-only, which breaks the next package build.
dex=.nsh/rust-describe/android-rust-release/classes.dex
if [[ -f $dex && ! -L $dex && ! -w $dex ]]; then
  chmod u+w "$dex"
fi
nsh package --target android --abi arm64-v8a "$@"
