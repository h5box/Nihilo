// A run that was recorded: what was done to it, what it said, and how each requirement came out.

import { derived, h } from "../kit/core.js";
import { Facts, Log, Note, Section } from "../kit/widgets.js";
import { plain, seconds, shown } from "../kit/numbers.js";
import { T, t, told } from "../kit/words.js";
import { called, can, controls, history, live, now, panels, played as kept, run, seek, terminals, titled, unitOf } from "../store.js";
import { controlName } from "../names.js";
import { about as reported } from "../sheet.js";
import { Mark } from "./checks.js";

const played = derived(() => { now.scenario(); return history.recording?.run ?? null; });
const at = () => now.row?.at ?? 0;

/** What a line of the scenario does, in the words of the panels. */
function does(e) {
  const c = e.set && controls().find((x) => x.id === e.set), held = e.hold !== undefined ? t("for", { t: shown(e.hold, "s") }) : e.over ? t("within", { t: shown(e.over, "s") }) : "";
  const stands = () => (["button", "switch", "plug", "wire"].includes(c?.kind) && [0, 1].includes(e.value) ? t(e.value ? "on" : "off") : shown(e.value, c ? unitOf(c) : e.unit));
  const what = {
    set: () => `${c ? controlName(c) : titled(e.set)} → ${stands()}`, send: () => `${called(e.who)} ← ${JSON.stringify(e.text)}`,
    ambient: () => `${t("ambient")} → ${shown(e.value, "degC")}`, hang: () => t("hangs", { part: called(e.who) }), says: () => e.text,
  }[e.does]();
  return held ? `${what} · ${held}` : what;
}
/** A requirement is open until the moment at which it was decided. */
const Promise_ = ({ of: p, end }) => h("li", {}, h("span", {}, h("code", {}, p.text), h("small", { hidden: live(() => at() < (p.at ?? end)) }, T("measured", { value: p.measured }), p.at != null && [" · ", seconds(p.at, 3)])),
  live(() => (at() < (p.at ?? end) - 1e-9 ? h("span", { class: "mark soft" }, T("open")) : h(Mark, { good: p.passed }))));

function Use({ of: r }) {
  const limit = reported()?.facts.supply?.limit_amps, share = (used, all) => `${plain(Math.ceil(used / 1024))} / ${plain(Math.round(all / 1024))}\u00a0KiB`;
  return h(Section, { title: T("resources") }, h(Facts, { of: [
    [T("average_current"), limit != null ? `${shown(r.supply.avg_amps, "A")} / ${shown(limit, "A")}` : shown(r.supply.avg_amps, "A")], [T("peak_current"), shown(r.supply.peak_amps, "A")],
    ...(r.firmware ?? []).flatMap((f) => {
      const of = r.firmware.length > 1 ? ` · ${called(f.of)}` : "";
      return [[[T("cpu"), of], `${plain(100 * f.busy, { maximumSignificantDigits: 3 })}\u00a0%`], [["Flash", of], share(f.flash_bytes, f.flash_total)], [["RAM", of], share(f.ram_bytes, f.ram_total)]];
    }),
  ] }));
}

panels.add({
  id: "played", order: 10, title: T("run"), when: () => can("seek"),
  view: () => () => {
    const r = played();
    if (!r) return null;
    return [
      r.fidelity === "fast" && !kept()?.by && h(Note, {}, told("coarse")),
      h(Section, { title: T("requirements") }, r.promises.length ? h("ul", { class: "lines" }, r.promises.map((p) => h(Promise_, { of: p, end: r.seconds }))) : h(Note, {}, T("no_requirements"))),
      h(Section, { title: T("steps") }, r.ambient_c != null && h(Note, {}, T("room", { t: shown(r.ambient_c, "degC") })),
        r.events.length > 0 && h("ul", { class: "tree" }, r.events.map((e) => h("li", {}, h("button", { type: "button", class: live(() => ({ soft: at() < e.at - 1e-9 })), onClick: () => (run(false), seek(e.at)) }, h("span", {}, () => does(e)), h("span", { class: "num soft" }, seconds(e.at, 2))))))),
      terminals().map((x) => h(Section, { title: () => titled(x.id) }, h(Log, { of: () => (now.lines().get(x.id) ?? []).join("\n"), empty: T("silent") }))),
      r.supply && h(Use, { of: r }),
    ];
  },
});
