// What a configuration page URL asks the window to open, as data.
//
// A menu row names a plugin and one of its detail tabs; the app's own rows name
// a top-level tab and no plugin. Pure, so `node --test` can check both without
// a page.

/** The tabs the tab bar shows, in its order. */
export const TOP_TABS = ["plugins", "environments", "settings", "logs"];

/** The detail tabs of one plugin, in the order the page shows them. */
export const DETAIL_TABS = ["status", "output", "source", "info", "variables"];

/**
 * `{plugin, tab}` for a plugin's detail view, `{tab}` for a top-level tab, or
 * `null` when the URL asks for nothing (or for a tab that does not exist).
 */
export function deepLinkFrom(search) {
  const query = new URLSearchParams(search || "");
  const plugin = query.get("plugin");
  const tab = query.get("tab");
  if (plugin) {
    // `diagnostics` is the name a menu row and a URL use for a plugin's
    // diagnostics; the page calls that view `output`.
    const detail = tab === "diagnostics" ? "output" : tab || "output";
    return { plugin, tab: detail };
  }
  if (tab && TOP_TABS.includes(tab)) return { tab };
  return null;
}
