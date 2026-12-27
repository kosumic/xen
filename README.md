# Xen for Android

Xen is an independent ARM64 Android client for X, built in Rust with [Native Shell 0.11.1](https://github.com/longbridge/nsh/releases/tag/v0.11.1). It installs as `dev.kosumi.xen`. Android builds use X’s own sign-in page and require no developer registration, client ID or API credits.

## Native Home

Choose **Sign in with X**. Enter your account details and complete verification on X’s page. Xen closes the page when X reaches Home and provides a session. It requests **Following** automatically. The app also tries native Home once for website sessions saved by Xen 0.3.0 or the 0.4.0 test build.

Xen draws posts, photos, threads and the navigation controls in Rust. Swipe between **For you** and **Following**, pull down to refresh, or scroll for older posts. Tap the top-left avatar to reach your account menu. **Timeline settings** controls muted words, hidden posts, reposts and appearance.

The native client uses the website session approach of [MaterialX](https://github.com/Grabstertv/MaterialX). X can change or refuse its undocumented website requests at any time. Signing in on X does not guarantee native access.

| Response from X | What Xen does |
| --- | --- |
| Home loads | Shows the first page immediately, then asks X to identify the signed-in account. |
| Profile confirmed | Enables account actions without reloading Home. Saves the verified account in the Android Keystore-backed vault. |
| The website lacks a profile lookup or the profile alone receives HTTP 403 with no X error code | Keeps the permitted timeline read-only. **Details** explains why. Further Home pages and the other tab still require successful responses from X. |
| Network interruption | Offers **Retry check**. A profile retry leaves the posts and active tab in place. |
| Home refused or verification required | Stops the native attempt. **Use x.com in Xen** can return to the website with its existing session if X still accepts it. |
| Session expired | Clears the account and returns to sign-in. |

The verified native client includes profiles, search, bookmarks, mentions, a photo viewer and a composer. Live account changes require confirmation from X. Private conversations open in X Chat.

X can publish the Home tabs in a separate website file. Xen looks for the file linked by the page or identified in its file list. For recognized versions that omit the filename, Xen knows the addresses of two public X files containing read-only query definitions. It sends them no session headers and never executes downloaded code in Rust. Those addresses can go stale. A missing definition is reported separately from an HTTP error. Xen does not retry a refusal using another file or app identity.

## Website and offline options

- **Use x.com in Xen** keeps X’s website open. This explicit choice persists across restarts and makes no separate native account requests. **Read natively** on the website captures up to 32 currently rendered Home posts for a local reading view. Some quotes, cards, videos and long posts may be incomplete. Tap a post to open it on X. Back or **Continue on x.com** returns to the website.
- **Explore offline** uses fictional accounts and sample posts. Posts, photos and reactions stay on the device. **For you** ranks those sample posts by likes and reposts. The avatar menu exits the preview. Xen never substitutes examples for a failed live feed.

Xen filters marked promotions and common sponsorship disclosures locally. It can miss unlabeled promotions or hide posts discussing disclosures. Website filtering depends on X’s markup and does not stop the site loading its own resources.

<img src="docs/welcome.png" alt="Xen sign-in options" width="220"> <img src="docs/following-light.png" alt="Native timeline in light mode" width="220"> <img src="docs/following-dark.png" alt="Native timeline in dark mode" width="220">

## Session privacy

- Type passwords and verification codes only into X’s page. Xen never reads those fields or imports another browser’s cookies. Android screenshot protection covers the WebView. External login providers may be unavailable because navigation stays on x.com.
- **Hide keyboard** makes room for X’s controls. **Reload** reopens the public login URL and discards unfinished entries. The page percentage is Android’s estimate. The sign-in screen times out after ten minutes.
- During native sign-in the pending grant stays in memory. Xen retains its own WebView site data temporarily for a return to X and clears it before saving a verified account in [NSH secure storage](https://github.com/SuperNSH/secure-storage). No unverified native account is saved. Cancelling or signing out discards the pending grant.
- In website mode, Android WebView manages first-party cookies, storage and cache. Local page helpers only filter promotions and read displayed Home articles on request. They do not intercept network traffic. **Sign out** clears the website session in Xen. Use X’s account settings to revoke a session on the server.
- Xen uses its own app identity. Native website requests never follow redirects. The Android app has no developer sign-in, OAuth callback registration or native access to `api.x.com`. X’s website makes its own normal requests.

## Build and install

Xen supports ARM64 (`arm64-v8a`) devices running Android 8.0 (API 26) or newer. To build it, use an Android SDK with platform 36, Build Tools 36.0.0, Platform Tools and NDK 27.1.12297006. The Linux development shell supplies the pinned NSH CLI and Android runtime, JDK 21, libclang and Rust with the `aarch64-linux-android` target. Point `ANDROID_HOME` at your installed Android SDK before entering the shell. Set `ANDROID_NDK_HOME` as well if the NDK is installed separately.

```sh
export ANDROID_HOME="$HOME/Android/Sdk"
nix develop
nsh check
cargo test --locked
./scripts/package-android.sh --out dist
"$ANDROID_HOME/platform-tools/adb" install -r dist/Xen.apk
```

The script builds an ARM64-only APK and signs it with the local Android debug key by default. It passes output and signing options through to `nsh package`.

On NixOS, if the NDK is shared with a separate Android SDK, pass both paths to the shell. For example, with the shared Herdr NDK in the same workspace, run this from the Xen project root.

```sh
ANDROID_HOME="$HOME/Android/Sdk" \
ANDROID_NDK_HOME="$PWD/../.android-sdk-herdr/ndk/27.1.12297006" \
nix develop -c ./scripts/package-android.sh --out dist
```

## Development

The app starts in [src/lib.rs](src/lib.rs). [src/ui](src/ui) builds the native screens. [src/store/web.rs](src/store/web.rs) owns website lifecycles and navigation. [src/site](src/site) contains Android bindings, the native reader, local ad filtering and the native website transport.

Run `cargo test --locked` and `nsh check` in the Nix shell. The host tests use NSH’s headless engine, in-memory storage and synthetic responses, including legacy OAuth fixtures. They cover session resumption, interrupted sign-in, local sign-out, filtering, independent Home and profile responses, cancellation, expiry and offline behavior. Open [tests/filter.html](tests/filter.html) in a browser to check promoted posts, ordinary posts with tracking elements and recycled rows. A live X account is only needed to check the actual signed-in service.

## Sample photos

The fictional sample accounts use [Unsplash](https://unsplash.com/license) photography. The bundled images are [Alex](https://images.unsplash.com/photo-1500648767791-00dcc994a43e), [Lena](https://images.unsplash.com/photo-1534528741775-53994a69daeb), [Noah](https://images.unsplash.com/photo-1506794778202-cad84cf45f1d), [Maya](https://images.unsplash.com/photo-1531123897727-8f129e1688ce), [Leo](https://images.unsplash.com/photo-1507003211169-0a1dd7228f2d), [peaks](https://images.unsplash.com/photo-1519681393784-d120267933ba), [city](https://images.unsplash.com/photo-1519501025264-65ba15a82390), [ridge](https://images.unsplash.com/photo-1464822759023-fed622ff2c3b) and [lake](https://images.unsplash.com/photo-1470770841072-f978cf4d019e).
