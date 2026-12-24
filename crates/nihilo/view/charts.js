// Pictures of numbers: bars against a limit, voltages over time, eyes. Colours
// come from the style, so that they follow light and dark.

// ---------------------------------------------------------------------------
// The note at the pointer

const tip = {
  node: el("div", { class: "tip", role: "status", hidden: true }),
  show(x, y, ...content) {
    const { node } = this;
    put(node, content);
    node.hidden = false;
    const { width, height } = node.getBoundingClientRect();
    node.style.setProperty("left", `${clamp(x + 14, 8, innerWidth - width - 8)}px`);
    node.style.setProperty("top", `${y + 18 + height > innerHeight ? y - height - 12 : y + 18}px`);
  },
  hide() {
    this.node.hidden = true;
  },
};

// ---------------------------------------------------------------------------
// Bars

/** How much of a limit is used up. More than all of it is a different thing, not
 *  a longer bar. */
function meter(value, limit, from = 0) {
  if (value == null || limit == null) return null;
  // Where nothing at all is allowed, anything is too much.
  const share = limit > from ? (value - from) / (limit - from) : value > limit ? Infinity : 0;
  return el("span", { class: `meter${share > 1 ? " over" : ""}`, "aria-hidden": "true" },
    el("i", { style: { width: `${100 * clamp(share, 0, 1)}%` } }));
}

// ---------------------------------------------------------------------------
// Voltages over time

const BLOCK = 64;

/** One wave, unpacked: the stretches with every point, and between them the
 *  range of each step. */
const trace = once((wave) => {
  const pieces = wave.pieces.map((text) => {
    const list = new Numbers(unpack(text));
    const n = list.next();
    const [time, volts] = [new Float64Array(n), new Float32Array(n)];
    let [t, v] = [0, 0];
    for (let i = 0; i < n; i++) {
      time[i] = (t += list.next()) / 1e9;
      volts[i] = wave.low + (v += list.signed()) * wave.unit;
    }
    const blocks = new Float32Array(2 * Math.ceil(n / BLOCK));
    for (let i = 0; i < n; i++) {
      const b = 2 * Math.floor(i / BLOCK);
      const first = i % BLOCK === 0;
      blocks[b] = first ? volts[i] : Math.min(blocks[b], volts[i]);
      blocks[b + 1] = first ? volts[i] : Math.max(blocks[b + 1], volts[i]);
    }
    return { time, volts, blocks };
  });
  let hull = null;
  if (wave.hull) {
    const list = new Numbers(unpack(wave.hull.ranges));
    const ranges = [];
    let low = 0;
    while (list.at < list.bytes.length) {
      low += list.signed();
      ranges.push([wave.low + low * wave.unit, wave.low + (low + list.next()) * wave.unit]);
    }
    hull = { step: wave.hull.step, ranges };
  }
  return { pieces, hull };
});

/** The first place in `list` that is greater than `v`. */
function after(list, v) {
  let [a, b] = [0, list.length];
  while (a < b) {
    const m = (a + b) >> 1;
    if (list[m] > v) b = m;
    else a = m + 1;
  }
  return a;
}

/** The voltage between two points of a piece. */
function between(piece, t) {
  const i = clamp(after(piece.time, t), 1, piece.time.length - 1);
  const [a, b] = [piece.time[i - 1], piece.time[i] ?? piece.time[i - 1]];
  const [u, v] = [piece.volts[i - 1], piece.volts[i] ?? piece.volts[i - 1]];
  return b > a ? u + (v - u) * clamp((t - a) / (b - a), 0, 1) : v;
}

/** Lowest and highest of the points `i` to `j`. */
function rangeOf({ volts, blocks }, i, j) {
  let [low, high] = [Infinity, -Infinity];
  while (i < j) {
    if (i % BLOCK === 0 && i + BLOCK <= j) {
      low = Math.min(low, blocks[(2 * i) / BLOCK]);
      high = Math.max(high, blocks[(2 * i) / BLOCK + 1]);
      i += BLOCK;
    } else {
      low = Math.min(low, volts[i]);
      high = Math.max(high, volts[i]);
      i++;
    }
  }
  return [low, high];
}

/** The voltage at a moment: `[low, high]`, one and the same where it is known. */
function voltage(wave, t) {
  const { pieces, hull } = trace(wave);
  const piece = pieces.find((p) => p.time.length && p.time[0] <= t && t <= p.time.at(-1));
  if (piece) return Array(2).fill(between(piece, t));
  return hull?.ranges[clamp(Math.floor(t / hull.step), 0, hull.ranges.length - 1)] ?? null;
}

const LANE = 54;
const GAP = 34;
/** A line that moves by less volts says nothing, and is drawn small. */
const SAYING = 0.5;
/** What the height of a lane stands for. */
const spanOf = (wave) => Math.max(wave.high - wave.low, SAYING);

/** Several voltages below each other over the same time. */
class Waves {
  constructor() {
    this.canvas = el("canvas", { tabindex: 0, role: "img" });
    this.labels = el("div", { class: "lanes" });
    this.axis = el("div", { class: "axis" });
    this.node = el("div", { class: "waves" }, el("div", { class: "plot" }, this.canvas, this.labels), this.axis);
    this.waves = [];
    this.view = [0, 1];
    this.end = 1;
    new ResizeObserver(() => this.draw()).observe(this.node);
    this.controls();
  }

  /** `waves` as `{ wave, name }`, over `end` seconds. */
  set(waves, end, marks) {
    Object.assign(this, { waves, end, marks });
    this.canvas.setAttribute("aria-label", words("waves_label"));
    this.look(...this.view);
  }

  look(from, to) {
    const wide = clamp(to - from, 2e-7, this.end);
    from = clamp(from, 0, this.end - wide);
    this.view = [from, from + wide];
    this.draw();
    this.changed?.();
  }

  zoom(by, at = 0.5) {
    const [a, b] = this.view;
    const middle = a + (b - a) * at;
    const wide = clamp((b - a) * by, 2e-7, this.end);
    this.look(middle - wide * at, middle + wide * (1 - at));
  }

  draw() {
    const { canvas, waves } = this;
    const width = this.node.clientWidth;
    if (!width) return;
    const height = Math.max(waves.length, 1) * (LANE + GAP);
    const dense = Math.min(devicePixelRatio || 1, 2);
    [canvas.width, canvas.height] = [Math.round(width * dense), Math.round(height * dense)];
    canvas.style.setProperty("height", `${height}px`);
    const c = canvas.getContext("2d");
    c.setTransform(dense, 0, 0, dense, 0, 0);
    const [from, to] = this.view;
    const x = (t) => ((t - from) / (to - from)) * width;
    const ticks = niceTicks(from, to, width / 92);
    c.lineWidth = 1;
    c.strokeStyle = ink("grid");
    c.beginPath();
    for (const t of ticks.at) c.moveTo(Math.round(x(t)) + 0.5, 0), c.lineTo(Math.round(x(t)) + 0.5, height);
    c.stroke();
    c.strokeStyle = ink("axis");
    c.setLineDash([2, 3]);
    c.beginPath();
    for (const t of this.marks ?? []) if (t >= from && t <= to) c.moveTo(Math.round(x(t)) + 0.5, 0), c.lineTo(Math.round(x(t)) + 0.5, height);
    c.stroke();
    c.setLineDash([]);
    waves.forEach(({ wave }, i) => this.lane(c, wave, i * (LANE + GAP) + GAP - 4, width, x));
    // What is thinner than the line that is drawn is nothing.
    const end = (wave, v) => tick(Math.abs(v) < spanOf(wave) / LANE / 2 ? 0 : v, "volts");
    put(this.labels, waves.map(({ wave, name }, i) =>
      el("div", { class: "lane", style: { top: `${i * (LANE + GAP)}px`, height: `${LANE + GAP}px` } }, name,
        el("span", { class: "range" }, end(wave, wave.low), " \u2026 ", end(wave, wave.high)))));
    // Where the moments differ only in their last digits, they are counted from the first.
    const near = to / ticks.step > 2000;
    put(this.axis, ticks.at.map((t, i) => {
      const at = x(t);
      const text = near && i ? tick(t - ticks.at[0], "seconds", 4, "+") : tick(t, "exact", ticks.step);
      return el("span", { class: at < 40 ? "first" : at > width - 40 ? "last" : null, style: { left: `${(100 * at) / width}%` } }, text);
    }));
  }

  lane(c, wave, top, width, x) {
    const { pieces, hull } = trace(wave);
    const [from, to] = this.view;
    const span = spanOf(wave);
    const y = (v) => top + LANE - 5 - ((v - wave.low) / span) * (LANE - 10);
    c.strokeStyle = ink("axis");
    c.lineWidth = 1;
    c.beginPath();
    c.moveTo(0, top + LANE - 0.5);
    c.lineTo(width, top + LANE - 0.5);
    c.stroke();
    if (hull) {
      c.fillStyle = ink("band");
      c.beginPath();
      const last = Math.min(Math.ceil(to / hull.step), hull.ranges.length);
      for (let i = Math.max(Math.floor(from / hull.step), 0); i < last; i++) {
        const [low, high] = hull.ranges[i];
        const [a, b] = [x(i * hull.step), x((i + 1) * hull.step)];
        c.rect(a, y(high) - 1, b - a + 0.5, y(low) - y(high) + 2);
      }
      c.fill();
    }
    c.strokeStyle = ink("series");
    c.lineWidth = 1.5;
    c.lineJoin = "round";
    for (const piece of pieces) {
      const { time, volts } = piece;
      const [first, last] = [Math.max(after(time, from) - 1, 0), Math.min(after(time, to) + 1, time.length)];
      if (last - first < 1 || time[first] > to || time[last - 1] < from) continue;
      c.beginPath();
      if (last - first < 3 * width) {
        for (let i = first; i < last; i++) c.lineTo(x(time[i]), y(volts[i]));
      } else {
        // One upright stroke for each column of pixels.
        let i = first;
        for (let px = Math.max(Math.floor(x(time[first])), 0); px < Math.min(x(time[last - 1]) + 1, width); px++) {
          const j = after(time, from + ((px + 1) / width) * (to - from));
          const [low, high] = j > i ? rangeOf(piece, i, j) : Array(2).fill(between(piece, from + (px / width) * (to - from)));
          c.lineTo(px + 0.5, y(high) - 0.5);
          c.lineTo(px + 0.5, y(low) + 0.5);
          i = Math.max(j, i);
        }
      }
      c.stroke();
    }
  }

  /** The line at the pointer and the voltages under it. */
  read(px, clientX, clientY) {
    this.draw();
    const [from, to] = this.view;
    const width = this.node.clientWidth;
    const t = from + (px / width) * (to - from);
    const c = this.canvas.getContext("2d");
    c.strokeStyle = ink("muted");
    c.lineWidth = 1;
    c.beginPath();
    c.moveTo(Math.round(px) + 0.5, 0);
    c.lineTo(Math.round(px) + 0.5, this.waves.length * (LANE + GAP));
    c.stroke();
    const row = ({ wave, name }) => {
      const seen = voltage(wave, t);
      const text = !seen ? "\u2013" : seen[1] - seen[0] < 2e-3 ? SHOW.volts(seen[1]) : `${SHOW.volts(seen[0])} \u2026 ${SHOW.volts(seen[1])}`;
      return el("tr", null, el("td", { class: "strong" }, live(text)), el("td", null, name.cloneNode(true)));
    };
    tip.show(clientX, clientY, el("div", { class: "strong" }, live(SHOW.exact(t, to - from))), el("table", null, this.waves.map(row)));
  }

  controls() {
    const { canvas } = this;
    canvas.addEventListener("pointermove", (e) => {
      if (e.buttons || e.pointerType !== "mouse") return;
      this.read(e.offsetX, e.clientX, e.clientY);
    });
    canvas.addEventListener("pointerleave", () => (tip.hide(), this.draw()));
    canvas.addEventListener("wheel", (e) => {
      if (!e.ctrlKey && !e.metaKey) return;
      e.preventDefault();
      this.zoom(Math.exp(clamp(e.deltaY * (e.deltaMode ? 24 : 1), -120, 120) * 0.006), e.offsetX / canvas.clientWidth);
    }, { passive: false });
    const slide = (px) => {
      const by = (px / canvas.clientWidth) * (this.view[1] - this.view[0]);
      this.look(this.view[0] - by, this.view[1] - by);
    };
    drag(canvas, {
      move: (dx) => slide(dx),
      pinch: (by, x) => this.zoom(by, x / canvas.clientWidth),
      tap: (x, y, e) => e.pointerType !== "mouse" && this.read(x, e.clientX, e.clientY),
    });
    canvas.addEventListener("keydown", (e) => {
      const keys = {
        ArrowLeft: () => slide(canvas.clientWidth / 10), ArrowRight: () => slide(-canvas.clientWidth / 10),
        "+": () => this.zoom(0.5), "=": () => this.zoom(0.5), "-": () => this.zoom(2), Home: () => this.look(0, this.end),
      };
      if (e.ctrlKey || e.metaKey || e.altKey || !(e.key in keys)) return;
      e.preventDefault();
      keys[e.key]();
    });
  }
}

/** Fingers and mouse buttons on something that is dragged sideways. */
function drag(node, { move, pinch, tap }) {
  const down = new Map();
  let moved = 0;
  const spot = (e) => {
    const box = node.getBoundingClientRect();
    return [e.clientX - box.left, e.clientY - box.top];
  };
  node.addEventListener("pointerdown", (e) => {
    if (e.button) return;
    node.setPointerCapture(e.pointerId);
    down.set(e.pointerId, spot(e));
    if (down.size === 1) moved = 0;
    tip.hide();
  });
  node.addEventListener("pointermove", (e) => {
    const [now, before] = [spot(e), down.get(e.pointerId)];
    if (!before) return;
    moved += Math.abs(now[0] - before[0]);
    if (moved <= 4) return;
    down.set(e.pointerId, now);
    if (down.size > 1) {
      const [, other] = [...down].find(([id]) => id !== e.pointerId);
      const gap = (a) => Math.max(Math.abs(a[0] - other[0]), 8);
      pinch(clamp(gap(before) / gap(now), 0.5, 2), (now[0] + other[0]) / 2);
    } else move(now[0] - before[0]);
  });
  const up = (e) => {
    if (down.delete(e.pointerId) && e.type === "pointerup" && moved <= 4 && !down.size) tap?.(...spot(e), e);
  };
  node.addEventListener("pointerup", up);
  node.addEventListener("pointercancel", up);
}

/** Round moments, about `many` of them. */
function niceTicks(from, to, many) {
  const rough = (to - from) / Math.max(many, 1);
  const size = 10 ** Math.floor(Math.log10(rough));
  const step = [1, 2, 5, 10].map((v) => v * size).find((v) => v >= rough * 0.999);
  const at = [];
  for (let i = Math.max(Math.ceil(from / step - 1e-6), 0); i * step <= to + step * 1e-6; i++) at.push(i * step);
  return { at, step };
}

/** A number on an axis. */
const tick = (value, how, extra, sign = "") => el("span", { class: "n", "data-tick": value }, sign + SHOW[how](value, extra));

// ---------------------------------------------------------------------------
// Eyes

/** All edges of a line over each other, from half a bit before to one and a half
 *  bits after. */
function eyePicture(eye, path) {
  const cells = unpack(eye.cells);
  const canvas = el("canvas", { width: eye.columns, height: eye.rows, role: "img", "aria-label": words("eye_title") });
  const paint = () => {
    const ramp = [0, 1, 2, 3].map((i) => channels(ink(`ramp-${i}`)).map((v) => v * 255));
    const c = canvas.getContext("2d");
    const image = c.createImageData(eye.columns, eye.rows);
    for (let i = 0; i < cells.length; i++) {
      if (!cells[i]) continue;
      const place = 4 * ((eye.rows - 1 - Math.floor(i / eye.columns)) * eye.columns + (i % eye.columns));
      const s = (cells[i] / 255) * 3;
      const k = Math.min(Math.floor(s), 2);
      for (let j = 0; j < 3; j++) image.data[place + j] = mix(ramp[k][j], ramp[k + 1][j], s - k);
      image.data[place + 3] = 255;
    }
    c.putImageData(image, 0, 0);
  };
  repaint.set(path, paint);
  paint();
  const top = (v) => `${(1 - (v - eye.from_volts) / (eye.to_volts - eye.from_volts)) * 100}%`;
  const level = (key, name) =>
    el("div", { class: `level ${name}`, style: { top: top(eye[name]) } }, el("span", null, say(key, { volts: num(`${path}.${name}`, "volts") })));
  return el("div", { class: "eye" }, canvas, level("eye_high", "high"), level("eye_low", "low"));
}

/** What has to be drawn again when light turns to dark. */
const repaint = new Map();
