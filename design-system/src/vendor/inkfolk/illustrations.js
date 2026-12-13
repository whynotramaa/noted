// All art uses the same 160-unit coordinate system. Each characteristic is
// derived independently so changing one option never re-rolls the other parts.
import { hashSeed } from "./hash.js";
const black = "#181622", cream = "#fffaf2", white = "#fff";
export const paper = [
    "#ffd77b",
    "#ffbca6",
    "#abbaff",
    "#a1e1cf",
    "#ffafd5",
    "#c8afff",
    "#9fdcff",
    "#cae992",
];
const accents = [
    "#5544d8",
    "#ff6049",
    "#ffb724",
    "#147c76",
    "#f778af",
    "#216dda",
    "#e34554",
    "#262438",
];
const skins = [
    "#ffd3ac",
    "#ac6040",
    "#ffbd8d",
    "#754334",
    "#e89962",
    "#c67c50",
    "#ffdfc5",
    "#8d5038",
    "#f2b48a",
];
const hairs = [
    "#231c28",
    "#442938",
    "#221f2d",
    "#c14f2f",
    "#713c28",
    "#252238",
    "#ffbb44",
    "#161624",
    "#ff8fc7",
    "#5b8cff",
    "#9c7bff",
    "#3fbfa3",
    "#9a9aa8",
];
export function dice(seed) {
    return (key, max) => {
        let n = hashSeed(seed + "|" + key);
        n = Math.imul(n ^ (n >>> 16), 0x7feb352d);
        n = Math.imul(n ^ (n >>> 15), 0x846ca68b);
        return ((n ^ (n >>> 16)) >>> 0) % max;
    };
}
const p = (d, c = "none", s = 0, ink = black) => `<path d="${d}" fill="${c}" stroke="${ink}" stroke-width="${s}"/>`;
const rect = (x, y, w, h, c, r = 0, s = 0, ink = black) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${c}" stroke="${ink}" stroke-width="${s}"/>`;
const oval = (x, y, w, h, c, s = 0, ink = black) => `<ellipse cx="${x}" cy="${y}" rx="${w}" ry="${h}" fill="${c}" stroke="${ink}" stroke-width="${s}"/>`;
const dot = (x, y, r, c, s = 0, ink = black) => oval(x, y, r, r, c, s, ink);
const g = (t, art) => `<g transform="${t}">${art}</g>`;
const reflect = (art) => art + g("translate(160 0) scale(-1 1)", art);
const glint = (x, y, s, c = cream) => g(`translate(${x} ${y}) scale(${s})`, p("M0 -9Q1 -1 7 0Q1 1 0 9Q-1 1 -7 0Q-1 -1 0 -9", c));
const repeat = (n, f) => Array.from({ length: n }, (_, i) => f(i)).join("");
const blink = (content) => `<g class="of-blink">${content}</g>`;
export const humanOptions = {
    gender: ["feminine", "masculine"],
    hair: [
        "waves",
        "curls",
        "bob",
        "bun",
        "crop",
        "long",
        "beanie",
        "coils",
        "bald",
        "scarf",
        "spiky",
        "mohawk",
        "ponytail",
        "afro",
    ],
    glasses: ["none", "round", "square", "shades"],
    mouth: ["smile", "grin", "calm", "laugh", "smirk", "wow"],
    extra: ["none", "headphones", "flower", "sparkle"],
};
const pick = (roll, t, key, choices) => t[key] ?? choices[roll(key, choices.length)];
// Gender narrows what "auto" can pick. Leaving it out keeps every face as before.
const byGender = {
    feminine: {
        hair: ["waves", "bob", "bun", "long", "coils", "scarf", "ponytail", "afro"],
        extra: humanOptions.extra,
    },
    masculine: {
        hair: ["crop", "spiky", "mohawk", "bald", "beanie", "curls"],
        extra: ["none", "headphones", "sparkle"],
    },
};
export function portrait(roll, t, ink = false) {
    const look = byGender[t.gender ?? ""];
    const hair = pick(roll, t, "hair", look ? look.hair : humanOptions.hair);
    const glasses = t.glasses ??
        (roll("specs", 5) < 2
            ? pick(roll, t, "glasses", humanOptions.glasses)
            : "none");
    const mouth = pick(roll, t, "mouth", humanOptions.mouth);
    const extra = t.extra ??
        (roll("extras", 3)
            ? "none"
            : pick(roll, t, "extra", look ? look.extra : humanOptions.extra));
    const skin = ink ? white : skins[roll("skin", skins.length)], h = ink ? black : hairs[roll("hairColor", hairs.length)], shirt = ink
        ? roll("shirt", 2)
            ? white
            : black
        : accents[roll("shirt", 8)];
    const trim = ink ? black : accents[roll("hat", 7)];
    const w = ink ? 2.1 : 1.9;
    const backgroundHair = {
        long: p("M32 132Q33 103 34 72Q30 20 80 21Q130 18 126 75L135 137Z", h, w),
        bob: rect(31, 24, 98, 97, h, 39, w),
        bun: dot(66, 30, 24, h, w) + dot(86, 24, 20, h, w),
        coils: repeat(14, (i) => dot(80 + 42 * Math.cos(i * 0.45), 66 + 36 * Math.sin(i * 0.45), 18 + roll("curl" + i, 7), h, 1)),
        scarf: p("M29 145Q35 110 32 76C30 4 125 1 127 68Q127 113 137 145Z", trim, w),
        ponytail: p("M110 46Q146 52 140 98Q137 122 120 132Q130 98 112 74Z", h, w),
        afro: dot(80, 54, 44, h, w) +
            repeat(16, (i) => dot(80 + 46 * Math.cos((i * Math.PI) / 8), 54 + 40 * Math.sin((i * Math.PI) / 8), 15 + roll("puff" + i, 5), h, w)) +
            dot(80, 54, 46, h),
    };
    const body = p("M12 176Q12 131 57 123L106 123Q149 131 148 176Z", shirt, w) +
        (roll("pattern", 3) === 1
            ? repeat(3, (i) => p(`M${26 - i * 5} ${143 + i * 9}h${108 + i * 10}`, "none", 3, shirt === white ? black : cream))
            : "") +
        p("M64 99L63 122Q60 128 51 129Q83 158 109 128Q97 126 96 120L96 101Z", skin, w) +
        p("M65 103L95 101L95 115Q82 126 65 120Z", black) +
        p("M46 131Q81 166 114 130M33 150L31 163M129 149L132 164", "none", w);
    const ears = reflect(oval(43, 84, 10, 12, skin, w) + p("M39 84q2-7 7 1", "none", w));
    const head = p("M43 68C43 42 60 31 82 31C110 31 120 49 118 78C117 102 111 117 87 119C62 121 47 109 45 89", skin, w);
    const brows = reflect(g(`rotate(${roll("brow", 20) - 10} 63 69)`, p("M56 69Q62 66 68 68", "none", ink ? 3.2 : 2.6, h === black ? h : black)));
    const eyes = blink(reflect(oval(64, 80, 2.9, 4.6, black)));
    const face = brows +
        eyes +
        p("M82 79q0 6 3 10q1 3-6 3", "none", 1.8) +
        (ink
            ? reflect(p("M55 91l-2 3m6-2-2 3m6-3-2 3", "none", 1))
            : reflect(oval(58, 92, 7, 3.5, "#fc8668"))) +
        (roll("freckle", 4) === 0
            ? reflect(dot(56, 89, 0.9, black) +
                dot(61, 92, 0.9, black) +
                dot(63, 89, 0.9, black))
            : "") +
        {
            smile: p("M74 101q8 7 17-2", "none", 2.2),
            calm: p("M77 102l9-1", "none", 2.2),
            grin: p("M70 99q11 3 23-1-3 10-12 10-7 0-11-9", white, 1.8),
            laugh: p("M72 98q10 3 20-1-1 13-10 13-9 0-10-12", black, 1.7) +
                p("M76 105q7-4 12 0-5 7-12 0", ink ? white : "#ff847e"),
            smirk: p("M73 103q9 2 18-6", "none", 2.2) + p("M90 96l3 2", "none", 1.6),
            wow: oval(82, 104, 4, 5.2, black),
        }[mouth];
    const specs = glasses === "none"
        ? ""
        : reflect((glasses === "round"
            ? dot(63, 81, 13, "none", 2.4)
            : rect(49, 71, 27, 19, glasses === "shades" ? black : "none", 6, 2.5)) +
            (glasses === "shades"
                ? p("M56 82l5-6m0 8 6-8", "none", 1.5, white)
                : "") +
            p("M50 78l-8-3", "none", 2.4)) + p("M76 79q4-3 8 0", "none", 2.3);
    const locks = {
        waves: p("M40 76Q21 42 47 36C43 20 65 9 85 20Q120 6 124 35Q140 49 119 76L113 73L107 45Q79 65 60 52Q56 65 48 65L47 79Z", h, w) + p("M52 32Q58 22 70 26M95 29Q111 24 113 37", "none", 1.6, cream),
        curls: repeat(9, (i) => dot(43 + 9 * i, 52 - Math.sin(i * 0.39) * 18 + roll("x" + i, 8), 12 + roll("y" + i, 6), h, w, h)) +
            repeat(4, (i) => p(`M${47 + i * 17} ${48 - Math.sin(i) * 14}q-1-7 6-6`, "none", 1.5, cream)),
        bob: p("M42 78Q23 19 80 21Q135 19 120 83L111 56L92 58L88 45L86 58H54L45 84Z", h, w) + p("M44 64Q46 42 54 39M64 51L66 40", "none", 1.3, white),
        bun: p("M40 76Q23 26 75 23Q124 20 122 75L112 68Q102 48 83 43Q70 60 52 62L46 80Z", h, w) +
            p("M56 48Q69 42 78 28M48 44l13-13M68 17q9-9 18-3", "none", 1.4, cream),
        crop: p("M43 78Q34 65 39 45Q38 31 58 29L56 20L79 23L96 14L95 22Q131 22 118 77L113 65Q114 54 102 46L63 53L53 50L48 78Z", h, w),
        long: p("M39 97C22 57 33 22 75 21Q117 15 123 68Q113 65 100 40Q84 60 55 61Q55 89 39 97Z", h, w) + p("M45 74Q42 38 82 29", "none", 1.4, white),
        coils: repeat(8, (i) => dot(42 + i * 10, 50 - Math.sin(i * 0.45) * 13, 10 + roll("coil" + i, 8), h)) +
            p("M38 48q-4-10 8-11m13-5q-1-7 8-5m29 6q6-6 10 0", "none", 1.6, cream),
        beanie: p("M38 61Q26 13 78 13Q126 13 123 59Z", trim, w) +
            repeat(5, (i) => p(`M${49 + i * 16} 46q0-16 ${(2 - i) * 6} -23`, "none", 1.4, ink ? white : black)) +
            rect(34, 44, 93, 20, trim, 7, w) +
            rect(86, 47, 22, 14, cream, 2, 1.6) +
            p("M91 55l4 2 7-5", "none", 1.8),
        scarf: p("M54 116Q27 106 35 55C43 4 120 2 126 65Q137 109 114 128L102 122Q129 74 91 43Q42 51 54 116Z", trim, w) + p("M43 111Q26 52 66 33", "none", 1.6, white),
        spiky: p("M43 76Q35 52 44 41L38 22L56 31L60 11L72 27L83 7L91 27L105 12L106 31L124 24L117 45Q125 60 119 77L112 60Q99 47 80 49Q61 47 50 59Z", h, w) + p("M60 26l4-8M86 22l3-9", "none", 1.4, cream),
        mohawk: p("M64 42Q62 22 70 6Q77 15 82 4Q88 15 93 7Q99 24 97 42Q81 35 64 42Z", h, w) + p("M75 14q2 8 1 18", "none", 1.3, cream),
        ponytail: p("M40 76Q23 26 75 23Q124 20 122 75L112 68Q104 50 84 45Q70 60 52 62L46 80Z", h, w) +
            dot(117, 50, 5.5, trim, 1.6) +
            p("M56 36Q66 28 80 29", "none", 1.4, cream),
        afro: repeat(7, (i) => dot(46 + i * 11.3, 44 - Math.sin((i / 6) * Math.PI) * 10 + roll("fro" + i, 5), 11 + roll("froR" + i, 4), h, w, h)) +
            repeat(4, (i) => p(`M${50 + i * 18} ${36 - Math.sin(i) * 8}q2-6 8-4`, "none", 1.5, cream)),
    };
    const earring = (t.gender === "feminine"
        ? roll("ear", 2) === 0
        : t.gender === "masculine"
            ? roll("ear", 6) === 0
            : roll("ear", 3) === 0)
        ? reflect(dot(42, 96, 4.2, ink ? white : "#ffd43f", 1.7))
        : "";
    const beard = t.gender !== "feminine" &&
        (t.gender === "masculine"
            ? roll("beard", 2) === 0
            : roll("beard", 4) === 0) &&
        !["scarf", "bun", "long", "bob", "ponytail"].includes(hair)
        ? p("M44 81Q52 107 66 102L69 111Q79 116 96 109L98 103Q112 107 118 80Q120 126 85 126Q46 126 44 81Z", h, 1.6)
        : "";
    return ((backgroundHair[hair] ?? "") +
        body +
        g(`rotate(${roll("angle", 13) - 6} 80 106)`, ears +
            head +
            beard +
            g("translate(2 0)", face + specs) +
            earring +
            (locks[hair] ?? "") +
            {
                none: "",
                sparkle: "",
                headphones: p("M37 84Q28 6 80 8Q132 6 123 84", "none", 6, black) +
                    p("M37 84Q28 6 80 8Q132 6 123 84", "none", 3, trim) +
                    reflect(rect(27, 70, 17, 30, trim, 7, w) +
                        rect(33, 76, 5, 18, black, 2)),
                flower: repeat(5, (i) => dot(114 + 7 * Math.cos((i * 2 * Math.PI) / 5), 40 + 7 * Math.sin((i * 2 * Math.PI) / 5), 5.5, ink ? white : "#ff8fc7", 1.5)) + dot(114, 40, 4, ink ? black : "#ffd43f", 1.5),
            }[extra]) +
        (extra === "sparkle"
            ? g("translate(132 26) scale(1.2)", p("M0 -9Q1 -1 7 0Q1 1 0 9Q-1 1 -7 0Q-1 -1 0 -9", ink ? black : "#ffd43f", 1.6)) +
                g("translate(24 46) scale(0.7)", p("M0 -9Q1 -1 7 0Q1 1 0 9Q-1 1 -7 0Q-1 -1 0 -9", ink ? black : "#ff8fc7", 1.6))
            : ""));
}
// Theoretical combinations of selected traits and palette slots. Some overlap visually.
export function faceCount() {
    const o = humanOptions;
    const folk = o.hair.length *
        o.glasses.length *
        o.mouth.length *
        o.extra.length *
        skins.length *
        hairs.length *
        accents.length *
        paper.length *
        3 * // shirt pattern
        2 * // freckles
        2 * // earrings
        2; // beard
    const ink = o.hair.length *
        o.glasses.length *
        o.mouth.length *
        o.extra.length *
        2 *
        paper.length *
        3 *
        2 *
        2 *
        2;
    return folk + ink;
}
export const robotOptions = {
    eyes: ["dots", "visor", "sleep", "one", "scope"],
    antenna: ["ball", "pair", "bolt", "none"],
};
export function robot(r, t) {
    const shell = accents[r("paint", 7)], light = ["#89fcff", "#ffd865", "#a3ffa6", "#ffa4bf"][r("led", 4)];
    const eye = pick(r, t, "eyes", robotOptions.eyes), antenna = pick(r, t, "antenna", robotOptions.antenna);
    const joint = rect(55, 97, 50, 45, black, 9) +
        rect(34, 127, 92, 48, shell, 21, 3) +
        rect(62, 140, 36, 13, cream, 3, 2) +
        repeat(3, (i) => dot(71 + i * 9, 146, 2.5, black));
    const top = {
        ball: p("M80 51V23", "none", 5) +
            dot(80, 23, 9, light, 3) +
            dot(78, 20, 3, white),
        pair: reflect(p("M54 52L43 30", "none", 4) + dot(42, 26, 7, shell, 3)),
        bolt: p("M73 52L77 35H69L81 12H94L84 30H95L85 52Z", "#ffcd44", 3),
        none: "",
    }[antenna];
    const shape = r("shape", 4);
    const ears = reflect(rect(13, 65, 24, 38, cream, 9, 3) + rect(18, 74, 6, 20, black, 3));
    const head = rect(24, 40, 112, 84, shell, [16, 30, 40, 8][shape], 3) +
        p("M39 57q2-7 12-7", "none", 3, white) +
        rect(34, 61, 92, 53, black, [12, 20, 25, 10][shape], 2);
    const glow = {
        dots: reflect(oval(59, 84, 7, 10, light)),
        visor: rect(45, 76, 70, 13, light, 5) +
            repeat(8, (i) => rect(50 + i * 8, 76, 2, 13, black)),
        sleep: reflect(p("M48 84q10-14 21 0", "none", 5, light)),
        one: dot(80, 83, 16, white) + dot(82, 83, 11, light) + dot(84, 82, 6, black),
        scope: reflect(dot(59, 84, 13, "none", 4, light) + dot(59, 84, 6, light)),
    }[eye];
    return (joint +
        g(`rotate(${r("slant", 17) - 8} 80 94)`, top +
            ears +
            head +
            blink(glow) +
            reflect(rect(43, 96, 11, 4, "#ff8792", 2)) +
            (eye === "one" ? "" : p("M74 99q6 6 12 0", "none", 3, white))));
}
export function pixel(r, t) {
    const hair = hairs[r("hair", 8)], skin = skins[r("skin", 7)], shirt = accents[r("base", 8)];
    const hat = t.hat ?? ["cap", "crown", "none", "headset"][r("hat", 4)];
    const block = (x, y, w, h, c) => rect(x * 8, y * 8, w * 8, h * 8, c);
    const mirror = (x, y, w, h, c) => reflect(block(x, y, w, h, c));
    const head = block(5, 5, 10, 10, black) +
        block(4, 8, 12, 5, black) +
        block(6, 15, 8, 1, black) +
        block(7, 16, 6, 2, black) +
        block(6, 6, 8, 9, skin) +
        mirror(5, 9, 1, 3, skin) +
        block(7, 15, 6, 1, skin) +
        block(8, 16, 4, 2, skin);
    const cap = block(5, 4, 10, 1, black) +
        block(6, 3, 8, 1, black) +
        block(6, 4, 8, 2, shirt) +
        block(5, 6, 13, 1, black) +
        block(6, 6, 11, 1, shirt) +
        block(11, 4, 1, 2, white);
    const crown = block(5, 3, 1, 3, "#e59003") +
        block(6, 4, 8, 2, "#ffc529") +
        block(14, 3, 1, 3, "#e59003") +
        block(9, 2, 2, 3, "#ffd845") +
        block(9, 4, 2, 1, "#e4523d");
    return (block(5, 17, 10, 4, black) +
        block(4, 18, 12, 3, black) +
        block(5, 18, 10, 2, shirt) +
        block(6, 17, 8, 1, shirt) +
        head +
        block(5, 4, 10, 3, hair) +
        block(6, 3, 7, 1, hair) +
        block(7, 2, 4, 1, hair) +
        block(5, 7, 2 + r("fringe", 4), 1, hair) +
        (hat === "cap"
            ? cap
            : hat === "crown"
                ? crown
                : hat === "headset"
                    ? mirror(3, 8, 2, 5, black) +
                        mirror(3, 9, 1, 3, shirt) +
                        mirror(4, 5, 1, 4, black)
                    : "") +
        mirror(7, 9, 2, 2, white) +
        mirror(8, 9, 1, 2, black) +
        mirror(6, 11, 2, 1, "#ff826a") +
        block(9, 13, 3, 1, black) +
        (r("mouth", 2) ? block(11, 12, 1, 1, black) : block(9, 14, 2, 1, "#ff7978")));
}
export const monsterOptions = {
    ears: ["horns", "floppy", "round", "points"],
    eyes: ["one", "two", "three"],
};
export function creature(r, t) {
    const body = [
        "#de69fa",
        "#ff7849",
        "#61d27e",
        "#5269ff",
        "#ffbd17",
        "#ff76a1",
        "#18c9ba",
    ][r("paint", 7)], accent = paper[r("accent", 8)];
    const ears = pick(r, t, "ears", monsterOptions.ears);
    const points = reflect({
        horns: p("M46 59Q22 46 35 17Q47 34 68 37Z", cream, 3),
        floppy: oval(38, 65, 23, 39, body, 3),
        round: dot(42, 47, 23, body, 3) + dot(42, 47, 13, accent, 2),
        points: p("M35 73L32 23Q54 28 72 49Z", body, 3),
    }[ears]);
    const eyes = pick(r, t, "eyes", monsterOptions.eyes);
    const count = ["one", "two", "three"].indexOf(eyes) + 1;
    const radius = [28, 19, 14][count - 1];
    const face = repeat(count, (i) => {
        const x = 80 + (i - (count - 1) / 2) * (radius * 2 + 1), y = 78 + (i % 2 ? 2 : -2);
        return (dot(x, y, radius, white, 2.6) +
            dot(x + 3, y, radius * 0.54, black) +
            dot(x + 5, y - 4, radius * 0.17, white));
    });
    const mouth = r("mouth", 2)
        ? p("M65 109q14 6 31-1-1 18-16 18-13 0-15-17", black, 2) +
            oval(81, 122, 8, 3, "#ff7984") +
            p("M68 111l7 8 2-7", white)
        : p("M70 110q11 10 21 0", "none", 4);
    return g(`rotate(${r("tilt", 17) - 8} 80 80)`, points +
        p("M21 168Q21 122 26 86C29 12 131 12 134 86Q139 125 139 168", body, 3) +
        oval(80, 163, 39, 25, accent) +
        blink(face) +
        mouth +
        reflect(oval(46, 103, 8, 4, "#ff9c9f")));
}
const schemes = [
    ["#ffe3c0", "#ff734b", "#fcbd33", "#e13c57", "#54256d", "#281d4e"],
    ["#ffd4f2", "#e560b8", "#fe9758", "#874bdb", "#402292", "#160f44"],
    ["#c3f2ed", "#60d3be", "#58b7dc", "#2e89b4", "#10527a", "#052847"],
    ["#ffe8aa", "#ffb645", "#81cd8a", "#409075", "#125f59", "#132f37"],
    ["#e6ddff", "#ab92ff", "#717cf6", "#5446d4", "#312394", "#151957"],
];
export function vista(r) {
    const c = schemes[r("sky", schemes.length)], x = 36 + r("sun", 89), y = 43 + r("height", 39);
    const waves = repeat(4, (i) => {
        const level = i * 17 + 82;
        return p(`M-4 ${level} Q${15 + r("bluff" + i, 30)} ${level - 40 + r("h" + i, 65)} 80 ${level - r("dip" + i, 25)} T164 ${level - 12 + r("tip" + i, 38)}V161H-4Z`, c[i + 2]);
    });
    return (rect(0, 0, 160, 160, c[0]) +
        dot(x, y, 36 + r("halo", 12), c[1]) +
        dot(x, y, 26, cream) +
        repeat(4, (i) => rect(r("wind" + i, 150) - 15, 39 + r("air" + i, 38), 16 + r("cloud" + i, 30), 4, cream, 2)) +
        waves +
        repeat(3, (i) => g(`translate(${60 + r("bird" + i, 45)} ${24 + r("wing" + i, 19)})`, p("M-5 0q4-1 5 3 1-4 5-3", "none", 1.6, c[5]))));
}
export function abstract(r, id, key) {
    const c = schemes[r("scheme", 5)];
    if (id === "orbitals") {
        return (rect(0, 0, 160, 160, c[4]) +
            repeat(5, (i) => {
                const gradient = key + "o" + i;
                return (`<radialGradient id="${gradient}" cx=".26" cy=".18" r=".88"><stop stop-color="${c[0]}"/><stop offset=".38" stop-color="${i % 2 ? c[1] : c[2]}"/><stop offset=".85" stop-color="${c[3]}"/><stop offset="1" stop-color="${c[5]}"/></radialGradient>` +
                    dot(r("x" + i, 150), r("y" + i, 145), 24 + r("radius" + i, 39), "url(#" + gradient + ")"));
            }));
    }
    if (id === "mosaic") {
        return (rect(0, 0, 160, 160, c[0]) +
            repeat(16, (i) => {
                const x = (i % 4) * 40, y = Math.floor(i / 4) * 40;
                const color = c[1 + r("c" + i, 5)];
                const forms = [
                    rect(0, 0, 40, 40, color),
                    p("M0 0L40 40H0Z", color),
                    dot(20, 20, 20, color),
                    p("M0 0A40 40 0 0 1 40 40H0Z", color),
                ];
                return g(`translate(${x} ${y}) rotate(${r("rot" + i, 4) * 90} 20 20)`, forms[r("part" + i, 4)]);
            }));
    }
    const size = 28;
    return (rect(0, 0, 160, 160, c[0]) +
        repeat(15, (i) => {
            const x = i % 3, y = Math.floor(i / 3);
            return r("cell" + i, 3) || i === 7
                ? reflect(rect(10 + x * size, 10 + y * size, size, size, c[3 + r("tone" + i, 3)]))
                : "";
        }));
}
const alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
// Compact single-stroke letterforms keep monograms identical on machines without fonts.
const glyphs = [
    "M0 8 3 0 6 8M1 5H5",
    "M0 0V8H4C7 8 7 4 4 4H0H3C6 4 6 0 3 0Z",
    "M6 1Q0-2 0 4T6 7",
    "M0 0V8H2Q6 8 6 4T2 0Z",
    "M6 0H0V8H6M0 4H5",
    "M6 0H0V8M0 4H5",
    "M6 1Q0-2 0 4Q0 9 6 8V4H4",
    "M0 0V8M6 0V8M0 4H6",
    "M1 0H5M3 0V8M1 8H5",
    "M6 0V5Q6 8 3 8Q0 8 0 6",
    "M0 0V8M6 0 0 5M3 3 6 8",
    "M0 0V8H6",
    "M0 8V0L3 5 6 0V8",
    "M0 8V0L6 8V0",
    "M3 0C-1 0-1 8 3 8S7 0 3 0",
    "M0 8V0H3C7 0 7 5 3 5H0",
    "M3 0C-1 0-1 8 3 8S7 0 3 0M4 6 7 9",
    "M0 8V0H3C7 0 7 4 3 4H0M3 4 6 8",
    "M6 1C1-2-3 3 3 4S6 10 0 7",
    "M0 0H6M3 0V8",
    "M0 0V5C0 9 6 9 6 5V0",
    "M0 0 3 8 6 0",
    "M0 0 1 8 3 4 5 8 6 0",
    "M0 0 6 8M6 0 0 8",
    "M0 0 3 4 6 0M3 4V8",
    "M0 0H6L0 8H6",
    "M3 0C-1 0-1 8 3 8S7 0 3 0M1 7 5 1",
    "M1 2 3 0V8M1 8H5",
    "M0 2C0-1 6-1 6 2Q6 4 0 8H6",
    "M0 1C5-2 8 4 3 4C8 4 6 10 0 7",
    "M5 8V0L0 5H6",
    "M6 0H1L0 4C7 2 8 10 0 7",
    "M5 0Q0 0 0 5C0 9 6 9 6 6S2 3 0 5",
    "M0 0H6L2 8",
    "M3 4C-1 4-1 0 3 0S7 4 3 4C-1 4-1 8 3 8S7 4 3 4",
    "M1 8Q6 8 6 3C6-1 0-1 0 2S4 5 6 3",
];
export function initials(seed, bg) {
    const words = seed
        .normalize("NFKD")
        .toUpperCase()
        .match(/[A-Z0-9]+/g) ?? [];
    const letters = words.length > 1 ? words[0][0] + words.at(-1)[0] : (words[0]?.[0] ?? "");
    const [red, green, blue] = [1, 3, 5].map((i) => parseInt(bg.slice(i, i + 2), 16));
    const pen = bg === "transparent" || red * 0.299 + green * 0.587 + blue * 0.114 > 145
        ? black
        : white;
    return letters
        ? g(letters.length === 2
            ? "translate(35 56) scale(6)"
            : "translate(58 51) scale(7.3)", [...letters]
            .map((letter, i) => g(`translate(${i * 9} 0)`, p(glyphs[alphabet.indexOf(letter)], "none", 1.5, pen)))
            .join(""))
        : glint(80, 80, 5, pen);
}
// Screen-printed portraits. Ink dots are paths rather than a raster filter so
// thumbnails and large exports use the same texture.
export const printOptions = {
    hair: [
        "spikes",
        "curl",
        "swoop",
        "short",
        "bob",
        "bun",
        "fringe",
        "puff",
        "cap",
        "shaved",
        "wave",
        "braids",
    ],
    eyes: ["bright", "sleepy", "wink", "wide", "side"],
    glasses: ["round", "square", "none"],
    mouth: ["smile", "laugh", "calm", "smirk", "wow"],
};
export function printed(r, t, key) {
    const palette = [
        "#f95d36",
        "#ffd03d",
        "#284fa5",
        "#8a5acb",
        "#02aba4",
        "#e24395",
        "#21a86d",
        "#69a5e0",
    ];
    const paints = [
        "#31221e",
        "#603925",
        "#2e2022",
        "#301e19",
        "#bc512b",
        "#131e31",
        "#915335",
        "#895123",
        "#372429",
        "#f2cc67",
        "#e3dbd0",
        ...palette,
    ];
    const skin = [
        "#f1bb91",
        "#8a4a2e",
        "#ffd4b2",
        "#f5c7a2",
        "#613820",
        "#d99161",
        "#e4a375",
        "#e89970",
        "#ffe1c1",
        "#995632",
        "#f9d6bf",
        "#8dd6bf",
        "#c4afda",
    ][r("tone", 13)];
    const dark = ["#8a4a2e", "#613820", "#995632"].includes(skin);
    const hair = pick(r, t, "hair", printOptions.hair), h = paints[r("haircolor", paints.length)];
    const accent = palette[r("accent", 8)], tee = palette[r("tee", 8)], blush = dark ? "#e87556" : "#f97177";
    const shade = "#271a23";
    const seed = r("decoration", 4);
    const paperInk = palette[r("ink", 8)];
    const halftone = `<defs><pattern id="${key}print" patternUnits="userSpaceOnUse" width="4" height="4" patternTransform="rotate(28)">${dot(2, 2, 1.25, paperInk)}</pattern></defs>` +
        dot([76, 43, 121, 99][seed], 22 + r("y", 46), 35 + r("width", 19), "url(#" + key + "print)");
    const crew = oval(80, 166, 79, 33, accent) +
        oval(78, 169, 76, 34, tee) +
        rect(68, 102, 24, 39, skin, 11) +
        p("M68 122q12 12 24 3v-16H68Z", dark ? "#562718" : "#24141928");
    const back = {
        bob: rect(31, 26, 98, 108, h, 24),
        braids: reflect(rect(33, 53, 17, 76, h, 9) +
            dot(41, 129, 12, h) +
            rect(34, 116, 15, 5, accent, 2)),
        fringe: p("M29 130Q25 18 80 19Q135 20 131 131Q83 121 29 130", h),
        bun: dot(85, 23, 20, h),
        puff: repeat(14, (i) => dot(80 + 41 * Math.cos(i * 0.45), 62 + 34 * Math.sin(i * 0.45), 17 + r("puff" + i, 8), h)),
    };
    const width = 37 + r("width", 10);
    const cap = palette[r("lid", 8)];
    const locks = {
        spikes: p("M37 73L21 52 34 51 27 30 44 35 45 16 57 24 62 9 78 18 91 6 99 21 118 15 116 31 131 28 126 43 139 46 121 73 116 52 45 50Z", h),
        curl: repeat(10, (i) => dot(40 + (80 * i) / 9, 60 - 30 * Math.sin(i * 0.35) + r("wav" + i, 7), 9 + r("rad" + i, 4), h)),
        swoop: p("M38 81Q22 23 76 24Q122 18 123 79L115 64Q75 60 51 43Q41 50 38 81Z", h),
        short: p("M38 80Q24 22 80 24Q130 25 122 81L116 53Q89 42 44 55Z", h),
        bob: p("M36 91C18 1 140 0 123 80Q110 67 104 42Q90 61 48 58Z", h),
        bun: p("M34 73Q31 18 80 21Q130 21 125 73L118 57Q86 41 44 57Z", h),
        fringe: p("M35 75Q27 17 79 18Q126 16 125 78L118 56 113 59 109 54 100 56 95 51 90 54 78 52 73 56 62 54 61 51 56 55 46 53Z", h),
        puff: repeat(9, (i) => dot(39 + 10 * i, 51 - 16 * Math.sin(i * 0.4), 12 + r("p" + i, 7), h)),
        cap: dot(80, 18, 7, cap) +
            p("M32 64Q37 17 79 17Q121 18 128 63Q81 52 32 64Z", cap) +
            p("M32 64Q47 49 108 55Q150 60 130 64Q77 58 32 64", shade) +
            p("M75 36l5-9 6 9-6 8Z", cream),
        shaved: p("M38 65Q38 27 80 27Q122 27 122 65Q102 34 57 47Z", h),
        wave: p("M36 74C12 27 45 23 61 24Q78-2 100 18Q137 11 123 72L113 45Q94 61 74 46Q56 58 45 49Z", h),
        braids: p("M38 84Q22 19 79 22Q137 19 122 84Q107 55 80 42Q53 63 38 84Z", h),
    };
    const eyes = pick(r, t, "eyes", printOptions.eyes);
    const glasses = t.glasses ??
        (r("glasses", 4) === 1 ? ["square", "round"][r("type", 2)] : "none");
    const brow = r("b", 3);
    const specs = glasses === "none"
        ? ""
        : reflect((glasses === "round"
            ? dot(64, 80, 13, "#fffcf128", 3.2, shade)
            : rect(50, 69, 28, 22, "#fffcf12b", 2, 3, shade)) +
            p("M50 76l-9-3", "none", 3.2, shade)) + p("M77 78q3-2 6 0", "none", 3, shade);
    const gaze = ["#2f558f", "#438b60", "#a35142", "#8754ae", "#513321"][r("g", 5)];
    const eye = (x) => eyes === "sleepy" || (eyes === "wink" && x === 96)
        ? p(`M${x - 5} 79q5 6 10 0`, "none", 3, shade)
        : eyes === "wide" || eyes === "side"
            ? oval(x, 80, 7, eyes === "wide" ? 10 : 6, cream) +
                dot(x + (eyes === "side" ? 3 : 0), 79, 5, gaze) +
                dot(x + (eyes === "side" ? 3 : 0), 79, 2.8, shade) +
                dot(x + 2, 78, 1.2, white)
            : oval(x, 80, 4.2, 5.2, shade) + dot(x + 1.5, 78, 1.55, white);
    const face = reflect(g(`rotate(${[-10, 0, 18][brow]} 64 66)`, p("M56 67q7-4 15 0", "none", 3 + r("thick", 3), shade)) +
        oval(57, 93, 6 + r("rosy", 3), 6, blush + "72") +
        (r("spot", 3) === 0
            ? dot(55, 92, 1.2, shade) +
                dot(58, 89, 1, shade) +
                dot(61, 93, 1, shade)
            : "")) +
        blink(eye(64) + eye(96)) +
        [
            dot(80, 94, 3.6, accent),
            p("M80 86l4 11-8-1Z", accent),
            p("M80 86q0 5 3 7-2 4-5 2", "none", 2.4, shade),
            p("M75 91h10q-5 10-10 0", shade),
        ][r("nose", 4)] +
        specs;
    const mouth = {
        smile: p("M68 102q13 6 24-1-12 18-24 1", shade),
        laugh: p("M68 101q11 3 24 0-10 24-24 0", shade) +
            p("M74 108q6-4 12 0-6 8-12 0", "#ff815a"),
        calm: p("M74 105h12", "none", 3.4, shade),
        smirk: p("M70 104q14 2 20-5", "none", 3.5, shade),
        wow: oval(80, 107, 6, 7, shade) + oval(80, 110, 3, 2.6, "#ff785d"),
    }[pick(r, t, "mouth", printOptions.mouth)];
    const earring = r("gold", 4) === 0 ? reflect(dot(38, 92, 3.2, "#ffd850", 1.5, shade)) : "";
    const radius = 22 + r("shape", 21);
    return (halftone +
        crew +
        g(`rotate(${r("rot", 17) - 8} 80 97)`, (back[hair] ?? "") +
            reflect(oval(41, 83, 9, 8, skin) + dot(39, 84, 4, "#8c403733")) +
            rect(82 - width, 33, width * 2, 97, accent, radius) +
            rect(80 - width, 31, width * 2, 97, skin, radius) +
            locks[hair] +
            earring +
            g(`translate(${r("drift", 7) - 3} ${r("offset", 7) - 3})`, face + mouth)));
}
