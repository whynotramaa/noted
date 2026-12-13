import { hashSeed } from "./hash.js";
export const shapes = ["circle", "rounded", "square"];
export const validColor = /^#[0-9a-fA-F]{6}$/;
import { dice, humanOptions, paper, portrait, } from "./illustrations.js";
export const styles = [
    {
        id: "folk",
        name: "Folks",
        category: "People",
        options: humanOptions,
        description: "Color portraits with mix-and-match hair, expressions and eyewear.",
    },
    {
        id: "ink",
        name: "Ink",
        category: "People",
        options: humanOptions,
        description: "Black ink portraits on soft colored paper.",
    },
].map((item) => ({
    ...item,
    options: item.options,
    author: "Inkfolk",
    license: "MIT",
    transparent: true,
    animated: true,
    backdrop: true,
}));
export const styleIds = styles.map((s) => s.id);
export function getStyle(id) {
    const entry = styles.find((s) => s.id === id);
    if (!entry)
        throw new Error("Unknown style. See /api/styles for available styles.");
    return entry;
}
export function validate(input) {
    if (!input || typeof input !== "object")
        throw new Error("Expected avatar settings.");
    const { style, seed, shape = "circle", size = 512, rotate = 0, scale = 100, flip = false, traits = {}, } = input;
    const info = getStyle(style);
    const motion = input.motion ?? info.animated;
    if (typeof seed !== "string" || !seed.trim() || seed.length > 128)
        throw new Error("Use a non-empty seed up to 128 characters.");
    if (!shapes.includes(shape))
        throw new Error("Invalid shape.");
    if (typeof flip !== "boolean" || typeof motion !== "boolean")
        throw new Error("Use a boolean for flip and motion.");
    if (motion && !info.animated)
        throw new Error("This style is static.");
    for (const [name, value, low, high] of [
        ["size", size, 16, 2048],
        ["rotate", rotate, -180, 180],
        ["scale", scale, 50, 150],
    ]) {
        if (!Number.isInteger(value) || value < low || value > high)
            throw new Error(`${name} must be an integer between ${low} and ${high}.`);
    }
    const background = input.background;
    if (background !== undefined &&
        (!info.backdrop ||
            typeof background !== "string" ||
            !(validColor.test(background) ||
                (background === "transparent" && info.transparent))))
        throw new Error("Use a supported background color (#RRGGBB or transparent).");
    if (!traits || typeof traits !== "object" || Array.isArray(traits))
        throw new Error("Invalid style options.");
    for (const [key, value] of Object.entries(traits)) {
        if (!Object.hasOwn(info.options, key) || !info.options[key].includes(value))
            throw new Error(`Invalid ${key} for ${style}. Options: ${JSON.stringify(info.options)}`);
    }
    return {
        style,
        seed: seed.trim(),
        size,
        shape,
        flip,
        rotate,
        scale,
        motion,
        traits,
        background,
    };
}
export function parseSettings(style, params) {
    const o = { style, seed: params.get("seed") ?? "Alex", traits: {} };
    for (const [key, v] of params) {
        if (key === "shape")
            o.shape = v;
        else if (key === "flip" || key === "motion") {
            if (!["true", "false", "on", "off"].includes(v))
                throw new Error("Expected true or false.");
            o[key] = ["true", "on"].includes(v);
        }
        else if (key === "size" || key === "scale" || key === "rotate")
            o[key] = v.trim() ? Number(v) : NaN;
        else if (key === "background")
            o.background = /^[a-f0-9]{6}$/i.test(v) ? "#" + v : v;
        else if (!["seed", "style", "download", "format"].includes(key)) {
            if (!Object.hasOwn(getStyle(style).options, key))
                throw new Error("Unknown option " + key);
            o.traits[key] = v;
        }
    }
    return validate(o);
}
export function queryFor(o) {
    const d = validate(o);
    const q = new URLSearchParams({ seed: d.seed });
    if (d.size !== 512)
        q.set("size", String(d.size));
    if (d.shape !== "circle")
        q.set("shape", d.shape);
    if (d.background)
        q.set("background", d.background);
    if (d.flip)
        q.set("flip", "true");
    if (d.rotate)
        q.set("rotate", String(d.rotate));
    if (d.scale !== 100)
        q.set("scale", String(d.scale));
    if (d.motion !== getStyle(o.style).animated)
        q.set("motion", String(d.motion));
    for (const [k, v] of Object.entries(d.traits).sort())
        q.set(k, v);
    return q.toString();
}
export function avatarPath(o, format = "svg") {
    if (!["svg", "png", "json"].includes(format))
        throw new Error("Invalid format.");
    return `/api/v1/${o.style}/${format}?${queryFor(o)}`;
}
export const playPath = (o) => `/playground?style=${o.style}&${queryFor(o)}`;
export function createAvatar(input) {
    const d = validate(input);
    const { style, seed, size, shape, background, flip, rotate, scale, motion, traits, } = d;
    const info = getStyle(style);
    const r = dice(seed);
    const id = "odd" + hashSeed(queryFor(d) + style).toString(36);
    const bg = background ?? paper[r("paper/" + style, paper.length)];
    const ink = bg === "transparent" ? "none" : bg;
    const radius = { circle: 80, rounded: 32, square: 0 }[shape];
    const motionCss = motion
        ? `<style>@media(prefers-reduced-motion:no-preference){#${id}head{transform-origin:80px 150px;animation:oddBob 4s ease-in-out infinite}#${id}head .of-blink{transform-box:fill-box;transform-origin:center;animation:oddBlink 5.2s ease-in-out infinite}}@keyframes oddBob{50%{transform:rotate(1deg) translateY(-1.6px)}}@keyframes oddBlink{0%,50%,55%,100%{transform:scaleY(1)}52.5%{transform:scaleY(.07)}}</style>`
        : "";
    const art = portrait(r, traits, style === "ink");
    const matrix = `translate(80 80) rotate(${rotate}) scale(${((flip ? -1 : 1) * scale) / 100} ${scale / 100}) translate(-80 -80)`;
    const animated = motion;
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 160 160" width="${size}" height="${size}" role="img" aria-label="${info.name} avatar">${animated ? motionCss : ""}<defs><clipPath id="${id}"><rect width="160" height="160" rx="${radius}"/></clipPath></defs><g clip-path="url(#${id})" stroke-linecap="round" stroke-linejoin="round"><rect width="160" height="160" fill="${ink}"/><g transform="${matrix}"><g id="${id}head">${art}</g></g></g></svg>`;
}
