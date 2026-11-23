// What a page region shows, as one string: the value a region compares to
// decide whether it has to be replaced at all. It reads a DOM node, but only
// through properties a test can stand in for, so `node --test` covers the
// rules that decide whether an open menu keeps its scroll position.

export function signature(node) {
  const parts = [];
  const walk = (item) => {
    if (!item || item.nodeType !== 1) return;
    parts.push(item.tagName, item.id || "", item.className || "");
    // `attributes` is a NamedNodeMap in a browser, so it is read as a list of
    // attribute nodes rather than as an object.
    for (const attribute of Array.from(item.attributes || [])) {
      parts.push(attribute.name + "=" + attribute.value);
    }
    for (const key of Object.keys(item.dataset || {}).sort()) {
      parts.push("d:" + key + "=" + item.dataset[key]);
    }
    if (item.title) parts.push("t=" + item.title);
    if (item.value !== undefined) parts.push("v=" + item.value);
    if (item.checked !== undefined) parts.push("c=" + String(item.checked));
    if (item.selected !== undefined) parts.push("s=" + String(item.selected));
    if (item.open !== undefined) parts.push("o=" + String(item.open));
    const children = item.children || [];
    // Only a leaf carries its own text: a parent reports its descendants'.
    if (!children.length) parts.push("x=" + (item.textContent === undefined ? "" : item.textContent));
    for (const child of children) walk(child);
  };
  walk(node);
  return parts.join("|");
}
