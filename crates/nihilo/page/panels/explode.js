// The exploded view, a cut, and what is seen.

import { h } from "../kit/core.js";
import { Actions, Button, Choice, Section, Slider, Tick } from "../kit/widgets.js";
import { T } from "../kit/words.js";
import { panels, view } from "../store.js";
import { shells, stage } from "../stage.js";

panels.add({
  id: "explode", order: 30, title: T("apart"),
  view() {
    const to = (share, now) => { stage()?.take(share, now); view.apart.set(share); };
    const cut = (change) => view.cut.set((c) => ({ ...c, ...change }));
    return [
      h(Section, { title: T("exploded") }, h(Slider, { of: view.apart, on: (v) => to(v, true), range: [0, 1], label: T("exploded") }), h(Actions, {}, h(Button, { on: () => to(0) }, T("whole")), h(Button, { on: () => to(1) }, T("all_apart")))),
      h(Section, { title: T("cut") }, h(Choice, { of: () => view.cut().axis, on: (axis) => cut({ axis }), all: [[null, T("cut_off")], [0, "X"], [1, "Y"], [2, "Z"]] }),
        () => view.cut().axis !== null && h(Slider, { of: () => view.cut().share, on: (share) => cut({ share }), range: [0, 1], label: T("cut_at") })),
      () => shells().size > 0 && h(Section, { title: T("shells") }, [...shells().keys()].map((s) =>
        h(Tick, { of: () => !view.off().has(s), on: (yes) => { yes ? view.off.peek().delete(s) : view.off.peek().add(s); view.off.touch(); } }, T(s)))),
    ];
  },
});
