// The scene on the page: it follows what the store says, and hands on it do something.

import { cell, derived, effect, h, leaving, unseen } from "./kit/core.js";
import { Tool } from "./kit/widgets.js";
import { backdrop, dark } from "./kit/style.js";
import { T, t } from "./kit/words.js";
import { Scene } from "./scene.js";
import { alone } from "./sheet.js";
import { warmth } from "./panels/heat.js";
import { about, can, choose, chosen, controlValue, controls, hear, joints, looked, nodeName, now, run, scene, set, shows, tell, called, tree, view } from "./store.js";

/** The scene once it is there. */
export const stage = cell(null);
/** Millimetres and shares by which two places are the same to an eye. */
const SAME = 2e-5;

/** What can be taken off to see what is behind it, and the bodies of it. */
export const shells = derived(() => {
  const out = new Map();
  // Another scene has other bodies.
  scene();
  for (const b of stage()?.shape.bodies ?? []) {
    const s = b.cover ? "cover" : { lid: "lid", plunger: "lid", base: "base", solid: "solid", thing: "solid", screw: "screw" }[b.kind];
    if (s) out.set(s, [...(out.get(s) ?? []), b.id]);
  }
  return out;
});

/** The bodies of the scene that a node of the tree is. */
export function bodiesOf({ at, children }) {
  const all = stage()?.shape.bodies ?? [];
  const own = !at ? [] : all.filter((b) => (at.link === undefined ? b.board === at.board && (at.part === undefined || b.part === at.part) : b.link === at.link && (!at.name || b.name === at.name)));
  return [...new Set([...own.map((b) => b.id), ...(children ?? []).flatMap(bodiesOf)])];
}
/** Goes to what a node is, if that is in the scene. */
export const focus = (node) => stage.peek()?.focus(bodiesOf(node));
/** What has been hit, as a node. */
function nodeOf({ body }) {
  // The nearest: the part, then its board, then the solid with that name, then the link.
  const near = ({ at }) => {
    if (!at) return 0;
    if (at.link === undefined) return at.board !== body.board || body.board === undefined ? 0 : at.part === undefined ? 3 : at.part === body.part ? 4 : 0;
    return at.link !== body.link ? 0 : !at.name ? 1 : at.name === body.name ? 2 : 0;
  };
  return [...tree.peek().values()].reduce((best, n) => (near(n) > (best ? near(best) : 0) ? n : best), null);
}
/** The button of the device that a hand meets there. */
const button = ({ board, part }) => (part === undefined ? null : controls.peek().find((c) => c.kind === "button" && c.place?.board === board && c.place.part === part));

// ------------------------------------------------------------------- what the scene shows

let placed = null;
/** Puts the links where they are in the row that is looked at. */
export function place() {
  const row = view.running.peek() ? now.row : looked(), s = stage.peek();
  if (!s || !row?.poses || row.poses.length !== 7 * s.scene.links.length || (placed && row.poses.every((v, i) => Math.abs(v - placed[i]) < SAME))) return;
  placed = row.poses;
  s.stand(row.poses, 0, row.walk);
}
/** A display or a lamp as it is now. */
function show(id) {
  const all = shows.peek(), i = all.findIndex((s) => s.id === id), s = all[i], m = now.shows.get(id), on = stage.peek();
  // Of a device without a board nothing stands anywhere.
  if (!s?.place || !m || !on || s.kind === "sound") return;
  if (s.kind === "display") return void (m.pixels && on.picture(s.place.board, { ...s, ...s.place, wide: m.wide, high: m.high, colours: m.colours, pixels: m.pixels }));
  on.lamp(s.place.board, i, { ...s, ...s.place }, m.amps, m.pixels && [0, 1, 2].map((k) => m.pixels[m.colours === 3 ? k : 0] / 255));
}

function follow() {
  let last = scene.peek();
  effect(() => {
    if (scene() === last) return;
    last = scene();
    placed = null;
    const s = stage.peek();
    s.swap(last);
    if (view.apart.peek()) s.take(view.apart.peek(), true);
    place();
    [...now.shows.keys()].forEach(show);
  });
  effect(() => {
    scene();
    const ids = chosen() ? bodiesOf(chosen()) : [];
    stage.peek().choose(ids, view.alone() && ids.length > 0);
  });
  effect(() => {
    scene();
    const s = stage.peek(), off = new Set([...view.off()].flatMap((name) => shells().get(name) ?? []));
    // On the sheets of a board there is nothing but that.
    if (alone() !== null) s.shape.bodies.forEach((b) => { if (b.board !== alone() || !["board", "part"].includes(b.kind)) off.add(b.id); });
    s.hide(s.shape.bodies.map((b) => b.id).filter((id) => !off.has(id)), false);
    s.hide([...off], true);
  });
  let on = null;
  effect(() => {
    const board = alone(), s = stage.peek();
    if (board === on) return;
    on = board;
    // Together, so that it is where one looks.
    const share = board === null ? view.apart.peek() : 0, was = s.frame_;
    // It may still be on its way there.
    if (s.apart !== share || s.motions.has("apart")) s.take(share, true), s.measures(s.frame_, was);
    s.alone_(board);
    if (board === null) return void s.reset();
    s.face(board, 1);
  });
  effect(() => { scene(); stage.peek().trace(view.board(), alone() !== null && view.tab() === "board" ? view.net() : null); });
  effect(() => { scene(); stage.peek().warm(view.board(), alone() !== null && view.tab() === "heat" ? warmth() : null); });
  effect(() => { const { axis, share } = view.cut(); stage.peek().slice(axis ?? 0, axis === null ? null : share); });
  effect(() => {
    const marks = new Map();
    now.marks()?.beyond.forEach((b, i) => { if (b) marks.set(stage.peek().place[tree().get(joints()[i].of)?.at.link], [0.93, 0.45, 0.1, 0.6]); });
    stage.peek().tell_(marks);
  });
  effect(() => {
    const down = new Set(controls().filter((c) => c.kind === "button" && c.place && controlValue(c) > 0.5).map((c) => c.place.part)), s = stage.peek();
    for (const part of new Set([...s.pressed, ...down])) if (s.pressed.has(part) !== down.has(part)) s.press(part, down.has(part));
  });
  effect(() => { dark(); backdrop(); stage.peek().unlit(); });
  effect(() => { const { resting } = now; stage.peek().rests(resting()); });
  hear((m) => m.is === "show" && show(m.id));
}

// ------------------------------------------------------------------- hands

/** What stands over the picture and goes with it: nodes of the page, and the bodies below each. */
const pins = new Map();
export function pinned(node, bodies) {
  pins.set(node, unseen(bodies));
  leaving(() => pins.delete(node));
  queueMicrotask(() => pins.has(node) && pin(node));
}
function pin(node) {
  const at = stage.peek()?.middleOf(pins.get(node));
  node.hidden = !at;
  if (at) node.style.transform = `translate(${at[0].toFixed(1)}px, ${at[1].toFixed(1)}px)`;
}

/** What somebody holds: a button of the device, or a place on a link. */
let held = null;
const tip = cell(null), cord = cell(null), cursor = cell("");
const reach = { metres: 0, most: 0 };
const hands = {
  drawn() { for (const node of pins.keys()) pin(node); },
  picked(hit) {
    const node = hit && nodeOf(hit), again = node && view.chosen.peek() === node.id;
    const { body } = hit ?? {}, link = body && scene.peek().links[body.link]?.name;
    // What has no name of its own is what it is: `lid`.
    choose(node && !again ? node.id : null, hit && !again ? { kind: body.kind, on: link ? `link ${link}` : "board", at_mm: hit.point.map((v) => Math.round(v * 1e5) / 100) } : null);
  },
  hovered(hit, x, y) {
    const node = hit && nodeOf(hit);
    cursor.set(hit && (node || button(hit)) ? "on" : "");
    tip.set(node ? { name: nodeName(node), x, y } : null);
  },
  takes(hit) {
    const c = button(hit);
    if (c) return (held = { c }), set(c, 1), true;
    // Whoever takes it apart or looks for a part wants to turn it.
    const { links } = scene.peek(), stands = links[hit.link]?.parent == null && links[hit.link]?.moves !== "Free";
    if (!can("hold") || view.apart.peek() > 0.05 || !["run", "plots"].includes(view.tab.peek()) || stands) return false;
    held = { link: hit.link, point: hit.point };
    return true;
  },
  pulled(x, y) {
    if (!held || held.c) return;
    const s = stage.peek();
    if (!held.to) {
      reach.metres = (2 * s.extent().radius) / 1000;
      // At half its length as much as its strongest joint gives: more would only take it apart.
      reach.most = (2 * Math.max(0.5, ...joints.peek().filter((j) => !j.slides).map((j) => j.max_torque ?? 0))) / reach.metres;
      if (!view.running.peek()) run(true);
      cursor.set("held");
      s.hold({ link: held.link });
    }
    held.to = s.reach(x, y, s.on(held.link, held.point)).map((v) => v / 1000);
    tell({ do: "hold", held: { ...held, most: reach.most, reach: reach.metres / 4 } });
    string();
  },
  left() {
    if (held?.c) set(held.c, 0);
    else if (held) tell({ do: "hold", held: null }), stage.peek().hold(null);
    held = null;
    cord.set(null), cursor.set("");
  },
};
/** The line from the place that is held to the hand. */
export function string() {
  const s = stage.peek();
  if (held?.to) cord.set([...s.project(s.on(held.link, held.point)), ...s.project(held.to.map((v) => v * 1000))]);
}

// ------------------------------------------------------------------- the picture on the page

/** Keeps what is looked at out from under the title and the bar, which are as high as their words. A short title in the corner of a wide picture is in nobody's way. What is told there now and then counts for nothing: the
 *  picture would go up and down with it. */
function clears(canvas) {
  const room = canvas.parentElement, all = [".top header", ".top .found", ".bar"].map((name) => room.querySelector(name)).filter(Boolean);
  const looks = () => {
    const { top, bottom, left, width } = room.getBoundingClientRect(), [title, bar] = [".top header", ".bar"].map((name) => room.querySelector(name)?.getBoundingClientRect()), stays = room.querySelector(".top .stays")?.getBoundingClientRect();
    stage.peek().cover(title?.height && (width < 700 || title.right - left > width / 3) ? Math.max(title.bottom, stays?.bottom ?? 0) - top : 0, bar?.height ? bottom - bar.top : 0);
  };
  const seen = new ResizeObserver(looks);
  all.forEach((x) => seen.observe(x));
  looks();
}

export function Picture() {
  const failed = cell(null), there = cell(false), name = () => t("canvas", { name: called(about().name) });
  const canvas = h("canvas", { class: () => `scene ${there() ? "there" : ""} ${cursor()}`, tabindex: 0, role: "application", "aria-label": name });
  // The panel is there before the first picture, which takes longer.
  requestAnimationFrame(() => setTimeout(() => {
    try { stage.set(new Scene(canvas, scene.peek(), hands)); } catch (e) { return console.error(e), failed.set(e.message); }
    follow();
    clears(canvas);
    place();
    [...now.shows.keys()].forEach(show);
    requestAnimationFrame(() => there.set(true));
  }));
  const tipped = () => {
    const at = tip();
    if (!at) return null;
    const node = h("div", { class: "tip" }, at.name);
    // Its width is known once it is there.
    queueMicrotask(() => (node.style.transform = `translate(${Math.min(at.x + 14, canvas.clientWidth - node.offsetWidth - 8)}px, ${at.y + 18}px)`));
    return node;
  };
  return [
    () => (failed() ? h("p", { class: "broken" }, T("no_webgl")) : canvas),
    () => cord() && h("svg", { class: "cord" }, h("line", { x1: cord()[0], y1: cord()[1], x2: cord()[2], y2: cord()[3] }), h("circle", { r: 6, cx: cord()[2], cy: cord()[3] })),
    tipped,
  ];
}
export const Eye = () => [h(Tool, { icon: "less", label: T("farther"), on: () => stage()?.zoom(1.25) }), h(Tool, { icon: "more", label: T("closer"), on: () => stage()?.zoom(0.8) }), h(Tool, { icon: "home", label: T("home"), on: () => stage()?.reset() })];
