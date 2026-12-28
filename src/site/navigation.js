// Keep the site's actual controls, handlers and badges. Only decorate a
// recognized phone tab strip, never a top tab list, drawer or post toolbar.
function fitMobileNavigation(css) {
  const key = Symbol.for("dev.kosumi.xen.navigation");
  if (window[key]) return window[key].refresh();

  const phone = matchMedia("(max-width: 511.98px)");
  const blocked = /^\/(?:account|settings|login|logout|signup|compose|messages|oauth|i\/(?:chat|flow|jf\/onboarding\/web|oauth2|authorize|premium_sign_up|verified-choose))(?:\/|$)/i;
  const outside = 'aside,article,form,dialog,[role="dialog"],[role="alertdialog"],[role="menu"],[aria-modal="true"],[role="tablist"]';
  const home = 'a[href="/home"],[data-testid="AppTabBar_Home_Link"],svg:is([data-icon="icon-home"],[data-icon="icon-home-fill"])';
  const other = 'a:is([href="/explore"],[href="/notifications"],[href="/i/chat"],[href="/messages"]),[data-testid="AppTabBar_Notifications_Link"],[data-icon^="icon-bell"]';
  const composeButton = 'button[data-compose-fab="true"],[data-testid="FloatingActionButtons_Tweet_Button"]';
  const compose = composeButton + ',a[href="/compose/post"],a[href="/compose/tweet"]';
  const controls = 'nav,[role="navigation"],' + compose;
  const primary = 'main,[role="main"],[data-testid="primaryColumn"]';
  let nav, fab, path, style, pending = false, typing = false;
  let scroller, anchor = 0;
  const marks = [];

  function mark(node, name) {
    node.setAttribute(name, "");
    marks.push([node, name, node.parentElement]);
  }

  // Mobile X can animate a fixed wrapper around the control. Leave shared
  // overlays alone and pin just the small, dedicated branch to the viewport.
  function pin(control, name, sibling) {
    let layer = control;
    for (let node = control; node && node !== document.body; node = node.parentElement) {
      if (sibling && node.contains(sibling)) break;
      const rect = node.getBoundingClientRect();
      if (rect.height > 160 || (control === fab && rect.width > 144 &&
          node.querySelectorAll("a,button").length !== 1)) break;
      const position = getComputedStyle(node).position;
      if (position === "absolute" || position === "fixed" || position === "sticky") {
        // A fixed nav can sit in a second fixed strip with its own solid
        // background. Include it only when it belongs entirely to the tabs.
        if (control === nav && node !== nav &&
            Array.from(node.querySelectorAll('button,a,input,[role="button"]')).some(el => !nav.contains(el))) break;
        layer = node;
        if (control !== nav && position !== "absolute") break;
      }
    }
    for (let node = control; ; node = node.parentElement) {
      mark(node, name);
      if (node === layer) break;
    }
    mark(layer, "data-xen-pin");
  }

  function bottomBar(node) {
    if (node.closest(outside) || !node.querySelector(home) || !node.querySelector(other)) return false;
    const rect = node.getBoundingClientRect();
    return rect.width >= innerWidth * .75 && rect.height > 0 && rect.height < 150 &&
      rect.bottom >= innerHeight - 110 && node.querySelectorAll('a[href],button').length >= 3;
  }

  function floating(node) {
    if (node.closest(outside + ',nav,header') || !node.querySelector("svg")) return false;
    const rect = node.getBoundingClientRect();
    if (rect.width < 36 || rect.width > 96 || rect.height < 36 || rect.height > 96 ||
        rect.bottom < innerHeight - 200 || rect.top >= innerHeight) return false;
    // An inline link to the composer is still an ordinary part of the page.
    if (node.matches(composeButton)) return true;
    for (let el = node; el && el !== document.body; el = el.parentElement) {
      if (getComputedStyle(el).position === "fixed") return true;
    }
    return false;
  }

  function sharedLayer() {
    for (let node = nav.parentElement; node && node !== document.body; node = node.parentElement) {
      if (node.getBoundingClientRect().height > 200) return;
      if (!node.contains(fab)) continue;
      if (getComputedStyle(node).position === "fixed" &&
          Array.from(node.querySelectorAll("a,button")).every(el => nav.contains(el) || fab.contains(el))) {
        mark(node, "data-xen-pair");
      }
      return;
    }
  }

  function show() {
    if (!nav) return;
    document.documentElement.setAttribute("data-xen-nav", "shown");
    scroller = document;
    anchor = Math.max(0, scrollY);
  }

  // Only the presence of the phone controls crosses the bridge. A hidden
  // strip still owns the inset, so scrolling never resizes the WebView.
  function reportTabs() {
    window.nsh?.postMessage(nav ? "xen:tabs" : "xen:no-tabs");
  }

  // Some phone layouts end an independently scrolling timeline above the
  // tabs. Let its content paint underneath while keeping room at the end
  // for the last post. A document-scrolling feed already fills the screen.
  let feed, awaitingFeed = false;
  function fitFeed() {
    const root = document.documentElement;
    const homePage = root.hasAttribute("data-xen-home");
    awaitingFeed = false;
    if (feed && (!feed.isConnected || !homePage)) {
      feed.removeAttribute("data-xen-fill");
      feed.style.removeProperty("--xen-feed-top");
      feed.style.removeProperty("--xen-feed-pad");
      feed = null;
    }
    if (!homePage || typing) return;
    if (feed) {
      feed.style.setProperty("--xen-feed-top", Math.max(0, feed.getBoundingClientRect().top) + "px");
      return;
    }
    const candidates = document.querySelectorAll(primary);
    awaitingFeed = !candidates.length;
    for (const el of candidates) {
      if (el.closest(outside)) continue;
      const rect = el.getBoundingClientRect();
      const gap = innerHeight - rect.bottom;
      if (rect.width < innerWidth * .9 || rect.height < innerHeight * .55 ||
          rect.top < 0 || gap < 40 || gap > 110) continue;
      const style = getComputedStyle(el);
      if (!/^(auto|scroll)$/.test(style.overflowY)) continue;
      if (!el.querySelector("article")) {
        awaitingFeed = true;
        continue;
      }
      el.style.setProperty("--xen-feed-top", rect.top + "px");
      el.style.setProperty("--xen-feed-pad", (parseFloat(style.paddingBottom) + gap) + "px");
      el.setAttribute("data-xen-fill", "");
      feed = el;
      awaitingFeed = false;
      break;
    }
  }

  // The keyboard can resize the WebView one frame after focus changes.
  // Do not move an editor that is already in view.
  function revealEditor() {
    if (!typing || !nav || blocked.test(location.pathname)) return;
    const field = document.activeElement;
    if (field?.matches('input,textarea,[contenteditable="true"]') &&
        field.getBoundingClientRect().bottom > innerHeight) {
      field.scrollIntoView({block: "nearest", inline: "nearest"});
    }
  }

  function refresh() {
    pending = false;
    const root = document.documentElement;
    if (!root || !document.body) return;
    const changed = path !== location.pathname;
    path = location.pathname;
    const active = phone.matches && !blocked.test(path) && !document.fullscreenElement;
    const bar = active ? Array.from(document.querySelectorAll('nav,[role="navigation"]')).find(bottomBar) : undefined;
    const button = bar && Array.from(document.querySelectorAll(compose)).find(floating);
    root.toggleAttribute("data-xen-home", !!bar && /^\/home\/?$/.test(path));
    fitFeed();
    if (nav === bar && fab === button && marks.every(([node,,parent]) => node.isConnected && node.parentElement === parent)) {
      if (nav && !style.isConnected) document.head.append(style);
      if (changed) show();
      return;
    }
    for (const [node, name] of marks) node.removeAttribute(name);
    marks.length = 0;
    root.removeAttribute("data-xen-nav");
    nav = bar;
    fab = button;
    scroller = null;
    if (!nav) return reportTabs();
    if (!style) {
      style = document.createElement("style");
      style.textContent = css;
    }
    if (!style.isConnected) document.head.append(style);
    pin(nav, "data-xen-bar", fab);
    mark(nav, "data-xen-tabs");
    if (fab) {
      sharedLayer();
      pin(fab, "data-xen-compose", nav);
      mark(fab, "data-xen-plus");
    }
    show();
    reportTabs();
  }

  function schedule() {
    if (pending) return;
    pending = true;
    // Background WebViews can stop delivering animation frames during a
    // navigation. Batch the DOM changes without depending on a paint.
    setTimeout(refresh, 0);
  }

  // Follow the main scrolling surface only. A nested carousel, sheet or
  // scrolling conversation must not move the controls beneath it.
  function scroll({target}) {
    if (!nav || typing || blocked.test(location.pathname)) return;
    if (scroller !== target) {
      if (target !== document) {
        if (target.clientHeight < innerHeight * .55 || target.clientWidth < innerWidth * .75 ||
            target.closest(outside)) return;
        if (!target.matches(primary) &&
            !target.querySelector('main,article')) return;
      }
      scroller = target;
      anchor = 0;
    }
    const y = Math.max(0, target === document ? scrollY : target.scrollTop);
    if (y > 8 && Math.abs(y - anchor) < 12) return;
    const state = y <= 8 || y < anchor ? "shown" : "hidden";
    const root = document.documentElement;
    if (root.getAttribute("data-xen-nav") !== state) root.setAttribute("data-xen-nav", state);
    anchor = y;
  }

  window[key] = {
    refresh() {
      // A tab strip can already be mounted when a sign-in redirect finishes.
      if (nav && nav.isConnected && !blocked.test(location.pathname)) reportTabs();
      schedule();
    },
    setInsets(bottom, keyboard) {
      const root = document.documentElement;
      root.style.setProperty("--xen-bottom", bottom + "px");
      root.toggleAttribute("data-xen-keyboard", keyboard);
      if (typing === keyboard) return;
      typing = keyboard;
      if (typing) requestAnimationFrame(revealEditor);
      else {
        show();
        schedule();
      }
    }
  };
  document.addEventListener("scroll", scroll, {capture: true, passive: true});
  document.addEventListener("focusin", e => {
    if (nav?.contains(e.target)) show();
  });
  window.addEventListener("resize", revealEditor);
  for (const event of ["resize", "pageshow", "popstate", "fullscreenchange"]) {
    window.addEventListener(event, schedule);
  }
  window.navigation?.addEventListener("navigatesuccess", schedule);
  // Ignore timeline churn. Recheck on route changes, replacement of the
  // controls, or a new mobile navigation subtree (including late hydration).
  new MutationObserver(changes => {
    if (pending || !phone.matches) return;
    if (path !== location.pathname || (nav && !nav.isConnected) || (fab && !fab.isConnected) ||
        (feed && !feed.isConnected)) return schedule();
    if (blocked.test(path)) return;
    for (const change of changes) {
      if (nav && nav.contains(change.target)) return schedule();
      if (awaitingFeed) {
        for (const added of change.addedNodes) {
          if (added.nodeType === 1 && (added.matches(primary + ",article") ||
              added.querySelector(primary + ",article"))) return schedule();
        }
      }
      if (nav && fab) {
        for (const removed of change.removedNodes) {
          if (removed.contains(nav) || removed.contains(fab) || removed === style) return schedule();
        }
        continue;
      }
      if (change.target.closest?.('nav,[role="navigation"]')) return schedule();
      for (const added of change.addedNodes) {
        if (added.nodeType === 1 && (added.matches(controls) || added.querySelector(controls))) return schedule();
      }
    }
  }).observe(document, {subtree: true, childList: true});
  schedule();
}
