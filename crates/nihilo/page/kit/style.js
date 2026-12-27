// What the style sheet knows, for what is drawn on a canvas.

import { cell } from "./core.js";

const root = () => document.documentElement;
export const ink = (name) => getComputedStyle(root()).getPropertyValue(`--${name}`).trim();

const darkness = matchMedia("(prefers-color-scheme: dark)");
export const dark = cell(darkness.matches);
export const isDark = () => dark.peek();
export const still = matchMedia("(prefers-reduced-motion: reduce)");

/** A colour that is another one in the dark, as a canvas takes it. */
let known = new Map(), probe = null;
export function paint(name) {
  if (!known.has(name)) {
    if (!probe) document.body.append((probe = Object.assign(document.createElement("i"), { hidden: true })));
    probe.style.color = `var(--${name})`;
    known.set(name, getComputedStyle(probe).color);
  }
  return known.get(name);
}
darkness.addEventListener("change", () => ((known = new Map()), dark.set(darkness.matches)));
