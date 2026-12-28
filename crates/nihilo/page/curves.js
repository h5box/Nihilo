// What was: numbers of each moment, and curves of them, one under the other with one time axis.

import { clamp, counted, fixed, seconds } from "./kit/numbers.js";
import { paint } from "./kit/style.js";

/** Seconds that are kept, and rows in them at the most. */
const KEEP = 125, ROWS = 9000;

export class History {
  constructor() { this.clear(); }
  clear() { this.rows = []; }
  add(row) {
    // Going back in time is another beginning.
    if (this.rows.length && row.at < this.rows.at(-1).at) this.clear();
    this.rows.push(row);
    if (this.rows.length > ROWS || (this.rows.length > 600 && this.rows[300].at < row.at - KEEP)) this.rows.splice(0, 300);
  }
  end() { return this.rows.at(-1)?.at ?? 0; }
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

/** Draws one curve. `from`, `to`: seconds at both ends; `pointer`: the moment that is looked at, or null. */
export function curve(canvas, history, index, { from, to, limits, least, pointer, unit }) {
  const dense = Math.min(devicePixelRatio || 1, 2), wide = canvas.clientWidth, high = canvas.clientHeight;
  if (!wide) return;
  const size = [Math.round(wide * dense), Math.round(high * dense)];
  if (canvas.width !== size[0] || canvas.height !== size[1]) [canvas.width, canvas.height] = size;
  const c = canvas.getContext("2d"), { rows } = history;
  c.setTransform(dense, 0, 0, dense, 0, 0);
  c.clearRect(0, 0, wide, high);
  const first = history.find(from), last = rows.length - 1;
  let [low, top] = [Infinity, -Infinity];
  for (let i = first; i <= last; i++) { const v = rows[i].values[index]; if (v < low) low = v; if (v > top) top = v; }
  if (!(low <= top)) [low, top] = [0, 1];
  // Noise of a thousandth is no curve: nothing is drawn larger than it is worth.
  const room = Math.max(top - low, least, Math.abs(top) * 0.02), middle = (low + top) / 2;
  if (low >= 0 && low < room) (low = 0), (top = Math.max(top, room));
  else if (top - low < room) (low = middle - room / 2), (top = middle + room / 2);
  // A limit is shown as soon as something comes near it.
  for (const l of limits ?? []) { if (l > top && top > 0.6 * l) top = l * 1.02; if (l < low && low < 0.6 * l) low = l * 1.02; }
  const [up, down] = [5, high - 5], x = (t) => ((t - from) / (to - from)) * wide, y = (v) => down - ((v - low) / (top - low || 1)) * (down - up);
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
  c.strokeStyle = series;
  [c.lineWidth, c.lineJoin] = [2, "round"];
  c.beginPath();
  // One stroke from the lowest to the highest of each column of pixels.
  let column = null;
  const close = () => { if (column) c.lineTo(column.x, y(column.low)), c.lineTo(column.x, y(column.high)), c.lineTo(column.x, y(column.last)); };
  for (let i = first; i <= last; i++) {
    const px = Math.round(x(rows[i].at)), v = rows[i].values[index];
    if (column?.x === px) { column.low = Math.min(column.low, v), column.high = Math.max(column.high, v), column.last = v; continue; }
    close();
    column = { x: px, low: v, high: v, last: v };
  }
  close();
  c.stroke();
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
  if (pointer == null || !rows.length) return;
  const here = rows[history.find(pointer)];
  c.strokeStyle = soft;
  c.lineWidth = 1;
  c.beginPath(), c.moveTo(x(here.at), 0), c.lineTo(x(here.at), high), c.stroke();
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
  const c = canvas.getContext("2d"), step = round(to - from, 4), digits = clamp(-Math.floor(Math.log10(step) + 1e-9), 0, 3);
  c.setTransform(dense, 0, 0, dense, 0, 0);
  c.font = `13px ${getComputedStyle(document.body).fontFamily}`;
  c.fillStyle = paint("soft");
  c.textBaseline = "middle";
  for (let t = Math.max(Math.ceil(from / step), 0) * step; t <= to; t += step) {
    const text = seconds(t, digits), half = c.measureText(text).width / 2;
    c.fillText(text, clamp(((t - from) / (to - from)) * wide - half, 0, wide - 2 * half), high / 2);
  }
}
