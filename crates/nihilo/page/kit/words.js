// The language of the reader. `t("key")` is the sentence now, `T("key")` one that changes with the language, for a child of `h`.

import { cell, h } from "./core.js";

const LOCALES = { en: "en-US", zh: "zh-CN" };
let texts = { en: {} };

export const lang = cell("en");
export const locale = () => LOCALES[lang()];

/** Gives the sentences of all languages, in one table or several, and chooses the language that the reader has asked the browser for. */
export function speak(...tables) {
  const all = (texts = Object.fromEntries(Object.keys(tables[0]).map((l) => [l, Object.assign({}, ...tables.map((table) => table[l]))])));
  const wants = (navigator.languages ?? [navigator.language]).map((l) => Object.keys(all).find((s) => l.toLowerCase().startsWith(s)));
  lang.set(wants.find(Boolean) ?? "en");
}
export const languages = () => Object.keys(texts);

export function t(key, parts = {}) {
  const text = texts[lang()][key] ?? texts.en[key];
  if (text === undefined) throw new Error(`no text for ${key}`);
  return text.replace(/\{(\w+)\}/g, (all, name) => parts[name] ?? all);
}
/** Two words behind each other: with a space, but not between Chinese ones. */
const HAN = /\p{Script=Han}/u;
export const behind = (a, b) => `${a}${HAN.test(a.at(-1)) && HAN.test(b[0]) ? "" : " "}${b}`;
export const T = (key, parts) => () => t(key, parts);
/** The same for a sentence with commands between `, which are set as such. */
export const told = (key, parts) => () => t(key, parts).split("`").map((s, i) => (i % 2 ? h("code", {}, s) : s));
/** A list of words that a text table has under one key. */
export const wordOf = (table, key) => texts[lang()][table]?.[key];
