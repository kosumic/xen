// Work only with inline players the live page already supplied. Never tap
// a post or a poster, fetch a media URL, or replace X's player.
function timelinePlayback({videos, post, player, feed, ownerOf, visible, passive}) {
  const tried = new WeakMap();
  const speaker = inlineSoundButton();
  const audio = document.getElementsByTagName("audio");
  const sheets = 'dialog[open],[role="dialog"],[role="alertdialog"],[aria-modal="true"],[role="menu"],[data-slot="xds-menu-content"],[data-testid="Drawer-Header"]';
  let allowed = false, focused = true, managed, scheduled, timer, frame;

  function source(video) {
    // Android can retain currentSrc after a recycled post clears its
    // source. Only start media still assigned to this player.
    if (video.srcObject) return video.srcObject;
    if (video.getAttribute("src")?.trim()) return video.src;
    return video.querySelector('source[src]:not([src=""])')?.src;
  }

  function rendered(node, r = node.getBoundingClientRect()) {
    if (node.closest('[hidden],[inert],[aria-hidden="true"]')) return false;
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

  function candidate(video) {
    const box = video.getBoundingClientRect();
    if (box.width < 112 || box.height < 70 || box.bottom <= 0 || box.top >= innerHeight) return;
    const owner = ownerOf(video), src = source(video);
    if (!src || !owner?.matches(post) || video.closest("aside,nav,[aria-busy=true]") ||
        !rendered(video, box) || !visible(video, owner, box)) return;
    return {video, owner, src, box};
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
  function stop() {
    if (!managed) return;
    const {video, src} = managed;
    managed = null;
    if (source(video) !== src || video.paused || video.ended) return;
    video.pause();
    tried.delete(video);
  }

  function clear() {
    unschedule();
    // Ownership passes to the viewer when the user expands a video.
    if (document.fullscreenElement || document.pictureInPictureElement) managed = null;
    stop();
    speaker.hide();
  }

  function start(item) {
    const {video, src} = item;
    tried.set(video, src);
    managed = item;
    video.muted = true;
    video.playsInline = true;
    video.play().catch(() => {
      if (managed === item) {
        managed = null;
        refresh();
      }
    });
  }

  function update(settled) {
    if (!videos.length || !available()) return clear();
    for (const track of audio) if (!track.paused) return clear();

    // Keep the current player through a small scroll. Otherwise choose
    // the clip closest to the middle, giving an existing player priority.
    let best, distance = Infinity, busy = false;
    for (const video of videos) {
      const item = candidate(video);
      if (!item) {
        if (!video.paused && video !== managed?.video) busy = true;
        continue;
      }
      const {top, height} = item.box;
      const score = Math.abs(top + height / 2 - innerHeight / 2);
      if (!best || (!video.paused && best.video.paused) ||
          (video.paused === best.video.paused && score < distance)) {
        best = item;
        distance = score;
      }
    }
    if (!best) return clear();
    if (managed && !same(managed, best)) stop();

    const {video, src} = best;
    speaker.show(best, rendered);
    // A stream, a prior play attempt, a manual pause or a browser refusal
    // needs an explicit user action. Never retry in an observer loop.
    if (!video.paused) tried.set(video, src);
    if (busy || !allowed || navigator.connection?.saveData || video.srcObject ||
        video.seeking || tried.get(video) === src) return unschedule();
    if (same(best, settled)) {
      unschedule();
      start(best);
    } else if (!same(best, scheduled)) {
      unschedule();
      scheduled = best;
      timer = setTimeout(() => update(best), 180);
    }
  }

  function refresh() {
    if (!frame && (videos.length || managed || speaker.video)) {
      frame = requestAnimationFrame(() => { frame = 0; update(); });
    }
  }

  document.addEventListener("scroll", () => {
    unschedule();
    refresh();
  }, passive);
  document.addEventListener("play", ({target}) => {
    if (target.tagName === "VIDEO" && !target.paused) tried.set(target, source(target));
    if (managed && target !== managed.video) stop();
    refresh();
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
  // Ignore counter/text changes and our own speaker.
  const relevant = "video,audio,source,button,[role=button]," + sheets;
  new MutationObserver(changes => {
    if (frame || (!videos.length && !managed && !speaker.video)) return;
    for (const change of changes) {
      if (change.type === "attributes") {
        const el = change.target;
        if (el.closest("[data-xen-player]")) continue;
        if (change.attributeName === "open" || change.attributeName === "aria-modal") return refresh();
        if (!el.matches(relevant) && el !== document.documentElement &&
            !el.closest(player) && !el.querySelector("video")) continue;
        return refresh();
      }
      for (const nodes of [change.addedNodes, change.removedNodes]) {
        for (const node of nodes) {
          if (node.nodeType === 1 && !node.hasAttribute("data-xen-player") &&
              (node.matches(relevant) || node.querySelector(relevant))) return refresh();
        }
      }
    }
  }).observe(document, {subtree:true, childList:true, attributeFilter:[
    "style","src","controls","aria-modal","hidden","inert","aria-hidden","aria-busy","open",
    "data-xen-keyboard","data-xen-nav"
  ]});
  navigator.connection?.addEventListener("change", refresh);
  refresh();
  return {
    refresh,
    setActive(enabled, autoplay) {
      allowed = autoplay;
      if (enabled) refresh();
      else clear();
    }
  };
}

// Keep the speaker outside React's clickable post. An audio tap must not
// follow the post link, open the viewer or toggle playback.
function inlineSoundButton() {
  const sound = document.createElement("button");
  const icon = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const path = document.createElementNS(icon.namespaceURI, "path");
  let selected, x = 0, y = 0;

  // 24 dp circle, inset 12 dp from the side and 8 dp from the bottom.
  // The whole 48 dp tap target stays inside the video.
  sound.type = "button";
  sound.setAttribute("data-xen-player", "");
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

  function place(video, owner, box) {
    // Scroll with the content, outside the clickable post. A fixed overlay
    // updated in JavaScript can trail WebView's compositor during a fling.
    if (selected !== video || !sound.isConnected) {
      selected = video;
      const feed = owner.closest('main,[role="main"],[data-testid="primaryColumn"]');
      (feed || document.body).append(sound);
    }
    // Measure both rectangles in viewport coordinates. Only layout shifts
    // require repositioning, including when X translates a recycled cell.
    const r = sound.getBoundingClientRect();
    const dx = Math.round(box.right - r.right), dy = Math.round(box.bottom - r.bottom);
    if (dx || dy) {
      x += dx;
      y += dy;
      sound.style.transform = "translate3d(" + x + "px," + y + "px,0)";
    }
    updateIcon();
  }

  function show({video, owner, box}, rendered) {
    if (video.paused || video.controls || video.srcObject || video.readyState < 2) return hide();
    // Don't cover a post action or the tab bar. A full-width click surface
    // belongs to the player, even when X puts it next to the video node.
    const hit = document.elementsFromPoint(box.right - 24, box.bottom - 20).find(el => !sound.contains(el));
    if (!hit || !owner.contains(hit)) return hide();
    const control = hit.closest("button,a,[role=button]");
    if (control && control.getBoundingClientRect().width < box.width * .9 && rendered(control)) return hide();

    // Prefer X's own audio button, including one in a different corner.
    const toggle = '[data-testid="volumeButton" i],[data-testid="muteButton" i]';
    for (const el of owner.querySelectorAll("button,[role=button]," + toggle)) {
      if (!el.matches(toggle) &&
          !/^(?:(?:unmute|mute)(?: video)?|turn sound (?:on|off)|(?:取消)?静音)$/i.test(el.getAttribute("aria-label"))) continue;
      const r = el.getBoundingClientRect();
      if (r.top < box.bottom && r.bottom > box.top && r.left < box.right && r.right > box.left &&
          rendered(el, r)) return hide();
    }
    place(video, owner, box);
  }
  return {get video() { return selected; }, show, hide};
}
