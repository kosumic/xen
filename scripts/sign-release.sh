#!/usr/bin/env bash
# Only the release signing step receives these secrets. Never run a build with them.
set -euo pipefail
umask 077
source_apk=${1:?Usage: sign-release.sh INPUT.apk OUTPUT.apk}
output_apk=${2:?Usage: sign-release.sh INPUT.apk OUTPUT.apk}
root=$(cd "$(dirname "$0")/.." && pwd)
read -r expected < "$root/android/release-certificate.sha256"
tools="${ANDROID_HOME:-${ANDROID_SDK_ROOT:?Android SDK required}}/build-tools/36.0.0"
: "${ANDROID_KEYSTORE_BASE64:?Missing release keystore}"
: "${ANDROID_KEYSTORE_PASSWORD:?Missing keystore password}"
: "${ANDROID_KEY_ALIAS:?Missing signing alias}"
export ANDROID_KEY_PASSWORD="${ANDROID_KEY_PASSWORD:-$ANDROID_KEYSTORE_PASSWORD}"

temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
printf '%s' "$ANDROID_KEYSTORE_BASE64" | base64 --decode > "$temp/release.jks"
unset ANDROID_KEYSTORE_BASE64

"$tools/apksigner" sign --ks "$temp/release.jks" --ks-key-alias "$ANDROID_KEY_ALIAS" \
  --ks-pass env:ANDROID_KEYSTORE_PASSWORD --key-pass env:ANDROID_KEY_PASSWORD \
  --v4-signing-enabled false --out "$temp/release.apk" "$source_apk"
unset ANDROID_KEYSTORE_PASSWORD ANDROID_KEY_PASSWORD

signer() {
  "$tools/apksigner" verify --print-certs "$1" | sed -n 's/^Signer #[0-9]* certificate SHA-256 digest: //p'
}
before=$(signer "$source_apk")
after=$(signer "$temp/release.apk")
if [[ -z "$before" || "$after" == "$before" || "$after" != "$expected" ]]; then
  echo "Expected the pinned release certificate and a different CI test signature" >&2
  exit 1
fi
mv "$temp/release.apk" "$output_apk"
