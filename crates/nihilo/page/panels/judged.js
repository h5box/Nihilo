// What the package of each board says, and what nobody has judged of it. The machine takes it over from the packages of its boards.

import { h } from "../kit/core.js";
import { More, Section, lazy } from "../kit/widgets.js";
import { plain } from "../kit/numbers.js";
import { T, behind, t, wordOf } from "../kit/words.js";
import { judged, view } from "../store.js";

/** The reasons as src/verdict.rs and the stages before it say them, and what stands in them. Whatever is not among them is shown as it is. */
const WHY = {
  unnoticed: /^no scenario would notice what it does$/,
  limit: /^its package names no temperature that it bears/,
  safety: /^what happens when one of its parts breaks: the source has no `safety`/,
  untested: /^how a finished board is tested: that was not worked out yet$/,
  undetected: /^the test does not find: (?<group>.+): (?<n>\d+) possible mistakes?\. (?:Look at|Plug a real cable into) (?<parts>.+?)(?: and (?<more>\d+) more)?\.$/,
  load_part: /^(?<net>\S+) is made for (?<made>.+), and (?<seen>.+) is the most that any scenario brings \(`(?<scenario>.+?)`\)/,
  load_none: /^(?<net>\S+) is made for (?<made>.+), and no scenario tells what flows in it/,
  entry: /^(?<pin>\S+) feeds (?<net>\S+) with up to (?<amps>.+) and touches no contact of the board/,
  junction: /^(?<part>\S+) makes (?<watts>.+) and gets (?<inside>\S+) C inside\. Its package names the air that it bears, (?<limit>\S+) C, and what is around it gets (?<around>\S+) C/,
  mean: /^(?<part>\S+) carries the pulses of (?<chip>\S+), of which these runs have only the mean/,
  torn: /^(?:a pin comes|pins come) off in (?<scenarios>.+): not played here$/,
  several: /^scenario `(?<scenario>.+)`: it has several devices$/,
};
/** The groups of mistakes that the test of a finished board leaves, as src/report.rs calls them. */
const GROUPS = { "Contacts of plugs that are loose or soldered together": "plugs", "Capacitors that are missing or not soldered, which others beside them hide": "capacitors", "Parts against surges that are missing, turned around or not soldered": "guards",
  "Mistakes that no instrument shows, for the board works with them": "silent", "Solder between two leads": "bridges", "Leads that are not soldered": "opens", "Other parts that are missing or turned around": "others" };

/** In the words of the reader. */
export function reason(why) {
  for (const [key, form] of Object.entries(WHY)) {
    const found = form.exec(why);
    if (!found) continue;
    const parts = { ...found.groups };
    if (parts.group) {
      const group = wordOf("undetected", GROUPS[parts.group]);
      if (!group) return why;
      parts.group = group;
      if (parts.more) parts.parts = behind(parts.parts, t("and_more", { n: parts.more }));
    }
    return wordOf("reasons", key).replace(/\{(\w+)\}/g, (all, name) => parts[name] ?? all);
  }
  return why;
}
/** What stands between two ` is a name of the source. */
const set = (text) => text.split("`").map((s, i) => (i % 2 ? h("code", {}, s) : s));
const NAMED = 12;
const Open = ({ of: { what, why } }) => h("li", {}, h("span", {}, () => set(reason(why)),
  what.length > 0 && h("small", {}, what.slice(0, NAMED).map((name, i) => [i > 0 && T("comma"), h("code", {}, name)]), what.length > NAMED && [" ", T("and_more", { n: plain(what.length - NAMED) })])));

const called = ({ units }) => (units.length < 3 ? units.join(t("comma")) : t("units", { first: units[0], last: units.at(-1), n: plain(units.length) }));
const line = (v) => [t("scenarios_passed", { n: plain(v.scenarios.length) }), t("attacks_survived", { n: plain(v.attacks) }), v.found_by_test !== null && t("test_finds", { share: plain(v.found_by_test, { style: "percent", maximumFractionDigits: 0 }) })].filter(Boolean).join(" · ");

function Board({ of }) {
  const { verdict: v, units } = of, name = () => (units.length ? called(of) : t("board"));
  if (!v) return h("p", {}, h("span", {}, name), h("small", { class: "soft" }, " ", T("no_package")));
  const title = [h("span", { class: "grow below" }, name, h("small", {}, () => line(v))), h("span", { class: "num soft" }, T("open_count", { n: plain(v.open.length) }))];
  return h(More, { id: `judged:${of.device}`, open: view.open, title }, lazy(() => (v.open.length ? h("ul", { class: "lines" }, v.open.map((o) => h(Open, { of: o }))) : h("p", { class: "small" }, T("nothing_open")))));
}

export const Judged = () => () => judged() && h(Section, { title: T("not_evaluated") }, judged().map((of) => h(Board, { of })));
