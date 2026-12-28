// Curves of whatever is chosen, one under the other, with one time axis.

import { derived, each, h } from "../kit/core.js";
import { Choice, Drawing, More, Note, Row, Section, Tick, Tool, lazy } from "../kit/widgets.js";
import { clamp, shown } from "../kit/numbers.js";
import { T, t } from "../kit/words.js";
import { axis, curve } from "../curves.js";
import { can, curves, history, joints, live, looked, now, panels, quantity, reading, titled, unitOf, valueOf, view } from "../store.js";
import { grouped } from "../pieces.js";
import { curveName, quantityName } from "../names.js";

const SPANS = [5, 10, 30, 120];
/** Less than this of a unit is not drawn larger than it is. */
const LEAST = { V: 0.05, A: 1e-3, rad: 0.02, m: 1e-3, Nm: 0.2, N: 1, "%": 0.02, K: 0.5, "rad/s": 0.05, "m/s": 0.01 };

/** What one sees first: the supplies of a device; of a machine what its strongest joints do. */
function first() {
  const strength = (r) => r.limits?.[1] ?? 0, main = curves().filter((r) => r.main);
  if (!joints().length) return main.slice(0, 4).map((r) => r.id);
  const strong = curves().filter((r) => ["torque", "force"].includes(quantity(r))).sort((a, b) => strength(b) - strength(a)).slice(0, 3);
  return [...strong, ...main.filter((r) => quantity(r) === "current")].map((r) => r.id);
}
const drawn = derived(() => (view.curves() ?? first()).filter((id) => reading().has(id)));
const draw = (id, yes) => view.curves.set([...drawn().filter((c) => c !== id), ...(yes ? [id] : [])]);

const span = () => { const to = Math.max(history.end(), view.span.peek()); return { from: to - view.span.peek(), to }; };
/** Along a curve one goes back in time. */
function pointed(node) {
  const to = (e) => { const box = node.getBoundingClientRect(), s = span(); now.pointer.set(clamp(s.from + ((e.clientX - box.left) / box.width) * (s.to - s.from), 0, history.end())); now.beat.touch(); };
  node.addEventListener("pointermove", to);
  node.addEventListener("pointerdown", to);
  node.addEventListener("pointerleave", () => { now.pointer.set(null); now.beat.touch(); });
}

const Curve = ({ of: id }) => {
  const i = () => reading.peek().get(id), r = () => curves()[reading().get(id)], name = () => (r() ? curveName(r()) : "");
  const plot = (canvas) => { const one = curves.peek()[i()]; if (one) curve(canvas, history, i(), { ...span(), limits: one.limits, least: LEAST[unitOf(one)] ?? 1e-3, unit: unitOf(one), pointer: now.pointer.peek() }); };
  return h("div", { class: "curve" },
    h("div", {}, h("span", {}, name), h("span", { class: "num" }, live(() => shown(looked()?.values[i()], unitOf(r())))), h(Tool, { label: () => t("remove", { name: name() }), on: () => draw(id, false) }, "×")),
    h(Drawing, { draw: plot, ref: pointed, label: name }));
};

panels.add({
  id: "plots", order: 20, title: T("numbers"), when: () => can("run") && curves().length > 0,
  view() {
    const mine = new Set(joints().map((j) => j.id)), free = curves().filter((r) => !mine.has(r.of)), later = free.filter((r) => !r.main);
    const tick = (r, name) => h(Tick, { of: () => drawn().includes(r.id), on: (yes) => draw(r.id, yes), value: live(() => shown(valueOf(r.id), unitOf(r))) }, () => name(r));
    const joint = (j) => h(More, { id: `curves:${j.id}`, open: view.open, title: () => titled(j.id) }, lazy(() => curves().filter((r) => r.of === j.id).map((r) => tick(r, quantityName))));
    return [
      h(Row, {}, h("span", { class: "soft" }, T("last")), h(Choice, { of: view.span, on: view.span.set, all: SPANS.map((s) => [s, T("seconds", { n: s })]) })),
      h("div", { class: "curves" }, each(drawn, (id) => id, (id) => h(Curve, { of: id.peek() })), () => drawn().length > 0 && h(Drawing, { class: "axis", draw: (c) => axis(c, span()) }), h(Note, {}, () => t(drawn().length ? "back" : "nothing_drawn"))),
      h(Section, { title: T("choose") }, free.filter((r) => r.main).map((r) => tick(r, curveName)), grouped(joints(), joint),
        later.length > 0 && h(More, { id: "curves", open: view.open, title: T("more_numbers", { n: later.length }) }, lazy(() => later.map((r) => tick(r, curveName))))),
    ];
  },
});
