// How the page is arranged: as `view.toml` beside the source says, or as somebody tries it at the moment.

import { cell, derived, effect } from "./kit/core.js";
import { lang, T } from "./kit/words.js";
import { ink, isDark, tint } from "./kit/style.js";
import { arranged, called, panels, there, view } from "./store.js";
import { stage } from "./stage.js";

/** What somebody tries, until it is saved or left. */
export const draft = cell(null);
export const arranging = () => draft() !== null;
const NOTHING = { tabs: [], panels: [], looks: [], theme: null, background: null, ground: null };
export const plan = derived(() => ({ ...NOTHING, ...(draft() ?? arranged()) }));
/** Changes what is tried. */
export const arrange = (change) => draft.set((d) => ({ ...d, ...change }));
export const begins = () => { draft.set(structuredClone({ ...NOTHING, ...arranged.peek() })), view.tab.set(ARRANGE.id); };
/** The sheet of the mode itself. */
export const ARRANGE = { id: "arrange", title: T("arrange") };

/** A name in the language of the reader: the file has one for all, or one for each. */
export const nameOf = (name) => (typeof name === "string" ? called(name) : name?.[lang()] ?? name?.en ?? Object.values(name ?? {})[0] ?? "");
export const thing = (id) => there().things.find((x) => x.id === id);

/** What draws a panel of somebody's own; panels/own.js says it. */
let drawsOwn = () => null;
export const ownBy = (f) => { drawsOwn = f; };
const own = derived(() => plan().panels.map((p, i) => ({ id: p.id, title: () => nameOf(p.name), view: () => drawsOwn(i) })));
/** All sheets that there are at the moment, those of the source first. */
export const all = derived(() => [...own(), ...panels().filter((p) => p.when?.() ?? true)]);
/** What was recorded has the place of what goes on. */
const isCalled = (sheet, id) => sheet.id === id || (id === "run" && sheet.id === "played");
export const sheets = derived(() => {
  const { tabs } = plan(), named = tabs.flatMap((id) => all().filter((s) => isCalled(s, id)));
  return named.length ? { front: named, rest: all().filter((s) => !named.includes(s)) } : { front: all(), rest: [] };
});
/** The names of the tabs in their order, also of those that the file leaves to the page. */
export const order = () => (plan().tabs.length ? plan().tabs : all().map((s) => (s.id === "played" ? "run" : s.id)));
export const more = { id: "more", title: T("more_sheets") };
/** What is open, or the first one. */
export const sheet = derived(() => {
  const { front, rest } = sheets(), tab = view.tab();
  if (arranging() && tab === ARRANGE.id) return ARRANGE;
  return tab === more.id && rest.length ? more : [...front, ...rest].find((s) => s.id === tab) ?? front.find((s) => isCalled(s, tab)) ?? front[0];
});

const radians = (degrees) => (degrees * Math.PI) / 180, degrees = (radians) => Math.round((radians * 1800) / Math.PI) / 10;
const eyeOf = (look) => ({ turn: radians(look.turn), tilt: radians(look.tilt), near: look.near, shift: [0, 0], aim: [0, 0, 0] });
export function looksFrom(look, now) {
  const s = stage.peek();
  if (!s) return;
  view.apart.set(look.apart);
  s.take(look.apart, now);
  now ? s.stands_at(eyeOf(look)) : s.look(eyeOf(look));
}
/** Where one looks from at the moment, as the file has it. */
export const lookNow = (name) => {
  const { turn, tilt, near } = stage.peek().eye, around = ((degrees(turn) + 180) % 360 + 360) % 360 - 180;
  return { name, turn: Math.round(around * 10) / 10, tilt: degrees(tilt), near: Math.round(near * 1000) / 1000, apart: Math.round(view.apart.peek() * 100) / 100 };
};

/** Colours and ground follow the file; the first place to look from is where the page begins, once. */
export function follows() {
  const first = arranged.peek();
  if (first && (first.tabs.length || first.panels.length)) view.tab.set(sheets.peek().front[0]?.id ?? "run");
  effect(() => { const { theme, background } = plan(); tint(theme, background); });
  effect(() => { const s = stage(), { ground } = plan(); if (s && s.grid !== (ground ?? true)) (s.grid = ground ?? true), s.unlit(); });
  let begun = false;
  effect(() => {
    const s = stage(), [look] = plan().looks;
    if (!s) return;
    s.home = look ? eyeOf(look) : undefined;
    if (look && !begun) looksFrom(look, true);
    begun = true;
  });
}

const word = (text) => JSON.stringify(text);
const named = (name) => (typeof name === "string" ? word(name) : `{ ${Object.entries(name).map(([l, text]) => `${l} = ${word(text)}`).join(", ")} }`);
/** The file that says what is tried. */
export function written({ tabs, panels: own, looks, theme, background, ground } = plan()) {
  const id = (tab) => { const p = own.find((p) => p.id === tab); return p ? (typeof p.name === "string" ? p.name : p.name.en ?? Object.values(p.name)[0]) : tab; };
  const item = (x) => (x.name || x.as ? `{ ${[`id = ${word(x.id)}`, x.as && `as = ${word(x.as)}`, x.name && `name = ${named(x.name)}`].filter(Boolean).join(", ")} }` : word(x.id));
  const out = ["# How the page of this device is arranged: `nihilo explain T021`."];
  if (tabs.length) out.push(`tabs = [${tabs.map((t) => word(id(t))).join(", ")}]`);
  if (theme) out.push(`theme = ${word(theme)}`);
  if (background) out.push(`background = ${word(background)}`);
  if (ground === false) out.push("ground = false");
  for (const p of own) out.push("", "[[panel]]", `name = ${named(p.name)}`, p.show.length ? `show = [\n${p.show.map((x) => `    ${item(x)},\n`).join("")}]` : "show = []");
  for (const l of looks) out.push("", "[[look]]", `name = ${named(l.name)}`, `turn = ${l.turn}`, `tilt = ${l.tilt}`, `near = ${l.near}`, ...(l.apart ? [`apart = ${l.apart}`] : []));
  return `${out.join("\n")}\n`;
}
export const backgroundNow = () => plan().background ?? (isDark() ? "#202327" : ink("ground"));
