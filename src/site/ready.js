// One fixed message is enough. The page keeps all account and post data.
(() => {
  if (window !== window.top || location.origin !== "https://x.com" || !document.body) return;
  const visible = node => node.getClientRects().length > 0 && getComputedStyle(node).visibility === "visible";
  for (const ui of document.querySelectorAll(
    'article, [role="tab"], nav a, input:not([type="hidden"]), textarea, [role="dialog"], [role="alertdialog"], [role="alert"], [aria-modal="true"]'
  )) {
    if (visible(ui)) return window.nsh.postMessage("xen:ready");
  }
  // A single close button can appear before the sign-in choices load.
  let count = 0;
  for (const button of document.querySelectorAll('button,[role="button"]')) {
    if (visible(button) && ++count === 2) return window.nsh.postMessage("xen:ready");
  }
})();
