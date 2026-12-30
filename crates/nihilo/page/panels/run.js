// What somebody can do: buttons, plugs, sliders, joints, words to a terminal.

import { h } from "../kit/core.js";
import { Actions, Button, Log, More, Note, Prompt, Section, lazy } from "../kit/widgets.js";
import { T, t } from "../kit/words.js";
import { can, controls, joints, move, now, panels, tell, terminals, titled, view } from "../store.js";
import { Control, Joint, grouped } from "../pieces.js";

export const Terminal = ({ of, name }) => {
  const say = (text) => tell({ do: "say", id: of.id, text });
  return h(Section, { title: name ?? (() => titled(of.id)) },
    h(Log, { of: () => (now.lines().get(of.id) ?? []).join("\n"), empty: T("silent") }),
    of.words?.length > 0 && h("div", { class: "do under" }, of.words.map((w) => h(Button, { on: () => say(w) }, w.trim()))),
    h(Prompt, { on: (text) => say(`${text}\n`), label: T("write") }));
};

panels.add({
  id: "run", order: 10, title: T("run"),
  when: () => can("set") || can("joint"),
  view() {
    const main = controls().filter((c) => c.main), rest = controls().filter((c) => !c.main);
    const hands = main.filter((c) => c.kind === "button" || c.kind === "plug"), others = main.filter((c) => !hands.includes(c)), one = (c) => h(Control, { of: c });
    return [
      hands.length > 0 && h(Actions, {}, hands.map(one)),
      others.length > 0 && h("div", {}, others.map(one)),
      can("hold") && !can("joint") && h(Section, {}, h(Note, {}, T("drag"))),
      joints().length > 0 && can("joint") && h(Section, { title: T("joints") }, can("hold") && h(Note, {}, T("drag")), grouped(joints(), (j) => h(Joint, { of: j })),
        h("div", { class: "do under" }, h(Button, { on: () => move(Object.fromEntries(joints.peek().map((j) => [j.id, j.value]))) }, T("at_rest")))),
      terminals().map((x) => h(Terminal, { of: x })),
      rest.length > 0 && h(More, { id: "rest", open: view.open, title: T("more") }, lazy(() => rest.map(one))),
    ];
  },
});
