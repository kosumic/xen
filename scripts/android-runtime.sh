#!/usr/bin/env bash
# Build the Java part of Xen in an empty staging directory before NSH packages it.
set -euo pipefail
cd "$(dirname "$0")/.."
stage=${1:?expected a staging directory}
sdk=${ANDROID_HOME:-${ANDROID_SDK_ROOT:?set ANDROID_HOME to the Android SDK}}
platform="$sdk/platforms/android-36/android.jar"
runtime="$stage/android/release"
manifest=$(cargo metadata --locked --format-version 1 --filter-platform aarch64-linux-android |
  jq -er '.packages[] | select(.name == "nsh-platform-android") | .manifest_path')

# Leave Cargo's copy unchanged. Fail the build if NSH changes these callbacks.
cp -R "$(dirname "$manifest")/java" "$stage/java"
patch --batch --fuzz=0 -d "$stage/java" -p1 < android/webview.patch
mkdir -p "$stage/classes" "$runtime"
mapfile -d '' sources < <(find "$stage/java" android -name '*.java' -print0)
javac --release 17 -encoding UTF-8 -classpath "$platform" -d "$stage/classes" "${sources[@]}"
jar cf "$stage/classes.jar" -C "$stage/classes" .
"$sdk/build-tools/36.0.0/d8" --min-api 26 --lib "$platform" --output "$runtime" "$stage/classes.jar"
