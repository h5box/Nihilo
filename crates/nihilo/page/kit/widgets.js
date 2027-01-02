// What panels are made of. `of` is a cell or any function that returns the value; `on` is told of a change.

import { cell, h, effect, leaving } from "./core.js";
import { clamp } from "./numbers.js";
import { T } from "./words.js";

const get = (x) => (typeof x === "function" ? x() : x);

export const Section = ({ title, children }) => h("section", {}, title && h("h2", {}, title), children);
export const Row = ({ children }) => h("div", { class: "row" }, children);
export const Actions = ({ children }) => h("div", { class: "do" }, children);
export const Note = ({ children }) => h("p", { class: "small soft" }, children);

/** `pressed`: it stays down. */
export const Button = ({ on, pressed, strong, children }) =>
  h("button", { type: "button", class: strong ? "act" : "act quiet", "aria-pressed": pressed && (() => String(!!get(pressed))), onClick: on }, children);

/** Does something as long as a finger is on it. `keys`: a mouse that holds it leaves the keyboard to the field that has it. */
export function Hold({ of, on, keys, children }) {
  const node = h("button", { type: "button", class: () => ({ act: true, quiet: true, on: get(of) }) }, children), off = () => on(false);
  node.addEventListener("pointerdown", (e) => { try { node.setPointerCapture(e.pointerId); } catch { /* a finger that is no more */ } on(true); });
  for (const e of ["pointerup", "pointercancel", "blur", "keyup"]) node.addEventListener(e, off);
  if (keys) node.addEventListener("mousedown", (e) => e.preventDefault());
  node.addEventListener("keydown", (e) => { if ((e.key === " " || e.key === "Enter") && !e.repeat) e.preventDefault(), on(true); });
  return node;
}

/** One thing out of a line of things. `all`: `[[value, label], ..]`. */
export const Choice = ({ of, on, all }) =>
  h("div", { class: "choice" }, all.map(([value, label]) => h("button", { type: "button", "aria-pressed": () => String(get(of) === value), onClick: () => on(value) }, label)));

/** One thing out of a list that opens. */
export function Select({ of, on, all, label, class: kind }) {
  const node = h("select", { class: kind, "aria-label": label, onChange: () => on(node.value) }, () => get(all).map(([value, name]) => h("option", { value }, name)));
  effect(() => { get(all); node.value = get(of); });
  return node;
}

/** Yes or no. `value`: something at the end of the line. */
export const Tick = ({ of, on, note, value, children }) => {
  const box = h("input", { type: "checkbox", checked: () => !!get(of), onChange: () => on(box.checked) });
  return h("label", { class: "tick" }, box, h("span", {}, children, () => get(note) && h("small", {}, get(note))), value && h("span", { class: "num" }, value));
};

/** A number between two others; `range` may be a function. `text`: how it is read; `doubt`: something that is wrong with it. */
export function Slider({ of, on, range, text, label, note, doubt }) {
  const steps = 1000, held = cell(false), ends = () => get(range);
  const input = h("input", { type: "range", min: 0, max: steps, step: 1, "aria-label": label, "aria-valuetext": text, onInput: () => (held.set(true), on(ends()[0] + ((ends()[1] - ends()[0]) * input.value) / steps)), onChange: () => held.set(false) });
  // While a hand moves it, it stands where the hand is.
  effect(() => {
    const v = get(of), [low, high] = ends(), share = (x) => clamp((x - low) / (high - low || 1), 0, 1), [from, to] = [share(0), share(v)].sort((a, b) => a - b);
    if (!held()) input.value = share(v) * steps;
    // Filled from 0 if that lies in between, else from the left end.
    input.style.setProperty("--from", from || -1), input.style.setProperty("--to", to);
  });
  if (!text) return input;
  return h("div", { class: "knob" }, h("label", {}, h("span", {}, label), h("output", { class: "num" }, text)), input, () => get(note) && h("small", {}, get(note)), () => get(doubt) && h("small", { class: "out" }, get(doubt)));
}

/** Something that opens. `open` is a cell with the set of the names of all that are open. What is inside is made when it opens first. */
export function More({ id, open, title, children }) {
  const turn = (on) => { on ? open.peek().add(id) : open.peek().delete(id); open.touch(); };
  // The browser would open it first and tell of it later. Until then it would stand there empty, and whatever draws it in between would shut it again.
  const click = (e) => { e.preventDefault(); turn(!open.peek().has(id)); };
  // Who searches the page for a word opens it without a click.
  const node = h("details", { class: "more", open: () => open().has(id), onToggle: () => open.peek().has(id) !== node.open && turn(node.open) },
    h("summary", { onClick: click }, title), () => open().has(id) && children.map((c) => (c?.lazy ? c.lazy() : c)));
  return node;
}
export const lazy = (f) => ({ lazy: f });

/** Names and values: `[[name, value], ..]`. */
export const Facts = ({ of }) => h("div", { class: "facts" }, of.map(([name, value]) => [h("span", {}, name), h("span", { class: "num" }, value)]));

export function Tabs({ of, on, all }) {
  const step = (e) => {
    const by = { ArrowRight: 1, ArrowLeft: -1 }[e.key], list = get(all);
    if (!by) return;
    on(list[(list.findIndex((x) => x.id === get(of)) + by + list.length) % list.length].id);
    queueMicrotask(() => node.querySelector('[aria-selected="true"]').focus());
  };
  const node = h("nav", { role: "tablist", onKeydown: step }, () => get(all).map((x) => h("button", { type: "button", role: "tab", tabindex: () => (get(of) === x.id ? 0 : -1), "aria-selected": () => String(get(of) === x.id), onClick: () => on(x.id) }, x.title)));
  // Where not all of them have room, the one that is open is among those that one sees.
  effect(() => { get(of); queueMicrotask(() => { const open = node.querySelector('[aria-selected="true"]'); if (!open || node.scrollWidth <= node.clientWidth) return; const [all, one] = [node, open].map((x) => x.getBoundingClientRect()); node.scrollLeft += one.left + one.width / 2 - all.left - all.width / 2; }); });
  return node;
}

/** Text that grows at its end. It stays at the end unless somebody has gone up in it. */
export function Log({ of, empty }) {
  let down = true;
  const node = h("pre", { class: "said", tabindex: 0, onScroll: () => (down = node.scrollHeight - node.scrollTop - node.clientHeight < 40) });
  effect(() => {
    node.textContent = get(of) || get(empty);
    // Once it is on the page.
    if (down) queueMicrotask(() => (node.scrollTop = node.scrollHeight));
  });
  return node;
}
/** A line to write. */
export function Prompt({ on, label, number = false }) {
  const input = h("input", { type: number ? "number" : "text", step: number && "any", "aria-label": label, placeholder: label });
  const go = (e) => { e.preventDefault(); if (input.value) on(input.value), (input.value = ""); };
  return h("form", { class: "write", onSubmit: go }, input, h("button", { class: "act quiet" }, T("send")));
}

const ICONS = {
  sliders: "M2 4h8v2H2zM14 4h3v2h-3zM10 2.500h2.500v5H10zM2 13h3v2H2zM9 13h8v2H9zM5.500 11.500H8v5H5.500z",
  home: "M2 2h5v2H4v3H2zM12 2h5v5h-2V4h-3zM2 12h2v3h3v2H2zM15 12h2v5h-5v-2h3zM7 7h5v5H7z", play: "M5 3l11 6.5L5 16z", pause: "M4 3h4v13H4zM11 3h4v13h-4z",
  again: "M9.5 3a6.5 6.5 0 1 1-6.3 8h2.2a4.4 4.4 0 1 0 1.1-4.3L9 9H2V2l2.900 3.100A6.500 6.500 0 0 1 9.500 3z", more: "M8.500 4h2v4.500H15v2h-4.500V15h-2v-4.500H4v-2h4.500z", less: "M4 8.500h11v2H4z",
};
export const Icon = ({ name }) => h("svg", { viewBox: "0 0 19 19", "aria-hidden": "true" }, h("path", { d: () => ICONS[get(name)] }));
/** A picture that does something; `label` says what. */
export const Tool = ({ icon, label, on, children, class: kind }) => h("button", { type: "button", class: kind, "aria-label": label, title: label, onClick: on }, icon ? h(Icon, { name: icon }) : children);

/** Something that is drawn on a canvas again and again: `draw(canvas)` for each picture as long as it is there. */
export function Drawing({ draw, class: kind, label, ref }) {
  const node = h("canvas", { class: kind, role: "img", "aria-label": label, ref });
  drawings.add(draw_);
  function draw_() { draw(node); }
  leaving(() => drawings.delete(draw_));
  return node;
}
export const drawings = new Set();
