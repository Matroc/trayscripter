// The rich menu's keyboard navigation: pure functions over rows and panels.
// The page inlines the same file, so what passes here is what runs there.

import { firstRow, lastRow, nextRow, parentRow, reachable } from "../../assets/menu/nav.mjs";
import { test } from "node:test";
import assert from "node:assert/strict";

const row = (label, { hidden = false, disabled = false } = {}) => ({
  label,
  hidden,
  classList: { contains: (name) => name === "disabled" && disabled },
});
const panel = (rows) => ({
  querySelectorAll: (selector) => (selector === ":scope > .row" ? rows : []),
});

test("only visible, enabled rows are reachable", () => {
  const rows = [row("a"), row("b", { hidden: true }), row("c", { disabled: true }), row("d")];
  assert.deepEqual(reachable(rows).map((entry) => entry.label), ["a", "d"]);
});

test("a row the layout does not render cannot take focus", () => {
  // An alternate row (`alternate=true`) is not `hidden`; the CSS hides it
  // until Option is held. Focus lands on it only when it is laid out.
  const hiddenByCss = { ...row("alt"), getClientRects: () => [] };
  const laidOut = { ...row("plain"), getClientRects: () => [{ width: 10 }] };
  assert.deepEqual(
    reachable([row("a"), hiddenByCss, laidOut]).map((entry) => entry.label),
    ["a", "plain"],
  );
});

test("first and last skip past what cannot be focused", () => {
  const rows = [row("skip", { disabled: true }), row("a"), row("b"), row("off", { hidden: true })];
  const menu = panel(rows);
  assert.equal(firstRow(menu).label, "a");
  assert.equal(lastRow(menu).label, "b");
  assert.equal(firstRow(panel([])), null);
});

test("the arrows move and wrap", () => {
  const menu = panel([row("a"), row("b"), row("c")]);
  const [a, b, c] = [menu.querySelectorAll(":scope > .row")[0],
    menu.querySelectorAll(":scope > .row")[1], menu.querySelectorAll(":scope > .row")[2]];
  assert.equal(nextRow(menu, a, 1), b);
  assert.equal(nextRow(menu, b, 1), c);
  assert.equal(nextRow(menu, c, 1), a, "down past the end comes back to the top");
  assert.equal(nextRow(menu, a, -1), c, "up past the top comes back to the bottom");
  assert.equal(nextRow(menu, b, -1), a);
});

test("no focus yet means the first or last row", () => {
  const menu = panel([row("a"), row("b")]);
  assert.equal(nextRow(menu, null, 1).label, "a");
  assert.equal(nextRow(menu, null, -1).label, "b");
  assert.equal(nextRow(panel([]), null, 1), null);
});

test("a panel's parent row is its previous sibling", () => {
  const owner = row("Group");
  owner.classList.contains = (name) => name === "row";
  const nested = { previousElementSibling: owner };
  assert.equal(parentRow(nested), owner);
  assert.equal(parentRow({ previousElementSibling: null }), null);
  assert.equal(parentRow(null), null);
});
