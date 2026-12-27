// The page: a machine that one pulls at, sends along its plans and stops. How it moves the engine works out; film.js of
// nihilo-motion draws it.
"use strict";

const { film: FILM, setup: SETUP } = JSON.parse(document.getElementById("data").textContent);
const el = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
};
const number = (v, digits) => v.toFixed(digits).replace(/^-(0(\.0*)?)$/, "$1").replace("-", "\u2212");
const DEGREES = 180 / Math.PI;
const HEAD = 7, LINK = 7, JOINT = 6;

document.documentElement.lang = LANGUAGE === "zh" ? "zh-CN" : "en";
const page = document.getElementById("page");

// ------------------------------------------------------------------- what is there

const canvas = el("canvas", { tabIndex: 0 });
canvas.setAttribute("role", "img");
canvas.setAttribute("aria-label", named(SETUP.machine));
const pulled = filmSvg("svg", { class: "pull" }), cord = filmSvg("line", {}), hand = filmSvg("circle", { r: 6 });
const hint = el("p", { className: "hint", textContent: words("hint") });
const room = el("div", { className: "stage" }, canvas, pulled, hint);
const supply = el("p", { className: "supply" }), slow = el("p", { className: "beyond-note", hidden: true }), beyond = el("p", { className: "beyond-note", hidden: true });
beyond.setAttribute("role", "status");
/** Whoever reads that a joint left its numbers wants to see how. */
beyond.addEventListener("click", () => latest?.[4] >= 0 && choose(latest[4]));

/** The plan that runs, if one does; the goals that somebody has set since. */
let plan = null, running = true, pressed = false, latest = null;
const goals = SETUP.joints.map(() => null);
/** Bits of nh_beyond for each joint since the start, and the joint whose curves are open. */
let left = SETUP.joints.map(() => 0), chosen = null;
let send = () => {};

const buttons = SETUP.plans.map((p) => [p.name, el("button", { type: "button", textContent: named(p.name), onclick: () => start(p.name) })]);
const pause = el("button", { type: "button", onclick: () => run(!running) });
const stop = el("button", { type: "button", className: "stop", onclick: () => press(!pressed) });

const rows = SETUP.joints.map((j, i) => {
  const unit = j.slides ? 1000 : DEGREES;
  const [low, high] = j.range;
  const slider = el("input", { type: "range", min: low * unit, max: high * unit, step: (high - low) * unit / 500, value: j.start * unit });
  slider.setAttribute("aria-label", named(j.name));
  const name = el("button", { type: "button", className: "name", textContent: named(j.name), title: words("look", { joint: named(j.name) }), onclick: () => choose(chosen === i ? null : i) });
  name.setAttribute("aria-expanded", false);
  const value = el("output"), load = el("i"), row = el("div", { className: "joint" }, name, value, slider, el("div", { className: "load" }, load));
  const show = (v) => `${number(v, 1)}${j.slides ? " mm" : "\u00b0"}`;
  slider.addEventListener("input", () => {
    if (plan) (plan = null), goals.fill(null), write();
    goals[i] = slider.valueAsNumber / unit;
    slider.setAttribute("aria-valuetext", show(slider.valueAsNumber));
    order();
  });
  return { row, name, slider, value, load, unit, show };
});

/** Seconds that the curves go back, and what has been in them: time and all numbers of the joints. */
const SPAN = 10;
let past = [];
const WIDE = 300, HIGH = 56;

/** One curve of the joint that is chosen: `at` its place among the numbers of a joint, `limits` within which its numbers were made. */
function curve({ title, unit, digits, at, limits }) {
  const now = el("b"), line = filmSvg("polyline", {}), zero = filmSvg("line", { x1: 0, x2: WIDE });
  const bounds = limits.map((limit) => [limit, filmSvg("line", { x1: 0, x2: WIDE, class: "limit" })]);
  const svg = filmSvg("svg", { viewBox: `0 0 ${WIDE} ${HIGH}`, preserveAspectRatio: "none", role: "img", "aria-label": title }, zero, ...bounds.map((b) => b[1]), line);
  const made = limits.length ? `${words("made", { limit: `${limits[0] === -limits[1] ? "±" : `${number(limits[0], digits)}–`}${number(limits[1], digits)} ${unit}` })}` : "";
  const node = el("figure", {}, el("figcaption", {}, `${title}${made}`, now), svg);
  const draw = (joint) => {
    const values = past.map((p) => p[1][JOINT * joint + at]), end = past.at(-1)?.[0] ?? 0;
    // Every kink of a second is in it, and so are the limits.
    const all = [...values, ...limits, ...(limits[0] > 0 ? [] : [0])], low = Math.min(...all), high = Math.max(...all), room = (high - low || 1) * 0.08;
    const y = (v) => (HIGH * (high + room - v)) / (high - low + 2 * room);
    line.setAttribute("points", past.map((p, k) => `${(WIDE * (1 - (end - p[0]) / SPAN)).toFixed(1)},${y(values[k]).toFixed(1)}`).join(" "));
    for (const [limit, bound] of bounds) bound.setAttribute("y1", y(limit)), bound.setAttribute("y2", y(limit));
    zero.setAttribute("visibility", limits[0] > 0 ? "hidden" : "visible");
    zero.setAttribute("y1", y(0)), zero.setAttribute("y2", y(0));
    now.textContent = values.length ? `${number(values.at(-1), digits)} ${unit}` : "";
  };
  return { node, draw };
}
let curves = [];
const drawer = el("div", { className: "curves" });

/** Opens the curves of a joint under its slider. */
function choose(i) {
  chosen = i;
  rows.forEach((r, k) => r.name.setAttribute("aria-expanded", k === i));
  drawer.remove();
  curves = [];
  if (i !== null) {
    const { slides, within } = SETUP.joints[i], both = (x) => (x > 0 ? [-x, x] : []);
    curves = [
      { title: words(slides ? "force" : "torque"), unit: slides ? "N" : "N m", digits: 2, at: 2, limits: both(within.torque) },
      { title: words("speed"), unit: slides ? "m/s" : "rad/s", digits: 2, at: 1, limits: both(within.speed) },
      { title: words("volts"), unit: "V", digits: 1, at: 5, limits: within.volts[1] > 0 ? within.volts : [] },
    ].map(curve);
    drawer.replaceChildren(...curves.map((c) => c.node), el("p", { textContent: words("span", { seconds: SPAN }) }));
    rows[i].row.append(drawer);
    const group = rows[i].row.closest("details");
    if (group) group.open = true;
    curves.forEach((c) => c.draw(i));
    rows[i].row.scrollIntoView({ block: "nearest" });
  }
  redraw();
}

/** Many joints stand under the first word of their names. */
function listed() {
  if (rows.length <= 12) return rows.map((r) => r.row);
  const groups = new Map();
  SETUP.joints.forEach((j, i) => {
    const word = j.name.includes("_") ? j.name.split("_")[0] : words("others");
    groups.set(word, [...(groups.get(word) ?? []), rows[i].row]);
  });
  return [...groups].map(([word, some]) => el("details", {}, el("summary", { textContent: `${named(word)} (${some.length})` }), ...some));
}

function about() {
  const kinds = new Map(SETUP.joints.map((j) => [`${j.about} ${j.apart}`, j]));
  const one = (j) => el("p", { textContent: `${j.about} ${j.apart === null ? words("unknown") : words("apart", { most: number(j.apart * DEGREES, 2) })}` });
  return el("details", { className: "about" }, el("summary", { textContent: words("about") }), ...[...kinds.values()].map(one), el("p", { textContent: words("stopped") }));
}

const panel = el("div", { className: "panel" },
  el("div", { className: "scroll" }, el("h1", { textContent: named(SETUP.machine) }), supply,
    el("div", { className: "plans" }, ...buttons.map((b) => b[1]), el("button", { type: "button", textContent: words("again"), onclick: () => start(null) }), pause),
    beyond, slow, ...listed(), about()),
  el("div", { className: "foot" }, stop));

function write() {
  for (const [name, b] of buttons) b.setAttribute("aria-pressed", plan === name);
  pause.textContent = words(running ? "pause" : "on");
  stop.textContent = words(pressed ? "release" : "press");
  stop.setAttribute("aria-pressed", pressed);
}

// ------------------------------------------------------------------- what one does

function start(name) {
  plan = name;
  goals.fill(null);
  pressed = false;
  past = [];
  run(true);
  send({ do: "start", plan: name });
}
function run(on) {
  running = on;
  send({ do: "run", on });
  write();
}
function press(yes) {
  pressed = yes;
  // It ends a plan, and whoever lets go of it finds the joints where they are then.
  plan = null;
  goals.fill(null);
  send({ do: "stop", pressed });
  write();
}
let ordered = null;
/** A slider says more than a machine wants to hear. */
function order() {
  ordered ??= setTimeout(() => ((ordered = null), send({ do: "go", goals: [...goals] })), 40);
}

// ------------------------------------------------------------------- the picture

const stage = filmStage(canvas, FILM);
if (!stage) hint.textContent = words("blind"), hint.style.position = "static";
const dark = matchMedia("(prefers-color-scheme: dark)");
const posesOf = (row) => FILM.links.map((_, i) => {
  const at = HEAD + LINK * i;
  return { at: [row[at], row[at + 1], row[at + 2]], turn: [row[at + 3], row[at + 4], row[at + 5], row[at + 6]] };
});
let poses = filmPoses(FILM, filmValues(FILM, FILM.tracks.map(filmTrack), 0));

const skins = (FILM.shapes ?? []).map(filmSkinBall);
const ballsAt = (poses) => FILM.links.flatMap((l, i) => [
  ...l.skins.map((s) => [filmMath.apply(poses[i], filmMath.apply(s.pose, skins[s.shape][0])), skins[s.shape][1]]),
  ...l.solids.map((s) => [filmMath.apply(poses[i], s.pose.at), filmReach(s.shape)]),
]);
const [first, reach] = filmBox(ballsAt(poses));
/** A machine that walks away takes the camera along. */
const goes = FILM.links.findIndex((l) => l.moves === "Free");
const size = (reach || 1) * 1.15;
const camera = { turn: -0.6, tilt: 0.3, far: size / Math.sin(Math.atan(FILM_LENS)), middle: first };

/** Directions of the camera: to the right, up, and back to who looks. */
function axes() {
  const [ct, st, cu, su] = [Math.cos(camera.turn), Math.sin(camera.turn), Math.cos(camera.tilt), Math.sin(camera.tilt)];
  return { right: [ct, st, 0], up: [-st * su, ct * su, cu], back: [st * cu, -ct * cu, su] };
}
const lens = () => { const wide = canvas.width / canvas.height || 1; return { wide, half: FILM_LENS * Math.max(1, 1 / wide) }; };

function view() {
  const { right, up, back } = axes(), { wide, half } = lens();
  const [near, far] = [camera.far / 50, camera.far * 10 + size];
  const row = (axis, s) => [...axis.map((x) => x * s), -filmMath.dot(axis, camera.middle) * s];
  const x = row(right, 1 / (half * wide)), y = row(up, 1 / half), depth = row(back, 1);
  depth[3] -= camera.far;
  const w = depth.map((v) => -v), z = depth.map((v, i) => (-v * (far + near)) / (far - near) - (i === 3 ? (2 * far * near) / (far - near) : 0));
  return [0, 1, 2, 3].flatMap((c) => [x[c], y[c], z[c], w[c]]);
}

/** Where something is on the canvas, in points of the page. */
function project(p) {
  const m = view(), [x, y, , w] = [0, 1, 2, 3].map((r) => m[r] * p[0] + m[r + 4] * p[1] + m[r + 8] * p[2] + m[r + 12]);
  return [((x / w + 1) / 2) * canvas.clientWidth, ((1 - y / w) / 2) * canvas.clientHeight];
}

/** The ray under a place on the canvas. */
function ray(px, py) {
  const { right, up, back } = axes(), { wide, half } = lens();
  const [x, y] = [((2 * px) / canvas.clientWidth - 1) * half * wide, (1 - (2 * py) / canvas.clientHeight) * half];
  return { from: camera.middle.map((m, i) => m + back[i] * camera.far), along: right.map((r, i) => r * x + up[i] * y - back[i]) };
}

/** The link that is hit first, and where, in its own frame. */
function hit(px, py) {
  const { from, along } = ray(px, py), { corners } = stage;
  let best = null, nearest = Infinity;
  for (const b of stage.bodies) {
    if (b.link < 0) continue;
    const pose = filmMath.then(poses[b.link], b.pose), rows = filmMath.rows(pose.turn), away = from.map((x, i) => x - pose.at[i]);
    const back = (v) => [0, 1, 2].map((c) => rows[0][c] * v[0] + rows[1][c] * v[1] + rows[2][c] * v[2]);
    const [ox, oy, oz] = back(away), [dx, dy, dz] = back(along);
    for (let i = b.first * 6, end = (b.first + b.count) * 6; i < end; i += 18) {
      const [ax, ay, az] = [corners[i], corners[i + 1], corners[i + 2]];
      const ux = corners[i + 6] - ax, uy = corners[i + 7] - ay, uz = corners[i + 8] - az, vx = corners[i + 12] - ax, vy = corners[i + 13] - ay, vz = corners[i + 14] - az;
      const px_ = dy * vz - dz * vy, py_ = dz * vx - dx * vz, pz_ = dx * vy - dy * vx, det = ux * px_ + uy * py_ + uz * pz_;
      if (det === 0) continue;
      const tx = ox - ax, ty = oy - ay, tz = oz - az, u = (tx * px_ + ty * py_ + tz * pz_) / det;
      if (u < 0 || u > 1) continue;
      const qx = ty * uz - tz * uy, qy = tz * ux - tx * uz, qz = tx * uy - ty * ux, v = (dx * qx + dy * qy + dz * qz) / det;
      if (v < 0 || u + v > 1) continue;
      const t = (vx * qx + vy * qy + vz * qz) / det;
      if (t > 0 && t < nearest) (nearest = t), (best = { link: b.link, point: filmMath.apply(b.pose, [ox + t * dx, oy + t * dy, oz + t * dz]) });
    }
  }
  return best;
}

/** Links that have no colour of their own, one lighter and one darker, so that a joint is seen between them. Joints in the same
 * place, as in a hip, look alike: their shapes lie in each other. */
const deep = [], place = [];
FILM.links.forEach((l, i) => {
  const same = l.parent != null && (l.moves === "Not" || Math.hypot(...l.pose.at) < 2e-3);
  deep.push(l.parent == null ? 1 : deep[l.parent] + (same ? 0 : 1));
  place.push(same ? place[l.parent] : i);
});

let asked = false;
function draw() {
  asked = false;
  if (!stage) return;
  const scale = Math.min(devicePixelRatio || 1, 2), [w, h] = [canvas.clientWidth, canvas.clientHeight].map((x) => Math.max(1, Math.round(x * scale)));
  if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
  const tones = dark.matches ? ["#aab3bd", "#6f7a86"] : ["#eef1f4", "#8f9aa6"];
  const colours = FILM.links.map((_, i) => tones[deep[i] % 2]), told = new Map();
  if (chosen !== null) told.set(place[SETUP.joints[chosen].link], "#8fbcee");
  SETUP.joints.forEach((j, i) => left[i] && told.set(place[j.link], "#e2812c"));
  if (held) told.set(place[held.link], "#4a90e2");
  // What is to be told goes over a colour that a part has of its own.
  for (const b of stage.bodies) (b.own ??= b.colour ?? ""), (b.colour = told.get(place[b.link]) ?? (b.own || undefined));
  stage.draw(poses, view(), null, camera.middle, dark.matches, colours, null, false, dark.matches ? [0.05, 0.06, 0.07] : [0.76, 0.79, 0.82]);
  if (held) {
    const [a, b] = [project(filmMath.apply(poses[held.link], held.point)), project(held.to)];
    for (const [k, v] of Object.entries({ x1: a[0], y1: a[1], x2: b[0], y2: b[1] })) cord.setAttribute(k, v);
    hand.setAttribute("cx", b[0]), hand.setAttribute("cy", b[1]);
  }
}
const redraw = () => { if (!asked) requestAnimationFrame(draw); asked = true; };

// ------------------------------------------------------------------- hands

/** What somebody holds of the machine: the place on its link, and where he pulls it. */
let held = null;
const fingers = new Map();
/** Where and when a finger came down: one that goes at once and did not move has pointed at something. */
let tapped = null;
/** At half the length of the machine as much as its strongest joint gives: more would only take it apart. */
const most = (2 * Math.max(0.5, ...SETUP.joints.filter((j) => !j.slides).map((j) => j.within.torque))) / size;

function pullTo(px, py) {
  // In the plane through the place that is held, across the view.
  const { from, along } = ray(px, py), { back } = axes(), at = filmMath.apply(poses[held.link], held.point);
  const t = filmMath.dot(at.map((x, i) => x - from[i]), back) / filmMath.dot(along, back);
  held.to = from.map((x, i) => x + t * along[i]);
  send({ do: "hold", held: { ...held, most, reach: size / 4 } });
  redraw();
}
function letGo() {
  if (!held) return;
  held = null;
  pulled.replaceChildren();
  canvas.classList.remove("held");
  send({ do: "hold", held: null });
  redraw();
}
const inside = (e) => { const box = canvas.getBoundingClientRect(); return [e.clientX - box.left, e.clientY - box.top]; };
const turn = (dx, dy) => { camera.turn -= dx; camera.tilt = Math.min(Math.max(camera.tilt + dy, -0.2), 1.5); redraw(); };
const closer = (by) => { camera.far = Math.min(Math.max(camera.far * by, size), size * 40); redraw(); };

canvas.addEventListener("pointerdown", (e) => {
  canvas.setPointerCapture(e.pointerId);
  fingers.set(e.pointerId, inside(e));
  tapped = null;
  if (fingers.size > 1) return letGo();
  const found = stage && hit(...inside(e));
  if (!found) return;
  tapped = { at: inside(e), when: performance.now(), link: found.link };
  held = found;
  pulled.replaceChildren(cord, hand);
  canvas.classList.add("held");
  hint.hidden = true;
  if (!running) run(true);
  pullTo(...inside(e));
});
canvas.addEventListener("pointermove", (e) => {
  const now = inside(e), before = fingers.get(e.pointerId);
  if (!before) return void (e.pointerType === "mouse" && stage && canvas.classList.toggle("on", !!hit(...now)));
  if (fingers.size > 1) {
    const far = () => { const [a, b] = [...fingers.values()]; return Math.hypot(a[0] - b[0], a[1] - b[1]); };
    const was = far();
    fingers.set(e.pointerId, now);
    if (far() > 0) closer(was / far());
    return;
  }
  fingers.set(e.pointerId, now);
  if (held) pullTo(...now);
  else turn((now[0] - before[0]) * 0.008, (now[1] - before[1]) * 0.008);
});
for (const kind of ["pointerup", "pointercancel"]) canvas.addEventListener(kind, (e) => {
  fingers.delete(e.pointerId);
  letGo();
  const now = inside(e);
  if (kind === "pointerup" && tapped && performance.now() - tapped.when < 350 && Math.hypot(now[0] - tapped.at[0], now[1] - tapped.at[1]) < 6) {
    // The joint that moves this link, or what carries it.
    let link = tapped.link, joint = -1;
    for (; link != null && joint < 0; link = FILM.links[link].parent) joint = SETUP.joints.findIndex((j) => j.link === link);
    if (joint >= 0) choose(joint);
  }
  tapped = null;
});
canvas.addEventListener("wheel", (e) => (e.preventDefault(), closer(Math.exp(Math.sign(e.deltaY) * 0.1))), { passive: false });
canvas.addEventListener("keydown", (e) => {
  const act = { ArrowLeft: () => turn(-0.1, 0), ArrowRight: () => turn(0.1, 0), ArrowUp: () => turn(0, -0.1), ArrowDown: () => turn(0, 0.1), "+": () => closer(0.9), "-": () => closer(1.1) }[e.key];
  if (act) e.preventDefault(), act();
});
dark.addEventListener("change", redraw);
new ResizeObserver(redraw).observe(canvas);

// ------------------------------------------------------------------- what the engine tells

let numbersAt = 0;
function hear(m) {
  switch (m.is) {
    case "row": {
      latest = m.row;
      left = m.beyond;
      // Copies of the numbers of the joints alone, some thirty a second.
      if (!(latest[0] - past.at(-1)?.[0] < 0.03)) past.push([latest[0], latest.slice(HEAD + LINK * FILM.links.length)]);
      while (past.length && past[0][0] < latest[0] - SPAN) past.shift();
      poses = posesOf(latest);
      if (goes >= 0) {
        // Slowly, or the picture would sway with every step.
        const middle = filmBox(ballsAt(poses))[0];
        camera.middle = camera.middle.map((x, i) => x + 0.05 * (middle[i] - x));
      }
      // Nobody reads faster than that.
      if (performance.now() - numbersAt > 90) (numbersAt = performance.now()), tellNumbers();
      return redraw();
    }
    case "done": return m.plan === plan && ((plan = null), write());
    case "pace": {
      slow.hidden = m.pace > 0.97 || !running;
      slow.textContent = words("slow", { pace: `${Math.round(m.pace * 100)}%` });
      self.watched.pace = m;
      return;
    }
    case "broken": {
      beyond.hidden = false;
      beyond.textContent = words("broken", { why: m.why });
      self.watched.broken = m.why;
    }
  }
}
function tellNumbers() {
  const [, volts, amps, stopped, who, what, since] = latest;
  // A stop of the plan shows on the button, too.
  if (plan && !!stopped !== pressed) (pressed = !!stopped), write();
  supply.textContent = volts > 0 ? words("supply", { volts: number(volts, 1), amps: number(amps, 1) }) : "";
  beyond.hidden = who < 0;
  if (who >= 0) {
    const by = TEXTS[LANGUAGE].by[what], told = { joint: named(SETUP.joints[who].name), what: by, since: number(since, 2) };
    beyond.textContent = words(by ? "beyond" : "less", told);
  }
  rows.forEach((r, i) => {
    const at = HEAD + LINK * FILM.links.length + JOINT * i, [angle, , , share, warm] = latest.subarray(at, at + JOINT);
    r.value.textContent = r.show(angle * r.unit) + (warm >= 1 ? `  ${words("warm", { k: number(warm, 0) })}` : "");
    r.load.style.transform = `scaleX(${Math.min(share, 1)})`;
    r.row.classList.toggle("beyond", left[i] > 0);
    // Until somebody says where it has to go the slider goes along.
    if (goals[i] === null && document.activeElement !== r.slider) r.slider.value = angle * r.unit;
  });
  if (chosen !== null) curves.forEach((c) => c.draw(chosen));
}

// ------------------------------------------------------------------- beginning

/** The engine in a worker: it goes on while the page draws. */
const inWorker = (code, wasm) => new Promise((done, not) => {
  const worker = new Worker(URL.createObjectURL(new Blob([code], { type: "text/javascript" })));
  let ready = false;
  worker.onerror = (e) => (ready ? hear({ is: "broken", why: e.message }) : not(new Error(e.message)));
  worker.onmessage = ({ data }) => {
    if (data.is === "ready") (ready = true), done((m) => worker.postMessage(m));
    else if (data.is === "broken" && !ready) not(new Error(data.why));
    else hear(data);
  };
  worker.postMessage({ do: "begin", wasm, setup: SETUP });
});
/** Where a page gets no worker, as some do that are opened from a file: the same engine between two pictures. */
const onPage = async (code, wasm) => {
  const url = URL.createObjectURL(new Blob([`${code}\nself.Engine = Engine;`], { type: "text/javascript" }));
  await new Promise((done, not) => document.head.append(Object.assign(document.createElement("script"), { src: url, onload: done, onerror: () => not(new Error("no script")) })));
  const own = new self.Engine(await WebAssembly.compile(wasm), SETUP, hear);
  own.runs = true;
  const beat = setInterval(() => {
    try { own.runs && own.keep(performance.now()); } catch (e) { clearInterval(beat), hear({ is: "broken", why: e.message }); }
  }, 4);
  return (m) => own.does(m);
};

self.watched = { project, poses: () => poses, row: () => latest, setup: SETUP, camera, stage, hit };
(async () => {
  page.append(el("p", { className: "notice", textContent: words("only") }), room, panel);
  write();
  redraw();
  if (!self.WebAssembly) return hear({ is: "broken", why: words("no_wasm") });
  const code = JSON.parse(document.getElementById("engine").textContent), wasm = Uint8Array.from(atob(document.getElementById("module").textContent), (c) => c.charCodeAt(0));
  send = await inWorker(code, wasm).catch((e) => (console.warn(e.message), onPage(code, wasm)));
  // The first plan shows at once what the machine can do.
  start(SETUP.plans[0]?.name ?? null);
})().catch((e) => hear({ is: "broken", why: e.message }));
