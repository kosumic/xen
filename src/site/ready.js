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

  function ready() {
    // Never cover an account prompt, an error, or a menu with old posts.
    if (any('input:not([type="hidden"]),textarea,select,dialog,[role="dialog"],[role="alertdialog"],' +
        '[role="alert"],[role="menu"],[aria-modal="true"],[data-testid="sheetDialog"]')) return true;

    if (/^\/home\/?$/.test(location.pathname)) {
      // X mounts the header, tabs and compose button before the timeline.
      if (any('[data-testid="emptyState" i],[data-testid="error-detail" i]')) return true;
      if (any('article:not([aria-busy="true"]),[role="article"]:not([aria-busy="true"])')) return "posts";
      // Some retry and onboarding screens have a single action with no alert.
      for (const action of document.querySelectorAll(
        ':is(main,[role="main"],[data-testid="primaryColumn"]) :is(button,[role="button"])'
      )) {
        if (!action.closest('header,nav,[role="navigation"],[role="banner"],[role="tablist"],' +
            '[role="progressbar"],[aria-busy="true"],[disabled],[aria-disabled="true"],' +
            '[role="tab"],[data-testid="TopNavBar" i],[data-compose-fab],' +
            '[data-testid="FloatingActionButtons_Tweet_Button"]') && visible(action)) return true;
      }
      return false;
    }

    if (any('article,[role="tab"],nav a')) return true;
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
    onReady(result === "posts");
  }
  window[key] = check;
  observer.observe(document, { subtree: true, childList: true });
  check();
}
