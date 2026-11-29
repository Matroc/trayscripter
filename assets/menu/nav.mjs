// Keyboard navigation for the rich menu.
//
// The functions are pure: a list of rows, a current row, a step. The page keeps
// the focus itself (`focus({preventScroll:true})` and the `tabindex` swap), and
// `tests/page/nav.test.mjs` checks the arithmetic without a browser.
//
// The page inlines this file (minus the `export ` keywords) into the menu
// document, so a function added here is available there with the same body.

/**
 * Whether a row is on screen.
 *
 * `hidden` covers the attribute; the alternate rows (`alternate=true`) are
 * hidden by the `alt` class until Option is held, and a row the CSS does not
 * render cannot take focus — asking for it silently leaves the focus where it
 * was, which is how the list stopped at the first alternate row. The layout
 * query answers both; a test stands in for it with a plain object.
 */
function shown(row) {
  if (!row) return false;
  if (typeof row.getClientRects === "function") {
    return row.getClientRects().length > 0;
  }
  return !row.hidden;
}

/** The rows a panel draws itself, which are the ones the keyboard walks. */
const rowsOf = (panel) => panel.querySelectorAll(":scope > .row");

/** The rows of one panel that the keyboard may reach, in drawing order. */
export function reachable(rows) {
  return Array.from(rows || []).filter((row) => {
    if (!shown(row)) return false;
    if (row.classList && row.classList.contains("disabled")) return false;
    return true;
  });
}

/** The first reachable row of a panel, or null. */
export function firstRow(panel) {
  if (!panel || !panel.querySelectorAll) return null;
  const rows = reachable(rowsOf(panel));
  return rows.length ? rows[0] : null;
}

/** The last reachable row of a panel, or null. */
export function lastRow(panel) {
  if (!panel || !panel.querySelectorAll) return null;
  const rows = reachable(rowsOf(panel));
  return rows.length ? rows[rows.length - 1] : null;
}

/**
 * The row `step` places from `current`, wrapping at the ends.
 *
 * `current` may be null, which answers the first (or last) row: that is what
 * opening a panel and pressing the arrow key twice in a row both need.
 */
export function nextRow(panel, current, step) {
  const rows = panel && panel.querySelectorAll ? reachable(rowsOf(panel)) : [];
  if (!rows.length) return null;
  const at = rows.indexOf(current);
  if (at < 0) return step < 0 ? rows[rows.length - 1] : rows[0];
  const moved = (at + step) % rows.length;
  return rows[moved < 0 ? moved + rows.length : moved];
}

/**
 * The row that owns `panel`: a submenu's row is the panel's previous sibling,
 * which is the one that opened it.
 */
export function parentRow(panel) {
  if (!panel || !panel.previousElementSibling) return null;
  const row = panel.previousElementSibling;
  return row.classList && row.classList.contains("row") ? row : null;
}
