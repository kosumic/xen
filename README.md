# Xen for Android

Xen opens the mobile X website in a single, full-screen Android WebView. It is an independent Rust app built with [Native Shell 0.11.1](https://github.com/longbridge/nsh/releases/tag/v0.11.1), with package ID `dev.kosumi.xen`. Sign in on x.com with your normal account. Xen needs no developer registration, client ID or API credits.

## Using Xen

- The website handles sign-in, verification, timelines, media, messages, account actions and sign-out. [The Android comparison](docs/android-reference.md) describes the differences from the official app.
- To add another account, tap your profile photo at the top left, then **More (⋯) → Add an existing account**. To switch, long-press the photo and choose the other account. These are [X’s mobile web controls](https://help.x.com/en/managing-your-account/managing-multiple-x-accounts). Their availability and appearance depend on X. All accounts in Xen share one website session.
- On phones, Home, individual posts and recognized profiles share a full-height view. The feed can scroll behind Android’s status icons and gesture handle. The header moves with the feed. A short swipe can leave just part of it visible. Reverse the swipe to bring it back. A fading blur keeps the time and battery readable.
- On a recognized profile, the banner scrolls behind the title and the profile tabs pin below it. On an individual post, **Post your reply** opens X’s editor when Xen can identify that post’s reply button.
- To block an author on a live phone timeline or in a reply, tap the **red circle with a slash** beside **⋯**. **One tap confirms the block on X.** The shortcut appears on Home, Explore, search results, lists and bookmarks. Profile pages and the original post inside a thread keep their ordinary menus. Xen checks the author against both the menu item and confirmation heading. If it can’t verify both English labels, use X’s own menu.
- When X confirms a block and offers **Unblock**, an **Account blocked** banner floats below the status bar. Tap **Undo** while the banner is visible, about six seconds on the tested Pixel. After it disappears, you can still unblock the account from its profile. [Blocking removes follows](https://help.x.com/en/using-x/blocking-and-unblocking-accounts). Undo won’t restore them.
- Xen fits recognized bottom tabs into a translucent 56 dp row. Scroll down to hide them and up to bring them back. The reply shortcut or blue **+** stays available as you scroll. The bottom controls move out of the way while you type. Xen keeps X’s tap actions and unread badges. Other layouts can still use X’s original controls.
- On the standard black Home theme, Xen uses the Android app’s grays for post text, secondary labels and bottom tabs when the site exposes matching theme colors. Light mode and custom colors keep their original appearance.
- On live phone timelines, Xen starts a mostly visible video muted when scrolling settles. Tap the speaker to unmute or mute it. If X switches to a muted preview at the edge after a small swipe, Xen tries to resume the centered clip with your sound choice. Scroll farther or tap another video to switch. Short videos up to 60 seconds loop. The next clip starts muted. Xen respects a deliberate pause.
- Reposts, quoted posts and videos shared with a creator credit can autoplay when X provides an inline player. If a muted preview starts and stops within the first 1.5 seconds, Xen can try again while the clip is still visible. After a swipe, a second immediate interruption can trigger one last attempt on the same visible clip. A tap, seek or deliberate switch to another player cancels recovery.
- During playback, a small badge at the bottom left shows time remaining and resets on each loop. The speaker sits at the bottom right. Xen keeps X’s own countdown, creator credits and audio buttons when present, and leaves GIF and LIVE labels visible.
- When a video stays paused, tap the round **Play** icon to play it in the timeline. This also works with Data Saver. Xen hides the button during playback and swipe recovery. When Xen can’t identify a playable inline video, X’s original button may open the post or full-screen viewer.
- **Hold a video → Save video** to keep a local MP4. On Android 10 and newer, look in **Movies/Xen** or your gallery. On Android 8 and 9, choose a location in the file picker. To dismiss the menu, tap **Cancel**, tap outside it or press Back.
- Saving works when X gives the player a downloadable MP4. A clip can play without offering a download. This includes streams, some message attachments and videos with downloads disabled. A saved video is separate from the Home cache and stays on the device after sign-out.
- [X saves separate autoplay preferences for the website and the official app](https://help.x.com/en/using-x/x-videos). If you keep seeing Play, check **Settings and privacy → Accessibility, display, and languages → Data usage → Autoplay** inside Xen. The website option **On cellular or Wi-Fi** allows autoplay on both networks. Xen waits until the live feed is visible and skips automatic starts when WebView or Android reports data saving on the current connection.
- Updating in place keeps existing Xen website sessions. X may still ask you to sign in again. Android Back navigates within the site. It closes a visible Home menu when X gives that menu its own history entry on the same page. Otherwise, Back from Home sends Xen to the background so you can return to the same page and scroll position while Android keeps the app alive.
- When Android closes Xen, [Home](#home-cache) can show recent posts immediately on your next visit. It switches to the live timeline automatically, even if you scroll while it loads.
- Xen limits top-level browsing to x.com. Links and sign-in providers that need to open another domain may be unavailable.
- If the site fails to load, reconnect and choose **Try again**. On the error screen, **Clear local session** asks for confirmation before signing out **all accounts in Xen** and removing the saved posts, cookies and site storage. It leaves other apps and browsers signed in.

## Home cache

Read Home normally to fill the cache. Xen starts saving once the first posts settle on a fully loaded Home page and checks again when you pause scrolling. It keeps up to 30 recent posts from the last recognized Home tab, with the last screen of posts first. It can also save your account picture, the timeline labels, bottom tab icons, author pictures, photos and a still frame from a visible video. It makes no separate requests for media or posts.

Xen reads the saved feed while it opens the live page. It lays out enough posts to fill the screen first, then adds the rest. Complete posts can keep their last displayed layout, including line breaks, badges and counts. Xen fits older or partly visible posts to the current screen using saved text and thumbnails. It also does this after you change the display size, theme or text scale. Media that wasn't visible or couldn't be captured may appear as a label.

Saved posts appear between Home’s timeline selector and bottom tabs. Tap **Home** to scroll back to the top. When connected, you can open a post, start composing or navigate to another section while the timeline loads. The account menu and timeline changes wait for X’s controls. While a post is still cached, tapping it opens the post on X. Replies, likes and video playback require the live site.

Xen makes the website’s controls available as soon as they appear. The saved rows stay in place until live posts arrive. Opening another page, a menu or a prompt clears the saved rows from view. If you scroll while waiting, Xen tries to keep the same post in view when X has already loaded it. A different feed may start at a different position.

If X shows “Something went wrong. Try reloading.” on Home, tap X’s **Retry**. Recent posts can stay visible below the button. If the same error is still visible three seconds after your tap, Xen reloads Home once. Leaving the page or opening a menu cancels that fallback.

If you’re signed in and online but have no saved posts, Home shows placeholders while the first posts load. You can open Search, Notifications, Direct Messages or Compose right away. **Reload** becomes available after eight seconds if X is still loading without a Retry button. During sign-in, a progress line appears after two seconds.

If Home is still blank or showing a spinner after about 12 seconds in the foreground, Xen can reload it once automatically. It skips this step if you interact with the website, X offers Retry, a prompt appears or the device is offline. The reload starts a fresh request. [Time to live posts](docs/android-reference.md#home-startup-and-profile-transitions-in-xen-0629) still depends on X and your connection.

When Android reports that you’re offline, Home opens from the cache and refreshes when you reconnect. If a page load fails, **Try again** retries it and **Close** reveals the error screen.

On upgrade, or when Xen sees posts but can’t identify their links, you may see a read-only picture of Home. The first visit without a cache still needs a connection. To remove cached posts without signing out, clear Xen’s cache in Android settings. You can also scroll to the bottom of the cached list and tap **Clear saved posts** while offline or if loading stalls. Reading Home again can refill it.

### Web scripts

Xen checks its local cache for every eligible public JavaScript file requested while Home starts, including the smaller files X loads after its first scripts. Each version has its own URL. WebView handles new versions and cache misses immediately. Saved files work on metered connections too.

Once Home is ready, Xen uses an unmetered connection to download missing scripts and check older copies in the background. These requests go directly to `abs.twimg.com` without website credentials. A new file can therefore download twice on its first visit. Xen checks for an unmetered connection before each request.

The worker checks a saved file after one day or halfway through its lifetime, whichever comes first. A usable copy stays available while the check runs. Files expire at the server’s time limit or seven days, whichever comes first. Xen stores up to 64 MiB in its private script cache, with a 3 MiB limit per file. When space runs low it removes old versions unused by the current launch first. Clearing the app cache in Android removes both scripts and saved posts.

## Local ad filtering

Filtering is on automatically. [The filter](src/site/filter.js) hides posts, trends and suggested accounts with recognized ad labels or promotion markers. It also checks post text for common sponsorship disclosures such as `#ad` and `#sponsored`. It checks newly loaded rows as you scroll and restores rows that X reuses for ordinary posts. Filtering pauses on sign-in, account verification, settings, message, composer and Premium signup pages.

Xen also hides recognized X Premium offers in the header and sidebar. It keeps creator subscription buttons and shared links. This changes what appears on screen. X can still load its resources and count impressions. Unlabeled promotions, embedded video ads and new layouts can slip through, and posts discussing sponsorship tags may be hidden.

## Session privacy

Enter credentials and verification codes only on X’s page. Android WebView manages the site’s cookies, cache and storage inside Xen. The Rust app keeps a start-page preference and an encrypted Home cache. The [Android script cache](android/ScriptCache.java) handles only public, versioned startup scripts. Feed, account, sign-in, chat and playback requests stay with the website. Xen does not import browser sessions or send posts to a filtering service.

Only tapping **Save video** in the Android menu starts a [video download](android/VideoFile.java). It goes directly to `video.twimg.com` without website credentials. The saved video is visible to other apps with access to your media.

Xen samples only the foreground WebView at the exact Home URL after scrolling stops. It skips recognized forms, keyboards, dialogs and menus. The cache can include private timeline content, author names, handles, post IDs, timestamps, pictures, visible timeline labels and the small account photo shown on Home. Xen rebuilds each post link from a validated handle and ID, dropping query parameters. The cache stores plain text and still images. It runs no saved page scripts.

Xen encrypts this cache with AES-GCM using an Android Keystore key. It stores one file of up to 3 MiB in its private cache directory. Xen excludes entries last seen 24 hours ago or longer and clears the cache on a detected account change, sign-out or local session reset. Android can reclaim the file at any time.

Cached posts can appear before X rechecks a previous session. Anyone who can open Xen on your unlocked device may see it. A saved post can remain visible after it changes or disappears on X. A website layout change or a prompt that appears without a route change can evade the checks.

Xen allows screenshots and screen recordings on every screen, including startup, sign-in, verification, account selection and settings. These screens can also appear in Android’s recent apps preview. Pause screen sharing before entering private information and check captures for sensitive details before sharing them.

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

The script builds an ARM64-only APK and signs it with the local Android debug key by default. It passes output and signing options through to `nsh package`. Use the script to include the [WebView hooks](android/webview.patch). It compiles a temporary copy of NSH’s Cargo-locked Java sources with the SDK and leaves the originals unchanged. The Nix shell includes `jq` and GNU `patch` for this step.

On NixOS, if the NDK is shared with a separate Android SDK, pass both paths to the shell. For example, with the shared Herdr NDK in the same workspace, run this from the Xen project root.

```sh
ANDROID_HOME="$HOME/Android/Sdk" \
ANDROID_NDK_HOME="$PWD/../.android-sdk-herdr/ndk/27.1.12297006" \
nix develop -c ./scripts/package-android.sh --out dist
```

## CI and Android releases

[CI](.github/workflows/ci.yml) runs on pushes and pull requests. It checks JavaScript and shell syntax, app and runtime versions, Rust formatting, host and Android Clippy, Rust tests, Java cache and video tests, Native Shell configuration and locked Rust dependencies. Dependabot checks Cargo and GitHub Actions weekly. Dependency Review runs on relevant pull requests, and CodeQL checks JavaScript.

On `master`, CI also builds an ARM64 test APK with [Xen’s packaging script](scripts/package-android.sh), verifies the package, version, build number, ABI, alignment and signature, and keeps the APK and SHA-256 checksum for 14 days. The runner uses a temporary test key. [Android requires a compatible signing key for updates](https://developer.android.com/studio/publish/app-signing). Switching from a local debug build to the release key can require uninstalling Xen, which clears local data.

To prepare a release, update the version in `Cargo.toml`, `Cargo.lock` and `nsh.json`, and increment `build` in `nsh.json`. In **Actions → Release Android APK**, choose `master` and enter the matching unused tag, such as `v0.6.27`. Leave **publish** off for a signing rehearsal. Enabling it creates a GitHub release at the tested commit with `Xen-arm64.apk` and `Xen-arm64.apk.sha256`. The [release workflow](.github/workflows/release.yml) rejects existing tags.

The `android-release` environment allows only `master`. Its signing step reads `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD` and `ANDROID_KEY_ALIAS`. Set `ANDROID_KEY_PASSWORD` only if the key has a separate password. The signed APK must match the [release certificate SHA-256](android/release-certificate.sha256). Keep the keystore and its password backed up outside the repository.

## Development

[src/lib.rs](src/lib.rs) registers the app. [src/site](src/site) handles the WebView, Android Back, session recovery, load errors and the local filter.

Run `nix develop -c ./scripts/check.sh` with the Android NDK configured to reproduce the version, lint, test and Native Shell checks. You can also run `cargo test --locked`, `./scripts/test-script-cache.sh`, `./scripts/test-video.sh` and `nsh check` individually in the development shell. The headless tests cover layout, keyboard resizing, preview dismissal, delayed startup, sign-in redirects, session upgrades, offline recovery and sign-out. The script cache tests use temporary files and synthetic responses to exercise background refresh, expiry and failure recovery. The video tests cover media links, complete MP4 transfers and failed downloads. No X account is needed.

Serve [tests/startup.html](tests/startup.html) and [src/site/ready.js](src/site/ready.js) at their respective paths on localhost to check the automatic switch from cached posts to the live page. The fixture simulates loading, visible and hidden posts, account prompts, sign-in controls and a retry above saved posts.

Serve [tests/cache.html](tests/cache.html) with [preview.js](src/site/preview.js), [accounts.js](src/site/accounts.js) and [filter.js](src/site/filter.js) at their relative paths on localhost. It checks saved text and thumbnails, promotion filtering, account changes, tab selection and pages that must stay out of the cache.

Open [tests/filter.html](tests/filter.html) locally in a browser for synthetic ad and ordinary-post examples. For the additional in-page navigation checks, serve just that file and [src/site/filter.js](src/site/filter.js) over localhost at their respective paths. A passing page shows a green result with the number of checks. The fixtures make no requests to X.

Open [tests/navigation.html](tests/navigation.html) in a visible phone-sized viewport to check translucent tabs, tap targets, Home colors, menu dismissal and scrolling. The Home checks cover partial swipes, direction changes, the status bar and a live event arriving below the timeline selector. Append `#demo` to try scrolling by hand. [tests/routes.html](tests/routes.html) covers profile tabs, the post title, the reply shortcut and leaving those screens. Serve the test pages, [navigation.js](src/site/navigation.js) and [navigation.css](src/site/navigation.css) over localhost with their relative paths intact. At widths of 512 CSS pixels or more the tests check that the original controls remain unchanged.

Serve [tests/block.html](tests/block.html) the same way, including [block.js](src/site/block.js). Tap the block icon on the indicated mock post or reply once for each case and tap **Undo** when prompted. The page checks which account reaches confirmation, nested menus, interrupted actions, stale dialogs, reused rows and the lifetime of the floating banner. It uses local controls and makes no requests to X.

Serve [tests/video.html](tests/video.html) and [tests/autoplay.html](tests/autoplay.html) on localhost with [video.js](src/site/video.js), [autoplay.js](src/site/autoplay.js), [navigation.js](src/site/navigation.js) and [navigation.css](src/site/navigation.css) at their relative paths. Use a visible, touch-enabled Android WebView under 512 CSS pixels wide with the app’s media settings. The first page checks playback during swipes and interruptions. The second records a moving canvas locally, then checks muted starts, inline Play and replay, sound controls, the countdown through loops and scrolls, clip changes, pauses, overlays and late-loading media. Neither fixture needs a camera, external media files or an X session.

Serve [tests/save-video.html](tests/save-video.html) the same way and hold the indicated player or button for each step. It checks which clip reaches the Android menu, including a blocked download and a replaced player, without contacting X or writing a file.
