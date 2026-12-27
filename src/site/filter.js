// Cosmetic filtering on the displayed x.com page. No bridge, network calls,
// account data, form fields, storage or changes to X's own requests.
function filterTimeline() {
  const enabled = () => !/^\/(?:login|i\/flow|account|settings|messages|i\/chat|compose)(?:\/|$)/.test(location.pathname);
  if (!enabled() || !document.body) return;

  const key = Symbol.for("dev.kosumi.xen.filter");
  if (window[key]) return window[key]();
  const post = 'article[data-testid="tweet"],article[role="article"]';
  const content = '[data-testid="tweetText"]';
  const marker = '[data-testid="promotedIndicator"],[data-testid="promotedTweet"],[data-testid="paidPartnership"]';
  const ignore = content + ',[data-testid="User-Name"],[data-testid="card.wrapper"],a,button,[role="link"],[role="button"]';
  const label = /^(?:Ad|Promoted|Sponsored|Paid partnership|Publicidad|Patrocinado|Sponsorisé|Anzeige|Werbung|Anúncio|広告|プロモーション|广告|廣告|광고)$/i;
  const disclosure = /(?:^|[^\p{L}\p{N}_])#(?:ad|spon(?:con)?|sponsored(?:_?(?:post|content))?|paid_?(?:partnership|promotion|ad)|advertisement)\b|^\s*(?:paid partnership with|sponsored by)\s|^\s*(?:\[(?:ad|sponsored)\]|(?:ad|sponsored(?: post| content)?|paid (?:promotion|advertisement))\s*[:|])(?:\s|$)/imu;

  function promoted(article) {
    if (article.closest(marker) || article.querySelector(marker)) return true;
    // X also puts placementTracking INSIDE ordinary posts. Only a placement
    // wrapping an individual article is a reason to hide that row.
    const placement = article.parentElement?.closest('[data-testid="placementTracking"]');
    if (placement && placement.querySelectorAll(post).length === 1) return true;
    for (const node of article.querySelectorAll('span, [data-testid="socialContext"]')) {
      if (node.childElementCount || node.closest(ignore)) continue;
      if (label.test(node.textContent.trim())) return true;
    }
    for (const text of article.querySelectorAll(content)) {
      if (disclosure.test(text.textContent.normalize("NFKC").replace(/[\u200b-\u200f\u2060\ufeff]/g, ""))) return true;
    }
    return false;
  }

  const hidden = new WeakMap();
  function update(article) {
    if (!article.isConnected) return;
    if (promoted(article)) {
      if (!hidden.has(article)) {
        hidden.set(article, [article.style.display, article.style.getPropertyPriority("display")]);
      }
      article.style.setProperty("display", "none", "important");
    } else if (hidden.has(article)) {
      // The site can reuse a timeline row for a different post.
      article.style.setProperty("display", ...hidden.get(article));
      hidden.delete(article);
    }
  }

  const scan = () => {
    if (enabled()) document.querySelectorAll(post).forEach(update);
  };
  window[key] = scan;
  new MutationObserver(changes => {
    if (!enabled()) return;
    const rows = new Set();
    for (const change of changes) {
      const parent = change.target.nodeType === 1 ? change.target : change.target.parentElement;
      const row = parent?.closest(post);
      if (row) rows.add(row);
      for (const node of change.addedNodes) {
        if (node.nodeType !== 1) continue;
        if (node.matches(post)) rows.add(node);
        else node.querySelectorAll(post).forEach(article => rows.add(article));
      }
    }
    rows.forEach(update);
  }).observe(document.body, { childList: true, subtree: true, characterData: true });
  scan();
}
