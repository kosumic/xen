// Keep the site's actual controls, handlers and badges. Only decorate a
// recognized phone tab strip, never a top tab list, drawer or post toolbar.
function fitMobileNavigation(css, watchBlocks) {
  const key = Symbol.for("dev.kosumi.xen.navigation");
  if (window[key]) return window[key].refresh();

  const phone = matchMedia("(max-width: 511.98px)");
  const blocked = /^\/(?:account|settings|login|logout|signup|compose|messages|oauth|i\/(?:chat|flow|jf\/onboarding\/web|oauth2|authorize|premium_sign_up|verified-choose))(?:\/|$)/i;
  // The inbox shares the global tabs. Leave message composition, scrolling
  // and all conversation screens under the site's control.
  const inbox = /^\/(?:i\/chat|messages)\/?$/i;
  const supportsTabs = path => !blocked.test(path) || inbox.test(path);
  const excluded = 'article,form,dialog,[role="dialog"],[role="alertdialog"],[role="menu"],[aria-modal="true"],[role="tablist"]';
  const outside = 'aside,' + excluded;
  const pageHeader = 'header,[role="banner"],[data-page-header],[data-testid="TopNavBar" i]';
  const timelines = '[role="tablist"],[data-pinned-timeline]';
  const back = '[data-testid="app-bar-back"]';
  const homePath = /^\/home\/?$/;
  const postPath = /^\/(?:[a-z0-9_]{1,15}|i\/web)\/status\/[1-9]\d{0,19}\/?$/i;
  const timelinePath = /^\/(?:home|explore|search|i\/(?:bookmarks|lists\/\d+))\/?$/i;
  const profilePath = /^\/([a-z0-9_]{1,15})(?:\/(?:with_replies|highlights|media|articles))?\/?$/i;
  function profileHandle(path) {
    const name = profilePath.exec(path)?.[1];
    if (name && !blocked.test(path) && !/^(?:i|home|explore|search|notifications|jobs|tos|privacy)$/i.test(name)) return name;
  }
  const readingPage = path => homePath.test(path) || postPath.test(path) || profileHandle(path);
  const profileParts = 'a[href$="/header_photo"],[data-testid="UserName"],img[src*="/profile_banners/"]';
  const header = pageHeader + ',' + timelines;
  const menus = '[role="menu"],[data-slot="xds-menu-content"],[data-testid="Drawer-Header"]';
  const panels = menus + ',dialog[open],[role="dialog"],[role="alertdialog"],[aria-modal="true"],[data-testid="sheetDialog"],[data-testid="confirmationSheetDialog"]';
  const navigation = 'nav,[role="navigation"]';
  const home = 'a[href="/home"],[data-testid="AppTabBar_Home_Link"],svg:is([data-icon="icon-home"],[data-icon="icon-home-fill"])';
  const other = 'a:is([href="/explore"],[href="/notifications"],[href="/i/chat"],[href="/messages"]),[data-testid="AppTabBar_Notifications_Link"],[data-icon^="icon-bell"]';
  const tweetButton = '[data-testid="FloatingActionButtons_Tweet_Button"]';
  const composeButton = 'button[data-compose-fab="true"],' + tweetButton;
  const actions = 'button,a,input,[role="button"],[role="link"]';
  const compose = composeButton + ',a[href="/compose/post"],a[href="/compose/tweet"]';
  const controls = navigation + ',' + compose;
  const primary = 'main,[role="main"],[data-testid="primaryColumn"]';
  const setBlockPage = watchBlocks?.();
  let nav, fab, path, style, route, pending = false, typing = false;
  let scroller, anchor = 0, lastY = 0;
  let masthead, layer, events, eventSpace, panel, inset = 0, travel = 0, collapse = 0;
  let reply, replyTarget, headerSwap, homeHeight = 0;
  let profile;
  const marks = [];

  function mark(node, name) {
    node.setAttribute(name, "");
    marks.push([node, name, node.parentElement]);
  }

  function controlsOnly(node) {
    if (node.querySelector(primary + ',article,dialog,form,[role="dialog"],[role="menu"]')) return false;
    // A fixed Home header can be mounted next to both bottom controls.
    // Keep the shared parent free of transforms even after it arrives.
    const top = document.documentElement.hasAttribute("data-xen-home") && node.querySelector(pageHeader);
    const masthead = top && top.querySelector(timelines) ? top : null;
    const composeAside = fab?.closest("aside");
    return Array.from(node.querySelectorAll(header + ',aside,' + actions))
      .every(el => el === composeAside || nav.contains(el) || fab?.contains(el) || masthead?.contains(el));
  }

  // Only the actual tab strip and button get transforms and blur. Either
  // effect on a wrapper would anchor any fixed header added later to the
  // bottom of the viewport. Clear the site's own backing strips separately.
  function clearWrappers(control) {
    let layer = control;
    for (let node = control.parentElement; node && node !== document.body; node = node.parentElement) {
      if (control === fab && node.contains(nav)) break;
      if (node.matches(header + ',' + primary) || node.getBoundingClientRect().height > 200) break;
      const position = getComputedStyle(node).position;
      if (position === "absolute" || position === "fixed" || position === "sticky") {
        if (!controlsOnly(node)) break;
        layer = node;
      }
    }
    for (let node = control; node !== layer; node = node.parentElement) {
      mark(node.parentElement, "data-xen-wrap");
    }
  }

  function bottomBar(node) {
    if (node.closest(outside) || node.matches(header) || node.querySelector(header + ',' + navigation) ||
        !node.querySelector(home) || !node.querySelector(other)) return false;
    const rect = node.getBoundingClientRect();
    return rect.width >= innerWidth * .75 && rect.height > 0 && rect.height < 150 &&
      rect.bottom >= innerHeight - 110 && rect.top <= innerHeight + 1 &&
      node.querySelectorAll('a[href],button').length >= 3;
  }

  function floating(node) {
    if (node.closest(excluded + ',nav,header') || !node.querySelector("svg")) return false;
    // X also mounts the floating link in a dedicated aside. Its animated
    // parent must be cleared too, or it anchors Compose behind the tabs.
    const aside = node.closest("aside");
    if (aside && (!node.matches('aside [data-testid="FloatingActionButtonBase"] ' + tweetButton) ||
        aside.parentElement.closest("aside") ||
        Array.from(aside.querySelectorAll(actions)).some(el => !node.contains(el)))) return false;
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

  function show() {
    if (!nav) return;
    document.documentElement.setAttribute("data-xen-nav", "shown");
    scroller = document;
    lastY = anchor = Math.max(0, scrollY);
    moveHeader(0);
  }

  // The header tracks the feed pixel for pixel, even on a short reversal.
  // Cache its travel so scrolling only changes a transform on the header.
  function moveHeader(distance) {
    collapse = route === "profile" ? 0 : Math.max(0, Math.min(travel, distance));
    layer?.style.setProperty("--xen-collapse", collapse + "px");
  }

  // X keeps a fixed-height carousel mounted when the last event goes
  // away. Check its contents relative to the strip, not the viewport.
  // An occupied strip must stay attached while the header is offscreen.
  function hasEvent(box) {
    for (const list of events.querySelectorAll(navigation)) {
      // The navigation label and carousel controls can survive every card.
      const content = document.createTreeWalker(list, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
      while (content.nextNode()) {
        const node = content.currentNode;
        const text = node.nodeType === Node.TEXT_NODE;
        if (text ? !node.data.trim() : !node.matches("img,video")) continue;
        const item = text ? node.parentElement : node;
        if (item.closest('[hidden],[inert],[aria-hidden="true"]') ||
            (item.checkVisibility && !item.checkVisibility({checkOpacity: true, checkVisibilityCSS: true}))) continue;
        const r = item.getBoundingClientRect();
        if (Math.min(box.right, r.right) - Math.max(box.left, r.left) > 1 &&
            Math.min(box.bottom, r.bottom) - Math.max(box.top, r.top) > 1 &&
            getComputedStyle(item).visibility === "visible") return true;
      }
    }
    return false;
  }

  function sizeEvents(height) {
    const box = events?.getBoundingClientRect();
    const empty = box && !hasEvent(box);
    const state = empty ? "empty" : "live";
    if (events && events.getAttribute("data-xen-events") !== state) events.setAttribute("data-xen-events", state);
    // The matching in-flow header can outlive its event, exposing the
    // refresh arrow. X can update its height before or after hiding the row.
    const space = empty && (eventSpace?.isConnected && !eventSpace.querySelector(actions) ? eventSpace :
      Array.from(document.querySelectorAll('header,[role="banner"]')).find(node => {
        if (node.contains(masthead) || node.closest(outside) || node.querySelector(actions) ||
            !/^(relative|static)$/.test(getComputedStyle(node).position)) return false;
        const r = node.getBoundingClientRect();
        return r.width >= innerWidth * .9 &&
          (Math.abs(r.height - height) < 3 || Math.abs(r.height - height - box.height) < 3);
      }));
    if (eventSpace && eventSpace !== space) {
      eventSpace.removeAttribute("data-xen-event-space");
      eventSpace.style.removeProperty("--xen-selector-height");
    }
    if (space && space !== eventSpace) space.setAttribute("data-xen-event-space", "");
    if (space) space.style.setProperty("--xen-selector-height", height + "px");
    eventSpace = space;
    return box && !empty ? box.height : 0;
  }

  function measureHeader() {
    const height = masthead?.getBoundingClientRect().height || 0;
    const extra = sizeEvents(height);
    if (!masthead) return;
    if (route === "home" && masthead.querySelector(timelines)) homeHeight = height + extra;
    const hidden = travel && collapse === travel;
    travel = inset + height + extra;
    if (profile) measureProfile();
    moveHeader(hidden ? travel : collapse);
  }
  function resizeHeader() {
    const previous = travel;
    measureHeader();
    if (masthead && route === "home" && travel !== previous) reportTabs();
  }
  const headerSize = new ResizeObserver(resizeHeader);
  const eventChanges = new MutationObserver(resizeHeader);

  function setTop(top) {
    if (inset === top) return;
    inset = top;
    const root = document.documentElement;
    root.toggleAttribute("data-xen-status", top > 0);
    if (top) root.style.setProperty("--xen-top", top + "px");
    else root.style.removeProperty("--xen-top");
    measureHeader();
  }

  function visiblePanel(node) {
    if (node.closest('article,form,[inert],[aria-hidden="true"]')) return false;
    if (node.checkVisibility && !node.checkVisibility({checkOpacity: true, checkVisibilityCSS: true})) return false;
    const rect = node.getBoundingClientRect();
    return rect.width >= 2 && rect.height >= 2 && rect.bottom > 0 && rect.top < innerHeight &&
      rect.right > 0 && rect.left < innerWidth && getComputedStyle(node).visibility === "visible";
  }

  // X mounts its account drawer offscreen. Sliding it in or out doesn't
  // necessarily change the DOM, so watch the actual panels for visibility.
  let watchedPanels = [];
  function checkPanels() {
    if (watchedPanels.find(visiblePanel) !== panel) schedule();
  }
  const panelBounds = new IntersectionObserver(checkPanels, {threshold: [0, .01]});
  const panelState = new MutationObserver(checkPanels);

  function activePanel(enabled) {
    const nodes = enabled ? Array.from(document.querySelectorAll(panels)) : [];
    if (nodes.length !== watchedPanels.length || nodes.some((node, i) => node !== watchedPanels[i])) {
      watchedPanels = nodes;
      panelBounds.disconnect();
      panelState.disconnect();
      for (const node of nodes) {
        panelBounds.observe(node);
        panelState.observe(node, {attributeFilter: ["hidden", "inert", "aria-hidden", "open", "class", "style"]});
      }
    }
    return nodes.find(visiblePanel);
  }

  // Opacity transitions can finish after the first intersection.
  for (const event of ["transitionend", "animationend"]) {
    document.addEventListener(event, e => {
      if (watchedPanels.some(node => e.target.contains(node))) checkPanels();
    }, true);
  }

  // A profile keeps the original banner and tab strip in the document.
  // Only its title stays in the fixed layer while the posts move under it.
  function profilePartsForPage(handle) {
    const main = document.querySelector(primary);
    if (!main) return;
    const part = selector => Array.from(main.querySelectorAll(selector)).find(node => !node.closest(
      'article,aside,dialog,[role="dialog"],[role="menu"],[inert],[aria-hidden="true"]'));
    // The old profile DOM can linger through a history change.
    const cover = part('a[href="/' + handle + '/header_photo" i]');
    if (!cover && !part('a[href="/' + handle + '/photo" i]')) return;
    const banner = cover || part('img[src*="/profile_banners/"]');
    const name = part('[data-testid="UserName"]');
    let tabs = part('[role="tablist"]');
    // A matched cover can paint before the timeline. Place it at the
    // top from the first frame, then pin the tabs when they arrive.
    if (!banner && !(name && tabs)) return;
    // Use X's sticky ancestor, keeping its horizontal scroller intact.
    for (let node = tabs; node && node !== main; node = node.parentElement) {
      if (getComputedStyle(node).position === "sticky") {
        tabs = node;
        break;
      }
    }
    return {banner, name, tabs};
  }

  function fitProfile(parts) {
    // History can change before the outgoing banner disappears. Keep its
    // existing spacing until X actually replaces the profile.
    if (headerSwap && !parts && profile?.banner?.isConnected) return;
    // A matching banner can be the first part of a profile to paint.
    // Apply its spacing while the fixed controls are still being replaced.
    const next = !panel && (masthead || (headerSwap && parts?.banner)) && parts;
    if (profile && next && profile.bar === masthead && profile.tabs === next.tabs &&
        profile.banner === next.banner && profile.name === next.name && (!masthead || profile.title?.isConnected)) return;
    const root = document.documentElement;
    if (profile) {
      profile.tabs?.removeAttribute("data-xen-profile-tabs");
      profile.tabs?.style.removeProperty("--xen-pin");
      profile.space?.removeAttribute("data-xen-profile-space");
      profile.title?.removeAttribute("data-xen-title");
      for (const key of ["--xen-cover", "--xen-tint", "--xen-title"]) {
        profile.bar?.style.removeProperty(key);
      }
      headerSize.disconnect();
      if (masthead) headerSize.observe(masthead);
      if (events) headerSize.observe(events);
      profile = undefined;
    }
    root.toggleAttribute("data-xen-profile", !!next);
    root.toggleAttribute("data-xen-banner", !!next?.banner);
    if (!next) return;
    const title = masthead?.querySelector('h2,[role="heading"]');
    const space = next.banner && Array.from(document.querySelectorAll('header,[role="banner"]')).find(node => {
      if (node.contains(masthead) || node.closest(outside) || node.querySelector(actions) ||
          getComputedStyle(node).position === "fixed") return false;
      // Home's empty two-row spacer can survive until after Back mounts.
      const box = node.getBoundingClientRect();
      return box.height <= 100 || (box.width >= innerWidth * .9 && !node.textContent.trim() &&
        Math.abs(box.height - homeHeight) < 3);
    });
    profile = {...next, bar: masthead, title, space};
    next.tabs?.setAttribute("data-xen-profile-tabs", "");
    title?.setAttribute("data-xen-title", "");
    space?.setAttribute("data-xen-profile-space", "");
    if (next.banner) headerSize.observe(next.banner);
    measureHeader();
  }

  function measureProfile() {
    const {banner, name, bar, tabs} = profile;
    if (!bar) return;
    tabs?.style.setProperty("--xen-pin", travel + "px");
    const y = Math.max(0, scrollY);
    profile.coverDistance = (banner?.getBoundingClientRect().bottom || 0) + y - travel;
    profile.titleDistance = name ? name.getBoundingClientRect().top + y - travel : profile.coverDistance;
    const picture = banner?.matches("img") ? banner : banner?.querySelector("img");
    const src = picture?.currentSrc;
    if (src?.startsWith("https://pbs.twimg.com/profile_banners/")) {
      bar.style.setProperty("--xen-cover", "url(" + JSON.stringify(src) + ")");
    }
    moveProfile(y);
  }

  function moveProfile(y) {
    const {banner, bar, coverDistance, titleDistance} = profile;
    if (!bar) return;
    const progress = distance => banner ? Math.min(1, Math.max(0, y / Math.max(1, distance))) : 1;
    bar.style.setProperty("--xen-tint", progress(coverDistance));
    bar.style.setProperty("--xen-title", progress(titleDistance));
  }

  function fitHeader(bar, expired) {
    let next, host, row, incoming;
    if (route) {
      for (const node of document.querySelectorAll(pageHeader)) {
        if (node.closest(outside) || node.contains(bar)) continue;
        const tabs = node.querySelector(timelines);
        if (!tabs && !node.querySelector(back)) continue;
        let fixed;
        if (getComputedStyle(node).position === "fixed") {
          fixed = node;
        } else {
          // X reserves space with an in-flow header, but puts the actual
          // tabs and an optional live-events strip in a fixed layer.
          const parent = node.parentElement;
          if (!node.matches('[data-testid="TopNavBar" i]') || parent.contains(bar) ||
              getComputedStyle(parent).position !== "fixed") continue;
          fixed = parent;
        }
        if ((route === "home") !== !!tabs) {
          // X can change the fixed controls before it updates history.
          if (!expired && inset && !typing) incoming = [node, fixed];
          continue;
        }
        host = fixed;
        if (node !== host) {
          const sibling = node.nextElementSibling;
          if (route === "home" && sibling && (sibling === events || sibling.querySelector(navigation)) &&
              getComputedStyle(sibling).position === "absolute") row = sibling;
        }
        next = node;
        break;
      }
    }
    const overlay = activePanel(next || incoming || headerSwap);
    // On Back, Home's tabs can already be in the toolbar while the
    // previous banner still fills the top of the scrolling content.
    const leavingBanner = route !== "profile" && profile?.banner?.isConnected;
    if (overlay || (next && !leavingBanner)) endHeaderSwap();
    else if (!next && incoming) {
      holdHeader();
      [next, host] = incoming;
    }
    if (headerSwap && masthead?.isConnected) return false;
    if ((!next && !headerSwap) || overlay) setTop(0);
    if (next === masthead && layer === host && events === row && panel === overlay) return false;
    headerSize.disconnect();
    eventChanges.disconnect();
    events?.removeEventListener("transitionend", resizeHeader);
    events?.removeEventListener("animationend", resizeHeader);
    masthead?.removeAttribute("data-xen-header");
    events?.removeAttribute("data-xen-events");
    layer?.removeAttribute("data-xen-stack");
    layer?.style.removeProperty("--xen-collapse");
    masthead = next;
    layer = host;
    events = row;
    if (masthead) {
      if (layer !== masthead) layer.setAttribute("data-xen-stack", "");
      masthead.setAttribute("data-xen-header", "");
      headerSize.observe(masthead);
      if (events) {
        events.setAttribute("data-xen-events", "");
        headerSize.observe(events);
        eventChanges.observe(events, {subtree: true, childList: true, characterData: true,
          attributeFilter: ["class", "style", "aria-hidden", "inert", "hidden"]});
        events.addEventListener("transitionend", resizeHeader);
        events.addEventListener("animationend", resizeHeader);
      }
    }
    measureHeader();
    panel = overlay;
    return true;
  }

  function endHeaderSwap() {
    clearTimeout(headerSwap);
    headerSwap = undefined;
  }

  function holdHeader() {
    if (headerSwap) return;
    headerSwap = setTimeout(() => {
      endHeaderSwap();
      refresh(true);
      reportTabs();
    }, 500);
  }

  // A hidden strip still owns the inset. No scroll events cross the bridge.
  function reportTabs() {
    if (headerSwap || path !== location.pathname) return;
    let message = nav ? "xen:tabs" : "xen:no-tabs";
    if (nav && masthead && !panel) {
      const height = Math.round(travel - inset);
      message = route !== "home" ? "xen:detail-tabs" :
        height > 0 ? "xen:home-tabs:" + height : "xen:home-tabs";
    }
    window.nsh?.postMessage(message);
  }

  // The mobile site can provide just a compose shortcut on a thread.
  // Only offer a reply if we can identify the open post's own action.
  // X still opens the editor and decides whether a reply is allowed.
  function postReply() {
    if (route !== "post" || !masthead || panel || path !== location.pathname) return;
    const id = /\/status\/(\d+)/i.exec(path)?.[1];
    if (!id) return;
    const ownPost = link => link?.match(/^\/[a-z0-9_]{1,15}\/status\/(\d+)\/?(?:[?#].*)?$/i)?.[1] === id;
    for (const action of document.querySelectorAll('article [data-testid="reply"]')) {
      const card = action.closest("article");
      if (!card.closest(primary) || card.parentElement.closest(outside) ||
          action.closest('article article,[data-slot="embedded-tweet-frame"],[inert],[aria-hidden="true"],[aria-disabled="true"],[disabled]')) continue;
      if (ownPost(card.parentElement.getAttribute("data-href")) ||
          Array.from(card.querySelectorAll('a[href*="/status/"] time')).some(time =>
            time.closest("article") === card && !time.closest('[data-slot="embedded-tweet-frame"],div[role="link"]') &&
            ownPost(time.closest("a").getAttribute("href")))) return action;
    }
  }

  function fitReply() {
    const target = postReply();
    if (target === replyTarget && (!reply || reply.isConnected)) return;
    reply?.remove();
    replyTarget = target;
    document.documentElement.toggleAttribute("data-xen-thread", !!target);
    if (!target) {
      reply = null;
      return;
    }
    reply = document.createElement("button");
    reply.type = "button";
    reply.setAttribute("data-xen-reply", "");
    reply.textContent = "Post your reply";
    reply.addEventListener("click", () => {
      if (!typing && target.isConnected && target === postReply()) target.click();
    });
    document.body.append(reply);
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

  function refresh(expired = false) {
    pending = false;
    const root = document.documentElement;
    if (!root || !document.body) return;
    const previous = path;
    path = location.pathname;
    const changed = previous !== path;
    const active = phone.matches && supportsTabs(path) && !document.fullscreenElement;
    // X replaces the two headers and sometimes the bottom bar in separate
    // renders. Keep the existing padding across the gap. A real panel or a
    // different destination cancels this immediately, even without a header.
    // Losing the top bar alone on an unchanged route must release its
    // space. The whole tab strip can also be replaced during navigation.
    const replacing = !headerSwap && nav && !nav.isConnected;
    if (changed || !active || typing || replacing) {
      endHeaderSwap();
      if (active && !typing && inset > 0 && readingPage(previous) && readingPage(path)) holdHeader();
    }
    const bar = active ? Array.from(document.querySelectorAll(navigation)).find(bottomBar) : undefined;
    const tabsOnly = inbox.test(path);
    const button = bar && !tabsOnly ? Array.from(document.querySelectorAll(compose)).find(floating) : undefined;
    // X can mount the fixed Back bar well before the profile's tabs.
    // Fit that bar immediately. Only pin tabs after matching the account.
    const handle = (bar || headerSwap) && !tabsOnly && profileHandle(path);
    const parts = handle && profilePartsForPage(handle);
    route = !bar ? null : homePath.test(path) ? "home" : postPath.test(path) ? "post" : handle ? "profile" : null;
    root.toggleAttribute("data-xen-home", route === "home");
    root.toggleAttribute("data-xen-post", route === "post");
    // A sheet can temporarily take the bottom tabs out of the layout.
    setBlockPage?.(active && (bar || style) && (postPath.test(path) || timelinePath.test(path)) ? path : null);
    const headerChanged = fitHeader(bar, expired);
    fitProfile(parts);
    fitReply();
    fitFeed();
    if (!bar && !headerSwap) root.removeAttribute("data-xen-nav");
    if (nav === bar && fab === button && marks.every(([node, name, parent]) => node.isConnected &&
        node.parentElement === parent && (name !== "data-xen-wrap" || controlsOnly(node)))) {
      if (nav && !style.isConnected) document.head.append(style);
      if (changed) show();
      if (changed || headerChanged) reportTabs();
      return;
    }
    // Reading layout with the controls briefly unstyled would replay the
    // slide from the start, even when only a parent moved.
    for (const [node, name] of marks) {
      if (node !== bar && node !== button) node.removeAttribute(name);
    }
    marks.length = 0;
    const keepPosition = nav && !changed;
    nav = bar;
    fab = button;
    if (!nav) {
      scroller = null;
      return reportTabs();
    }
    if (!style) {
      style = document.createElement("style");
      style.textContent = css;
    }
    if (!style.isConnected) document.head.append(style);
    clearWrappers(nav);
    mark(nav, "data-xen-tabs");
    if (fab) {
      clearWrappers(fab);
      mark(fab, "data-xen-plus");
    }
    if (!keepPosition) show();
    reportTabs();
  }

  function schedule() {
    if (pending) return;
    pending = true;
    // Apply the destination's styles before the first paint after a route change.
    if (headerSwap || (path && path !== location.pathname)) return queueMicrotask(refresh);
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
      lastY = anchor = 0;
    }
    const y = Math.max(0, target === document ? scrollY : target.scrollTop);
    if (profile) moveProfile(y);
    else if (masthead && !panel) moveHeader(y ? collapse + y - lastY : 0);
    lastY = y;
    if (y > 8 && Math.abs(y - anchor) < 12) return;
    const state = y <= 8 || y < anchor ? "shown" : "hidden";
    const root = document.documentElement;
    if (root.getAttribute("data-xen-nav") !== state) root.setAttribute("data-xen-nav", state);
    anchor = y;
  }

  window[key] = {
    // A tap before Home hydrated can open a timeline or the drawer.
    // Use only X's own controls in this document, never a saved URL.
    activateHome(index) {
      if (!masthead?.isConnected || route !== "home" || panel || typing ||
          location.pathname !== path || document.hidden || document.fullscreenElement) return;
      const target = index === 0 ?
        masthead.querySelector('[data-testid="SideNav_AccountSwitcher_Button"],[data-testid="AppTabBar_Profile_Link"]') ||
          masthead.querySelector('img[src*="/profile_images/"]')?.closest('button,[role="button"]') :
        masthead.querySelectorAll('[role="tablist"] [role="tab"],[data-pinned-timeline]')[index - 1];
      if (target && !target.closest('form,article,[inert],[aria-hidden="true"],[aria-disabled="true"]')) target.click();
    },
    // Some drawers push /home over /home. Return to that specific entry
    // only while the corresponding menu is visible in this document.
    closeHomeMenu() {
      const stack = window.navigation;
      if (!/^\/home\/?$/.test(location.pathname) || location.search || location.hash ||
          document.visibilityState !== "visible" || document.fullscreenElement ||
          !stack?.canGoBack || !stack.currentEntry || !stack.traverseTo) return false;
      const previous = stack.entries()[stack.currentEntry.index - 1];
      if (!previous?.sameDocument || previous.url !== location.href) return false;
      for (const menu of document.querySelectorAll(menus)) {
        if (menu.closest('[role="alertdialog"]') || !visiblePanel(menu)) continue;
        // Leave dismissal to the site's own history handler. Never guess
        // which button would dismiss a sheet or walk back through login.
        stack.traverseTo(previous.key);
        return true;
      }
      return false;
    },
    refresh() {
      // A tab strip can already be mounted when a sign-in redirect finishes.
      if (nav && nav.isConnected && supportsTabs(location.pathname)) reportTabs();
      schedule();
    },
    setInsets(bottom, keyboard, top = 0) {
      const root = document.documentElement;
      root.style.setProperty("--xen-bottom", bottom + "px");
      root.toggleAttribute("data-xen-keyboard", keyboard);
      setTop((masthead || headerSwap) && !keyboard && !panel ? top : 0);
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
  document.addEventListener("click", event => {
    if (route === "home" && masthead?.contains(event.target) &&
        event.target.closest?.('[role="tab"],[data-pinned-timeline]')) window.nsh?.postMessage("xen:home-selection");
  }, true);
  document.addEventListener("focusin", e => {
    if (nav?.contains(e.target)) show();
  });
  window.addEventListener("resize", revealEditor);
  document.addEventListener("load", e => {
    if (profile?.banner?.contains(e.target)) measureProfile();
  }, true);
  for (const event of ["resize", "pageshow", "popstate", "fullscreenchange"]) {
    window.addEventListener(event, schedule);
  }
  window.navigation?.addEventListener("navigatesuccess", schedule);
  // Ignore timeline churn. Recheck on route changes, replacement of the
  // controls, or a new mobile navigation subtree (including late hydration).
  new MutationObserver(changes => {
    if (pending || !phone.matches) return;
    if (path !== location.pathname || (nav && !nav.isConnected) || (fab && !fab.isConnected) ||
        (feed && !feed.isConnected) || (masthead && !masthead.isConnected) ||
        (events && !events.isConnected) || (panel && !panel.isConnected) ||
        (replyTarget && !replyTarget.isConnected) ||
        (profile && (profile.tabs?.isConnected === false || profile.banner?.isConnected === false))) return schedule();
    if (!supportsTabs(path)) return;
    for (const change of changes) {
      if (route === "post" && !replyTarget) {
        const watch = 'article,[data-testid="reply"],a[href*="/status/"] time';
        for (const node of change.addedNodes) {
          if (node.nodeType === 1 && (node.matches(watch) || node.querySelector(watch))) return schedule();
        }
      }
      if (nav && (nav.contains(change.target) || change.target.closest?.("[data-xen-wrap]"))) return schedule();
      if ((headerSwap || route || (nav && profilePath.test(path))) && !change.target.closest?.("article")) {
        if (layer?.contains(change.target)) return schedule();
        const watch = header + "," + panels + "," + back + "," + profileParts;
        for (const added of change.addedNodes) {
          if (added.nodeType === 1 && (added.matches(watch) || added.querySelector(watch))) return schedule();
        }
      }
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
      if (change.target.closest?.(navigation)) return schedule();
      for (const added of change.addedNodes) {
        if (added.nodeType === 1 && (added.matches(controls) || added.querySelector(controls))) return schedule();
      }
    }
  }).observe(document, {subtree: true, childList: true});
  schedule();
}
