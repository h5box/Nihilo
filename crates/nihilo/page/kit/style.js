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
let theme = null;
const anew = () => ((known = new Map()), dark.set(theme ? theme === "dark" : darkness.matches));
darkness.addEventListener("change", anew);
/** `light` or `dark` whatever the system says, or null; and a colour behind the scene, or null for the usual ones. */
export function tint(wanted, background) {
  theme = wanted;
  wanted ? (root().dataset.theme = wanted) : delete root().dataset.theme;
  for (const name of ["--sky", "--ground"]) background ? root().style.setProperty(name, background) : root().style.removeProperty(name);
  anew();
  backdrop.touch();
}
/** Touched when what is behind the scene has another colour. */
export const backdrop = cell(0);
