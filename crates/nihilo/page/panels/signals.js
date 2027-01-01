// What the copper does to supplies and signals: drops, edges, eyes and what goes out as radio waves.

import { h } from "../kit/core.js";
import { Note, Section } from "../kit/widgets.js";
import { clamp, plain, shown, si } from "../kit/numbers.js";
import { paint } from "../kit/style.js";
import { unpack } from "../kit/pack.js";
import { T, t, told } from "../kit/words.js";
import { panels, played, report } from "../store.js";
import { Which, about, board } from "../sheet.js";

const net = (id) => about().nets[id]?.name ?? "";
/** Lines of a table: a name, what stands below it, a number and what stands below that. */
const Line = ({ name, more, value, note, over }) => h("li", {}, h("span", {}, name, more && h("small", {}, more)), h("span", { class: `num ${over ? "over" : ""}` }, value, note && h("small", {}, note)));
/** The worst few; the rest when somebody asks. */
const list = (all, one) => h("ul", { class: "lines" }, all.map(one));

const Rail = (r) => h(Line, { name: net(r.net), more: () => `${r.pin} · ${shown(r.amps, "A")}`, value: si(r.worst_volts, "V", 2), over: r.spare_volts != null && r.worst_volts > r.spare_volts,
  note: r.spare_volts != null && T("reserve", { v: si(r.spare_volts, "V", 2) }) });
const Edge = (e) => {
  // Zero stands for an edge that no run has shown.
  const time = (v) => (v === 0 ? "\u2013" : si(v, "s", 2)), slow = e.limit_seconds != null && Math.max(e.rise_seconds, e.fall_seconds) > e.limit_seconds, seen = [e.high_margin_volts, e.low_margin_volts].filter((v) => v != null), least = seen.length ? Math.min(...seen) : null;
  return h(Line, { name: net(e.net), more: () => `${t("rise_fall")} ${time(e.rise_seconds)} / ${time(e.fall_seconds)}${e.limit_seconds != null ? ` · ${t("of_limit", { limit: si(e.limit_seconds, "s", 2) })}` : ""}`, value: least == null ? "\u2013" : si(least, "V", 2), over: slow || (least != null && least <= 0), note: T("margin") });
};
const Emission = (e) => h(Line, { name: net(e.net), more: si(e.hertz, "Hz"), value: `${plain(e.dbuv_per_m, { maximumFractionDigits: 1 })}\u00a0dB\u00b5V/m`, over: e.dbuv_per_m > e.limit_dbuv_per_m,
  note: T("of_limit", { limit: plain(e.limit_dbuv_per_m, { maximumFractionDigits: 1 }) }) });

/** All edges of a line over each other, from half a bit before to one and a half bits after: darker where more of them went. */
function Eye({ of: e }) {
  const draw = (canvas) => {
    const cells = unpack(e.cells), c = canvas.getContext("2d"), image = c.createImageData(e.columns, e.rows);
    c.fillStyle = paint("series"), c.fillRect(0, 0, 1, 1);
    const [r, g, b] = c.getImageData(0, 0, 1, 1).data;
    c.clearRect(0, 0, 1, 1);
    for (let i = 0; i < cells.length; i++) if (cells[i]) image.data.set([r, g, b, 60 + (195 * cells[i]) / 255], 4 * ((e.rows - 1 - Math.floor(i / e.columns)) * e.columns + (i % e.columns)));
    c.putImageData(image, 0, 0);
  };
  const top = (v) => `${clamp((1 - (v - e.from_volts) / (e.to_volts - e.from_volts)) * 100, 0, 100)}%`;
  const level = (v, key) => h("i", { style: { top: top(v) } }, h("span", {}, T(key, { v: shown(v, "V") })));
  return h("figure", { class: "eyes" }, h("figcaption", {}, h("span", {}, net(e.net)), h("small", { class: "soft" }, T("eye_note", { n: plain(e.edges), bit: si(e.bit_seconds, "s") }))),
    h("div", {}, h("canvas", { width: e.columns, height: e.rows, role: "img", "aria-label": T("eye", { name: net(e.net) }), ref: draw }), level(e.high, "high_level"), level(e.low, "low_level")));
}

/** The eyes are of a run, and only the page of a device has those of its board. */
const eyes = () => (board() === 0 ? played()?.eyes ?? [] : []);
panels.add({
  id: "signals", order: 65, title: T("signals"), when: () => !!report()?.some((r) => r && (r.rails.length || r.edges.length || r.emissions.length)) || eyes().length > 0,
  view: () => [
    h(Which), () => {
      const r = about();
      if (!r) return h(Note, {}, told("no_report"));
      return [
        r.rails.length > 0 && h(Section, { title: T("rails") }, h(Note, {}, T("rails_note")), list(r.rails, Rail)),
        r.edges.length > 0 && h(Section, { title: T("edges") }, h(Note, {}, T("edges_note")), list(r.edges, Edge)),
        eyes().length > 0 && h(Section, { title: T("eyes") }, h(Note, {}, T("eyes_note")), eyes().map((e) => h(Eye, { of: e }))),
        r.emissions.length > 0 && h(Section, { title: T("emissions") }, h(Note, {}, T("emissions_note")), list(r.emissions, Emission)),
        !(r.rails.length || r.edges.length || r.emissions.length) && h(Note, {}, told("no_heat")),
      ];
    },
  ],
});
