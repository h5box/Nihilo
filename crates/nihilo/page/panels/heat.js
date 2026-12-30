// Temperatures: on the board as colours, and of every part beside its limit.

import { derived, h } from "../kit/core.js";
import { Facts, Note, Section } from "../kit/widgets.js";
import { shown } from "../kit/numbers.js";
import { T, told } from "../kit/words.js";
import { choose, chosen, panels, report, view } from "../store.js";
import { Which, about, partName, partNodes } from "../sheet.js";
import { WARM } from "../scene.js";
import { Numbers, unpack } from "../kit/pack.js";

const C = (v) => shown(v, "degC");
/** What the picture shows: the temperatures of the board in squares, and of each part. */
export const warmth = derived(() => {
  const r = about(), heat = r?.heat;
  if (!heat) return null;
  const list = new Numbers(unpack(heat.cells)), cells = Array.from({ length: heat.columns * heat.rows }, () => heat.low_c + list.next() * heat.step_c);
  const chips = r.parts.map((p) => p.heat?.chip_c), low = heat.low_c, high = Math.max(heat.board_c, low + 1, ...chips.filter((c) => c != null));
  const under = ([a, , c]) => {
    const at = [0, 1].map((k) => (a[k] + c[k]) / 2), cell = (v, n) => Math.min(Math.max(Math.floor(v / heat.cell_mm), 0), n - 1);
    return cells[cell(at[1], heat.rows) * heat.columns + cell(at[0], heat.columns)] ?? low;
  };
  const share = (c) => Math.round(255 * Math.min(Math.max((c - low) / (high - low), 0), 1));
  return { low, high, columns: heat.columns, rows: heat.rows, cells: Uint8Array.from(cells, share), parts: r.parts.map((p, i) => (p.outline ? share(chips[i] ?? under(p.outline)) : 0)) };
});

const Part = ({ id }) => {
  const p = about.peek().parts[id], { chip_c, limit_c, watts } = p.heat, node = partNodes.peek().get(id), over = limit_c != null && chip_c > limit_c, room = about.peek().heat.ambient_c;
  return h("li", {}, h("button", { type: "button", "aria-current": () => String(chosen()?.id === node?.id), onClick: () => node && choose(chosen.peek()?.id === node.id ? null : node.id) },
    h("span", {}, () => partName(p), h("small", {}, `${p.refdes} · ${shown(watts, "W")}`)),
    h("span", { class: `num ${over ? "over" : ""}` }, C(chip_c), h("small", {}, limit_c != null ? T("of_limit", { limit: C(limit_c) }) : T("no_limit"))),
    limit_c != null && h("meter", { min: room, max: limit_c, high: room + 0.85 * (limit_c - room), low: room, optimum: room, value: chip_c, "aria-label": T("of_limit", { limit: C(limit_c) }) })));
};

panels.add({
  id: "heat", order: 60, title: T("heat"), when: () => !!report()?.length,
  view: () => [
    h(Which), () => {
      const r = about(), w = warmth();
      if (!w) return h(Note, {}, told("no_heat"));
      return [
        h("div", { class: "scale" }, h("canvas", { height: 1, width: 256, role: "img", "aria-label": T("temperature_scale"), ref: (canvas) => {
          const c = canvas.getContext("2d"), ramp = c.createLinearGradient(0, 0, 256, 0);
          WARM.forEach((colour, i) => ramp.addColorStop(i / (WARM.length - 1), colour));
          c.fillStyle = ramp, c.fillRect(0, 0, 256, 1);
        } }), h("span", { class: "num" }, C(w.low)), h("span", { class: "num" }, C(w.high))),
        h(Facts, { of: [[T("ambient"), C(r.heat.ambient_c)], r.heat.air != null && [T("air_along"), shown(r.heat.air, "m/s")], r.facts.size.enclosed && [T("inside_air"), C(r.heat.inside_c)], [T("board_hottest"), r.heat.limit_c != null ? `${C(r.heat.board_c)} / ${C(r.heat.limit_c)}` : C(r.heat.board_c)]].filter(Boolean) }),
        h(Section, { title: T("junctions") }, r.heat.parts.length ? h("ul", { class: "lines warm" }, r.heat.parts.map((id) => h(Part, { id }))) : h(Note, {}, T("no_losses"))),
        h(Note, {}, T("heat_note")),
      ];
    },
  ],
});
