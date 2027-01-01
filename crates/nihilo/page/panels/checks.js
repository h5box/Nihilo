// What was verified, how it came out, and what nobody has verified.

import { h } from "../kit/core.js";
import { Facts, More, Note, Section, lazy } from "../kit/widgets.js";
import { plain, seconds, shown } from "../kit/numbers.js";
import { T, t, wordOf, told } from "../kit/words.js";
import { spelled } from "../names.js";
import { about as about_, judged, panels, played, report, called, view } from "../store.js";
import { Which, about, least } from "../sheet.js";
import { Judged } from "./judged.js";

const share = (s) => `${plain(s.good)} / ${plain(s.all)}`;
const named = (table, key) => wordOf(table, key) ?? spelled(key);
/** From the best to the worst. */
const VERDICTS = ["unharmed", "recovered", "unknown", "shifted", "stuck", "damaged"];
const worse = (a, b) => VERDICTS.indexOf(a) > VERDICTS.indexOf(b);
/** `good`: null where nobody can tell. */
export const Mark = ({ good }) => h("span", { class: `mark ${good === null ? "open" : good ? "good" : "bad"}` }, h("span", { "aria-hidden": "true" }, good === null ? "?" : good ? "\u2713" : "\u2717"), " ", T(good === null ? "not_judged" : good ? "pass" : "fail"));

function Verdict() {
  const { verdict: v } = about(), good = v.ready || v.board_ready, bad = v.errors > 0 || v.broken.length > 0;
  return h("div", { class: `verdict ${bad ? "bad" : good ? "good" : ""}` }, h("h2", {}, T(bad ? "not_passed" : good ? "released" : "in_work")),
    h("p", {}, told(good ? "released_note" : "in_work_note")),
    v.broken.length > 0 && h("p", {}, () => `${t("violated")} ${v.broken.map((b) => named("limits", b)).join(t("comma"))}`),
    v.missing.length > 0 && h("p", {}, () => `${t("not_run")} ${v.missing.map((m) => named("stages", m)).join(t("comma"))}`));
}

function Results() {
  const { facts: f } = about(), usd = (v) => `$${plain(v, { maximumFractionDigits: 2 })}`, over = (value, limit, unit) => (limit != null ? `${shown(value, unit)} / ${shown(limit, unit)}` : shown(value, unit));
  const box = (v) => v.map((x) => plain(x, { maximumFractionDigits: 1 })).join(" × ");
  return h(Facts, { of: [
    f.promises && [T("requirements"), share(f.promises)], f.attacks && [T("stress"), share(f.attacks)], f.test && [T("test_coverage"), share(f.test)],
    f.cost && [T("unit_cost", { n: plain(f.cost.quantity) }), least() + usd(f.cost.each_usd) + (f.cost.limit_usd != null ? ` / ${usd(f.cost.limit_usd)}` : "")],
    [T("size"), `${box(f.size.mm)}\u00a0mm`], f.size.limit_mm && [T("size_limit"), `${box(f.size.limit_mm)}\u00a0mm`], f.supply && [T("average_current"), over(f.supply.avg_amps, f.supply.limit_amps, "A")],
  ].filter(Boolean) });
}

const Run = ({ of: r }) => h(More, { id: `check:${r.name}`, open: view.open, title: [h("span", { class: "grow" }, called(r.name)), h("span", { class: `num ${r.promises.every((p) => p.passed) ? "" : "over"}` }, share({ good: r.promises.filter((p) => p.passed).length, all: r.promises.length }))] },
  lazy(() => (r.promises.length ? h("ul", { class: "lines" }, r.promises.map((p) => h("li", {}, h("span", {}, h("code", {}, p.text), h("small", {}, () => t("measured", { value: p.measured }), p.at != null && [" · ", seconds(p.at, 3)])), h(Mark, { good: p.passed })))) : h(Note, {}, T("no_requirements")))));

const Attack = ({ of: k }) => h(More, { id: `attack:${k.name}`, open: view.open, title: [h("span", { class: "grow" }, () => named("attacks", k.name)), h("span", { class: `num ${k.stood.harmful ? "over" : ""}` }, share(k.stood))] },
  lazy(() => h("ul", { class: "lines" }, k.attacks.map((a) => h("li", {}, h("span", {}, a.name, a.findings.map((f) => h("small", {}, f.message))), h("span", { class: worse(a.verdict, a.tolerated) ? "over" : "soft" }, () => named("verdicts", a.verdict)))))));

/** What the stages complain of, errors first. */
const Finding = ({ of: f }) => h("li", {}, h("span", {}, f.message, f.help && h("small", {}, f.help)), h("span", { class: `num ${f.severity === "error" ? "over" : "soft"}` }, f.code));

const plainly = (kind) => () => named("mistakes", kind);
/** How finished boards are tested, step by step, and what the test does not find. */
function Production({ of: { contacts, steps, faults, missed } }) {
  return h(Section, { title: T("production") },
    h(Note, {}, T("contacts", { n: plain(contacts) })),
    faults.length > 0 && h(Facts, { of: faults.map((f) => [plainly(f.kind), share(f)]) }),
    h(More, { id: "test:steps", open: view.open, title: T("test_steps", { n: plain(steps.length) }) }, lazy(() => h("ol", { class: "lines" }, steps.map((s) => h("li", {}, h("span", {}, s.name), s.finds != null && h("span", { class: "num soft" }, T("finds", { n: plain(s.finds) }))))))),
    missed.length > 0 && h(More, { id: "test:missed", open: view.open, title: T("missed", { n: plain(missed.length) }) }, lazy(() => h("ul", { class: "lines" }, missed.map((f) => h("li", {}, h("span", {}, f.at, f.and && ` – ${f.and}`), h("span", { class: "soft" }, plainly(f.kind))))))));
}

/** The scenarios of a machine, which belong to no board. */
function Machine() {
  const runs = () => about_().kind === "machine" ? played()?.runs ?? [] : [];
  return () => runs().length > 0 && h(Section, { title: T("scenarios") }, h("ul", { class: "lines" }, runs().map((r) => h("li", {}, h("span", {}, called(r.name), r.promises.filter((p) => !p.passed).map((p) => h("small", {}, p.text))), h(Mark, { good: r.passed ? (r.promises.some((p) => p.passed === null) ? null : true) : false })))),
    about_().doubts?.length > 0 && h("ul", { class: "lines" }, about_().doubts.map((d) => h("li", {}, h("span", { class: "over" }, d)))));
}

function Gaps() {
  const word = (g) => (g.gap === "stage" || g.gap === "later" ? null : wordOf("gaps", g.gap));
  return h("ul", { class: "lines" }, about().gaps.filter(word).map((g) => {
    const text = (i) => () => word(g)[i].replace(/\{(\w+)\}/g, (all, name) => (g[name] == null ? "\u2013" : typeof g[name] === "number" ? plain(g[name]) : g[name]));
    return h("li", {}, h("span", {}, text(0), h("small", {}, text(1))));
  }));
}

panels.add({
  id: "checks", order: 70, title: T("checks"), when: () => !!report()?.length || !!played()?.runs.length || !!judged(),
  view: () => [
    h(Machine), () => about_().kind === "machine" && h(Judged), h(Which), () => {
      const r = about();
      if (!r) return report()?.length > 0 && h(Note, {}, told("no_report"));
      return [
        h(Verdict), h(Results),
        r.runs.length > 0 && h(Section, { title: T("requirements") }, r.runs.map((of) => h(Run, { of })), r.unplayed.length > 0 && h(Note, {}, () => `${t("not_run")} ${r.unplayed.map(called).join(t("comma"))}`)),
        r.attacks.length > 0 && h(Section, { title: T("stress") }, r.attacks.map((of) => h(Attack, { of }))),
        r.test && h(Production, { of: r.test }),
        r.found.length > 0 && h(Section, { title: T("findings", { n: plain(r.found.length) }) }, h("ul", { class: "lines" }, r.found.map((of) => h(Finding, { of })))),
        about_().kind === "device" && h(Judged),
        h(Section, { title: T("open_items") }, Gaps),
      ];
    },
  ],
});
