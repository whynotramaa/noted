import { buildSvg, getIconById } from "runeicons";

export const ICON_STYLES = ["normal", "duotone", "fill", "pixelated"];
export const DEFAULT_ICON_STYLE = "duotone";

const BLOCKED = /sparkle/i;

export const CONTROL_ICONS = new Set([
  "search", "close", "plus", "minus", "check", "more", "menu", "filter", "link", "copy", "paperclip", "external",
  "chevron-down", "chevron-up", "chevron-left", "chevron-right",
  "arrow-left", "arrow-right", "arrow-up-right", "arrow-down", "arrow-up", "arrow-up-down", "refresh",
]);

export const ICON_NAMES = {
  home: ["tools-house", "glass-home-round-door-2"],
  search: ["tools-search", "glass-magnifying-glass-2"],
  settings: ["tools-settings", "glass-settings-gear-1-2"],
  sliders: ["metrics-sliders-horizontal", "glass-settings-slider-hor-4"],
  bell: [null, "glass-bell-2-2"],
  "bell-off": ["tools-bell-off", "glass-bell-off-2"],
  folder: ["documents-folder", "glass-folder"],
  "folder-open": ["documents-folder-open", "glass-folder-1"],
  "folder-plus": ["documents-folder-plus", "glass-folder-upload"],
  folders: ["documents-folders", "glass-folder-2"],
  file: ["documents-file", "glass-file-bend"],
  "file-text": ["documents-file-text", "glass-file-text"],
  "file-image": ["documents-file-image", "glass-file-bend-2"],
  "file-plus": ["documents-file-plus", "glass-file-bend-3"],
  "file-down": ["documents-file-down", "glass-file-download"],
  library: ["documents-library", null],
  book: ["documents-book-bookmark", null],
  clipboard: ["documents-clipboard-list", "glass-clipboard"],
  image: ["playback-image", "glass-mountain"],
  images: ["playback-images", "glass-mountain-2"],
  inbox: ["documents-inbox", "glass-archive"],
  archive: ["documents-archive", "glass-archive-1"],
  paperclip: ["documents-paperclip", null],
  save: ["documents-save", "glass-floppy-disk-save"],
  mail: ["messaging-mail", "glass-email"],
  send: ["messaging-send", "glass-send"],
  comment: ["messaging-message-circle", "glass-bubble"],
  chat: ["messaging-message-square-text", "glass-bubble-2"],
  "comment-alert": ["messaging-message-circle-warning", "glass-bubble-alert-1"],
  heart: ["tools-heart", "glass-heart-2-2"],
  star: ["tools-star", "glass-star-4"],
  bookmark: ["tools-bookmark", "glass-bookmark"],
  flag: ["tools-flag", "glass-flag-1-2"],
  trash: ["tools-trash-2", "glass-trash-can"],
  edit: ["tools-pencil", "glass-pencil"],
  share: ["tools-share-2", "glass-share-arrow-down"],
  filter: ["tools-list-filter", "glass-filter-1-2"],
  funnel: ["tools-funnel", null],
  pin: ["tools-map-pin", "glass-map-pin-2"],
  copy: ["code-copy", null],
  link: ["code-link", "glass-chain-link-3-1"],
  code: ["code-code", "glass-code"],
  terminal: ["code-terminal", "glass-console"],
  branch: ["code-git-branch", null],
  plus: ["indicators-plus", null],
  minus: ["indicators-minus", null],
  close: ["indicators-x", "glass-circle-x-1"],
  check: ["indicators-check", "glass-square-check-2"],
  "check-circle": ["indicators-circle-check", "glass-circle-check-1"],
  alert: ["indicators-triangle-alert", "glass-exclamation-triangle-1"],
  info: ["indicators-info", "glass-circle-info-1"],
  error: ["indicators-circle-x", "glass-circle-x-1"],
  help: ["indicators-circle-question-mark", "glass-circle-questionmark-1"],
  external: ["indicators-square-arrow-out-up-right", null],
  "chevron-down": ["arrows-chevron-down", null],
  "chevron-up": ["arrows-chevron-up", null],
  "chevron-left": ["arrows-chevron-left", null],
  "chevron-right": ["arrows-chevron-right", null],
  "arrow-left": ["arrows-arrow-left", "glass-back-2"],
  "arrow-right": ["arrows-arrow-right", null],
  "arrow-up-right": ["arrows-arrow-up-right", null],
  "arrow-down": ["arrows-arrow-down", null],
  "arrow-up": ["arrows-arrow-up", null],
  "arrow-up-down": ["arrows-arrow-up-down", null],
  more: ["layouts-grip-horizontal", "glass-circle-dots-center-1-2"],
  grip: ["layouts-grip-vertical", null],
  menu: ["layouts-menu", null],
  grid: ["layouts-grid-2x2", null],
  kanban: ["layouts-kanban", null],
  columns: ["layouts-columns-3", null],
  layers: ["layouts-layers-2", null],
  sidebar: ["layouts-panel-left", null],
  chart: ["metrics-chart-bar", "glass-chart-4-2"],
  "chart-line": ["metrics-chart-line", "glass-chart-5-2"],
  "chart-area": ["metrics-chart-area", null],
  pie: ["metrics-chart-pie", "glass-pie-chart-1-2"],
  activity: ["metrics-activity", null],
  trending: ["metrics-trending-up", null],
  users: ["identity-users", "glass-people-2"],
  user: ["indicators-circle-user", "glass-circle-person"],
  "user-plus": ["identity-user-plus", "glass-user-add-right-2"],
  "user-settings": ["identity-user-cog", "glass-user-settings-2"],
  lock: ["identity-lock", "glass-lock-1"],
  unlock: ["identity-lock-open", "glass-unlocked-2"],
  shield: ["identity-shield-check", "glass-shield-check-1"],
  login: ["identity-log-in", null],
  logout: ["identity-log-out", null],
  calendar: ["schedule-calendar", "glass-calender-5-2"],
  clock: ["schedule-clock", "glass-clock-1"],
  history: ["schedule-history", "glass-history-2"],
  refresh: ["schedule-refresh-cw", null],
  repeat: ["schedule-repeat", null],
  download: ["nature-cloud-download", "glass-cloud-download"],
  upload: ["nature-cloud-upload", "glass-folder-upload"],
  cloud: ["nature-cloud", "glass-cloud-2"],
  zap: ["other-zap", "glass-zap-2"],
  puzzle: ["other-puzzle", null],
  globe: ["other-globe", "glass-earth-2"],
  sun: ["nature-sun", "glass-sunrise-2"],
  moon: ["nature-moon", "glass-moon-2"],
  eye: ["senses-eye", "glass-eye-open-1"],
  "eye-off": ["senses-eye-off", null],
  "thumbs-up": ["senses-thumbs-up", "glass-thumbs-up"],
  pointer: ["senses-pointer", "glass-pointer"],
  tag: ["money-tag", "glass-tag"],
  gift: ["money-gift", "glass-gift"],
  wallet: ["money-wallet", "glass-wallet"],
  play: ["playback-play", "glass-play-2"],
  pause: ["playback-pause", "glass-pause-2"],
  mic: ["playback-mic", "glass-microphone-2"],
  video: ["playback-video", "glass-video-2"],
  camera: ["playback-camera", "glass-camera-1-2"],
  phone: ["messaging-phone", "glass-telephone"],
  server: ["code-server", "glass-server"],
  compass: ["code-compass", "glass-compass-round-2"],
  // Studio tools and canvas.
  undo: ["arrows-rotate-ccw", null],
  redo: ["arrows-rotate-cw", null],
  frame: ["layouts-layout-grid", null],
  rectangle: ["indicators-square-stop", null],
  ellipse: ["indicators-circle-dot", null],
  text: ["messaging-message-square-text", "glass-file-text"],
  hand: ["senses-hand", null],
  move: ["arrows-move", null],
  scissors: ["tools-scissors", null],
  "hug-x": ["arrows-unfold-horizontal", null],
  "hug-y": ["arrows-unfold-vertical", null],
  "panel-left": ["layouts-panel-left", null],
  "panel-right": ["layouts-panel-right-close", null],
  "panel-bottom": ["layouts-panel-bottom", null],
  component: ["other-puzzle", null],
};

const DUOTONE_STROKE = /#A4A5A6/gi;
const TONE = /#(DDDDDD|D9D9D9|F3F3F3)/gi;
const INK = /#1C1F21/gi;

function themable(svg, style) {
  if (style === "duotone")
    return svg.replace(DUOTONE_STROKE, "var(--ri-stroke)").replace(TONE, "var(--ri-tone)").replace(INK, "var(--ri-ink)");
  if (style === "fill")
    return svg.replace(TONE, "currentColor").replace(DUOTONE_STROKE, "currentColor").replace(INK, "var(--ri-cut, var(--bg-app))");
  return svg;
}

export function resolveIconId(name, style) {
  if (BLOCKED.test(name)) return null;
  const alias = ICON_NAMES[name];
  if (alias) return style === "glass" ? alias[1] : alias[0] ?? alias[1];
  return name;
}

export function currentIconStyle(el) {
  const scoped = el?.closest?.("[data-icon-style]")?.getAttribute("data-icon-style");
  const style = scoped || document.documentElement.dataset.iconStyle || DEFAULT_ICON_STYLE;
  return ICON_STYLES.includes(style) ? style : DEFAULT_ICON_STYLE;
}

const cache = new Map();

export function iconSvg(name, { variant, title } = {}) {
  let style = variant ?? DEFAULT_ICON_STYLE;
  if ((style === "duotone" || style === "fill") && CONTROL_ICONS.has(name)) style = "normal";
  const id = resolveIconId(name, style);
  if (!id || BLOCKED.test(id)) return "";
  const key = `${id}|${style}|${title ?? ""}`;
  if (cache.has(key)) return cache.get(key);
  const entry = getIconById(id);
  let type = id.startsWith("glass-") ? "glass" : style;
  if (entry && !entry.variants[type]) type = ["duotone", "normal", "fill", "pixelated", "glass"].find((t) => entry.variants[t]);
  const raw = entry ? buildSvg(entry, type, title ? { title } : {}) : null;
  if (!raw) {
    console.warn(`[n-icon] unknown icon "${name}"`);
    return "";
  }
  const svg = themable(raw, type);
  cache.set(key, svg);
  return svg;
}

export function icon(name, options = {}) {
  const { size, tone, variant, title } = options;
  const attrs = [`class="n-icon"`, `data-name="${name}"`];
  if (size) attrs.push(`data-size="${size}"`);
  if (tone) attrs.push(`data-tone="${tone}"`);
  return `<span ${attrs.join(" ")}>${iconSvg(name, { variant, title })}</span>`;
}

class NIcon extends HTMLElement {
  static observedAttributes = ["name", "variant", "label"];

  connectedCallback() {
    this.classList.add("n-icon");
    this.render();
  }

  attributeChangedCallback() {
    if (this.isConnected) this.render();
  }

  render() {
    const variant = this.getAttribute("variant") || currentIconStyle(this);
    this.innerHTML = iconSvg(this.getAttribute("name") || "", { variant, title: this.getAttribute("label") || undefined });
  }
}

export function setIconStyle(style) {
  if (!ICON_STYLES.includes(style)) throw new Error(`Icon style must be one of ${ICON_STYLES.join(", ")}`);
  document.documentElement.dataset.iconStyle = style;
}

export function defineIcons() {
  if (customElements.get("n-icon")) return;
  customElements.define("n-icon", NIcon);
  new MutationObserver(() => {
    for (const el of document.querySelectorAll("n-icon:not([variant])")) el.render();
  }).observe(document.documentElement, { attributes: true, attributeFilter: ["data-icon-style"], subtree: true });
}
