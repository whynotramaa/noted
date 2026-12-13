import { init, hydrate, hydrateWidgets, tokens, ICON_NAMES, ICON_STYLES, CONTROL_ICONS, setIconStyle, switchTheme, ticker, lineChart, barChart, icon } from "/src/js/index.js";
import { ICONS } from "runeicons";
import { components, groups, foundations, patterns, principles, content, accessibility } from "./specs.js";

const $ = (s, r = document) => r.querySelector(s);
const esc = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const cssVar = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
const theme = () => document.documentElement.dataset.theme;
const cap = (s) => s[0].toUpperCase() + s.slice(1);

const pages = [
  ...foundations.map((f) => ({ kind: "foundations", id: f.id, name: f.name, section: "Foundations" })),
  ...groups.flatMap((g) => components.filter((c) => c.group === g).map((c) => ({ kind: "components", id: c.id, name: c.name, section: g }))),
  ...patterns.map((p) => ({ kind: "patterns", id: p.id, name: p.name, section: "Patterns" })),
];
const href = (p) => `#/${p.kind}/${p.id}`;

function buildNav() {
  const sections = [...new Set(pages.map((p) => p.section))];
  $("#side-nav").innerHTML = sections
    .map((s) => {
      const items = pages.filter((p) => p.section === s);
      const label = s === "Foundations" || s === "Patterns" ? s : `Components · ${s}`;
      return `<div><div class="n-nav__section t-micro">${label}</div><nav class="n-nav" data-n-nav>${items.map((p) => `<a class="n-nav__item" href="${href(p)}" data-page="${p.kind}/${p.id}">${p.name}</a>`).join("")}</nav></div>`;
    })
    .join("");
}

function buildCommand() {
  const list = $("#command-list");
  const sections = [...new Set(pages.map((p) => p.section))];
  const pageIcon = { foundations: "layers", components: "puzzle", patterns: "kanban" };
  list.insertAdjacentHTML(
    "beforeend",
    sections
      .map(
        (s) =>
          `<div class="n-command__group"><div class="n-menu__label">${s}</div>${pages
            .filter((p) => p.section === s)
            .map((p) => {
              const spec = components.find((c) => c.id === p.id && p.kind === "components");
              return `<button class="n-command__item" data-href="${href(p)}" data-keywords="${esc(spec ? spec.summary : p.kind)}"><n-icon name="${pageIcon[p.kind]}"></n-icon>${p.name}<span class="t-caption t-tertiary" style="margin-inline-start: auto">${p.kind === "components" ? "Component" : cap(p.kind.slice(0, -1))}</span></button>`;
            })
            .join("")}</div>`,
      )
      .join(""),
  );
}

function pretty(html) {
  const voids = /^<(input|br|img|hr|meta|link|path|source)\b/;
  const out = [];
  let depth = 0;
  for (const raw of html.replace(/>\s*</g, ">\n<").split("\n")) {
    const line = raw.trim();
    if (!line) continue;
    if (/^<\//.test(line)) depth = Math.max(0, depth - 1);
    out.push("  ".repeat(depth) + line);
    const opens = /^<[a-z]/i.test(line) && !voids.test(line) && !/\/>$/.test(line) && !/<\/[a-z-]+>$/i.test(line);
    if (opens) depth++;
  }
  return out.join("\n");
}
function highlight(code) {
  return esc(code)
    .replace(/(&lt;\/?)([a-z][a-z0-9-]*)/gi, '$1<span class="tk-tag">$2</span>')
    .replace(/ ([a-z-]+)=(&quot;.*?&quot;)/gi, ' <span class="tk-attr">$1</span>=<span class="tk-val">$2</span>');
}
const codeBlock = (code) => `<div class="ds-code"><button class="n-btn n-btn--sm n-btn--ghost" data-copy="${esc(code)}" data-copy-label="Copy"><n-icon name="copy"></n-icon>Copy</button><pre>${highlight(code)}</pre></div>`;

const section = (id, title, intro, body) => `<section class="ds-section" id="${id}"><header><h2 class="t-h2">${title}</h2>${intro ? `<p>${intro}</p>` : ""}</header>${body}</section>`;
const table = (head, rows) => `<table class="ds-table"><thead><tr>${head.map((h) => `<th>${h}</th>`).join("")}</tr></thead><tbody>${rows.map((r) => `<tr>${r.map((c) => `<td>${c}</td>`).join("")}</tr>`).join("")}</tbody></table>`;
const hero = (eyebrow, title, text, meta = "") => `<header class="ds-hero"><span class="t-micro t-tertiary">${eyebrow}</span><h1 class="t-display">${title}</h1><p>${text}</p>${meta ? `<div class="ds-meta">${meta}</div>` : ""}</header>`;

function hexToRgb(v) {
  v = v.trim();
  if (v.startsWith("#")) {
    const h = v.length === 4 ? [...v.slice(1)].map((c) => c + c).join("") : v.slice(1, 7);
    return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16)).concat(1);
  }
  const m = v.match(/rgba?\(([^)]+)\)/);
  if (!m) return null;
  const p = m[1].split(/[ ,/]+/).filter(Boolean).map(Number);
  return [p[0], p[1], p[2], p[3] ?? 1];
}
function over(fg, bg) {
  const a = fg[3];
  return [0, 1, 2].map((i) => fg[i] * a + bg[i] * (1 - a)).concat(1);
}
function luminance([r, g, b]) {
  const f = (c) => ((c /= 255) <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
}
function contrast(fgVal, bgVal, base) {
  let bg = hexToRgb(bgVal);
  if (bg[3] < 1) bg = over(bg, hexToRgb(base));
  let fg = hexToRgb(fgVal);
  if (fg[3] < 1) fg = over(fg, bg);
  const [a, b] = [luminance(fg), luminance(bg)].sort((x, y) => y - x);
  return (a + 0.05) / (b + 0.05);
}
const grade = (r) => (r >= 7 ? "AAA" : r >= 4.5 ? "AA" : r >= 3 ? "AA large" : "fail");

const F = {};

F.overview = () => {
  const foundationCount = Object.keys(tokens.space).length + Object.keys(tokens.radius).length + Object.keys(tokens.text).length + Object.keys(tokens.size).length;
  const compTokens = Object.values(tokens.component).reduce((n, g) => n + Object.keys(g).length, 0);
  return [
    hero("Noted design system", "Borders, springs and two typefaces.", "Everything visual in Noted comes from here: tokens, components, motion, icons and avatars. Screens compose components; components read tokens; tokens are compiled from one JSON file. If a screen needs a value that is not a token, the token set is missing something.", `<span class="n-tag" data-color="violet">${components.length} components</span><span class="n-tag" data-color="blue">${Object.keys(tokens.theme.dark).length} semantic tokens per theme</span><span class="n-tag" data-color="teal">${compTokens} component tokens</span><span class="n-tag" data-color="green">${Object.keys(ICON_NAMES).length} icon names</span><span class="n-tag">0 shadows</span>`),
    section("principles", "Principles", "", `<div class="ds-principles">${principles.map(([t, d], i) => `<div><span>0${i + 1}</span><span class="t-label t-strong">${t}</span><p>${d}</p></div>`).join("")}</div>`),
    section(
      "architecture",
      "How it fits together",
      "Three token tiers, compiled by <code>npm run tokens</code>. Components only read component and semantic tokens; screens only use components and semantic tokens.",
      `<pre class="ds-diagram">tokens/tokens.json
 │
 ├─ primitive      gray-0 … gray-1000, blue, violet, green, amber, red, pink, coral, teal, orange, lilac
 │    │                 raw hex lives here and nowhere else
 │    ▼
 ├─ theme          dark (default) · light
 │    │                 --bg-* --border-* --text-* --action-* --accent-* --chart-* --tag-*
 │    ▼
 ├─ foundation     space · radius · size · text · border-width · opacity · z · blur · layout
 │                 duration · ease · spring (stiffness/damping/mass → linear() + settle time)
 │    ▼
 └─ component      --button-height-md  --menu-border  --toast-stack-scale  --switch-stretch …
      │
      ▼  scripts/build-tokens.mjs
 src/css/tokens.css ──► base.css ──► components.css (.n-*)  ──► screens
 src/js/tokens.js   ──► motion.js · charts.js · icons.js · avatar.js · widgets.js</pre>`,
    ),
    section("quickstart", "Use it", "Import the stylesheet once and call <code>init()</code>. Web components and behaviours attach by delegation, so markup rendered later works without re-initialising.", codeBlock(`import "@noted/design-system/styles.css";\nimport { init, toast, confetti } from "@noted/design-system";\n\ninit();\n\ntoast({ title: "Note saved", icon: "check-circle" });`)),
    section("browse", "Browse", "", `<div class="ds-cards">${foundations.filter((f) => f.id !== "overview").map((f) => `<a class="n-card n-card--interactive" href="#/foundations/${f.id}"><span class="t-label t-strong">${f.name}</span></a>`).join("")}</div><div class="ds-cards">${groups.map((g) => `<a class="n-card n-card--interactive" href="#/components/${components.find((c) => c.group === g).id}"><span class="t-label t-strong">${g}</span><p>${components.filter((c) => c.group === g).map((c) => c.name).join(", ")}</p></a>`).join("")}</div>`),
  ];
};

F.color = () => {
  const groupsOf = {
    Backgrounds: ["bg-canvas", "bg-app", "bg-surface", "bg-raised", "bg-overlay", "bg-field", "bg-hover", "bg-active", "bg-selected", "bg-scrim"],
    Borders: ["border-subtle", "border-default", "border-strong", "border-heavy", "border-selected", "border-focus", "border-on-accent", "border-inverse"],
    Text: ["text-primary", "text-secondary", "text-tertiary", "text-disabled", "text-link", "text-inverse", "text-on-accent"],
    Actions: ["action-primary", "action-primary-hover", "action-secondary", "action-contrast", "action-danger", "accent", "accent-soft", "accent-wash"],
    Status: ["success", "success-soft", "warning", "warning-soft", "danger", "danger-soft", "info", "info-soft"],
  };
  const sw = (v) => `<div class="ds-swatch"><div class="ds-swatch__chip" style="--c: var(--${v})"></div><span class="t-caption">--${v}</span><code>${esc(tokens.theme[theme()][v])}</code><code class="t-tertiary">${esc(tokens.themeSource[theme()][v])}</code></div>`;
  const hues = Object.keys(tokens.primitive);
  return [
    hero("Foundations", "Color", "Primitives hold raw hex. Semantic tokens map them per theme. Screens only ever use semantic tokens, so dark and light are a single attribute flip on <code>&lt;html data-theme&gt;</code>. Values below are for the current theme; toggle it in the top bar."),
    ...Object.entries(groupsOf).map(([g, vars]) => section(g.toLowerCase(), g, g === "Borders" ? "Borders carry elevation. Five strengths from hairline to selected, plus focus and on-accent seams." : "", `<div class="ds-grid ds-grid--4">${vars.map(sw).join("")}</div>`)),
    section("contrast", "Contrast", `Computed live against each surface in the ${theme()} theme. Body copy needs AA (4.5:1). Tertiary text is for metadata only and must clear 3:1.`, contrastTable()),
    section("tags", "Tag pairs", "Nine bg / fg pairs tuned per theme. Ratios are fg on bg composited over the raised surface.", table(["Tag", "Sample", "Ratio"], ["neutral", "coral", "pink", "lilac", "violet", "blue", "teal", "green", "orange"].map((t) => {
      const r = contrast(tokens.theme[theme()][`tag-${t}-fg`], tokens.theme[theme()][`tag-${t}-bg`], tokens.theme[theme()]["bg-raised"]);
      return [`<code>--tag-${t}</code>`, `<span class="n-tag" data-color="${t}">${cap(t)}</span>`, `<span class="ds-ratio" data-pass="${grade(r)}">${r.toFixed(2)} · ${grade(r)}</span>`];
    }))),
    section("primitives", "Primitive ramps", "Never referenced from screens. They exist so the theme can be re-tuned in one place.", `<div class="ds-stack">${hues.map((h) => {
      const steps = Object.entries(tokens.primitive[h]);
      return `<div class="ds-stack" style="gap: var(--space-1-5)"><span class="t-caption t-tertiary">${h}</span><div class="ds-ramp" style="--n:${steps.length}">${steps.map(([k, v]) => `<div style="--c: ${v}; --t: ${luminance(hexToRgb(v)) > 0.3 ? "var(--gray-900)" : "var(--gray-0)"}" title="--${h}-${k} ${v}">${k}</div>`).join("")}</div></div>`;
    }).join("")}</div>`),
  ];
};
function contrastTable() {
  const t = tokens.theme[theme()];
  const bgs = ["bg-app", "bg-surface", "bg-raised", "bg-overlay"];
  const fgs = ["text-primary", "text-secondary", "text-tertiary", "text-disabled", "text-link", "accent", "success", "warning", "danger"];
  return table(["Foreground", ...bgs.map((b) => `--${b}`)], fgs.map((f) => [`<code>--${f}</code>`, ...bgs.map((b) => {
    const r = contrast(t[f], t[b], t["bg-app"]);
    return `<span class="ds-ratio" data-pass="${grade(r)}"><span class="ds-sample" style="background: var(--${b}); color: var(--${f})">Aa</span>${r.toFixed(2)} ${grade(r)}</span>`;
  })]));
}

F.typography = () => [
  hero("Foundations", "Typography", "Matter, a variable sans from Displaay, sets every interface and body style: weights 100 to 1000, numbers and code. Season Mix, its serif companion from the same designer, sets the two display styles and nothing else. There is no monospace in Noted; tabular figures do the job where alignment matters."),
  section("specimen", "Weight axis", "Drag to scrub the wght axis. UI text uses 400, 500 and 600. Display sizes can go to 700.", `<div class="n-card ds-panel ds-weight-slider"><output id="wght-out" style="font-weight: 500">Notes that think with you</output><div class="ds-row" style="flex-wrap: nowrap"><span class="t-caption t-tertiary">100</span><input type="range" class="n-slider" min="100" max="1000" value="500" id="wght" aria-label="Weight" /><span class="t-caption t-tertiary">1000</span><output class="t-num t-label" id="wght-val" style="width: 40px; text-align: end">500</output></div></div><div class="ds-weights">${Object.entries(tokens.font.weight).map(([k, w]) => `<span style="font-weight:${w}">Aa <span class="t-caption t-tertiary" style="font-weight:400; letter-spacing:0">${k} ${w}</span></span>`).join("")}</div>`),
  section("scale", "Type scale", "Every style is a class (<code>.t-h1</code>) and a set of tokens (<code>--text-h1-size</code>, <code>-line</code>, <code>-weight</code>, <code>-tracking</code>). Tracking tightens as size grows.", Object.entries(tokens.text).map(([name, t]) => `<div class="ds-type"><code>.t-${name}</code><span class="t-${name}">${/display|h\d/.test(name) ? "Notes that think with you" : "The quick brown fox writes a tidy note about Q4 planning, 1,284 words."}</span><code>${t.size} / ${t.line} · ${t.weight} · ${t.tracking}</code></div>`).join("")),
  section("features", "OpenType features", "Matter ships these. <code>--features-numeric</code> (or <code>.t-num</code>) turns on tabular, slashed-zero figures for tables, stats, tickers and inputs.", `<div class="ds-features">${[["tnum", "1,284.90", "Tabular figures"], ["zero", "0O0", "Slashed zero"], ["case", "(H-X)", "Case-sensitive forms"], ["ss01", "ag", "Stylistic set 01"], ["ss02", "ag", "Stylistic set 02"], ["ss03", "ag", "Stylistic set 03"]].map(([f, s, d]) => `<div><span style="font-feature-settings: '${f}' 1">${s}</span><span class="t-label">${f}</span><span class="t-caption t-tertiary">${d}</span></div>`).join("")}</div>`),
  section("rules", "Rules", "", table(["Rule", "Why"], [["<code>--font-sans</code> everywhere, <code>--font-display</code> for display only", "Season Mix carries headlines at 40px and up, where its serifs read as voice. Below that it fights Matter, so the text styles pick the family, never the screen."], ["No monospace, even for code", "Code samples use Matter with tabular figures. Inline code gets a hairline box, not a font swap."], ["Sentence case", "Everywhere, including buttons and titles."], ["<code>text-wrap: pretty</code> on paragraphs", "Avoids orphans in descriptions and empty states."], ["Line length", "Reading views cap at <code>--layout-reading-width</code> (720px)."]])),
];

F.spacing = () => [
  hero("Foundations", "Spacing & layout", "A 4px base with half steps where dense UI needs them. Layout tokens fix the app shell so every screen shares the same skeleton."),
  section("space", "Space scale", "", `<div class="ds-space">${Object.entries(tokens.space).map(([k, v]) => `<div><code>--space-${k}</code><span class="t-num">${v}</span><i style="--s: ${v}"></i></div>`).join("")}</div>`),
  section("shell", "App shell", "Header, sidebar, content and inspector widths are tokens. The content column never exceeds <code>--layout-content-max</code>; reading views cap at <code>--layout-reading-width</code>.", `<div class="ds-layout-demo"><div>header · ${tokens.layout["header-height"]}</div><div>sidebar ${tokens.layout["sidebar-width"]}</div><div>content · max ${tokens.layout["content-max"]}</div><div>inspector ${tokens.layout["inspector-width"]}</div></div>`),
  section("grid", "Grid", `${tokens.layout.columns} columns, ${tokens.layout.gutter} gutter on desktop, ${tokens.layout["margin-mobile"]} margins on mobile.`, `<div class="ds-grid-demo">${"<i></i>".repeat(12)}</div>`),
  section("layout-tokens", "Layout tokens", "", table(["Token", "Value"], Object.entries(tokens.layout).map(([k, v]) => [`<code>--layout-${k}</code>`, `<span class="t-num">${v}</span>`]))),
  section("sizes", "Control and icon sizes", "Controls share five heights so buttons, inputs and selects line up in any row.", table(["Token", "Value"], Object.entries(tokens.size).map(([k, v]) => [`<code>--size-${k}</code>`, `<span class="t-num">${v}</span>`]))),
];

F.surfaces = () => {
  const levels = Object.entries(tokens.elevation).filter(([k]) => !k.startsWith("$"));
  return [
    hero("Foundations", "Surfaces & borders", "There are no shadows in Noted. Elevation is a step up in surface colour plus a stronger border. On near-black a shadow is invisible, in light mode it muddies, and in forced-colours mode it disappears entirely. A 1px line reads in all three."),
    section("levels", "Elevation levels", tokens.elevation.$description, `<div class="ds-elev">${levels.map(([k, l]) => `<div style="--s: var(--${l.surface}); --b: ${l.border === "none" ? "transparent" : `var(--${l.border})`}"><b>${k}</b><span>${l.surface}<br>${l.border}</span></div>`).join("")}</div>${table(["Level", "Surface", "Border", "Use"], levels.map(([k, l]) => [k, `<code>--${l.surface}</code>`, l.border === "none" ? "none" : `<code>--${l.border}</code>`, l.use]))}`),
    section("stack", "Stacking without shadows", "An app panel, a card on it, a menu over the card and a dialog over everything. Each layer separates by surface and border alone; the dialog adds a blurred scrim.", `<div class="ds-stacked">
      <div style="inset: 16px; background: var(--bg-app); border: 1px solid var(--border-subtle)">1 · app</div>
      <div style="left: 48px; top: 56px; width: 320px; height: 170px; background: var(--bg-raised); border: 1px solid var(--border-default)">2 · card</div>
      <div style="left: 250px; top: 110px; width: 200px; height: 120px; background: var(--bg-overlay); border: 1px solid var(--border-strong)">3 · menu</div>
      <div style="right: 16px; top: 16px; bottom: 16px; width: 46%; background: var(--bg-scrim); backdrop-filter: blur(4px); border-radius: 0 var(--radius-2xl) var(--radius-2xl) 0"></div>
      <div style="right: 48px; top: 60px; width: 34%; height: 170px; background: var(--bg-overlay); border: 1px solid var(--border-strong)">4 · dialog over scrim</div></div>`),
    section("borders", "Border strengths", "Pick by meaning, not by looks: subtle divides, default contains, strong floats, heavy is hover or drag, selected marks a choice.", `<div class="ds-border-scale">${[["border-subtle", "thin", "Dividers, row lines, panel edges"], ["border-default", "thin", "Cards, inputs, tables, chips"], ["border-strong", "thin", "Menus, popovers, dialogs, toasts"], ["border-heavy", "thin", "Hover on interactive cards, dropzone"], ["border-selected", "thin", "Selected cards and rows"], ["border-on-accent", "thin", "Seams on accent fills (split buttons)"], ["border-focus", "focus", "Focus outline, 2px, offset 2px"]].map(([v, w, use]) => `<div><code>--${v}</code><i style="--c: var(--${v}); --w: var(--border-width-${w})"></i><span>${use}</span></div>`).join("")}</div>`),
    section("widths", "Border widths", "", table(["Token", "Value", "Use"], [["thin", "Every container and divider"], ["strong", "Checkbox and radio edges"], ["focus", "Focus outlines"]].map(([k, u]) => [`<code>--border-width-${k}</code>`, tokens.borderWidth[k], u]))),
    section("focus", "Focus", "Focus is an outline, never a box-shadow ring. Buttons and toggles get a 2px <code>--border-focus</code> outline offset by 2px; inputs get a 3px soft halo outline at offset 0 so the field does not appear to grow. Both animate in.", `<div class="ds-stage"><button class="n-btn is-focus">Button focus</button><div class="n-input is-focus" style="width: 220px"><input placeholder="Input focus halo" aria-label="Demo" /></div><label class="n-switch is-focus"><input type="checkbox" checked /><span class="n-switch__track"><span class="n-switch__thumb"></span></span>Switch</label></div>`),
    section("opacity", "Opacity", "", table(["Token", "Value", "Use"], [["disabled", "Disabled controls"], ["muted", "De-emphasised media"], ["subtle", "Secondary decorations"]].map(([k, u]) => [`<code>--opacity-${k}</code>`, tokens.opacity[k], u]))),
  ];
};

F.radius = () => [
  hero("Foundations", "Radius", "Soft, generous corners. Controls are pills; containers step up as they grow; the app window is the largest."),
  section("scale", "Scale", "", `<div class="ds-radius">${Object.entries(tokens.radius).map(([k, v]) => `<div><i style="--r: var(--radius-${k})"></i><span>${k}</span><span class="t-num">${v}</span></div>`).join("")}</div>`),
  section("nesting", "Nested corners", "Inner radius = outer radius minus padding. A 24px container with 12px padding holds a 12px child. Mismatched nesting is the most common reason a screen looks off.", `<div class="ds-row"><div class="ds-nest"><div></div></div><span class="t-caption t-tertiary">--radius-3xl outer, --space-3 padding, --radius-xl inner</span></div>`),
  section("components", "Component radii", "", table(["Component", "Token", "Value"], Object.entries(tokens.component).flatMap(([c, g]) => Object.entries(g).filter(([k]) => k.includes("radius")).map(([k, v]) => [c, `<code>--${c}-${k}</code>`, `<span class="ds-src">${esc(v.source)}</span>`])))),
];

F.iconography = () => {
  const compare = ["folder", "comment", "heart", "settings", "bell-off"];
  const names = Object.keys(ICON_NAMES).filter((n) => ICON_NAMES[n][0]);
  const glassCount = ICONS.filter((i) => i.variants.glass).length;
  return [
    hero("Foundations", "Iconography", `Rune Icons only, through <code>&lt;n-icon name&gt;</code> or <code>icon()</code>. Four switchable base styles with duotone as the default, and glass for feature moments. ${names.length} semantic names map onto ${ICONS.length} Rune ids. Sparkles are blocked in every style.`),
    section("styles", "Styles", "Set <code>data-icon-style</code> on <code>&lt;html&gt;</code> or any subtree; the top bar switches it for this whole site. Duotone tones are rewritten to <code>currentColor</code> mixes so they follow text colour in both themes.", `<div class="ds-styles">${ICON_STYLES.map((s) => `<div data-icon-style="${s}"><div class="ds-row" style="gap: var(--space-3)">${compare.map((n) => `<n-icon name="${n}" data-size="xl"></n-icon>`).join("")}</div><span class="t-label">${s}${s === "duotone" ? " · default" : ""}</span></div>`).join("")}<div><div class="ds-row" style="gap: var(--space-3)">${compare.slice(0, 4).map((n) => `<n-icon name="${n}" variant="glass" data-size="xl"></n-icon>`).join("")}</div><span class="t-label">glass · features</span></div></div>`),
    section("controls", "Control glyphs stay outlined", "Small functional glyphs read as blobs in duotone or fill, so these always render in normal style regardless of the theme setting.", `<div class="ds-row">${[...CONTROL_ICONS].map((n) => `<span class="n-tag n-tag--outline"><n-icon name="${n}" data-size="xs"></n-icon>${n}</span>`).join("")}</div>`),
    section("sizes", "Sizes", "", `<div class="ds-row" style="gap: var(--space-6)">${["xs", "sm", "md", "lg", "xl", "2xl"].map((s) => `<div class="ds-stack" style="justify-items: center"><n-icon name="folder" data-size="${s}"></n-icon><span class="t-caption t-tertiary">${s} · ${tokens.size[`icon-${s}`]}</span></div>`).join("")}</div>`),
    section("glass", "Glass", `For empty states, onboarding, hero tiles and feed kinds. ${glassCount} glass icons exist; a sample is below. Never in dense UI.`, `<div class="ds-glass">${ICONS.filter((i) => i.variants.glass && !/sparkle/i.test(i.id)).slice(0, 40).map((i) => `<span title="${i.id}"><n-icon name="${i.id}" variant="glass" data-size="2xl"></n-icon></span>`).join("")}</div>`),
    section("library", "Semantic names", "Click to copy. Add new names to <code>ICON_NAMES</code> in <code>src/js/icons.js</code> instead of using raw Rune ids in screens.", `<div class="n-input" style="max-width: 320px"><n-icon name="search"></n-icon><input id="icon-filter" placeholder="Filter ${names.length} icons" aria-label="Filter icons" /></div><div class="ds-icons" id="icon-grid">${names.map((n) => `<button data-copy="${n}" data-copy-label="Copy" data-name="${n}"><n-icon name="${n}" data-size="xl"></n-icon>${n}</button>`).join("")}</div>`),
    section("usage", "Usage", "", codeBlock(`<n-icon name="folder"></n-icon>\n<n-icon name="folder" variant="glass" data-size="2xl"></n-icon>\n<div data-icon-style="fill">…</div>\n\nimport { icon } from "@noted/design-system";\nel.innerHTML = icon("bell-off", { size: "sm" });`)),
  ];
};

F.avatars = () => {
  const seeds = ["usr_A92KLM", "usr_ZQ55PX", "usr_P0LL4R", "usr_3M9XQ1", "usr_7TR0BB", "usr_K1N8DE", "usr_Q2W3E4", "usr_R5T6Y7", "usr_U8I9O0", "usr_L1K2J3", "usr_H4G5F6", "usr_D7S8A9"];
  return [
    hero("Foundations", "Avatars", "Inkfolk illustrations, generated from the user's stable ID. Never initials. Two styles, folk (default) and ink, switch with <code>data-avatar-style</code>. Workspaces use their workspace ID and a rounded square."),
    section("seeds", "Seeded by ID", "The same ID always renders the same person. Renames and email changes never change an avatar.", `<div class="ds-avatars">${seeds.map((s) => `<div><n-avatar seed="${s}" data-size="xl"></n-avatar><code>${s}</code></div>`).join("")}</div>`),
    section("styles", "Styles", "", `<div class="ds-grid ds-grid--2"><div class="n-card ds-panel" data-avatar-style="folk"><span class="t-label">folk · default</span><div class="ds-row">${seeds.slice(0, 6).map((s) => `<n-avatar seed="${s}" data-size="lg"></n-avatar>`).join("")}</div></div><div class="n-card ds-panel" data-avatar-style="ink"><span class="t-label">ink</span><div class="ds-row">${seeds.slice(0, 6).map((s) => `<n-avatar seed="${s}" data-size="lg"></n-avatar>`).join("")}</div></div></div>`),
    section("sizes", "Sizes and shapes", "", `<div class="ds-stage">${["xs", "sm", "md", "lg", "xl"].map((s) => `<n-avatar seed="usr_A92KLM" data-size="${s}"></n-avatar>`).join("")}<span class="n-divider n-divider--vertical"></span>${["xs", "sm", "md", "lg", "xl"].map((s) => `<n-avatar seed="ws_ACME_01" shape="rounded" data-size="${s}"></n-avatar>`).join("")}</div>${table(["Size", "Token", "Value"], ["xs", "sm", "md", "lg", "xl"].map((s) => [s, `<code>--size-avatar-${s}</code>`, tokens.size[`avatar-${s}`]]))}`),
    section("rules", "Rules", "", table(["Rule", "Why"], [["Seed with <code>usr_…</code> / <code>ws_…</code>", "Stable across renames, unique, not personal data."], ["Never seed with name or email", "Changes when people rename, and leaks identity into markup."], ["Never initials", "Initials collide, misrepresent, and look like a fallback."], ["Name in <code>label</code>", "Becomes the accessible name."], ["Presence is a border ring", "A ring in the surface colour separates the dot. No shadow."]])),
    section("usage", "Usage", "", codeBlock(`<n-avatar seed="usr_A92KLM" label="Priya Shah" data-size="md"></n-avatar>\n<n-avatar seed="ws_ACME_01" shape="rounded"></n-avatar>\n\nimport { avatarSvg } from "@noted/design-system";\nconst svg = avatarSvg(user.id, { style: "ink" });`)),
  ];
};

function curveSvg(points) {
  const d = points.map(([x, y], i) => `${i ? "L" : "M"}${(x * 66 + 2).toFixed(1)},${(36 - y * 28).toFixed(1)}`).join(" ");
  return `<svg class="ds-curve" viewBox="0 0 70 40"><line x1="2" y1="36" x2="68" y2="36"/><line x1="2" y1="8" x2="68" y2="8" stroke-dasharray="2 3"/><path d="${d}"/></svg>`;
}
function bezierPoints(str) {
  const [x1, y1, x2, y2] = str.slice(str.indexOf("(")).match(/-?\d*\.?\d+/g).map(Number);
  const pts = [];
  for (let t = 0; t <= 1.0001; t += 0.04) {
    const b = (a, c) => 3 * a * t * (1 - t) ** 2 + 3 * c * t * t * (1 - t) + t ** 3;
    pts.push([b(x1, x2), b(y1, y2)]);
  }
  return pts;
}
function linearPoints(str) {
  const vals = str.replace(/^linear\(|\)$/g, "").split(",").map((v) => parseFloat(v));
  return vals.map((v, i) => [i / (vals.length - 1), v]);
}

F.motion = () => {
  const rows = [
    ...Object.entries(tokens.motion.ease).map(([k, v]) => [`--ease-${k}`, v, tokens.motion.duration.slow, curveSvg(bezierPoints(v)), "cubic-bezier"]),
    ...Object.entries(tokens.motion.spring).map(([k, s]) => [`--spring-${k}`, s.linear, `${s.duration}ms`, curveSvg(linearPoints(s.linear)), `k ${s.stiffness} · c ${s.damping} · m ${s.mass}`]),
  ];
  return [
    hero("Foundations", "Motion", "Every state change animates, with tokens. Springs are defined physically and compiled to CSS <code>linear()</code> curves with their own settle time, so CSS transitions, WAAPI and View Transitions share one feel. Reduced motion collapses all of it."),
    section("play", "Curves", "Press play to run every curve over the same distance.", `<div class="n-card ds-panel"><div class="ds-split"><span class="t-caption t-tertiary">Easing and springs</span><button class="n-btn n-btn--sm" id="play-motion"><n-icon name="play"></n-icon>Play</button></div><div class="ds-motion" id="motion-rows">${rows.map(([n, e, d, svg, meta]) => `<div class="ds-motion__row"><span class="ds-stack" style="gap: 0"><code class="t-caption">${n}</code><span class="t-micro t-tertiary">${meta}</span></span><div class="ds-motion__track"><span class="ds-motion__ball" style="--ease: ${e}; --dur: ${d}"></span></div>${svg}<span class="t-caption t-tertiary t-num">${d}</span></div>`).join("")}</div></div>`),
    section("durations", "Durations", "", table(["Token", "Value", "Use"], [["instant", "Press down, colour on tap"], ["fast", "Hover, small colour changes"], ["base", "Most fades and cross-fades"], ["moderate", "Scrims, panels"], ["slow", "Larger moves, page sections"], ["slower", "Ring bursts, progress completion"], ["deliberate", "Loops: shimmer, live dot, indeterminate"]].map(([k, u]) => [`<code>--duration-${k}</code>`, tokens.motion.duration[k], u]))),
    section("springs", "Springs", "Use a spring whenever something moves or changes size. Use an ease for opacity and colour.", table(["Token", "Stiffness", "Damping", "Mass", "Settles", "Use"], [["snappy", "Press, indicators, toggles, chevrons"], ["smooth", "Panels, dialogs, list reorders, collapse"], ["bouncy", "Pops, checks, toasts entering, pins"], ["wobbly", "Likes, error shakes"], ["gentle", "Large surfaces, page transitions"]].map(([k, u]) => { const s = tokens.motion.spring[k]; return [`<code>--spring-${k}</code>`, s.stiffness, s.damping, s.mass, `${s.duration}ms`, u]; }))),
    section("stagger", "Stagger", "Lists enter one item after another, capped so long lists do not drag.", table(["Token", "Value"], Object.entries(tokens.motion.stagger).map(([k, v]) => [`<code>--stagger-${k}</code>`, v]))),
    section("map", "What animates how", "", table(["Interaction", "Property", "Token"], components.flatMap((c) => c.motion.map(([i, p, t]) => [`${c.name} · ${i}`, p, `<span class="ds-src">${t}</span>`])))),
    section("confetti", "Confetti", "Physics particles in the chart palette, launched from the element that completed. Only for completion moments.", table(["Yes", "No"], [["Finishing the last item of a checklist", "Saving a note"], ["Publishing", "Liking, following, copying"], ["A first: first workspace, first share", "Every upload. Only the batch."]])),
    section("reduced", "Reduced motion", "<code>prefers-reduced-motion: reduce</code> sets every duration token to 1ms, springs to linear, stagger to 0, and confetti off. Components need no special handling as long as they use tokens.", codeBlock(`@media (prefers-reduced-motion: reduce) {\n  :root {\n    --duration-fast: 1ms;\n    --spring-smooth: linear;\n    --spring-smooth-duration: 1ms;\n    --stagger-base: 0ms;\n  }\n}`)),
  ];
};

F.dataviz = () => [
  hero("Foundations", "Data viz", "Eight categorical slots in a fixed order, validated for colour-vision deficiency on both surfaces. Light mode has four slots under 3:1 contrast against white, so charts there always carry a legend or direct labels."),
  section("slots", "Categorical slots", "Assigned in order, never cycled. A ninth series folds into Other.", `<div class="ds-ramp" style="--n: 8">${Array.from({ length: 8 }, (_, i) => `<div style="--c: var(--chart-${i + 1}); --t: var(--gray-0)">${i + 1}</div>`).join("")}</div>${table(["Slot", "Value", "On chart surface"], Array.from({ length: 8 }, (_, i) => { const v = tokens.theme[theme()][`chart-${i + 1}`]; const r = contrast(v, tokens.theme[theme()]["chart-surface"], tokens.theme[theme()]["bg-app"]); return [`<code>--chart-${i + 1}</code>`, `<span class="ds-chipval"><i style="--c: ${v}"></i>${v}</span>`, `<span class="ds-ratio" data-pass="${r >= 3 ? "AA" : "fail"}">${r.toFixed(2)}</span>`]; }))}`),
  section("live", "Charts", "Hover for the crosshair tooltip. Two series get a legend.", `<div class="ds-grid" style="grid-template-columns: 2fr 1fr"><div class="n-card ds-panel"><span class="t-label t-strong">Notes created vs edited</span><div id="line-chart"></div></div><div class="n-card ds-panel"><span class="t-label t-strong">Notes by weekday</span><div id="bar-chart"></div></div></div>`),
  section("rules", "Rules", "", table(["Rule", "Detail"], [["One axis", "Never dual-axis. Two scales means two charts."], ["Legend for 2+ series", "Plus direct labels where four or fewer."], ["Status is not a series", "Success, warning and danger never colour data."], ["Thin marks", "2px lines, 4px rounded bar ends anchored to the baseline, 2px surface gaps between fills."], ["Text in text tokens", "Values and labels never wear the series colour."], ["Hover by default", "Crosshair on lines, per-mark tooltip on bars."]])),
];

F.content = () => [
  hero("Foundations", "Content", "How Noted talks. Short, plain, calm."),
  section("voice", "Voice", "", `<div class="ds-principles">${content.voice.map(([t, d], i) => `<div><span>0${i + 1}</span><span class="t-label t-strong">${t}</span><p>${d}</p></div>`).join("")}</div>`),
  section("rules", "Rules", "", table(["Rule", "Detail"], content.rules)),
];

F.accessibility = () => [
  hero("Foundations", "Accessibility", "Built in at the token and component level, so screens get it by default."),
  section("rules", "Commitments", "", table(["Area", "What we do"], accessibility)),
  section("keyboard", "Keyboard map", "Aggregated from every component page.", table(["Component", "Key", "Action"], components.flatMap((c) => c.a11y.keyboard.map(([k, a]) => [c.name, `<span class="n-kbd">${k}</span>`, a])))),
];

const P = {};
let patternsHtml;
async function patternTemplate(id) {
  patternsHtml ??= await fetch("/showcase/patterns.html").then((r) => r.text());
  const doc = new DOMParser().parseFromString(patternsHtml, "text/html");
  return doc.getElementById(`pattern-${id}`).innerHTML;
}
const patternIntro = {
  activity: ["Activity feed", "Glass icons mark the kind of event, avatars mark who. Comments open inline with a composer; the like button, menu and split button are live."],
  "knowledge-base": ["Knowledge base", "Workspace switcher, sidebar nav with a sliding indicator, a collapsible folder tree, folder tiles that fan on hover, and a selectable files table with a live count."],
  dashboard: ["Dashboard", "Stat tiles with rolling digits, two charts on the categorical palette, and a checklist that earns confetti only when the last item is ticked."],
};

function componentPage(c) {
  const toc = [["usage", "Usage"], c.anatomy && ["anatomy", "Anatomy"], c.variants.length && ["variants", "Variants"], c.sizes && ["sizes", "Sizes"], c.states && ["states", "States"], c.tokens.length && ["tokens", "Tokens"], ["motion", "Motion"], ["a11y", "Accessibility"], ["guidelines", "Guidelines"], ["code", "Code"]].filter(Boolean);
  const compTokens = c.tokens.flatMap((g) => Object.entries(tokens.component[g] ?? {}).map(([k, v]) => [g, k, v]));
  const out = [
    hero(`Components · ${c.group}`, c.name, c.summary, `<span class="n-tag" data-color="violet">${c.group}</span>${compTokens.length ? `<span class="n-tag" data-color="blue">${compTokens.length} component tokens</span>` : ""}<span class="n-tag" data-color="teal">${c.motion.length} motion specs</span>`),
    `<nav class="ds-toc" aria-label="On this page">${toc.map(([id, t]) => `<a href="#${id}" data-anchor>${t}</a>`).join("")}</nav>`,
    section("usage", "Usage", "", `<div class="ds-dodont"><div class="ds-dodont__do"><h4 class="t-label"><n-icon name="check-circle" data-size="sm"></n-icon>Use when</h4><ul>${c.when.map((w) => `<li>${w}</li>`).join("")}</ul></div><div class="ds-dodont__dont"><h4 class="t-label"><n-icon name="close" data-size="sm"></n-icon>Not for</h4><ul>${(c.whenNot.length ? c.whenNot : ["No exceptions."]).map((w) => `<li>${w}</li>`).join("")}</ul></div></div>`),
  ];
  if (c.anatomy) out.push(section("anatomy", "Anatomy", "Hover a part to outline it.", `<div class="ds-anatomy"><div class="ds-stage" data-anatomy>${c.anatomy.html}</div><div class="ds-parts">${c.anatomy.parts.map(([sel, name, d], i) => `<div data-part="${i}"><span class="ds-num">${i + 1}</span><div><b class="t-label">${name}</b><p>${d}</p></div></div>`).join("")}</div></div>`));
  if (c.variants.length) out.push(section("variants", "Variants", "", `<div class="ds-variants">${c.variants.map((v) => `<div class="ds-variant ${/table|accordion|dropzone|alert/.test(v.html.slice(0, 60)) || ["Sortable", "Single open", "Live"].includes(v.name) && /table|accordion|dropzone/.test(v.html) ? "ds-variant--wide" : ""}"><div class="ds-variant__demo">${v.html}</div><div class="ds-variant__meta"><span class="t-label">${v.name}</span>${v.note ? `<p>${v.note}</p>` : ""}</div></div>`).join("")}</div>`));
  if (c.sizes) {
    const g = c.tokens[0];
    out.push(section("sizes", "Sizes", "", `<div class="ds-stage">${c.sizes.map((s) => s[1]).join("")}</div>${table(["Size", "Class", ...c.sizes[0].slice(2).map((k) => k.replace(/-(xs|sm|md|lg|xl)$/, ""))], c.sizes.map(([name, html, ...keys]) => [name, `<code>${esc((html.match(/class="([^"]+)"/) ?? [])[1] ?? "")}</code>`, ...keys.map((k) => `<code>--${g}-${k}</code> <span class="ds-src t-num" data-var="--${g}-${k}"></span>`)]))}`));
  }
  if (c.states) {
    const rows = c.states.rows ?? [[c.name, ""]];
    out.push(section("states", "States", "Rendered with forced-state classes (<code>.is-hover</code>, <code>.is-active</code>, <code>.is-focus</code>, <code>.is-disabled</code>, <code>.is-invalid</code>) so every state is visible at once. Use them in docs and tests, never in product code.", `<div class="ds-matrix"><table><thead><tr><th></th>${c.states.cols.map(([l]) => `<th>${l}</th>`).join("")}</tr></thead><tbody>${rows.map(([rl, variant]) => `<tr><td>${rl}</td>${c.states.cols.map(([, cls, attrs = ""]) => `<td>${c.states.template.replace("{variant}", variant).replace("{cls}", cls).replace("{attrs}", attrs)}</td>`).join("")}</tr>`).join("")}</tbody></table></div>`));
  }
  if (compTokens.length) out.push(section("tokens", "Tokens", "Component tokens resolve to semantic or foundation tokens. Override them on a subtree to restyle one instance without forking the component. Values are live for the current theme.", table(["Token", "References", "Resolved"], compTokens.map(([g, k, v]) => [`<code>--${g}-${k}</code>`, `<span class="ds-src">${esc(v.source)}</span>`, `<span class="ds-chipval" data-resolve="--${g}-${k}"></span>`]))));
  out.push(section("motion", "Motion", "", table(["Interaction", "What moves", "Token"], c.motion.map(([i, p, t]) => [i, p, `<span class="ds-src">${t}</span>`]))));
  out.push(section("a11y", "Accessibility", esc(c.a11y.role), `${c.a11y.keyboard.length ? table(["Key", "Action"], c.a11y.keyboard.map(([k, a]) => [k.split(" / ").map((x) => `<span class="n-kbd">${x}</span>`).join(" "), a])) : ""}${c.a11y.notes.length ? `<ul class="ds-prose" style="padding-left: var(--space-5)">${c.a11y.notes.map((n) => `<li>${n}</li>`).join("")}</ul>` : ""}`));
  out.push(section("guidelines", "Guidelines", "", `<div class="ds-dodont"><div class="ds-dodont__do"><h4 class="t-label"><n-icon name="check-circle" data-size="sm"></n-icon>Do</h4><ul>${(c.do.length ? c.do : ["Follow the defaults."]).map((w) => `<li>${w}</li>`).join("")}</ul></div><div class="ds-dodont__dont"><h4 class="t-label"><n-icon name="close" data-size="sm"></n-icon>Don't</h4><ul>${(c.dont.length ? c.dont : ["Restyle it locally."]).map((w) => `<li>${w}</li>`).join("")}</ul></div></div>`));
  const sample = c.anatomy?.html ?? c.variants[0]?.html ?? "";
  out.push(section("code", "Code", "", codeBlock(pretty(sample))));
  return out;
}

function placePins(stageEl, parts) {
  const stage = stageEl.getBoundingClientRect();
  const placed = [];
  const leaves = [...stageEl.querySelectorAll("*")].filter((n) => !n.children.length || n.matches("svg, input, textarea") || [...n.childNodes].some((t) => t.nodeType === 3 && t.textContent.trim())).map((n) => n.getBoundingClientRect()).filter((b) => b.width && b.height).map((b) => [b.left - stage.left, b.top - stage.top, b.right - stage.left, b.bottom - stage.top]);
  const busy = (x, y) => leaves.some(([l, t, r, b]) => x + 11 > l && x - 11 < r && y + 11 > t && y - 11 < b) || placed.some(([px, py]) => Math.abs(px - x) < 22 && Math.abs(py - y) < 22);
  parts.forEach(([sel], i) => {
    let el;
    try {
      el = stageEl.querySelector(sel.replace(/\[([a-z-]+)=([^\]"]+)\]/g, '[$1="$2"]'));
    } catch {
      el = null;
    }
    if (!el) return;
    const r = el.getBoundingClientRect();
    // Float above the part, centred, so a pin never covers the component itself.
    // Float above the part, centred, never over visible content or another pin.
    const cx = r.left - stage.left + r.width / 2;
    const cy = r.top - stage.top - 14;
    let x = cx, y = cy;
    search: for (let dy = 0; dy < 160; dy += 8) for (const dx of [0, 24, -24, 48, -48, 72, -72]) if (!busy(cx + dx, cy - dy)) { x = cx + dx; y = cy - dy; break search; }
    placed.push([x, y]);
    stageEl.insertAdjacentHTML("beforeend", `<span class="ds-pin" style="left:${x}px; top:${y}px; animation-delay:${i * 40}ms">${i + 1}</span><span class="ds-pin-box" data-box="${i}" style="left:${r.left - stage.left - 3}px; top:${r.top - stage.top - 3}px; width:${r.width + 6}px; height:${r.height + 6}px"></span>`);
  });
}

function resolveTokens() {
  for (const el of document.querySelectorAll("[data-resolve]")) {
    const v = cssVar(el.dataset.resolve);
    const isColor = /^(#|rgb|hsl|color-mix)/.test(v);
    el.innerHTML = `${isColor ? `<i style="--c: ${esc(v)}"></i>` : ""}<span class="t-num">${esc(v || "—")}</span>`;
  }
  for (const el of document.querySelectorAll("[data-var]")) el.textContent = cssVar(el.dataset.var);
}

let charts = null;
function drawCharts() {
  const line = $("#line-chart");
  const bar = $("#bar-chart");
  if (!line && !bar) return;
  charts ??= { labels: ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"], created: [42, 58, 51, 74, 90, 86, 104, 118, 112, 136, 149, 171], edited: [30, 36, 44, 49, 61, 70, 66, 81, 95, 92, 110, 124], weekday: [148, 196, 210, 188, 164, 62, 48] };
  if (line) lineChart(line, { labels: charts.labels, series: [{ name: "Created", values: charts.created, color: cssVar("--chart-1") }, { name: "Edited", values: charts.edited, color: cssVar("--chart-2") }] });
  if (bar) barChart(bar, { labels: ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"], values: charts.weekday, color: cssVar("--chart-1"), name: "Notes" });
}

function afterRender(kind, id) {
  hydrate(document);
  hydrateWidgets(document);
  resolveTokens();
  drawCharts();
  if (kind === "components") {
    const c = components.find((x) => x.id === id);
    const stage = $("[data-anatomy]");
    if (stage && c.anatomy) {
      const go = () => placePins(stage, c.anatomy.parts);
      customElements.whenDefined("n-icon").then(() => requestAnimationFrame(() => requestAnimationFrame(go)));
      const wrap = stage.closest(".ds-anatomy");
      wrap.addEventListener("pointerover", (e) => {
        const part = e.target.closest("[data-part]");
        wrap.toggleAttribute("data-hover", Boolean(part));
        wrap.querySelectorAll(".ds-pin-box").forEach((b) => b.toggleAttribute("data-on", part && b.dataset.box === part.dataset.part));
      });
      wrap.addEventListener("pointerleave", () => wrap.removeAttribute("data-hover"));
    }
  }
  if (id === "typography") {
    const r = $("#wght");
    r.addEventListener("input", () => {
      $("#wght-out").style.fontWeight = r.value;
      $("#wght-val").textContent = r.value;
    });
  }
  if (id === "iconography") {
    $("#icon-filter").addEventListener("input", (e) => {
      const q = e.target.value.trim().toLowerCase();
      for (const b of $("#icon-grid").children) b.hidden = q && !b.dataset.name.includes(q);
    });
  }
  if (id === "motion") {
    $("#play-motion").addEventListener("click", () => {
      const box = $("#motion-rows");
      box.style.setProperty("--track", `${box.querySelector(".ds-motion__track").offsetWidth}px`);
      box.toggleAttribute("data-run");
    });
  }
  if (id === "knowledge-base") fillFiles();
  if (id === "dashboard") {
    ticker($("#stat-hours"), "000");
    ticker($("#stat-notes"), "0,000");
    ticker($("#stat-editors"), "00");
    setTimeout(() => {
      ticker($("#stat-hours"), "128");
      ticker($("#stat-notes"), "4,182");
      ticker($("#stat-editors"), "36");
    }, 300);
    $("#reroll")?.addEventListener("click", () => {
      const jitter = (a) => a.map((v) => Math.max(8, Math.round(v * (0.75 + Math.random() * 0.5))));
      charts.created = jitter(charts.created);
      charts.edited = jitter(charts.edited);
      charts.weekday = jitter(charts.weekday);
      drawCharts();
      ticker($("#stat-notes"), (charts.created.reduce((a, b) => a + b, 0) * 3).toLocaleString("en"));
    });
    $("#chart-slots").innerHTML = Array.from({ length: 8 }, (_, i) => `<div style="--c: var(--chart-${i + 1}); --t: var(--gray-0)">${i + 1}</div>`).join("");
  }
}

function fillFiles() {
  const people = [["usr_A92KLM", "priya.shah"], ["usr_ZQ55PX", "leo.marquez"], ["usr_P0LL4R", "hana.kim"], ["usr_3M9XQ1", "ben.okafor"]];
  const files = [["Welcome-Pack-2026.pdf", "file-text", 0, "2.4 MB"], ["H2-Strategy-Brief.doc", "file-text", 1, "860 KB"], ["Employee-Policies.pdf", "file-text", 2, "1.1 MB"], ["Retention-Report.xls", "chart", 0, "318 KB"], ["Moodboard-Final.png", "image", 3, "6.7 MB"]];
  $("#files-body").innerHTML = files
    .map(([name, ic, p, size], i) => `<tr style="--i:${i}" aria-selected="false"><td><label class="n-checkbox" aria-label="Select ${name}"><input type="checkbox" /><span class="n-checkbox__box"><span class="n-checkbox__dash"></span><svg viewBox="0 0 24 24"><path class="n-check-draw" d="M5 12.5l4.5 4.5L19 7.5"/></svg></span></label></td><td><span class="ds-row" style="gap: var(--space-2-5); flex-wrap: nowrap">${icon(ic, { size: "sm" })}${name}</span></td><td><span class="ds-row" style="gap: var(--space-2); flex-wrap: nowrap"><n-avatar seed="${people[p][0]}" data-size="sm"></n-avatar><span class="t-secondary">${people[p][1]}</span></span></td><td class="t-num t-tertiary" style="text-align: end">${size}</td></tr>`)
    .join("");
}

async function render() {
  const [, kind = "foundations", id = "overview"] = location.hash.match(/^#\/([a-z]+)\/([a-z0-9-]+)/) ?? [];
  const page = pages.find((p) => p.kind === kind && p.id === id) ?? pages[0];
  let parts;
  if (page.kind === "foundations") parts = F[page.id]();
  else if (page.kind === "components") parts = componentPage(components.find((c) => c.id === page.id));
  else {
    const [t, d] = patternIntro[page.id];
    parts = [hero("Patterns", t, d), await patternTemplate(page.id)];
  }
  const el = $("#page");
  el.innerHTML = parts.join("");
  const idx = pages.indexOf(page);
  const prev = pages[idx - 1];
  const next = pages[idx + 1];
  $("#pager").innerHTML = `${prev ? `<a href="${href(prev)}"><span class="t-caption t-tertiary">Previous</span><span class="t-label">${prev.name}</span></a>` : "<span></span>"}${next ? `<a href="${href(next)}"><span class="t-caption t-tertiary">Next</span><span class="t-label">${next.name}</span></a>` : ""}`;
  $("#crumbs").innerHTML = `<a href="#/foundations/overview">Docs</a><n-icon name="chevron-right" variant="normal" data-size="xs"></n-icon><span>${page.section}</span><n-icon name="chevron-right" variant="normal" data-size="xs"></n-icon><span aria-current="page">${page.name}</span>`;
  document.querySelectorAll("#side-nav .n-nav__item").forEach((a) => (a.getAttribute("data-page") === `${page.kind}/${page.id}` ? a.setAttribute("aria-current", "page") : a.removeAttribute("aria-current")));
  document.title = `${page.name} · Noted Design System`;
  window.scrollTo({ top: 0 });
  afterRender(page.kind, page.id);
}

buildNav();
buildCommand();
init();
render();

addEventListener("hashchange", render);
document.addEventListener("click", (e) => {
  const a = e.target.closest("a[data-anchor]");
  if (!a) return;
  e.preventDefault();
  document.getElementById(a.getAttribute("href").slice(1))?.scrollIntoView({ behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
});

$("#icon-style").addEventListener("n-change", (e) => setIconStyle(e.detail.value));
$("#avatar-style").addEventListener("n-change", (e) => {
  document.body.dataset.avatarStyle = e.detail.value;
  document.querySelectorAll("n-avatar").forEach((a) => a.render());
});
$("#theme-toggle").addEventListener("click", async (e) => {
  const next = theme() === "dark" ? "light" : "dark";
  await switchTheme(next, e);
  $("#theme-icon").setAttribute("name", next === "dark" ? "sun" : "moon");
  const [, kind, id] = location.hash.match(/^#\/([a-z]+)\/([a-z0-9-]+)/) ?? [];
  if (kind === "foundations" && ["color", "dataviz"].includes(id)) render();
  else {
    resolveTokens();
    drawCharts();
  }
});
let resizeT;
addEventListener("resize", () => {
  clearTimeout(resizeT);
  resizeT = setTimeout(drawCharts, 150);
});
