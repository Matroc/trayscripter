const post = (m) => {
  location.href =
    "trayscripter://message/" + encodeURIComponent(JSON.stringify(m));
};
const root = document.getElementById("menu");
const MARGIN = 4,
  GAP = 0;
let hoverTimer = null;
const unmark = (panel) => {
  const row = panel.previousElementSibling;
  if (row && row.classList) row.classList.remove("open");
};
/* The surface and its shadow are drawn by a `.shade` behind each panel,
because a filter on the panel itself would become the containing block
of the submenu panels nested in it. A shade follows its panel's box. */
const shadeOf = (panel) => document.getElementById(panel.id + "-shade");
const syncShade = (panel) => {
  const shade = shadeOf(panel);
  if (!shade) return;
  if (panel.hidden) {
    shade.hidden = true;
    return;
  }
  shade.hidden = false;
  /* The shadow reaches ~4em; the surface sits that far inside the shade so the engine's filter region is never in the shadow's way. */
  const pad = 80,
    r = panel.getBoundingClientRect();
  shade.style.left = r.left - pad + "px";
  shade.style.top = r.top - pad + "px";
  shade.style.width = r.width + 2 * pad + "px";
  shade.style.height = r.height + 2 * pad + "px";
  const surface = shade.firstElementChild;
  if (surface) {
    surface.style.left = pad + "px";
    surface.style.top = pad + "px";
    surface.style.width = r.width + "px";
    surface.style.height = r.height + "px";
  }
};
const hide = (panel) => {
  if (!panel) return;
  panel.querySelectorAll(".panel").forEach((child) => {
    if (!child.hidden) hide(child);
  });
  panel.hidden = true;
  syncShade(panel);
  unmark(panel);
};
const closeBelow = (level) => {
  if (!level) return;
  level.querySelectorAll(":scope > .panel").forEach((child) => {
    if (!child.hidden) hide(child);
  });
};
const placeRoot = () => {
  const a = root.dataset.anchor;
  const x = parseFloat(root.dataset.x) || 0,
    y = parseFloat(root.dataset.y) || 0;
  // On a first open the page can run before the window has its size, and the
  // anchor clamp below would then pin the panel to the top-left corner: keep
  // asking for a moment instead of showing it there.
  if ((!a || !innerWidth || !innerHeight) && placeRoot.tries < 40) {
    placeRoot.tries = (placeRoot.tries || 0) + 1;
    setTimeout(placeRoot, 50);
    return;
  }
  if (!a) {
    root.style.left = "0px";
    root.style.top = "0px";
    syncShade(root);
    return;
  }
  let left, top;
  if (a === "tray") {
    const w = parseFloat(root.dataset.w) || 0,
      h = parseFloat(root.dataset.h) || 0;
    left = x + w / 2 - root.offsetWidth / 2;
    top =
      y + h + root.offsetHeight <= innerHeight - MARGIN
        ? y + h - GAP
        : y - root.offsetHeight + GAP;
  } else {
    left = x;
    top = y;
  }
  root.style.left =
    Math.max(MARGIN, Math.min(left, innerWidth - root.offsetWidth - MARGIN)) +
    "px";
  root.style.top =
    Math.max(MARGIN, Math.min(top, innerHeight - root.offsetHeight - MARGIN)) +
    "px";
  placeRoot.tries = 0;
  syncShade(root);
};
const placePanel = (row, panel) => {
  panel.hidden = false;
  panel.style.visibility = "hidden";
  panel.style.left = "0px";
  panel.style.top = "0px";
  syncShade(panel);
  const r = row.getBoundingClientRect();
  let left = r.right + GAP;
  if (left + panel.offsetWidth > innerWidth - MARGIN) {
    left = r.left - panel.offsetWidth - GAP;
  }
  const top = Math.max(
    MARGIN,
    Math.min(r.top, innerHeight - panel.offsetHeight - MARGIN),
  );
  panel.style.left =
    Math.max(MARGIN, Math.min(left, innerWidth - panel.offsetWidth - MARGIN)) +
    "px";
  panel.style.top = top + "px";
  panel.style.visibility = "";
  syncShade(panel);
};
const openAt = (row) => {
  if (row.classList.contains("disabled")) return;
  const panel = document.getElementById(row.dataset.panel);
  if (!panel) return;
  if (!panel.hidden) return;
  row.parentElement.querySelectorAll(":scope > .row.sub").forEach((sibling) => {
    if (sibling !== row) {
      const other = document.getElementById(sibling.dataset.panel);
      if (other) hide(other);
    }
  });
  placePanel(row, panel);
  row.classList.add("open");
};
/* A live update replaces the rows; an open submenu is part of what the
reader is looking at, so it is reopened after the replacement. */
window.trayscripterSetRows = (html) => {
  const open = [...document.querySelectorAll(".panel")]
    .filter((panel) => panel !== root && !panel.hidden)
    .map((panel) => panel.id);
  /* The rows are replaced wholesale, so the row that had the keyboard is remembered by its id and focused again afterwards: a refresh every few seconds must not throw the reader back to the first row. */
  const focused =
    document.activeElement && document.activeElement.closest
      ? document.activeElement.closest(".row")
      : null;
  const key = focused ? focused.dataset.id || focused.dataset.panel || "" : "";
  root.innerHTML = html;
  open.forEach((id) => {
    const panel = document.getElementById(id);
    const row = panel && panel.previousElementSibling;
    if (panel && row) {
      placePanel(row, panel);
      row.classList.add("open");
    }
  });
  if (key) {
    const back =
      root.querySelector('[data-id="' + key + '"]') ||
      root.querySelector('[data-panel="' + key + '"]');
    if (back) {
      back.tabIndex = 0;
      back.focus({ preventScroll: true });
    }
  }
  placeRoot();
};
const toggleFold = (row) => {
  const block = document.getElementById(row.dataset.fold);
  if (!block) return;
  block.hidden = !block.hidden;
  row.classList.toggle("open", !block.hidden);
  syncShade(root);
};
/* Option-held rows: the alternate row replaces the one above it. */
const optionMode = (on) => {
  document.body.classList.toggle("option", on);
  root.querySelectorAll(".row.alt").forEach((alt) => {
    const previous = alt.previousElementSibling;
    if (previous && previous.classList && previous.classList.contains("row"))
      previous.hidden = on;
  });
  syncShade(root);
};
document.addEventListener("keydown", (e) => {
  if (e.key === "Alt") {
    e.preventDefault();
    optionMode(true);
  }
});
document.addEventListener("keyup", (e) => {
  if (e.key === "Alt") optionMode(false);
});
window.addEventListener("blur", () => optionMode(false));
/* Keyboard navigation. Focus moves between the rows a panel can reach,
and the row holding focus is the one Enter activates: the tab order
never enters a panel, so the arrows are the only way in. */
const NAV_KEYS = [
  "ArrowDown",
  "ArrowUp",
  "Home",
  "End",
  "ArrowRight",
  "ArrowLeft",
  "Enter",
  " ",
  "Escape",
  "Tab",
];
document.body.classList.add("kbd");
const focusRow = (row) => {
  if (!row) return;
  root.querySelectorAll('.row[tabindex="0"]').forEach((other) => {
    if (other !== row) other.tabIndex = -1;
  });
  row.tabIndex = 0;
  row.focus({ preventScroll: true });
};
const focusedRow = () =>
  document.activeElement && document.activeElement.closest
    ? document.activeElement.closest(".row")
    : null;
const panelOf = (row) => (row ? row.parentElement : null);
const openFor = (row) => {
  if (row.classList.contains("fold")) {
    toggleFold(row);
    return;
  }
  if (row.dataset.panel && !row.classList.contains("disabled")) openAt(row);
};
/* The panel a row opens is its next sibling. */
const panelBelongingTo = (row) => {
  const next = row ? row.nextElementSibling : null;
  return next &&
    next.classList &&
    (next.classList.contains("panel") || next.classList.contains("folded"))
    ? next
    : null;
};
document.addEventListener("keydown", (e) => {
  if (!NAV_KEYS.includes(e.key)) return;
  document.body.classList.add("kbd");
  if (e.key === "Escape" || e.key === "Tab") {
    e.preventDefault();
    post({ close: true });
    return;
  }
  const current = focusedRow();
  const panel = (current && panelOf(current)) || root;
  if (e.key === "ArrowDown") {
    e.preventDefault();
    focusRow(nextRow(panel, current, 1));
    return;
  }
  if (e.key === "ArrowUp") {
    e.preventDefault();
    focusRow(nextRow(panel, current, -1));
    return;
  }
  if (e.key === "Home") {
    e.preventDefault();
    focusRow(firstRow(panel));
    return;
  }
  if (e.key === "End") {
    e.preventDefault();
    focusRow(lastRow(panel));
    return;
  }
  if (e.key === "ArrowRight") {
    e.preventDefault();
    if (!current) return;
    openFor(current);
    const opened = panelBelongingTo(current);
    if (opened) setTimeout(() => focusRow(firstRow(opened)), 0);
    return;
  }
  if (e.key === "ArrowLeft") {
    e.preventDefault();
    if (panel !== root) {
      hide(panel);
      const owner = parentRow(panel);
      focusRow(owner);
    }
    return;
  }
  if (e.key === "Enter" || e.key === " ") {
    e.preventDefault();
    if (!current) return;
    if (current.dataset.panel || current.classList.contains("fold")) {
      openFor(current);
      return;
    }
    if (current.classList.contains("sub")) {
      openAt(current);
      return;
    }
    if (current.dataset.id) {
      post({ activate: current.getAttribute("data-id") });
      return;
    }
    current.click();
  }
});
/* The pointer highlights a row through CSS only: it never takes the keyboard's place. A repaint fires a synthetic `mouseover` for whatever now sits under the pointer, so following it would pull the cursor back to the mouse after every refresh while the reader navigates. */
focusRow(firstRow(root));
placeRoot();
/* Layout can still settle after the script runs (a surface gets its size, fonts finish loading): place again rather than showing an unplaced panel. */
[0, 50, 150, 400, 900].forEach((t) => setTimeout(() => placeRoot(), t));
/* A repaint replaces the rows, and the engine then fires a synthetic `mouseover` for whatever now sits under a pointer that has not moved. Acting on it closed the submenu the reader had opened and dropped the keyboard's row. Only a pointer that actually moved counts: a real move always carries new coordinates. */
let pointerMoved = false;
document.addEventListener(
  "mousemove",
  () => {
    pointerMoved = true;
    document.body.classList.remove("kbd");
  },
  true,
);
document.addEventListener("mouseover", (e) => {
  if (!pointerMoved) return;
  pointerMoved = false;
  clearTimeout(hoverTimer);
  const row = e.target.closest(".row");
  if (!row || !row.closest(".panel")) return;
  if (row.dataset.panel) {
    if (row.classList.contains("disabled")) return;
    hoverTimer = setTimeout(() => openAt(row), 150);
    return;
  }
  closeBelow(row.parentElement);
});
document.documentElement.addEventListener("mouseleave", () => {
  clearTimeout(hoverTimer);
  closeBelow(root);
});
document.addEventListener("click", (e) => {
  clearTimeout(hoverTimer);
  document.body.classList.remove("kbd");
  const folded = e.target.closest(".row.fold");
  if (folded) {
    toggleFold(folded);
    return;
  }
  const sub = e.target.closest(".row.sub");
  if (sub) {
    openAt(sub);
    return;
  }
  const row = e.target.closest("[data-id]");
  if (row) {
    post({ activate: row.getAttribute("data-id") });
    return;
  }
  if (!e.target.closest(".panel")) post({ close: true });
});
/* A row that carries `key=` answers that chord while the menu is open; the
native renderer hands it to the toolkit, the page matches it itself. */
const chordOf = (e) => {
  const parts = [];
  if (e.shiftKey) parts.push("shift");
  if (e.ctrlKey) parts.push("ctrl");
  if (e.altKey) parts.push("alt");
  if (e.metaKey) parts.push("cmd");
  const named = {
    " ": "space",
    enter: "return",
    tab: "tab",
    backspace: "backspace",
    delete: "delete",
    home: "home",
    end: "end",
    pageup: "pageup",
    pagedown: "pagedown",
    arrowup: "up",
    arrowdown: "down",
    arrowleft: "left",
    arrowright: "right",
  };
  const key = named[(e.key || "").toLowerCase()] || (e.key || "").toLowerCase();
  if (
    key.length > 1 &&
    !/^f[0-9]{1,2}$/.test(key) &&
    !Object.values(named).includes(key)
  )
    return null;
  parts.push(key);
  return parts.join("+");
};
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    post({ close: true });
    return;
  }
  const chord = chordOf(e);
  if (!chord) return;
  const row = root.querySelector('[data-key="' + chord + '"]');
  if (row && row.dataset.id) {
    e.preventDefault();
    post({ activate: row.dataset.id });
  }
});
document.addEventListener("contextmenu", (e) => e.preventDefault());
/* A surface can change size after the page loads (a window going fullscreen, a panel moving): place the menu again when it does. */
document.addEventListener("resize", () => placeRoot());
