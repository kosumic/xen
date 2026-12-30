// Called only for a foreground Home capture. Return plain text from
// rendered posts and the bounds of pictures already on the screen.
function sampleHome(withPixels = false) {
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
    '[data-testid="toast"]', '[data-xen-block-notice]', '[data-testid="DMDrawer"]', '[data-testid="accountSwitcher" i]',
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

  function crop(node, article, area) {
    if (!visible(node) || (node.tagName === "IMG" && !node.naturalWidth)) return null;
    const r = area || node.getBoundingClientRect();
    const status = parseFloat(document.documentElement.style.getPropertyValue("--xen-top")) || 0;
    if (r.top < status - 1 || r.bottom > innerHeight + 1 || r.left < -2 || r.right > innerWidth + 2) return null;
    // Reject a picture covered by fixed controls or a floating layer.
    for (const x of [.12,.5,.88]) for (const y of [.12,.5,.88]) {
      const left = r.left + r.width*x, top = r.top + r.height*y;
      let hit = document.elementFromPoint(left, top);
      // The inline speaker lives outside the article to prevent its
      // taps from opening the post. Check the actual media under it.
      if (hit?.closest("[data-xen-player]")) {
        hit = document.elementsFromPoint(left, top).find(el => !el.closest("[data-xen-player]"));
      }
      if (!article.contains(hit)) return null;
    }
    return [r.left/innerWidth, r.top/innerHeight, r.right/innerWidth, r.bottom/innerHeight]
      .map(edge => Math.max(0, Math.min(10000, Math.round(edge * 10000))));
  }

  function plain(node, limit) {
    if (!visible(node)) return "";
    const text = node.innerText.replace(/[\u0000-\u0009\u000b-\u001f\u007f-\u009f]/g, " ").trim();
    const chars = Array.from(text.slice(0, limit * 2 + 1));
    return chars.length > limit ? chars.slice(0, limit - 1).join("") + "…" : text;
  }

  // Android's software WebView snapshot can omit hardware video and
  // shift a fixed header. Read only a small, already displayed frame,
  // only when a changed Home sample is about to be saved. Cross-origin
  // or protected images that disallow readback stay with the browser.
  const stills = [];
  function still(node, row, edge) {
    if (!withPixels || (row !== null && stills.some(s => s.row !== null))) return;
    try {
      const box = node.getBoundingClientRect();
      const scale = Math.min(edge / Math.max(box.width, box.height),
        Math.sqrt(46080 / (box.width * box.height)));
      const canvas = document.createElement("canvas");
      const w = canvas.width = Math.floor(box.width * scale);
      const h = canvas.height = Math.floor(box.height * scale);
      if (w < 2 || h < 2) return;
      const ctx = canvas.getContext("2d", {alpha:false});
      const sw = node.videoWidth || node.naturalWidth, sh = node.videoHeight || node.naturalHeight;
      const fit = getComputedStyle(node).objectFit;
      const ratio = fit === "cover" ? Math.max(w / sw, h / sh) : Math.min(w / sw, h / sh);
      const dw = sw * ratio, dh = sh * ratio;
      ctx.drawImage(node, (w - dw)/2, (h - dh)/2, dw, dh);
      const pixels = ctx.getImageData(0, 0, w, h).data;
      let data = "";
      for (let i = 0; i < pixels.length; i += 8192) {
        data += String.fromCharCode(...pixels.subarray(i, i + 8192));
      }
      stills.push({row, w, h, data:btoa(data)});
    } catch { /* Keep a visible poster or fall back to the media label. */ }
  }

  // Use only the mounted Home controls. Never store a profile link, an
  // image URL or the contents of the account drawer.
  const header = document.querySelector("[data-xen-header]");
  const labels = [], sizes = [];
  let edge = 0;
  for (const node of tabs.slice(0, 8)) {
    const title = plain(node, 40).split("\n")[0].trim();
    if (!title || !header?.contains(node)) break;
    labels.push(title);
    const box = node.getBoundingClientRect();
    const width = Math.round((box.left + box.width/2 - edge) * 2);
    const text = node.querySelector('span[dir],span') || node;
    const font = Math.round(parseFloat(getComputedStyle(text).fontSize));
    if (width >= 48 && width <= 300 && font >= 12 && font <= 36 && sizes.length === labels.length-1) {
      sizes.push([width, font]);
      edge += width;
    }
  }
  const icon = header?.querySelector('button img[src*="/profile_images/"],[role="button"] img[src*="/profile_images/"]');
  // X sometimes paints the avatar as the button's background, with a
  // transparent image of the same size for accessibility.
  const button = icon?.closest('button,[role="button"]');
  const account = icon?.naturalWidth && button.offsetWidth <= 56 && button.offsetHeight <= 56 ?
    crop(icon, header) || crop(button, header) : null;
  if (account) still(icon, null, 80);
  // Capture a whole row only when all of it belongs to a single visible
  // post. Never bake sticky controls, another post or a drawer into it.
  const fixed = Array.from(document.querySelectorAll(
    '[data-xen-header],[data-xen-events="live"],[data-xen-tabs],[data-xen-plus]'
  )).filter(visible).map(node => node.getBoundingClientRect());
  // Reuse the icon shapes and unread dots only for the standard five
  // destinations. Actual native buttons still own each hit area.
  const bar = document.querySelector('[data-xen-nav="shown"] [data-xen-tabs]');
  const links = Array.from(bar?.querySelectorAll("a,button,[role=link],[role=button]") || []).filter(visible);
  const footer = links.length === 5 && links[1].getAttribute("href") === "/explore" &&
    links[3].getAttribute("href") === "/notifications" && bar.getBoundingClientRect().height <= 120 ?
    crop(bar, bar) : null;
  function fullRow(article, until) {
    if (!header || innerWidth >= 512 || !document.documentElement.hasAttribute("data-xen-home")) return null;
    const r = article.getBoundingClientRect();
    // The post must fill a row. Its heading alone can be shorter when
    // the rest of the cached card comes from a tall video's still.
    if (r.left > 2 || r.right < innerWidth - 2 || r.height < 42) return null;
    if (until !== undefined) r.height = until - r.top;
    if (r.height < 2 ||
        fixed.some(box => box.top + 1 < r.bottom && box.bottom - 1 > r.top) ||
        article.querySelector('form,iframe')) return null;
    return crop(article, article, r);
  }
  const rows = [];
  let typography = null;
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
    if (text && !typography) {
      const style = getComputedStyle(body);
      const size = Math.round(parseFloat(style.fontSize)), line = Math.round(parseFloat(style.lineHeight));
      if (size >= 12 && size <= 36 && line >= size && line <= 56) typography = [size, line];
    }
    const photo = find('[data-testid="tweetPhoto"] img,a[href*="/photo/"] img,img[src*="pbs.twimg.com/media/"]');
    const tile = photo?.closest('[data-testid="tweetPhoto"],a[href*="/photo/"]');
    const scene = visible(photo) ? photo : photo?.naturalWidth && visible(tile) ? tile : null;
    const video = find("video");
    const player = find('[data-testid="videoPlayer"],[data-testid="videoComponent"]');
    const media = visible(video) || visible(player) ? "video" : scene ? "photo" : null;
    if (!text && !media) continue;
    const profile = 'a[href="/' + handle + '" i]';
    const nameNode = find('[data-testid="User-Name"] ' + profile + ',' + profile + '[dir="auto"],' + profile + ' [dir="auto"]');
    const name = plain(nameNode, 100).split("\n")[0].trim();
    const created = Date.parse(time?.getAttribute("datetime") || "");
    const published = created > 0 && created <= Date.now() ? Math.floor(created/1000) : null;
    const avatar = find('[data-testid="Tweet-User-Avatar"],[data-testid^="UserAvatar-Container-"],.x-avatar');
    // Reuse the photo slot for a still frame. A bare Play control or
    // loading surface is not an image. Never fetch a poster or video.
    let card = fullRow(article), frame = null, continuation = null;
    if (video?.readyState >= 2 && !video.error && !video.mediaKeys && visible(video)) {
      frame = crop(video, article);
      // A portrait video can extend beyond the bottom of Home. Preserve
      // the author and text exactly, then put the poster underneath at
      // its measured size. Don't bake the floating + or tabs into a post.
      if (!card) {
        const box = video.getBoundingClientRect();
        const top = article.getBoundingClientRect().top;
        const bottom = Math.min(innerHeight, ...fixed.filter(b => b.top > top + 1).map(b => b.top));
        const seen = Math.min(box.bottom, bottom) - box.top;
        if (box.width >= 112 && seen >= Math.min(140, box.height * .6) && box.height <= innerHeight * 1.5 &&
            (frame || crop(video, article, new DOMRect(box.left, box.top, box.width, seen)))) {
          const lead = fullRow(article, box.top);
          if (lead) {
            card = lead;
            continuation = [box.left, box.width, box.height].map(n => Math.max(0, Math.round(n)));
          }
        }
      }
    }
    if (frame || continuation) still(video, rows.length, 288);
    const picture = media === "photo" ? scene :
      !frame && !continuation && media === "video" ? player?.querySelector("img") : null;
    rows.push({post:{handle,id,name,text,media,published}, avatar:crop(avatar, article),
      photo:crop(picture, article), frame, card, continuation});
    if (rows.length === 12) break;
  }
  // Layouts without stable post links keep the older one-screen preview.
  return {tab, labels, sizes, typography, account, footer, rows, stills};
}
