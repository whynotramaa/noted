import { iconSvg } from "./icons.js";
import { bump, burst, confetti, flip } from "./motion.js";

const on = (root, type, selector, handler) =>
  root.addEventListener(type, (e) => {
    const target = e.target.closest?.(selector);
    if (target && root.contains(target)) handler(e, target);
  });

function syncTabs(group) {
  const active = group.querySelector('[aria-selected="true"]');
  let indicator = group.querySelector(".n-tabs__indicator");
  if (!indicator) {
    indicator = document.createElement("span");
    indicator.className = "n-tabs__indicator";
    group.prepend(indicator);
  }
  if (!active) return;
  indicator.style.setProperty("--x", `${active.offsetLeft}px`);
  indicator.style.setProperty("--w", `${active.offsetWidth}px`);
}

function selectTab(tab) {
  const group = tab.closest(".n-tabs");
  for (const t of group.querySelectorAll(".n-tabs__tab")) t.setAttribute("aria-selected", String(t === tab));
  syncTabs(group);
  group.dispatchEvent(new CustomEvent("n-change", { detail: { value: tab.dataset.value ?? tab.textContent.trim() }, bubbles: true }));
}

function syncNav(nav) {
  const current = nav.querySelector('[aria-current="page"]');
  let indicator = nav.querySelector(".n-nav__indicator");
  if (!indicator) {
    indicator = document.createElement("span");
    indicator.className = "n-nav__indicator";
    nav.prepend(indicator);
  }
  indicator.style.opacity = current ? "1" : "0";
  if (current) indicator.style.setProperty("--y", `${current.offsetTop}px`);
}

let openMenu = null;
function closeMenu() {
  if (!openMenu) return;
  openMenu.menu.dataset.state = "closed";
  openMenu.trigger.setAttribute("aria-expanded", "false");
  openMenu = null;
}
function toggleMenu(trigger) {
  const menu = document.getElementById(trigger.dataset.nMenu);
  if (!menu) return;
  if (openMenu?.menu === menu) return closeMenu();
  closeMenu();
  [...menu.querySelectorAll(".n-menu__item")].forEach((item, i) => item.style.setProperty("--i", i));
  menu.dataset.state = "open";
  trigger.setAttribute("aria-expanded", "true");
  openMenu = { menu, trigger };
  menu.querySelector(".n-menu__item")?.focus({ preventScroll: true });
}

let toaster;
export function toast({ title, description = "", icon = "check-circle", tone = "success", duration = 4000, celebrate = false } = {}) {
  if (!toaster) {
    toaster = document.createElement("section");
    toaster.className = "n-toaster";
    toaster.setAttribute("aria-live", "polite");
    toaster.setAttribute("aria-label", "Notifications");
    document.body.append(toaster);
  }
  const el = document.createElement("div");
  el.className = "n-toast";
  el.setAttribute("role", "status");
  el.style.setProperty("--toast-duration", `${duration}ms`);
  el.innerHTML = `
    <span class="n-icon" data-size="lg" data-tone="${tone}">${iconSvg(icon, { variant: "duotone" })}</span>
    <div><div class="n-toast__title"></div><div class="n-toast__desc"></div></div>
    <button class="n-btn n-btn--ghost n-btn--icon n-btn--sm" aria-label="Dismiss"><span class="n-icon" data-size="sm">${iconSvg("close", { variant: "normal" })}</span></button>
    <span class="n-toast__timer"></span>`;
  el.querySelector(".n-toast__title").textContent = title;
  el.querySelector(".n-toast__desc").textContent = description;
  toaster.append(el);
  restack();
  const dismiss = () => {
    if (el.dataset.leaving !== undefined) return;
    el.dataset.leaving = "";
    setTimeout(() => {
      el.remove();
      restack();
    }, 300);
  };
  el.querySelector("button").addEventListener("click", dismiss);
  el.querySelector(".n-toast__timer").addEventListener("animationend", dismiss);
  swipeToDismiss(el, dismiss);
  if (celebrate) confetti(el, { count: 36, angle: 100, spread: 60, velocity: 10 });
  return dismiss;
}
function restack() {
  const items = [...toaster.querySelectorAll(".n-toast:not([data-leaving])")].reverse();
  items.forEach((t, i) => {
    t.style.setProperty("--index", i);
    t.style.zIndex = String(100 - i);
    t.inert = i > 2;
  });
}
function swipeToDismiss(el, dismiss) {
  let startX = null;
  el.addEventListener("pointerdown", (e) => {
    if (e.target.closest("button")) return;
    startX = e.clientX;
    el.setPointerCapture(e.pointerId);
    el.dataset.swiping = "";
  });
  el.addEventListener("pointermove", (e) => {
    if (startX === null) return;
    el.style.setProperty("--swipe", `${Math.max(0, e.clientX - startX)}px`);
  });
  el.addEventListener("pointerup", (e) => {
    const dx = e.clientX - (startX ?? e.clientX);
    startX = null;
    delete el.dataset.swiping;
    el.style.removeProperty("--swipe");
    if (dx > 80) dismiss();
  });
}

export async function runButton(btn, task) {
  if (btn.dataset.state && btn.dataset.state !== "idle") return;
  if (!btn.querySelector(".n-btn__label")) {
    btn.innerHTML = `<span class="n-btn__label">${btn.innerHTML}</span>`;
  }
  if (!btn.querySelector(".n-btn__status")) {
    btn.insertAdjacentHTML(
      "beforeend",
      `<span class="n-btn__status n-btn__status--loading"><span class="n-spinner"></span></span>
       <span class="n-btn__status n-btn__status--success"><svg width="16" height="16" viewBox="0 0 24 24"><path class="n-check-draw" d="M5 12.5l4.5 4.5L19 7.5"/></svg>${btn.dataset.successLabel ?? "Done"}</span>
       <span class="n-btn__status n-btn__status--error">${btn.dataset.errorLabel ?? "Try again"}</span>`,
    );
  }
  btn.style.width = `${btn.offsetWidth}px`;
  btn.dataset.state = "loading";
  btn.setAttribute("aria-busy", "true");
  let ok = true;
  try {
    await task();
  } catch {
    ok = false;
  }
  btn.removeAttribute("aria-busy");
  btn.dataset.state = ok ? "success" : "error";
  if (ok && btn.hasAttribute("data-confetti")) confetti(btn, { count: 40 });
  await new Promise((r) => setTimeout(r, 1600));
  btn.dataset.state = "idle";
  btn.style.width = "";
}

function likeToggle(btn) {
  const pressed = btn.getAttribute("aria-pressed") === "true";
  btn.setAttribute("aria-pressed", String(!pressed));
  const count = btn.querySelector("[data-count]");
  if (count) count.textContent = String(Number(count.textContent) + (pressed ? -1 : 1));
  if (!pressed) {
    btn.removeAttribute("data-burst");
    void btn.offsetWidth;
    btn.setAttribute("data-burst", "");
    if (!btn.querySelector(".n-like__ring")) btn.insertAdjacentHTML("afterbegin", '<span class="n-like__ring"></span>');
    burst(btn.querySelector(".n-icon") ?? btn, { colors: ["#F178B0", "#F7A8CB", "#FB8E7E", "#B2A5FF"] });
  }
}

function copyMorph(btn) {
  const text = btn.dataset.copy ?? "";
  navigator.clipboard?.writeText(text).catch(() => {});
  const iconEl = btn.querySelector("n-icon, .n-icon");
  const previous = iconEl?.getAttribute("name");
  btn.dataset.tooltip = "Copied";
  if (iconEl?.tagName === "N-ICON") {
    iconEl.setAttribute("name", "check");
    iconEl.dataset.tone = "success";
  }
  clearTimeout(btn._t);
  btn._t = setTimeout(() => {
    if (iconEl?.tagName === "N-ICON") {
      iconEl.setAttribute("name", previous);
      delete iconEl.dataset.tone;
    }
    btn.dataset.tooltip = btn.dataset.copyLabel ?? "Copy";
  }, 1600);
}

function removeChip(chip) {
  const siblings = [...chip.parentElement.children].filter((c) => c !== chip);
  chip.dataset.leaving = "";
  setTimeout(() => flip(siblings, () => chip.remove(), { springName: "snappy" }), 160);
}

function toggleTree(row) {
  const expanded = row.getAttribute("aria-expanded") === "true";
  row.setAttribute("aria-expanded", String(!expanded));
  const group = row.nextElementSibling;
  if (group?.classList.contains("n-tree__group")) group.hidden = expanded;
}

function selectAll(master) {
  const table = master.closest("table");
  const boxes = [...table.querySelectorAll("tbody input[type=checkbox]")];
  for (const b of boxes) {
    b.checked = master.checked;
    b.closest("tr").setAttribute("aria-selected", String(master.checked));
  }
}
function syncSelectAll(table) {
  const master = table.querySelector("thead input[type=checkbox]");
  const boxes = [...table.querySelectorAll("tbody input[type=checkbox]")];
  const n = boxes.filter((b) => b.checked).length;
  if (master) {
    master.checked = n === boxes.length;
    master.indeterminate = n > 0 && n < boxes.length;
  }
  const counter = document.querySelector(`[data-n-selected-for="${table.id}"]`);
  if (counter) {
    counter.textContent = String(n);
    bump(counter);
  }
}

const observed = new WeakSet();
export function hydrate(root = document) {
  for (const group of root.querySelectorAll(".n-tabs")) {
    syncTabs(group);
    if (observed.has(group)) continue;
    observed.add(group);
    new ResizeObserver(() => syncTabs(group)).observe(group);
  }
  for (const nav of root.querySelectorAll("[data-n-nav]")) syncNav(nav);
  for (const box of root.querySelectorAll("input[data-indeterminate]")) box.indeterminate = true;
  document.fonts?.ready.then(() => {
    root.querySelectorAll(".n-tabs").forEach(syncTabs);
    root.querySelectorAll("[data-n-nav]").forEach(syncNav);
  });
}

export function initInteractions(root = document) {
  const doc = root.ownerDocument ?? root;
  hydrate(root);

  on(root, "click", ".n-tabs__tab", (_, tab) => selectTab(tab));
  on(root, "keydown", ".n-tabs__tab", (e, tab) => {
    if (!["ArrowLeft", "ArrowRight"].includes(e.key)) return;
    const tabs = [...tab.closest(".n-tabs").querySelectorAll(".n-tabs__tab")];
    const next = tabs[(tabs.indexOf(tab) + (e.key === "ArrowRight" ? 1 : -1) + tabs.length) % tabs.length];
    next.focus();
    selectTab(next);
  });

  on(root, "click", "[data-n-nav] .n-nav__item", (_, item) => {
    const nav = item.closest("[data-n-nav]");
    nav.querySelectorAll(".n-nav__item").forEach((i) => i.removeAttribute("aria-current"));
    item.setAttribute("aria-current", "page");
    syncNav(nav);
  });

  on(root, "click", "[data-n-menu]", (e, trigger) => {
    e.stopPropagation();
    toggleMenu(trigger);
  });
  on(root, "click", ".n-menu__item", (_, item) => {
    closeMenu();
    if (item.dataset.toast) toast({ title: item.dataset.toast, icon: item.dataset.toastIcon ?? "check-circle" });
  });
  doc.addEventListener("click", (e) => {
    if (openMenu && !openMenu.menu.contains(e.target)) closeMenu();
  });
  doc.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closeMenu();
    if (openMenu && ["ArrowDown", "ArrowUp"].includes(e.key)) {
      e.preventDefault();
      const items = [...openMenu.menu.querySelectorAll(".n-menu__item")];
      const i = items.indexOf(doc.activeElement);
      items[(i + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length].focus();
    }
  });

  on(root, "click", "[data-n-async]", (_, btn) =>
    runButton(btn, () => new Promise((res, rej) => setTimeout(btn.dataset.nAsync === "fail" ? rej : res, 1300))),
  );
  on(root, "click", ".n-like", (_, btn) => likeToggle(btn));
  on(root, "click", "[data-copy]", (_, btn) => copyMorph(btn));
  on(root, "click", "[data-n-chip-remove]", (_, btn) => removeChip(btn.closest(".n-chip")));
  on(root, "click", ".n-tree__row[aria-expanded]", (_, row) => toggleTree(row));
  on(root, "click", ".n-tree__row", (_, row) => {
    row.closest(".n-tree").querySelectorAll(".n-tree__row").forEach((r) => r.removeAttribute("aria-selected"));
    row.setAttribute("aria-selected", "true");
  });
  on(root, "click", "[data-n-toast]", (_, btn) =>
    toast({ title: btn.dataset.nToast, description: btn.dataset.toastDesc, icon: btn.dataset.toastIcon, tone: btn.dataset.toastTone, celebrate: btn.hasAttribute("data-confetti") }),
  );
  on(root, "click", "[data-n-confetti]", (_, btn) => confetti(btn));
  on(root, "click", "[data-n-dialog]", (_, btn) => document.getElementById(btn.dataset.nDialog)?.showModal());
  on(root, "click", "[data-n-dialog-close]", (_, btn) => btn.closest("dialog")?.close());
  on(root, "click", "dialog.n-dialog", (e, d) => {
    if (e.target === d) d.close();
  });

  on(root, "click", ".n-swatch", (_, sw) => {
    const group = sw.closest(".n-swatches");
    group.querySelectorAll(".n-swatch").forEach((s) => s.setAttribute("aria-checked", String(s === sw)));
    const target = group.dataset.target && document.getElementById(group.dataset.target);
    if (target) {
      target.style.setProperty("--tag-bg", `var(--tag-${sw.dataset.color}-bg)`);
      target.style.setProperty("--tag-fg", `var(--tag-${sw.dataset.color}-fg)`);
    }
  });

  on(root, "click", ".n-quad__link", (_, link) => link.setAttribute("aria-pressed", String(link.getAttribute("aria-pressed") !== "true")));
  on(root, "input", ".n-quad input", (_, input) => {
    const quad = input.closest(".n-quad");
    if (quad.querySelector(".n-quad__link")?.getAttribute("aria-pressed") !== "true") return;
    for (const other of quad.querySelectorAll("input")) {
      if (other === input) continue;
      other.value = input.value;
      const wrap = other.closest(".n-input");
      wrap.removeAttribute("data-synced");
      void wrap.offsetWidth;
      wrap.setAttribute("data-synced", "");
    }
  });

  on(root, "input", ".n-composer input, .n-composer textarea", (_, field) => {
    field.closest(".n-composer").toggleAttribute("data-empty", !field.value.trim());
  });
  on(root, "submit", "form.n-composer", (e, form) => {
    e.preventDefault();
    const field = form.querySelector("input, textarea");
    if (!field.value.trim()) return;
    field.value = "";
    form.setAttribute("data-empty", "");
    toast({ title: "Comment posted", icon: "comment", tone: "info" });
  });

  on(root, "input", ".n-slider", (_, s) => {
    const pct = ((s.value - s.min) / (s.max - s.min)) * 100;
    s.style.setProperty("--value", `${pct}%`);
    const out = s.dataset.output && document.getElementById(s.dataset.output);
    if (out) out.value = s.value;
  });
  root.querySelectorAll(".n-slider").forEach((s) => s.dispatchEvent(new Event("input", { bubbles: true })));

  on(root, "change", "thead .n-checkbox input", (_, master) => {
    selectAll(master);
    syncSelectAll(master.closest("table"));
  });
  on(root, "change", "tbody .n-checkbox input", (_, box) => {
    box.closest("tr").setAttribute("aria-selected", String(box.checked));
    syncSelectAll(box.closest("table"));
  });

  on(root, "change", "[data-n-celebrate-when-done] input[type=checkbox]", (_, box) => {
    const list = box.closest("[data-n-celebrate-when-done]");
    const all = [...list.querySelectorAll("input[type=checkbox]")];
    const done = all.filter((b) => b.checked).length;
    const progress = list.querySelector(".n-progress");
    if (progress) {
      progress.style.setProperty("--value", done / all.length);
      progress.toggleAttribute("data-complete", done === all.length);
    }
    if (box.checked && done === all.length) {
      confetti(list, { count: 70, velocity: 13 });
      toast({ title: "All done", description: "Every task in this list is checked off.", celebrate: false });
    }
  });
}
