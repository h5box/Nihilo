// Three things that are kept apart, and what changes them.
//
// - `blocks`: what is told about the device or the machine. Any of them can be another one at any moment: `change`.
// - `view`: what the person who looks has chosen. It stays when that happens.
// - `now`: what the source of the numbers says.

import { cell, derived, registry } from "./kit/core.js";
import { lang } from "./kit/words.js";
import { OwnSource } from "./sources.js";
import { PoseSource } from "./poses.js";
import { WireSource } from "./wire.js";
import { RecordedSource } from "./recorded.js";
import { History } from "./curves.js";
import { Sound } from "./sound.js";

const told = JSON.parse(document.getElementById("data").textContent);
export const blocks = Object.fromEntries(Object.entries(told).map(([name, value]) => [name, cell(value)]));
export const { about, words, scene, what, own, found } = blocks;
/** What the stages have found out about each board, or null: `report` came after the other blocks. */
export const report = (blocks.report ??= cell(null));
/** What the full simulation has recorded: `runs`, and the `curves` that all of them have; or null. */
export const played = (blocks.played ??= cell(null));
/** What the packages of the boards say and what nobody has judged, one entry for all units that are the same device; or null without a package. */
export const judged = (blocks.judged ??= cell(null));
/** How `view.toml` wants the page, or null. */
export const arranged = (blocks.arranged ??= cell(null));

export const view = {
  tab: cell("run"), chosen: cell(null), /** The place that was clicked at. */ spot: cell(null), alone: cell(true), apart: cell(0), cut: cell({ axis: null, share: 0.5 }), off: cell(new Set()), curves: cell(null), span: cell(10), /** The seconds that the curves show, or null for the last ones. */ window: cell(null), rate: cell(1), running: cell(true), open: cell(new Set()), board: cell(0), net: cell(null),
};
export const now = {
  /** Where whatever has been moved stands now; all else stands where the description says. */
  controls: cell(new Map()), goals: cell(new Map()), lines: cell(new Map()), faults: cell([]), shows: new Map(),
  scenario: cell(null), marks: cell(null), stopped: cell(false), pace: cell(null), /** Where the time goes when it is slow. */ most: cell(null), anew: cell(false), left: cell(null), broken: cell(null), pointer: cell(null),
  /** The cameras that the full simulation draws pictures for, and the last one of each that somebody looks at. */
  cameras: cell({}), sights: new Map(), /** Touched with every picture. */ seen: cell(0),
  /** What people have said about things, where `nihilo dev` writes it down. */
  notes: cell([]),
  /** The board on a cable that `nihilo dev` looks at, as it tells of it, its last numbers, and what it has said to people. */
  real: cell(null), measured: cell(null), said: cell(""), /** Why it did not take the last order. */ unsent: cell(""), /** Why the button counts as let go, though it is pressed. */ spent: cell(""),
  /** Nothing is drawn in space as long as somebody holds the button for it on a computer that takes too long for a picture. */
  resting: cell(false),
  /** Of a page that follows the source: what runs is of an older one; that runs is new, and the rest of the page is still computed; nobody
      tells it any more. */
  stale: cell(false), behind: cell(false), gone: cell(false), /** So is that by which the numbers come. */ cut: cell(false),
  /** The last row, and a cell that is touched when it is time to read it again. */
  row: null, beat: cell(0), /** Touched with every row. */ fresh: cell(0),
};
export const history = new History();
export const sound = new Sound();
/** The sheets on the right. */
export const panels = registry();

// ------------------------------------------------------------------- what there is

/** What there is, as `what` tells it. The full simulation of a machine has other things than the one of the page, the parts of its boards among
 *  them, and says so itself: see `takes`. So does a run that was recorded. */
const full = cell(null);
export const there = derived(() => (full() ? { ...what(), ...full() } : what()));
/** Where a part of a unit is on the page, whose boards have numbers of their own. */
function takes({ things, scenarios }) {
  if (about.peek().kind !== "machine") return full.set({ things, scenarios });
  const nodes = tree.peek(), here = (x) => { const at = nodes.get(x.of)?.at; return x.place && at?.part !== undefined ? { ...x, place: { ...x.place, ...at } } : x; };
  // Seven numbers that say where something is: they move the picture, and nobody draws a curve of them.
  const places = new Set(["base", ...things.filter((x) => x.kind === "thing").map((x) => x.id.replace("thing", "place"))]);
  full.set({ things: things.filter((x) => !places.has(x.id)).map(here), scenarios });
}
const things = (f) => derived(() => there().things.filter(f));
export const joints = things((x) => x.kind === "joint");
export const curves = things((x) => x.kind === "curve");
export const terminals = things((x) => x.kind === "terminal");
export const shows = things((x) => ["display", "lamp", "sound"].includes(x.kind));
export const stops = things((x) => x.kind === "stop");
/** Whatever can be set. Somebody else may have kinds that this page does not know: they have a range, and that is enough. */
export const controls = things((x) => (x.range || x.choices) && !["joint", "curve"].includes(x.kind));
/** The unit for people: a share they read as a percentage. */
export const unitOf = (x) => x?.unit ?? (x?.share ? "%" : "");
/** What a curve is of, the first word of its name: `volts`, `angle`. */
export const quantity = (c) => c.id.split(" ", 1)[0];
export const placeOf = (joint) => valueOf(`${joint.slides ? "position" : "angle"} ${joint.id}`) ?? joint.value;

// ------------------------------------------------------------------- numbers

/** Something that is made of the numbers of the moment. */
export const live = (f) => () => (now.beat(), f());
/** The row that is looked at: the last one, or that below the pointer. */
export const looked = () => (now.pointer.peek() === null ? now.row : history.row(now.pointer.peek()));
export const reading = derived(() => new Map(curves().map((r, i) => [r.id, i])));
export const valueOf = (id) => now.row?.values[reading().get(id)];

// ------------------------------------------------------------------- what is where

/** Every node of the tree by its id. */
export const tree = derived(() => {
  const all = new Map(), walk = (n) => { all.set(n.id, n); n.children?.forEach(walk); };
  what().tree.forEach(walk);
  return all;
});
export const chosen = derived(() => tree().get(view.chosen()) ?? null);
/** Where the numbers come from: `own`, `pose`, `recorded`, `wire` for the full simulation of `nihilo dev`, or null. */
export const from = cell(null);
/** What the wire takes from a device, and what besides from a machine. The joints it moves only where the source has a command for them. */
const WIRE = { device: ["begin", "set", "say", "run", "rate"], machine: ["begin", "set", "say", "run", "rate", "hold", "stop"] };
const more = cell([]);
export const can = (deed) => !!(from() === "wire" ? [...WIRE[about().kind], ...more()] : from() === "recorded" ? more() : own()?.can)?.includes(deed);

// ------------------------------------------------------------------- names

const table = () => (words()?.lang === lang() ? words().table : {});
/** What people call something of the source: as `words.zh.csv` has it, or else just as it is written there, so that one finds it. */
export const called = (name) => table()[name] ?? name;
/** A sentence of the source, or nothing where it is in no language that the reader has chosen. */
export const sentence = (text) => (text && (lang() === "en" || table()[text]) ? called(text) : "");
export const nodeName = (n) => called(n.joint ?? n.name);

// ------------------------------------------------------------------- deeds

/** Everything that somebody did since the beginning, for a new simulation to go through the same; the scenario it began with, where each
 *  control stood then, and where the joints were when the description became another one. */
let deeds = [], begun = null, stood = new Map(), places = new Map();
/** Each beginning has a number, and rows of the one before are still on their way when the next one begins. */
let runs = 0, first = true;
const clock = () => (first ? 0 : now.row?.at ?? 0);
/** Seconds of simulated time in one second of work, as far as is known. */
let speed = 1;
const listeners = new Set();
/** To hear what the source says, after the store has taken it in. */
export const hear = (f) => void listeners.add(f);

const KINDS = { own: OwnSource, pose: PoseSource, recorded: RecordedSource, wire: WireSource };
/** The address of `nihilo dev`, which has a word that nobody can guess, if this page comes from there. */
const here = location.href.replace(/[?#].*$/, "");
export const served = /^https?:\/\/[^/]+\/[0-9a-f]{32}\/$/.test(here) ? here : null;
export const wireAt = () => served.replace(/^http/, "ws") + "wire";
let source = { do() {} };
const wired = () => from.peek() === "wire", taped = () => from.peek() === "recorded";

export function tell(message) {
  source.do(message);
  if (["set", "say", "joint", "stop"].includes(message.do)) deeds.push({ at: clock(), message });
}
const usual = () => new Map(controls.peek().map((c) => [c.id, c.value]));
/** Nothing has happened yet. */
function clear(scenario) {
  deeds = [], begun = scenario, stood = usual(), first = true;
  now.anew.set(false);
  history.clear();
  now.controls.set(new Map()), now.goals.set(new Map()), now.lines.set(new Map()), now.faults.set([]), now.left.set(null), now.marks.set(null), now.stopped.set(false);
  now.scenario.set(scenario);
}
export function begin(scenario) {
  // What was recorded says itself which run it is, and whether it goes.
  if (taped()) return source.do({ do: "begin", scenario });
  clear(scenario);
  tell({ do: "begin", scenario, run: ++runs });
  run(true);
}
/** The same once more, from its beginning. */
export const again = () => (taped() ? (seek(0), run(true)) : begin(now.scenario.peek()));
/** Another moment of a run that was recorded. */
export function seek(at) {
  now.pointer.set(null);
  source.do({ do: "seek", at });
}
export function run(on) {
  if (taped()) return now.pointer.set(null), source.do({ do: "run", on });
  view.running.set(on);
  now.pointer.set(null);
  source.do(wired() ? { do: "rate", rate: on ? view.rate.peek() : 0 } : { do: "run", on });
}
export function pace(rate) {
  view.rate.set(rate);
  if (!wired() || view.running.peek()) source.do({ do: "rate", rate });
}
/** Whoever does something wants to see what comes of it. */
const goes = () => view.running.peek() || run(true);
const put = (map, id, value) => (map.peek().set(id, value), map.touch());

export const controlValue = (c) => now.controls().get(c.id) ?? c.value;
export function set(c, value) {
  sound.wake();
  const was = now.controls.peek().get(c.id) ?? c.value;
  if (value === was) return;
  put(now.controls, c.id, value);
  if (c.kind === "plug") sound.plug(value > 0.5);
  if (c.kind === "switch") sound.rocker();
  if (c.kind === "button") sound.key(value > 0.5);
  tell({ do: "set", id: c.id, value });
  goes();
}
export function move(goals) {
  // Whoever takes over leads all of them from where they are.
  if (now.scenario.peek()) now.goals.peek().clear(), now.scenario.set(null);
  for (const [id, to] of Object.entries(goals)) put(now.goals, id, to);
  tell({ do: "joint", goals });
  goes();
}
export function stop(pressed) {
  tell({ do: "stop", pressed });
  now.scenario.set(null);
  goes();
}
export const choose = (id, spot = null) => (view.spot.set(spot), view.chosen.set(id));

/** What the source says. */
function take(m) {
  switch (m.is) {
    case "row": return m.run !== undefined && m.run !== runs ? undefined : ((first = false), (now.row = m), history.add(m), now.fresh.touch());
    case "set": return put(now.controls, m.id, m.value);
    case "show": {
      now.shows.set(m.id, m);
      if ("hertz" in m) sound.tone(m.hertz, m.duty);
      return;
    }
    case "cameras": return now.cameras.set(m.all);
    case "sight": return now.sights.set(m.id, m), now.seen.touch();
    case "line": return put(now.lines, m.id, [...(now.lines.peek().get(m.id) ?? []).slice(-199), m.line]);
    // Whoever goes back in time tells all that stood there then.
    case "lines": return put(now.lines, m.id, m.lines);
    case "faults": return now.faults.set(m.all);
    case "recording": return clear(m.scenario), (history.recording = m.recording), view.window.set(null);
    case "goes": return view.running.set(m.on);
    case "fault": return now.faults.set((all) => (all.length < 60 ? [...all, m] : all));
    case "left": return now.left.set(m);
    case "marks": return now.marks.set(m), now.stopped.set(m.stopped);
    case "pace": return (speed = m.speed > 0 ? m.speed : speed), m.most && now.most.set(m.most), now.pace.set(m.pace);
    case "there": return more.set(m.can), taped() ? takes(m) : about.peek().kind === "machine" && takes(m);
    // Of the wire, which others hold as well: it is another time, or another pace.
    case "back": return clear(m.scenario);
    case "rate": return view.running.set(m.rate > 0), m.rate > 0 && view.rate.set(m.rate);
    case "cut": return now.cut.set(m.yes);
    case "broken": return now.broken.set(m.why), view.running.set(false);
    // From here on every joint is held where it is.
    case "done": if (m.scenario === now.scenario.peek()) now.goals.set(new Map()), now.scenario.set(null);
  }
}

// ------------------------------------------------------------------- the beginning, and another beginning

/** All that there is to choose from, the one that a page begins with first. */
export const sources = derived(() => {
  const mine = own()?.kind, all = [mine, played()?.runs.length && "recorded", served !== null && "wire"].filter(Boolean);
  // A device in full keeps up with the clock, a machine on most computers does not: that begins with the simulation of the page if it has one.
  // A picture whose joints one can only put somewhere tells less than anything that has happened.
  const first = served !== null && (about().kind === "device" || mine !== "own") ? "wire" : mine === "pose" && all.includes("recorded") ? "recorded" : all[0];
  return all.sort((a, b) => (b === first) - (a === first));
});
export function start() {
  const [kind] = sources.peek();
  if (!kind) return;
  use(kind);
  document.addEventListener("visibilitychange", () => wired() || taped() || (view.running.peek() && source.do({ do: "run", on: !document.hidden })));
}
/** The numbers come from there now, and from nowhere else. */
export function use(kind) {
  source.close?.();
  from.set(kind);
  full.set(null), more.set([]), (history.recording = null), view.window.set(null);
  now.row = null, now.shows.clear(), now.pace.set(null), now.most.set(null), now.broken.set(null), now.cut.set(false), now.pointer.set(null);
  sound.tone(0, 0);
  clear(null);
  const mine = (source = new KINDS[kind]((m) => { if (source === mine) take(m), listeners.forEach((f) => f(m)); }, { at: wireAt, setup: () => own.peek().setup, scene: scene.peek, what: () => (kind === "recorded" ? what : there).peek(), runs: played.peek }));
  mine.open().catch((e) => source === mine && now.broken.set(e.message));
  // The device of the wire is there already, and somebody else may be at it.
  if (!wired()) begin(null);
}

/** So many seconds somebody waits for a new program to go through what the last one has seen. */
const PATIENCE = 1;
/** How long the page says that everything began anew, in milliseconds. */
const TOLD = 12000;

/** What it takes to put everything where it stands now: what has been moved from where it stood in the beginning. While a scenario plays
 *  that moves things itself, and only what somebody did beside it counts. */
function stands() {
  const playing = now.scenario.peek(), touched = new Set(deeds.map((d) => d.message.id)), out = [];
  for (const [id, value] of now.controls.peek()) if (playing ? touched.has(id) : value !== stood.get(id)) out.push({ do: "set", id, value });
  const goals = new Map(now.goals.peek());
  // After a scenario each joint is held where that has left it.
  if (begun && !playing) for (const j of joints.peek()) goals.has(j.id) || goals.set(j.id, places.get(j.id) ?? placeOf(j));
  if (goals.size) out.push({ do: "joint", goals: Object.fromEntries(goals) });
  if (now.stopped.peek() && !playing) out.push({ do: "stop", pressed: true });
  return out;
}
/** What can still be done now that there are other things. */
function possible({ message: m }) {
  const has = (list, id) => list.peek().some((x) => x.id === id);
  return m.do === "set" ? has(controls, m.id) : m.do === "say" ? has(terminals, m.id) : m.do !== "joint" || Object.keys(m.goals).every((id) => has(joints, id));
}

/** One block is another one now. Where one stood and what is chosen stays; what reads the block follows by itself.
 *  With a block `own` comes the module of its simulation, if that is another one too. It goes through all that was done, up to the moment
 *  at which the one before stood. Where that takes too long it is as with a board that gets another program: time begins at 0, and whatever
 *  can be set stands where it stood. */
export async function change(name, value, module) {
  // The numbers of the last row stand in the order of the curves that were.
  const order = () => curves.peek().map((c) => c.id).join("\n"), before = order();
  if (name === "what") places = new Map(joints.peek().map((j) => [j.id, placeOf(j)]));
  blocks[name].set(() => value);
  // Those that still come from the last simulation stand in another order then.
  if (order() !== before) runs++;
  if (wired() || taped()) return name === (taped() ? "played" : "what") ? source.again() : undefined;
  if (name !== "own" || !value) return;
  try { await source.again(module); } catch (e) { return now.broken.set(e.message); }
  now.broken.set(null);
  let until = clock();
  const anew = until / speed > PATIENCE;
  if (anew) {
    (deeds = stands().map((message) => ({ at: 0, message }))), (begun = now.scenario.peek()), (until = 0);
    history.clear(), now.pointer.set(null), now.left.set(null), now.marks.set(null);
    now.anew.set(true);
    setTimeout(() => now.anew.set(false), TOLD);
  }
  places.clear();
  deeds = deeds.filter(possible);
  stood = usual();
  // Whatever it writes and reports comes again.
  now.lines.set(new Map()), now.faults.set([]);
  source.do({ do: "redo", scenario: there.peek().scenarios.some((s) => s.name === begun) ? begun : null, deeds, until, run: ++runs });
  source.do({ do: "rate", rate: view.rate.peek() });
  source.do({ do: "run", on: view.running.peek() });
}
