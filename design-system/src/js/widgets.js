import { iconSvg } from "./icons.js";
import { confetti, flip } from "./motion.js";
import { toast } from "./interactions.js";

const on = (root, type, selector, handler) =>
  root.addEventListener(type, (e) => {
    const target = e.target.closest?.(selector);
    if (target && root.contains(target)) handler(e, target);
  });

function openSelect(select) {
  const trigger = select.querySelector(".n-select__trigger");
  const list = select.querySelector(".n-listbox");
  const options = [...list.querySelectorAll(".n-listbox__option")];
  options.forEach((o, i) => o.style.setProperty("--i", i));
  list.dataset.state = "open";
  trigger.setAttribute("aria-expanded", "true");
  const current = options.find((o) => o.getAttribute("aria-selected") === "true") ?? options[0];
  setActiveOption(select, current);
}
function closeSelect(select, focus = true) {
  const trigger = select.querySelector(".n-select__trigger");
  select.querySelector(".n-listbox").dataset.state = "closed";
  trigger.setAttribute("aria-expanded", "false");
  if (focus) trigger.focus({ preventScroll: true });
}
function setActiveOption(select, option) {
  select.querySelectorAll(".n-listbox__option").forEach((o) => o.toggleAttribute("data-active", o === option));
  option?.scrollIntoView({ block: "nearest" });
  if (option) select.querySelector(".n-select__trigger").setAttribute("aria-activedescendant", option.id);
}
function chooseOption(select, option) {
  select.querySelectorAll(".n-listbox__option").forEach((o) => o.setAttribute("aria-selected", String(o === option)));
  const value = select.querySelector(".n-select__value");
  value.textContent = option.dataset.label ?? option.textContent.trim();
  value.removeAttribute("data-placeholder");
  select.dataset.value = option.dataset.value ?? value.textContent;
  select.dispatchEvent(new CustomEvent("n-change", { detail: { value: select.dataset.value }, bubbles: true }));
  closeSelect(select);
}

let paletteItems = [];
function syncCommandHighlight(palette) {
  const active = palette.querySelector(".n-command__item[data-active]");
  const hl = palette.querySelector(".n-command__highlight");
  if (!hl) return;
  hl.style.opacity = active ? "1" : "0";
  if (active) {
    hl.style.setProperty("--y", `${active.offsetTop}px`);
    active.scrollIntoView({ block: "nearest" });
  }
}
function filterCommand(palette, query) {
  const q = query.trim().toLowerCase();
  let first = null;
  for (const item of palette.querySelectorAll(".n-command__item")) {
    const hay = (item.textContent + " " + (item.dataset.keywords ?? "")).toLowerCase();
    const match = !q || q.split(/\s+/).every((part) => hay.includes(part));
    item.hidden = !match;
    item.removeAttribute("data-active");
    if (match && !first) first = item;
  }
  for (const group of palette.querySelectorAll(".n-command__group")) group.hidden = !group.querySelector(".n-command__item:not([hidden])");
  palette.querySelector(".n-command__empty").hidden = Boolean(first);
  first?.setAttribute("data-active", "");
  syncCommandHighlight(palette);
}
function moveCommand(palette, delta) {
  paletteItems = [...palette.querySelectorAll(".n-command__item:not([hidden])")];
  if (!paletteItems.length) return;
  const i = paletteItems.findIndex((it) => it.hasAttribute("data-active"));
  paletteItems.forEach((it) => it.removeAttribute("data-active"));
  paletteItems[(i + delta + paletteItems.length) % paletteItems.length].setAttribute("data-active", "");
  syncCommandHighlight(palette);
}
export function openCommand(id = "command") {
  const palette = document.getElementById(id);
  if (!palette || palette.open) return;
  const input = palette.querySelector("input");
  input.value = "";
  palette.showModal();
  filterCommand(palette, "");
  requestAnimationFrame(() => syncCommandHighlight(palette));
  input.focus();
}
function runCommand(palette, item) {
  palette.close();
  if (item.dataset.href) {
    location.hash = item.dataset.href;
    return;
  }
  toast({ title: item.dataset.toast ?? item.textContent.trim(), icon: item.dataset.icon ?? "check-circle", tone: "info" });
}

function toggleAccordion(trigger) {
  const acc = trigger.closest(".n-accordion");
  const expanded = trigger.getAttribute("aria-expanded") === "true";
  if (acc.hasAttribute("data-single") && !expanded) {
    acc.querySelectorAll('.n-accordion__trigger[aria-expanded="true"]').forEach((t) => {
      t.setAttribute("aria-expanded", "false");
      document.getElementById(t.getAttribute("aria-controls")).hidden = true;
    });
  }
  trigger.setAttribute("aria-expanded", String(!expanded));
  document.getElementById(trigger.getAttribute("aria-controls")).hidden = expanded;
}

function renderPagination(nav, page) {
  const total = Number(nav.dataset.total);
  page = Math.max(1, Math.min(total, page));
  nav.dataset.page = page;
  const pages = new Set([1, total, page - 1, page, page + 1].filter((p) => p >= 1 && p <= total));
  const sorted = [...pages].sort((a, b) => a - b);
  let html = `<button class="n-pagination__page" data-page="${page - 1}" aria-label="Previous page" ${page === 1 ? "disabled" : ""}>${iconSvg("arrow-left", { variant: "normal" }).replace("<svg", '<svg width="16" height="16"')}</button>`;
  sorted.forEach((p, i) => {
    if (i && p - sorted[i - 1] > 1) html += `<span class="n-pagination__gap" aria-hidden="true">…</span>`;
    html += `<button class="n-pagination__page" data-page="${p}" ${p === page ? 'aria-current="page"' : ""}>${p}</button>`;
  });
  html += `<button class="n-pagination__page" data-page="${page + 1}" aria-label="Next page" ${page === total ? "disabled" : ""}>${iconSvg("arrow-right", { variant: "normal" }).replace("<svg", '<svg width="16" height="16"')}</button>`;
  nav.innerHTML = html;
  nav.dispatchEvent(new CustomEvent("n-change", { detail: { page }, bubbles: true }));
}

function simulateUploads(zone, files) {
  const list = document.getElementById(zone.dataset.list);
  if (!list) return;
  const names = files.length ? files.map((f) => [f.name, f.size]) : [["Q4-Roadmap.pdf", 2.4e6], ["Moodboard.png", 6.1e6], ["Interview-notes.md", 18e3]];
  const fmt = (b) => (b > 1e6 ? `${(b / 1e6).toFixed(1)} MB` : `${Math.max(1, Math.round(b / 1e3))} KB`);
  let done = 0;
  names.forEach(([name, size], i) => {
    const row = document.createElement("div");
    row.className = "n-upload";
    row.style.animationDelay = `${i * 60}ms`;
    row.innerHTML = `<span class="n-icon" data-size="lg">${iconSvg("file-text")}</span>
      <div class="n-upload__meta"><div class="ds-split"><span class="t-label t-truncate"></span><span class="t-caption t-tertiary t-num">${fmt(size)}</span></div><div class="n-progress"><div class="n-progress__bar"></div></div></div>
      <span class="n-upload__state"><span class="n-spinner" style="--n-spinner-size: 14px; color: var(--text-tertiary)"></span></span>`;
    row.querySelector(".t-label").textContent = name;
    list.append(row);
    const bar = row.querySelector(".n-progress");
    let v = 0;
    const tick = () => {
      v = Math.min(1, v + 0.12 + Math.random() * 0.2);
      bar.style.setProperty("--value", v);
      if (v < 1) return setTimeout(tick, 220 + Math.random() * 240);
      bar.setAttribute("data-complete", "");
      row.querySelector(".n-upload__state").innerHTML = `<svg width="16" height="16" viewBox="0 0 24 24"><path class="n-check-draw" style="stroke-dashoffset:24" d="M5 12.5l4.5 4.5L19 7.5"/></svg>`;
      requestAnimationFrame(() => requestAnimationFrame(() => (row.querySelector(".n-check-draw").style.strokeDashoffset = "0")));
      if (++done === names.length) {
        confetti(zone, { count: 40, velocity: 10 });
        toast({ title: `${names.length} files uploaded`, icon: "upload", tone: "success" });
      }
    };
    setTimeout(tick, 300 + i * 150);
  });
}

function sortTable(th) {
  const table = th.closest("table");
  const index = [...th.parentElement.children].indexOf(th);
  const dir = th.getAttribute("aria-sort") === "ascending" ? "descending" : "ascending";
  table.querySelectorAll("th[aria-sort]").forEach((h) => h.setAttribute("aria-sort", "none"));
  th.setAttribute("aria-sort", dir);
  const body = table.tBodies[0];
  const rows = [...body.rows];
  const key = (r) => r.cells[index].dataset.sort ?? r.cells[index].textContent.trim();
  rows.sort((a, b) => {
    const x = key(a);
    const y = key(b);
    const n = Number(x) - Number(y);
    const c = Number.isNaN(n) ? x.localeCompare(y) : n;
    return dir === "ascending" ? c : -c;
  });
  flip(rows, () => rows.forEach((r) => body.append(r)), { springName: "smooth" });
}

export function hydrateWidgets(root = document) {
  for (const nav of root.querySelectorAll(".n-pagination[data-total]")) renderPagination(nav, Number(nav.dataset.page ?? 1));
}

export function initWidgets(root = document) {
  const doc = root.ownerDocument ?? root;
  hydrateWidgets(root);

  on(root, "click", ".n-select__trigger", (e, trigger) => {
    e.stopPropagation();
    const select = trigger.closest(".n-select");
    trigger.getAttribute("aria-expanded") === "true" ? closeSelect(select) : openSelect(select);
  });
  on(root, "click", ".n-listbox__option", (e, option) => {
    e.stopPropagation();
    chooseOption(option.closest(".n-select"), option);
  });
  on(root, "keydown", ".n-select__trigger", (e, trigger) => {
    const select = trigger.closest(".n-select");
    const open = trigger.getAttribute("aria-expanded") === "true";
    const options = [...select.querySelectorAll(".n-listbox__option")];
    const active = options.findIndex((o) => o.hasAttribute("data-active"));
    if (["ArrowDown", "ArrowUp"].includes(e.key)) {
      e.preventDefault();
      if (!open) return openSelect(select);
      setActiveOption(select, options[(active + (e.key === "ArrowDown" ? 1 : -1) + options.length) % options.length]);
    } else if (["Enter", " "].includes(e.key) && open) {
      e.preventDefault();
      chooseOption(select, options[Math.max(0, active)]);
    } else if (e.key === "Escape" && open) {
      e.stopPropagation();
      closeSelect(select);
    }
  });
  doc.addEventListener("click", () => doc.querySelectorAll('.n-select__trigger[aria-expanded="true"]').forEach((t) => closeSelect(t.closest(".n-select"), false)));

  doc.addEventListener("keydown", (e) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      openCommand();
    }
  });
  on(root, "click", "[data-n-command]", (_, btn) => openCommand(btn.dataset.nCommand || "command"));
  on(root, "input", ".n-command__search input", (_, input) => filterCommand(input.closest(".n-command"), input.value));
  on(root, "keydown", ".n-command", (e, palette) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      moveCommand(palette, e.key === "ArrowDown" ? 1 : -1);
    } else if (e.key === "Enter") {
      const item = palette.querySelector(".n-command__item[data-active]:not([hidden])");
      if (item) {
        e.preventDefault();
        runCommand(palette, item);
      }
    }
  });
  on(root, "pointermove", ".n-command__item", (_, item) => {
    if (item.hasAttribute("data-active")) return;
    const palette = item.closest(".n-command");
    palette.querySelectorAll(".n-command__item").forEach((it) => it.removeAttribute("data-active"));
    item.setAttribute("data-active", "");
    syncCommandHighlight(palette);
  });
  on(root, "click", ".n-command__item", (_, item) => runCommand(item.closest(".n-command"), item));

  on(root, "click", ".n-accordion__trigger", (_, t) => toggleAccordion(t));

  on(root, "click", ".n-pagination__page", (_, btn) => renderPagination(btn.closest(".n-pagination"), Number(btn.dataset.page)));

  on(root, "dragover", ".n-dropzone", (e, zone) => {
    e.preventDefault();
    zone.setAttribute("data-dragover", "");
  });
  on(root, "dragleave", ".n-dropzone", (_, zone) => zone.removeAttribute("data-dragover"));
  on(root, "drop", ".n-dropzone", (e, zone) => {
    e.preventDefault();
    zone.removeAttribute("data-dragover");
    simulateUploads(zone, [...(e.dataTransfer?.files ?? [])]);
  });
  on(root, "change", ".n-dropzone input[type=file]", (_, input) => {
    simulateUploads(input.closest(".n-dropzone"), [...input.files]);
    input.value = "";
  });
  on(root, "click", "[data-n-demo-upload]", (_, btn) => simulateUploads(document.getElementById(btn.dataset.nDemoUpload), []));

  on(root, "click", "[data-n-alert-dismiss]", (_, btn) => {
    const wrap = btn.closest(".n-alert-wrap");
    wrap.setAttribute("data-leaving", "");
    setTimeout(() => wrap.remove(), 520);
  });

  on(root, "click", ".n-toggle", (_, t) => {
    const group = t.closest("[data-n-toggle-group]");
    if (group?.dataset.nToggleGroup === "single") {
      group.querySelectorAll(".n-toggle").forEach((x) => x.setAttribute("aria-pressed", String(x === t)));
    } else t.setAttribute("aria-pressed", String(t.getAttribute("aria-pressed") !== "true"));
  });

  on(root, "click", ".n-table th[aria-sort]", (_, th) => sortTable(th));
}
