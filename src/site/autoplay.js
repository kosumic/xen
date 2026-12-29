// Work only with inline players the live page already supplied. Never tap
// a post or a poster, fetch a media URL, or replace X's player.
function timelinePlayback({videos, post, player, feed, ownerOf, visible, recovering, passive}) {
  const tried = new WeakMap();
  const parked = new WeakMap();
  const speaker = inlineSoundButton();
  const badges = inlineVideoBadges(item => update(null, item));
  const audio = document.getElementsByTagName("audio");
  const sheets = 'dialog[open],[role="dialog"],[role="alertdialog"],[aria-modal="true"],[role="menu"],[data-slot="xds-menu-content"],[data-testid="Drawer-Header"]';
  let allowed = false, focused = true, managed, looping, scheduled, timer, frame;
  let foreground, recovery, picked, swipeUntil = 0;

  function source(video) {
    // Android can retain currentSrc after a recycled post clears its
    // source. Only start media still assigned to this player.
    if (video.srcObject) return video.srcObject;
    if (video.getAttribute("src")?.trim()) return video.src;
    return video.querySelector('source[src]:not([src=""])')?.src;
  }

  function rendered(node, r = node.getBoundingClientRect(), surface = node) {
    // X can use a separate accessible control over the video pixels.
    // Keep respecting hidden posts, duplicate players and modal content.
    if (node.closest('[hidden],[inert]') || surface.closest('[aria-hidden="true"]')) return false;
    return r.width > 1 && r.height > 1 && r.top < innerHeight && r.bottom > 0 &&
      r.left < innerWidth && r.right > 0 && getComputedStyle(node).visibility === "visible" &&
      (!node.checkVisibility || node.checkVisibility({checkOpacity:true,checkVisibilityCSS:true}));
  }

  function available() {
    if (!focused || !feed()) return false;
    // Home works even while its tabs remount. On other timelines require
    // recognized phone navigation. Never take over a post's own viewer.
    const path = location.pathname;
    const timeline = /^\/(?:home|explore|search|i\/(?:bookmarks|lists\/\d+))\/?$/i;
    const profile = /^\/[a-z0-9_]{1,15}(?:\/(?:media|with_replies|likes))?\/?$/i;
    const excluded = /^\/(?:account|settings|login|logout|signup|messages|compose|oauth|notifications|i)\b/i;
    if (!timeline.test(path) && (!profile.test(path) || excluded.test(path))) return false;
    for (const sheet of document.querySelectorAll(sheets)) if (rendered(sheet)) return false;
    return true;
  }

  function candidate(video, partial = false) {
    const box = video.getBoundingClientRect();
    if (box.width < 112 || box.height < 70 || box.bottom <= 0 || box.top >= innerHeight) return;
    const owner = ownerOf(video), src = source(video);
    const surface = video.closest('[data-testid="videoComponent"]') || video.closest(player) || video;
    if (!src || !owner?.matches(post) || video.error || video.closest("aside,nav,form,[aria-busy=true]") ||
        !rendered(video, box, surface) || (!partial && !visible(video, owner, box, true))) return;
    return {video, owner, src, box, surface};
  }

  function same(a, b) {
    return a && b && a.video === b.video && a.src === b.src && a.owner === b.owner;
  }

  function unschedule() {
    clearTimeout(timer);
    scheduled = null;
  }

  // Stop only playback we initiated. A clip we paused for leaving the
  // viewport can play again on return. A person pressing Pause wins.
  function stop(transfer = false) {
    if (!managed) return;
    const {video, src} = managed;
    managed = null;
    if (transfer || source(video) !== src || video.paused || video.ended) return;
    video.pause();
    tried.delete(video);
  }

  function clear() {
    unschedule();
    release();
    // Ownership passes to the viewer when the user expands a video.
    stop(!!(document.fullscreenElement || document.pictureInPictureElement));
    updateLoop();
    speaker.hide();
    badges.clear();
  }

  function shortClip(video) {
    return !video.srcObject && video.duration > 0 && video.duration <= 60;
  }

  // Either X or Xen may have started the visible clip. Use the media
  // element's loop, and undo only changes made here on pause or handoff.
  function updateLoop(video) {
    const repeat = video && !video.paused && shortClip(video) && allowed && !navigator.connection?.saveData;
    if (looping && (!repeat || video !== looping)) {
      looping.loop = false;
      looping = null;
    }
    if (repeat && !looping && !video.loop) {
      video.loop = true;
      looping = video;
    }
  }

  function start(item, resume, settling = false) {
    const {video, src} = item;
    // Resume the same clip with its existing sound setting.
    if (!resume || tried.get(video) !== src || !video.currentTime) video.muted = true;
    tried.set(video, src);
    managed = item;
    // Home sometimes interrupts a muted autoplay twice while settling
    // after a swipe. A manual start never arms automatic recovery.
    if ((!resume || settling) && !video.controls && item.surface !== video) {
      item.startup = {path: location.pathname, settling};
    }
    remember(item);
    video.playsInline = true;
    video.play().then(() => {
      // A player can be stopped before the media clock advances. Only
      // arm recovery if play actually succeeded and was still running.
      if (managed === item && item.startup && !video.paused) item.startup.began = performance.now();
    }, () => {
      if (managed === item) {
        stop(true);
        refresh();
      }
    });
    updateLoop(video);
  }

  function cancelStartup() {
    if (managed) managed.startup = null;
  }

  function fullyVisible(box) {
    const edge = Math.min(16, box.height * .05);
    return box.top >= -edge && box.bottom <= innerHeight + edge &&
      box.left >= -1 && box.right <= innerWidth + 1;
  }

  // A recycled cell can start a muted video entirely outside the screen
  // just as X pauses the one in view. This isn't a switch of players.
  function offscreenPreview(video) {
    if (video.tagName !== "VIDEO" || !video.muted || video.controls || video.srcObject ||
        !allowed || navigator.connection?.saveData || video === picked?.video ||
        !video.closest(post) || video.closest("aside,nav,form")) return false;
    const r = video.getBoundingClientRect();
    return r.width > 1 && r.height > 1 && (r.bottom <= 0 || r.top >= innerHeight);
  }

  function interrupted(item) {
    const attempt = managed?.startup;
    if (!attempt || !same(item, managed) || !item.video.muted || item.video.controls ||
        attempt.path !== location.pathname || item.video.readyState < 2 || attempt.began === undefined ||
        (attempt.settling && !fullyVisible(item.box))) return false;
    // Android can report paused one frame before the pause event. Make
    // the same decision in both frames to avoid flashing the play icon.
    const now = performance.now();
    if (now - attempt.began <= (attempt.settling ? 400 : 1500)) attempt.retryUntil ??= now + 900;
    return now < attempt.retryUntil;
  }

  function settlingAfterSwipe(item) {
    return performance.now() < swipeUntil && fullyVisible(item.box) && item.video.muted;
  }

  // X can pause the centered clip and start the next preview a few
  // milliseconds later. Remember which clip was playing before the scroll,
  // including when X itself started it. Never infer a handoff from a pause
  // alone, and allow at most one correction per interruption.
  function remember(item) {
    if (!same(item, foreground)) {
      foreground = {...item, path: location.pathname, until: performance.now() + 1200, correctedUntil: 0};
    }
  }

  function release() {
    cancelStartup();
    swipeUntil = 0;
    clearTimeout(recovery);
    recovery = foreground = picked = null;
  }

  function offset(box) {
    return Math.abs((box.top + box.height / 2) / innerHeight - .5);
  }

  function centered(current, next) {
    if (current.path !== location.pathname || !allowed || navigator.connection?.saveData ||
        next.tagName !== "VIDEO" || next.paused || !next.muted || next.controls || next.srcObject ||
        !next.isConnected || !available()) return;
    const preview = candidate(next, true);
    if (!preview || same(preview, picked) || preview.owner === current.owner) return;
    const video = current.video;
    if (!video.isConnected || video.controls || video.ended || video.seeking || video.srcObject) return;
    const item = candidate(video);
    if (!same(current, item)) return;
    // A short swipe can move a fully visible clip outside the middle
    // third. A cropped, muted preview at the edge must not displace it.
    if (offset(preview.box) >= .3 &&
        (offset(item.box) <= 1/6 || (fullyVisible(item.box) && !fullyVisible(preview.box)))) return item;
  }

  function preferCenter(next, fresh) {
    const current = fresh ? {...fresh, path: location.pathname} : foreground;
    if (!current || current.video === next) return false;
    if (!fresh) {
      const now = performance.now();
      // paused can change before WebView delivers the pause event.
      if (now > current.until || now < current.correctedUntil ||
          (current.video.paused && current.pausedAt && now - current.pausedAt > 350)) return false;
    }
    if (!centered(current, next)) return false;
    if (recovery) return true;
    // Let the site's own delayed autoplay decision finish. Pausing its
    // preview during the play event can make it immediately start again.
    const src = source(next), owner = ownerOf(next);
    unschedule();
    recovery = setTimeout(() => {
      recovery = null;
      refresh();
      if ((!fresh && foreground !== current) || source(next) !== src || ownerOf(next) !== owner) return;
      const item = centered(current, next);
      if (!item) return;
      for (const track of audio) if (!track.paused) return;
      for (const v of videos) if (!v.paused && v !== next && v !== item.video && !offscreenPreview(v)) return;
      if (!fresh) current.correctedUntil = performance.now() + 1200;
      next.pause();
      tried.delete(next);
      if (item.video.paused) start(item, !fresh, !fresh && settlingAfterSwipe(item));
    }, 180);
    return true;
  }

  function update(settled, tapped) {
    if (!videos.length || !available()) return clear();
    for (const track of audio) if (!track.paused) return clear();
    if (recovery) return;

    // Keep the current player through a small scroll. Otherwise choose
    // the clip closest to the middle, giving an existing player priority.
    let best, nearest, playing, outside, distance = Infinity, busy = false;
    for (const video of videos) {
      if (!video.paused) {
        if (offscreenPreview(video)) {
          (outside ??= []).push(video);
          continue;
        }
        if (playing) busy = true;
        playing = video;
      }
      const item = candidate(video);
      if (!item) {
        if (!video.paused && video !== managed?.video && (!video.muted || video.srcObject)) busy = true;
        continue;
      }
      parked.delete(video);
      const score = offset(item.box);
      if (!nearest || score < offset(nearest.box)) nearest = item;
      if (!best || (!video.paused && best.video.paused) ||
          (video.paused === best.video.paused && score < distance)) {
        best = item;
        distance = score;
      }
    }
    if (!best) return clear();
    if (outside && !busy) for (const video of outside) {
      // Correct a stale start once. Don't fight a refusal or keep
      // restarting playback if the website insists on this preview.
      const src = source(video);
      if (!src || parked.get(video) === src) continue;
      parked.set(video, src);
      video.pause();
      tried.delete(video);
    }
    // The website can pause during a swipe. Keep the playing controls in
    // place while the gesture handler decides whether to resume the clip.
    if (!playing && !busy && foreground && recovering(foreground.video)) return unschedule();
    // WebView can draw a frame after changing both players' paused
    // flags but before dispatching play. Check the same handoff here
    // before replacing the foreground clip and losing its sound setting.
    if (!busy && playing && nearest.video.paused) {
      if (same(nearest, foreground)) {
        if (preferCenter(playing)) return;
      } else if (tried.get(nearest.video) !== nearest.src && preferCenter(playing, nearest)) {
        return;
      }
    }
    if (managed && !same(managed, best)) stop();

    const {video, src} = best;
    updateLoop(video);
    speaker.show(best, rendered);
    // A short preview may finish before the live timeline is uncovered.
    // Otherwise wait for a tap after completion, pause or a refused start.
    const canStart = video.paused && !busy && !video.srcObject && !video.seeking;
    const retry = canStart && !playing && !video.ended && interrupted(best);
    const needsTap = !allowed || navigator.connection?.saveData || (tried.get(video) === src && !retry) ||
      (video.ended && !shortClip(video));
    badges.update(best, rendered, canStart && needsTap);
    if (!video.paused) {
      remember(best);
      if (!video.muted || video.currentTime > 0) tried.set(video, src);
      return unschedule();
    }
    // Re-evaluate the route, player and source during the actual click.
    // Run play() synchronously while WebView still has the user gesture.
    const manual = same(best, tapped) && !video.controls;
    if (!canStart || (needsTap && !manual)) return unschedule();
    if (manual || same(best, settled)) {
      unschedule();
      start(best, manual || retry, !manual && retry && !managed.startup.settling && settlingAfterSwipe(best));
    } else if (!same(best, scheduled)) {
      unschedule();
      scheduled = best;
      timer = setTimeout(() => update(best), retry && managed.startup.settling ? 420 : 180);
    }
  }

  function hasMedia() {
    return videos.length || managed || foreground || recovery || looping || speaker.video || badges.active;
  }

  function refresh() {
    if (!frame && hasMedia()) {
      frame = requestAnimationFrame(() => { frame = 0; update(); });
    }
  }

  document.addEventListener("scroll", () => {
    if (foreground && !foreground.video.paused) foreground.until = performance.now() + 1200;
    unschedule();
    refresh();
  }, passive);
  for (const name of ["pointerdown", "touchstart"]) {
    document.addEventListener(name, cancelStartup, passive);
  }
  document.addEventListener("touchmove", e => {
    if (e.touches.length === 1) swipeUntil = performance.now() + 1500;
  }, passive);
  document.addEventListener("seeking", ({target}) => {
    if (target === managed?.video) cancelStartup();
  }, passive);
  for (const name of ["click", "keydown"]) {
    document.addEventListener(name, e => {
      if (!hasMedia() || !feed()) return;
      // The speaker changes sound on the same clip. Keep its identity
      // through an immediate swipe, even before the next paint.
      if (!recovery && speaker.video && e.target.closest?.("[data-xen-player]")) return cancelStartup();
      release();
      const video = e.target.closest?.(post)?.querySelector("video");
      if (video) picked = {video, src: source(video), owner: ownerOf(video)};
      refresh();
    }, passive);
  }
  document.addEventListener("pause", ({target}) => {
    if (target === picked?.video) picked = null;
    if (target === foreground?.video) foreground.pausedAt = performance.now();
  }, passive);
  document.addEventListener("play", ({target}) => {
    if (target === managed?.video && managed.startup?.retryUntil) cancelStartup();
    if (offscreenPreview(target) && available()) return refresh();
    if (preferCenter(target)) return refresh();
    if (target === foreground?.video) foreground.pausedAt = 0;
    // Don't count a muted start at zero while the page prepares its poster
    // as a previous attempt to play the clip.
    if (target.tagName === "VIDEO" && !target.paused && available() &&
        (!target.muted || target.currentTime > 0)) tried.set(target, source(target));
    if (managed && target !== managed.video) stop();
    refresh();
  }, passive);
  document.addEventListener("timeupdate", ({target}) => {
    badges.tick(target);
    if (target === badges.waiting && target.currentTime > 0) refresh();
  }, passive);
  for (const name of ["loadstart", "loadedmetadata", "canplay", "playing", "pause", "volumechange",
      "ended", "emptied", "error", "seeked", "durationchange", "fullscreenchange",
      "enterpictureinpicture", "leavepictureinpicture"]) {
    document.addEventListener(name, refresh, passive);
  }
  // Images above a post or the site's own control transitions can change
  // the visible area without dispatching a scroll.
  document.addEventListener("load", e => {
    if (e.target.tagName === "IMG") refresh();
  }, passive);
  document.addEventListener("transitionend", e => {
    if (e.target.closest?.(post) || e.target.matches?.(sheets)) refresh();
  }, passive);
  document.addEventListener("visibilitychange", () => document.hidden ? clear() : refresh());
  window.addEventListener("resize", refresh);
  window.addEventListener("popstate", refresh);
  window.navigation?.addEventListener("currententrychange", refresh);
  function leave() { focused = false; clear(); }
  function enter() { focused = true; refresh(); }
  window.addEventListener("blur", leave);
  window.addEventListener("pagehide", leave);
  window.addEventListener("focus", enter);
  window.addEventListener("pageshow", enter);

  // X recycles cells, swaps sources and mounts controls asynchronously.
  // Ignore counter/text changes and our own overlays.
  const relevant = "video,audio,source,button,[role=button],[role=timer],[data-testid=videoDuration]," + sheets;
  new MutationObserver(changes => {
    if (frame || !hasMedia()) return;
    for (const change of changes) {
      if (change.type === "attributes") {
        const el = change.target;
        if (el.closest("[data-xen-player]")) continue;
        if (change.attributeName === "open" || change.attributeName === "aria-modal") return refresh();
        if (change.attributeName === "aria-label" || change.attributeName === "data-testid" || change.attributeName === "role") {
          if (el.closest(player) || el.hasAttribute("data-xen-badge") ||
              (el.matches("button,[role=button],a,[role=link]") && el.closest(post)?.querySelector("video"))) return refresh();
          continue;
        }
        if (!el.matches(relevant) && el !== document.documentElement &&
            !el.closest(player) && !el.querySelector("video")) continue;
        return refresh();
      }
      // A player can mount its timestamp or reuse it for a GIF or LIVE label.
      const inPlayer = change.target.closest?.(player);
      if (inPlayer && change.target.matches("span,[data-xen-badge]")) return refresh();
      for (const nodes of [change.addedNodes, change.removedNodes]) {
        for (const node of nodes) {
          if (node.nodeType === 1 && !node.hasAttribute("data-xen-player") &&
              (node.matches(relevant) || node.querySelector(relevant) ||
               (inPlayer && (node.matches("span") || node.querySelector("span"))))) return refresh();
        }
      }
    }
  }).observe(document, {subtree:true, childList:true, attributeFilter:[
    "style","src","controls","aria-modal","hidden","inert","aria-hidden","aria-busy","open",
    "aria-label","data-testid","role","data-xen-keyboard","data-xen-nav"
  ]});
  navigator.connection?.addEventListener("change", refresh);
  refresh();
  return {
    refresh,
    offscreenPreview,
    resumed(video) {
      if (managed?.video === video && source(video) === managed.src && !video.paused &&
          video.muted && !video.controls && !video.srcObject && managed.surface !== video &&
          allowed && available() && performance.now() < swipeUntil) {
        managed.startup = {path: location.pathname, settling: true, began: performance.now()};
      }
    },
    setActive(enabled, autoplay) {
      allowed = autoplay;
      if (enabled) refresh();
      else clear();
    }
  };
}

// Our controls sit outside the clickable post. See what's under them
// without asking for the full hit stack on every scroll during playback.
function inlineVideoHit(x, y) {
  const hit = document.elementFromPoint(x, y);
  if (!hit?.closest("[data-xen-player]")) return hit;
  return document.elementsFromPoint(x, y).find(el => !el.closest("[data-xen-player]"));
}

// An action covering the whole player still allows overlays. A smaller
// control in the same corner must remain visible and usable.
function inlineVideoControl(hit, box, rendered) {
  const el = hit.closest("button,a,[role=button],[role=link]");
  if (!el) return false;
  const rect = el.getBoundingClientRect();
  return rect.width < box.width * .9 && (el.hasAttribute("data-xen-badge") || rendered(el, rect));
}

// Controls scroll with the feed, outside the clickable post. A fixed
// overlay updated in JavaScript can trail WebView's compositor during a fling.
function inlineVideoAnchor(element, edge, inset = 0) {
  let x = 0, y = 0;
  element.setAttribute("data-xen-player", "");
  return (owner, box) => {
    const feed = owner.closest('main,[role="main"],[data-testid="primaryColumn"]') || document.body;
    if (element.parentElement !== feed) feed.append(element);
    const r = element.getBoundingClientRect();
    const center = edge === "center";
    const dx = Math.round(center ? box.left - r.left + (box.width - r.width) / 2 : box[edge] - r[edge] + inset);
    const dy = Math.round(center ? box.top - r.top + (box.height - r.height) / 2 : box.bottom - r.bottom - inset);
    if (dx || dy) {
      x += dx;
      y += dy;
      element.style.transform = "translate3d(" + x + "px," + y + "px,0)";
    }
  };
}

// Use an independent button, outside the post link and the site's viewer.
// The duration stays in place until the video actually advances.
function inlineVideoBadges(onPlay) {
  const marked = new Set();
  const style = document.createElement("style");
  style.textContent = "[data-xen-badge]:not(:focus-visible) { opacity: 0 !important }";
  const timer = document.createElement("span");
  const place = inlineVideoAnchor(timer, "left", 8);
  const button = document.createElement("button");
  const center = inlineVideoAnchor(button, "center");
  button.type = "button";
  button.setAttribute("aria-label", "Play video in timeline");
  button.style.cssText = "position:absolute;left:0;top:0;z-index:15;box-sizing:border-box;" +
    "display:grid;place-items:center;width:48px;height:48px;padding:0;margin:0;border:2px solid #fff;" +
    "border-radius:50%;background:#1d9bf0;color:white;cursor:pointer;touch-action:manipulation";
  const triangle = document.createElement("span");
  triangle.style.cssText = "margin-left:4px;border:10px solid transparent;border-right:0;border-left:16px solid currentColor";
  button.append(triangle);
  let selected;
  button.addEventListener("click", e => {
    e.preventDefault();
    e.stopPropagation();
    if (selected) onPlay(selected);
  });
  timer.setAttribute("role", "timer");
  timer.setAttribute("aria-label", "Time remaining");
  timer.style.cssText = "position:absolute;left:0;top:0;z-index:15;pointer-events:none;user-select:none;" +
    "background:rgba(0,0,0,.5);color:white;border-radius:4px;padding:2px 4.5px;box-sizing:border-box;" +
    "font:700 clamp(11px,3vw,12px)/1.2 system-ui,sans-serif;font-variant-numeric:tabular-nums;" +
    "direction:ltr;white-space:nowrap;min-height:18px";
  let waiting, timed;

  // Media time follows buffering, seeks, playback speed and loops. Update
  // just the text on a second boundary without rescanning the timeline.
  function tick(video) {
    if (video !== timed || video.paused || video.ended || !Number.isFinite(video.duration)) return;
    // WebView can report 4.017 s for a four-second clip. Normalize the
    // displayed duration to tenths so a loop doesn't briefly show 0:05.
    const duration = Math.round(video.duration * 10) / 10;
    const left = Math.max(1, Math.ceil(duration - video.currentTime));
    const hours = Math.floor(left / 3600);
    const minutes = Math.floor(left / 60) % 60;
    const two = n => String(n).padStart(2, "0");
    const label = (hours ? hours + ":" + two(minutes) : minutes) + ":" + two(left % 60);
    if (timer.textContent !== label) timer.textContent = label;
  }

  function clear() {
    waiting = timed = selected = null;
    button.remove();
    timer.remove();
    for (const el of marked) el.removeAttribute("data-xen-badge");
    marked.clear();
  }

  function update(item, rendered, needsTap) {
    const {video, surface, owner, box} = item;
    if (video.error || video.srcObject || video.controls ||
        (!needsTap && (video.paused || video.ended || video.readyState < 2))) return clear();
    if (!needsTap && video.currentTime <= 0 && timed !== video) {
      clear();
      waiting = video;
      return;
    }
    waiting = null;
    const next = new Set();
    const durations = [];
    const hit = document.elementFromPoint(box.left + 24, box.bottom - 17);
    let showTime = !needsTap && Number.isFinite(video.duration) && video.duration > 0 && owner.contains(hit) &&
      !inlineVideoControl(hit, box, rendered);
    // Shared videos can put the time, avatar and creator in one badge.
    // It ignores pointer events, and its transparent avatar image is
    // painted by the parent. A hit test alone misses the entire badge.
    if (showTime) {
      for (const avatar of owner.querySelectorAll('img[src*="/profile_images/"]')) {
        const r = avatar.getBoundingClientRect();
        if (r.width >= 8 && r.width <= 40 && r.height >= 8 && r.height <= 40 &&
            r.left >= box.left && r.left < box.left + box.width / 2 &&
            r.bottom <= box.bottom && r.top >= box.bottom - 56 &&
            rendered(avatar.parentElement, r, owner)) {
          showTime = false;
          break;
        }
      }
    }
    // A linked Play icon and the media can be siblings. Search their
    // smallest shared container without crossing into another post.
    const target = inlineVideoHit(box.left + box.width / 2, box.top + box.height / 2);
    let root = surface === video ? video.parentElement : surface;
    if (target && owner.contains(target)) {
      while (root !== owner && !root.contains(target)) root = root.parentElement;
    }
    const actions = 'button,[role="button"],[data-testid="playButton" i],a[aria-label],[role="link"][aria-label]';
    const duration = '[role="timer"],[data-testid="videoDuration" i]';
    for (const el of root.querySelectorAll(actions + ',span,' + duration)) {
      if (el.contains(video)) continue;
      // A copy of an old poster badge can be a new, active site control.
      if (el.hasAttribute("data-xen-badge") && !marked.has(el)) el.removeAttribute("data-xen-badge");
      const label = (el.getAttribute("aria-label") || "").trim();
      // X appends the duration to the accessible Play label, leaving
      // extra spaces for omitted time units. Keep other actions intact.
      const play = /^(?:play(?: video)?|播放(?:视频|影片)?)$/i.test(label) ||
        /^play video\.\s+(?:\d+\s+(?:hours?|minutes?|seconds?)\s+){1,3}long$/i.test(label) ||
        (!label && el.matches('[data-testid="playButton" i]'));
      const text = !el.childElementCount && el.matches("span") ? el.textContent.trim() : "";
      const status = /^(?:GIF|LIVE|直播中?)$/i.test(text) || el.matches('[role="timer"]');
      if (!play && !status && !el.matches(duration) && !/^(?:\d+:)?\d{1,2}:\d{2}$/.test(text)) continue;
      const r = el.getBoundingClientRect();
      if (!r.width || !r.height || r.left < box.left - 1 || r.right > box.right + 1 ||
          r.top < box.top - 1 || r.bottom > box.bottom + 1) continue;
      if (play) {
        if (el.closest("form") || r.width > 96 || r.height > 96 ||
            Math.abs(r.left + r.width/2 - box.left - box.width/2) > 18 ||
            Math.abs(r.top + r.height/2 - box.top - box.height/2) > 18) continue;
        next.add(el);
      } else if (r.left - box.left <= 36 && box.bottom - r.bottom <= 36 && r.height <= 44) {
        if (status || inlineVideoControl(el, box, rendered)) {
          if (marked.has(el) || rendered(el, r)) showTime = false;
        } else durations.push(el);
      }
    }
    if (needsTap) {
      if (!target || !owner.contains(target) || (inlineVideoControl(target, box, rendered) &&
          !next.has(target.closest(actions)))) return clear();
      selected = item;
      center(owner, box);
    } else {
      selected = null;
      button.remove();
    }
    if (showTime) {
      timed = video;
      tick(video);
      place(owner, box);
      for (const el of durations) next.add(el);
    } else {
      timed = null;
      timer.remove();
    }
    for (const el of marked) {
      if (!next.has(el)) {
        el.removeAttribute("data-xen-badge");
        marked.delete(el);
      }
    }
    if (next.size && !style.isConnected) document.head.append(style);
    for (const el of next) {
      if (!marked.has(el)) el.setAttribute("data-xen-badge", "");
      marked.add(el);
    }
  }
  return { get waiting() { return waiting; }, get active() { return !!(timed || waiting || selected || marked.size); }, tick, update, clear };
}

// Keep the speaker outside React's clickable post. An audio tap must not
// follow the post link, open the viewer or toggle playback.
function inlineSoundButton() {
  const sound = document.createElement("button");
  const icon = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const path = document.createElementNS(icon.namespaceURI, "path");
  const place = inlineVideoAnchor(sound, "right");
  let selected;

  // 24 dp circle, inset 12 dp from the side and 8 dp from the bottom.
  // The whole 48 dp tap target stays inside the video.
  sound.type = "button";
  sound.style.cssText = "position:absolute;left:0;top:0;z-index:15;margin:0;border:0;box-sizing:border-box;" +
    "width:48px;height:48px;padding:16px 12px 8px;background:transparent;cursor:pointer;touch-action:manipulation";
  icon.style.cssText = "display:block;width:24px;height:24px;padding:5px;box-sizing:border-box;" +
    "background:rgba(0,0,0,.5);border-radius:50%;pointer-events:none";
  icon.setAttribute("viewBox", "0 0 24 24");
  icon.setAttribute("aria-hidden", "true");
  for (const [key, value] of Object.entries({
    fill:"none", stroke:"white", "stroke-width":"2.2", "stroke-linejoin":"round", "stroke-linecap":"round"
  })) path.setAttribute(key, value);
  icon.append(path);
  sound.append(icon);

  function updateIcon() {
    const muted = selected.muted || !selected.volume;
    const label = muted ? "Unmute video" : "Mute video";
    if (sound.getAttribute("aria-label") === label) return;
    sound.setAttribute("aria-label", label);
    path.setAttribute("d", muted
      ? "M3 3l18 18 M7 8H3v8h4l5 4v-8 M10 6l2-2v4 M16 8q3 3 1 6 M19 5q5 5 1 12"
      : "M3 8h4l5-4v16l-5-4H3z M16 8q4 4 0 8 M19 5q7 7 0 14");
  }
  sound.addEventListener("click", e => {
    e.preventDefault();
    e.stopPropagation();
    if (!selected?.isConnected || selected.paused) return;
    const muted = selected.muted || !selected.volume;
    if (!selected.volume) selected.volume = 1;
    selected.muted = !muted;
    updateIcon();
  });

  function hide() {
    sound.remove();
    selected = null;
  }

  function show({video, owner, box}, rendered) {
    if (video.paused || video.controls || video.srcObject || video.readyState < 2) return hide();
    // Don't cover a post action or the tab bar. A full-width click surface
    // belongs to the player, even when X puts it next to the video node.
    const hit = inlineVideoHit(box.right - 24, box.bottom - 20);
    if (!hit || !owner.contains(hit)) return hide();
    if (inlineVideoControl(hit, box, rendered)) return hide();

    // Prefer X's own audio button, including one in a different corner.
    const toggle = '[data-testid="volumeButton" i],[data-testid="muteButton" i]';
    for (const el of owner.querySelectorAll("button,[role=button]," + toggle)) {
      if (!el.matches(toggle) &&
          !/^(?:(?:unmute|mute)(?: video)?|turn sound (?:on|off)|(?:取消)?静音)$/i.test(el.getAttribute("aria-label"))) continue;
      const r = el.getBoundingClientRect();
      if (r.top < box.bottom && r.bottom > box.top && r.left < box.right && r.right > box.left &&
          rendered(el, r)) return hide();
    }
    selected = video;
    place(owner, box);
    updateIcon();
  }
  return {get video() { return selected; }, show, hide};
}
