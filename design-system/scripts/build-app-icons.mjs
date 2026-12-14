// Writes the Rune icons the desktop app uses into crates/omarki-app/assets/icons, from the same
// semantic names as src/js/icons.js. GPUI paints an SVG as a one-colour mask, so each duotone icon
// is split in two: <name>.svg (stroke and ink, drawn at currentColor) and <name>.tone.svg (the tone,
// drawn at currentColor mixed by --icon-tone-mix).
import { mkdirSync, writeFileSync, copyFileSync, readdirSync, rmSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { buildSvg, getIconById } from "runeicons";

globalThis.HTMLElement ??= class {};
const { ICON_NAMES } = await import("../src/js/icons.js");

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const out = join(root, "..", "crates", "omarki-app", "assets", "icons");
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

const STROKE = /#A4A5A6/gi;
const TONE = /#(DDDDDD|D9D9D9|F3F3F3)/gi;
const INK = /#1C1F21/gi;
const SOLID = "#000000";

// One meaning per glyph: two names on the same Rune id is a build error.
for (const k of [0, 1]) {
  const seen = new Map();
  for (const [name, ids] of Object.entries(ICON_NAMES)) {
    const id = ids[k];
    if (id && seen.has(id)) throw new Error(`"${name}" and "${seen.get(id)}" both use ${id}`);
    if (id) seen.set(id, name);
  }
}

let count = 0;
mkdirSync(join(out, "glass"), { recursive: true });
for (const [name, [, glass]] of Object.entries(ICON_NAMES)) {
  // Glass is full colour, for feature moments (empty states, onboarding): drawn as an image, unchanged.
  if (!glass || /sparkle/i.test(name) || /sparkle/i.test(glass)) continue;
  const entry = getIconById(glass);
  if (!entry) throw new Error(`runeicons has no "${glass}" for "${name}"`);
  const type = Object.keys(entry.variants).includes("glass") ? "glass" : Object.keys(entry.variants)[0];
  writeFileSync(join(out, "glass", `${name}.svg`), buildSvg(entry, type, {}));
  count++;
}
for (const [name, [base]] of Object.entries(ICON_NAMES)) {
  if (!base || /sparkle/i.test(name) || /sparkle/i.test(base)) continue;
  const entry = getIconById(base);
  if (!entry) throw new Error(`runeicons has no "${base}" for "${name}"`);
  if (!entry.variants.duotone) throw new Error(`"${name}" (${base}) has no duotone variant`);
  const svg = buildSvg(entry, "duotone", {});
  {
    writeFileSync(join(out, `${name}.svg`), svg.replace(TONE, "none").replace(STROKE, SOLID).replace(INK, SOLID));
    writeFileSync(join(out, `${name}.tone.svg`), svg.replace(STROKE, "none").replace(INK, "none").replace(TONE, SOLID));
  }
  count++;
}
copyFileSync(join(root, "node_modules", "runeicons", "LICENSE"), join(out, "LICENSE-runeicons"));
console.log(`${count} icons, ${readdirSync(out).length - 2 + readdirSync(join(out, "glass")).length} files -> ${out}`);
