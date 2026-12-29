// Curves of whatever is chosen, one under the other, with one time axis.

import { derived, each, h } from "../kit/core.js";
import { Choice, Drawing, More, Note, Row, Section, Select, Tick, Tool, lazy } from "../kit/widgets.js";
import { clamp, shown, si } from "../kit/numbers.js";
import { T, t } from "../kit/words.js";
import { axis, curve } from "../curves.js";
import { can, curves, history, joints, live, looked, now, panels, quantity, reading, titled, unitOf, valueOf, view } from "../store.js";
import { grouped } from "../pieces.js";
import { curveName, quantityName } from "../names.js";

const SPANS = [5, 10, 30, 120];
/** Less than this of a unit is not drawn larger than it is. */
const LEAST = { V: 0.05, A: 1e-3, rad: 0.02, m: 1e-3, Nm: 0.2, N: 1, "%": 0.02, K: 0.5, "rad/s": 0.05, "m/s": 0.01 };
/** Seconds: closer than this nothing is recorded. */
const CLOSEST = 2e-7;

/** What one sees first: the supplies of a device; of a machine what its strongest joints do. */
function first() {
  const strength = (r) => r.limits?.[1] ?? 0, main = curves().filter((r) => r.main);
  if (!joints().length) return main.slice(0, 4).map((r) => r.id);
  const strong = curves().filter((r) => ["torque", "force"].includes(quantity(r))).sort((a, b) => strength(b) - strength(a)).slice(0, 3);
  return [...strong, ...main.filter((r) => quantity(r) === "current")].map((r) => r.id);
}
const drawn = derived(() => (view.curves() ?? first()).filter((id) => reading().has(id)));
const draw = (id, yes) => view.curves.set([...drawn().filter((c) => c !== id), ...(yes ? [id] : [])]);

/** What was recorded is seen from its beginning to its end, what goes on now as far as one wants to look back. */
export function span() {
  const own = view.window.peek(), end = history.end();
  if (own) return own;
  if (can("seek")) return { from: 0, to: end || 1 };
  const to = Math.max(end, view.span.peek());
  return { from: to - view.span.peek(), to };
}
/** Looks at these seconds, or at all of them. */
export function look(from, to) {
  const end = history.end(), wide = clamp(to - from, CLOSEST, end || 1), at = clamp(from, 0, Math.max(end - wide, 0));
  view.window.set(wide >= end ? null : { from: at, to: at + wide });
}
const closer = (by, share = 0.5) => { const s = span(), wide = s.to - s.from, middle = s.from + wide * share; look(middle - wide * by * share, middle + wide * by * (1 - share)); };
const aside = (share) => { const s = span(), by = share * (s.to - s.from); look(s.from + by, s.to + by); };

/** Along a curve one goes back in time. What was recorded one can draw to the side and come closer to, with two fingers or with the wheel. */
function pointed(node) {
  const share = (e) => { const box = node.getBoundingClientRect(); return (e.clientX - box.left) / box.width; }, down = new Map();
  const to = (e) => { const s = span(); now.pointer.set(clamp(s.from + share(e) * (s.to - s.from), 0, history.end())); now.beat.touch(); };
  const off = () => { now.pointer.set(null); now.beat.touch(); };
  const moves = (e) => {
    const was = down.get(e.pointerId), is = share(e);
    if (was === undefined || !can("seek")) return to(e);
    down.set(e.pointerId, is);
    const other = [...down].find(([id]) => id !== e.pointerId)?.[1];
    if (other === undefined) return off(), aside(was - is);
    const gap = (x) => Math.max(Math.abs(x - other), 0.03);
    closer(clamp(gap(was) / gap(is), 0.5, 2), (is + other) / 2);
  };
  node.addEventListener("pointermove", moves);
  node.addEventListener("pointerdown", (e) => { down.set(e.pointerId, share(e)); try { node.setPointerCapture(e.pointerId); } catch { /* a finger that is no more */ } to(e); });
  for (const end of ["pointerup", "pointercancel"]) node.addEventListener(end, (e) => down.delete(e.pointerId));
  node.addEventListener("pointerleave", (e) => { down.delete(e.pointerId), off(); });
  node.addEventListener("wheel", (e) => {
    if (!can("seek") || !(e.ctrlKey || e.metaKey)) return;
    e.preventDefault();
    closer(Math.exp(clamp(e.deltaY * (e.deltaMode ? 24 : 1), -120, 120) * 0.006), share(e));
  }, { passive: false });
}

/** The number at the moment that is looked at, or between what it lay. */
function reads(i, unit) {
  const row = looked(), v = row?.values[i], between = Number.isNaN(v) ? history.between(i, row.at) : null;
  return between ? `${shown(between[0], unit)} … ${shown(between[1], unit)}` : shown(v, unit);
}

/** `name`: what somebody has called it, who has put it into a panel of his own, where it stays. */
export const Curve = ({ of: id, name: said, mine }) => {
  const i = () => reading.peek().get(id), r = () => curves()[reading().get(id)], name = said ?? (() => (r() ? curveName(r()) : ""));
  // While a recorded run goes, a line goes along it.
  const pointer = () => now.pointer.peek() ?? (can("seek") ? now.row?.at : null);
  const plot = (canvas) => { const one = curves.peek()[i()]; if (one) curve(canvas, history, i(), { ...span(), limits: one.limits, least: LEAST[unitOf(one)] ?? 1e-3, unit: unitOf(one), pointer: pointer() }); };
  return h("div", { class: "curve" },
    h("div", {}, h("span", {}, name), h("span", { class: "num" }, live(() => (r() ? reads(i(), unitOf(r())) : "–"))), !mine && h(Tool, { label: () => t("remove", { name: name() }), on: () => draw(id, false) }, "×")),
    h(Drawing, { draw: plot, ref: pointed, label: name }));
};

/** How closely one looks at what was recorded, and moments that are worth it. */
function Closely() {
  const looks = derived(() => (now.scenario(), history.recording?.run.looks ?? []));
  const named = (l) => `${t(`look_${l.what}`)}${l.name ? ` ${l.name}` : ""} · ${si(l.at, "s")}`;
  return h(Row, {},
    h(Select, { class: "look", label: T("jump"), of: () => "", on: (i) => i !== "" && look(looks()[i].from, looks()[i].to), all: () => [["", t("jump")], ...looks().map((l, i) => [String(i), named(l)])] }),
    h("div", { class: "near" }, h(Tool, { icon: "less", label: T("farther"), on: () => closer(2) }), h(Tool, { icon: "more", label: T("closer"), on: () => closer(0.5) }),
      h("button", { type: "button", hidden: () => !view.window(), onClick: () => view.window.set(null) }, T("whole_run"))));
}

panels.add({
  id: "plots", order: 20, title: T("numbers"), when: () => can("run") && curves().length > 0,
  view() {
    const mine = new Set(joints().map((j) => j.id)), free = curves().filter((r) => !mine.has(r.of)), later = free.filter((r) => !r.main);
    const tick = (r, name) => h(Tick, { of: () => drawn().includes(r.id), on: (yes) => draw(r.id, yes), value: live(() => shown(valueOf(r.id), unitOf(r))) }, () => name(r));
    const joint = (j) => h(More, { id: `curves:${j.id}`, open: view.open, title: () => titled(j.id) }, lazy(() => curves().filter((r) => r.of === j.id).map((r) => tick(r, quantityName))));
    return [
      () => (can("seek") ? h(Closely) : h(Row, {}, h("span", { class: "soft" }, T("last")), h(Choice, { of: view.span, on: view.span.set, all: SPANS.map((s) => [s, T("seconds", { n: s })]) }))),
      h("div", { class: "curves" }, each(drawn, (id) => id, (id) => h(Curve, { of: id.peek() })), () => drawn().length > 0 && h(Drawing, { class: "axis", draw: (c) => axis(c, span()) }), h(Note, {}, () => t(!drawn().length ? "nothing_drawn" : can("seek") ? "back_recorded" : "back"))),
      h(Section, { title: T("choose") }, free.filter((r) => r.main).map((r) => tick(r, curveName)), grouped(joints(), joint),
        later.length > 0 && h(More, { id: "curves", open: view.open, title: T("more_numbers", { n: later.length }) }, lazy(() => later.map((r) => tick(r, curveName))))),
    ];
  },
});
