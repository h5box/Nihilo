// The page: the scene on the left, the sheets on the right, and the picture for picture.

import { derived, effect, h, mount } from "./kit/core.js";
import { Choice, Icon, Select, Tabs, Tool, drawings } from "./kit/widgets.js";
import { plain, seconds, shown } from "./kit/numbers.js";
import { T, lang, languages, locale, speak, t } from "./kit/words.js";
import { TEXTS } from "./texts.js";
import * as store from "./store.js";
import { Eye, Picture, place, stage, string } from "./stage.js";
import { Chosen } from "./panels/parts.js";
import { follow } from "./follow.js";
import "./panels/run.js";
import "./panels/plots.js";
import "./panels/explode.js";
import "./panels/board.js";
import "./panels/heat.js";
import "./panels/checks.js";
import { REPORT } from "./report-texts.js";

const { about, begin, called, can, change, choice, choose, found, from, history, joints, live, looked, now, own, pace, panels, run, sentence, sound, start, stop, stops, titled, there, use, view } = store;
const RATES = [0.1, 0.25, 0.5, 1, 2, 4];
/** Milliseconds between two readings of the numbers: nobody reads one that changes more often. */
const BEAT = 120;
/** So many complaints about the source, the worst first; the terminal has all. */
const WORST = 6;
/** Of what parts report while they work, the last ones. */
const FAULTS = 3;

function Transport() {
  const name = () => t(view.running() ? "pause" : "play"), go = (f) => () => (sound.wake(), f());
  const scenarios = () => [["", t("free")], ...there().scenarios.map((s) => [s.name, titled(s.name)])];
  return h("div", { class: "bar", hidden: () => !can("run") },
    h("button", { type: "button", class: "go", "aria-label": name, title: name, onClick: go(() => run(!view.running.peek())) }, h(Icon, { name: () => (view.running() ? "pause" : "play") })),
    h(Tool, { icon: "again", label: T("again"), on: go(() => begin(now.scenario.peek())) }),
    h(Select, { label: T("scenario"), of: () => now.scenario() ?? "", on: go2((s) => begin(s || null)), all: scenarios }),
    h("span", { class: "num time" }, live(() => seconds(looked()?.at ?? 0))),
    h(Select, { class: "rate", label: T("rate"), of: view.rate, on: (r) => pace(Number(r)), all: RATES.map((r) => [r, `${r}×`]) }),
    () => stops().length > 0 && h("button", { type: "button", class: "stop", "aria-pressed": () => String(now.stopped()), onClick: () => stop(!now.stopped.peek()) }, () => t(now.stopped() ? "stopped" : "stop")));
}
const go2 = (f) => (x) => (sound.wake(), f(x));

/** Everything that makes doubtful what is seen. */
const doubts = derived(() => {
  const out = [], { tried, stories } = own()?.setup ?? {}, left = now.left(), known = tried?.find((x) => x.name === left?.net);
  if (left && known) {
    const unit = left.taken ? "A" : "V";
    out.push(t(left.taken ? "left_amps" : "left_volts", { net: left.net, number: shown(left.number, unit), low: shown(known.low, "V"), high: shown(left.taken ? known.amps : known.high, unit) }));
  }
  if (tried === null) out.push(t("never"));
  if (stories?.find((s) => s.name === now.scenario())?.differs) out.push(t("differs"));
  now.marks()?.beyond.forEach((b, i) => b && out.push(t("beyond", { joint: titled(joints()[i].id) })));
  return out;
});

/** Where the numbers come from, and how fast. All of it stays one line: whoever reaches for a slider must not see it jump away. */
function Origin() {
  const slow = () => now.pace() !== null && now.pace() < 0.97, state = () => (now.broken() ? "broken" : doubts().length ? "doubt" : slow() ? "slow" : "runs");
  const most = () => t("busy_with", { what: now.most().map((m) => (m.id ? called(m.id) : m.by ? t("circuit_by", { part: called(m.by) }) : t("circuit"))).join(", ") });
  // Joints whose few numbers nobody has held against the joint in full.
  const loose = () => (from() === "own" ? (own().setup.joints ?? []).filter((j) => j.apart === null).length : 0);
  return h("div", { class: "source", "data-state": state },
    h("details", {}, h("summary", {}, h("span", {}, () => t(from() ?? "nothing")), h("span", { class: "num soft" }, () => (slow() ? t("slow", { pace: plain(100 * now.pace(), { maximumFractionDigits: 0 }) }) : ""))), h("p", {}, () => t(from() ? `${from()}_${about().kind}` : "nothing_more")),
      () => loose() > 0 && h("p", {}, t("unmeasured", { n: plain(loose()) })), () => slow() && now.most()?.length > 0 && h("p", {}, most())),
      () => choice() && h(Choice, { of: from, on: use, all: [["own", T("simple")], ["wire", T("full")]] }));
}

/** What is wrong and what is doubtful, above the picture, where it moves nothing. */
function Notices() {
  const least = (d) => h("li", { class: d.severity }, [d.subject?.join(", "), d.message, d.span && `${d.span.file}:${d.span.line}`].filter(Boolean).join(" · "));
  const all = derived(() => [
    now.gone() ? h("li", {}, t("gone")) : now.stale() && h("li", { class: "old" }, t("stale")),
    now.anew() && h("li", { class: "note", role: "status" }, t("anew")),
    now.broken() && h("li", {}, t("broken", { why: now.broken() })),
    now.faults().slice(-FAULTS).map((f) => h("li", {}, `${called(f.who)}: ${f.text}`)),
    [...found()].sort((a, b) => (b.severity === "error") - (a.severity === "error")).slice(0, WORST).map(least),
    doubts().slice(0, 4).map((d) => h("li", { class: "warning" }, d)),
  ].flat().filter(Boolean));
  return h("ul", { class: "found", hidden: () => !all().length }, all);
}

function Page() {
  const there = derived(() => panels().filter((p) => p.when?.() ?? true)), sheet = derived(() => there().find((p) => p.id === view.tab()) ?? there()[0]);
  const next = () => { const all = languages(); lang.set(all[(all.indexOf(lang()) + 1) % all.length]); };
  const body = h("div", { class: "sheet", role: "tabpanel" },
    h(Chosen), () => sheet()?.view());
  effect(() => { sheet(); body.scrollTop = 0; });
  return [
    h("div", { class: () => (now.stale() || now.gone() ? "room stale" : "room") }, h(Picture),
      h("header", {}, h("h1", {}, () => titled(about().name)), h("p", {}, () => sentence(about().brief))),
      h("div", { class: "eye" }, h(Eye), h(Tool, { label: T("other"), on: next }, () => ({ en: "中", zh: "EN" })[lang()])),
      h(Notices),
      h(Transport)),
    h("aside", {}, h(Origin), h(Tabs, { of: () => sheet()?.id, on: view.tab.set, all: there }), body),
  ];
}

/** Picture for picture: the links, the curves, and now and then the numbers. */
function turns() {
  let beat = 0, last = null, drawn = 0;
  const turn = (time) => {
    requestAnimationFrame(turn);
    const pointer = now.pointer.peek(), fresh = now.row !== last || pointer !== turns.pointer;
    if (fresh) place(), string();
    if (time - drawn > (fresh ? 30 : 500)) (drawn = time), drawings.forEach((d) => d());
    if (fresh && time - beat > BEAT) (beat = time), now.beat.touch();
    [last, turns.pointer] = [now.row, pointer];
  };
  requestAnimationFrame(turn);
}

speak(TEXTS, REPORT);
effect(() => { document.documentElement.lang = locale(); document.title = titled(about().name); });
mount(document.getElementById("page"), () => h(Page));
start();
turns();
follow();
document.addEventListener("keydown", (e) => {
  if (e.key !== " " || e.target.closest("input, button, select, summary")) return;
  e.preventDefault();
  run(!view.running.peek());
});
/** For whoever serves the page, and for tests. */
self.nihilo = { ...store, stage, history, change, choose };
