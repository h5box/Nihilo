// The board alone: its two sides, a net from end to end, and what is on it.

import { renews } from "../renew.js";
import { derived, h } from "../kit/core.js";
import { Actions, Button, Facts, More, Note, Section, Select, lazy } from "../kit/widgets.js";
import { plain, shown, si } from "../kit/numbers.js";
import { T, t, told } from "../kit/words.js";
import { panels, scene, view } from "../store.js";
import { about, board, least, model, Which } from "../sheet.js";
import { stage } from "../stage.js";

const mm = (v, digits = 1) => plain(v, { maximumFractionDigits: digits });
/** Nets with a name of their own first. */
const nets = derived(() => (model()?.copper?.nets ?? []).map((name, i) => ({ name, i })).sort((a, b) => a.name.includes(".") - b.name.includes(".") || a.name.localeCompare(b.name)));

/** What the copper of a net comes to. */
const measured = derived(() => {
  const net = view.net(), copper = model()?.copper;
  if (net === null || !copper) return null;
  const own = copper.tracks.filter((x) => x[0] === net), rail = about()?.rails.find((r) => r.net === net);
  return { length: own.reduce((sum, [, , , a, b, c, d]) => sum + Math.hypot(c - a, d - b), 0), thin: Math.min(...own.map((x) => x[2])), vias: copper.vias.filter((x) => x[0] === net).length, volts: about()?.nets[net]?.volts, rail };
});

function Net() {
  const m = measured();
  if (!m) return null;
  return h(Facts, { of: [
    m.volts != null && [T("nominal"), shown(m.volts, "V")], m.length > 0 && [T("trace_length"), `${mm(m.length)}\u00a0mm`], m.length > 0 && [T("trace_width"), `${mm(m.thin, 2)}\u00a0mm`],
    [T("vias"), plain(m.vias)], m.rail && [T("rail_current"), shown(m.rail.amps, "A")], m.rail && [T("rail_drop"), si(m.rail.worst_volts, "V", 2)],
  ].filter(Boolean) });
}

const usd = (v) => (v == null ? "\u2013" : `$${plain(v, { minimumFractionDigits: 2, maximumFractionDigits: v < 0.1 ? 4 : 2 })}`);
const Bill = ({ lines }) => h("ul", { class: "lines" }, lines.map((l) => h("li", {},
  h("span", {}, l.source.mpn || l.description, h("small", {}, [l.refdes.join(", "), l.text].filter(Boolean).join(" · "))), h("span", { class: "num" }, `${plain(l.count)} ×`, h("small", {}, usd(l.unit_usd))))));

panels.add({
  id: "board", order: 50, title: T("board"), when: () => scene().boards.length > 0,
  view() {
    const side = (of) => () => stage()?.face(view.board(), of);
    return [
      h(Which), () => {
        const m = model(), cost = about()?.cost;
        if (!m) return h(Note, {}, told("unrouted"));
        return [
          h(Actions, {}, h(Button, { on: side(1) }, T("top_side")), h(Button, { on: side(-1) }, T("bottom_side"))),
          !m.routed && h(Note, {}, told(renews() ? "unrouted_renews" : "unrouted")),
          m.early && h(Note, {}, told(renews() ? "early_renews" : "early")),
          h(Facts, { of: [[T("size"), `${mm(m.board.width)} × ${mm(m.board.height)} × ${mm(m.board.thickness)}\u00a0mm`], [T("layers"), plain(m.board.layers)], [T("components"), plain(m.items.filter((i) => i.part !== undefined && i.part !== null).length)], cost && [T("unit_cost", { n: plain(cost.quantity) }), least() + usd(cost.each_usd)]].filter(Boolean) }),
          m.routed && h(Section, { title: T("net") },
            h(Select, { class: "whole", label: T("net"), of: () => (view.net() === null ? "" : String(view.net())), on: (v) => view.net.set(v === "" ? null : Number(v)), all: () => [["", t("no_net")], ...nets().map((n) => [String(n.i), n.name])] }), Net),
          cost && h(More, { id: "bill", open: view.open, title: T("bill", { n: cost.lines.length }) }, lazy(() => [h(Bill, { lines: cost.lines }), cost.as_of && h(Note, {}, T("priced", { day: cost.as_of }))])),
        ];
      },
    ];
  },
});
