import { tokens } from "./tokens.js";

export const reducedMotion = () => matchMedia("(prefers-reduced-motion: reduce)").matches;

const cssVar = (name, el = document.documentElement) => getComputedStyle(el).getPropertyValue(name).trim();

export function spring(name = "smooth") {
  const s = tokens.motion.spring[name];
  return reducedMotion() ? { easing: "linear", duration: 1 } : { easing: s.linear, duration: s.duration };
}

export function animate(el, keyframes, { spring: springName, duration, easing, delay = 0, fill = "both" } = {}) {
  const timing = springName ? spring(springName) : { duration: reducedMotion() ? 1 : duration ?? 200, easing: easing ?? tokens.motion.ease.standard };
  return el.animate(keyframes, { ...timing, delay, fill });
}

export function flip(elements, mutate, { springName = "smooth" } = {}) {
  const list = [...elements];
  const before = new Map(list.map((el) => [el, el.getBoundingClientRect()]));
  mutate();
  for (const el of list) {
    if (!el.isConnected) continue;
    const a = before.get(el);
    const b = el.getBoundingClientRect();
    const dx = a.left - b.left;
    const dy = a.top - b.top;
    if (!dx && !dy) continue;
    animate(el, [{ translate: `${dx}px ${dy}px` }, { translate: "0 0" }], { spring: springName, fill: "none" });
  }
}

export async function morph(update, { types } = {}) {
  if (!document.startViewTransition || reducedMotion()) {
    update();
    return;
  }
  const t = types ? document.startViewTransition({ update, types }) : document.startViewTransition(update);
  await t.finished.catch(() => {});
}

export async function switchTheme(next, event) {
  const root = document.documentElement;
  const apply = () => {
    root.dataset.theme = next;
  };
  if (!document.startViewTransition || reducedMotion()) return apply();
  const x = event?.clientX ?? innerWidth / 2;
  const y = event?.clientY ?? 0;
  const r = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  const t = document.startViewTransition(apply);
  await t.ready;
  root.animate(
    { clipPath: [`circle(0px at ${x}px ${y}px)`, `circle(${r}px at ${x}px ${y}px)`] },
    { duration: 620, easing: tokens.motion.ease.emphasized, pseudoElement: "::view-transition-new(root)" },
  );
}

export function bump(el) {
  el.removeAttribute("data-bump");
  void el.offsetWidth;
  el.setAttribute("data-bump", "");
}

export function ticker(el, value) {
  const text = String(value);
  if (el.dataset.value === text && el.childElementCount) return;
  const prev = el.dataset.value ?? "";
  el.dataset.value = text;
  el.classList.add("n-ticker");
  el.setAttribute("aria-label", text);
  const chars = [...text];
  const shape = (s) => s.replace(/\d/g, "0");
  if (shape(prev) !== shape(text)) {
    el.innerHTML = chars
      .map((c) =>
        /\d/.test(c)
          ? `<span class="n-ticker__digit" aria-hidden="true"><span class="n-ticker__reel">${"0123456789".split("").map((d) => `<span>${d}</span>`).join("")}</span></span>`
          : `<span aria-hidden="true">${c}</span>`,
      )
      .join("");
    void el.offsetWidth;
  }
  [...el.children].forEach((node, i) => {
    const c = chars[i];
    const reel = node.querySelector(".n-ticker__reel");
    if (reel) {
      reel.style.setProperty("--d", c);
      reel.style.setProperty("--i", chars.length - i);
    } else node.textContent = c;
  });
}

const PALETTE_VARS = ["--chart-1", "--chart-2", "--chart-3", "--chart-4", "--chart-5", "--chart-7", "--pink-400", "--violet-300"];

export function confetti(origin, { count = 48, spread = 70, angle = 90, velocity = 11, gravity = 0.32, drag = 0.985, colors, shapes = ["rect", "strip", "circle"] } = {}) {
  if (reducedMotion()) return Promise.resolve();
  let x;
  let y;
  if (origin instanceof Element) {
    const r = origin.getBoundingClientRect();
    x = r.left + r.width / 2;
    y = r.top + r.height / 2;
  } else ({ x = innerWidth / 2, y = innerHeight / 2 } = origin ?? {});
  const palette = colors ?? PALETTE_VARS.map((v) => cssVar(v)).filter(Boolean);
  const layer = document.createElement("div");
  layer.className = "n-confetti";
  layer.setAttribute("aria-hidden", "true");
  document.body.append(layer);

  const parts = Array.from({ length: count }, () => {
    const el = document.createElement("i");
    const shape = shapes[(Math.random() * shapes.length) | 0];
    const size = 5 + Math.random() * 5;
    el.style.setProperty("--c", palette[(Math.random() * palette.length) | 0]);
    el.style.setProperty("--w", `${shape === "strip" ? size * 0.5 : size}px`);
    el.style.setProperty("--h", `${shape === "strip" ? size * 2.2 : shape === "circle" ? size : size * 1.4}px`);
    el.style.setProperty("--r", shape === "circle" ? "50%" : "2px");
    layer.append(el);
    const a = ((angle + (Math.random() - 0.5) * spread) * Math.PI) / 180;
    const v = velocity * (0.55 + Math.random() * 0.6);
    return {
      el,
      x,
      y,
      vx: Math.cos(a) * v,
      vy: -Math.sin(a) * v,
      rot: Math.random() * 360,
      vr: (Math.random() - 0.5) * 22,
      tilt: Math.random() * Math.PI,
      vt: 0.08 + Math.random() * 0.12,
      life: 0,
      ttl: 90 + Math.random() * 50,
    };
  });

  return new Promise((resolve) => {
    let last = performance.now();
    const frame = (now) => {
      const k = Math.min(2, (now - last) / 16.67);
      last = now;
      let alive = 0;
      for (const p of parts) {
        p.life += k;
        if (p.life > p.ttl) {
          p.el.style.opacity = "0";
          continue;
        }
        alive++;
        p.vx *= drag ** k;
        p.vy = p.vy * drag ** k + gravity * k;
        p.x += p.vx * k;
        p.y += p.vy * k;
        p.rot += p.vr * k;
        p.tilt += p.vt * k;
        const fade = Math.min(1, (p.ttl - p.life) / 24);
        p.el.style.opacity = String(fade);
        p.el.style.transform = `translate3d(${p.x}px, ${p.y}px, 0) rotate(${p.rot}deg) scaleY(${Math.cos(p.tilt).toFixed(3)})`;
      }
      if (alive) requestAnimationFrame(frame);
      else {
        layer.remove();
        resolve();
      }
    };
    requestAnimationFrame(frame);
  });
}

export function burst(origin, options = {}) {
  return confetti(origin, { count: 14, spread: 360, velocity: 5, gravity: 0.12, shapes: ["circle"], ...options });
}
