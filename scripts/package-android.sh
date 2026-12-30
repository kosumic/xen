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
    --offline) export CARGO_NET_OFFLINE=true ;;
  esac
done

# Use the Java sources of the same Cargo-locked NSH version as libnsh.so.
# NSH takes just classes.dex from this runtime and signs the whole APK itself.
NSH_RUNTIME=$(mktemp -d)
export NSH_RUNTIME
trap 'rm -rf -- "$NSH_RUNTIME"' EXIT
./scripts/android-runtime.sh "$NSH_RUNTIME"

# NSH copies the runtime's permissions along with its dex. A Nix runtime
# leaves this generated copy read-only, which breaks the next package build.
dex=.nsh/rust-describe/android-rust-release/classes.dex
if [[ -f $dex && ! -L $dex && ! -w $dex ]]; then
  chmod u+w "$dex"
fi
nsh package --target android --abi arm64-v8a "$@"
