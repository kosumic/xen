// Some inline players pause as the feed moves. Remember only a clip that
// was playing when the finger went down. Never start a new post on scroll.
function keepInlineVideoPlaying() {
  const key = Symbol.for("dev.kosumi.xen.video");
  if (window[key]) return;
  window[key] = true;

  const passive = { capture: true, passive: true };
  const player = 'article,[data-testid="tweet"],[data-testid="videoPlayer"],[data-testid="videoComponent"]';
  const overlay = 'dialog,form,[role="dialog"],[aria-modal="true"],[role="menu"]';
  const videos = document.getElementsByTagName("video");
  let swipe, timeout, settled;

  function feed() {
    const root = document.documentElement;
    return root.hasAttribute("data-xen-nav") && !root.hasAttribute("data-xen-keyboard") && !document.hidden &&
      !document.fullscreenElement && !document.pictureInPictureElement;
  }

  function visible(video, owner) {
    if (!owner || video.closest(overlay) || video.ended || video.error || video.seeking) return false;
    const rect = video.getBoundingClientRect();
    const left = Math.max(0, rect.left), right = Math.min(innerWidth, rect.right);
    const top = Math.max(0, rect.top), bottom = Math.min(innerHeight, rect.bottom);
    if (right <= left || bottom <= top ||
        (right - left) * (bottom - top) < .6 * rect.width * Math.min(rect.height, innerHeight)) return false;
    return owner.contains(document.elementFromPoint((left + right) / 2, (top + bottom) / 2));
  }

  function cancel() {
    clearTimeout(timeout);
    clearTimeout(settled);
    swipe = null;
  }

  function restore() {
    const { video, owner, src, stream, path, scrolled } = swipe;
    cancel();
    if (!scrolled || !feed() || location.pathname !== path || !video.isConnected ||
        !video.paused || video.currentSrc !== src || video.srcObject !== stream ||
        video.closest(player) !== owner || !visible(video, owner)) return;
    // One attempt. The page or WebView may still decline playback.
    video.play().catch(() => {});
  }

  function settle() {
    clearTimeout(settled);
    // Some players check visibility only after scrolling has stopped.
    settled = setTimeout(restore, swipe.video.paused ? 180 : 450);
  }

  document.addEventListener("touchstart", e => {
    cancel();
    if (e.touches.length !== 1 || !videos.length || !feed() || e.target.closest?.(overlay)) return;
    for (const video of videos) {
      if (video.paused || video.readyState < 2) continue;
      const owner = video.closest(player);
      if (!visible(video, owner)) continue;
      const touch = e.touches[0];
      swipe = { video, owner, src: video.currentSrc, stream: video.srcObject,
        path: location.pathname, x: touch.clientX, y: touch.clientY };
      timeout = setTimeout(cancel, 2000);
      break;
    }
  }, passive);

  document.addEventListener("scroll", ({target}) => {
    if (!swipe || (target !== document && !target.contains(swipe.video))) return;
    swipe.scrolled = true;
    if (swipe.released) settle();
  }, passive);
  document.addEventListener("touchend", e => {
    if (!swipe) return;
    const touch = e.changedTouches[0];
    const distance = Math.abs(touch.clientY - swipe.y);
    if (distance < 6 || distance <= Math.abs(touch.clientX - swipe.x)) return cancel();
    swipe.released = true;
    settle();
  }, passive);

  // A tap, a seek, another player, or leaving the feed takes precedence.
  for (const event of ["click", "keydown", "touchcancel", "visibilitychange", "fullscreenchange", "play"]) {
    document.addEventListener(event, cancel, passive);
  }
  for (const event of ["seeking", "emptied", "ended", "error"]) {
    document.addEventListener(event, e => {
      if (swipe?.video === e.target) cancel();
    }, passive);
  }
  window.addEventListener("blur", cancel);
  window.addEventListener("pagehide", cancel);
}
