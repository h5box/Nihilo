// What several panels show: controls, joints, and long lists of joints.

import { h } from "./kit/core.js";
import { Button, Hold, More, Slider, Tick, lazy } from "./kit/widgets.js";
import { shown } from "./kit/numbers.js";
import { behind, lang, t } from "./kit/words.js";
import { controlValue, live, move, now, sentence, set, titled, valueOf, view, what } from "./store.js";
import { controlName } from "./names.js";

export function Control({ of: c }) {
  const name = () => controlName(c), value = () => controlValue(c), on = () => value() > 0.5;
  if (c.kind === "button") return h(Hold, { of: on, on: (down) => set(c, down ? 1 : 0) }, name);
  if (c.kind === "plug" && c.main) {
    const several = what().controls.filter((o) => o.kind === "plug" && o.main).length > 1;
    return h(Button, { on: () => set(c, on() ? 0 : 1) }, () => behind(t(on() ? "out" : "in"), several ? titled(c.of) : lang() === "en" ? name().toLowerCase() : name()));
  }
  const note = () => (!c.main && sentence(c.brief) !== name() ? sentence(c.brief) : "");
  if (c.kind !== "range") return h(Tick, { of: on, on: (yes) => set(c, yes ? 1 : 0), note }, name);
  const doubt = () => { const v = value(); return what().tried && c.tried && (v < c.tried[0] - 1e-9 || v > c.tried[1] + 1e-9) ? t("untried") : ""; };
  return h(Slider, { of: value, on: (v) => set(c, v), range: c.range, text: () => shown(value(), c.unit), label: name, note, doubt });
}

export function Joint({ of: j }) {
  const is = live(() => valueOf(`${j.id}.angle`) ?? j.start);
  // It stands where the joint is to go, but while a scenario leads it, where it is.
  const at = () => (now.scenario() ? is() : now.goals().get(j.id) ?? is());
  return h(Slider, { of: at, on: (v) => move({ [j.id]: v }), range: [j.range[0] ?? -Math.PI, j.range[1] ?? Math.PI], text: () => shown(is(), j.slides ? "m" : "rad"), label: () => titled(j.name) });
}

/** Many that begin with the same word stand below it. */
export function grouped(list, one) {
  if (list.length <= 12) return list.map(one);
  const groups = new Map();
  for (const j of list) { const word = j.name.split("_")[0]; groups.set(word, [...(groups.get(word) ?? []), j]); }
  return [...groups].map(([word, all]) => (all.length === 1 ? one(all[0]) : h(More, { id: `group:${word}`, open: view.open, title: () => titled(word) }, lazy(() => all.map(one)))));
}
