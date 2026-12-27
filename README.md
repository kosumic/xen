# Xen for Android

Xen opens the mobile X website in a single, full-screen Android WebView. It is an independent Rust app built with [Native Shell 0.11.1](https://github.com/longbridge/nsh/releases/tag/v0.11.1), with package ID `dev.kosumi.xen`. Sign in on x.com with your normal account. Xen needs no developer registration, client ID or API credits.

## Using Xen

- The website handles sign-in, verification, timelines, media, messages, account actions and sign-out. Xen 0.6 removes the native timeline, mode switch, offline demo and separate profile and feed requests.
- Updating in place keeps existing Xen website sessions. X may still ask you to sign in again. Android Back navigates within the site and exits from Home.
- Xen limits top-level browsing to x.com. Links and sign-in providers that need to open another domain may be unavailable.
- If the site fails to load, reconnect and choose **Try again**. **Clear local session** on the error screen asks for confirmation before removing cookies and site storage from Xen. It leaves other apps and browsers signed in.

## Local ad filtering

Filtering is on automatically. [The filter](src/site/filter.js) hides posts, trends and suggested accounts with recognized ad labels or promotion markers. It also checks post text for common sponsorship disclosures such as `#ad` and `#sponsored`. It checks newly loaded rows as you scroll and restores rows that X reuses for ordinary posts. Filtering pauses on sign-in, account verification, settings, message and composer pages.

This changes what appears on screen. X can still load its resources and count impressions. Unlabeled promotions and new layouts can slip through, and posts discussing sponsorship tags may be hidden.

## Session privacy

Enter credentials and verification codes only on X’s page. Android WebView manages the site’s cookies, cache and storage inside Xen. The Rust app keeps a start-page preference and leaves credentials, cookies and posts in the WebView. Xen does not import browser sessions, intercept X’s requests or send posts to a filtering service.

You can capture Home, posts, profiles, messages and connection errors. These screens can also appear in recordings and Android’s recent apps preview. Xen requests screenshot protection at startup and on recognized sign-in, verification and account settings pages.

Xen uses the page address to decide when to protect the screen. It checks for in-page navigation once a second while active. A prompt can appear in a capture before the next check or if the address stays the same.

## Build and install

Xen supports ARM64 (`arm64-v8a`) devices running Android 8.0 (API 26) or newer. To build it, use an Android SDK with platform 36, Build Tools 36.0.0, Platform Tools and NDK 27.1.12297006. The Linux development shell supplies the pinned NSH CLI and Android runtime, JDK 21, libclang and Rust with the `aarch64-linux-android` target. Point `ANDROID_HOME` at your installed Android SDK before entering the shell. Set `ANDROID_NDK_HOME` as well if the NDK is installed separately.

```sh
export ANDROID_HOME="$HOME/Android/Sdk"
nix develop
nsh check
cargo test --locked
./scripts/package-android.sh --out dist
"$ANDROID_HOME/platform-tools/adb" -d install -r dist/Xen.apk
```

The script builds an ARM64-only APK and signs it with the local Android debug key by default. It passes output and signing options through to `nsh package`.

On NixOS, if the NDK is shared with a separate Android SDK, pass both paths to the shell. For example, with the shared Herdr NDK in the same workspace, run this from the Xen project root.

```sh
ANDROID_HOME="$HOME/Android/Sdk" \
ANDROID_NDK_HOME="$PWD/../.android-sdk-herdr/ndk/27.1.12297006" \
nix develop -c ./scripts/package-android.sh --out dist
```

## Development

[src/lib.rs](src/lib.rs) registers the app. [src/site](src/site) handles the WebView, Android Back, session recovery, load errors and the local filter.

Run `cargo test --locked` and `nsh check` in the development shell. The headless tests cover layout, keyboard resizing, redirects, session upgrades, offline recovery and sign-out. They use in-memory storage and need no X account.

Open [tests/filter.html](tests/filter.html) locally in a browser for synthetic ad and ordinary-post examples. For the additional in-page navigation checks, serve just that file and [src/site/filter.js](src/site/filter.js) over localhost at their respective paths. A passing page shows a green result with the number of checks. The fixtures make no requests to X.
