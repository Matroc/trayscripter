// The X11 repaint workaround, appended to the menu page only where it is
// needed: a window under a compositor is shown from the rectangles the engine
// damaged, so a hover that repaints two rows hides every row it did not touch.

let hoveredRow = null;
const damageViewport = () => {
  let d = document.getElementById("trayscripter-repaint");
  if (!d) {
    d = document.createElement("div");
    d.id = "trayscripter-repaint";
    d.style.cssText =
      "position:fixed;left:0;top:0;width:100%;height:100%;pointer-events:none;opacity:0.001";
    document.body.appendChild(d);
  }
  d.style.opacity = d.style.opacity === "0.002" ? "0.001" : "0.002";
};
window.trayscripterDamage = damageViewport;

/* A pointer warp can skip a row so fast that only the last position is
   delivered; scheduling the damage on the next frame coalesces a burst of
   moves into one full repaint instead of one per event. */
let pendingDamage = false;
const damageSoon = () => {
  if (pendingDamage) return;
  pendingDamage = true;
  requestAnimationFrame(() => {
    pendingDamage = false;
    damageViewport();
  });
};

document.addEventListener(
  "mouseover",
  (e) => {
    const row = e.target.closest(".row");
    if (row === hoveredRow) return;
    hoveredRow = row;
    damageSoon();
  },
  true,
);
document.addEventListener(
  "mousemove",
  (e) => {
    if (e.target.closest(".panel")) damageSoon();
  },
  true,
);
document.addEventListener(
  "mouseleave",
  (e) => {
    if (e.target.closest(".row")) {
      hoveredRow = null;
      damageSoon();
    }
  },
  true,
);
