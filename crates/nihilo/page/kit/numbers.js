// Numbers as people read them.

import { locale } from "./words.js";

export const clamp = (v, low, high) => Math.min(Math.max(v, low), high);

const formats = new Map();
export function plain(value, options = {}) {
  const key = locale() + JSON.stringify(options);
  if (!formats.has(key)) formats.set(key, new Intl.NumberFormat(locale(), options));
  return formats.get(key).format(value);
}
export const fixed = (value, digits) => plain(value, { minimumFractionDigits: digits, maximumFractionDigits: digits });

const PREFIXES = [[1e9, "G"], [1e6, "M"], [1e3, "k"], [1, ""], [1e-3, "m"], [1e-6, "\u00b5"], [1e-9, "n"], [1e-12, "p"]];
export const prefix = (size) => PREFIXES.find(([s]) => size >= s * 0.9995) ?? PREFIXES.at(-1);

/** `0.0284` amperes as `28.4 mA`. */
export function si(value, unit, digits = 3) {
  const size = Math.abs(value), [scale, letter] = size === 0 ? [1, ""] : prefix(size);
  return `${plain(value / scale, { maximumSignificantDigits: digits })}\u00a0${letter}${unit}`;
}
export const seconds = (t, digits = 1) => `${fixed(t, digits)}\u00a0s`;

const DEGREES = 180 / Math.PI;
/** Units that people read in another way than the source counts: how many of theirs one is, what stands behind it, digits. */
const READ = {
  rad: [DEGREES, "\u00b0", 1], "rad/s": [DEGREES, "\u00b0/s", 0], m: [1000, "\u00a0mm", 1], "m/s": [1, "\u00a0m/s", 2], "N m": [1, "\u00a0N\u00b7m", 1], N: [1, "\u00a0N", 1],
  K: [1, "\u00a0K", 1], "%": [100, "\u00a0%", 0], "\u00b0C": [1, "\u00a0\u00b0C", 1], C: [1, "\u00a0\u00b0C", 1],
};
/** Less than this of a unit is nothing, for whoever looks at a device. */
const NOTHING = { V: 5e-4, A: 5e-7 };

export function shown(value, unit) {
  if (value == null || Number.isNaN(value)) return "\u2013";
  const read = READ[unit];
  if (read) {
    const [times, behind, digits] = read, most = unit === "\u00b0C" || unit === "C" || unit === "%" ? { maximumFractionDigits: 1 } : { minimumFractionDigits: digits, maximumFractionDigits: digits };
    const v = value * times;
    // `-0.0` is no number for people.
    return plain(Math.abs(v) < 0.5 * 10 ** -(digits || most.maximumFractionDigits) ? 0 : v, most) + behind;
  }
  if (Math.abs(value) < (NOTHING[unit] ?? 0)) return `0\u00a0${unit}`;
  return unit ? si(value, unit) : plain(value, { maximumSignificantDigits: 4 });
}
/** How a whole axis that goes up to `most` counts: times what, and what stands behind each number. */
export function counted(unit, most) {
  const read = READ[unit];
  if (read) return [read[0], unit === "rad" || unit === "%" ? read[1] : ""];
  if (!["V", "A"].includes(unit)) return [1, ""];
  const [size, letter] = prefix(most);
  return [1 / size, `\u00a0${letter}${unit}`];
}
