// Three things that are kept apart, and what changes them.
//
// - `blocks`: what is told about the device or the machine. Any of them can be another one at any moment: `change`.
// - `view`: what the person who looks has chosen. It stays when that happens.
// - `now`: what the source of the numbers says.

import { cell, derived, registry } from "./kit/core.js";
import { lang } from "./kit/words.js";
import { OwnSource } from "./sources.js";
import { PoseSource } from "./poses.js";
import { History } from "./curves.js";
import { Sound } from "../demo/sound.js";

const told = JSON.parse(document.getElementById("data").textContent);
export const blocks = Object.fromEntries(Object.entries(told).map(([name, value]) => [name, cell(value)]));
export const { about, words, scene, what, own, found } = blocks;
/** What the stages have found out about each board, or null: `report` came after the other blocks. */
export const report = (blocks.report ??= cell(null));

export const view = {
  tab: cell("run"), chosen: cell(null), alone: cell(true), apart: cell(0), cut: cell({ axis: null, share: 0.5 }), off: cell(new Set()), curves: cell(null), span: cell(10), rate: cell(1), running: cell(true), open: cell(new Set()), board: cell(0), net: cell(null),
};
export const now = {
  controls: cell(new Map()), goals: cell(new Map()), lines: cell(new Map()), faults: cell([]), shows: new Map(),
  scenario: cell(null), marks: cell(null), stopped: cell(false), pace: cell(null), left: cell(null), broken: cell(null), pointer: cell(null),
  /** Of a page that follows the source: the source is newer than what is seen, and nobody tells it any more. */
  stale: cell(false), gone: cell(false),
  /** The last row, and a cell that is touched when it is time to read it again. */
  row: null, beat: cell(0),
};
export const history = new History();
export const sound = new Sound();
/** The sheets on the right. */
export const panels = registry();

// ------------------------------------------------------------------- what there is

const things = (f) => derived(() => what().things.filter(f));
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
export const looked = () => (now.pointer.peek() === null ? now.row : history.rows[history.find(now.pointer.peek())]);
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
export const can = (deed) => !!own()?.can.includes(deed);

// ------------------------------------------------------------------- names

const table = () => (words()?.lang === lang() ? words().table : {});
/** What people call something of the source. */
export const called = (name) => table()[name] ?? name;
export const titled = (name) => called(name).replace(/([a-z0-9])([A-Z])/g, "$1 $2").replace(/[_-]/g, " ").replace(/^./, (c) => c.toUpperCase());
/** A sentence of the source, or nothing where it is in no language that the reader has chosen. */
export const sentence = (text) => (text && (lang() === "en" || table()[text]) ? called(text) : "");
export const nodeName = (n) => titled(n.joint ?? n.name);

// ------------------------------------------------------------------- deeds

/** Everything that somebody did since the beginning, for a new simulation to go through the same. */
let deeds = [];
const listeners = new Set();
/** To hear what the source says, after the store has taken it in. */
export const hear = (f) => void listeners.add(f);

const KINDS = { own: OwnSource, pose: PoseSource };
const source = new (KINDS[own.peek()?.kind] ?? PoseSource)((m) => { take(m); listeners.forEach((f) => f(m)); }, { setup: () => own.peek().setup, scene: scene.peek, what: what.peek });

export function tell(message) {
  source.do(message);
  if (["set", "say", "joint", "stop"].includes(message.do)) deeds.push({ at: now.row?.at ?? 0, message });
}
export function begin(scenario) {
  deeds = [];
  history.clear();
  now.goals.set(new Map()), now.lines.set(new Map()), now.faults.set([]), now.left.set(null), now.marks.set(null), now.stopped.set(false);
  now.scenario.set(scenario);
  tell({ do: "begin", scenario });
  run(true);
}
export function run(on) {
  view.running.set(on);
  now.pointer.set(null);
  source.do({ do: "run", on });
}
export function pace(rate) { view.rate.set(rate), source.do({ do: "rate", rate }); }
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
export const choose = (id) => view.chosen.set(id);

/** What the source says. */
function take(m) {
  switch (m.is) {
    case "row": return (now.row = m), history.add(m);
    case "set": return put(now.controls, m.id, m.value);
    case "show": {
      now.shows.set(m.id, m);
      if ("hertz" in m) sound.tone(m.hertz, m.duty);
      return;
    }
    case "line": return put(now.lines, m.id, [...(now.lines.peek().get(m.id) ?? []).slice(-199), m.line]);
    case "fault": return now.faults.set((all) => (all.length < 60 ? [...all, m] : all));
    case "left": return now.left.set(m);
    case "marks": return now.marks.set(m), now.stopped.set(m.stopped);
    case "pace": return now.pace.set(m.pace);
    case "broken": return now.broken.set(m.why), view.running.set(false);
    // From here on every joint is held where it is.
    case "done": if (m.scenario === now.scenario.peek()) now.goals.set(new Map()), now.scenario.set(null);
  }
}

// ------------------------------------------------------------------- the beginning, and another beginning

export function start() {
  if (!own.peek()) return;
  source.open().catch((e) => now.broken.set(e.message));
  begin(null);
  document.addEventListener("visibilitychange", () => view.running.peek() && source.do({ do: "run", on: !document.hidden }));
}

/** One block is another one now. Where one stood, what is chosen and what has been done stays; what reads the block follows by itself.
 *  With a block `own` comes the module of its simulation, if that is another one too: it goes through all that was done, up to the moment
 *  at which the one before stood. */
export async function change(name, value, module) {
  blocks[name].set(() => value);
  if (name !== "own" || !value) return;
  const until = now.row?.at ?? 0;
  now.broken.set(null);
  await source.again(module);
  source.do({ do: "redo", scenario: now.scenario.peek(), deeds, until });
  source.do({ do: "rate", rate: view.rate.peek() });
  source.do({ do: "run", on: view.running.peek() });
}
