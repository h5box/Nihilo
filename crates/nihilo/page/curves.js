// What was: numbers of each moment, and curves of them, one under the other with one time axis.

import { clamp, counted, fixed, seconds, shown, si } from "./kit/numbers.js";
import { paint } from "./kit/style.js";

/** Seconds that are kept, and rows in them at the most. */
const KEEP = 125, ROWS = 9000;

export class History {
  /** `recording`: a run that is over and stands in the place of the rows, see recording.js. */
  constructor() { (this.recording = null), this.clear(); }
  clear() { this.rows = []; }
  add(row) {
    if (this.recording) return;
    // Going back in time is another beginning.
    if (this.rows.length && row.at < this.rows.at(-1).at) this.clear();
    this.rows.push(row);
    if (this.rows.length > ROWS || (this.rows.length > 600 && this.rows[300].at < row.at - KEEP)) this.rows.splice(0, 300);
  }
  end() { return this.recording?.seconds ?? this.rows.at(-1)?.at ?? 0; }
  /** What stood there at a moment: `row(at).values[i]`. */
  row(at) {
    const { recording: r } = this;
    return r ? { at, values: Array.from(r.traces, (_, i) => r.value(i, at)) } : this.rows[this.find(at)];
  }
  /** Lowest and highest where nobody knows more than that a value was between them. */
  between(i, at) { return this.recording?.between(i, at) ?? null; }
  /** What there is to draw of a curve: lines of `[seconds, low, high, last]`, one stroke for each column of pixels, and bands of `[from, to, low,
   *  high]` where only the range is known. */
  strokes(i, from, to, wide) {
    if (this.recording) return this.recording.strokes(i, from, to, wide);
    const { rows } = this, line = [];
    let column = null;
    for (let k = this.find(from); k < rows.length && rows[k].at <= to; k++) {
      const px = Math.round(((rows[k].at - from) / (to - from)) * wide), v = rows[k].values[i];
      if (column === px) { const c = line.at(-1); (c[1] = Math.min(c[1], v)), (c[2] = Math.max(c[2], v)), (c[3] = v); continue; }
      line.push([from + (px / wide) * (to - from), v, v, v]), (column = px);
    }
    return { lines: line.length ? [line] : [], bands: [] };
  }
  /** The last row that is not behind `at`. */
  find(at) {
    let [low, high] = [0, this.rows.length - 1];
    while (low < high) { const middle = (low + high + 1) >> 1; this.rows[middle].at <= at ? (low = middle) : (high = middle - 1); }
    return Math.max(low, 0);
  }
}

/** 1, 2 or 5 times a power of ten, so that about `count` of them make `span`. */
function round(span, count) {
  const step = span / count, ten = 10 ** Math.floor(Math.log10(step));
  return [1, 2, 5, 10].map((x) => x * ten).find((x) => x >= step * 0.999);
}

/** Of how many strokes one may stand out without the others being drawn flat for it, and by how many times what the others need. */
const SELDOM = 0.02, FAR = 8;
/** From where to where a curve is drawn. What is there for a moment only and far outside, as the current that fills the capacitors when a cable is put
 *  in, would make a straight line of all the rest: it is `cut`, `[from, value, to]` for each place where the curve goes out of the picture, and its
 *  value is written there. Nothing is cut for the sake of a rest in which less than `least` happens. */
export function range(lines, bands, least = 0) {
  const all = [...lines.flat(), ...bands.map((b) => b.slice(1))].map(([, v, w]) => [v, w]), few = Math.floor(all.length * SELDOM);
  if (!all.length) return { low: 0, top: 1, cut: [] };
  const lows = all.map((a) => a[0]).sort((a, b) => a - b), tops = all.map((a) => a[1]).sort((a, b) => b - a), usual = [lows[few], tops[few]];
  const needs = few > 0 && usual[1] - usual[0] > least ? FAR * Math.max(usual[1] - usual[0], ...usual.map(Math.abs)) : Infinity, near = (v) => v >= usual[0] - needs && v <= usual[1] + needs, low = lows.find(near), top = tops.find(near);
  const cut = [];
  for (const line of lines) line.forEach(([t, v, w], i) => {
    const out = w > top ? w : v < low ? v : null, before = cut.at(-1);
    if (out === null) return;
    // Strokes beside each other are one pulse.
    if (before && before.line === line && before.i === i - 1 && before[1] > top === out > top) (before.i = i), (before[2] = t), (before[1] = out > top ? Math.max(before[1], out) : Math.min(before[1], out));
    else cut.push(Object.assign([t, out, t], { line, i }));
  });
  return { low, top, cut: cut.map(([from, v, to]) => [from, v, to]) };
}

/** Draws one curve. `from`, `to`: seconds at both ends; `pointer`: the moment that is looked at, or null. */
export function curve(canvas, history, index, { from, to, limits, least, pointer, unit }) {
  const dense = Math.min(devicePixelRatio || 1, 2), wide = canvas.clientWidth, high = canvas.clientHeight;
  if (!wide) return;
  const size = [Math.round(wide * dense), Math.round(high * dense)];
  if (canvas.width !== size[0] || canvas.height !== size[1]) [canvas.width, canvas.height] = size;
  const c = canvas.getContext("2d"), { lines, bands } = history.strokes(index, from, to, wide);
  c.setTransform(dense, 0, 0, dense, 0, 0);
  c.clearRect(0, 0, wide, high);
  let { low, top, cut } = range(lines, bands, least);
  // Noise of a thousandth is no curve: nothing is drawn larger than it is worth.
  const room = Math.max(top - low, least, Math.abs(top) * 0.02), middle = (low + top) / 2;
  if (low >= 0 && low < room) (low = 0), (top = Math.max(top, room));
  else if (top - low < room) (low = middle - room / 2), (top = middle + room / 2);
  // A limit is shown as soon as something comes near it.
  for (const l of limits ?? []) { if (l > top && top > 0.6 * l) top = l * 1.02; if (l < low && low < 0.6 * l) low = l * 1.02; }
  const [up, down] = [cut.some((c) => c[1] > top) ? 20 : 5, high - (cut.some((c) => c[1] < low) ? 20 : 5)], x = (t) => ((t - from) / (to - from)) * wide, y = (v) => down - ((v - low) / (top - low || 1)) * (down - up);
  const [grid, soft, series, limit] = ["line", "soft", "series", "limit"].map(paint);
  c.font = `13px ${getComputedStyle(document.body).fontFamily}`;
  c.lineWidth = 1;
  const [times, behind] = counted(unit, Math.max(Math.abs(low), Math.abs(top))), step = round((top - low) * times, 3) / times, marks = [];
  for (let v = Math.ceil(low / step) * step; v <= top + step * 1e-6; v += step) marks.push(Math.abs(v) < step * 1e-6 ? 0 : v);
  c.strokeStyle = grid;
  for (const v of marks) { c.beginPath(); c.moveTo(0, Math.round(y(v)) + 0.5); c.lineTo(wide, Math.round(y(v)) + 0.5); c.stroke(); }
  c.strokeStyle = limit;
  c.setLineDash([5, 4]);
  for (const l of limits ?? []) if (l >= low && l <= top) { c.beginPath(); c.moveTo(0, y(l)); c.lineTo(wide, y(l)); c.stroke(); }
  c.setLineDash([]);
  if (bands.length) {
    c.fillStyle = series;
    c.globalAlpha = 0.28;
    c.beginPath();
    for (const [a, b, v, w] of bands) c.rect(x(a), y(w) - 1, x(b) - x(a) + 0.5, y(v) - y(w) + 2);
    c.fill();
    c.globalAlpha = 1;
  }
  c.strokeStyle = series;
  [c.lineWidth, c.lineJoin] = [2, "round"];
  c.beginPath();
  for (const line of lines) line.forEach(([t, v, w, last], i) => { const px = x(t); i ? c.lineTo(px, y(v)) : c.moveTo(px, y(v)); if (w > v) c.lineTo(px, y(w)), c.lineTo(px, y(last)); });
  c.stroke();
  // What goes out of the picture says how far.
  c.textBaseline = "middle";
  let last = -Infinity;
  for (const [a, v] of cut) {
    const text = `${v > top ? "\u2191" : "\u2193"} ${shown(v, unit)}`, room = c.measureText(text).width, at = clamp(x(a) + 6, 44, wide - room - 4);
    if (at < last + 8) continue;
    c.fillStyle = series, c.fillText(text, at, v > top ? 9 : high - 9), (last = at + room);
  }
  // The numbers stand on the ground of the page, so that the curve does not go through them.
  c.textBaseline = "middle";
  const digits = clamp(-Math.floor(Math.log10(step * times) + 1e-9), 0, 6);
  for (const v of marks.length > 2 ? [marks[0], marks.at(-1)] : marks) {
    const text = fixed(v * times, digits) + behind, at = clamp(y(v), 9, high - 9);
    c.fillStyle = paint("page");
    c.globalAlpha = 0.85;
    c.fillRect(0, at - 8, c.measureText(text).width + 6, 16);
    c.globalAlpha = 1;
    c.fillStyle = soft;
    c.fillText(text, 2, at);
  }
  const here = pointer == null ? null : history.row(pointer);
  if (!here || here.at < from || here.at > to) return;
  c.strokeStyle = soft;
  c.lineWidth = 1;
  c.beginPath(), c.moveTo(x(here.at), 0), c.lineTo(x(here.at), high), c.stroke();
  if (Number.isNaN(here.values[index])) return;
  c.fillStyle = paint("page");
  c.beginPath(), c.arc(x(here.at), y(here.values[index]), 6, 0, 7), c.fill();
  c.fillStyle = series;
  c.beginPath(), c.arc(x(here.at), y(here.values[index]), 4, 0, 7), c.fill();
}

/** The one axis below all curves. */
export function axis(canvas, { from, to }) {
  const dense = Math.min(devicePixelRatio || 1, 2), wide = canvas.clientWidth, high = canvas.clientHeight;
  if (!wide) return;
  [canvas.width, canvas.height] = [Math.round(wide * dense), Math.round(high * dense)];
  const c = canvas.getContext("2d"), step = round(to - from, 4), digits = clamp(-Math.floor(Math.log10(step) + 1e-9), 0, 9), first = Math.max(Math.ceil(from / step - 1e-6), 0);
  // Where the moments differ only in their last digits, they are counted from the first.
  const near = to / step > 5000;
  c.setTransform(dense, 0, 0, dense, 0, 0);
  c.font = `13px ${getComputedStyle(document.body).fontFamily}`;
  c.fillStyle = paint("soft");
  c.textBaseline = "middle";
  let free = 0;
  for (let i = first; i * step <= to; i++) {
    const text = near && i > first ? `+${si((i - first) * step, "s", 4)}` : seconds(i * step, digits), half = c.measureText(text).width / 2;
    const at = clamp(((i * step - from) / (to - from)) * wide - half, 0, wide - 2 * half);
    // One number is not written over another.
    if (at >= free) c.fillText(text, at, high / 2), (free = at + 2 * half + 8);
  }
}
