import { createAvatar } from "../vendor/inkfolk/generate.js";

export const AVATAR_STYLES = ["folk", "ink"];
export const DEFAULT_AVATAR_STYLE = "folk";

const cache = new Map();

// Inkfolk's "sparkle" extra draws two four-point stars. Never a sparkle, anywhere: drop them. The
// desktop port does the same, so a seed gives the same avatar on both.
const SPARKLE = /<g transform="translate\(132 26\) scale\(1\.2\)">.*?<\/g><g transform="translate\(24 46\) scale\(0\.7\)">.*?<\/g>/;

export function avatarSvg(seed, { style = DEFAULT_AVATAR_STYLE, shape = "circle", motion = false } = {}) {
  if (!seed) throw new Error("Avatars are seeded by a stable user ID, never by a name or email.");
  const key = `${seed}|${style}|${shape}|${motion}`;
  if (!cache.has(key)) cache.set(key, createAvatar({ style, seed: String(seed), shape, motion, size: 160 }).replace(SPARKLE, ""));
  return cache.get(key);
}

class NAvatar extends HTMLElement {
  static observedAttributes = ["seed", "styleset", "shape", "motion"];

  connectedCallback() {
    this.classList.add("n-avatar");
    if (!this.hasAttribute("role")) this.setAttribute("role", "img");
    this.render();
  }

  attributeChangedCallback() {
    if (this.isConnected) this.render();
  }

  render() {
    const seed = this.getAttribute("seed");
    if (!seed) return;
    const style = this.getAttribute("styleset") || this.closest("[data-avatar-style]")?.dataset.avatarStyle || DEFAULT_AVATAR_STYLE;
    const shape = this.getAttribute("shape") || "circle";
    if (shape === "rounded") this.dataset.shape = "rounded";
    this.innerHTML = avatarSvg(seed, { style, shape, motion: this.hasAttribute("motion") });
    const svg = this.firstElementChild;
    svg?.removeAttribute("width");
    svg?.removeAttribute("height");
    svg?.setAttribute("aria-hidden", "true");
    if (this.getAttribute("label")) this.setAttribute("aria-label", this.getAttribute("label"));
  }
}

export function defineAvatars() {
  if (!customElements.get("n-avatar")) customElements.define("n-avatar", NAvatar);
}
