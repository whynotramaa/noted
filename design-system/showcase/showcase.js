import {
  init,
  tokens,
  ICON_NAMES,
  ICON_STYLES,
  icon,
  setIconStyle,
  switchTheme,
  ticker,
  bump,
  lineChart,
  barChart,
  toast,
} from "/src/js/index.js";
import { ICONS } from "runeicons";

const $ = (s) => document.querySelector(s);

const semantic = [
  ["bg-app", "App"], ["bg-surface", "Surface"], ["bg-raised", "Raised"], ["bg-overlay", "Overlay"],
  ["text-primary", "Text primary"], ["text-secondary", "Text secondary"], ["text-tertiary", "Text tertiary"], ["border-strong", "Border strong"],
  ["action-primary", "Action"], ["accent", "Accent · focus"], ["success", "Success"], ["danger", "Danger"],
];
$("#semantic-swatches").innerHTML = semantic
  .map(([v, label]) => `<div class="ds-swatch"><div class="ds-swatch__chip" style="--c: var(--${v})"></div><span class="t-label">${label}</span><code>--${v}</code></div>`)
  .join("");

$("#ramps").innerHTML = ["gray", "blue", "violet", "green", "amber", "red"]
  .map((hue) => {
    const steps = Object.entries(tokens.primitive[hue]);
    return `<div class="ds-ramp" style="--n:${steps.length}">${steps
      .map(([k], i) => `<div style="--c: var(--${hue}-${k}); --t: ${i < steps.length / 2 ? "#141517" : "#fff"}">${k}</div>`)
      .join("")}</div>`;
  })
  .join("");

$("#weights").innerHTML = [300, 400, 500, 600, 700, 800]
  .map((w) => `<span style="font-weight:${w}">Aa <span class="t-caption t-tertiary" style="font-weight:400;letter-spacing:0">${w}</span></span>`)
  .join("");

$("#type-scale").innerHTML = Object.entries(tokens.text)
  .map(
    ([name, t]) =>
      `<div class="ds-type"><code>${name}</code><span class="t-${name}">${name.startsWith("display") || name.startsWith("h") ? "Notes that think with you" : "The quick brown fox writes a tidy note about Q4 planning, 1,284 words."}</span><code>${parseInt(t.size)} / ${parseInt(t.line)} · ${t.weight} · ${t.tracking}</code></div>`,
  )
  .join("");

$("#spacing").innerHTML = ["1", "2", "3", "4", "5", "6", "8", "10", "12", "16"]
  .map((k) => `<div><i style="--s: var(--space-${k})"></i>${tokens.space[k]}</div>`)
  .join("");

$("#radii").innerHTML = ["sm", "md", "lg", "xl", "2xl", "3xl", "4xl", "pill"]
  .map((k) => `<div><i style="--r: var(--radius-${k})"></i>${k}</div>`)
  .join("");

const compareIcons = ["folder", "comment", "heart", "settings"];
$("#style-compare").innerHTML =
  ICON_STYLES.map(
    (style) =>
      `<div data-icon-style="${style}"><div class="ds-row" style="gap: var(--space-3)">${compareIcons.map((n) => `<n-icon name="${n}" data-size="xl"></n-icon>`).join("")}</div><span class="t-label">${style}${style === "duotone" ? " · default" : ""}</span></div>`,
  ).join("") +
  `<div><div class="ds-row" style="gap: var(--space-3)">${compareIcons.map((n) => `<n-icon name="${n}" variant="glass" data-size="xl"></n-icon>`).join("")}</div><span class="t-label">glass · features</span></div>`;

const names = Object.keys(ICON_NAMES).filter((n) => ICON_NAMES[n][0]);
$("#icon-count").textContent = `${names.length} semantic names · ${ICONS.length} Rune icons available`;
$("#icon-grid").innerHTML = names.map((n) => `<button data-copy="${n}" data-tooltip="Copy"><n-icon name="${n}" data-size="xl"></n-icon>${n}</button>`).join("");

$("#glass-grid").innerHTML = ICONS.filter((i) => i.variants.glass && !/sparkle/i.test(i.id))
  .slice(0, 48)
  .map((i) => `<span title="${i.id}"><n-icon name="${i.id}" variant="glass" data-size="2xl"></n-icon></span>`)
  .join("");

$("#swatches").innerHTML = ["neutral", "coral", "pink", "lilac", "violet", "blue", "teal", "green", "orange"]
  .map((c) => `<button class="n-swatch" role="radio" aria-checked="${c === "violet"}" aria-label="${c}" data-color="${c}" style="--tag-bg: var(--tag-${c}-bg); --tag-fg: var(--tag-${c}-fg)">A</button>`)
  .join("");

const motionRows = [
  ...Object.entries(tokens.motion.ease).map(([k, v]) => [`ease-${k}`, v, tokens.motion.duration.slow]),
  ...Object.entries(tokens.motion.spring).map(([k, s]) => [`spring-${k}`, s.linear, `${s.duration}ms`]),
];
$("#motion-rows").innerHTML = motionRows
  .map(([name, ease, dur]) => `<div class="ds-motion__row"><code class="t-caption t-secondary">--${name}</code><div class="ds-motion__track"><span class="ds-motion__ball" style="--ease: ${ease}; --dur: ${dur}"></span></div><span class="t-caption t-tertiary t-num">${dur}</span></div>`)
  .join("");
$("#play-motion").addEventListener("click", () => {
  const box = $("#motion-rows");
  box.style.setProperty("--track", `${box.querySelector(".ds-motion__track").offsetWidth}px`);
  box.toggleAttribute("data-run");
});

const people = [
  ["usr_A92KLM", "priya.shah"],
  ["usr_ZQ55PX", "leo.marquez"],
  ["usr_P0LL4R", "hana.kim"],
  ["usr_3M9XQ1", "ben.okafor"],
];
const files = [
  ["Welcome-Pack-2026.pdf", "file-text", 0, "2.4 MB"],
  ["H2-Strategy-Brief.doc", "file-text", 1, "860 KB"],
  ["Employee-Policies.pdf", "file-text", 2, "1.1 MB"],
  ["Retention-Report.xls", "chart", 0, "318 KB"],
  ["Moodboard-Final.png", "image", 3, "6.7 MB"],
];
$("#files-body").innerHTML = files
  .map(
    ([name, ic, p, size], i) => `<tr style="--i:${i}" aria-selected="false">
      <td><label class="n-checkbox" aria-label="Select ${name}"><input type="checkbox" /><span class="n-checkbox__box"><span class="n-checkbox__dash"></span><svg viewBox="0 0 24 24"><path class="n-check-draw" d="M5 12.5l4.5 4.5L19 7.5"/></svg></span></label></td>
      <td><span class="ds-row" style="gap: var(--space-2-5); flex-wrap: nowrap">${icon(ic, { size: "sm" })}${name}</span></td>
      <td><span class="ds-row" style="gap: var(--space-2); flex-wrap: nowrap"><n-avatar seed="${people[p][0]}" data-size="sm"></n-avatar><span class="t-secondary">${people[p][1]}</span></span></td>
      <td class="t-num t-tertiary" style="text-align: end">${size}</td></tr>`,
  )
  .join("");

$("#chart-slots").innerHTML = Array.from({ length: 8 }, (_, i) => `<div style="--c: var(--chart-${i + 1})">${i + 1}</div>`).join("");

init();

$("#icon-style").addEventListener("n-change", (e) => setIconStyle(e.detail.value));
$("#avatar-style").addEventListener("n-change", (e) => {
  document.body.dataset.avatarStyle = e.detail.value;
  document.querySelectorAll("n-avatar").forEach((a) => a.render());
});

$("#theme-toggle").addEventListener("click", (e) => {
  const next = document.documentElement.dataset.theme === "dark" ? "light" : "dark";
  switchTheme(next, e);
  $("#theme-icon").setAttribute("name", next === "dark" ? "sun" : "moon");
  setTimeout(drawCharts, 50);
});

$("#bump-btn").addEventListener("click", () => {
  const c = $("#bump-count");
  c.textContent = String(Number(c.textContent) + 1);
  bump(c);
});

$("#f-email").addEventListener("keydown", (e) => {
  if (e.key !== "Enter") return;
  const field = $("#email-field");
  const ok = /^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(e.target.value);
  field.removeAttribute("data-invalid");
  void field.offsetWidth;
  if (!ok) {
    field.setAttribute("data-invalid", "");
    field.querySelector(".n-field__hint").textContent = "That doesn't look like an email.";
  } else {
    field.querySelector(".n-field__hint").textContent = "Press Enter. Invalid input shakes.";
    toast({ title: "Invite sent", description: e.target.value, icon: "mail", tone: "info" });
    e.target.value = "";
  }
});

const labels = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
let created = [42, 58, 51, 74, 90, 86, 104, 118, 112, 136, 149, 171];
let edited = [30, 36, 44, 49, 61, 70, 66, 81, 95, 92, 110, 124];
let weekday = [148, 196, 210, 188, 164, 62, 48];
function drawCharts() {
  const css = getComputedStyle(document.documentElement);
  const c1 = css.getPropertyValue("--chart-1").trim();
  const c2 = css.getPropertyValue("--chart-2").trim();
  lineChart($("#line-chart"), { labels, series: [{ name: "Created", values: created, color: c1 }, { name: "Edited", values: edited, color: c2 }] });
  barChart($("#bar-chart"), { labels: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"], values: weekday, color: c1, name: "Notes" });
}
drawCharts();
$("#reroll").addEventListener("click", () => {
  const jitter = (arr) => arr.map((v) => Math.max(8, Math.round(v * (0.75 + Math.random() * 0.5))));
  created = jitter(created);
  edited = jitter(edited);
  weekday = jitter(weekday);
  drawCharts();
  ticker($("#stat-notes"), (created.reduce((a, b) => a + b, 0) * 3).toLocaleString("en"));
});
let resizeT;
addEventListener("resize", () => {
  clearTimeout(resizeT);
  resizeT = setTimeout(drawCharts, 150);
});

const statsObserver = new IntersectionObserver((entries) => {
  if (!entries.some((e) => e.isIntersecting)) return;
  ticker($("#stat-hours"), "128");
  ticker($("#stat-notes"), "4,182");
  ticker($("#stat-editors"), "36");
  statsObserver.disconnect();
});
ticker($("#stat-hours"), "000");
ticker($("#stat-notes"), "0,000");
ticker($("#stat-editors"), "00");
statsObserver.observe($(".ds-stats"));
