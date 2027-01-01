// What several panels show: controls, joints, and long lists of joints.

import { h } from "./kit/core.js";
import { Button, Hold, More, Row, Select, Slider, Tick, lazy } from "./kit/widgets.js";
import { shown } from "./kit/numbers.js";
import { behind, lang, t } from "./kit/words.js";
import { called, controlValue, controls, live, move, now, placeOf, sentence, set, unitOf, view } from "./store.js";
import { controlName } from "./names.js";

/** `name`: what somebody has called it, instead of what the page would. */
export function Control({ of: c, name: said }) {
  const name = said ?? (() => controlName(c)), value = () => controlValue(c), on = () => value() > 0.5;
  if (c.kind === "button") return h(Hold, { of: on, on: (down) => set(c, down ? 1 : 0) }, name);
  if (c.kind === "plug" && c.main) {
    const several = controls().filter((o) => o.kind === "plug" && o.main).length > 1;
    return h(Button, { on: () => set(c, on() ? 0 : 1) }, () => behind(t(on() ? "out" : "in"), said ? said() : several ? called(c.of) : lang() === "en" && !name().includes(called(c.of)) ? name().toLowerCase() : name()));
  }
  const note = () => (!c.main && sentence(c.about) !== name() ? sentence(c.about) : "");
  if (c.kind === "choice") return h(Row, {}, h("span", {}, name), h(Select, { label: name, of: value, on: (v) => set(c, Number(v)), all: () => c.choices.map((x) => [x.value, called(x.name)]) }));
  if (["switch", "plug", "wire"].includes(c.kind)) return h(Tick, { of: on, on: (yes) => set(c, yes ? 1 : 0), note }, name);
  const doubt = () => { const v = value(); return c.tried && (v < c.tried[0] - 1e-9 || v > c.tried[1] + 1e-9) ? t("untried") : ""; };
  return h(Slider, { of: value, on: (v) => set(c, v), range: c.range, text: () => shown(value(), unitOf(c)), label: name, note, doubt });
}

export function Joint({ of: j, name }) {
  const is = live(() => placeOf(j));
  // It stands where the joint is to go, but while a scenario leads it, where it is.
  const at = () => (now.scenario() ? is() : now.goals().get(j.id) ?? is());
  return h(Slider, { of: at, on: (v) => move({ [j.id]: v }), range: [j.range[0] ?? -Math.PI, j.range[1] ?? Math.PI], text: () => shown(is(), j.unit), label: name ?? (() => called(j.id)) });
}

/** Many that begin with the same word stand below it. */
export function grouped(list, one) {
  if (list.length <= 12) return list.map(one);
  const groups = new Map();
  for (const j of list) { const word = j.id.split("_")[0]; groups.set(word, [...(groups.get(word) ?? []), j]); }
  return [...groups].map(([word, all]) => (all.length === 1 ? one(all[0]) : h(More, { id: `group:${word}`, open: view.open, title: () => word }, lazy(() => all.map(one)))));
}
