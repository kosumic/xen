// Autoplay selects a new clip after scrolling settles. Swipe recovery can
// only resume the clip that was playing when the finger went down.
function keepInlineVideoPlaying() {
  const key = Symbol.for("dev.kosumi.xen.video");
  if (window[key]) return window[key].refresh();

  const passive = { capture: true, passive: true };
  const post = 'article,[role="article"],[data-testid="tweet"]';
  const player = '[data-testid="videoPlayer"],[data-testid="videoComponent"]';
  const overlay = 'dialog,form,[role="dialog"],[role="alertdialog"],[aria-modal="true"],[role="menu"],[data-slot="xds-menu-content"]';
  const videos = document.getElementsByTagName("video");
  let active = false, swipe, timeout, settled;

  function feed() {
    if (/^\/(?:messages|i\/chat)(?:\/|$)/i.test(location.pathname)) return false;
    const root = document.documentElement;
    // Home can briefly unmount its tabs while the feed is moving.
    const mobileHome = /^\/home\/?$/.test(location.pathname) && matchMedia("(max-width: 511.98px)").matches;
    return active && (mobileHome || root.hasAttribute("data-xen-nav")) &&
      !root.hasAttribute("data-xen-keyboard") && !document.hidden &&
      !document.fullscreenElement && !document.pictureInPictureElement;
  }

  // X can put the hit surface next to the inner player, inside the same
  // post. It still belongs to this video when the controls cover its center.
  function ownerOf(video) {
    return video.closest(post) || video.closest(player);
  }

  const heldVideo = watchVideoPress(() => active, post, player);

  function visible(video, owner, rect = video.getBoundingClientRect(), includeEnded = false) {
    if (!owner || video.closest(overlay) || (video.ended && !includeEnded) || video.error) return false;
    const left = Math.max(0, rect.left), right = Math.min(innerWidth, rect.right);
    const top = Math.max(0, rect.top), bottom = Math.min(innerHeight, rect.bottom);
    if (right <= left || bottom <= top ||
        (right - left) * (bottom - top) < .6 * rect.width * Math.min(rect.height, innerHeight)) return false;
    const hit = inlineVideoHit((left + right) / 2, (top + bottom) / 2);
    return !!hit && owner.contains(hit) && !hit.closest(overlay) && ownerOf(hit) === owner;
  }

  function cancel() {
    // If the player stayed paused, expose its normal controls again.
    if (swipe?.video.paused) playback.refresh();
    clearTimeout(timeout);
    clearTimeout(settled);
    settled = null;
    swipe = null;
  }

  function current({ video, owner, src, stream, path }) {
    return location.pathname === path && !video.seeking && video.isConnected && video.currentSrc === src &&
      video.srcObject === stream && ownerOf(video) === owner && visible(video, owner);
  }

  function restore() {
    const candidate = swipe;
    settled = null;
    if (!candidate.video.paused || !feed() || !current(candidate)) return cancel();
    const final = candidate.released || candidate.resumedAt !== undefined;
    if (final) {
      cancel();
    } else {
      // An early recovery can be interrupted by a later scroll event.
      // Require fresh movement before allowing one final recovery at rest.
      candidate.requested = true;
      candidate.scrolled = false;
    }
    candidate.video.play().then(() => {
      if (final && !swipe && current(candidate)) playback.resumed(candidate.video);
    }, () => {
      if (swipe === candidate) cancel();
    });
  }

  function expire(ms) {
    clearTimeout(timeout);
    timeout = setTimeout(cancel, ms);
  }

  // A slow drag can keep producing scroll events for seconds. Allow one
  // prompt recovery while the finger is down. Wait out flings and repeated
  // interruptions so that a clip moving offscreen stays paused.
  function settle() {
    const gentle = !swipe.released && swipe.resumedAt === undefined && swipe.distance <= 64;
    if (gentle && settled && swipe.vertical) return;
    clearTimeout(settled);
    settled = null;
    if (swipe.vertical && swipe.scrolled && !swipe.requested && swipe.video.paused) {
      settled = setTimeout(restore, gentle ? 60 : 90);
    }
  }

  document.addEventListener("touchstart", e => {
    const previous = swipe;
    cancel();
    if (e.touches.length !== 1 || !videos.length || !feed() || e.target.closest?.(overlay)) return;
    const touch = e.touches[0];
    for (const video of videos) {
      if (video.readyState < 2 || video.seeking) continue;
      // A second short swipe can arrive before the first recovery. Carry
      // just that pending clip, and require another scroll before resuming.
      if (video.paused && !(previous?.video === video && previous.vertical &&
          previous.scrolled && current(previous))) continue;
      const owner = ownerOf(video);
      if (!visible(video, owner)) continue;
      swipe = { video, owner, src: video.currentSrc, stream: video.srcObject,
        path: location.pathname, x: touch.clientX, y: touch.clientY };
      expire(3000);
      break;
    }
  }, passive);

  function moved(e) {
    if (!swipe) return;
    const touch = e.changedTouches[0];
    swipe.distance = Math.abs(touch.clientY - swipe.y);
    swipe.vertical = swipe.distance >= 6 && swipe.distance > Math.abs(touch.clientX - swipe.x);
    swipe.released = e.type === "touchend";
    if (swipe.released && !swipe.vertical) return cancel();
    expire(swipe.released ? 1200 : 3000);
    settle();
  }
  document.addEventListener("touchmove", moved, passive);
  document.addEventListener("touchend", moved, passive);
  document.addEventListener("scroll", ({target}) => {
    if (!swipe || (target !== document && !target.contains(swipe.video))) return;
    swipe.scrolled = true;
    if (swipe.released) expire(1200);
    settle();
  }, passive);
  document.addEventListener("pause", e => {
    if (swipe?.video !== e.target) return;
    // A player may pause on touchmove before the next scroll event. Leave
    // that candidate pending, but respect a refusal without any movement.
    if (swipe.requested || (!swipe.scrolled && swipe.resumedAt !== undefined &&
        swipe.distance === swipe.resumedAt)) return cancel();
    settle();
  }, passive);
  document.addEventListener("play", e => {
    if (swipe && e.target !== swipe.video && playback.offscreenPreview(e.target)) return;
    if (swipe?.video !== e.target || !swipe.requested) return cancel();
    swipe.requested = false;
    swipe.resumedAt = swipe.distance;
    swipe.scrolled = false;
  }, passive);

  // A tap, a seek, another player, or leaving the feed takes precedence.
  for (const event of ["click", "keydown", "touchcancel", "visibilitychange", "fullscreenchange",
      "enterpictureinpicture"]) {
    document.addEventListener(event, cancel, passive);
  }
  for (const event of ["seeking", "emptied", "ended", "error"]) {
    document.addEventListener(event, e => {
      if (swipe?.video === e.target) cancel();
    }, passive);
  }
  window.addEventListener("blur", cancel);
  window.addEventListener("pagehide", cancel);
  window.addEventListener("popstate", cancel);

  function recovering(video) {
    return swipe?.video === video && (swipe.vertical || swipe.scrolled) && current(swipe);
  }

  const playback = timelinePlayback({videos, post, player, feed, ownerOf, visible, recovering, passive});
  window[key] = {
    refresh: playback.refresh,
    heldVideo,
    setActive(enabled, autoplay) {
      active = enabled;
      if (!active) cancel();
      playback.setActive(enabled, autoplay);
    }
  };
  window.nsh?.postMessage("xen:video-attached");
}

// Android recognizes the long press. Remember what was under the finger
// before the delay, including X's transparent surface above the video.
function watchVideoPress(active, post, player) {
  const passive = {capture:true, passive:true};
  const excluded = '[data-xen-player],input,textarea,form,[contenteditable=true],[role=slider],' +
    '[role=menu],[role=alertdialog],[data-slot=xds-menu-content],aside,nav,[hidden],[inert]';
  let press;

  function at(hit, x, y) {
    if (hit?.closest('[data-xen-player][aria-label="Play video in timeline"]')) hit = inlineVideoHit(x, y);
    if (!hit || hit.closest(excluded)) return;
    const root = hit.closest("video," + player + "," + post);
    if (!root) return;
    const control = hit.closest("button,a,[role=button],[role=link]");
    let found;
    for (const video of root.tagName === "VIDEO" ? [root] : root.querySelectorAll("video")) {
      if (video.srcObject || video.closest(excluded) || video.closest(post) !== hit.closest(post)) continue;
      const r = video.getBoundingClientRect();
      if (x < r.left || x >= r.right || y < r.top || y >= r.bottom ||
          getComputedStyle(video).visibility !== "visible" ||
          video.checkVisibility?.({checkOpacity:true}) === false) continue;
      // A full-size surface or the Play button belongs to the clip. Leave
      // the speaker, seek bar, credits and other small controls alone.
      if (video.controls && y >= r.bottom - 48) continue;
      if (control) {
        const c = control.getBoundingClientRect();
        if ((c.width < .9 * r.width || c.height < .9 * r.height) &&
            !control.matches('[data-testid="playButton" i]') &&
            !/^(?:play(?: video)?(?:\.|$)|播放)/i.test(control.getAttribute("aria-label"))) continue;
      }
      if (found) return;
      found = video;
    }
    return found;
  }

  document.addEventListener("touchstart", e => {
    press = null;
    if (!e.isTrusted || !active() || e.touches.length !== 1 || document.hidden) return;
    const {clientX:x, clientY:y} = e.touches[0];
    const video = at(e.target, x, y);
    if (video) press = {video, x, y, url:location.href, src:video.src, current:video.currentSrc,
      poster:video.poster, owner:video.closest(post)};
  }, passive);
  for (const event of ["touchend", "touchcancel", "scroll", "visibilitychange", "fullscreenchange"]) {
    document.addEventListener(event, () => { press = null; }, passive);
  }
  document.addEventListener("contextmenu", e => {
    if (press && at(e.target, press.x, press.y) === press.video) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  }, true);

  return () => {
    if (!press || !active() || document.hidden) return;
    const {video, x, y, url, src, current, poster, owner} = press;
    if (!video.isConnected || url !== location.href || src !== video.src ||
        current !== video.currentSrc || poster !== video.poster || owner !== video.closest(post) ||
        at(document.elementFromPoint(x, y), x, y) !== video) return;
    return videoDownloadLink(video);
  };
}

function videoDownloadLink(video) {
  if (video.controlsList?.contains("nodownload") || video.mediaKeys || video.duration === Infinity) return "";
  // X plays a blob URL. Its enclosing React player supplies a separate
  // downloadLink only for eligible clips. Playback variants alone aren't
  // permission to save. Never search the feed or pick an adjacent player.
  for (let node = video.parentElement; node && !node.matches("article,[role=article],main,body");
       node = node.parentElement) {
    const key = Object.keys(node).find(k => k.startsWith("__reactProps$"));
    const source = key && node[key]?.children?.props?.source;
    if (!Array.isArray(source?.variants)) continue;
    if (node.querySelectorAll("video").length !== 1) return "";
    const url = source.downloadLink;
    return typeof url === "string" && source.variants.some(v => v.content_type === "video/mp4" && v.url === url)
      ? url : "";
  }
  // Some players (including message attachments) use a plain media file.
  return video.currentSrc || video.src || video.querySelector('source[type="video/mp4"]')?.src || "";
}
