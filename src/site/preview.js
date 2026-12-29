// Called only for a foreground Home capture. Return plain text from
// rendered posts and the bounds of pictures already on the screen.
function sampleHome() {
  if (location.pathname !== "/home" || location.search || location.hash ||
      document.visibilityState !== "visible" || document.fullscreenElement) return;
  function visible(node) {
    if (!node || node.closest('[hidden],[inert],[aria-hidden="true"]')) return false;
    const r = node.getBoundingClientRect();
    return r.width > 1 && r.height > 1 && r.bottom > 0 && r.top < innerHeight &&
      r.right > 0 && r.left < innerWidth && getComputedStyle(node).visibility === "visible" &&
      (!node.checkVisibility || node.checkVisibility({checkOpacity:true,checkVisibilityCSS:true}));
  }
  const excluded = [
    'input:not([type="hidden"])', 'textarea', 'select', 'form', '[contenteditable="true"]',
    'iframe', 'dialog', '[role="dialog"]', '[role="alertdialog"]', '[role="menu"]', '[role="alert"]',
    '[aria-modal="true"]', '[data-testid="sheetDialog"]', '[data-testid="Drawer-Header"]',
    '[data-testid="toast"]', '[data-testid="DMDrawer"]', '[data-testid="accountSwitcher" i]',
    '[data-slot="xds-menu-content"]'
  ].join(",");
  if (Array.from(document.querySelectorAll(excluded)).some(visible)) return;
  if (!document.querySelector('a[href="/home"],[role="tab"],[data-pinned-timeline]')) return;

  const previous = window[Symbol.for("dev.kosumi.xen.previousFeed")];
  const cards = 'article[data-testid="tweet"],[data-href*="/status/"] > article';
  const posts = Array.from(document.querySelectorAll(cards)).filter(node =>
    !node.parentElement.closest('article,aside,nav,[data-slot="embedded-tweet-frame"]') &&
    !node.closest('[aria-busy="true"]') && visible(node));
  if (!posts.length || posts.some(post => previous?.has(post))) return;
  const tabs = Array.from(document.querySelectorAll('[role="tablist"] [role="tab"],[data-pinned-timeline]'))
    .filter(node => !node.closest('article,aside'));
  const tab = tabs.findIndex(node => node.matches(
    '[aria-selected="true"],[aria-current="page"],[data-state="active"],[aria-pressed="true"]'
  )) + 1;

  // Rebuild the link from an author and a decimal ID. Ignore quoted posts,
  // arbitrary links in text, and all tracking or other URL parameters.
  function identity(article, time) {
    const path = article.parentElement.getAttribute("data-href") ||
      time?.closest("a[href]")?.getAttribute("href");
    if (!path) return;
    try {
      const url = new URL(path, location.origin);
      if (url.origin !== location.origin || url.username || url.password) return;
      return /^\/([A-Za-z0-9_]{1,15})\/status\/([1-9][0-9]{0,19})\/?$/.exec(url.pathname);
    } catch { return; }
  }

  function crop(node, article) {
    if (!visible(node)) return null;
    const r = node.getBoundingClientRect();
    if (r.top < 0 || r.bottom > innerHeight || r.left < 0 || r.right > innerWidth) return null;
    // Reject a picture covered by fixed controls or a floating layer.
    for (const x of [.12,.5,.88]) for (const y of [.12,.5,.88]) {
      if (!article.contains(document.elementFromPoint(r.left + r.width*x, r.top + r.height*y))) return null;
    }
    return [r.left/innerWidth, r.top/innerHeight, r.right/innerWidth, r.bottom/innerHeight]
      .map(edge => Math.round(edge * 10000));
  }

  function plain(node, limit) {
    if (!visible(node)) return "";
    const text = node.innerText.replace(/[\u0000-\u0009\u000b-\u001f\u007f-\u009f]/g, " ").trim();
    const chars = Array.from(text.slice(0, limit * 2 + 1));
    return chars.length > limit ? chars.slice(0, limit - 1).join("") + "…" : text;
  }

  const rows = [];
  for (const article of posts) {
    const find = selector => Array.from(article.querySelectorAll(selector)).find(node => {
      const quote = node.closest('[data-slot="embedded-tweet-frame"],[data-testid="card.wrapper"],div[role="link"]');
      return node.closest("article") === article && (!quote || !article.contains(quote));
    });
    const time = find("time");
    const match = identity(article, time);
    if (!match) continue;
    const [, handle, id] = match;
    const body = find('[data-testid="tweetText"],[data-slot="post-text"]') ||
      find('div[lang][dir="auto"]');
    const text = plain(body, 2000);
    const photo = find('[data-testid="tweetPhoto"] img,a[href*="/photo/"] img');
    const video = find('video,[data-testid="videoPlayer"]');
    const media = visible(video) ? "video" : visible(photo) ? "photo" : null;
    if (!text && !media) continue;
    const profile = 'a[href="/' + handle + '" i]';
    const nameNode = find('[data-testid="User-Name"] ' + profile + ',' + profile + '[dir="auto"],' + profile + ' [dir="auto"]');
    const name = plain(nameNode, 100).split("\n")[0].trim();
    const created = Date.parse(time?.getAttribute("datetime") || "");
    const published = created > 0 && created <= Date.now() ? Math.floor(created/1000) : null;
    const avatar = find('[data-testid="Tweet-User-Avatar"],[data-testid^="UserAvatar-Container-"],.x-avatar');
    rows.push({post:{handle,id,name,text,media,published}, avatar:crop(avatar, article),
      photo:media === "photo" ? crop(photo, article) : null});
    if (rows.length === 12) break;
  }
  // Layouts without stable post links keep the older one-screen preview.
  return {tab, rows};
}
