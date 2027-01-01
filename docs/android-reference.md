# X for Android and Xen

Xen uses X’s mobile website for the live account and feed. The official Android package has its own timeline data layer, layout components and background services. This explains why the two apps can differ even when they display the same account.

## What the reference shows

I inspected [X 12.19.1-release.0 from APKMirror](https://www.apkmirror.com/apk/x-corp/twitter/x-12-19-1-release-0-release/x-12-19-1-release-0-android-apk-download/) (`com.twitter.android`, version code `312191000`). The base APK and the ARM64, English and xhdpi splits had one matching signer. Its SHA-256 fingerprint matches [X’s published Android app association](https://x.com/.well-known/assetlinks.json).

```text
0F:D9:A0:CF:B0:7B:65:95:09:97:B4:EA:EB:DC:53:93:13:92:39:1A:A4:06:53:8A:3B:04:07:3B:C2:CE:2F:E9
```

The evidence below comes from the manifest, packaged layout XML, resource values and named components in the app. A packaged feature can be disabled or vary by account. The emulator reached X’s signed-out screens. The signed-in layout comparison uses the supplied screenshot.

| Area | Evidence in X | How Xen handles it |
| --- | --- | --- |
| Cold start | A baseline profile, `TimelineLocalDataSourceImpl`, `home-timeline-cache-render`, `home-timeline-cached-ttft` and `home-timeline-api-prefetch` indicate support for loading cached timeline data and prefetching. | Restore recent Home posts from an encrypted local cache and reuse public, versioned startup scripts within a 64 MiB budget. X’s website makes the live feed request. |
| Main navigation | `main_activity_app_bar` contains a drawer, an app bar, `BottomBarsContainer` and `MainBadgeableTabLayout`. The Home layout references `main_tabs_height`, which resolves to 56 dp. | Fit recognized X phone tabs into a 56 dp bar. Android Back navigates inside X and leaves the app from Home. |
| Feed | Home layouts, a refreshable recycler view, a pinned-timeline reorder activity and a new-posts indicator are packaged separately. | X’s page owns scrolling, refresh, timeline selection and ordering. Xen rechecks rows that the page inserts or reuses. |
| Promotions | Separate resources exist for promoted posts, promoted trends, ad badges, video ad controls and Premium offers. `home_nav_upsell_premium` inflates an `UpsellButtonView`. Creator subscriptions have separate controls. | Hide detected promotional rows and X signup offers locally. Keep creator subscription buttons, shared links, purchase dialogs and ordinary posts. A video ad embedded in media can still play. |
| Reading and posting | Dedicated activities handle profiles, post detail, search filters, bookmarks, drafts, composition and image editing. | Use the corresponding website screens when available. Native draft storage and photo editing can differ. |
| Media | An immersive player, a docked-media browser and `AVPlaybackService` support several playback surfaces. | Inline videos start muted with a countdown and speaker control. Hold an eligible video and tap **Save video** to save an MP4 to Android. Xen has no independent background player. |
| Notifications and chat | The manifest declares Firebase messaging, notification dispatch and a chat reply receiver. | Read notifications and messages in X. Xen has no separate push service or Android quick reply. |
| Sign-in | The package includes activities for login, challenges, verification and WebAuthn. | X handles all sign-in prompts. Xen keeps the website session inside its own WebView. |

## Home startup and profile transitions in Xen 0.6.29

On a signed-in Pixel 9 Pro on Wi-Fi, three repeat cold starts of a timing build of 0.6.27 took 234–269 ms to submit the first frame with a saved post. Live posts took 3.00–3.74 seconds. Saving the new posts took another 1.41–2.27 seconds. Closing Home quickly could leave the next launch without a recent copy.

One slower launch after an update to a timing build of 0.6.28 took 2.03 seconds for the first saved frame and 5.53 seconds for live posts. The page started its feed request around 3.11 seconds and received the response around 4.63 seconds. All 41 eligible requests that reached Xen’s script cache were hits. These timings start at process creation. They describe different launches and do not establish a speed difference between versions.

Xen now checks for readable posts when Android first shows a new Home document. Empty post boxes and spinners keep the local feed in place. A signed-in launch with no usable cache shows Home controls and placeholders. The first confirmed Home feed gets two early scroll checks. [Saving](../src/site/android/preview.rs) still requires a stable foreground view, a completed document and two matching samples. A failed write can be retried.

In the Pixel recording, the same content jumped by 153 physical pixels, sometimes 306 pixels in a single frame, on entry to a profile and on Back. Android was moving the WebView by the height of the status bar while the page changed its own padding independently. Xen now keeps the same full-height view while the site replaces the header. A matching profile banner can fill the top edge before either toolbar arrives. [The route checks](../tests/routes.html) exercise delayed controls, a failed navigation and history changing before the outgoing banner disappears.

On an Android 16 emulator with WebView 133, a generated timeline opened a profile and returned to Home four times. The test sampled 419 animation frames per build. In 0.6.28 the viewport height changed in 231 frames, the banner was displaced in 116 and the header was displaced in 211. In 0.6.29 all three counts were zero. A second test showed the banner five frames before the controls while Home still reserved space for its two-row header. Matching the height of that spacer kept the banner in place across four more round trips and 439 frames. The emulator used a 117 px status inset. The standalone route checks also exercised the Pixel’s 68 CSS pixel inset.

For startup, two temporary builds ran in alternating order on the same emulator at 960 × 2142 pixels, 360 dpi and 1.3× text size. Both kept six generated posts across cold starts. After a warm-up pair the local site waited 3.3 seconds before adding posts on each visit.

| Median across eight pairs | 0.6.28 | 0.6.29 |
| --- | ---: | ---: |
| Process start to first saved frame submitted | 1.23 s | 1.18 s |
| Process start to first live post detected | 4.25 s | 4.19 s |
| First detection to writing the new cache file | 1.83 s | 0.73 s |

The first save was earlier in all eight pairs. In six separate pairs with an in-place install before each launch, the median time to the saved frame went from 2.11 to 1.77 seconds and time to live posts went from 4.26 to 4.79 seconds. Process startup varied considerably. With an unrelated image taking five seconds to load in four more install pairs, the median delay between adding the posts and detecting them fell from 489 to 315 ms. These measurements time the app’s response to a local page. They cannot predict the time X takes to return new posts.

## Cached Home with screenshots enabled

Xen now allows screenshots throughout startup and sign-in. After an in-place update on the emulator, a screenshot showed the empty sign-in form. The original APK hid the window. See [session privacy](../README.md#session-privacy) for what can appear in captures.

[Xen reads the encrypted cache](../src/site/mod.rs) while building the first WebView. [The saved feed](../src/site/preview.rs) lays out enough posts to fill the screen, then adds the rest. [Image loading](../src/site/android/preview/bitmap.rs) keeps JPEGs compressed until their rows appear. A complete post image already includes the avatar and any static photo.

Two temporary ARM64 builds ran on the same Android 16 emulator with WebView 133. Both saved generated posts through Xen’s encrypted cache. The two thumbnail feeds contained four posts or 30 posts. The larger one repeated the four posts with distinct IDs. A third feed kept the first three of 30 posts as complete images. A local page waited two seconds to respond and supplied no live posts. Launch order alternated between pairs. Android reported a cold start every time.

| Median with recording off | Original 0.6.28 | Updated | Updated faster |
| --- | ---: | ---: | ---: |
| Launch to cached frame, 4 posts | 2.76 s | 2.57 s | 12 of 16 |
| Launch to cached frame, 30 posts | 2.75 s | 2.84 s | 7 of 16 |
| Launch to cached frame, 30 posts with complete images | 3.05 s | 1.59 s | 6 of 8 |
| App view to cached frame, 4 posts | 1.79 s | 1.05 s | 12 of 16 |
| App view to cached frame, 30 posts | 1.83 s | 1.31 s | 11 of 16 |
| App view to cached frame, 30 posts with complete images | 1.39 s | 0.68 s | 6 of 8 |
| App view to start of read, 30 posts | 115 ms | 28.5 ms | 14 of 16 |
| Read to data ready for layout, 30 posts | 92.5 ms | 59.5 ms | 11 of 16 |
| Read to data ready, 30 posts with complete images | 163.5 ms | 62.5 ms | 8 of 8 |

Launch starts at the on-device command. App view creation starts at Xen’s Rust root, after Android and the runtime have already done some work. The cached frame is the first frame submitted to Android with a visible saved row in the layout. The screen can present it later. Images can finish decoding after the feed data is ready.

In a separate 30-post trace with thumbnails, the first cached frame used 127 UI nodes and 382 layout calculations, down from 297 and 802. With complete images, the first frame used 43 nodes and 51 layout calculations, down from 273 and 690. Process startup and host load varied widely on this x86-64 emulator running ARM code. Less layout work did not guarantee a faster launch.

| Median with recording on, 30 posts | Original 0.6.28 | Updated | Updated faster |
| --- | ---: | ---: | ---: |
| Launch to recorded post text | 3.25 s | 3.68 s | 2 of 6 |
| Launch to recorded photo | 3.25 s | 3.73 s | 2 of 6 |
| Data ready to frame submission | 0.77 s | 1.64 s | 1 of 6 |
| Frame submission to recorded text | 1533.5 ms | 12.3 ms | 6 of 6 |
| Launch to recorded text in a complete image | 4.99 s | 2.34 s | 5 of 6 |
| Launch to recorded photo in a complete image | 4.99 s | 2.34 s | 5 of 6 |
| Frame submission to recorded text in a complete image | 1305.5 ms | 39 ms | 6 of 6 |

With recording off, the same 30-post thumbnail feed took a median 1.52 s from data ready to frame submission in the original build and 0.94 s in the update. The recorded runs reversed that result.

The recording check matched the first post’s text and photo against the settled image across two consecutive frames. Two original-build launches outlasted an initial 10-second window. The 12 pairs above used fresh 20-second recordings. Android could hide the old window from the recorder while a person could already see the feed. These tests cannot predict live X response times or launch times on a phone.

A separate check showed that WebView’s software snapshot could flatten text above a playing video. [Isolating Home videos](../src/site/navigation.css) preserved the caption, video still and counts after saving and reopening both a generated MP4 and a canvas stream. Previously saved images can retain the old appearance until refreshed.

## Cold launch, posts and video in Xen 0.6.28 and X 12.54.3

Xen displayed its first Android window sooner in five of six signed-out pairs. Official X reached the enabled **Continue with phone** button sooner in all six. A public video link also led to sign-in. X temporarily limited sign-in on the emulator, so the two-app comparison ends at the welcome screen.

| Signed-out cold launch, median of six | Xen 0.6.28 | Official X 12.54.3-prod.01 |
| --- | ---: | ---: |
| Android first window | 443 ms | 597 ms |
| Enabled sign-in button detected | 6.15 s | 2.98 s |

The apps shared a fresh guest profile on an Android 16 emulator. Both had run before. Each pair alternated which app launched first. Force-stopping the app kept its disk cache, and Android reported `COLD` for all 12 starts. First window uses `am start -W` TotalTime. Button timing starts at the on-device launch command. The median interval between UI Automator’s last miss and first detection was 108 ms for Xen and 911 ms for X. In every pair, X’s button was detected before Xen’s last miss.

### Signed-in Xen

Across six cold starts, Android reported a median **0.51 s** to the first window. From the on-device launch command, the screen recordings first showed saved posts at **3.04 s** (2.22–6.67 s) and the live header and first row at **5.60 s** (3.84–9.83 s). The emulator restarted before the sixth completed run, so the warm-up was repeated.

**The recording cannot tell us when the user first saw saved posts.** The tested 0.6.28 build applied Android’s [`FLAG_SECURE`](https://developer.android.com/security/fraud-prevention/activities#flag_secure) to the whole window during startup in case Home redirected to sign-in. It restored the saved feed alongside WebView startup. On a successful Home launch, protection stayed on until WebView reported that the document had loaded. A person could see the native feed while the recording was still blank.

| From tap to visible result in Xen | First visit | Median of six repeats | Repeat range |
| --- | ---: | ---: | ---: |
| Post text in detail | 1.85 s | 0.72 s | 0.48–4.53 s |
| Video moving in that post | 3.88 s | 1.75 s | 1.11–5.29 s |
| Fullscreen still image after tapping a playing clip | 2.87 s | 0.43 s | 0.35–1.05 s |
| Motion in the fullscreen player | 5.29 s | 1.96 s | 1.50–2.73 s |

The first two rows start with a tap on the same post’s text in For You. The last two use a second clip. On that clip, tapping **Play** in the feed took 0.56 s to show motion in one observation. Resuming the buffered clip in fullscreen took a median of 95 ms across six taps. The median wait between the fullscreen still and moving video was 1.51 s on repeat opens.

Tap timing starts when Android finishes injecting the tap. The motion check used changes inside the video, away from controls and the central spinner, in at least three frames within half a second. A stricter check at the full recording resolution gave a repeat median of 1.98 s for fullscreen playback. These timings include capture overhead and vary with host load and the network. Both apps used ARM64 translation on the same x86-64 emulator with four virtual CPUs, 4 GiB RAM, a 960 × 2142 display at 360 dpi, dark mode and 1.3× font scale. Xen used Android WebView 133.

### Why a cached launch can look slow

A temporary 0.6.28 build saved synthetic posts through [Xen’s encrypted Home cache](../src/site/android/preview.rs). On a fresh emulator with the same configuration, six pairs of cold starts alternated which launch received a local Home document immediately and which waited two seconds. The test page showed no live posts. Android’s [frame commit callback](https://developer.android.com/reference/android/view/ViewTreeObserver#registerFrameCommitCallback(java.lang.Runnable)) timed the first frame submitted with a visible cached row in the layout. The display can present it later.

| Median of six launches per condition | Immediate response | Response delayed 2 s |
| --- | ---: | ---: |
| Time spent reading, decrypting and decoding the saved feed | 44 ms | 39 ms |
| Launch command to cached frame submission | 3.12 s | 3.06 s |
| Launch command to first recorded post text | 3.18 s | 4.66 s |
| Gap between submission and recording, measured within each run | 83 ms | 1.58 s |

Across these 12 launches, the median cache work took **39 ms**. The third pair illustrates how two recordings near three seconds can have different causes. All four intervals below are consecutive, in milliseconds.

| Third pair | Launch to cache read | Read, decrypt and decode | Decode to frame submission | Submission to recording | Total to recorded text |
| --- | ---: | ---: | ---: | ---: | ---: |
| Immediate | 906 | 50 | 1,987 | 90 | 3,033 |
| Delayed 2 s | 744 | 40 | 773 | 1,580 | 3,137 |

The first interval includes starting the process, creating the app and enabling screenshot protection. The third includes building and drawing the native feed while WebView starts. In all 12 runs the recording showed text 27–72 ms after Xen lifted protection. The original signed-in recordings have no internal frame timestamps, so the size of that gap is unknown for those launches.

Two more checks ran without recording. The median time to submit a cached frame was 1.21 s offline, where Xen skips WebView, and 3.85 s online with the local document, six launches each. Startup time varied even before the cache read began. To check WebView’s role separately, another temporary build kept networking on and alternated startup order across six pairs. Waiting for the cached frame before starting WebView improved the cached time in three pairs and delayed the document request in all six. The median time to submit the row was 1.38 s with concurrent startup and 1.60 s with WebView deferred. These synthetic tests cannot predict the time to live posts on X.

## Home script cache in Xen 0.6.27

[Xen’s script cache](../android/ScriptCache.java) now looks up every eligible public script requested during Home startup. This includes the smaller files X requests after its entry scripts. The cache keeps its existing files on upgrade and matches each URL exactly. The background worker checks for an unmetered connection before each download. It uses a 64 MiB disk budget and removes older files unused by the current launch first.

On a signed-in Pixel 9 Pro, a temporary timing build measured four cold starts with the existing WebView and script caches intact. The first run followed an in-place upgrade. Each subsequent run started a new process after the preceding background work finished. All times below are milliseconds from process start. The live post column records Xen’s first Home message with post rows.

| Launch | Script cache hits / eligible requests | Scripts saved afterward | Feed request started | Feed response ended | Live posts |
| --- | ---: | ---: | ---: | ---: | ---: |
| After update | 5 / 123 | 118 | 1,993 | 3,121 | 4,134 |
| Repeat 1 | 123 / 123 | 0 | 1,054 | 1,664 | 3,255 |
| Repeat 2 | 37 / 47 | 10 | 1,114 | 1,807 | 2,708 |
| Repeat 3 | 47 / 47 | 0 | 1,126 | 1,796 | 2,752 |

The first batch finished 49.79 seconds after live posts appeared. The three repeat launches had 207 hits in 217 eligible lookups and a median of 2.75 seconds to live posts. The denominators count requests that reached Xen’s cache. WebView also reported script loads outside those lookups. Feed times use the page’s performance clock aligned to the app’s elapsed time. The two-minute delay seen in 0.6.26 testing did not recur. The sample cannot isolate the effect of the cache from changes in the network, WebView or X.

The [local checks](../tests/android/ScriptCacheTest.java) exercise 120 scripts, a metered launch in reverse request order, overlapping Home loads, network changes, version changes and eviction under storage pressure. In a separate simulation with 120 files totaling 17.29 MiB, changing 15 versioned URLs produced 105 hits and 15 background downloads. All 120 files were reused on the next launch.

## Timeline blocking and Home recovery in Xen 0.6.26

The [block icon](../src/site/block.js) appears beside the overflow menu on live phone timelines and replies. Opening a post removes the shortcut from the original post. Profile pages keep their existing controls. A route change or a recycled row cancels a pending block. At both 100% and 130% font scale, Android WebView passed 88 [timeline and reply checks](../tests/block.html) with simulated accounts.

During a Pixel cold start after an in-place update, about 120 seconds elapsed between the first Home observation and the first live post. This was much longer than the three earlier repeat launches below. The measurement identified the delay between those two events. It did not identify which request caused it.

[Xen’s startup check](../src/site/ready.js) keeps the saved feed and manual reload option available when a header action appears alongside a spinning timeline. After about 12 foreground seconds, the app checks an untouched Home page again. If Home is still empty and the device is online, the app can reload it once. The retry budget lives in the Android app so reloading the document cannot reset it. A local WebView test served a stalled Home page, observed a single reload and delivered a post on the second request. The deadline controls when recovery starts. X determines when live posts arrive.

Cached Home also keeps the heading and still frame of tall videos with short headings. The [capture code](../src/site/preview.js) now checks the height of the whole post before it crops the heading. It skips captures while the floating block notice is visible.

## Block feedback and Undo in Xen 0.6.25

During a user-initiated block on the Pixel, Xen submitted X’s confirmation 56 ms after the tap. The reply had disappeared at 80 ms. X’s **Successfully blocked.** alert first appeared at 522 ms and disappeared at 6,531 ms. Its original position was near the bottom of the page, between 897 and 952 CSS pixels from the top.

[Xen](../src/site/block.js) waits for X’s success alert with a single **Unblock** button. The alert doesn’t name the account, so the floating banner says **Account blocked**. **Undo** activates the button on that same alert. X controls how long it remains available. When X replaces or removes the alert, Xen drops the old action. If two block alerts overlap, Xen leaves both in their original positions until only one remains.

The [local reply fixture](../tests/block.html) passed 69 checks in Android WebView at 100% and 130% font scale. The tests covered a delayed success alert, a single tap on Undo, overlapping alerts, disabled controls and leaving the thread. The live test measured the block response only. The Undo test used a simulated account.

### Fresh Home launch measurements

In three cold starts on the signed-in Pixel with the 0.6.24 startup code, Xen created the WebView within 169 ms. All nine eligible startup script requests hit the local cache. Live posts appeared after 5.21, 4.35 and 3.57 seconds from process start. X loaded 121 to 123 scripts per run. Of those, 16, 4 and 3 respectively took over 900 ms, with overlapping requests. These runs did not reproduce the longer delay or isolate a single cause. Version 0.6.25 keeps the existing startup cache policy.

## Blocking a reply author in Xen 0.6.24

Xen adds a red circle-slash icon beside the reply’s overflow menu. Its screen reader label names the account. A tap runs [X’s block flow](https://help.x.com/en/using-x/blocking-and-unblocking-accounts). The [shortcut](../src/site/block.js) checks both the menu item and confirmation heading against the author in the reply’s permalink.

On the Pixel, X exposed one Block action inside two menu containers. Version 0.6.23 stopped at the menu because it treated the containers as separate choices. Version 0.6.24 counts the actions. It still stops if two actions or unrelated menus are present.

In a Pixel test build with the final click disabled, a tap on a live reply reached X’s matching confirmation in 39 ms. The [local reply fixture](../tests/block.html) passed 48 checks in Android 16 WebView. The matching nested menu led to exactly one simulated confirmation. Similar handles, **Unblock**, a reused row, another tap, Back and a late confirmation all left the simulated account untouched.

## Opening a post and returning to Home in Xen 0.6.22

In two round trips in the Pixel recording, the page moved by 153 px, exactly the height of the Android status bar. The website can mount a post’s header before Android sees the URL change, or report the URL while the old header is still visible. Xen briefly reserved space above the whole WebView during either sequence.

Home and individual post links now keep the same full-height WebView. When X removes the controls between those two screens, Xen keeps the existing top padding until the next header appears, for at most 500 ms. A drawer, dialog or different destination cancels that behavior. The [route checks](../tests/routes.html) sample the viewport and first row across the frames where the header and tabs are missing.

An Android 16 emulator exercised four open-and-back cycles with a local page, including a quick return and separate removal of the header and tabs. The old WebView moved down by the emulator’s 156 px status bar. In the updated build the WebView stayed at y = 0 with a height of 2142 px and the first row of the equal-height test pages stayed at y = 287 px.

On the Pixel running the signed build, Android reported a 960 × 2142 WebView in all 17 samples after opening a live post and all 19 after pressing Android Back. The post’s Back and reply controls appeared, followed by the Home tabs on return. Bounds sampling checks the native layout and can miss a single rendered frame.

## Home script cache in Xen 0.6.21

On a signed-in Pixel 9 Pro, the first three public scripts totaled 2.66 MiB after decompression. On three repeat cold launches, [Xen’s Android cache](../android/ScriptCache.java) served all nine requests from disk. The table measures disk reads from the first eligible request to the last of the three responses, document readiness from the start of navigation to `DOMContentLoaded`, and live posts from process start.

| Launch | All three scripts served | Document ready | Feed request duration | Live posts revealed |
| --- | ---: | ---: | ---: | ---: |
| 1 | 10 ms | 0.63 s | 2.17 s | 5.07 s |
| 2 | 5 ms | 0.59 s | 3.67 s | 7.98 s |
| 3 | 3 ms | 0.59 s | 3.18 s | 7.44 s |

The temporary timing build also tried a fourth, smaller script whose version varied between launches. Version 0.6.21 limited reuse to the first three distinct eligible URLs. The initial launch after installation had an empty script cache and took 37.67 seconds to reveal live posts. The worker saved all three files in the next 4.40 seconds. The median time to live posts on repeat launches was 7.44 seconds, compared with 4.83 seconds in the earlier runs below. Network conditions and X’s responses varied between sessions. These measurements confirm script reuse, but do not establish a speedup for live posts.

An Android 16 emulator loaded a local Home page through a service worker. Three pairs of cold launches used three scripts per page and a 900 ms network delay for each script. From the local server receiving the Home request to receiving the feed request, the median interval fell from 963 ms to 83 ms. With the files saved, all three launches requested the feed and made zero requests to the script server. Two of those launches still took longer overall because of delays before the server received the Home request.

In a separate check, the page used a saved script and displayed the test feed in 200 ms. The background worker then sent a conditional request for the script. The server delayed its reply for 4.2 seconds. The next launch used the updated version.

## Home startup in Xen 0.6.20

On a signed-in Pixel 9 Pro, the median cold start took **0.29 seconds to prepare saved posts** and **4.83 seconds to reveal live posts**. Seven launches started a new process with the existing WebView and Home caches intact. Three launches immediately after replacing the APK were measured separately. Those took 6.11, 11.31 and 7.17 seconds to reveal live posts.

Times below are seconds since Android started the process. Temporary builds recorded timing and resource counters. The first saved row reached layout at 0.28–0.33 seconds in the four ordinary launches that measured it. The probes did not measure when the display presented the first frame.

| Launch | Saved rows ready | Home document received | Feed request started | Feed response ended | Live posts revealed |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.35 | 0.37 | — | — | 3.59 |
| 2 | 0.31 | 0.35 | 1.88 | 2.57 | 3.32 |
| 3 | 0.29 | 0.35 | 1.76 | 3.15 | 4.83 |
| 4 | 0.31 | 0.39 | 1.85 | 2.54 | 3.80 |
| 5 | 0.29 | 0.34 | 4.31 | 5.29 | 6.32 |
| 6 | 0.23 | 0.35 | 6.16 | 6.82 | 7.61 |
| 7 | 0.29 | 0.43 | 3.78 | 4.46 | 5.64 |

WebView timings are aligned to the process clock at the first ready message. The first build missed the feed request when the resource timing buffer emptied. Later runs collected completed requests with a performance observer. The median request lasted 0.69 seconds across those six runs. From the first article observed in the page to [Xen dismissing the saved rows](../src/site/mod.rs) took 8–15 milliseconds. The [startup observer](../src/site/ready.js) can respond between the one-second backup checks.

The longest waits often came **before X requested the feed**. For example, the feed requests in runs 4 and 7 each took about 0.69 seconds, but X started the latter 1.93 seconds later. In runs 5–7, an early script from X’s static asset host took 2.61–2.70 seconds. WebView had already started fetching it 11–31 milliseconds before Xen’s first page script ran. Adding a preload at that point would be late. Run 2 revealed live posts while another large script was still loading, so some downloads can overlap a usable feed.

Returning from the launcher after Home or Android Back reused the running page in 44 and 35 milliseconds respectively. These are Android activity timings for resuming existing content. They measure a different operation from refreshing the feed.

## Chat tabs and the profile drawer in Xen 0.6.20

On the 960 × 2142 Pixel 9 Pro, the bottom tab targets ran from y = 1962 to 2088 on Home and from y = 1899 to 2034 in Chat. The inbox now uses the same 56 dp row and 24 dp icons as Home. Both screens measured y = 1962 to 2088 after the update. Individual conversations and message editors keep X’s own layout.

The profile drawer can start offscreen and slide into view without a route change. Xen now watches its visibility so Android can reserve the status bar as the drawer opens. On the Pixel, the avatar moved from y = 38 to 191, leaving 38 px below the status bar. Closing the drawer restored the full-height Home feed. The [navigation checks](../tests/navigation.html) also cover a drawer fading out and returning without being removed.

## Empty live events on Home in Xen 0.6.19

The dark band under the timeline selector in the Pixel screenshot was about 140 pixels tall. A 62 dp event row at the same display density reproduced it in Android WebView. When X hid the event but kept its container, Xen still blurred the first post and the container intercepted taps.

The [Home header](../src/site/navigation.js) now reserves that space only while the row contains visible text or media. The [navigation checks](../tests/navigation.html) cover events disappearing and returning, including a carousel that keeps its accessibility label. With the row empty, the timeline starts directly under the selector and the pull-to-refresh arrow stays hidden at rest.

## Cold starts and post detail in Xen 0.6.18

Xen initially places saved posts under local Home controls. As soon as X mounts its header and tabs, the website handles those controls while the same saved list remains scrollable. On a signed-in Pixel cold start, the first sample at one second showed cached content. At three seconds the website’s header and tabs were present. Around five seconds in, live posts replaced the cached rows. These measurements describe one launch. They depend on X’s response time and the WebView cache.

The Pixel’s Home header used a 35 dp account button. X painted the picture behind a transparent image, so checking the image alone missed it. Xen now also checks the visible button. It keeps up to one screen of rendered post layouts, with a small still for a video when WebView allows frame capture. A tall video can keep its header and the original aspect ratio even when its lower edge is offscreen. The appearance is discarded if the window, font scale or theme changes. Tapping a saved row opens the corresponding post. Its pictured controls only become individual actions once X supplies the live post.

On the Pixel, X paused a fully visible player twice shortly after a swipe. On another occasion a muted player started entirely above the viewport. Xen’s former **Play here** button appeared in response to the pause. Xen now waits for recovery before showing a round Play icon, gives the visible clip priority over an offscreen muted preview, and limits retries to avoid fighting a pause. Android WebView tests reproduce both cases with locally generated clips and check that taps, seeking and leaving the timeline cancel recovery.

The Home error with a blue **Retry** button previously counted as a successful load. Xen now leaves that button exposed above saved rows. In an Android WebView with a simulated failure, a successful Retry produced no extra navigation. When the handler left the error unchanged, Xen reloaded Home once after three seconds. A menu opening after the tap prevented the reload.

On the 960 × 2142 Pixel, the bottom tabs ended at y = 2088 during loading. The remaining 54 pixels were Android’s gesture area. On a post, a 56 dp reversal brought back 56 dp of the title bar. The reply shortcut stayed 8 dp above the tabs or gesture area and opened the page’s own reply action in the test fixture.

## Scrolling on Home in Xen 0.6.17

In the supplied Pixel recording, the bottom edge of the expanded header sits at y = 396 on a 960 × 2142 display. I tracked the underline below the selected timeline and compared its motion with the posts. Across 198 moving frames with the header partly visible, their vertical displacements agreed within one pixel. The header could stop partway through a swipe. A blur remained at the top after the tabs scrolled out of view.

On a recognized phone Home timeline, [Xen](../src/site/mod.rs) now lets the live page fill the status bar area. The [header](../src/site/navigation.js) follows the scroll distance up to its measured height plus the system inset. The bottom tabs keep their own threshold. The expanded header uses X’s actual controls, so its height can vary with text size and live events. The first post clears the expanded header. Later posts scroll behind the clock and battery. Cached Home, sign-in, menus and editors keep their normal top inset.

On the Pixel 9 Pro, a short swipe moved both the selector and the start of the feed by 160 px. A longer swipe revealed posts behind the status icons. X also placed a live event in a separate layer. Moving only the selector left the event over the tabs and exposed the pull-to-refresh arrow. With both rows moving together, the tabs ended at y = 414 and the event appeared at y = 436–524. The arrow remained in the page but was no longer visible at rest. The compose button still cleared the bottom tabs by 36 px.

## Compose and Home startup in Xen 0.6.16

On a Pixel 9 Pro at 960 × 2142, X put its compose link inside a dedicated `aside` in a translated container. Xen 0.6.15 treated every `aside` as a sidebar and left the pencil at y = 1953–2094 while the tabs moved. Direct Messages occupied y = 1962–2088. The [navigation code](../src/site/navigation.js) now recognizes X’s floating button inside its own container and removes the parent translation. An aside with other actions keeps its original layout.

With 0.6.16 on the same phone, the **+** occupied y = 1800–1926, leaving 36 px above the tabs. In an Android 16 WebView test using the same layout, the old button’s center activated Chat. With the fix, taps on **+** and Chat each reached the intended control. Both hid when the Android keyboard opened and returned when it closed.

The [navigation fixture](../tests/navigation.html) passed 158 checks at 960 × 2142 in dark mode with 1.3× text and 152 checks at 810 × 1800 in light mode with 1.6× text. The wide-screen check at 1280 × 2200 kept the website’s original controls.

### Time to live posts

Two cold starts on the Pixel used the same temporary timing build and website session. The second start kept WebView’s cache. Times below are seconds since the website navigation began, measured with the browser performance clock. The first post time is the first sample with an article in Home.

| Milestone | First launch | Next launch |
| --- | ---: | ---: |
| Home document received | 0.04 | 0.30 |
| Bottom tabs present | 15.5 | 2.4 |
| First post present | 77.6 | 7.1 |
| Page load event finished | 101.9 | 4.3 |

On the slower launch, three scripts from X’s static asset host took 30, 62 and 87 seconds to load. Most of that time was spent receiving data. On the next launch WebView reused cached scripts. The two runs illustrate how much startup can vary with resource delivery. They do not measure a speedup from the compose fix.

In a separate emulator check, a local page supplied posts after 12.5 seconds. The first screen capture showing live posts completed within 0.41 seconds of the page signalling their insertion. With a separate resource held open for 23 seconds, the live posts also replaced the saved list before that resource finished. [Startup detection](../src/site/ready.js) watches for usable content independently of the page load event.

## Reposted videos in Xen 0.6.15

Three live reposts on a phone-sized Home page in desktop Chrome started muted and paused after 1.05, 0.24 and 0.28 seconds. A portrait video also paused before its playback clock advanced. The media had loaded. Xen treated each interruption as a deliberate pause.

After a successful automatic start, Xen watches for one early pause. If it occurs in the first 1.5 seconds, Xen checks again after scrolling settles. The same player, post and source must still be eligible. A tap, seek, rejected start, second interruption or leaving the feed stops recovery. On a live portrait repost the clip paused at 0.26 seconds, resumed automatically 183 milliseconds later and continued past five seconds.

X sometimes groups the remaining time and the original creator in a single badge that ignores pointer events. Xen now leaves that badge intact. In a controlled interruption on a live shared video, playback resumed after 194 milliseconds with one time display and one speaker. Android 16 WebView checks used generated media, including linked quotes and both interactive and decorative credits.

Android WebView can draw a frame between one player pausing and the other dispatching its play event. Xen now checks both players before switching the active clip on that frame. A repeated Android test lost the unmuted clip on its third switch before this change. Two runs of 24 switches each passed afterward.

## Live Home playback in Xen 0.6.14

On one signed-in Home page in desktop Chrome at a phone-sized viewport (427 × 884 CSS pixels), all nine video cards had loaded inline media. All seven Play buttons belonged to those players. Five included a duration in the accessible label, such as `Play Video.   15 seconds long`. Xen 0.6.13 missed that form and left the website’s viewer button in the center. On the same paused player, the updated **Play here** control played the clip for 29 seconds on Home. This sample cannot establish how often other feeds or Android WebView receive a playable source.

After a 32-pixel scroll, the fully visible clip paused and a smaller muted video at the bottom started 18 milliseconds later. Xen used to give any playing clip priority. It now waits for X’s player selection to settle, then checks the positions and media again. It can restore the centered clip once if a muted preview in a different post took over near the edge. A tap, a keyboard action, another audio source, a changed player or a larger scroll can cancel recovery.

In a controlled replay of that switch on the two live players, the centered clip resumed after 215 milliseconds, with the speaker and countdown visible. Android 16 WebView tests used local videos and simulated the same timing. They also covered sound retention, a deliberate switch to the smaller video and scrolling the new post into the center.

## Home and inline playback in Xen 0.6.13

On a cold launch, cached posts fill Home while X loads. The old reader stayed open after a scroll, hiding the live feed and keeping video playback inactive. Live posts, account prompts and errors now replace the cache automatically. If you scroll before the live feed appears, Xen matches the post in the upper third of the screen against posts already mounted on Home. It compares IDs locally and sends only the scroll distance to the page. It skips the adjustment if X has already scrolled or the post is missing.

On a 960 × 2142 Android 16 emulator, the same post’s avatar began at y = 638 px before and after the switch. A different feed opened at its own top. A simulated verification prompt replaced cached content immediately. An offline launch showed scrollable posts in airplane mode and refreshed automatically on reconnect.

The NSH runtime already disables [WebView’s media gesture requirement](https://developer.android.com/reference/android/webkit/WebSettings#setMediaPlaybackRequiresUserGesture(boolean)). A [playback request can still fail](https://developer.mozilla.org/en-US/docs/Web/API/HTMLMediaElement/play). When an inline player remains paused, **Play here** calls its play method directly from the tap. The button lives outside the post link. A thumbnail without a video source keeps X’s original control, which can open the viewer.

On a generated feed, scrolling cached posts while the site loaded still let the first live video start muted and loop twice without a tap. In a second test, the page paused the first playback attempt immediately. One tap on **Play here** started the clip inline. The speaker enabled sound, and playback stayed active through a swipe. The post opened zero times. On simulated cellular, a clip started automatically with Data Saver off. With Data Saver on, both playback and replay waited for a tap. These checks used local media and synthetic posts. X can deliver different players to signed-in accounts.

## Remaining time in Xen 0.6.12

In the Android package above, `av_autoplay_badge` places the duration at the bottom start of the video with an 8 dp inset. `MixedMediaTextBadge` uses bold white text with 4.5 dp horizontal padding and 2 dp vertical padding. The background is 50% black with 4 dp corners. At the Pixel’s screen width, the text size resolves to 12 sp.

Xen positions the countdown at the bottom left and keeps the speaker at the bottom right. The countdown follows the inline player’s current time, including pauses for buffering, seeks and loops. It accepts no taps. A pause restores the page’s controls. Xen skips its own timer for streams without a known duration, recognized GIF and LIVE labels, built-in controls and existing interactive time badges.

Android WebView reported a four-second test MP4 as 4.017 seconds. Rounding the displayed duration to tenths removed a brief `0:05` on repeat. In all 440 frames of the final emulator recording, the badge remained visible through the loops, two speaker taps and a short swipe. On a 360 dp wide display at 1.6× text size, a separate test counted from `1:00:02` through `59:59`. These checks used generated media on a local page.

## Short videos in Xen 0.6.11

[X documents separate autoplay settings for its website and apps, and a 60-second limit for looping](https://help.x.com/en/using-x/x-videos). Xen uses the website. Tapping a poster can open the viewer or the post, so Xen only starts an inline player once the page supplies its media.

On a generated Android timeline, 0.6.10 showed the same center Play icon and `0:04` badge in several cases. A visible player with a separate accessibility control stayed at zero. A clip that the page briefly started and paused during loading also stayed at zero. A third clip reached the end and stopped. The same badges could even remain over a moving clip. A screenshot alone cannot distinguish these cases.

In 0.6.11, the [timeline player](../src/site/autoplay.js) checks the visible player and waits for playback to advance before fading recognized poster controls. It loops short clips whether the site or Xen started playback. Pausing restores the controls. A still image, a refused start or a page waiting for media keeps Play available.

In the Android 16 emulator, the four-second MP4 started muted and completed four loops with one start and zero post opens. The speaker enabled Android audio through a loop and muted it again. A 61-second clip stopped after seeking near its end. With Android Data Saver enabled on simulated cellular, the test poster kept Play until Data Saver was switched off. These [playback checks](../tests/autoplay.html) and generated posts used local media. The signed-in website can serve a different player or only an image.

## Timeline video in Xen 0.6.10

The Android package above defines a 24 dp timeline audio button with a 14 dp icon, a 12 dp side margin and an 8 dp bottom margin. Its background is 50% black. X also ships a separate duration badge layout. Xen 0.6.10 added only the speaker. The visible circle has a 48 dp tap target that stays inside the video.

In Xen 0.6.9 [swipe recovery](../src/site/video.js) required a clip to be playing when the gesture started. [Timeline playback](../src/site/autoplay.js) now waits 180 ms after scrolling settles and checks that at least 60% of the clip is visible, counting at most one viewport of its height. An existing player takes priority. Otherwise Xen selects the eligible player nearest the center. When that player moves out of view Xen pauses playback it started. A newly selected clip starts muted.

The page supplies the media and still handles taps on the video itself. Xen adds a speaker only when needed. It leaves browser controls and X’s own audio controls in place. It never follows a poster link to find a source or repeatedly retries a refused start. Saved Home contains no playable video.

In an Android 16 emulator with WebView 133, the same local MP4 with no page controls stayed at 0.0 seconds on 0.6.9. On 0.6.10 it advanced from 2.8 to 5.8 seconds with one start, zero taps and sound off. The test used generated posts and a test tone. It did not use a signed-in X account. [The autoplay checks](../tests/autoplay.html) also cover scrolling within a nested feed, moving a post after layout, and a recycled player waiting for a new source.

Tapping the speaker started Android’s 44.1 kHz media output. The clip continued with sound enabled after a short swipe, and a longer swipe brought in a second clip that started muted. Neither gesture opened a post. An early fixed-position speaker briefly slipped below the video during a fast swipe. The final button scrolls with the feed. In the 720 × 1606 recording, its icon center stayed 33 to 35.5 pixels above the video’s lower edge across the 218 frames where both could be measured.

## Saved Home in Xen 0.6.9

Xen uses a temporary Rust reader while the live WebView loads. The [page checks](../src/site/preview.js) select visible posts on Home after filtering. [The cache](../src/site/cache.rs) keeps the last visible group first and merges earlier groups by post ID. A partly scrolled post can retain its previously visible photo. Thumbnails come from the displayed pixels. A saved link opens only the post’s canonical x.com address.

The Android 16 test used an ARM64 build with a generated feed on localhost. At 960 × 2142 and 1.3× text size, four test posts used 21,603 encrypted bytes. After three more swipes the file contained 11 posts and used 51,999 bytes. A separate run through 32 posts restored 30 and used 118,786 bytes. These sizes depend on the pictures and text.

- With the emulator in airplane mode and the test server disconnected, a cold start restored the list. Tapping a photo kept the reader open and showed a reconnect notice.
- Reconnecting refreshed Home behind the reader. After scrolling to the last row, the 960 × 1730 region below the header contained zero changed pixels when **Live ready** appeared.
- Tapping a thumbnail opened the original post without the test link’s tracking query. Android Back returned to Home. Selecting Following and relaunching restored just the four posts from that tab.
- On a 360 dp wide display with 1.6× and 2× text, the header placed its controls below the title and status. A simulated verification prompt dismissed the reader.
- An in-page account switch deleted the first file before the second feed appeared. Restarting showed only the second feed. **Clear saved posts** also removed the file.
- After a simulated interrupted write, Xen discarded the unreadable file. A later Home visit created a fresh cache. An idle feed left the cache’s modification time unchanged.
- When a selected post stalled, **Reload** reopened that same post. A separate install check upgraded the signed ARM64 APK from 0.6.8 to 0.6.9 in place.
- An older one-image preview still appeared during startup. A recognized feed replaced it with scrollable posts.

These results cover controlled layouts. X can change its page structure or serve a different layout to an account. The [privacy notes](../README.md#session-privacy) explain retention and who can see the reader.

## Home in Xen 0.6.8

The Android 16 test package rendered generated posts with the release navigation code. The reference measurements come from the supplied X phone screenshot and recording. Both displays measured 960 × 2142 px at 360 dpi. The emulator used WebView 133 and 1.3× font scale.

| Measurement in pixels | X on the Pixel | Xen on the emulator |
| --- | ---: | ---: |
| Divider from top | 1961 | 1962 |
| Home icon center from top | 2025 | 2026 |
| Compose center from top | 1862 | 1864 |
| Compose diameter | 126 | 126 |
| Compose travel when tabs hide | about 126 | 126 |
| Post avatar left edge and width | 18, 108 | 18, 108 |
| Media left edge | 144 | 144 |

The earlier Xen phone screenshot placed the avatar at 7 px and the media at 139 px. The posts in the two phone screenshots differ. The test captures establish the target spacing on a recognized layout. A comparison of the same post in both signed-in apps is still needed to judge live spacing, line breaks, action rows and scroll smoothness.

In the black theme, the phone screenshots showed brighter body text and darker metadata in Xen. The [Home styles](../src/site/navigation.css) now adjust the site's matching theme colors on recognized posts and tabs. The emulator rendered the same generated text in `#d9d9d9` and metadata in `#7c838a`, matching the X sample. The [navigation checks](../tests/navigation.html) cover light and custom colors, links and navigating away from Home. Different theme values or a WebView without CSS style queries can leave the original colors in place.

In 0.6.7, Android Back sent the test app to the launcher while a drawer was open. The drawer added a history entry with the same Home address. In 0.6.8, Back asks the page to dismiss a visible menu through its own history only when the immediately preceding entry has the same Home address and belongs to the same document. The page reports only a request number and whether it handled Back. The app never taps a menu item. Without a matching entry or the browser's Navigation API, Back keeps the existing Home background behavior.

In the emulator, the first Back closed the drawer and the next left Home. The settled screenshots of the scrolled feed were identical before leaving and after returning. A separate case with sign-in as the preceding entry stayed out of the sign-in form. Upgrading the production APK from 0.6.7 to 0.6.8 preserved the installation and opened X’s public sign-in choices. No new account login was used for these tests.

The navigation fixture passed 142 checks at both 1.3× and 1.6× text size in dark mode. Light mode passed 136 checks, skipping the six dark-mode route checks. The wide-screen case kept the original controls. The same build passed 23 startup, 99 filtering and 24 playback checks in WebView. The Rust suite passed 23 tests.

## Bottom bar on the Pixel 9 Pro

The Xen 0.6.2 screenshot and X recording both measure 960 × 2142 px at 2.25 px per dp. The screenshot caught Xen’s controls faded over a video. The X measurements use a settled frame at 4.20 s. Distances are rounded and measured from the physical screen edge.

| Measurement | Xen | X for Android |
| --- | ---: | ---: |
| Tab centers above the bottom | 174 px | 117 px |
| Divider above the bottom | 244 px | 181 px |
| Visible Home icon width | 56 px | 45 px |
| Compose center above the bottom | 363 px | 280 px |
| Compose diameter | 140 px | 126 px |
| Compose gap to the right edge | 49 px | 36 px |

The five tabs have the same order and their horizontal centers differ by at most 9 px. The clearest difference is vertical. Xen 0.6.2 reserved the 54 px Android gesture area. Above that boundary, Xen’s divider was about 190 px away and its tab centers were 120 px away. X’s corresponding distances were 127 px and 63 px. The previous emulator check used a synthetic 56 dp row, which verified the host spacing but missed the live page’s extra height. The screenshot alone cannot identify the page rule responsible.

In X, the bar slides down and fades out around 0.95–1.04 s. The plus button moves down about 126 px and stays visible. Both return around 1.57–1.71 s. The single Xen frame shows a pencil button and faded tabs. A recording of Xen would be needed to compare the motion.

The sample posts also differ. Media starts 162 px from the left in Xen and 144 px in X. It is about 33 px narrower in Xen. The two captures show different posts, so these margins may vary by post type.

### Xen 0.6.3

[Mobile navigation](../src/site/navigation.js) identifies the phone tab strip and floating compose button. It handles both links and buttons, including layouts where they share a wrapper. The [stylesheet](../src/site/navigation.css) sizes the original controls and leaves the host’s Android insets and font scale intact. For mobile markup examples, see the [navigation selectors in Control Panel for Twitter](https://github.com/insin/control-panel-for-twitter/blob/bde373f62540449de0ffc975c20b25d1b960a61c/script.js#L10236-L10247).

The [navigation fixture](../tests/navigation.html) starts with a 62 px row, 22 px of extra bottom padding and faded controls. It checks that a swipe moves the bar out of view while compose stays accessible. It also checks that moving controls into a dialog or navigating to sign-in restores the page’s layout. The test uses generated posts and multiple versions of the site’s markup. A signed-in X page can change independently of Xen.

In Android 16 WebView at 960 × 2142, 360 dpi, 1.3 font scale and a 54 px gesture inset, the test Home icon was 45 px wide and centered near y = 2026. The divider was at y = 1962. The 126 px compose button was centered at (862, 1864) and dropped 126 px while scrolling. The same 97 phone checks passed with light mode at 810 × 1800 and with 1.6 font scale at 960 × 2142.

### Xen 0.6.4

In 0.6.3, the WebView ended at y = 2088 on the Pixel. The last 54 px showed the host background even after the tabs slid away. With recognized mobile tabs, Xen now extends the feed behind the handle and applies Android’s measured bottom inset to the controls. This also works on [WebView versions that do not expose system insets to CSS](https://developer.android.com/develop/ui/views/layout/webapps/understand-window-insets). Scrolling moves the controls without resizing the page.

The tab background uses a 72% tint and a 16 px blur on WebViews that support the effect. These are visual estimates from the recording. In the Android 16 fixture, a colored gradient stayed visible through the bar down to the bottom edge. With the row hidden, pixels immediately above and below y = 2088 showed the same underlying gradient. The Home icon stayed centered near y = 2026, and compose moved from y = 1864 to y = 1990.

The keyboard test used a field low in the feed. The tabs and compose button hid while the keyboard was open, and the field scrolled just enough to stay visible. The Saved Home preview also fills the gesture area. Its bottom 248 px remained unchanged as the progress line and reload button appeared.

In 0.6.4, [inline video recovery](../src/site/video.js) watched a single vertical swipe for up to two seconds and checked playback once after the swipe ended. It required the same player, source and route, with at least 60% of the video’s display area visible, capped at the viewport height for tall videos.

A plain local clip kept playing in 0.6.3. To exercise the reported symptom, the test feed deliberately paused the clip on a scroll. It stayed paused in 0.6.3 and resumed from the same playback time in 0.6.4. Swiping below the video and across it both worked. Manually paused clips and clips scrolled offscreen stayed paused. This test does not identify the cause on a live X timeline.

### Xen 0.6.5

A translucent outer bar can still look solid if a second background covers the feed or if a scrolling panel ends above the tabs. Xen now clears the extra backgrounds on recognized phone controls and applies a single 52% tint with a 7 px blur. On Home, a full-width scrolling panel that ends just above the controls can extend behind them. Extra space at the end lets the last post scroll fully into view.

The Android 16 emulator rendered the same three color bands under the tabs in both builds. On the simple layout, 0.6.4 retained about 28% of the original color. With a solid backing layer, every sample in the tab row was black. In 0.6.5, samples across the row retained about 48% in both layouts, including behind the gesture area away from the handle. A local video stayed visible through the bar. At 960 × 2142 with a 54 px gesture inset, the divider remained at y = 1962 and Home was centered near (89, 2026). These figures come from test pages. The tint is a visual choice, and the live X layout can vary.

### Xen 0.6.6

On a local Home page in Android 16, moving the header into the bottom controls’ container during a 9 px scroll reproduced the overlap in 0.6.5. The container’s transform and blur made it the positioning reference for the fixed header. Both the header and the tabs started at 803 CSS px, about y = 1962 on the test screen.

Xen now moves the tab strip and compose button independently and applies the tint and blur to the strip. Recognized shared containers stay free of transforms and blur. The header leaves through the top edge and returns there when scrolling reverses. The [navigation checks](../tests/navigation.html) exercise a header added during scrolling, a shared animated container and taps on the restored controls.

The [video checks](../tests/video.html) use a moving clip and a separate layer of player controls inside the same post. A vertical swipe must actually scroll the feed. Xen listens for a pause during the swipe and for up to 1.2 seconds after scrolling settles. A gentle drag allows one early [play()](https://developer.mozilla.org/en-US/docs/Web/API/HTMLMediaElement/play) call if the original clip is still mostly visible. If playback resumes and further scrolling interrupts it again, Xen can try once more at rest. A tap, a different player, a changed source, a rejected playback request or leaving the feed cancels recovery. Xen leaves the playback time and sound settings alone.

In the emulator, a separate controls layer and a pause 780 ms after scrolling each left the clip stopped in 0.6.5. The clip resumed in 0.6.6 in both cases. These tests use generated posts and media. X can change its page structure or decline playback on a live timeline.

### Switching accounts

Xen uses [X’s mobile web account menu](https://help.x.com/en/managing-your-account/managing-multiple-x-accounts) in the existing WebView. Opening sign-in no longer requests a cookie reset. Only a confirmed **Clear local session** tells Xen to clear all accounts. The page can signal that a switch is starting without sending any account details to Rust. Xen discards the Home cache and skips previously displayed post elements while the new feed loads.

On the emulator, a local site simulated two sessions. In 0.6.4, closing the app partway through adding a second account could erase the first session on restart. In 0.6.5, the original session survived interruption and both survived a restart after the addition finished. Switching in place at the same scroll position cleared the first preview. Only the new feed appeared in Saved Home after a restart. Confirming local sign-out cleared both sessions and the image. This test used no live X accounts.

## Startup and privacy

Android’s [page-finished callback](https://developer.android.com/reference/android/webkit/WebViewClient#onPageFinished(android.webkit.WebView,%20java.lang.String)) can arrive before an interactive screen is visible. On two public sign-in loads, the document finished in about 1–2 seconds and the choices appeared after about 9 seconds. These observations describe an emulator running the public sign-in page. They do not predict a signed-in phone’s load time.

When connected, Xen keeps the live page mounted behind the labeled reader. The Home cache uses [Android Keystore](https://developer.android.com/privacy-and-security/keystore) and an app-private [cache directory excluded from Auto Backup](https://developer.android.com/identity/data/autobackup). Read the [usage and privacy notes](../README.md#session-privacy) for limitations. Xen retains its own app ID and signing key. The X installer, resources and executable code are separate from Xen’s build.

### Xen 0.6.7 and X 12.19.1

Both signed ARM64 packages ran on the same Android 16 emulator at 960 × 2142, 360 dpi, dark mode and 1.3 font scale. Android translated ARM64 on this host. X opened its public welcome screen in `XLiteActivity`. Xen opened X’s public sign-in page in Android WebView 133. Each app had already run once. The test alternated which app ran first across five pairs of cold starts, each followed by a return from Android Home.

| Signed-out milestone, median of five | Xen 0.6.7 | X 12.19.1 |
| --- | ---: | ---: |
| Android first window after force-stop | 393 ms | 736 ms |
| Continue with Phone detected after force-stop | 3.7 s | 11.6 s |
| Android brought the existing task back | 28 ms | 27 ms |

Cold starts kept each app’s disk cache. The window times use Android’s `am start -W` TotalTime. A separate UI Automator test checked for the same enabled button in each app at roughly 125 ms intervals plus the cost of the check. Cold button times ranged from 3.4 to 7.0 seconds in Xen and 11.5 to 13.6 seconds in X. These numbers describe the public screen on this emulator. They do not measure a signed-in timeline on a phone.

On a separate fresh install of a timing build, the initial Android window took 1.4 seconds. One website script took 42 seconds to load, and the email field appeared about 73 seconds after launch. A process restart with the cache intact reached that field in 9.7 seconds. Network conditions and emulator activity also varied. A first window, a completed page load and readable posts are different milestones.

#### Returning to Home

With a generated timeline, Back from Home in 0.6.6 could destroy the WebView and request the page again even when the process stayed alive. Xen 0.6.7 checks the current WebView location on Back. From Home it [moves Xen’s root task to the background](https://developer.android.com/reference/android/app/Activity#moveTaskToBack(boolean)). Five returns to the scrolled test page needed zero additional page requests and kept the same visible posts. Android can still reclaim the process. Removing the task from Recents can also require a cold launch.

After a cold launch, tabs and a spinner alone used to dismiss Saved Home. The [startup checks](../tests/startup.html) verify that a visible post, empty state, retry action or prompt can take over. On the emulator, a local page displayed its tabs 1.8 seconds after loading and its posts at 9 seconds. Saved Home stayed visible through that gap. **Show live** gives immediate access to the underlying page. The read-only image in 0.6.7 could not scroll or open posts.

## What was checked in Xen 0.6.2

The Android 16 emulator ran a separate ARM64 test package with local, generated posts. Its Home page could delay loading, open a dialog, switch routes or sign out. The production APK allows x.com only.

- The signed Xen APK reached X’s public sign-in page without entering credentials. X redirected away from the initial login path before showing the email field. Android kept screenshot protection on through that redirect. The loading indicator cleared when the controls appeared.
- After a cold restart, the saved Home image preserved the scrolled position. Taps on it had no effect on the underlying page. **Show live** dismissed the image, and visible controls dismissed it automatically.
- An overlay, menu, password form, messages route and Home URL with a query left the previous encrypted file unchanged. A verification redirect and sign-out removed the file. A delayed write that finished after sign-out discarded its image.
- A damaged file was rejected, and a later Home visit produced a new preview. The app can start without any preview.
- The [filter fixture](../tests/filter.html) passed 92 checks inside Android WebView. They cover promotion markers, ordinary posts and quotes, creator subscriptions, signup offers, reused cells and protected routes.

These checks use controlled examples. They cannot establish that every promotion in a signed-in timeline will be recognized.
