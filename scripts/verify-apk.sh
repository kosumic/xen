#!/usr/bin/env bash
set -euo pipefail

apk=${1:?Usage: verify-apk.sh FILE.apk}
root=$(cd "$(dirname "$0")/.." && pwd)
tools="${ANDROID_HOME:-${ANDROID_SDK_ROOT:?Android SDK required}}/build-tools/36.0.0"
id=$(jq -er .id "$root/nsh.json")
version=$(jq -er .version "$root/nsh.json")
build=$(jq -er .build "$root/nsh.json")

"$tools/zipalign" -c -P 16 4 "$apk"
"$tools/apksigner" verify --print-certs "$apk"
info=$("$tools/aapt" dump badging "$apk")
if ! grep -Fq "package: name='$id' versionCode='$build' versionName='$version' " <<< "$info" ||
   ! grep -Fxq "native-code: 'arm64-v8a'" <<< "$info" ||
   grep -q '^application-debuggable:' <<< "$info"; then
  echo "Expected a non-debuggable ARM64 APK for $id $version ($build)" >&2
  exit 1
fi
echo "Verified $apk for $id $version ($build), arm64-v8a"
