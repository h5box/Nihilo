// What was verified, how it came out, and what nobody has verified.

import { h } from "../kit/core.js";
import { Facts, More, Note, Section, lazy } from "../kit/widgets.js";
import { plain, seconds, shown } from "../kit/numbers.js";
import { T, t, wordOf } from "../kit/words.js";
import { panels, report, titled, view } from "../store.js";
import { Which, about } from "../sheet.js";

const share = (s) => `${plain(s.good)} / ${plain(s.all)}`;
const named = (table, key) => wordOf(table, key) ?? titled(key);
/** From the best to the worst. */
const VERDICTS = ["unharmed", "recovered", "unknown", "shifted", "stuck", "damaged"];
const worse = (a, b) => VERDICTS.indexOf(a) > VERDICTS.indexOf(b);
const Mark = ({ good }) => h("span", { class: `mark ${good ? "good" : "bad"}` }, h("span", { "aria-hidden": "true" }, good ? "\u2713" : "\u2717"), " ", T(good ? "pass" : "fail"));

function Verdict() {
  const { verdict: v } = about(), good = v.ready || v.board_ready, bad = v.errors > 0 || v.broken.length > 0;
  return h("div", { class: `verdict ${bad ? "bad" : good ? "good" : ""}` }, h("h2", {}, T(bad ? "not_passed" : good ? "released" : "in_work")),
    h("p", {}, T(good ? "released_note" : "in_work_note")),
    v.broken.length > 0 && h("p", {}, () => `${t("violated")} ${v.broken.map((b) => named("limits", b)).join(t("comma"))}`),
    v.missing.length > 0 && h("p", {}, () => `${t("not_run")} ${v.missing.map((m) => named("stages", m)).join(t("comma"))}`));
}

function Results() {
  const { facts: f } = about(), over = (value, limit, unit) => (limit != null ? `${shown(value, unit)} / ${shown(limit, unit)}` : shown(value, unit));
  const box = (v) => v.map((x) => plain(x, { maximumFractionDigits: 1 })).join(" × ");
  return h(Facts, { of: [
    f.promises && [T("requirements"), share(f.promises)], f.attacks && [T("stress"), share(f.attacks)], f.test && [T("test_coverage"), share(f.test)],
    f.cost && [T("unit_cost", { n: plain(f.cost.quantity) }), f.cost.limit_usd != null ? `$${plain(f.cost.each_usd, { maximumFractionDigits: 2 })} / $${plain(f.cost.limit_usd, { maximumFractionDigits: 2 })}` : `$${plain(f.cost.each_usd, { maximumFractionDigits: 2 })}`],
    [T("size"), `${box(f.size.mm)}\u00a0mm`], f.size.limit_mm && [T("size_limit"), `${box(f.size.limit_mm)}\u00a0mm`], f.supply && [T("average_current"), over(f.supply.avg_amps, f.supply.limit_amps, "A")],
  ].filter(Boolean) });
}

const Run = ({ of: r }) => h(More, { id: `check:${r.name}`, open: view.open, title: [h("span", { class: "grow" }, titled(r.name)), h("span", { class: `num ${r.promises.every((p) => p.passed) ? "" : "over"}` }, share({ good: r.promises.filter((p) => p.passed).length, all: r.promises.length }))] },
  lazy(() => (r.promises.length ? h("ul", { class: "lines" }, r.promises.map((p) => h("li", {}, h("span", {}, h("code", {}, p.text), h("small", {}, () => t("measured", { value: p.measured }), p.at != null && [" · ", seconds(p.at, 3)])), h(Mark, { good: p.passed })))) : h(Note, {}, T("no_requirements")))));

const Attack = ({ of: k }) => h(More, { id: `attack:${k.name}`, open: view.open, title: [h("span", { class: "grow" }, () => named("attacks", k.name)), h("span", { class: `num ${k.stood.harmful ? "over" : ""}` }, share(k.stood))] },
  lazy(() => h("ul", { class: "lines" }, k.attacks.map((a) => h("li", {}, h("span", {}, a.name, a.findings.map((f) => h("small", {}, f.message))), h("span", { class: worse(a.verdict, a.tolerated) ? "over" : "soft" }, () => named("verdicts", a.verdict)))))));

function Gaps() {
  const word = (g) => (g.gap === "stage" || g.gap === "later" ? null : wordOf("gaps", g.gap));
  return h("ul", { class: "lines" }, about().gaps.filter(word).map((g) => {
    const text = (i) => () => word(g)[i].replace(/\{(\w+)\}/g, (all, name) => (g[name] == null ? "\u2013" : typeof g[name] === "number" ? plain(g[name]) : g[name]));
    return h("li", {}, h("span", {}, text(0), h("small", {}, text(1))));
  }));
}

panels.add({
  id: "checks", order: 70, title: T("checks"), when: () => !!report()?.some(Boolean),
  view: () => [
    h(Which), () => {
      const r = about();
      if (!r) return h(Note, {}, T("no_report"));
      return [
        h(Verdict), h(Results),
        r.runs.length > 0 && h(Section, { title: T("requirements") }, r.runs.map((of) => h(Run, { of })), r.unplayed.length > 0 && h(Note, {}, () => `${t("not_run")} ${r.unplayed.map(titled).join(t("comma"))}`)),
        r.attacks.length > 0 && h(Section, { title: T("stress") }, r.attacks.map((of) => h(Attack, { of }))),
        h(Section, { title: T("open_items") }, Gaps),
      ];
    },
  ],
});
