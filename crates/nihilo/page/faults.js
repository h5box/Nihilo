// What `check` says of the source, at the parts that it is about.

import { derived, h } from "./kit/core.js";
import { choose, found, nodeName, scene, tree } from "./store.js";
import { bodiesOf, focus, pinned, stage } from "./stage.js";

const folder = (file) => file?.replace(/:\d+$/, "").split("/").slice(0, -1).join("/") ?? "";
/** The nodes that a complaint is about. In a machine a board says `u3`, and the page calls it `hub/u3`: the file says which boards are meant. A pin
 *  stands for its part. */
export function nodesOf(d) {
  const all = [...tree().values()], file = d.span ? folder(d.span.file) : null;
  const here = (n) => (file !== null ? folder(n.from) === file : d.message.startsWith(`${folder(n.from).split("/")[0]}: `));
  const by = (name) => { const same = tree().get(name); return same ? [same] : all.filter((n) => n.id.endsWith(`/${name}`) && here(n)); };
  const of = (name) => { const found = by(name); return found.length || !name.includes(".") ? found : by(name.slice(0, name.lastIndexOf("."))); };
  return [...new Set((d.subject ?? []).flatMap(of))];
}
const isWorse = (a, b) => a === "error" && b !== "error";
/** Each part of which something is said, with all of that. */
export const marked = derived(() => {
  const out = new Map();
  for (const d of found()) for (const node of nodesOf(d)) {
    const one = out.get(node.id) ?? { node, severity: d.severity, all: [] };
    if (isWorse(d.severity, one.severity)) one.severity = d.severity;
    one.all.push(d);
    out.set(node.id, one);
  }
  return out;
});
export const goTo = (node) => (choose(node.id), focus(node));

/** A mark over each of them in the picture, which goes along with it. */
export function Marks() {
  return () => {
    // Another scene has other bodies.
    if (!stage() || !scene()) return null;
    return [...marked().values()].map(({ node, severity, all }) => {
      const mark = h("button", { type: "button", class: `flag ${severity}`, title: all.map((d) => d.message).join("\n"), "aria-label": `${nodeName(node)}: ${all.map((d) => d.message).join(" ")}`, onClick: () => goTo(node) }, "!");
      // At the part itself, and not in the middle between it and what belongs to it.
      pinned(mark, () => { const own = bodiesOf({ at: node.at }); return own.length ? own : bodiesOf(node); });
      return mark;
    });
  };
}
/** What is said of the part that is chosen. */
export const Said = ({ of: node }) => () => { const one = marked().get(node.id); return one && h("ul", { class: "said_" }, one.all.map((d) => h("li", { class: d.severity }, d.message, d.help && h("small", {}, d.help)))); };
