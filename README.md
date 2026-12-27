# Xen for Android

Xen is an independent Android client for X, built in Rust with [Native Shell 0.11.1](https://github.com/longbridge/nsh/releases/tag/v0.11.1). It installs as `dev.kosumi.xen`. The timeline, tabs, search, profiles, post viewer, composer and settings use native NSH components. Only X’s sign-in page uses an Android WebView. There is no TypeScript app, bundled JavaScript runtime or ad SDK.

<img src="docs/welcome.png" alt="Sign in or explore offline" width="220"> <img src="docs/following-light.png" alt="Following timeline in light mode" width="220"> <img src="docs/following-dark.png" alt="Following timeline in dark mode" width="220">

## Sign in with an X account

1. Tap **Sign in with X**. Xen opens `https://x.com/i/flow/login` in a temporary Android WebView.
2. Enter your username, email or phone on X’s page. Tap **Hide keyboard** if the keyboard covers **Continue**. Use **Continue** inside X’s form and complete any verification X requests. Navigation is limited to `x.com`, so sign-in with an external provider may be unavailable.
3. Xen closes the WebView and asks X to confirm the signed-in account. After confirmation, **Following** opens in the native client. Tap your avatar and **Sign out** to remove the saved session.

The percentage shows Android’s progress loading the page. X may still be preparing the form after the percentage disappears. If the device goes offline, reconnect before continuing. If the logo or form stays stuck, **Reload** opens a fresh copy of the sign-in page and discards unfinished entries.

Xen watches for X’s home page, including when X updates the screen without a full page load. If you’ve finished on X and the page stays open, tap **Check sign-in**. This checks for a completed session on your device and starts account verification if one is available. It never submits or repeats a form entry.

**Checking your account** shows which step Xen is waiting for. A temporary network failure offers **Retry check** so you can continue without typing your password again. Xen keeps this pending session in memory until X confirms your profile. Cancelling, closing the app’s process, an access denial or the ten-minute sign-in deadline discards it. Reloads and retries share that deadline.

If the check stops at **Couldn’t finish sign-in**, look for the failed step and any HTTP or X error code. A redirect such as HTTP 302, a refused request such as HTTP 403 and a website error inside an HTTP 200 response have different meanings. A failed public file download says nothing about your account. For a home page or profile failure, check [x.com](https://x.com) for [account verification prompts or limits](https://help.x.com/en/managing-your-account/locked-and-limited-accounts). When reporting a failure, share only the step and codes.

**Website access is experimental.** This path uses your website session, with no developer ID or X API credit setup. It never falls back to the paid API. The architecture is inspired by [MaterialX](https://github.com/Grabstertv/MaterialX). X’s website operations are undocumented, can change, and may require access that X does not grant to independent clients. A successful login page alone does not guarantee access to posts. Xen does not borrow another app’s credentials or reproduce X’s client-verification mechanism. If a request is denied, Xen reports that failure. See [X’s terms](https://x.com/en/tos) and [MaterialX’s disclaimer](https://github.com/Grabstertv/MaterialX#disclaimer) before using your account.

**Explore offline** opens a separate example timeline. Posts, photos and reactions there stay on the device. Open the account menu using the top-left avatar to leave the preview. Xen never substitutes example posts for a failed account request.

## Session privacy

- Enter credentials only on X’s page. Xen does not read login fields, inject login scripts, import other apps’ cookies or use a proxy. The session can act on your account. Only sign in on a device you trust.
- WebView follows the site’s HTTP cache rules so it can reuse files such as scripts on retries. Xen clears cookies and web storage on exit and when recovering an interrupted sign-in. It requests Android screenshot protection while the sign-in page is displayed.
- The website session and CSRF value go only to HTTPS requests on `x.com`. The app downloads the website’s operation names and field settings from a restricted `abs.twimg.com` script URL without credentials. Native requests do not follow redirects or execute downloaded scripts.
- The website client honors session renewal and expiry, and waits out the server’s `Retry-After` interval on rate limits. It never automatically repeats a failed write. Android’s cookie interface exposes only the initial values, so Xen relies on X to report initial session expiry. It also checks expiry times provided during cookie renewal locally.
- [NSH secure storage](https://github.com/SuperNSH/secure-storage) protects the saved account using Android Keystore and an encrypted file in the app’s no-backup directory. Regular app storage holds settings, an interrupted-sign-in marker, an optional public client ID and offline preview content. Live timelines stay in memory.
- **Sign out** removes the local grant. To end a server-side session, use X’s **Settings and privacy → Security and account access → Apps and sessions**.

## Optional developer sign-in

**Developer sign-in** is an independent [OAuth 2.0 authorization code flow with PKCE](https://docs.x.com/fundamentals/authentication/oauth-2-0/authorization-code). It opens the system browser. [X API usage may consume paid credits](https://docs.x.com/x-api/getting-started/pricing).

1. Register a Native App in the [X developer console](https://console.x.com/). Enable OAuth 2.0 and the permissions needed to read and write posts.
2. Set the exact callback URL to `dev.kosumi.xen://oauth`. Tap the URL in Xen to copy it.
3. Enter the **public OAuth 2.0 Client ID** in Xen and choose **Continue to X**. Never enter a client secret, password, token or cookie in this field.

## Read and post

- Swipe between **Following** and **For you**. Website accounts request separate X timelines. OAuth accounts start from the [reverse chronological home timeline](https://docs.x.com/x-api/users/get-timeline). For OAuth and offline preview, **For you** sorts those same posts by likes and reposts.
- Xen requests feeds without promoted content and locally filters ad markers, paid partnerships, common disclosures like `#ad` and `#sponsored`, and posts quoting or reposting flagged content. Undisclosed promotions can still appear. Discussing a disclosure can trigger a false positive.
- Use the post menu to hide a post or mute an author. Tap **Undo** to bring a hidden post back. **Timeline settings** controls hidden posts, muted words or @handles, reposts and system, light or dark appearance.
- The home feeds keep separate reading positions. Pull down or tap the selected tab to refresh. Tap a name for a profile, a post for its thread or a photo for the gallery. **Search** supports Top, Latest and People.
- Tap **+** to compose a text post, or reply, quote, like, repost, bookmark, follow, copy and share. X must confirm account changes. Photo attachments are available in OAuth mode and offline preview. If sending a post times out, check your X profile before retrying.
- **Notifications** shows mentions. **Messages** opens X Chat externally for website accounts. OAuth users can optionally grant `dm.read` for a native conversation list. External pages are outside Xen’s filters.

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

You can preconfigure the optional developer sign-in by supplying a public ID at build time.

```sh
X_CLIENT_ID=your-public-client-id ./scripts/package-android.sh --out dist
```

The script builds an ARM64-only APK and signs it with the local Android debug key by default. It passes output and signing options through to `nsh package`.

On NixOS, if the NDK is shared with a separate Android SDK, pass both paths to the shell. For example, with the shared Herdr NDK in the same workspace, run this from the Xen project root.

```sh
ANDROID_HOME="$HOME/Android/Sdk" \
ANDROID_NDK_HOME="$PWD/../.android-sdk-herdr/ndk/27.1.12297006" \
nix develop -c ./scripts/package-android.sh --out dist
```

## Development

The app starts in [src/lib.rs](src/lib.rs). [src/ui](src/ui) builds the screens and [src/store.rs](src/store.rs) owns navigation, requests and preferences. [src/site](src/site) handles the Android sign-in surface, website operations and timeline decoding. [src/decode.rs](src/decode.rs) resolves X API expansions. [src/auth.rs](src/auth.rs) manages the account vault and optional OAuth flow.

Run `nsh test` or `cargo test --locked` for [website session tests](src/site/tests.rs) and [Android behavior tests](tests/android.rs). They use NSH’s headless engine, in-memory storage and synthetic responses. No account is required.

The Android 16 emulator checks covered X’s public sign-in form, keyboard visibility, connection loss, cancellation, an interrupted sign-in and the native offline timeline. Disconnected tests used a local page to check both orders of events when X changes pages and the session arrives. A fictional account exercised Android cookie cleanup, Keystore persistence, session renewal, ad filtering and sign-out. The headless tests cover slow downloads, retrying a profile check, cancellation, expiry and access denials. Live signed-in timelines and account changes remain unverified.

## Sample photos

The fictional sample accounts use [Unsplash](https://unsplash.com/license) photography. The bundled images are [Alex](https://images.unsplash.com/photo-1500648767791-00dcc994a43e), [Lena](https://images.unsplash.com/photo-1534528741775-53994a69daeb), [Noah](https://images.unsplash.com/photo-1506794778202-cad84cf45f1d), [Maya](https://images.unsplash.com/photo-1531123897727-8f129e1688ce), [Leo](https://images.unsplash.com/photo-1507003211169-0a1dd7228f2d), [peaks](https://images.unsplash.com/photo-1519681393784-d120267933ba), [city](https://images.unsplash.com/photo-1519501025264-65ba15a82390), [ridge](https://images.unsplash.com/photo-1464822759023-fed622ff2c3b) and [lake](https://images.unsplash.com/photo-1470770841072-f978cf4d019e).
