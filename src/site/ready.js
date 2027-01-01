// The one-second foreground check also covers history and CSS-only changes.
// Watch new content between checks so a usable page can take over immediately.
function watchStartup(onReady, onRetry) {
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

  const prompt = 'input:not([type="hidden"]),textarea,select,[contenteditable="true"],dialog,[role="dialog"],[role="alertdialog"],' +
    '[role="menu"],[aria-modal="true"],[data-testid="sheetDialog"],[data-testid="Drawer-Header"],[data-slot="xds-menu-content"]';
  const main = ':is(main,[role="main"],[data-testid="primaryColumn"])';
  const cards = 'article,[role="article"],[data-testid="tweet"]';
  const spinner = '[role="progressbar"]';
  function hasPosts(watch = false) {
    // X can reserve an article's full height before its content arrives.
    // A spinner or an empty box should never displace readable posts.
    for (const card of document.querySelectorAll(cards)) {
      if (card.closest('[aria-busy="true"],[aria-hidden="true"],[inert],[hidden]')) continue;
      if (card.checkVisibility && !card.checkVisibility({checkOpacity:true, checkVisibilityCSS:true})) {
        // X can reveal an already mounted post by restyling its wrapper.
        // Ignore unrelated animation and style changes elsewhere on Home.
        if (watch) for (let node = card; node; node = node.parentElement) {
          observer.observe(node, {attributeFilter:["style", "class"]});
        }
        continue;
      }
      if (!visible(card)) continue;
      if (card.querySelector('video,canvas,[data-testid="tweetPhoto"] img')) return true;
      if (card.querySelector(spinner) && !card.querySelector('[data-testid="tweetText"],[data-slot="post-text"]')) continue;
      if (card.innerText.trim() || card.querySelector('img,[role="img"]')) return true;
    }
    return false;
  }
  const retryLabel = action => /^(?:Retry|Try again)$/i.test((action.innerText ?? action.textContent).trim());
  function retryButton() {
    if (!onRetry || !/^\/home\/?$/.test(location.pathname) || location.search || location.hash) return;
    for (const action of document.querySelectorAll(main + ' :is(button,[role="button"])')) {
      if (action.closest('header,nav,aside,article,form,[role="tablist"],[aria-busy="true"],[aria-hidden="true"],[inert]') ||
          !retryLabel(action) || !visible(action)) continue;
      const area = action.closest(main);
      if (/Something went wrong\.\s*Try reloading/i.test(area.innerText)) return action;
    }
  }

  // X owns Retry. Leave its click alone and give the request time to
  // change the page. If that same failure persists, reload Home once.
  const retryKey = Symbol.for("dev.kosumi.xen.retry");
  if (onRetry && !window[retryKey]) {
    let fallback, active;
    function cancelRetry() {
      clearTimeout(fallback);
      active?.removeAttribute("data-xen-retrying");
      active = null;
    }
    window[retryKey] = cancelRetry;
    window.addEventListener("pagehide", cancelRetry);
    window.navigation?.addEventListener("navigatesuccess", cancelRetry);
    document.addEventListener("click", event => {
      const button = event.target.closest?.('button,[role="button"]');
      if (!event.isTrusted) return;
      if (active) cancelRetry();
      if (!button || !/^\/home\/?$/.test(location.pathname) || !retryLabel(button) ||
          any(prompt) || retryButton() !== button || hasPosts()) return;
      const url = location.href;
      active = button;
      button.setAttribute("data-xen-retrying", "");
      fallback = setTimeout(() => {
        cancelRetry();
        if (location.href === url && !document.hidden && !document.fullscreenElement &&
            !any(prompt) && !hasPosts() && retryButton()) {
          onRetry(0);
          location.reload();
        }
      }, 3000);
    }, true);
  }

  function ready() {
    // Never cover an account prompt or a menu with old posts.
    if (any(prompt)) return true;

    if (/^\/home\/?$/.test(location.pathname)) {
      // X mounts the header, tabs and compose button before the timeline.
      if (hasPosts(true)) return "posts";
      const retry = retryButton();
      if (retry) return retry;
      if (any('[role="alert"],[data-testid="emptyState" i],[data-testid="error-detail" i]')) return true;
      // An event or an extra header button can arrive while the timeline
      // is still spinning. Keep cached rows and Reload available then.
      const loading = any('[role="tablist"]') && any(spinner);
      // Some onboarding screens have a single action with no alert.
      for (const action of document.querySelectorAll(main + ' :is(button,[role="button"])')) {
        if (!action.closest('header,nav,[role="navigation"],[role="banner"],[role="tablist"],' +
            '[role="progressbar"],[aria-busy="true"],[aria-hidden="true"],[inert],[disabled],[aria-disabled="true"],' +
            '[role="tab"],[data-testid="TopNavBar" i],[data-compose-fab],' +
            '[data-testid="FloatingActionButtons_Tweet_Button"]') && visible(action) &&
            (!loading || retryLabel(action))) return true;
      }
      return false;
    }

    if (any('[role="alert"],article,[role="article"],[data-testid="tweet"],[role="tab"],nav a')) return true;
    // A single close button can appear before the sign-in choices load.
    let count = 0;
    for (const button of document.querySelectorAll('button,[role="button"]')) {
      if (visible(button) && ++count === 2) return true;
    }
    return false;
  }

  // Only an untouched initial Home load can be restarted. A gesture,
  // navigation, backgrounding or X's own Retry ends eligibility.
  const idle = new AbortController();
  const initial = location.href;
  const cancel = () => idle.abort();
  for (const event of ["pointerdown", "keydown", "input", "pagehide", "visibilitychange", "popstate"]) {
    window.addEventListener(event, cancel, {capture: true, signal: idle.signal});
  }
  window.navigation?.addEventListener("currententrychange", () => {
    if (location.href !== initial) cancel();
  }, {signal: idle.signal});
  let frame, retryHeight = 0;
  const observer = new MutationObserver(() => {
    if (!frame) frame = requestAnimationFrame(() => check());
  });
  function check(recover) {
    if (frame) cancelAnimationFrame(frame);
    frame = 0;
    // Android can commit before the parser has added the body. The
    // document observer will check again as soon as it appears.
    if (!document.body) return;
    const result = ready();
    // Keep the site's actual error and its hit target above the local
    // rows. An empty timeline with Retry is still waiting for live posts.
    if (result instanceof Element) {
      cancel();
      const top = parseFloat(document.documentElement.style.getPropertyValue("--xen-top")) || 0;
      const height = Math.ceil(result.getBoundingClientRect().bottom - top) + 12;
      if (height !== retryHeight) {
        retryHeight = height;
        onRetry(height);
      }
      return;
    }
    if (retryHeight) {
      retryHeight = 0;
      onRetry(0);
    }
    if (!result) {
      if (typeof recover === "function" && !idle.signal.aborted && !document.hidden && !document.fullscreenElement &&
          location.href === initial && performance.getEntriesByType("navigation")[0]?.type !== "reload" &&
          location.pathname === "/home" && !location.search && !location.hash && !scrollY &&
          navigator.onLine && !document.querySelector('textarea,[contenteditable="true"]') &&
          (any(spinner) || !document.body.innerText.trim())) {
        cancel();
        recover();
      }
      return;
    }
    cancel();
    window[retryKey]?.();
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
