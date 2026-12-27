// Runs in the top-level Home document only. No network calls, credentials,
// hidden application state or form values. Only explicit user gestures may
// change tabs or advance the page.
(action => {
  if (window.top !== window || location.origin !== "https://x.com" ||
      !/^\/home\/?$/.test(location.pathname)) return {state: "blocked"};

  function visible(node) {
    return !!node && !!node.getClientRects().length &&
      !node.closest('[hidden],[inert],[aria-hidden="true"]') &&
      getComputedStyle(node).visibility === "visible";
  }
  // Keep text within the display budget without splitting a surrogate pair.
  const limit = (value, size) => value.slice(0, size).replace(/[\uD800-\uDBFF]$/, "");
  const prompt = '[role="dialog"],[role="alertdialog"],[aria-modal="true"],' +
    'input[type="password"],input[autocomplete="one-time-code"],' +
    '[data-testid="LoginForm_Login_Button"],[data-testid="sheetDialog"],' +
    'iframe[title*="challenge" i],iframe[title*="captcha" i]';
  if (Array.from(document.querySelectorAll(prompt)).some(visible)) return {state: "blocked"};

  const main = document.querySelector('main, [role="main"]');
  if (!visible(main)) return {state: "waiting"};
  const tabs = Array.from(main.querySelectorAll('[role="tablist"] [role="tab"]'))
    .filter(t => visible(t) && !t.closest('article,form,[role="dialog"]'));
  const findTab = label => tabs.find(t => t.innerText.trim().toLowerCase() === label);
  const recommended = findTab("for you"), following = findTab("following");
  let tab = null;
  if (recommended && following && recommended.closest('[role="tablist"]') === following.closest('[role="tablist"]')) {
    if (recommended.getAttribute("aria-selected") === "true") tab = "forYou";
    if (following.getAttribute("aria-selected") === "true") tab = "following";
  }

  const articles = 'article[data-testid="tweet"],article[role="article"]';
  if (action === "guard") {
    return {state: main.querySelector(articles) ? "ready" : "waiting", tab};
  }
  if (action === "forYou" || action === "following") {
    const target = action === "forYou" ? recommended : following;
    if (!tab || !target || target.matches('[disabled],[aria-disabled="true"]')) return {state:"blocked"};
    const link = target.closest("a");
    if (link && (link.origin !== location.origin || !/^\/home\/?$/.test(link.pathname))) return {state:"blocked"};
    if (tab !== action) target.click();
    return {state:"changing"};
  }

  // Use the same bounded window for preview and advance. Some pages
  // retain earlier articles in the document after scrolling.
  const items = Array.from(main.querySelectorAll(articles))
    .filter(article => visible(article) && !article.parentElement.closest("article") &&
      article.getBoundingClientRect().bottom > 0).slice(0, 32);
  if (action === "more") {
    // Mirror only the reader's scroll. X owns pagination, loading and errors.
    if (items.length) items[items.length - 1].scrollIntoView({block:"start", behavior:"instant"});
    return {state:"changing"};
  }
  if (!items.length) return {state:"waiting", tab};
  const rows = [];
  for (const article of items) {
    const marker = '[data-testid="promotedIndicator"],[data-testid="promotedTweet"],[data-testid="paidPartnership"]';
    if (article.closest(marker) || article.querySelector(marker)) continue;
    const time = article.querySelector('a[href*="/status/"] time');
    const link = time?.closest("a");
    if (!link || link.origin !== location.origin || !visible(time)) continue;
    const author = article.querySelector('[data-testid="User-Name"]') || time.closest('[dir="ltr"]')?.parentElement;
    const content = article.querySelector('[data-testid="tweetText"]');
    const text = visible(content) ? limit(content.innerText, 2000) : "";
    const avatar = article.querySelector('[data-testid^="UserAvatar-Container"] img');
    const photos = Array.from(article.querySelectorAll('[data-testid="tweetPhoto"] img'))
      .filter(visible).slice(0, 4).map(image => ({
        url: limit(image.currentSrc || image.src, 512),
        alt: image.alt === "Image" ? "" : limit(image.alt, 240),
        ratio: image.naturalHeight ? image.naturalWidth / image.naturalHeight : null,
      }));
    const visibleText = node => visible(node) ? node.innerText?.trim() || "" : "";
    const metric = selector => limit(visibleText(article.querySelector(selector)), 12);
    const context = visibleText(article.querySelector('[data-testid="socialContext"]'));
    rows.push({
      path: link.pathname.slice(0, 80),
      name: limit(visibleText(author?.querySelector("a")).split("\n")[0], 100),
      avatar: visible(avatar) ? limit(avatar.currentSrc || avatar.src, 512) : "",
      verified: !!author?.querySelector('[data-testid="icon-verified"]'),
      date: time.dateTime.slice(0, 40),
      text,
      photos,
      repost: context.match(/^(.{1,100}) reposted$/i)?.[1] || "",
      replies: metric('[data-testid="reply"]'),
      reposts: metric('[data-testid="retweet"],[data-testid="unretweet"]'),
      likes: metric('[data-testid="like"],[data-testid="unlike"]'),
      views: metric('a[href$="/analytics"]'),
      liked: !!article.querySelector('[data-testid="unlike"]'),
      reposted: !!article.querySelector('[data-testid="unretweet"]'),
      saved: !!article.querySelector('[data-testid="removeBookmark"]')
    });
  }
  return {state:rows.length ? "ready" : "waiting", tab, rows};
})
