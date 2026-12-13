const NS = "http://www.w3.org/2000/svg";
const fmt = new Intl.NumberFormat("en", { maximumFractionDigits: 1 });
const compact = new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 });

function niceMax(v) {
  const p = 10 ** Math.floor(Math.log10(v || 1));
  return Math.ceil(v / p / 2) * p * 2;
}

function frame(el, { height, legend }) {
  el.classList.add("n-chart");
  el.innerHTML = "";
  if (legend.length > 1) {
    const lg = document.createElement("div");
    lg.className = "n-chart__legend";
    lg.innerHTML = legend.map((s) => `<span><i style="--c:${s.color}"></i>${s.name}</span>`).join("");
    el.append(lg);
  }
  const width = el.clientWidth || 480;
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
  svg.setAttribute("width", "100%");
  svg.setAttribute("height", height);
  svg.setAttribute("role", "img");
  el.append(svg);
  const tip = document.createElement("div");
  tip.className = "n-chart__tip";
  el.append(tip);
  return { svg, tip, width };
}

function axis(svg, { left, right, top, bottom, width, height, max }) {
  const ticks = 4;
  let html = '<g class="grid">';
  let labels = '<g class="axis">';
  for (let i = 0; i <= ticks; i++) {
    const v = (max / ticks) * i;
    const y = height - bottom - ((height - top - bottom) * i) / ticks;
    html += `<line x1="${left}" x2="${width - right}" y1="${y}" y2="${y}"/>`;
    labels += `<text x="${left - 10}" y="${y + 4}" text-anchor="end">${max >= 10000 ? compact.format(v) : fmt.format(v)}</text>`;
  }
  svg.insertAdjacentHTML("beforeend", html + "</g>" + labels + "</g>");
}

export function lineChart(el, { labels, series, height = 240, area = true, format = fmt.format }) {
  const { svg, tip, width } = frame(el, { height, legend: series });
  const pad = { left: 44, right: 12, top: 12, bottom: 28 };
  const max = niceMax(Math.max(...series.flatMap((s) => s.values)));
  const x = (i) => pad.left + ((width - pad.left - pad.right) * i) / (labels.length - 1);
  const y = (v) => height - pad.bottom - ((height - pad.top - pad.bottom) * v) / max;
  axis(svg, { ...pad, width, height, max });
  svg.setAttribute("aria-label", `${series.map((s) => s.name).join(", ")} over ${labels[0]} to ${labels.at(-1)}`);

  const step = Math.ceil(labels.length / 6);
  svg.insertAdjacentHTML(
    "beforeend",
    `<g class="axis">${labels.map((l, i) => (i % step === 0 || i === labels.length - 1 ? `<text x="${x(i)}" y="${height - 8}" text-anchor="middle">${l}</text>` : "")).join("")}</g>`,
  );

  series.forEach((s, si) => {
    const pts = s.values.map((v, i) => [x(i), y(v)]);
    const d = pts.map(([px, py], i) => {
      if (!i) return `M${px},${py}`;
      const [qx, qy] = pts[i - 1];
      const cx = (qx + px) / 2;
      return `C${cx},${qy} ${cx},${py} ${px},${py}`;
    }).join("");
    const gid = `g${Math.random().toString(36).slice(2, 8)}`;
    if (area && si === 0)
      svg.insertAdjacentHTML(
        "beforeend",
        `<defs><linearGradient id="${gid}" x1="0" x2="0" y1="0" y2="1"><stop offset="0" stop-color="${s.color}" stop-opacity="0.22"/><stop offset="1" stop-color="${s.color}" stop-opacity="0"/></linearGradient></defs>
         <path class="area" d="${d}L${x(s.values.length - 1)},${height - pad.bottom}L${x(0)},${height - pad.bottom}Z" fill="url(#${gid})"/>`,
      );
    svg.insertAdjacentHTML("beforeend", `<path class="line" d="${d}" stroke="${s.color}"/>`);
  });
  svg.querySelectorAll(".line").forEach((p) => p.style.setProperty("--len", Math.ceil(p.getTotalLength())));

  svg.insertAdjacentHTML("beforeend", `<line class="crosshair" y1="${pad.top}" y2="${height - pad.bottom}"/>`);
  series.forEach((s) => svg.insertAdjacentHTML("beforeend", `<circle class="dot" r="4.5" fill="${s.color}"/>`));
  const cross = svg.querySelector(".crosshair");
  const dots = [...svg.querySelectorAll(".dot")];

  svg.addEventListener("pointermove", (e) => {
    const r = svg.getBoundingClientRect();
    const px = ((e.clientX - r.left) / r.width) * width;
    const i = Math.max(0, Math.min(labels.length - 1, Math.round(((px - pad.left) / (width - pad.left - pad.right)) * (labels.length - 1))));
    el.setAttribute("data-hover", "");
    cross.setAttribute("x1", x(i));
    cross.setAttribute("x2", x(i));
    dots.forEach((dot, si) => {
      dot.setAttribute("cx", x(i));
      dot.setAttribute("cy", y(series[si].values[i]));
    });
    tip.innerHTML = `<div class="t-caption t-tertiary">${labels[i]}</div>${series
      .map((s) => `<div class="n-chart__tip-row"><span style="display:inline-flex;align-items:center;gap:6px"><i style="width:8px;height:8px;border-radius:2px;background:${s.color}"></i>${s.name}</span><b>${format(s.values[i])}</b></div>`)
      .join("")}`;
    const scale = r.width / width;
    const tx = x(i) * scale + 12;
    const flipSide = tx + tip.offsetWidth > r.width;
    tip.style.setProperty("--tx", `${flipSide ? x(i) * scale - tip.offsetWidth - 12 : tx}px`);
    tip.style.setProperty("--ty", `${svg.offsetTop + pad.top}px`);
  });
  svg.addEventListener("pointerleave", () => el.removeAttribute("data-hover"));
}

export function barChart(el, { labels, values, color = "var(--chart-1)", height = 220, format = fmt.format, name = "Value" }) {
  const { svg, tip, width } = frame(el, { height, legend: [] });
  const pad = { left: 44, right: 8, top: 12, bottom: 28 };
  const max = niceMax(Math.max(...values));
  axis(svg, { ...pad, width, height, max });
  const band = (width - pad.left - pad.right) / values.length;
  const bw = Math.min(24, band * 0.6);
  svg.setAttribute("aria-label", `${name} by ${labels.join(", ")}`);
  let html = "";
  values.forEach((v, i) => {
    const h = ((height - pad.top - pad.bottom) * v) / max;
    const bx = pad.left + band * i + (band - bw) / 2;
    const by = height - pad.bottom - h;
    const r = Math.min(4, h);
    html += `<g class="bar" data-i="${i}" style="--i:${i}"><rect x="${pad.left + band * i}" y="${pad.top}" width="${band}" height="${height - pad.top - pad.bottom}" fill="transparent"/>
      <path d="M${bx},${by + h}V${by + r}Q${bx},${by} ${bx + r},${by}H${bx + bw - r}Q${bx + bw},${by} ${bx + bw},${by + r}V${by + h}Z" fill="${color}"/>
      <text x="${bx + bw / 2}" y="${height - 8}" text-anchor="middle" class="axis-label" fill="var(--text-tertiary)">${labels[i]}</text></g>`;
  });
  svg.insertAdjacentHTML("beforeend", html);
  svg.querySelectorAll(".bar").forEach((g) => {
    g.addEventListener("pointerenter", () => {
      const i = Number(g.dataset.i);
      el.setAttribute("data-hover", "");
      tip.innerHTML = `<div class="t-caption t-tertiary">${labels[i]}</div><div class="n-chart__tip-row"><span>${name}</span><b>${format(values[i])}</b></div>`;
      const r = svg.getBoundingClientRect();
      const scale = r.width / width;
      const cx = (pad.left + band * i + band / 2) * scale;
      tip.style.setProperty("--tx", `${Math.min(r.width - tip.offsetWidth, Math.max(0, cx - tip.offsetWidth / 2))}px`);
      tip.style.setProperty("--ty", `${svg.offsetTop - 8}px`);
    });
    g.addEventListener("pointerleave", () => el.removeAttribute("data-hover"));
  });
}
