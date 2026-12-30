// A run that is over, as a page keeps it: every curve with all its points, or with what they lay between where there were too many.

import { clamp } from "./kit/numbers.js";
import { Numbers, once, unpack } from "./kit/pack.js";

const BLOCK = 64;

/** The first place in `list` that is greater than `v`. */
export function after(list, v) {
  let [a, b] = [0, list.length];
  while (a < b) { const m = (a + b) >> 1; list[m] > v ? (b = m) : (a = m + 1); }
  return a;
}

/** Points that belong together: between two of them the value goes evenly. */
class Piece {
  constructor(time, values) {
    const n = time.length, blocks = new Float32Array(2 * Math.ceil(n / BLOCK));
    for (let i = 0; i < n; i++) {
      const b = 2 * Math.floor(i / BLOCK), first = i % BLOCK === 0;
      blocks[b] = first ? values[i] : Math.min(blocks[b], values[i]);
      blocks[b + 1] = first ? values[i] : Math.max(blocks[b + 1], values[i]);
    }
    Object.assign(this, { time, values, blocks });
  }
  at(t) {
    const { time, values } = this, i = clamp(after(time, t), 1, Math.max(time.length - 1, 1));
    const [a, b, u, v] = [time[i - 1], time[i] ?? time[i - 1], values[i - 1], values[i] ?? values[i - 1]];
    return b > a ? u + (v - u) * clamp((t - a) / (b - a), 0, 1) : v;
  }
  /** Lowest and highest of the points `i` to `j`. */
  range(i, j) {
    const { values, blocks } = this;
    let [low, high] = [Infinity, -Infinity];
    while (i < j) {
      const whole = i % BLOCK === 0 && i + BLOCK <= j, k = (2 * i) / BLOCK;
      (low = Math.min(low, whole ? blocks[k] : values[i])), (high = Math.max(high, whole ? blocks[k + 1] : values[i])), (i += whole ? BLOCK : 1);
    }
    return [low, high];
  }
}

/** One curve: `pieces` have every point, `hull` has the range of each step of time, for what lies between them. */
class Trace {
  constructor(pieces, hull = null) { Object.assign(this, { pieces, hull }); }
  /** Lowest and highest value at a moment, one and the same where it is known; null where nobody knows anything. */
  at(t) {
    const piece = this.pieces.find((p) => p.time.length && p.time[0] <= t && t <= p.time.at(-1));
    if (piece) return Array(2).fill(piece.at(t));
    if (this.hull) return this.hull.ranges[clamp(Math.floor(t / this.hull.step), 0, this.hull.ranges.length - 1)] ?? null;
    // Behind its last point nothing has changed.
    const last = this.pieces.at(-1);
    return last?.time.length ? Array(2).fill(t < last.time[0] ? last.values[0] : last.values.at(-1)) : null;
  }
  /** What there is to draw between two moments: lines of `[seconds, low, high, last]`, and bands of `[from, to, low, high]`. */
  strokes(from, to, wide) {
    const lines = [], bands = [], { hull } = this;
    for (let i = Math.max(Math.floor(from / (hull?.step ?? 1)), 0); hull && i < Math.min(Math.ceil(to / hull.step), hull.ranges.length); i++) bands.push([i * hull.step, (i + 1) * hull.step, ...hull.ranges[i]]);
    for (const piece of this.pieces) {
      const { time, values } = piece, first = Math.max(after(time, from) - 1, 0), last = Math.min(after(time, to) + 1, time.length);
      if (last <= first || time[first] > to || (time[last - 1] < from && hull)) continue;
      const line = [];
      if (last - first < 3 * wide) for (let i = first; i < last; i++) line.push([time[i], values[i], values[i], values[i]]);
      else {
        // One upright stroke for each column of pixels.
        const each = (to - from) / wide, begin = Math.max(Math.floor((time[first] - from) / each), 0);
        for (let i = first, px = begin; px < wide && from + px * each <= time[last - 1]; px++) {
          const t = from + px * each, j = after(time, t + each), [low, high] = j > i ? piece.range(i, j) : Array(2).fill(piece.at(t));
          line.push([t, low, high, j > i ? values[j - 1] : low]);
          i = Math.max(i, j);
        }
      }
      // A curve that has ended stays where it is.
      if (!hull && line.at(-1)[0] < to) line.push([to, ...Array(3).fill(values.at(-1))]);
      lines.push(line);
    }
    return { lines, bands };
  }
}

/** Points as `src/view/waves.rs` packs them. */
const waveOf = once((wave) => {
  const pieces = wave.pieces.map((text) => {
    const list = new Numbers(unpack(text)), n = list.next(), time = new Float64Array(n), values = new Float32Array(n);
    for (let i = 0, t = 0, v = 0; i < n; i++) (time[i] = (t += list.next()) / 1e9), (values[i] = wave.low + (v += list.signed()) * wave.unit);
    return new Piece(time, values);
  });
  if (!wave.hull) return new Trace(pieces);
  const list = new Numbers(unpack(wave.hull.ranges)), ranges = [];
  for (let low = 0; list.at < list.bytes.length; ) {
    low += list.signed();
    ranges.push([wave.low + low * wave.unit, wave.low + (low + list.next()) * wave.unit]);
  }
  return new Trace(pieces, { step: wave.hull.step, ranges });
});

/** Rad, metres or shares of a quaternion: a step of a track, see nihilo-motion/src/film.rs. */
const STEP = 1e-4;
/** Moments as a film has them, in pictures. */
function trackOf({ after: apart, by, step = STEP }, every) {
  const time = new Float64Array(apart.length), values = new Float32Array(apart.length);
  for (let i = 0, t = 0, v = 0; i < apart.length; i++) (time[i] = (t += apart[i]) * every), (values[i] = (v += by[i]) * step);
  return new Trace([new Piece(time, values)]);
}

/** The pictures of a display, each as its bytes. Each is stored as the difference to the one before. */
const pictures = once((film) => {
  const all = unpack(film.data), size = all.length / film.at.length;
  for (let i = size; i < all.length; i++) all[i] ^= all[i - size];
  return film.at.map((_, k) => all.subarray(k * size, (k + 1) * size));
});
export const isDark = (film, k) => pictures(film)[k].every((v) => v === 0);
/** One picture: grey as one byte for each dot, or three for its colour. */
export function picture(film, k) {
  const kept = pictures(film)[k];
  return film.bits === 1 ? Uint8Array.from({ length: film.width * film.height }, (_, i) => ((kept[i >> 3] >> (7 - (i & 7))) & 1) * 255) : kept;
}

/** One run with its curves, those of `curves` in their order. A track and a curve of a place name the link they are of. */
export class Recording {
  constructor(run, curves) {
    this.run = run, this.seconds = run.seconds;
    const waves = new Map(run.waves.map((w) => [w.id, w]));
    const tracks = new Map((run.film?.curves ?? []).map((c) => [c.id, c]));
    this.kept = new Map();
    /** Of each curve what tells it; null for one that this run does not have. */
    this.traces = curves.map(({ id, link }) => () => {
      if (!this.kept.has(id)) this.kept.set(id, waves.has(id) ? waveOf(waves.get(id)) : tracks.has(id) ? this.track(tracks.get(id)) : (this.moves.find((m) => m.link === link)?.of ?? null));
      return this.kept.get(id);
    });
    /** What moves the links: one value of a joint, or seven of a link that is free. The place of a joint is a curve as well, which has a `link`. */
    this.moves = (run.film?.tracks ?? []).map((of) => ({ link: of.link, value: of.value, of: this.track(of) }));
  }
  track(of) { return trackOf(of, this.run.film.every); }
  /** A value that is only known to lie between two others is no number: `between` tells them. */
  value(i, t) { const b = this.between(i, t); return b && b[1] - b[0] < 2e-3 ? b[1] : NaN; }
  between(i, t) { return this.traces[i]?.()?.at(t) ?? null; }
  strokes(i, from, to, wide) { return this.traces[i]?.()?.strokes(from, to, wide) ?? { lines: [], bands: [] }; }
}
