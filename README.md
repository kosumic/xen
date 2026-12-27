# Xen for Android

Xen is an independent ARM64 Android client for X, built in Rust with [Native Shell 0.11.1](https://github.com/longbridge/nsh/releases/tag/v0.11.1). It installs as `dev.kosumi.xen`. Android builds use X’s own sign-in page and require no developer registration, client ID or API credits.

## Native Home

Choose **Sign in with X** and complete any verification on X’s page. When the signed-in page displays posts on Home, Xen automatically draws them with Rust and NSH. The same Android WebView stays open behind the native list. X loads the posts and manages your session. Xen makes no separate Following or profile request during sign-in. Existing Xen website sessions reopen in native Home when X accepts them.

- Swipe or tap **For you** and **Following** when X displays both tabs in English. With other labels, Xen shows the current feed without guessing which tab is active.
- Scroll toward the bottom or tap **Load more posts** to move forward in the page. Pull down to refresh Home. Photos open in Xen’s native viewer.
- Use **More actions** to hide a post or copy its link. The top-left menu can hide reposts, restore hidden posts, refresh Home or sign out.
- Tap the post text to open the original on X for replies, likes and reposts. Profiles, search, bookmarks, notifications, messages and composing also open on x.com inside Xen. Use the link icon to see the underlying page.

A website login can succeed while a separate request from another client receives HTTP 403. The earlier client took inspiration from [MaterialX](https://github.com/Grabstertv/MaterialX). Xen 0.5 uses the posts X already renders on the page. If X asks for verification, displays an error, or changes its markup, the website remains available. Some quotes, cards, videos and long posts may appear only in full on X.

## Website and offline options

- **Use x.com in Xen** keeps X’s website visible across restarts. Choose **Read natively** on Home to switch to the native list.
- **Explore offline** uses fictional accounts and sample posts. Posts, photos and reactions stay on the device. **For you** ranks those sample posts by likes and reposts. The avatar menu exits the preview. Xen never substitutes examples for a failed live feed.

Xen filters marked promotions and common sponsorship disclosures locally. It can miss unlabeled promotions or hide posts discussing disclosures. Website filtering depends on X’s markup and does not stop the site loading its own resources.

<img src="docs/welcome.png" alt="Xen sign-in options" width="220"> <img src="docs/following-light.png" alt="Native timeline in light mode" width="220"> <img src="docs/following-dark.png" alt="Native timeline in dark mode" width="220">

## Session privacy

- Type passwords and verification codes only into X’s page. Xen never reads those fields or imports another browser’s cookies. Android screenshot protection covers the WebView. External login providers may be unavailable because navigation stays on x.com.
- **Hide keyboard** makes room for X’s controls. **Reload** reopens the public login URL and discards unfinished entries. The page percentage is Android’s estimate. The sign-in screen times out after ten minutes.
- Android WebView manages the website’s first-party cookies, storage and cache. The native reader keeps a window of up to 256 posts in memory. It reads up to 32 rendered articles per snapshot, accepts only validated post links and image locations, and does not intercept X’s network traffic. The reader discards its posts when you leave. Preferences such as hidden post IDs persist on this device.
- **Sign out** clears the website session in Xen. Use X’s account settings to revoke a session on the server. Xen has its own app identity. Android has no developer sign-in or OAuth callback registration.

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

The app starts in [src/lib.rs](src/lib.rs). [src/ui](src/ui) builds the native screens. [src/store/web.rs](src/store/web.rs) owns website lifecycles and navigation. [src/store/reader.rs](src/store/reader.rs) manages the native timeline. [src/site](src/site) contains Android bindings, article validation, local ad filtering and the older transport for previously verified accounts.

Run `cargo test --locked` and `nsh check` in the Nix shell. The host tests use NSH’s headless engine, in-memory storage and synthetic responses, including legacy sign-in fixtures. They cover automatic native Home, verification prompts, tab changes, pagination, session resumption, local sign-out, filtering, cancellation, expiry and offline behavior. Open [tests/filter.html](tests/filter.html) in a browser to check promoted posts, ordinary posts with tracking elements and recycled rows. A live X account is only needed to check the actual signed-in service.

## Sample photos

The fictional sample accounts use [Unsplash](https://unsplash.com/license) photography. The bundled images are [Alex](https://images.unsplash.com/photo-1500648767791-00dcc994a43e), [Lena](https://images.unsplash.com/photo-1534528741775-53994a69daeb), [Noah](https://images.unsplash.com/photo-1506794778202-cad84cf45f1d), [Maya](https://images.unsplash.com/photo-1531123897727-8f129e1688ce), [Leo](https://images.unsplash.com/photo-1507003211169-0a1dd7228f2d), [peaks](https://images.unsplash.com/photo-1519681393784-d120267933ba), [city](https://images.unsplash.com/photo-1519501025264-65ba15a82390), [ridge](https://images.unsplash.com/photo-1464822759023-fed622ff2c3b) and [lake](https://images.unsplash.com/photo-1470770841072-f978cf4d019e).
