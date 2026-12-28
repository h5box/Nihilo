// Everything that is in it, as a tree, and above every sheet what is chosen.

import { h } from "../kit/core.js";
import { Actions, Facts, More, Tick, Tool, lazy } from "../kit/widgets.js";
import { shown } from "../kit/numbers.js";
import { T, told } from "../kit/words.js";
import { can, choose, chosen, controls, curves, joints, live, nodeName, panels, scene, sentence, unitOf, valueOf, view, what } from "../store.js";
import { Control, Joint } from "../pieces.js";
import { ownerName, quantityName } from "../names.js";
import { focus } from "../stage.js";
import { Said } from "../faults.js";
import { Remark, Remarks, spotName } from "../notes.js";
import { secretary } from "../follow.js";

function Node({ of: n }) {
  const small = (n.children ?? []).filter((c) => c.minor), large = (n.children ?? []).filter((c) => !c.minor), on = () => view.chosen() === n.id;
  const inner = () => [large.map((c) => h(Node, { of: c })), h(Small, { of: n.id, all: small })];
  return h("li", {},
    h("button", { type: "button", "aria-current": () => String(on()), onClick: () => (on() ? choose(null) : (choose(n.id), focus(n))) }, h("span", {}, () => nodeName(n)), h("span", { class: "soft" }, [n.kind === "link" ? "" : n.kind, n.value].filter(Boolean).join(" "))),
    (large.length > 0 || small.length > 0) && h("ul", {}, n.folded ? h("li", {}, h(More, { id: `parts:${n.id}`, open: view.open, title: T("parts", { n: n.children.length }) }, lazy(inner))) : inner()));
}
const Small = ({ of, all }) => all.length > 0 && h("li", {}, h(More, { id: `small:${of}`, open: view.open, title: T("small", { n: all.length }) }, lazy(() => h("ul", {}, all.map((c) => h(Node, { of: c }))))));

panels.add({
  id: "parts", order: 40, title: T("inside"),
  view: () => [h(Remarks), h("ul", { class: "tree" }, what().tree.filter((n) => !n.minor).map((n) => h(Node, { of: n })), h(Small, { of: "", all: what().tree.filter((n) => n.minor) }))],
});

/** One press is enough for it. */
const quick = (c) => c.kind === "button" || c.kind === "plug";
/** What is chosen: what it is, what one can do with it, and its numbers. */
export function Chosen() {
  return () => {
    const n = chosen(), spot = view.spot();
    if (!n && spot && secretary()) return h("div", { class: "one" }, h("div", {}, h("h2", {}, spotName(spot)), h(Tool, { class: "close", label: T("close"), on: () => choose(null) }, "×")), h(Remark));
    if (!n) return null;
    const mine = curves().filter((r) => (n.joint ? r.of === n.joint : r.of === n.id || n.nets?.includes(r.of)));
    const joint = joints().find((j) => j.id === n.joint), hands = controls().filter((c) => c.of === n.id && c.main), one = (c) => h(Control, { of: c });
    const facts = [[T("part"), n.kind !== "link" && n.kind], [T("value"), n.value], [T("label"), n.refdes], [T("source"), secretary() && n.from]].filter(([, v]) => v);
    const name = (r) => (n.nets?.includes(r.of) ? r.of : n.joint ? quantityName(r) : `${ownerName(r).slice(nodeName(n).length)} ${quantityName(r)}`.trim());
    return h("div", { class: "one" },
      h("div", {}, h("div", {}, h("h2", {}, nodeName(n)), h("p", { class: "small soft" }, sentence(n.brief))), h(Tool, { class: "close", label: T("close"), on: () => choose(null) }, "×")),
      h(Said, { of: n }),
      hands.some(quick) && h(Actions, {}, hands.filter(quick).map(one)), hands.filter((c) => !quick(c)).map(one),
      joint && can("joint") && h(Joint, { of: joint }),
      h(Facts, { of: [...facts, ...mine.slice(0, 12).map((r) => [() => name(r), live(() => shown(valueOf(r.id), unitOf(r)))])] }),
      n.at?.board !== undefined && !scene().models[scene().boards[n.at.board].model].routed && h("p", { class: "small soft" }, told("unrouted")),
      h(Tick, { of: view.alone, on: view.alone.set }, T("alone")), h(Remark));
  };
}
