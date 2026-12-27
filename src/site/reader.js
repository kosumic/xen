// A single user-requested snapshot of rendered Home articles. No requests,
// scrolling, form interaction, storage, application state or message handlers.
(() => {
  if (window.top !== window || location.origin !== "https://x.com" ||
      !/^\/home\/?$/.test(location.pathname) ||
      document.querySelector('[role="dialog"],[aria-modal="true"],input[type="password"]')) return [];

  const rows = [];
  for (const article of document.querySelectorAll('main article[data-testid="tweet"]')) {
    if (rows.length === 32) break;
    if (!article.getClientRects().length ||
        article.closest('[hidden],[inert],[aria-hidden="true"]') ||
        getComputedStyle(article).visibility !== "visible") continue;
    const author = article.querySelector('[data-testid="User-Name"]');
    const time = author?.querySelector("time");
    const link = time?.closest("a");
    if (!link || link.origin !== location.origin) continue;
    const text = article.querySelector('[data-testid="tweetText"]');
    const avatar = article.querySelector('[data-testid^="UserAvatar-Container"] img');
    const photos = Array.from(article.querySelectorAll('[data-testid="tweetPhoto"] img'))
      .slice(0, 4).map(image => image.currentSrc || image.src);
    const metric = selector => article.querySelector(selector)?.innerText?.trim().slice(0, 12) || "";
    rows.push({
      path: link.pathname.slice(0, 80),
      name: author.querySelector("a")?.innerText?.trim().split("\n")[0].slice(0, 100) || "",
      avatar: (avatar?.currentSrc || avatar?.src || "").slice(0, 512),
      verified: !!author.querySelector('[data-testid="icon-verified"]'),
      date: time.dateTime.slice(0, 40),
      text: text?.innerText?.slice(0, 10000) || "",
      photos: photos.map(url => url.slice(0, 512)),
      replies: metric('[data-testid="reply"]'),
      reposts: metric('[data-testid="retweet"],[data-testid="unretweet"]'),
      likes: metric('[data-testid="like"],[data-testid="unlike"]')
    });
  }
  return rows;
})()
