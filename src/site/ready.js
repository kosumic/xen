// The one-second foreground check also covers history and CSS-only changes.
// Watch new content between checks so a usable page can take over immediately.
function watchStartup(onReady) {
  if (!document.body) return;
  const key = Symbol.for("dev.kosumi.xen.startup");
  if (window[key]) return window[key]();

  function visible(node) {
    const rect = node.getBoundingClientRect();
    return rect.width > 1 && rect.height > 1 && rect.top < innerHeight && rect.bottom > 0 &&
      rect.left < innerWidth && rect.right > 0 && getComputedStyle(node).visibility === "visible";
  }

  function any(selector) {
    for (const node of document.querySelectorAll(selector)) if (visible(node)) return true;
    return false;
  }

  // Match only posts X already mounted at the top of Home. Ignore quoted
  // posts, arbitrary links in the post body and feeds X has itself scrolled.
  function homeLayout() {
    if (scrollY || document.hidden || location.search || location.hash) return;
    const rows = [];
    for (const card of document.querySelectorAll('article[data-testid="tweet"],[data-href*="/status/"] > article')) {
      if (card.parentElement.closest('article,aside,nav') ||
          card.closest('[hidden],[inert],[aria-hidden="true"],[aria-busy="true"],[data-slot="embedded-tweet-frame"]')) continue;
      const time = card.querySelector('a[href*="/status/"] time');
      const path = card.parentElement.getAttribute("data-href") ||
        (time?.closest("article") === card && time.closest("a").getAttribute("href"));
      const match = /^\/[a-z0-9_]{1,15}\/status\/([1-9]\d{0,19})\/?(?:[?#].*)?$/i.exec(path);
      if (!match) continue;
      const box = card.getBoundingClientRect();
      if (box.height > 1 && box.width > 1) rows.push([match[1], Math.round(box.top)]);
      if (rows.length === 30) break;
    }
    if (rows.length) return rows;
  }

  function ready() {
    // Never cover an account prompt, an error, or a menu with old posts.
    if (any('input:not([type="hidden"]),textarea,select,dialog,[role="dialog"],[role="alertdialog"],' +
        '[role="alert"],[role="menu"],[aria-modal="true"],[data-testid="sheetDialog"]')) return true;

    if (/^\/home\/?$/.test(location.pathname)) {
      // X mounts the header, tabs and compose button before the timeline.
      if (any('[data-testid="emptyState" i],[data-testid="error-detail" i]')) return true;
      for (const card of document.querySelectorAll('article,[role="article"],[data-testid="tweet"]')) {
        if (!card.closest('[aria-busy="true"],[aria-hidden="true"],[inert]') && visible(card)) return "posts";
      }
      // Some retry and onboarding screens have a single action with no alert.
      for (const action of document.querySelectorAll(
        ':is(main,[role="main"],[data-testid="primaryColumn"]) :is(button,[role="button"])'
      )) {
        if (!action.closest('header,nav,[role="navigation"],[role="banner"],[role="tablist"],' +
            '[role="progressbar"],[aria-busy="true"],[aria-hidden="true"],[inert],[disabled],[aria-disabled="true"],' +
            '[role="tab"],[data-testid="TopNavBar" i],[data-compose-fab],' +
            '[data-testid="FloatingActionButtons_Tweet_Button"]') && visible(action)) return true;
      }
      return false;
    }

    if (any('article,[role="article"],[data-testid="tweet"],[role="tab"],nav a')) return true;
    // A single close button can appear before the sign-in choices load.
    let count = 0;
    for (const button of document.querySelectorAll('button,[role="button"]')) {
      if (visible(button) && ++count === 2) return true;
    }
    return false;
  }

  let frame;
  const observer = new MutationObserver(() => {
    if (!frame) frame = requestAnimationFrame(check);
  });
  function check() {
    if (frame) cancelAnimationFrame(frame);
    frame = 0;
    const result = ready();
    if (!result) return;
    observer.disconnect();
    delete window[key];
    onReady(result === "posts" ? homeLayout() : undefined);
  }
  window[key] = check;
  // X can turn a skeleton into a post in place, with no child insertion.
  observer.observe(document, {subtree:true, childList:true, attributeFilter:[
    "hidden", "inert", "aria-hidden", "aria-busy", "role", "data-testid"
  ]});
  check();
}
