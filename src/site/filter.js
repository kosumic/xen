// Cosmetic only. No network hooks, storage, form values or native bridge.
function filterTimeline() {
  const key = Symbol.for("dev.kosumi.xen.filter");
  if (window[key]) return window[key]();

  const enabled = () => !/^\/(?:login|logout|signup|i\/(?:flow|jf\/onboarding\/web|chat|oauth2|authorize|premium_sign_up|verified-choose)|account|settings|messages|compose)(?:\/|$)/i.test(location.pathname);
  const cell = '[data-testid="cellInnerDiv"]';
  const post = 'article,[data-testid="tweet"]';
  const item = post + ',[data-testid="trend"],[data-testid="UserCell"]';
  const placement = '[data-testid="placementTracking"]';
  const marker = [
    "promotedIndicator", "promotedTweet", "promotedTrend", "promotedUser",
    "promotedVideo", "paidPartnership", "sponsoredIndicator", "adBadge",
    "promotedBadge", "adIndicator", "sponsoredTweet"
  ].map(id => '[data-testid="' + id + '" i]').join(",");
  const offer = '[data-testid="premiumUpsell" i],[data-testid="premium-signup" i],[data-testid="premiumSignup" i]';
  const signup = 'a[href*="/i/premium_sign_up"],a[href*="/i/verified-choose"]';
  const sales = [offer, signup].join(",");
  const scope = [cell, item, marker, sales].join(",");
  const content = '[data-testid="tweetText"]';
  const protectedArea = 'form,[role="dialog"],[role="alertdialog"],[role="menu"],[data-slot="xds-menu-content"],[aria-modal="true"],[contenteditable="true"]';
  const keepOffer = [protectedArea, item, 'nav,[role="navigation"]'].join(",");
  const ignore = [
    content, '[data-testid="User-Name"]', '[data-testid="card.wrapper"]',
    '[data-testid="tweetPhoto"]', 'a', 'button', '[role="link"]',
    '[role="button"]', protectedArea
  ].join(",");
  const label = /^(?:Ad|Promoted|Sponsored|Paid partnership|Publicidad|Promocionado|Patrocinado|Sponsorisé|Publicité|Anzeige|Werbung|Anúncio|Promosso|Sponsorizzato|Gepromoot|Gesponsord|Reklam|Iklan|إعلان|مروّج|広告|プロモーション|广告|廣告|推广|推廣|광고)$/iu;
  const disclosure = /(?:^|[^\p{L}\p{N}_])#(?:ad|spon(?:con)?|sponsored(?:_?(?:post|content))?|paid_?(?:partnership|promotion|ad)|advertisement)(?![\p{L}\p{N}_-])|^\s*(?:paid partnership with|sponsored by)\s|^\s*(?:\[(?:ad|sponsored)\]|(?:ad|sponsored(?: post| content)?|paid (?:promotion|advertisement))\s*[:|])(?:\s|$)/imu;
  const normalize = value => value.normalize("NFKC")
    .replace(/[\u200b-\u200f\u202a-\u202e\u2060-\u2069\ufeff]/g, "").trim();
  function labeled(node) {
    const value = node.getAttribute("aria-label");
    const title = node.getAttribute("title");
    return (value && label.test(normalize(value))) || (title && label.test(normalize(title)));
  }

  function quoted(node, unit) {
    const link = node.closest('a,[role="link"]');
    return link && link !== unit && unit.contains(link);
  }

  // Only X's own sales controls. "Subscribe" can also belong to a creator.
  function premiumOffer(node) {
    if (node.closest(keepOffer)) return false;
    if (node.matches(offer)) return true;
    if (!node.closest('header,[role="banner"],[data-testid="TopNavBar" i],aside,[role="complementary"]')) return false;
    try {
      const url = new URL(node.href);
      return url.origin === location.origin && /^\/i\/(?:premium_sign_up|verified-choose)\/?$/.test(url.pathname);
    } catch {
      return false;
    }
  }

  function promotion(root, unit) {
    if (root.closest(protectedArea) || unit?.closest(protectedArea)) return false;
    if (root.matches(marker)) return true;
    for (const badge of root.querySelectorAll(marker)) {
      if (badge.closest(protectedArea) || (unit && quoted(badge, unit))) continue;
      if (!unit || !unit.contains(badge) || badge.closest(item) === unit) return true;
    }
    if (!unit) return false;
    if (labeled(root) || labeled(unit)) return true;
    // A tracking element *inside* a normal post isn't evidence of an ad.
    // A placement surrounding one post is a different structure.
    const wrapper = unit.parentElement?.closest(placement);
    if (unit.matches(post) && wrapper && wrapper.querySelectorAll(post).length === 1) return true;

    // Check metadata, including labels next to the article in its timeline
    // cell. A name, a quoted post, a button or a link titled "Ad" is ordinary.
    for (const node of root.querySelectorAll('span,div,[aria-label],[title],[data-testid="socialContext"]')) {
      const attribute = labeled(node);
      // Skip layout containers without walking all of their descendants.
      if (!attribute && node.childElementCount && !node.matches('span,[data-testid="socialContext"]')) continue;
      if (!attribute && (!node.firstChild || node.textContent.length > 64)) continue;
      const excluded = node.closest(ignore);
      if (excluded && excluded !== unit && root.contains(excluded)) continue;
      const owner = node.closest(item);
      if (owner && owner !== unit) continue;
      if (attribute) return true;
      if (node.childElementCount && node.querySelector(ignore)) continue;
      if (label.test(normalize(node.textContent))) return true;
    }
    for (const text of unit.querySelectorAll(content)) {
      if (text.closest(item) !== unit || text.closest(protectedArea) || quoted(text, unit)) continue;
      if (disclosure.test(normalize(text.textContent))) return true;
    }
    return false;
  }

  // X reuses the same cells for different posts. Restore precisely the
  // previous display rule and leave styles subsequently set by X alone.
  const hidden = new Map();
  function display(node, hide) {
    const style = node.style;
    const ours = style.display === "none" && style.getPropertyPriority("display") === "important";
    if (hide) {
      if (ours) return;
      hidden.set(node, [style.display, style.getPropertyPriority("display")]);
      style.setProperty("display", "none", "important");
    } else if (hidden.has(node)) {
      if (ours) style.setProperty("display", ...hidden.get(node));
      hidden.delete(node);
    }
  }

  function update(root) {
    if (!root.isConnected) return;
    if (root.matches(sales)) {
      display(root, premiumOffer(root));
      return;
    }
    if (!root.matches(cell)) {
      display(root, promotion(root, root.matches(item) ? root : null));
      return;
    }
    const units = Array.from(root.querySelectorAll(item))
      .filter(node => !node.parentElement.closest(item));
    // Collapse padding around an individual promotion. A shared cell can
    // contain an entire thread, so never hide it for a single promoted post.
    if (units.length <= 1) {
      if (units.length) display(units[0], false);
      const upsell = !units.length && root.querySelector(offer);
      display(root, (upsell && premiumOffer(upsell)) || promotion(root, units[0]));
    } else {
      display(root, false);
      for (const unit of units) display(unit, promotion(unit, unit));
    }
  }

  function queue(node, pending) {
    const root = node.closest(cell) || node.closest(item) || node.closest(marker) || node.closest(sales);
    if (root) pending.add(root);
    return !!root;
  }

  function collect(node, pending) {
    if (node.nodeType !== 1 || queue(node, pending)) return;
    for (const row of node.querySelectorAll(scope)) queue(row, pending);
  }

  let paused = false;
  function refresh(changes) {
    if (!enabled()) {
      if (!paused) for (const node of hidden.keys()) display(node, false);
      paused = true;
      return;
    }
    const pending = new Set();
    if (!changes || paused) {
      paused = false;
      document.querySelectorAll(scope).forEach(node => queue(node, pending));
    } else {
      for (const change of changes) {
        const node = change.target.nodeType === 1 ? change.target : change.target.parentElement;
        if (change.attributeName === "style" && !hidden.has(node)) continue;
        if (change.attributeName === "href" && !hidden.has(node) && !node.matches(signup)) continue;
        if (node && queue(node, pending)) continue;
        if (node && (change.type === "attributes" || node.matches(placement))) {
          collect(node, pending);
          continue;
        }
        for (const added of change.addedNodes) collect(added, pending);
      }
    }
    for (const node of hidden.keys()) {
      if (!node.isConnected || !node.matches(scope) || (node.matches(sales) && !premiumOffer(node))) {
        display(node, false);
      }
    }
    pending.forEach(update);
  }

  // The document-start, load and history hooks can all see the same feed.
  // The observer handles new rows. Rescan only when leaving a paused page.
  window[key] = () => {
    if (paused || !enabled()) refresh();
  };
  new MutationObserver(refresh).observe(document, {
    subtree: true, childList: true, characterData: true,
    attributeFilter: ["data-testid", "data-slot", "role", "aria-label", "title", "dir", "style", "aria-modal", "contenteditable", "href"]
  });
  refresh();
}
