import { defineIcons } from "./icons.js";
import { defineAvatars } from "./avatar.js";
import { initInteractions } from "./interactions.js";
import { initWidgets } from "./widgets.js";

export * from "./icons.js";
export * from "./avatar.js";
export * from "./motion.js";
export * from "./charts.js";
export { toast, runButton, initInteractions, hydrate } from "./interactions.js";
export { initWidgets, hydrateWidgets, openCommand } from "./widgets.js";
export { tokens } from "./tokens.js";

export function init(root = document) {
  defineIcons();
  defineAvatars();
  initInteractions(root);
  initWidgets(root);
}
