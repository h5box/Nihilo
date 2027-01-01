// The mode in which somebody arranges the page. What he tries is there at once, and `view.toml` has it when he saves it.

import { cell, derived, h, unseen } from "../kit/core.js";
import { Actions, Button, Choice, More, Note, Row, Section, Tick, Tool } from "../kit/widgets.js";
import { T, t } from "../kit/words.js";
import { arranged, controls, curves, joints, terminals, called, view } from "../store.js";
import { controlName, curveName } from "../names.js";
import { all, arrange, backgroundNow, draft, lookNow, looksFrom, nameOf, order, plan, thing, written } from "../arrangement.js";
import { clerk } from "../follow.js";

const without = (list, i) => list.filter((_, k) => k !== i);
const put = (list, i, x) => list.map((o, k) => (k === i ? x : o));
function moved(list, from, to) {
  const out = [...list], [x] = out.splice(from, 1);
  out.splice(Math.max(0, Math.min(to, out.length)), 0, x);
  return out;
}

/** Lines that change places: by the handle with a hand, by the arrows of a keyboard. */
function Lines({ of, on, line }) {
  const node = h("ul", { class: "lines sorts" }, () => of().map((x, i) => {
    const grip = h("button", { type: "button", class: "grip", "aria-label": () => t("move", { name: line(x, i).name }) }, "⠿");
    const row = h("li", {}, grip, line(x, i).view);
    grip.addEventListener("keydown", (e) => {
      const by = { ArrowUp: -1, ArrowDown: 1 }[e.key], to = i + by;
      if (!by || to < 0 || to >= of().length) return;
      e.preventDefault();
      on(moved(of(), i, to));
      queueMicrotask(() => node.children[Math.min(to, node.children.length - 1)]?.querySelector(".grip").focus());
    });
    grip.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      grip.setPointerCapture(e.pointerId);
      row.classList.add("held");
      const from = e.clientY, tall = row.offsetHeight, by = (e) => Math.max(-i, Math.min(Math.round((e.clientY - from) / tall), of().length - 1 - i));
      const moves = (e) => { row.style.translate = `0 ${e.clientY - from}px`; [...node.children].forEach((o, k) => { if (o !== row) o.style.translate = `0 ${k > i && k <= i + by(e) ? -tall : k < i && k >= i + by(e) ? tall : 0}px`; }); };
      const ends = (e) => {
        [...node.children].forEach((o) => (o.style.translate = "")), row.classList.remove("held");
        grip.removeEventListener("pointermove", moves);
        if (e.type === "pointerup" && by(e)) on(moved(of(), i, i + by(e)));
      };
      grip.addEventListener("pointermove", moves);
      for (const end of ["pointerup", "pointercancel"]) grip.addEventListener(end, ends, { once: true });
    });
    return row;
  }));
  return node;
}
const Remove = ({ name, on }) => h(Tool, { class: "close", label: () => t("remove", { name: name() }), on }, "×");
/** A name that one can write over. In another language it stays as it was. */
function Name({ of, on }) {
  const input = h("input", { type: "text", "aria-label": T("name"), value: nameOf(of), onChange: () => input.value.trim() && on(input.value.trim()) });
  return input;
}

const titleOf = (id) => { const s = all().find((s) => s.id === id || (id === "run" && s.id === "played")); return s ? s.title() : id; };
const callOf = (c) => (!c ? "" : c.kind === "curve" ? curveName(c) : c.kind === "joint" || c.kind === "terminal" ? called(c.id) : controlName(c));

function Tabs() {
  const line = (id) => ({ name: titleOf(id), view: [h("span", {}, () => titleOf(id)), h(Remove, { name: () => titleOf(id), on: () => arrange({ tabs: order().filter((x) => x !== id) }) })] });
  const rest = derived(() => all().filter((s) => !order().includes(s.id === "played" ? "run" : s.id)));
  return h(Section, { title: T("tabs") }, h(Lines, { of: order, on: (tabs) => arrange({ tabs }), line }),
    () => rest().length > 0 && h(Row, {}, h("span", { class: "soft" }, T("in_more")), h(Actions, {}, rest().map((s) => h(Button, { on: () => arrange({ tabs: [...order(), s.id === "played" ? "run" : s.id] }) }, () => `+ ${s.title()}`)))));
}

/** Everything that a panel can show, in groups. */
const groups = derived(() => [["controls", controls()], ["joints", joints()], ["numbers", curves()], ["terminals", terminals()]].filter(([, list]) => list.length));
/** So many of a long list are offered at once; a word brings the others. */
const OFFERED = 40;
function Own({ at: i }) {
  const p = () => plan().panels[i], called = unseen(p)?.name, change = (x) => arrange({ panels: put(plan.peek().panels, i, { ...p(), ...x }) }), word = cell("");
  const shows = () => p()?.show ?? [], has = (id) => shows().some((x) => x.id === id);
  const line = (x, k) => {
    const c = thing(x.id), name = () => (x.name ? nameOf(x.name) : callOf(c) || x.id), set = (y) => change({ show: put(shows(), k, { ...x, ...y }) });
    return { name: name(), view: [h("input", { type: "text", "aria-label": T("name"), value: name(), onChange: (e) => set({ name: e.target.value.trim() || null }) }),
      c?.kind === "curve" && h(Button, { on: () => set({ as: x.as === "number" ? "curve" : "number" }) }, T(x.as === "number" ? "as_number" : "as_curve")),
      h(Remove, { name, on: () => change({ show: without(shows(), k) }) })] };
  };
  const search = h("input", { type: "search", "aria-label": T("find_thing"), placeholder: T("find_thing"), onInput: () => word.set(search.value.trim().toLowerCase()) });
  const fits = (c) => !word() || `${callOf(c)} ${c.id}`.toLowerCase().includes(word());
  const toggle = (c, yes) => change({ show: yes ? [...shows(), { id: c.id, name: null, as: null }] : shows().filter((x) => x.id !== c.id) });
  return h("div", { class: "own" },
    h("div", { class: "called" }, h(Name, { of: called, on: (name) => change({ name }) }), h(Remove, { name: () => nameOf(called), on: () => removes(i) })),
    h(Lines, { of: shows, on: (show) => change({ show }), line }),
    h(More, { id: `add:${i}`, open: view.open, title: T("add_things") }, search, () => groups().map(([kind, list]) => {
      const some = list.filter(fits);
      return some.length > 0 && [h("h3", {}, T(kind)), some.slice(0, OFFERED).map((c) => h(Tick, { of: () => has(c.id), on: (yes) => toggle(c, yes) }, () => callOf(c))), some.length > OFFERED && h(Note, {}, T("more_things", { n: some.length - OFFERED }))];
    })));
}
function removes(i) {
  const { panels, tabs } = plan.peek();
  arrange({ panels: without(panels, i), tabs: tabs.filter((id) => id !== panels[i].id) });
}
function adds() {
  const { panels } = plan.peek(), name = [t("panel_name"), ...panels.map((_, k) => `${t("panel_name")} ${k + 2}`)].find((n) => !panels.some((p) => nameOf(p.name) === n)), id = `own ${Date.now()}`;
  arrange({ panels: [...panels, { id, name, show: [] }], tabs: [id, ...order()] });
}

function Looks() {
  const looks = () => plan().looks;
  const line = (l, i) => ({ name: nameOf(l.name), view: [h(Name, { of: l.name, on: (name) => arrange({ looks: put(looks(), i, { ...l, name }) }) }), h(Button, { on: () => looksFrom(l) }, T("show_look")), h(Remove, { name: () => nameOf(l.name), on: () => arrange({ looks: without(looks(), i) }) })] });
  return h(Section, { title: T("looks") }, h(Lines, { of: looks, on: (x) => arrange({ looks: x }), line }),
    h(Actions, {}, h(Button, { on: () => arrange({ looks: [...looks(), lookNow(`${t("look_name")} ${looks().length + 1}`)] }) }, T("save_look"))), h(Note, {}, T("first_look")));
}
function Colours() {
  const colour = h("input", { type: "color", "aria-label": T("background"), value: backgroundNow(), onInput: () => arrange({ background: colour.value }) });
  return h(Section, { title: T("colours") },
    h(Choice, { of: () => plan().theme, on: (theme) => arrange({ theme }), all: [[null, T("theme_system")], ["light", T("theme_light")], ["dark", T("theme_dark")]] }),
    h(Row, {}, h("span", {}, T("background")), h("div", { class: "do" }, colour, () => plan().background && h(Button, { on: () => arrange({ background: null }) }, T("usual")))),
    h(Tick, { of: () => plan().ground ?? true, on: (yes) => arrange({ ground: yes ? null : false }) }, T("ground")));
}

/** What became of saving: nothing yet, or why it did not go. */
const failed = cell(null);
async function saves() {
  const why = await clerk.peek()(written());
  failed.set(why);
  // It is as the source will say it in a moment.
  if (!why) arranged.set(draft.peek()), draft.set(null);
}
export function Arrange() {
  const many = derived(() => plan().panels.length);
  return h("div", { class: "arrange" },
    h("div", { class: "head" }, h("strong", {}, T("arrange")), h("div", { class: "do" }, h(Button, { on: () => (failed.set(null), draft.set(null)) }, T("leave")), h(Button, { strong: true, on: saves }, T("save")))),
    () => failed() && h("p", { class: "out", role: "alert" }, failed()),
    h(Tabs),
    h(Section, { title: T("own_panels") }, () => Array.from({ length: many() }, (_, i) => h(Own, { at: i })), h(Actions, {}, h(Button, { on: adds }, T("new_panel")))),
    h(Looks), h(Colours),
    h(More, { id: "file", open: view.open, title: "view.toml" }, h("pre", { class: "said" }, () => written())));
}
