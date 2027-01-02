// What somebody can do: buttons, plugs, sliders, joints, words to a terminal.

import { effect, h, leaving } from "../kit/core.js";
import { Actions, Button, Log, More, Note, Prompt, Section, lazy } from "../kit/widgets.js";
import { plain, seconds } from "../kit/numbers.js";
import { T, t } from "../kit/words.js";
import { can, controls, joints, move, now, panels, tell, terminals, called, view } from "../store.js";
import { Control, Joint, grouped } from "../pieces.js";

export const Terminal = ({ of, name }) => {
  const say = (text) => tell({ do: "say", id: of.id, text });
  return h(Section, { title: name ?? (() => called(of.id)) },
    h(Log, { of: () => (now.lines().get(of.id) ?? []).join("\n"), empty: T("silent") }),
    of.words?.length > 0 && h("div", { class: "do under" }, of.words.map((w) => h(Button, { on: () => say(w) }, w.trim()))),
    h(Prompt, { on: (text) => say(`${text}\n`), label: T("write") }));
};

/** What a camera of the machine sees, as it gets it. Nobody draws for it unless somebody looks: it is the work of the processor that simulates. */
function Sight({ of: id }) {
  const canvas = h("canvas", { class: "sight", role: "img", "aria-label": () => called(id) }), when = h("small", { class: "num" });
  let last = null;
  tell({ do: "look", id, on: true });
  leaving(() => tell({ do: "look", id, on: false }));
  effect(() => {
    now.seen();
    const p = now.sights.get(id);
    if (!p || p === last) return;
    last = p;
    if (canvas.width !== p.wide || canvas.height !== p.high) [canvas.width, canvas.height] = [p.wide, p.high];
    const c = canvas.getContext("2d"), all = c.createImageData(p.wide, p.high);
    for (let i = 0, k = 0; i < all.data.length; i += 4, k += 3) (all.data[i] = p.pixels[k]), (all.data[i + 1] = p.pixels[k + 1]), (all.data[i + 2] = p.pixels[k + 2]), (all.data[i + 3] = 255);
    c.putImageData(all, 0, 0);
    when.textContent = `${plain(p.wide)} × ${plain(p.high)} · ${seconds(p.at, 2)}`;
  });
  return [canvas, when, h(Note, {}, T("sight_note"))];
}
const Cameras = () => () => Object.keys(now.cameras()).map((id) => h(More, { id: `camera:${id}`, open: view.open, title: () => `${t("camera")} ${called(id)}` }, lazy(() => h(Sight, { of: id }))));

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
      h(Cameras),
      rest.length > 0 && h(More, { id: "rest", open: view.open, title: T("more") }, lazy(() => rest.map(one))),
      () => controls().length + joints().length + terminals().length + Object.keys(now.cameras()).length === 0 && h(Note, {}, T("no_controls")),
    ];
  },
});
