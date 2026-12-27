# Xen for Android

Xen is an independent ARM64 Android client for X, built in Rust with [Native Shell 0.11.1](https://github.com/longbridge/nsh/releases/tag/v0.11.1). It installs as `dev.kosumi.xen`. Android builds use X’s own sign-in page and require no developer registration, client ID or API credits.

## Sign in with X

1. Choose **Sign in with X** and enter your account details on X’s page. Complete any verification X requests. Navigation stays on `https://x.com`, so external sign-in providers may be unavailable.
2. When X opens Home, Xen keeps that page and its session in the same Android WebView. X controls the account, timeline and actions. Xen never sends a separate profile request in this mode.
3. Tap **Read natively** on Home to display the currently loaded posts in a native Rust list. Tap a post to open it on x.com. Use Back or **Continue on x.com** to return to the timeline. Scroll on X for more posts and open the reader again when ready.
4. **Sign out** in the Xen toolbar clears the local site session. Use X’s own account settings to revoke a session on the server.

The reader works on the Home timeline. It uses a snapshot of up to 32 rendered articles. It can miss quotes, videos, cards and text that X has truncated. It never scrolls or clicks on your behalf. Replies, likes, posting and other account changes stay on X’s page. The reader clears its list when you close it.

Xen hides marked promotions and common sponsorship disclosures locally. The website still loads its own resources. The filter can miss unlabeled promotions or hide posts discussing disclosures, and changes to X’s markup can affect both filtering and reading. The reader also applies the muted words and hidden posts from Xen’s timeline settings.

If sign-in loads slowly, the percentage shows Android’s page-loading estimate. X may still be preparing the form once it disappears. **Hide keyboard** makes room for X’s controls. **Reload** reopens the public login URL and discards unfinished entries. The ten-minute sign-in deadline ends once you reach Home.

## Other timelines

- **Native sign-in (experimental)** opens the experimental, fully native client. It follows the website-session approach of [MaterialX](https://github.com/Grabstertv/MaterialX). After signing in on x.com this mode asks X to authorize a separate native profile request. X can refuse that request even when website login succeeds. If the profile check reports HTTP 403, choose **Use x.com in Xen**. A temporary network failure offers **Retry check**. Xen never falls back to the developer API.
- **Explore offline** opens a separate native example timeline with fictional accounts. Posts, photos and reactions there stay on the device. Tap the top-left avatar to exit the preview. Xen never substitutes sample posts for a failed account request.

The fully native client and offline preview have separate **Following** and **For you** tabs, search, profiles, threads, a photo viewer, bookmarks and a composer. Live actions require confirmation from X. In the preview, **For you** sorts the same posts by likes and reposts. **Timeline settings** controls hidden posts, muted words, reposts and appearance.

<img src="docs/welcome.png" alt="Xen sign-in options" width="220"> <img src="docs/following-light.png" alt="Native timeline in light mode" width="220"> <img src="docs/following-dark.png" alt="Native timeline in dark mode" width="220">

## Session privacy

- Type passwords and verification codes only into X’s page. Xen never reads those fields or imports other browsers’ cookies. Android screenshot protection covers this WebView.
- For **Sign in with X**, Android WebView manages the website’s cookies, storage and HTTP cache inside Xen. The app stores a marker to reopen Home. It clears unfinished sign-ins on cancellation or recovery. The website may require you to sign in again.
- Local page helpers hide labeled promotions and read rendered Home articles on request. They do not intercept network traffic. The native reader can load public images from `pbs.twimg.com` and opens validated X post links.
- **Native sign-in (experimental)** uses a separate experimental session. It clears the temporary WebView, keeps the pending session in memory during account verification and uses [NSH secure storage](https://github.com/SuperNSH/secure-storage) with Android Keystore after successful verification. Requests do not follow redirects. A denial, cancellation or timeout discards the pending grant.
- The Android build has no developer sign-in, OAuth callback registration or native network permission for `api.x.com`. X’s own website makes its normal requests. Xen keeps its own app identity and honors X’s access checks.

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

The app starts in [src/lib.rs](src/lib.rs). [src/ui](src/ui) builds the native screens. [src/store/web.rs](src/store/web.rs) owns website lifecycles and navigation. [src/site](src/site) contains Android bindings, the native reader, local ad filtering and the optional native website transport.

Run `cargo test --locked` and `nsh check` in the Nix shell. The host tests use NSH’s headless engine, in-memory storage and synthetic responses, including legacy OAuth fixtures. They cover session resumption, interrupted sign-in, expiry, local sign-out, filtering, denied profile requests and offline behavior. Open [tests/filter.html](tests/filter.html) in a browser to check promoted posts, ordinary posts with tracking elements and recycled rows. A live X account is only needed to check the actual signed-in service.

## Sample photos

The fictional sample accounts use [Unsplash](https://unsplash.com/license) photography. The bundled images are [Alex](https://images.unsplash.com/photo-1500648767791-00dcc994a43e), [Lena](https://images.unsplash.com/photo-1534528741775-53994a69daeb), [Noah](https://images.unsplash.com/photo-1506794778202-cad84cf45f1d), [Maya](https://images.unsplash.com/photo-1531123897727-8f129e1688ce), [Leo](https://images.unsplash.com/photo-1507003211169-0a1dd7228f2d), [peaks](https://images.unsplash.com/photo-1519681393784-d120267933ba), [city](https://images.unsplash.com/photo-1519501025264-65ba15a82390), [ridge](https://images.unsplash.com/photo-1464822759023-fed622ff2c3b) and [lake](https://images.unsplash.com/photo-1470770841072-f978cf4d019e).
