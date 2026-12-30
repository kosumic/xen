// Only mounted on phone post pages. All account actions go through X's
// controls, starting with a real tap on a specific reply.
function watchReplyBlocks() {
  const primary = 'main,[role="main"],[data-testid="primaryColumn"]';
  const menu = '[data-testid="sheetDialog"],[role="menu"]';
  const prompt = '[data-testid="confirmationSheetDialog"]';
  const panels = [menu, prompt, 'dialog[open],[aria-modal="true"],[role="dialog"],[role="alertdialog"],[data-slot="xds-menu-content"]'].join(",");
  const excluded = 'article,aside,nav,form,[data-slot="embedded-tweet-frame"],[data-testid="placementTracking"],' + panels;
  const nested = 'div[role="link"],[data-testid="card.wrapper"],[data-slot="embedded-tweet-frame"],[data-testid="tweetText"]';
  const caret = 'button[data-testid="caret"],[role="button"][data-testid="caret"]';
  const status = /^\/([a-z0-9_]{1,15})\/status\/([1-9]\d{0,19})\/?(?:[?#].*)?$/i;
  const buttons = new Map();
  let path, conversation, pending, notice, frame;

  function own(card, selector) {
    return Array.from(card.querySelectorAll(selector)).find(node =>
      node.closest("article") === card && !card.contains(node.closest(nested)));
  }

  function identity(card) {
    const time = own(card, 'a[href*="/status/"] time');
    const link = status.exec(time?.closest("a").getAttribute("href"));
    const parent = status.exec(card.parentElement?.getAttribute("data-href"));
    if (link && parent && (link[2] !== parent[2] || link[1].toLowerCase() !== parent[1].toLowerCase())) return;
    const match = parent || link;
    if (match) return {handle: match[1], id: match[2]};
  }

  function replies() {
    const found = new Map();
    if (!path || location.pathname !== path) return found;
    const id = path.match(/\/status\/(\d+)/i)[1];
    const cards = Array.from(document.querySelectorAll("article")).filter(card =>
      card.closest(primary) && !card.parentElement.closest(excluded));
    const posts = cards.map(identity);
    const start = posts.findIndex(post => post?.id === id);
    if (start >= 0) conversation = cards[start].closest('section,[role="region"],' + primary);
    // X recycles rows as we scroll. Keep working below the fold only in
    // the same conversation where the open post was actually seen.
    if (!conversation?.isConnected) return found;
    const self = document.querySelector('a[data-testid="AppTabBar_Profile_Link"]')?.pathname.toLowerCase();
    const related = Array.from(conversation.querySelectorAll('h2,[role="heading"]')).find(heading =>
      !heading.closest("article") && /^(?:Discover more|More posts|Related posts)$/i.test(heading.textContent.trim()));
    for (let i = start + 1; i < cards.length; ++i) {
      const card = cards[i], post = posts[i];
      if (related?.compareDocumentPosition(card) & Node.DOCUMENT_POSITION_FOLLOWING) break;
      if (!post || !conversation.contains(card) || post.id === id ||
          self === "/" + post.handle.toLowerCase()) continue;
      // With the parent offscreen, older status IDs can only be context.
      if (start < 0 && (post.id.length < id.length || (post.id.length === id.length && post.id < id))) continue;
      const more = own(card, caret);
      if (!more || more.matches('[disabled],[aria-disabled="true"]') || !own(card, '[data-testid="reply"]') ||
          !own(card, 'a[href="/' + post.handle + '" i]')) continue;
      found.set(card, {...post, more});
    }
    return found;
  }

  const same = (a, b) => a?.id === b.id && a.handle === b.handle && a.more === b.more;
  const visible = node => node.getClientRects().length &&
    !node.closest('[hidden],[inert],[aria-hidden="true"]') && getComputedStyle(node).visibility === "visible";
  const enabled = node => !node.closest('[disabled],[aria-disabled="true"]') && visible(node);
  const label = node => node.textContent.replace(/[\u200e\u200f\u2066-\u2069]/g, "").trim().toLowerCase();

  function manual(handle) {
    notice?.remove();
    const message = notice = document.createElement("div");
    message.setAttribute("data-xen-block-notice", "");
    message.setAttribute("role", "status");
    message.textContent = "Couldn’t verify Block for @" + handle + ". Check X’s menu.";
    document.body.append(message);
    setTimeout(() => message.remove(), 3500);
  }

  function block(card, target) {
    const {more, handle} = target;
    if (pending || document.hidden || !enabled(more) || !same(replies().get(card), target)) return;
    const existing = new Set(document.querySelectorAll(panels));
    if (Array.from(existing).some(visible)) return;
    const expected = "block @" + handle.toLowerCase();
    const controller = new AbortController();
    const observer = new MutationObserver(advance);
    const deadline = performance.now() + 2400;
    const timeout = setTimeout(fallback, 2400);
    let menuLayers;

    function cancel() {
      pending = null;
      clearTimeout(timeout);
      observer.disconnect();
      controller.abort();
    }
    function fallback() {
      cancel();
      manual(handle);
    }
    function advance() {
      if (document.hidden || location.pathname !== path || !more.isConnected) return cancel();
      if (performance.now() >= deadline) return fallback();
      const opened = Array.from(document.querySelectorAll(panels)).filter(visible);
      // Mobile X nests its sheet in a menu wrapper. Both can describe
      // the same control. Count distinct actions and verify their owners.
      const scope = menuLayers ? prompt : menu;
      const fresh = opened.filter(node => node.matches(scope) && !existing.has(node));
      if (!fresh.length) return;
      const selector = menuLayers ? 'button[data-testid="confirmationSheetConfirm"]' :
        '[role="menuitem"][data-testid="block"]';
      const actions = Array.from(document.querySelectorAll(selector)).filter(node => fresh.includes(node.closest(scope)));
      if (!actions.length) return;
      if (!same(replies().get(card), target)) return cancel();
      const [action] = actions;
      if (actions.length !== 1 || action.closest("article,form") || !enabled(action) ||
          opened.some(node => !menuLayers?.has(node) && !node.contains(action))) return fallback();
      if (!menuLayers) {
        if (label(action) !== expected) return fallback();
        // Only a new prompt mounted after selecting this menu item can qualify.
        document.querySelectorAll(prompt).forEach(node => existing.add(node));
        menuLayers = new Set(opened);
        action.click();
        return;
      }
      const titles = action.closest(prompt).querySelectorAll('h1,[role="heading"]');
      if (!titles.length) return;
      if (titles.length !== 1 || !visible(titles[0]) || label(titles[0]) !== expected + "?" ||
          label(action) !== "block") return fallback();
      cancel();
      action.click();
    }

    notice?.remove();
    pending = cancel;
    for (const event of ["pointerdown", "keydown", "popstate", "pagehide", "visibilitychange"]) {
      window.addEventListener(event, cancel, {capture: true, signal: controller.signal});
    }
    window.addEventListener("blur", cancel, {signal: controller.signal});
    observer.observe(document, {subtree: true, childList: true, characterData: true,
      attributeFilter: ["aria-hidden", "hidden", "disabled", "aria-disabled", "data-testid", "style"]});
    more.click();
  }

  function refresh() {
    frame = null;
    const current = replies();
    for (const [card, target] of buttons) {
      if (same(current.get(card), target) && target.button.nextElementSibling === target.more) continue;
      target.button.remove();
      buttons.delete(card);
    }
    for (const [card, target] of current) {
      if (buttons.has(card)) continue;
      const button = target.button = document.createElement("button");
      button.type = "button";
      button.setAttribute("data-xen-block", "");
      button.setAttribute("aria-label", "Block @" + target.handle);
      button.addEventListener("click", event => {
        event.preventDefault();
        event.stopPropagation();
        if (event.isTrusted && button.isConnected && buttons.get(card) === target) block(card, target);
      });
      target.more.before(button);
      buttons.set(card, target);
    }
  }

  const watch = 'article,time,h2,[role="heading"],[data-testid="reply"],a[href],[data-href],' + caret;
  const relevant = node => node.nodeType === 1 && (node.matches(watch) || node.querySelector(watch));
  const observer = new MutationObserver(changes => {
    if (frame) return;
    for (const change of changes) {
      if (change.type === "attributes" || Array.from(change.addedNodes).some(relevant) ||
          Array.from(change.removedNodes).some(relevant)) {
        frame = requestAnimationFrame(refresh);
        return;
      }
    }
  });
  return next => {
    if (path === next) return;
    pending?.();
    notice?.remove();
    observer.disconnect();
    cancelAnimationFrame(frame);
    path = next;
    conversation = null;
    refresh();
    if (path) observer.observe(document, {subtree: true, childList: true,
      attributeFilter: ["href", "data-href", "data-testid", "disabled", "aria-disabled"]});
  };
}
