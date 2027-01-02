// The page: the scene on the left, the sheets on the right, and the picture for picture.

import { derived, effect, h, mount, settled, unseen } from "./kit/core.js";
import { Button, Choice, Icon, Select, Slider, Tabs, Tool, drawings } from "./kit/widgets.js";
import { plain, seconds, shown } from "./kit/numbers.js";
import { T, lang, languages, locale, speak, t, told } from "./kit/words.js";
import { TEXTS } from "./texts.js";
import * as store from "./store.js";
import { Eye, Picture, place, stage, string } from "./stage.js";
import { Chosen } from "./panels/parts.js";
import { Marks, goTo, nodesOf } from "./faults.js";
import { clerk, follow } from "./follow.js";
import { renew } from "./renew.js";
import { ARRANGE, arranging, begins, follows, looksFrom, more, nameOf, plan, sheet, sheets } from "./arrangement.js";
import "./panels/own.js";
import { Arrange } from "./panels/arrange.js";
import "./panels/run.js";
import "./panels/cable.js";
import "./panels/plots.js";
import "./panels/explode.js";
import "./panels/board.js";
import "./panels/heat.js";
import "./panels/checks.js";
import "./panels/played.js";
import "./panels/signals.js";
import { REPORT } from "./report-texts.js";

const { about, again, begin, called, can, change, choose, found, from, history, joints, live, looked, now, own, pace, panels, played, report, run, seek, sentence, served, sound, sources, start, stop, stops, there, use, view } = store;
const RATES = [0.1, 0.25, 0.5, 1, 2, 4];
/** Milliseconds between two readings of the numbers: nobody reads one that changes more often. */
const BEAT = 120;
/** So many complaints about the source, the worst first; the terminal has all. */
const WORST = 6;
/** Of what parts report while they work, the last ones. */
const FAULTS = 3;

function Transport() {
  const name = () => t(view.running() ? "pause" : "play"), go = (f) => () => (sound.wake(), f());
  const scenarios = () => [...(can("seek") ? [] : [["", t("free")]]), ...there().scenarios.map((s) => [s.name, `${called(s.of ?? s.name)}${s.device ? ` · ${s.device}` : ""}${s.passed === false ? ` · ${t("failed")}` : ""}`])];
  return h("div", { class: "bar", hidden: () => !can("run") },
    () => can("seek") && h(Moments),
    h("button", { type: "button", class: "go", "aria-label": name, title: name, onClick: go(() => run(!view.running.peek())) }, h(Icon, { name: () => (view.running() ? "pause" : "play") })),
    h(Tool, { icon: "again", label: T("again"), on: go(again) }),
    h(Select, { label: T("scenario"), of: () => now.scenario() ?? "", on: go2((s) => begin(s || null)), all: scenarios }),
    h("span", { class: "num time" }, live(() => `${seconds(looked()?.at ?? 0)}${can("seek") ? ` / ${seconds(history.end())}` : ""}`)),
    h(Select, { class: "rate", label: T("rate"), of: view.rate, on: (r) => pace(Number(r)), all: RATES.map((r) => [r, `${r}×`]) }),
    () => stops().length > 0 && h("button", { type: "button", class: "stop", "aria-pressed": () => String(now.stopped()), onClick: () => stop(!now.stopped.peek()) }, () => t(now.stopped() ? "stopped" : "stop")));
}
/** The moments of a run that was recorded, and what the scenario did to it. */
function Moments() {
  const events = derived(() => { now.scenario(); return history.recording?.run.events ?? []; });
  return h("div", { class: "moments" },
    h(Slider, { of: live(() => now.row?.at ?? 0), on: (at) => (run(false), seek(at)), range: () => [0, now.scenario() ? history.end() || 1 : 1], label: T("moment") }),
    () => events().map((e) => h("i", { style: { left: `${(100 * e.at) / (history.end() || 1)}%` } })));
}
const go2 = (f) => (x) => (sound.wake(), f(x));

/** Everything that makes doubtful what is seen. */
const doubts = derived(() => {
  const out = [], { tried, stories } = own()?.setup ?? {}, left = now.left(), known = tried?.find((x) => x.name === left?.net);
  if (left && known) {
    const unit = left.taken ? "A" : "V";
    out.push(t(left.taken ? "left_amps" : "left_volts", { net: left.net, number: shown(left.number, unit), low: shown(known.low, "V"), high: shown(left.taken ? known.amps : known.high, unit) }));
  }
  const story = stories?.find((s) => s.name === now.scenario());
  if (story?.differs) out.push(t("differs"));
  if (story?.open && tried !== null) out.push(t("open_story"));
  now.marks()?.beyond.forEach((b, i) => b && out.push(t("beyond", { joint: called(joints()[i].id) })));
  return out;
});

/** Nobody has held the simple circuits against the full ones: that holds as long as the page does. */
const unproved = () => own()?.setup?.tried === null;

const CHOICES = { own: "simple", pose: "posing", recorded: "replay", wire: "full" };
/** The same by its name in the texts: a run may have been worked out by something less than the full simulation. */
const origin = () => (from() === "recorded" && played()?.by ? played().by : from());
/** Where the numbers come from, and how fast. All of it stays one line: whoever reaches for a slider must not see it jump away. */
function Origin() {
  const slow = () => now.pace() !== null && now.pace() < 0.97, state = () => (now.broken() ? "broken" : unproved() || doubts().length ? "doubt" : slow() ? "slow" : "runs");
  const most = () => t("busy_with", { what: now.most().map((m) => (m.id ? called(m.id) : m.by ? t("circuit_by", { part: called(m.by) }) : t("circuit"))).join(", ") });
  // Joints whose few numbers nobody has held against the joint in full.
  const loose = () => (from() === "own" ? (own().setup.joints ?? []).filter((j) => j.apart === null).length : 0);
  return h("div", { class: "source", "data-state": state },
    h("details", {}, h("summary", {}, h("span", {}, () => t(sources().length > 1 ? "data_source" : origin() ?? "nothing")), h("span", { class: "num soft" }, () => (slow() ? t("slow", { pace: plain(100 * now.pace(), { maximumFractionDigits: 0 }) }) : ""))), h("p", {}, () => told(from() ? `${origin()}_${about().kind}` : "nothing_more")()),
      () => loose() > 0 && h("p", {}, t("unmeasured", { n: plain(loose()) })), () => slow() && now.most()?.length > 0 && h("p", {}, most())),
      () => sources().length > 1 && h(Choice, { of: from, on: use, all: sources().map((k) => [k, T(CHOICES[k])]) }));
}

/** Whether it can be ordered, for whoever has got the page as a file. A click tells more. */
function State() {
  const good = () => about().package && (about().kind === "machine" ? !about().doubts.length : !!report()?.[0]?.verdict.board_ready);
  const bad = () => (about().kind === "machine" ? !!played()?.runs.some((r) => !r.passed) : !!report()?.[0]?.verdict.broken.length || report()?.[0]?.verdict.errors > 0);
  return () => about().version !== undefined && served === null && h("p", { class: "state" }, h("button", { type: "button", class: () => (bad() ? "bad" : good() ? "good" : ""), onClick: () => view.tab.set("checks") }, () => `${t("version", { v: about().version })} · ${t(bad() ? "not_passed" : good() ? "released" : "draft")}`));
}

/** What is wrong and what is doubtful, above the picture, where it moves nothing. */
function Notices() {
  const least = (d) => {
    const text = [d.subject?.join(", "), d.message, d.span && `${d.span.file}:${d.span.line}`].filter(Boolean).join(" · "), [node] = nodesOf(d);
    return h("li", { class: d.severity }, node ? h("button", { type: "button", onClick: () => goTo(node) }, text) : text);
  };
  const all = derived(() => [
    // First, for it stays as long as the page does: the others come and go below it, and the picture leaves it room (`clears` in stage.js).
    unproved() && h("li", { class: "warning stays" }, t("never")),
    now.gone() || now.cut() ? h("li", {}, told("gone")) : now.stale() ? h("li", { class: "old" }, t("stale")) : now.behind() && h("li", { class: "note", role: "status" }, t("behind")),
    now.anew() && h("li", { class: "note", role: "status" }, t("anew")),
    now.broken() && h("li", {}, t("broken", { why: now.broken() })),
    now.faults().slice(-FAULTS).map((f) => h("li", {}, `${called(f.who)}: ${f.text}`)),
    [...found()].sort((a, b) => (b.severity === "error") - (a.severity === "error")).slice(0, WORST).map(least),
    doubts().slice(0, 4).map((d) => h("li", { class: "warning" }, d)),
  ].flat().filter(Boolean));
  return h("ul", { class: "found", hidden: () => !all().length }, all);
}

function Page() {
  const tabs = () => { const { front, rest } = sheets(), open = sheet(); return [...(arranging() ? [ARRANGE] : []), ...front, ...(rest.includes(open) ? [open] : []), ...(rest.length ? [more] : [])]; };
  const rest = () => h("div", { class: "do" }, sheets().rest.map((s) => h(Button, { on: () => view.tab.set(s.id) }, s.title)));
  const shows = () => (sheet() === ARRANGE ? h(Arrange) : sheet() === more ? rest() : sheet()?.view());
  const next = () => { const all = languages(); lang.set(all[(all.indexOf(lang()) + 1) % all.length]); };
  const body = h("div", { class: "sheet", role: "tabpanel" },
    h(Chosen), shows);
  effect(() => { sheet(); body.scrollTop = 0; });
  return [
    h("div", { class: () => (now.stale() || now.gone() || now.cut() ? "room stale" : "room") }, h(Picture), h(Marks),
      h("div", { class: "top" }, h("header", {}, h("h1", {}, () => called(about().name)), h("p", {}, () => sentence(about().brief)), h(State)), h(Notices)),
      h("div", { class: "eye" }, () => plan().looks.length > 1 && h(Select, { label: T("looks"), of: () => "", on: (i) => i !== "" && looksFrom(plan().looks[i]), all: () => [["", t("looks")], ...plan().looks.map((l, i) => [String(i), nameOf(l.name)])] }), h(Eye), h(Tool, { label: T("other"), on: next }, () => ({ en: "中", zh: "EN" })[lang()])),
      h(Transport)),
    h("aside", {}, h(Origin), h("div", { class: "tabs" }, h(Tabs, { of: () => sheet()?.id, on: view.tab.set, all: tabs }), () => clerk() && !arranging() && h(Tool, { class: "fix", icon: "sliders", label: T("arrange"), on: begins })), body),
  ];
}

/** Picture for picture: the links, the curves, and now and then the numbers. Where nothing changes nothing is done. */
function turns() {
  let beat = 0, drawn = 0, last = null, looks = null, owes = false, wants = true, asked = false;
  const wake = () => { if (!asked) (asked = true), requestAnimationFrame(turn); };
  const moved = () => {
    const pointer = now.pointer.peek();
    if (now.row !== last || pointer !== looks) place(), string(), (owes = wants = true);
    [last, looks] = [now.row, pointer];
  };
  function turn(time) {
    asked = false;
    moved();
    if (wants && time - drawn > 30) (drawn = time), (wants = false), drawings.forEach((d) => d());
    // The last row has to be read as well, however soon it came after the one before.
    if (owes && time - beat > BEAT) (beat = time), (owes = false), now.beat.touch();
    if (owes || wants) wake();
  }
  const changed = () => { wants = true, wake(); };
  settled.add(changed);
  // At once: in a frame this comes before or after what makes the next row, and with few frames the picture would stay one behind the time.
  effect(() => { now.fresh(), now.pointer(), unseen(moved), wake(); });
  new ResizeObserver(changed).observe(document.body);
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", changed);
  document.addEventListener("scroll", changed, true);
  changed();
}

speak(TEXTS, REPORT);
effect(() => { document.documentElement.lang = locale(); document.title = called(about().name); });
mount(document.getElementById("page"), () => h(Page));
start();
follows();
turns();
follow();
renew();
document.addEventListener("keydown", (e) => {
  if (e.key !== " " || e.target.closest("input, button, select, summary")) return;
  e.preventDefault();
  run(!view.running.peek());
});
/** For whoever serves the page, and for tests. */
self.nihilo = { ...store, stage, history, change, choose };
