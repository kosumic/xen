// X owns sign-in and the account list. Invalidate the Home cache on a
// switch, add or sign-out action inside the current document.
function watchAccountChanges() {
  const key = Symbol.for("dev.kosumi.xen.previousFeed");
  if (window[key]) return;
  const previous = window[key] = new WeakSet();
  const switchLink = 'a[href="/account/switch"],a[href^="/account/switch?"],a[href^="/i/jf/onboarding/web"]';
  const logout = 'a[href="/logout"],a[href^="/logout?"],[data-testid="logout" i],[data-testid="AccountSwitcher_Logout_Button"]';
  const switcher = '[data-testid="accountSwitcher" i],[data-testid^="AccountSwitcher_"]';
  const choice = 'button,a,[role="button"],[role="menuitem"],[role="menuitemradio"]';
  document.addEventListener("click", e => {
    const target = e.target;
    if (!(target instanceof Element) || target.closest("form,article")) return;
    const menu = target.closest('[role="menu"],[data-slot="xds-menu-content"],[role="dialog"]');
    if (!target.closest(switchLink + "," + switcher + "," + logout) &&
        !(menu?.querySelector(switchLink) && target.closest(choice))) return;

    // A switch can replace Home in place, even at the same scroll position.
    // Don't save the old posts while the new timeline is being requested.
    for (const row of document.querySelectorAll('article')) previous.add(row);
    window.nsh?.postMessage("xen:account-change");
  }, true);
}
