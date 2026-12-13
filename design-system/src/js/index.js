import { defineIcons } from "./icons.js";
import { defineAvatars } from "./avatar.js";
import { initInteractions } from "./interactions.js";

export * from "./icons.js";
export * from "./avatar.js";
export * from "./motion.js";
export * from "./charts.js";
export { toast, runButton, initInteractions } from "./interactions.js";
export { tokens } from "./tokens.js";

export function init(root = document) {
  defineIcons();
  defineAvatars();
  initInteractions(root);
}
