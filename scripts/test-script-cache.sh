#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
javac --release 17 -d "$stage" android/ScriptCache.java tests/android/ScriptCacheTest.java
java -cp "$stage" dev.kosumi.xen.ScriptCacheTest "$stage"
