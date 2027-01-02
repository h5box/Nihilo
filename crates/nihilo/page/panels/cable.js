// The board on a cable, beside the simulated one: `nihilo dev --device`. It moves only while somebody holds the button.

import { derived, h } from "../kit/core.js";
import { Actions, Hold, Log, Note, Prompt, Section } from "../kit/widgets.js";
import { shown } from "../kit/numbers.js";
import { T, t } from "../kit/words.js";
import { button } from "../follow.js";
import { live, now, panels, reading, valueOf } from "../store.js";

/** How it is, in the words of the page; what is wrong with a port `nihilo dev` says itself. */
const state = () => { const { is, right, far } = now.real(); return far && is === "closed" ? "cable_absent" : is === "here" ? (right ? "cable_right" : "cable_other") : `cable_${is}`; };
/** What the board says, and beneath it what the simulation has for the same. */
const Told = ({ of: { name, unit }, at }) => h("li", {},
  h("span", {}, name, () => reading().has(name) && h("small", {}, live(() => t("cable_simulated", { value: shown(valueOf(name), unit) })))),
  h("span", { class: "num" }, () => shown(now.measured()?.[at] ?? NaN, unit)));

/** In one piece, which is the same as long as the names are: a field in which somebody types is not drawn anew with new limits. */
const names = derived(() => JSON.stringify(now.real()?.takes?.map((n) => n.name) ?? []));
/** The same for the field for words: how the button stands changes while somebody writes. */
const hears = derived(() => !!now.real()?.hears);
const Wanted = ({ name }) => h("li", { "data-takes": name },
  h("span", {}, name, () => h("small", {}, t("cable_takes", now.real()?.takes?.find((n) => n.name === name) ?? {}))),
  h(Prompt, { number: true, on: (text) => button.peek()?.sets({ [name]: Number(text) }), label: name }));

/** What stands here while somebody presses it must not be drawn anew. */
const may = derived(() => !!button() && now.real()?.is === "here" && now.real().right && !now.real().look_only);
const Orders = () => h(Section, { title: T("cable_orders") },
  h(Actions, {}, h(Hold, { keys: true, of: () => now.real().held, on: (yes) => button.peek()?.hold(yes) }, T("cable_hold"))),
  // Always there, or what is below would jump when somebody presses.
  h("p", { class: "small", role: "status", "data-button": () => now.real().button }, () => { const { button } = now.real(); return button === "free" ? "\u00a0" : t(`cable_${button}`); }),
  () => h("ul", { class: "lines" }, JSON.parse(names()).map((name) => h(Wanted, { name }))),
  () => hears() && h(Prompt, { on: (text) => button.peek()?.order(`${text}\n`), label: T("write") }),
  () => now.real().stopped && h("p", { class: "small", role: "alert", "data-stopped": "" }, T("cable_stopped")),
  () => now.resting() && h(Note, {}, T("cable_resting")),
  () => now.spent() !== "" && h(Note, {}, now.spent()), () => now.unsent() !== "" && h(Note, {}, now.unsent()), h(Note, {}, T("cable_how")));

panels.add({
  id: "cable", order: 15, title: T("cable"), when: () => now.real() !== null,
  view: () => [
    h(Section, {}, h("p", { "data-state": () => now.real().is }, () => t(state(), { port: now.real().port })), () => now.real().error?.map((e) => h(Note, {}, `${e.message}. ${e.help ?? ""}`))),
    () => now.real().channels.length > 0 && h("ul", { class: "lines" }, now.real().channels.map((c, i) => h(Told, { of: c, at: i }))),
    // Above whatever may come: nothing pushes the button away from the finger.
    () => may() && h(Orders),
    () => (now.real().far || now.real().look_only) && h(Note, {}, T(now.real().far ? "cable_watched" : "cable_deaf")),
    () => now.said() !== "" && h(Section, { title: T("cable_said") }, h(Log, { of: now.said })),
    h(Note, {}, T("cable_only")),
    () => now.real().record && h(Note, {}, t("cable_record", { path: now.real().record })),
  ],
});
