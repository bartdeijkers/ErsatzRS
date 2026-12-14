// Pointer capture stays on the grid while Leptos replaces the current page.
// The Rust island computes the preview and commits the same row boundary on drop.
let drag;

function send(grid, command) {
  const field = grid.querySelector("[data-jb-command]");
  field.value = command;
  field.dispatchEvent(new Event("input", { bubbles: true }));
}

function zone(d, direction) {
  const button = d.grid.querySelector("[data-jb-" + direction + "]");
  const el = document.createElement("div");
  el.className = "jb-turn";
  el.textContent = button.textContent;
  el.setAttribute("aria-hidden", "true");
  d.grid.append(el);
  return { button, direction, el };
}

function boundary(d) {
  const { grid, x, y } = d;
  if (d.wait || d.hover) return null;
  const row = document.elementFromPoint(x, y)?.closest("[data-jb-key]");
  if (!row || !grid.contains(row)) return null;
  const r = row.getBoundingClientRect();
  const after = y >= r.top + r.height / 2;
  const top = after ? r.bottom : r.top;
  const footer = grid.querySelector(".jb-footer");
  if (top < grid.querySelector(".jb-selection").getBoundingClientRect().bottom ||
      top > (footer.hidden ? innerHeight : footer.getBoundingClientRect().top)) return null;
  return { top, r, value: [d.key, row.dataset.jbKey, after ? "after" : "before"].join(" ") };
}

function turn(d, bounds, limit, header) {
  let hover = null;
  for (const z of d.zones) {
    const top = z.direction === "prev" ? bounds.top - 51 : bounds.bottom + 5;
    z.el.hidden = z.button.disabled || top < header || top + 44 > limit;
    Object.assign(z.el.style, { left: bounds.left + "px", width: bounds.width + "px", top: top + "px" });
    if (!z.el.hidden && d.y >= top && d.y <= top + 44 && d.x >= bounds.left && d.x <= bounds.right) hover = z;
    z.el.classList.toggle("over", hover === z);
  }
  if (hover !== d.hover) {
    d.hover = hover;
    d.since = performance.now();
  }
  if (!hover || performance.now() - d.since < 600) return;
  send(d.grid, "page " + hover.direction);
  d.turns += hover.direction === "prev" ? -1 : 1;
  d.wait = { x: d.x, y: d.y };
  d.hover = d.preview = null;
  d.zones.forEach(z => { z.el.hidden = true; });
  requestAnimationFrame(() => {
    if (drag !== d) return;
    const rows = d.grid.querySelector("tbody");
    const back = hover.direction === "prev";
    (back ? rows.lastElementChild : rows.firstElementChild)?.scrollIntoView({block: back ? "end" : "start"});
  });
}

function track() {
  const d = drag;
  if (!d) return;
  const {grid, line, ghost, x, y} = d;
  if (!grid.isConnected) return stop(false);
  if (!d.wait) {
    const body = grid.querySelector("tbody");
    const scroll = d.scroll;
    const viewport = scroll.getBoundingClientRect();
    const header = Math.max(0, viewport.top) + grid.querySelector(".jb-selection").offsetHeight;
    const limit = Math.min(innerHeight, viewport.bottom) - grid.querySelector(".jb-footer").offsetHeight;
    const bounds = body.getBoundingClientRect();
    const top = header + (d.zones[0].button.disabled ? 5 : 54);
    const bottom = limit - (d.zones[1].button.disabled ? 5 : 51);
    if (y < top + 24 && bounds.top < top) scroll.scrollBy(0, Math.max(-12, Math.floor(bounds.top - top)));
    if (y > bottom - 24 && bounds.bottom > bottom) scroll.scrollBy(0, Math.min(12, Math.ceil(bounds.bottom - bottom)));
    turn(d, body.getBoundingClientRect(), limit, header);
  }
  const gap = boundary(d);
  if (gap && d.preview !== gap.value) {
    d.preview = gap.value;
    send(grid, "preview " + gap.value);
  }
  ghost.hidden = !gap || !ghost.textContent.trim();
  line.hidden = ghost.hidden;
  if (gap) {
    Object.assign(line.style, {top: gap.top + "px", left: gap.r.left + 5 + "px", width: gap.r.width - 10 + "px"});
    const above = Math.min(y, gap.top) - ghost.offsetHeight - 14;
    ghost.style.top = (above > 0 ? above : Math.max(y, gap.top) + 14) + "px";
    ghost.style.left = Math.max(4, Math.min(x - 15, innerWidth - ghost.offsetWidth - 5)) + "px";
  }
  d.frame = requestAnimationFrame(track);
}

function stop(drop) {
  if (!drag) return;
  const d = drag;
  drag = null;
  if (!d.active) return;
  const gap = drop && boundary(d);
  cancelAnimationFrame(d.frame);
  d.zones.forEach(z => z.el.remove());
  d.ghost.hidden = d.line.hidden = true;
  d.grid.classList.remove("jb-dragging");
  if (d.grid.hasPointerCapture(d.id)) d.grid.releasePointerCapture(d.id);
  if (gap) {
    send(d.grid, "drop " + gap.value);
  } else if (d.grid.isConnected) {
    for (let i = 0; i < Math.abs(d.turns); i++) {
      send(d.grid, d.turns > 0 ? "page prev" : "page next");
    }
    requestAnimationFrame(() => { d.scroll.scrollTop = d.initialScroll; });
  }
}

if (document.querySelector(".jb-grid")) {
  document.addEventListener("pointerdown", e => {
    const handle = e.target.closest(".jb-handle");
    if (!handle || !e.isPrimary || e.button !== 0 || drag) return;
    const grid = handle.closest(".jb-grid");
    const scroll = grid.closest("main") || document.scrollingElement;
    drag = { grid, scroll, initialScroll:scroll.scrollTop, turns:0,
      id:e.pointerId, key:handle.closest("tr").dataset.jbKey, x:e.clientX, y:e.clientY,
      ghost:grid.querySelector(".jb-ghost"), line:grid.querySelector(".jb-line") };
  });
  document.addEventListener("pointermove", e => {
    const d = drag;
    if (!d || d.id !== e.pointerId) return;
    if (!d.active) {
      if (Math.hypot(e.clientX - d.x, e.clientY - d.y) < 5) return;
      d.active = true;
      d.grid.setPointerCapture(d.id);
      d.grid.classList.add("jb-dragging");
      d.zones = [zone(d, "prev"), zone(d, "next")];
      d.frame = requestAnimationFrame(track);
    }
    d.x = e.clientX;
    d.y = e.clientY;
    if (d.wait && Math.hypot(d.x - d.wait.x, d.y - d.wait.y) > 5) d.wait = null;
  });
  document.addEventListener("pointerup", e => {
    if (drag?.id !== e.pointerId) return;
    drag.x = e.clientX;
    drag.y = e.clientY;
    stop(true);
  });
  document.addEventListener("pointercancel", e => { if (drag?.id === e.pointerId) stop(false); });
  document.addEventListener("lostpointercapture", e => {
    if (drag?.id === e.pointerId && e.target === drag.grid) stop(false);
  });
  window.addEventListener("blur", () => stop(false));
  document.addEventListener("keydown", e => {
    if (e.key === "Escape") stop(false);
  });
  document.addEventListener("click", e => {
    const menu = document.querySelector(".jb-menu[open]");
    if (menu && !e.target.closest(".jb-menu summary")) menu.open = false;
    const row = e.target.closest("[data-jb-key]");
    if (row && !e.target.closest("button,a,input,.jb-number")) row.querySelector(".jb-pick").click();
  });

  window.addEventListener("beforeunload", e => {
    if (document.querySelector('.jb-grid[data-dirty="true"]:not([data-saving])')) {
      e.preventDefault();
      e.returnValue = true;
    }
  });
  document.addEventListener("submit", e => {
    const grid = e.target.closest(".jb-grid");
    if (grid) {
      grid.dataset.saving = "true";
      setTimeout(() => delete grid.dataset.saving, 1500);
    }
  });
}
