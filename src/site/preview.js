// Only acknowledge a settled, ordinary Home timeline. No page content,
// form values, URLs or account identifiers leave the document.
(() => {
  // Android checks window focus at draw time. document.hasFocus() can be
  // false until the first tap even on an active, visible WebView.
  if (window.top !== window || location.href !== "https://x.com/home" ||
      document.visibilityState !== "visible" || document.fullscreenElement) return;
  const visible = node => {
    const rect = node.getBoundingClientRect();
    return rect.width > 0 && rect.height > 0 && rect.bottom > 0 && rect.top < innerHeight &&
      rect.right > 0 && rect.left < innerWidth && getComputedStyle(node).visibility === "visible";
  };
  const any = selector => Array.from(document.querySelectorAll(selector)).some(visible);
  if (any([
    'input:not([type="hidden"])', 'textarea', 'select', 'form', '[contenteditable="true"]',
    'iframe', 'dialog', '[role="dialog"]', '[role="alertdialog"]', '[role="menu"]',
    '[aria-modal="true"]', '[data-testid="sheetDialog"]', '[data-testid="Drawer-Header"]',
    '[data-testid="toast"]', '[data-testid="DMDrawer"]', '[data-testid="accountSwitcher"]'
  ].join(","))) return;
  if (!document.querySelector('a[href="/home"],[role="tab"]') ||
      !any('article[data-testid="tweet"]')) return;
  window.nsh.postMessage("xen:preview:__TICKET__");
})();
