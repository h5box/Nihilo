// A panel of somebody's own: what `view.toml` puts into it, in its order.

import { derived, h } from "../kit/core.js";
import { Actions, Drawing, Note } from "../kit/widgets.js";
import { shown } from "../kit/numbers.js";
import { T } from "../kit/words.js";
import { axis } from "../curves.js";
import { live, called, unitOf, valueOf } from "../store.js";
import { Control, Joint } from "../pieces.js";
import { curveName } from "../names.js";
import { nameOf, ownBy, plan, thing } from "../arrangement.js";
import { Curve, span } from "./plots.js";
import { Terminal } from "./run.js";

const isHand = (x) => { const c = thing(x.id); return c?.kind === "button" || (c?.kind === "plug" && c.main); };
const isCurve = (x) => thing(x.id)?.kind === "curve" && x.as !== "number";

function One({ of: x }) {
  const c = thing(x.id), name = x.name && (() => nameOf(x.name));
  // What only the full simulation knows is not there while another one runs.
  if (!c) return h("div", { class: "row soft" }, h("span", {}, name ?? called(x.id)), h("span", {}, "–"));
  if (c.kind === "curve") return x.as === "number"
    ? h("div", { class: "row" }, h("span", {}, name ?? (() => curveName(c))), h("span", { class: "num large" }, live(() => shown(valueOf(c.id), unitOf(c)))))
    : h(Curve, { of: c.id, name, mine: true });
  if (c.kind === "joint") return h(Joint, { of: c, name });
  if (c.kind === "terminal") return h(Terminal, { of: c, name });
  return h(Control, { of: c, name });
}

/** Buttons that follow each other stand in one row, and curves have one axis. */
function runsOf(show) {
  const out = [];
  for (const x of show) {
    const kind = isHand(x) ? "hands" : isCurve(x) ? "curves" : "one", last = out.at(-1);
    last?.kind === kind && kind !== "one" ? last.all.push(x) : out.push({ kind, all: [x] });
  }
  return out;
}
ownBy((i) => {
  const show = derived(() => plan().panels[i]?.show ?? []);
  return [() => (show().length ? runsOf(show()).map(({ kind, all }) => {
    const list = all.map((x) => h(One, { of: x }));
    return kind === "hands" ? h(Actions, {}, list) : kind === "curves" ? h("div", { class: "curves" }, list, h(Drawing, { class: "axis", draw: (c) => axis(c, span()) })) : list;
  }) : h(Note, {}, T("empty_panel")))];
});
