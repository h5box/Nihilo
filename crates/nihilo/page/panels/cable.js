// The board on a cable, beside the simulated one: `nihilo dev --device`. It is only looked at.

import { h } from "../kit/core.js";
import { Log, Note, Section } from "../kit/widgets.js";
import { shown } from "../kit/numbers.js";
import { T, t } from "../kit/words.js";
import { live, now, panels, reading, valueOf } from "../store.js";

/** How it is, in the words of the page; what is wrong with a port `nihilo dev` says itself. */
const state = () => { const { is, right } = now.real(); return is === "here" ? (right ? "cable_right" : "cable_other") : `cable_${is}`; };
/** What the board says, and beneath it what the simulation has for the same. */
const Told = ({ of: { name, unit }, at }) => h("li", {},
  h("span", {}, name, () => reading().has(name) && h("small", {}, live(() => t("cable_simulated", { value: shown(valueOf(name), unit) })))),
  h("span", { class: "num" }, () => shown(now.measured()?.[at] ?? NaN, unit)));

panels.add({
  id: "cable", order: 15, title: T("cable"), when: () => now.real() !== null,
  view: () => [
    h(Section, {}, h("p", { "data-state": () => now.real().is }, () => t(state(), { port: now.real().port })), () => now.real().error?.map((e) => h(Note, {}, `${e.message}. ${e.help ?? ""}`))),
    () => now.real().channels.length > 0 && h("ul", { class: "lines" }, now.real().channels.map((c, i) => h(Told, { of: c, at: i }))),
    () => now.said() !== "" && h(Section, { title: T("cable_said") }, h(Log, { of: now.said })),
    h(Note, {}, T("cable_only")),
  ],
});
