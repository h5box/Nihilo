// What somebody says about something that he points at: `nihilo dev` writes it down for whoever works on the source, with the place there.

import { h } from "./kit/core.js";
import { Prompt, Section, Tool } from "./kit/widgets.js";
import { T } from "./kit/words.js";
import { about, chosen, nodeName, now, tree, view } from "./store.js";
import { secretary } from "./follow.js";

/** What has no node of the tree: the words of `spots`, and what it belongs to in the source. */
const CASE = new Set(["lid", "base", "plunger", "screw"]);
export const spotKind = (spot) => (CASE.has(spot.kind) || spot.kind === "board" ? spot.kind : "solid");
const fromOf = (node, spot) => node?.from ?? (spot && (CASE.has(spot.kind) ? about.peek().from?.case : about.peek().from?.board));

const One = ({ of: n }) => {
  const node = tree().get(n.about);
  return h("li", {}, h("span", {}, n.text, h("small", {}, [node ? nodeName(node) : n.about, n.from].filter(Boolean).join(" \u00b7 "))), h(Tool, { class: "close", label: T("drop_note"), on: () => secretary.peek()?.({ drop: n.number }) }, "\u00d7"));
};
const list = (all) => all.length > 0 && h("ul", { class: "lines notes" }, all.map((n) => h(One, { of: n })));

/** Below what is chosen: what was said about it, and room for more. */
export const Remark = () => () => {
  if (!secretary()) return null;
  const node = chosen(), spot = view.spot(), id = node?.id ?? (spot && spotKind(spot));
  const add = (text) => secretary.peek()?.({ add: { text, about: id ?? undefined, from: fromOf(node, spot) ?? undefined, ...(spot && { on: spot.on, at_mm: spot.at_mm }) } });
  // The field stays as it is when notes come and go: somebody may be writing in it.
  return [() => list(now.notes().filter((n) => n.about === id)), h(Prompt, { on: add, label: T("say_note") })];
};
/** All of them, with room for one about the whole. */
export const Remarks = () => () => secretary() && h(Section, { title: T("notes") }, () => list(now.notes()), !chosen() && !view.spot() && h(Remark), h("p", { class: "small soft" }, T("note_about")));
export const spotName = (spot) => T(`spot_${spotKind(spot)}`);
