// The page around the car: what hands do to it, where the eye goes, and what the page shows of what the car says.
//
// The car's time is that of the clock: each picture gives it the milliseconds since the last one, however long that took.

"use strict";

(async () => {
  const $ = (id) => document.getElementById(id);
  const fail = (text) => { $("broken").textContent = text; $("broken").hidden = false; };
  const still = matchMedia("(prefers-reduced-motion: reduce)"), root = document.documentElement;
  const dark = () => (root.dataset.theme ? root.dataset.theme === "dark" : matchMedia("(prefers-color-scheme: dark)").matches);

  // Inside of another page the way back is that page's.
  if (location.hash === "#in") document.querySelector("header a").remove();
  $("room").classList.toggle("night", dark());
  if (!self.WebAssembly) return fail("这个浏览器不能运行 WebAssembly，换一个新一点的浏览器就能用。");
  if (typeof CarWorld === "undefined" || typeof CarStage === "undefined" || typeof drawSheet === "undefined" || typeof paperStar === "undefined" || typeof CarSound === "undefined") return fail("有文件没有加载下来，请刷新再试一次。");

  const get = async (name, how) => { const r = await fetch(name); if (!r.ok) throw new Error(`${name}: ${r.status}`); return r[how](); };
  const picture = async (name) => {
    const blob = await get(name, "blob");
    try { return await createImageBitmap(blob, { colorSpaceConversion: "none", premultiplyAlpha: "none" }); } catch { return createImageBitmap(blob); }
  };
  let world, stage;
  const canvas = $("desk"), sound = new CarSound();
  try {
    const coming = [get("car.wasm", "arrayBuffer"), get("car-shape.txt", "text"), picture("car-board.webp"), picture("car-board-light.webp"), picture("car-floor-light.webp")];
    // As fine as the screen can show it, and no finer than a phone has room for.
    const paper = drawSheet(SHEET, Math.min(screen.width, screen.height) * (devicePixelRatio || 1) > 1300 && innerWidth > 820 ? 5 : 3.6);
    const [bytes, text, board, boardLight, floorLight] = await Promise.all(coming);
    world = await CarWorld.open(bytes, { seed: 1 + Math.floor(Math.random() * 1e6) });
    const shape = Uint8Array.from(atob(text), (c) => c.charCodeAt(0)).buffer;
    try { stage = new CarStage(canvas, { shape, board, boardLight, floorLight, paper }); } catch (e) { console.error(e); return fail("这个浏览器画不出三维画面（WebGL2），换一个新一点的浏览器就能用。"); }
  } catch (e) { console.error(e); return fail("有文件没有加载下来，请刷新再试一次。"); }
  world.table(DESK.x0 / 1000, DESK.y0 / 1000, DESK.x1 / 1000, DESK.y1 / 1000);

  // -------------------------------------------------------------- what lies on the desk

  const KEY_NAMES = ["up", "down", "left", "right", "go", "clear"], LETTER = { F: "up", B: "down", L: "left", R: "right" };
  const about = (a, z = [0, 0]) => { const [c, s] = [Math.cos(a), Math.sin(a)]; return [c, s, 0, -s, c, 0, z[0], z[1], 1]; };
  const lay = (name, shape, x, y, a, z = 0) => stage.thing(name, shape, { at: [x, y, z], axes: about(a) });
  const PENCIL = [-118, -205, -1.62], ERASER = [-112, -446, -1.2];
  lay("pencil", pencil(), ...PENCIL);
  lay("eraser", eraser(), ...ERASER);
  {
    const rod = ([x, y, a], from, to, wide, high, dark = 1) => ({ from: [x + from * Math.cos(a), y + from * Math.sin(a)], to: [x + to * Math.cos(a), y + to * Math.sin(a)], wide, high, dark });
    stage.rods = [rod(PENCIL, 14, 178, 2.4, 7), rod(ERASER, -14, 14, 7.5, 12)];
  }
  [[SHEET.x1 - 1, SHEET.y1 - 1, 2.36, STUFF.sage], [SHEET.x1 - 1, SHEET.y0 + 1, 0.84, STUFF.rose], [SHEET.x0 + 1, SHEET.y1 - 1, 0.74, STUFF.rose], [SHEET.x0 + 1, SHEET.y0 + 1, 2.30, STUFF.sage]].forEach(([x, y, a, s], i) => { stage.thing(`tape${i}`, tape(46, 15, s), { at: [x, y, 0], axes: about(a), clear: 0.86 }); });

  const star = { x: 200, y: -100, shine: 0, until: 0, held: false, up: 0 };
  const starThing = lay("star", paperStar(37, STUFF.gold), star.x, star.y, 0.3, 0.3);
  const flakes = Array.from({ length: 14 }, (_, i) => Object.assign(stage.thing(`flake${i}`, paperStar(6.5 + (i % 4) * 1.6, [STUFF.gold, STUFF.brick, STUFF.gold, STUFF.sage, STUFF.blue, STUFF.rose][i % 6], 0.3), { clear: 0 }), { life: 0 }));

  // ------------------------------------------------------------------ keys and steps

  const at = world.at, car = stage.car, pressed = {}, steps = [];
  const state = { walking: false, step: -1, lit: null, from: null, plan: [], said: [], ended: 0, asleep: false };
  const shake = (ms) => { try { navigator.vibrate?.(ms); } catch { /* not in this frame */ } };
  const button = (name) => $("pad").querySelector(`[data-key="${name}"]`);

  /** A finger on a key, or off it. */
  function key(name, down) {
    if (!!pressed[name] === down) return;
    $("pad").classList.remove("new");
    pressed[name] = down;
    world.key(name, down);
    sound.key(down);
    button(name).classList.toggle("down", down);
    if (down) shake(9);
  }

  const ARROW = {
    F: "M12 4v16M5 11l7-7 7 7", B: "M12 20V4M5 13l7 7 7-7", L: "M20 19v-5a6 6 0 0 0-6-6H4M10 2L4 8l6 6", R: "M4 19v-5a6 6 0 0 1 6-6h10M14 2l6 6-6 6",
  }, NAME = { F: "前进", B: "后退", L: "左转", R: "右转" };
  const row = $("steps"), says = (text, bad = false) => { $("says").textContent = text; $("says").classList.toggle("bad", bad); };
  function showSteps() {
    while (row.children.length > steps.length) row.lastChild.remove();
    for (let i = row.children.length; i < steps.length; i++) {
      const li = document.createElement("li");
      li.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${ARROW[steps[i]]}"/></svg>`;
      li.setAttribute("aria-label", NAME[steps[i]]);
      row.append(li);
    }
    // As large as there is room for: in one line, in two, and only then does the row scroll.
    const room = row.parentElement.clientWidth - 130, n = steps.length, one = Math.floor(room / Math.max(n, 1)) - 2, two = Math.floor(room / Math.ceil(n / 2)) - 2, wide = innerWidth > 820;
    row.style.setProperty("--chip", `${one >= 24 ? Math.min(one, wide ? 34 : 27) : two >= 18 ? Math.min(two, wide ? 27 : 21) : 25}px`);
    row.classList.toggle("two", one < 24 && two >= 18);
    row.scrollLeft = 1e6;
  }
  /** Marks what is done, what is being walked, and where it stopped. */
  function mark(done, now = -1, bad = -1) {
    [...row.children].forEach((li, i) => { li.className = i === now ? "now" : i === bad ? "bad" : i < done ? "done" : ""; });
    const li = row.children[Math.max(now, bad, 0)];
    if (li && (now >= 0 || bad >= 0)) { const to = li.offsetLeft - row.offsetLeft - row.clientWidth / 2 + 13; if (Math.abs(row.scrollLeft - to) > row.clientWidth / 3) row.scrollTo({ left: to, behavior: still.matches ? "auto" : "smooth" }); }
  }

  const WHY = { "key": "停下来了", "edge of the table": "到桌边了，停下", "not on the table": "被拿起来了", "a wheel is held": "轮子被捏住了", "charger": "插着充电线，不走", "battery empty": "没电了", "not still": "它在晃，放稳再试", "lost count of a wheel": "轮子打滑了", "turned the wrong way": "轮子转反了" };
  function hear(line) {
    state.said.push(line);
    if (state.said.length > 200) state.said.shift();
    let m;
    if ((m = line.match(/^\+([FBLR]) (\d+)$/))) {
      steps.length = Math.min(steps.length, +m[2] - 1);
      steps.push(m[1]);
      showSteps(); mark(0);
      says(steps.length === 64 ? "六十四步，记满了" : "");
    } else if ((m = line.match(/^go (\d+)$/))) {
      Object.assign(state, { walking: true, step: -1, from: { x: at.x * 1000, y: at.y * 1000, yaw: at.yaw } });
      state.plan = plan(state.from, steps);
      mark(0); says("");
      $("room").classList.add("drives");
    } else if (/^done \d+$/.test(line)) {
      Object.assign(state, { walking: false, ended: performance.now() });
      mark(steps.length);
      if (Math.hypot(at.x * 1000 - star.x, at.y * 1000 - star.y) < 62) found(); else says("走完了");
    } else if ((m = line.match(/^stop (\d+): (.*)$/))) {
      Object.assign(state, { walking: false, ended: performance.now() });
      mark(+m[1], -1, +m[1]);
      // Its eyes see no desk: in a hand, or because it was put down too close to the edge.
      says(m[2] === "not on the table" && !at.lifted ? "离桌边太近了，挪开一点" : WHY[m[2]] ?? "它糊涂了，放好再试", true);
    } else if (line === "cleared") { steps.length = 0; showSteps(); says("按箭头，再按开始"); }
    else if (line === "ready") { steps.length = 0; showSteps(); says("按箭头，再按开始"); }
    else if (line === "off") {
      state.walking = false;
      // At the charger it only sleeps, and still has its steps.
      if (wire.on) says("它睡着了，按哪个键都会醒"); else { steps.length = 0; showSteps(); says("它关机了，按开始叫醒它"); }
      state.asleep = true;
    } else if ((m = line.match(/^unplugged, steps: (\d+)$/))) { steps.length = Math.min(steps.length, +m[1]); showSteps(); mark(0); says(""); }
    else if (line === "full") says("六十四步，记满了");
    else if (line === "no steps") says("还没有箭头");
  }

  /** Where the steps lead from a pose: the pose after each, and never beyond the desk. */
  function plan({ x, y, yaw }, list) {
    const out = [{ x, y, yaw }];
    for (const s of list) {
      if (s === "L") yaw += Math.PI / 2; else if (s === "R") yaw -= Math.PI / 2;
      else { const d = s === "F" ? 100 : -100; x = clamp(x + d * Math.cos(yaw), DESK.x0 + 45, DESK.x1 - 45); y = clamp(y + d * Math.sin(yaw), DESK.y0 + 45, DESK.y1 - 45); }
      out.push({ x, y, yaw });
    }
    return out;
  }

  // ----------------------------------------------------------------------- the star

  function found() {
    says("找到星星了");
    star.until = performance.now() + 3200;
    sound.paper();
    if (still.matches) return;
    flakes.forEach((f, i) => {
      const a = (i / flakes.length) * 2 * Math.PI + Math.random() * 0.4, out = 70 + Math.random() * 25;
      Object.assign(f, { life: 1, wait: i * 0.035, place: [star.x + out * Math.cos(a), star.y + out * Math.sin(a), 3], speed: [Math.cos(a) * (70 + 90 * Math.random()), Math.sin(a) * (70 + 90 * Math.random()), 330 + 170 * Math.random()], spin: [Math.random() * 6, Math.random() * 6, Math.random() * 6], turn: [3 + 6 * Math.random(), 3 + 6 * Math.random(), 2 * Math.random()], lies: 0 });
    });
  }
  function fly(dt) {
    let busy = false;
    for (const f of flakes) {
      if (f.life <= 0) continue;
      busy = true;
      if ((f.wait -= dt) > 0) continue;
      const [vx, vy, vz] = f.speed, air = Math.exp(-dt * 1.6);
      if (f.place[2] > 0.6 || vz > 0) {
        // Paper falls slowly and sways.
        f.speed = [vx * air + Math.sin(f.spin[0] * 1.7) * 60 * dt, vy * air + Math.cos(f.spin[1] * 1.3) * 60 * dt, Math.max(vz - 900 * dt, -150)];
        f.place = V3.add(f.place, f.speed, dt);
        f.spin = f.spin.map((v, k) => v + f.turn[k] * dt);
        const over = f.place[0] < DESK.x0 || f.place[0] > DESK.x1 || f.place[1] < DESK.y0 || f.place[1] > DESK.y1;
        if (f.place[2] <= 0.6 && !over) (f.place[2] = 0.6), (f.speed = [0, 0, 0]), (f.spin = [0, 0, f.spin[2]]);
        if (f.place[2] < -200) f.life = 0;
      } else if ((f.lies += dt) > 2.6) f.life -= dt / 0.8;
      const [a, b, c] = f.spin, [ca, sa, cb, sb, cc, sc] = [Math.cos(a), Math.sin(a), Math.cos(b), Math.sin(b), Math.cos(c), Math.sin(c)];
      Object.assign(f, { at: f.place, axes: [cb * cc, ca * sc + sa * sb * cc, sa * sc - ca * sb * cc, -cb * sc, ca * cc - sa * sb * sc, sa * cc + ca * sb * sc, sb, -sa * cb, ca * cb], clear: clamp(f.life, 0, 1) });
    }
    for (const f of flakes) if (f.life <= 0 && f.clear) (f.clear = 0), (busy = true);
    return busy;
  }

  // ------------------------------------------------------------------------ the hand

  const hand = { on: false, down: false, x: 0, y: 0, yaw: 0, atX: 0, atY: 0, atYaw: 0, lift: 0, speed: 0, by: null, lean: [0, 0] };
  /** Wheels and foot stay above the desk. */
  function within(x, y, yaw) {
    const [c, s] = [Math.cos(yaw), Math.sin(yaw)], feet = [[0, 80], [0, -80], [-42, 0], [24, 0]].map(([u, v]) => [c * u - s * v, s * u + c * v]);
    const lo = [0, 1].map((k) => Math.min(...feet.map((f) => f[k]))), hi = [0, 1].map((k) => Math.max(...feet.map((f) => f[k])));
    return [clamp(x, DESK.x0 - lo[0], DESK.x1 - hi[0]), clamp(y, DESK.y0 - lo[1], DESK.y1 - hi[1])];
  }
  function take() {
    if (hand.on && !hand.down) return;
    if (!hand.on) Object.assign(hand, { x: car.x, y: car.y, yaw: car.yaw, atX: car.x, atY: car.y, atYaw: car.yaw });
    Object.assign(hand, { on: true, down: false });
    world.lift(true);
    sound.take(); shake(8);
    $("lift").textContent = "放下来";
    $("lift").setAttribute("aria-pressed", true);
  }
  /** Down again: onto the next square and the next right angle, if they are near. */
  function letGo() {
    if (!hand.on || hand.down) return;
    const right = (Math.round(hand.yaw / (Math.PI / 2)) * Math.PI) / 2, onSheet = hand.x > SHEET.x0 - 10 && hand.x < SHEET.x1 + 10 && hand.y > SHEET.y0 - 10 && hand.y < SHEET.y1 + 10;
    if (Math.abs(hand.yaw - right) < 0.4) hand.yaw = right;
    if (onSheet) {
      const [i, j] = [clamp(Math.round(hand.x / 100), ...SHEET.rows), clamp(Math.round(hand.y / 100), ...SHEET.columns)];
      if (Math.hypot(hand.x - 100 * i, hand.y - 100 * j) < 48) [hand.x, hand.y] = [100 * i, 100 * j];
    }
    [hand.x, hand.y] = within(hand.x, hand.y, hand.yaw);
    hand.down = true;
    $("lift").textContent = "拿起来";
    $("lift").setAttribute("aria-pressed", false);
  }
  const turnHand = (by) => { if (hand.on && !hand.down) (hand.yaw += by), ([hand.x, hand.y] = within(hand.x, hand.y, hand.yaw)); };

  /** What the hand does in this picture. */
  function carry(dt) {
    if (!hand.on) return;
    const f = hand.by;
    if (f && !hand.down) { const g = stage.ground(...f.at, f.z + hand.lift); if (g) [hand.x, hand.y] = within(g[0] + f.off[0], g[1] + f.off[1], hand.yaw); }
    const before = [hand.atX, hand.atY];
    hand.atX = ease(hand.atX, hand.x, 0.055, dt); hand.atY = ease(hand.atY, hand.y, 0.055, dt); hand.atYaw = ease(hand.atYaw, hand.yaw, 0.07, dt);
    const near = Math.hypot(hand.atX - hand.x, hand.atY - hand.y) < 1.5 && Math.abs(hand.atYaw - hand.yaw) < 0.02;
    const to = hand.down && near ? 0 : HIGH;
    for (let left = dt; left > 0; left -= 0.004) { const h = Math.min(left, 0.004); hand.speed += ((to - hand.lift) * (to ? 420 : 900) - hand.speed * (to ? 30 : 44)) * h; hand.lift = Math.max(hand.lift + hand.speed * h, 0); }
    // It hangs behind the hand a little.
    const [vx, vy] = [(hand.atX - before[0]) / Math.max(dt, 1e-3), (hand.atY - before[1]) / Math.max(dt, 1e-3)], [c, s] = [Math.cos(hand.atYaw), Math.sin(hand.atYaw)], share = Math.min(hand.lift / HIGH, 1);
    hand.lean[0] = ease(hand.lean[0], clamp(-(c * vx + s * vy) * 0.00022, -0.16, 0.16) * share, 0.09, dt);
    hand.lean[1] = ease(hand.lean[1], clamp((c * vy - s * vx) * 0.00022, -0.16, 0.16) * share, 0.09, dt);
    if (hand.down && near && hand.lift < 0.8) {
      world.place(hand.x / 1000, hand.y / 1000, hand.yaw);
      world.lift(false);
      sound.put(); shake(10);
      Object.assign(hand, { on: false, down: false, lift: 0, speed: 0, lean: [0, 0] });
      breakLine();
    } else world.place(hand.atX / 1000, hand.atY / 1000, hand.atYaw);
  }

  /** A clothes peg holds a wheel. */
  const grip = { side: null, shown: 0 };
  function hold(side, on) {
    if (on === (grip.side !== null)) return;
    world.hold(on ? side : grip.side, on);
    grip.side = on ? side : null;
    if (on) grip.last = side;
    sound.peg(); shake(on ? 14 : 6);
    $("hold").classList.toggle("busy", on);
  }
  const pegOpen = stage.thing("peg", peg(26.5), { clear: 0 });

  /** The charging cable. */
  const wire = { on: false, out: 1, told: false, drawn: "" };
  function plugIn(on) {
    if (wire.on === on) return;
    wire.on = on;
    if (!on) (world.charger(false)), (wire.told = false);
    sound.plug(on);
    $("cable").textContent = on ? "拔充电线" : "插充电线";
    $("cable").setAttribute("aria-pressed", on);
    says(on ? "在充电" : steps.length ? "" : at.awake ? "按箭头，再按开始" : "它关机了，按开始叫醒它");
  }
  const plugThing = stage.thing("plug", plug(), { clear: 0 }), cableThing = stage.thing("cable", cable([[0, 0, 0], [1, 0, 0]]), { clear: 0 });
  function drawCable() {
    const shown = wire.on || wire.out < 1;
    if (!shown) { if (plugThing.clear) (plugThing.clear = cableThing.clear = 0), stage.band("cable"), stage.band("plug"), (stage.dirty = true); return; }
    const now = [car.x, car.y, car.yaw, car.lift, car.pitch, car.roll, wire.out].map((v) => v.toFixed(2)).join();
    if (now === wire.drawn) return;
    wire.drawn = now;
    const { axes: m } = stage.pose(), mouth = stage.onDesk(onCar([50, 120.4 + wire.out * 46, 1.6])), fwd = [m[0], m[1], m[2]];
    // The cable comes over the far edge of the desk, between the drawings.
    const side = [m[3], m[4], m[5]], end = [DESK.x1, clamp(car.y - 45, DESK.y0 + 120, DESK.y1 - 120), 1.8], back = V3.add(mouth, V3.add(fwd, [0, 0, 0]), 21), aim = V3.dot(V3.unit([end[0] - back[0], end[1] - back[1], 0]), fwd), way = [V3.add(mouth, fwd, 20.6), V3.add(back, fwd, 9)];
    const low = (p, z = 1.8) => [p[0], p[1], z], hand_ = V3.dot([end[0] - car.x, end[1] - car.y, 0], side) > 0 ? 1 : -1;
    way.push(low(V3.add(back, fwd, 34), Math.max(1.8, mouth[2] * 0.25)));
    if (aim < 0.45) way.push(low(V3.add(V3.add(back, fwd, 52), side, hand_ * 52)), low(V3.add(V3.add(back, fwd, 10), side, hand_ * 128)));
    if (aim < -0.5) way.push(low(V3.add(V3.add([car.x, car.y, 0], fwd, 10), side, hand_ * 150)));
    // A cable that lies on a desk is never quite straight.
    const a = way.at(-1), to = [end[0] - 42 - a[0], end[1] + 12 - a[1]];
    for (const [part, off] of [[0.34, 0.075], [0.7, -0.05]]) way.push([a[0] + to[0] * part - to[1] * off, a[1] + to[1] * part + to[0] * off, 1.8]);
    way.push([end[0] - 42, end[1] + 12, 1.8], [end[0] + 1.5, end[1], 1.6], [end[0] + 9, end[1] - 1, -16], [end[0] + 12, end[1] - 6, -120], [end[0] + 10, end[1] - 10, -420]);
    const smooth = smoothWay(way, 8), shade = (p) => [p[0] - (stage.key[0] / stage.key[2]) * p[2], p[1] - (stage.key[1] / stage.key[2]) * p[2]];
    for (const p of smooth) if (p[0] < DESK.x1 + 1) p[2] = Math.max(p[2], 1.8); // and does not dip into it
    stage.thing("cable", cable(smooth), { clear: 1 });
    Object.assign(plugThing, { at: mouth, axes: m, clear: 1 });
    stage.band("cable", smooth.filter((p) => p[2] > -1 && p[2] < 60).map(shade), 8.5, [0, 0, 0, 0.3], 1);
    stage.band("plug", [mouth, V3.add(mouth, fwd, 22)].map(shade), 18, [0, 0, 0, 0.32], 1);
  }

  // ------------------------------------------------------------- the way it has gone

  const ink = { on: true, pieces: 0, points: [] };
  const breakLine = () => { if (ink.points.length > 1) ink.pieces++; ink.points = []; };
  function drawLine() {
    if (!ink.on || hand.on) return;
    const last = ink.points.at(-1), p = [car.x, car.y];
    if (last && Math.hypot(p[0] - last[0], p[1] - last[1]) < 2.5) return;
    ink.points.push(p);
    stage.band(`way${ink.pieces}`, ink.points, 2.6, [...lin("#c4452c"), 0.82]);
    if (ink.points.length > 60) (ink.pieces++, (ink.points = [p]));
  }
  function wipeLine() { for (let i = 0; i <= ink.pieces; i++) stage.band(`way${i}`); ink.pieces = 0; ink.points = []; }

  // ------------------------------------------------------------------------ the eye

  const HOME = { turn: -0.3, tilt: 0.94 };
  const eye = { turn: HOME.turn, tilt: HOME.tilt, zoom: 1, close: false, turnTo: HOME.turn, tiltTo: HOME.tilt, zoomTo: 1, x: 0, y: 0, z: 14, share: 1, spin: 0, slow: 0, speed: 0 };
  /** Pixels for a millimetre, so that the car is large and what lies ahead of it is in the picture. */
  function frame() {
    const [wide, high] = [canvas.clientWidth, canvas.clientHeight], tall = wide / high < 1.15;
    return tall ? { share: Math.min((wide * 0.55) / 156, high / 300), ahead: Math.min(0.235 * high, 118) / Math.min((wide * 0.55) / 156, high / 300), tall } : { share: Math.max(Math.min(high / 262, wide / 380), Math.min(wide / 540, high / 215)), ahead: 34, tall }; // the paper reaches under the words
  }
  function look(dt, now) {
    const f = frame(), forth = [Math.cos(eye.turn), Math.sin(eye.turn)];
    let share = f.share * eye.zoomTo, [x, y, z, slow] = [car.x + f.ahead * forth[0], car.y + f.ahead * forth[1], 14, 0.32];
    const goal = state.plan.at(-1), after = now - state.ended;
    if (eye.close) {
      // The keys, large enough for a finger.
      const p = stage.onDesk(onCar([51, 92, 3]));
      [x, y, z] = p;
      share = Math.min(canvas.clientWidth / 96, canvas.clientHeight / 78) * eye.zoomTo;
      slow = 0.2;
    } else if (goal && (state.walking || after < 1500) && eye.zoomTo < 1.7) {
      // The car and where it goes, both in the picture: from as far off as that takes.
      const [gx, gy] = [goal.x - car.x, goal.y - car.y], ahead = gx * forth[0] + gy * forth[1], aside = gx * forth[1] - gy * forth[0], part = Math.min(0.5, 150 / Math.max(Math.hypot(gx, gy), 1));
      share = Math.max(Math.min(share, canvas.clientWidth / (Math.abs(aside) + 200), (0.92 * canvas.clientHeight) / (Math.abs(ahead) * 0.8 + 190)), 0.62 * share);
      const lead = 1 - part * (f.tall ? 0.75 : 0.5);
      x = car.x + gx * part + f.ahead * forth[0] * lead;
      y = car.y + gy * part + f.ahead * forth[1] * lead;
      slow = 0.75;
    } else if (now - state.ended < 4000) slow = 0.6;
    if (hand.on) slow = 0.5;
    // The desk stays in the picture.
    if (!eye.close) (x = clamp(x, DESK.x0 + 50, DESK.x1 + 10)), (y = clamp(y, DESK.y0 + 45, DESK.y1 - 45));
    const s = eye.slow || slow;
    if (hand.on && hand.by) {
      // While a finger drags the car the picture stands still, until the car comes near its edge.
      const [px, py, size] = stage.where([car.x, car.y, 30]), [wide, high] = [canvas.clientWidth, canvas.clientHeight], [mx, my] = [Math.min(80 * size, wide * 0.24), Math.min(62 * size, high * 0.22)];
      const right = Math.max(px - wide + mx, 0) - Math.max(mx - px, 0), down = Math.max(py - high + my, 0) - Math.max(my - py, 0);
      [x, y] = [eye.x + (0.7 * (forth[1] * right - forth[0] * down * 1.3)) / size, eye.y + (0.7 * (-forth[0] * right - forth[1] * down * 1.3)) / size];
      x = clamp(x, DESK.x0 + 60, DESK.x1 - 20); y = clamp(y, DESK.y0 + 110, DESK.y1 - 110);
      share = eye.share;
    }
    eye.x = ease(eye.x, x, s, dt); eye.y = ease(eye.y, y, s, dt); eye.z = ease(eye.z, z, s, dt);
    eye.share = Math.exp(ease(Math.log(eye.share), Math.log(share), s * 0.9, dt));
    if (Math.abs(eye.spin) > 1e-4) eye.spin *= Math.exp(-dt * 5); else eye.spin = 0;
    eye.turn = ease(eye.turn, eye.turnTo, eye.slow || 0.08, dt);
    eye.tilt = ease(eye.tilt, eye.tiltTo, eye.slow || 0.08, dt);
    const v = stage.view, was = [v.x, v.y, v.z, v.turn, v.tilt, v.share].join();
    // What is nearly there is there: else pictures would never stop.
    const snap = (a, b, e) => (Math.abs(a - b) < e ? b : a);
    [eye.x, eye.y, eye.z, eye.turn, eye.tilt, eye.share] = [snap(eye.x, x, 0.02), snap(eye.y, y, 0.02), snap(eye.z, z, 0.02), snap(eye.turn, eye.turnTo, 2e-4), snap(eye.tilt, eye.tiltTo, 2e-4), snap(eye.share, share, share * 2e-4)];
    if (eye.slow && eye.turn === eye.turnTo && eye.share === share) eye.slow = 0;
    eye.speed = ((Math.hypot(eye.x - v.x, eye.y - v.y) + 250 * (Math.abs(eye.turn - v.turn) + Math.abs(eye.tilt - v.tilt) + Math.abs(Math.log(eye.share / v.share)))) * eye.share) / Math.max(dt, 1e-3); // dots of the page in a second
    Object.assign(v, { x: eye.x, y: eye.y, z: eye.z, turn: eye.turn, tilt: eye.tilt, share: eye.share });
    if (was !== [v.x, v.y, v.z, v.turn, v.tilt, v.share].join()) stage.dirty = true;
  }
  /** Close to the keys of the car. */
  const closer = () => { Object.assign(eye, { close: true, zoomTo: 1, turnTo: car.yaw + Math.atan2(Math.sin(eye.turnTo - car.yaw), Math.cos(eye.turnTo - car.yaw)) * 0.35, tiltTo: 1.12 }); };
  const home = () => Object.assign(eye, { turnTo: HOME.turn + Math.round((eye.turnTo - HOME.turn) / (2 * Math.PI)) * 2 * Math.PI, tiltTo: HOME.tilt, zoomTo: 1, close: false });
  const nearer = (by) => { eye.zoomTo = clamp(eye.zoomTo * by, eye.close ? 0.35 : 0.5, eye.close ? 1.8 : 5); eye.slow = 0; };

  // --------------------------------------------------------------- what a finger finds

  function pick(px, py, coarse) {
    const { from, to } = stage.ray(px, py), { axes: m, at: o } = stage.pose(), into = (v) => [0, 1, 2].map((k) => m[3 * k] * v[0] + m[3 * k + 1] * v[1] + m[3 * k + 2] * v[2]);
    const p = into(V3.add(from, o, -1)), d = into(to);
    // Keys: only when they are large enough to be hit.
    const size = stage.where(stage.onDesk(onCar([51, 93, 4])))[2];
    if (size * 6.2 > (coarse ? 17 : 10)) {
      const n = [-Math.sin(LEAN), 0, Math.cos(LEAN)], top = onCar([50, 60, 3.6]), s = V3.dot(V3.add(top, p, -1), n) / V3.dot(d, n), hit = V3.add(p, d, s);
      let best = null;
      for (const [name, [x, y]] of Object.entries(KEYS_AT)) { const c = onCar([x, y, 3.6]), r = Math.hypot(hit[0] - c[0], hit[1] - c[1]); if (r < Math.max(3.6, Math.min(20 / size, 5.4)) && (!best || r < best.r)) best = { r, name }; }
      if (best) return { what: "key", name: best.name };
    }
    const found = [];
    for (const [side, sign] of [["left", 1], ["right", -1]]) {
      // A drum around the axle: its tread, or one of its faces.
      const a = d[0] * d[0] + d[2] * d[2], z = p[2] - AXLE, b = p[0] * d[0] + z * d[2], c = p[0] * p[0] + z * z - 33 * 33, q = b * b - a * c, inside = (s) => { const y = sign * (p[1] + d[1] * s); return y > 51 && y < 79; };
      if (q > 0) { const s = (-b - Math.sqrt(q)) / a; if (inside(s)) found.push([s, { what: "wheel", side }]); }
      for (const y of [51, 79]) { const s = (sign * y - p[1]) / d[1], [u, w] = [p[0] + d[0] * s, z + d[2] * s]; if (s > 0 && u * u + w * w < 33 * 33) found.push([s, { what: "wheel", side }]); }
    }
    const box = (lo, hi) => { let [near, far] = [0, 1e9]; for (let k = 0; k < 3; k++) { const [a, b] = [(lo[k] - p[k]) / d[k], (hi[k] - p[k]) / d[k]]; near = Math.max(near, Math.min(a, b)); far = Math.min(far, Math.max(a, b)); } return near < far ? near : null; };
    for (const [lo, hi] of [[[-66, -52, 6], [64, 52, 26]], [[-66, -50, 6], [14, 50, 46]]]) { const s = box(lo, hi); if (s !== null) found.push([s, { what: "car" }]); }
    if (found.length) return found.sort((a, b) => a[0] - b[0])[0][1];
    const g = stage.ground(px, py);
    if (g && Math.hypot(g[0] - star.x, g[1] - star.y) < 36) return { what: "star" };
    return { what: "desk" };
  }

  const fingers = new Map();
  let tapped = { time: 0 };
  const spot = (e) => { const r = canvas.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
  /** Fingers together: how far apart, and the angle between them. */
  const pair = () => { const [a, b] = [...fingers.values()].map((f) => f.at); return { apart: Math.hypot(a[0] - b[0], a[1] - b[1]), angle: Math.atan2(b[1] - a[1], b[0] - a[0]) }; };
  let two = null;

  canvas.addEventListener("pointerdown", (e) => {
    if (e.button) return;
    canvas.setPointerCapture(e.pointerId);
    $("room").classList.add("drives");
    const here = spot(e), f = { at: here, first: here, time: performance.now(), ...pick(...here, e.pointerType === "touch") };
    if (fingers.size) { // a second one turns the car in the hand, or brings the desk nearer
      fingers.set(e.pointerId, { ...f, what: "second" });
      two = pair();
      const first = [...fingers.values()][0];
      if (first.what === "car" && !first.lifted) first.what = "desk";
      return;
    }
    fingers.set(e.pointerId, f);
    eye.slow = 0;
    if (f.what === "key") key(f.name, true);
    else if (f.what === "wheel") f.timer = setTimeout(() => { f.holds = true; hold(f.side, true); }, 90);
    else if (f.what === "car") {
      const z = 26, g = stage.ground(...here, z);
      f.off = g ? [car.x - g[0], car.y - g[1]] : [0, 0];
      f.z = z;
      f.timer = setTimeout(() => lift(f), 170);
    } else if (f.what === "star") { const g = stage.ground(...here); f.off = [star.x - g[0], star.y - g[1]]; star.held = true; sound.paper(); stage.dirty = true; }
  });
  function lift(f) { if (f.lifted) return; f.lifted = true; hand.by = f; take(); }
  canvas.addEventListener("pointermove", (e) => {
    const f = fingers.get(e.pointerId), here = spot(e);
    if (!f) { if (e.pointerType === "mouse") canvas.dataset.over = pick(...here, false).what; return; }
    const [dx, dy] = [here[0] - f.at[0], here[1] - f.at[1]], far = Math.hypot(here[0] - f.first[0], here[1] - f.first[1]);
    f.at = here;
    if (fingers.size >= 2) {
      const now = pair(), first = [...fingers.values()][0];
      let turn = now.angle - two.angle;
      turn = Math.atan2(Math.sin(turn), Math.cos(turn));
      if (first.lifted) turnHand(-turn);
      else { if (two.apart > 10) nearer(now.apart / two.apart); eye.turnTo += turn; }
      two = now;
      if (!first.lifted) return;
    }
    if (f.what === "wheel" && !f.holds && far > 9) { clearTimeout(f.timer); f.what = "car"; const g = stage.ground(...f.first, 30); f.off = g ? [car.x - g[0], car.y - g[1]] : [0, 0]; f.z = 30; lift(f); }
    if (f.what === "car") {
      if (!f.lifted && far > 7) clearTimeout(f.timer), lift(f);
    } else if (f.what === "star") { const g = stage.ground(...here); if (g) [star.x, star.y] = [clamp(g[0] + f.off[0], SHEET.x0 + 12, SHEET.x1 - 12), clamp(g[1] + f.off[1], SHEET.y0 + 12, SHEET.y1 - 12)]; stage.dirty = true; }
    else if (f.what === "desk") { eye.turnTo -= dx * 0.0065; eye.tiltTo = clamp(eye.tiltTo + dy * 0.005, 0.3, 1.5); }
  });
  const leave = (e) => {
    const f = fingers.get(e.pointerId);
    if (!f) return;
    fingers.delete(e.pointerId);
    two = fingers.size >= 2 ? pair() : null;
    clearTimeout(f.timer);
    if (f.what === "key") key(f.name, false);
    if (f.holds) hold(null, false);
    if (f.lifted) (hand.by = null), letGo();
    if (f.what === "star") { star.held = false; [star.x, star.y] = [100 * clamp(Math.round(star.x / 100), ...SHEET.rows), 100 * clamp(Math.round(star.y / 100), ...SHEET.columns)]; sound.paper(); stage.dirty = true; }
    // Twice on the car: close to its keys, and back.
    const now = performance.now(), short = now - f.time < 260 && Math.hypot(f.at[0] - f.first[0], f.at[1] - f.first[1]) < 9;
    if (short && f.what !== "key" && f.what !== "second" && e.type === "pointerup") {
      if (now - tapped.time < 380 && Math.hypot(f.at[0] - tapped.at[0], f.at[1] - tapped.at[1]) < 34) { if (f.what === "desk" || f.what === "star" || eye.close) home(); else closer(); tapped = { time: 0 }; }
      else tapped = { time: now, at: f.at };
    }
  };
  for (const kind of ["pointerup", "pointercancel", "lostpointercapture"]) canvas.addEventListener(kind, leave);
  canvas.addEventListener("wheel", (e) => { e.preventDefault(); if (hand.on && !hand.down) turnHand(-Math.sign(e.deltaY) * (Math.PI / 12)); else nearer(Math.exp(-clamp(e.deltaY, -120, 120) * 0.0016)); }, { passive: false });
  canvas.addEventListener("contextmenu", (e) => e.preventDefault());
  canvas.addEventListener("mousedown", (e) => e.preventDefault()); // the keyboard stays with the car, and no frame around the picture

  // -------------------------------------------------------------------- the controls

  // Whoever clicks with a mouse goes on with the keyboard: the keys stay with the car.
  for (const b of document.querySelectorAll(".hands button")) b.addEventListener("mousedown", (e) => e.preventDefault());
  for (const b of $("pad").children) {
    const name = b.dataset.key;
    b.addEventListener("pointerdown", (e) => { if (e.button) return; stopRun(); b.setPointerCapture(e.pointerId); key(name, true); });
    for (const kind of ["pointerup", "pointercancel", "lostpointercapture"]) b.addEventListener(kind, () => key(name, false));
    b.addEventListener("keydown", (e) => { if (e.key === " " || e.key === "Enter") { e.preventDefault(); e.stopPropagation(); if (!e.repeat) stopRun(), key(name, true); } });
    b.addEventListener("keyup", (e) => { if (e.key === " " || e.key === "Enter") e.stopPropagation(), key(name, false); });
    b.addEventListener("blur", () => key(name, false));
    b.addEventListener("contextmenu", (e) => e.preventDefault());
  }
  const BY_KEY = { ArrowUp: "up", ArrowDown: "down", ArrowLeft: "left", ArrowRight: "right", Enter: "go", Backspace: "clear" };
  const elsewhere = () => { const n = document.activeElement; return n && n !== document.body && n !== canvas && (n.tagName === "BUTTON" || n.tagName === "SUMMARY" || n.tagName === "A"); };
  const inSight = () => canvas.getBoundingClientRect().bottom > 60;
  addEventListener("keydown", (e) => {
    if (e.ctrlKey || e.metaKey || e.altKey || !inSight()) return;
    const name = BY_KEY[e.key];
    if (name && !(name === "go" && elsewhere())) { e.preventDefault(); if (!e.repeat) stopRun(), key(name, true); }
    if (/^[qe]$/i.test(e.key) && !e.repeat) turnHand((/q/i.test(e.key) ? 1 : -1) * (Math.PI / 2));
    if (e.key === "+" || e.key === "=") nearer(1.2);
    if (e.key === "-") nearer(1 / 1.2);
    if (e.key === "Home") home();
  });
  addEventListener("keyup", (e) => { const name = BY_KEY[e.key]; if (name) key(name, false); });
  addEventListener("blur", () => KEY_NAMES.forEach((name) => key(name, false)));

  $("lift").addEventListener("click", () => { stopRun(); hand.on && !hand.down ? letGo() : take(); });
  {
    const b = $("hold");
    let since = 0, timer = 0;
    // The peg goes on the wheel that one sees best, and stays there for a moment even after a short tap.
    const on = () => { clearTimeout(timer); since = performance.now(); hold(Math.sin(car.yaw - eye.turn) > 0.35 ? "right" : Math.sin(car.yaw - eye.turn) < -0.35 ? "left" : "right", true); };
    const off = () => { clearTimeout(timer); timer = setTimeout(() => hold(null, false), Math.max(0, 1100 - (performance.now() - since))); };
    b.addEventListener("pointerdown", (e) => { if (e.button) return; b.setPointerCapture(e.pointerId); on(); });
    for (const kind of ["pointerup", "pointercancel"]) b.addEventListener(kind, off);
    b.addEventListener("keydown", (e) => { if ((e.key === " " || e.key === "Enter") && !e.repeat) e.preventDefault(), on(); });
    b.addEventListener("keyup", (e) => { if (e.key === " " || e.key === "Enter") off(); });
    b.addEventListener("contextmenu", (e) => e.preventDefault());
  }
  $("cable").addEventListener("click", () => { stopRun(); plugIn(!wire.on); });
  $("line").addEventListener("click", () => { ink.on = !ink.on; $("line").setAttribute("aria-pressed", ink.on); if (!ink.on) wipeLine(); });
  $("mute").addEventListener("click", () => { const off = sound.on; sound.mute(off); $("mute").textContent = off ? "开声音" : "静音"; $("mute").setAttribute("aria-pressed", off); });

  // ------------------------------------------------- programs that press the keys themselves

  let running = 0;
  const wait = (ms) => new Promise((go) => setTimeout(go, ms));
  const until = async (test, ms) => { for (const end = performance.now() + ms; performance.now() < end; await wait(20)) if (test()) return true; return false; };
  /** Keys that are pressed by themselves, in the time of the car: however slowly the page draws, none is missed. */
  const queue = [];
  function play(names, mine, down = 95, up = 150) {
    if (running !== mine) return false;
    let t = Math.max(world.now, queue.at(-1)?.at ?? 0) + 15;
    for (const name of names) queue.push({ at: t, name, down: true }, { at: t + down, name, down: false }), (t += down + up);
    return until(() => running !== mine || (!queue.length && world.now >= t - 30), 1e9).then(() => running === mine);
  }
  /** Somebody presses a key: whatever pressed keys by itself lets go. */
  function stopRun() { if (!running) return; running = 0; queue.length = 0; KEY_NAMES.forEach((name) => key(name, false)); document.querySelectorAll("[data-run]").forEach((b) => b.classList.remove("busy")); }
  /** The fewest keys that bring the car from its square to another one. */
  function wayTo(from, to) {
    const heading = ((Math.round(from.yaw / (Math.PI / 2)) % 4) + 4) % 4, start = [Math.round(from.x / 100), Math.round(from.y / 100), heading], best = new Map([[start.join(), 0]]), open = [[0, start, ""]], D = [[1, 0], [0, 1], [-1, 0], [0, -1]];
    while (open.length) {
      open.sort((a, b) => a[0] - b[0]);
      const [cost, [x, y, h], way] = open.shift();
      if (x === to[0] && y === to[1]) return way;
      for (const [s, more] of [["F", 1], ["L", 1.3], ["R", 1.3], ["B", 1.5]]) {
        const k = s === "F" ? 1 : s === "B" ? -1 : 0, next = [x + D[h][0] * k, y + D[h][1] * k, s === "L" ? (h + 1) % 4 : s === "R" ? (h + 3) % 4 : h], name = next.join();
        if (next[0] < SHEET.rows[0] - 1 || next[0] > SHEET.rows[1] + 1 || next[1] < SHEET.columns[0] - 1 || next[1] > SHEET.columns[1] + 1 || (best.get(name) ?? 1e9) <= cost + more) continue;
        best.set(name, cost + more);
        open.push([cost + more, next, way + s]);
      }
    }
    return "";
  }
  async function run(name) {
    const b = document.querySelector(`[data-run="${name}"]`), again = b.classList.contains("busy");
    stopRun();
    if (again) return;
    const mine = (running = Date.now() + Math.random());
    b.classList.add("busy");
    const end = () => { if (running === mine) running = 0; b.classList.remove("busy"); };
    if (eye.close) home();
    if (wire.on) plugIn(false), await wait(350);
    if (hand.on) letGo(), await until(() => !hand.on, 1500), await wait(250);
    if (!at.awake) { if (!(await play(["go"], mine))) return end(); await until(() => at.awake, 2000); await wait(300); }
    if (state.walking) { if (!(await play(["clear"], mine))) return end(); await until(() => !state.walking, 2500); await wait(150); }
    // Only from the middle of a square and straight does the way fit the squares: a hand puts it there.
    const here = () => ({ x: at.x * 1000, y: at.y * 1000, yaw: at.yaw }), p = here(), off = Math.hypot(p.x - 100 * Math.round(p.x / 100), p.y - 100 * Math.round(p.y / 100)), askew = Math.abs(p.yaw - (Math.round(p.yaw / (Math.PI / 2)) * Math.PI) / 2);
    const [i, j] = [clamp(Math.round(p.x / 100), ...SHEET.rows), clamp(Math.round(p.y / 100), ...SHEET.columns)];
    const crowded = name === "square" && plan(p, "FLFLFLFL").some((q) => q.x < DESK.x0 + 70 || q.x > DESK.x1 - 70 || q.y < DESK.y0 + 70 || q.y > DESK.y1 - 70);
    if (running === mine && (name !== "edge" || askew > 0.12) && (off > 16 || askew > 0.09 || crowded || (name === "star" && (100 * i !== 100 * Math.round(p.x / 100) || 100 * j !== 100 * Math.round(p.y / 100))))) {
      take();
      await wait(320);
      [hand.x, hand.y] = crowded ? [0, 0] : [100 * i, 100 * j];
      hand.yaw = crowded ? Math.round(hand.yaw / (2 * Math.PI)) * 2 * Math.PI : (Math.round(hand.yaw / (Math.PI / 2)) * Math.PI) / 2;
      await wait(420);
      letGo();
      await until(() => !hand.on, 1500);
      await wait(300);
    }
    if (running !== mine) return end();
    const q = here();
    let way = "FLFLFLFL";
    if (name === "edge") { const [c, s] = [Math.cos(q.yaw), Math.sin(q.yaw)], room = Math.min(Math.abs(c) > 0.1 ? ((c > 0 ? DESK.x1 : DESK.x0) - q.x) / c : 1e9, Math.abs(s) > 0.1 ? ((s > 0 ? DESK.y1 : DESK.y0) - q.y) / s : 1e9); way = "F".repeat(clamp(Math.ceil(room / 100), 1, 12)); }
    if (name === "star") {
      way = wayTo(q, [Math.round(star.x / 100), Math.round(star.y / 100)]);
      if (!way) { // it stands on it: the star moves on
        const free = [[2, -1], [3, 0], [1, 1], [2, 0], [1, -1]].filter(([a, b_]) => Math.hypot(a * 100 - q.x, b_ * 100 - q.y) > 150);
        [star.x, star.y] = free[Math.floor(Math.random() * free.length)].map((v) => v * 100);
        sound.paper(); stage.dirty = true;
        await wait(500);
        way = wayTo(q, [star.x / 100, star.y / 100]);
      }
    }
    if (steps.length && !(await play(["clear"], mine, 95, 260))) return end();
    if (!(await play([...way].map((s) => LETTER[s]), mine)) || !(await play(["go"], mine, 120, 60))) return end();
    end();
  }
  for (const b of document.querySelectorAll("[data-run]")) b.addEventListener("click", () => run(b.dataset.run));

  // ------------------------------------------------------------------------ the light

  let nightTo = dark() ? 1 : 0;
  const lit = (on) => { nightTo = on ? 0 : 1; $("room").classList.toggle("night", !on); words.at = 0; words.known = false; stage.dirty = true; $("light").textContent = on ? "关灯" : "开灯"; $("light").setAttribute("aria-pressed", !on); };
  lit(!dark());
  stage.night = nightTo;
  const follows = () => lit(!dark());
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", follows);
  new MutationObserver(follows).observe(root, { attributes: true, attributeFilter: ["data-theme"] });
  $("light").addEventListener("click", () => lit(nightTo === 1));

  /** The words stand on whatever the eye looks at. Where a drawing or the car comes under them they go, and come back when the place is free.
   *  On a bright place they are dark, on a dark one light: as long as the eye moves by what lies there, and once it rests by the dots of the picture. */
  const [link, title, lines] = ["header a", "h1", "header p"].map((name) => document.querySelector(name));
  function words(rests = false) {
    const c = canvas.getBoundingClientRect(), place = (n) => { const text = document.createRange(); text.selectNodeContents(n); const r = text.getBoundingClientRect(); return { x: r.left - c.left, y: r.top - c.top, width: r.width, height: r.height }; };
    const taken = [...DRAWINGS.map(([, i, j]) => [100 * i, 100 * j, 43]), [star.x, star.y, 38]], at = (r, u, v, z = 0) => stage.ground(r.x + r.width * u, r.y + r.height * v, z);
    // The car is a board, low and long, and two wheels, short and high.
    const [turnC, turnS] = [Math.cos(car.yaw), Math.sin(car.yaw)], hides = (p, long) => p && Math.abs(turnC * (p[0] - car.x) + turnS * (p[1] - car.y)) < long && Math.abs(turnC * (p[1] - car.y) - turnS * (p[0] - car.x)) < 84;
    const bare = (r) => [0, 0.25, 0.5, 0.75, 1].every((u) => [0.1, 0.5, 0.9].every((v) => {
      const p = at(r, u, v);
      return !p || (taken.every(([x, y, size]) => Math.max(Math.abs(p[0] - x), Math.abs(p[1] - y)) > size) && !hides(p, 66) && !hides(at(r, u, v, 24 + car.lift), 66) && !hides(at(r, u, v, 62 + car.lift), 36));
    }));
    const r = place(title), arrives = performance.now() < opened + 2600, free = arrives || bare(r); // while the eye arrives, drawings only pass by
    $("room").classList.toggle("full", !free);
    $("room").classList.toggle("over", !arrives && !bare(place(lines)));
    if (rests) {
      const parts = [...(link ? [place(link)] : []), ...(free || !link ? [r] : [])];
      $("room").classList.toggle("dim", parts.reduce((sum, part) => sum + stage.brightness(part), 0) / parts.length < 0.46);
      words.known = true;
    } else if (!words.known) {
      const on = (g, b) => g && g[0] > b.x0 && g[0] < b.x1 && g[1] > b.y0 && g[1] < b.y1, g = at(r, 0.5, 0.5);
      let light = on(g, SHEET) ? 0.85 : on(g, DESK) ? 0.5 : 0.24;
      if (nightTo) { const d = V3.add(LAMP_AT, g ? [...g, 0] : [2000, 0, 0], -1), far = V3.dot(d, d) / V3.dot(LAMP_AT, LAMP_AT); light *= on(g, DESK) ? (0.55 * d[2]) / Math.sqrt(V3.dot(d, d)) / (far * Math.sqrt(far)) : 0.1; }
      $("room").classList.toggle("dim", light < 0.17);
    }
  }

  // ------------------------------------------------------------------------ each picture

  addEventListener("pointerdown", () => sound.wake(), true);
  addEventListener("keydown", () => sound.wake(), true);

  const LAMP_KEYS = ["up", "down", "left", "right"], rings = [], opened = performance.now();
  let last = performance.now(), shown = "", moved = 0;
  function tick(now) {
    requestAnimationFrame(tick);
    const past = Math.max(now - last, 0), dt = Math.min(past / 1000, 0.1);
    last = now;
    if (document.hidden || stage.lost) return;
    carry(dt);
    // What the clock says, the car gets.
    for (let left = past; left > 0; ) {
      const step = Math.min(left, 100, queue.length ? Math.max(queue[0].at - world.now, 1) : 100);
      world.run(step);
      left -= step;
      while (queue.length && queue[0].at <= world.now + 0.5) { const k = queue.shift(); key(k.name, k.down); }
    }
    for (const line of world.words()) hear(line);
    const notes = world.tones();
    sound.tones(notes, world.now);
    if (!still.matches && sound.on) for (const n of notes) if (n.hertz) rings.push({ age: 0 });
    if (state.asleep && at.awake) { state.asleep = false; if (/睡着|关机/.test($("says").textContent)) says(steps.length ? "" : "按箭头，再按开始"); }
    const { lamps, wheel } = at;
    sound.whirr([(wheel[0] - car.wheel[0]) / Math.max(past / 1000, 1e-3), (wheel[1] - car.wheel[1]) / Math.max(past / 1000, 1e-3)]);

    // Which step it is at: the lamp of its arrow is on while it walks it.
    const on = LAMP_KEYS.find((k) => lamps[k]) ?? null;
    if (state.walking && on !== state.lit) { if (on) mark(++state.step, state.step); else if (state.step >= 0) mark(state.step + 1); }
    if (on !== state.lit) for (const k of LAMP_KEYS) button(k).classList.toggle("lit", k === on);
    state.lit = on;

    Object.assign(car, { x: at.x * 1000, y: at.y * 1000, yaw: at.yaw, wheel: [wheel[0], wheel[1]], lift: hand.lift });
    const level = Math.min(hand.lift / HIGH, 1) * -LEAN;
    [car.pitch, car.roll] = [level + hand.lean[0], hand.lean[1]];
    car.press = KEY_NAMES.map((k, i) => ease(car.press[i], pressed[k] ? 1 : 0, 0.022, dt)).map((v, i) => (Math.abs(v - (pressed[KEY_NAMES[i]] ? 1 : 0)) < 0.004 ? (pressed[KEY_NAMES[i]] ? 1 : 0) : v));
    car.lamps = LIGHTS.map(([k], i) => { const v = ease(car.lamps[i], lamps[k], lamps[k] > car.lamps[i] ? 0.006 : 0.035, dt); return Math.abs(v - lamps[k]) < 0.004 ? lamps[k] : v; });

    // The star.
    const shine = now < star.until ? 1 : 0;
    star.shine = Math.abs(star.shine - shine) < 0.004 ? shine : ease(star.shine, shine, shine ? 0.18 : 0.7, dt);
    star.up = Math.abs(star.up - (star.held ? 14 : 0)) < 0.02 ? (star.held ? 14 : 0) : ease(star.up, star.held ? 14 : 0, 0.06, dt);
    Object.assign(starThing, { at: [star.x, star.y, 0.3 + star.up], glow: star.shine * 0.5 });
    Object.assign(stage.star, { x: star.x, y: star.y, shine: star.shine });
    if (star.up || star.shade) stage.blob("star", star.x - stage.key[0] / stage.key[2] * star.up, star.y - stage.key[1] / stage.key[2] * star.up, 46, (star.shade = star.up / 14) * 0.4);
    const flying = fly(dt);

    // The peg, and the plug on its way.
    const pinch = grip.side ? 1 : 0;
    grip.shown = Math.abs(grip.shown - pinch) < 0.004 ? pinch : ease(grip.shown, pinch, 0.05, dt);
    if (grip.shown > 0) {
      const s = grip.last === "left" ? 1 : -1, away = (1 - grip.shown) * 34, up = V3.unit([-0.86, s * 0.1, 0.5]), m = stage.pose().axes, turn = (v) => [0, 1, 2].map((k) => m[k] * v[0] + m[3 + k] * v[1] + m[6 + k] * v[2]), base = [up[0] * (19 + away), s * 65, AXLE + up[2] * (19 + away)];
      Object.assign(pegOpen, { at: stage.onDesk(base), axes: [...turn(up), ...turn(V3.unit(V3.cross([0, 0, 1], up))), ...turn(V3.cross(up, V3.unit(V3.cross([0, 0, 1], up))))], clear: grip.shown });
    } else pegOpen.clear = 0;
    const out = wire.on ? 0 : 1;
    if (wire.out !== out) { wire.out += Math.sign(out - wire.out) * Math.min(dt / 0.24, Math.abs(out - wire.out)); if (wire.out === 0 && wire.on && !wire.told) (wire.told = true), world.charger(true); }
    if (Math.abs(stage.night - nightTo) > 0.002) stage.night = ease(stage.night, nightTo, 0.28, dt); else stage.night = nightTo;

    for (const r of rings) r.age += dt;
    while (rings.length && rings[0].age > 0.42) rings.shift(), (stage.dirty = true);
    stage.glows = rings.map(({ age }) => ({ at: stage.onDesk(onCar([82, 104, 3.6 + age * 16])), size: 4 + age * 40, tint: [0.62, 0.62, 0.55, 0].map((v) => v * (1 - age / 0.42) ** 1.5 * (0.5 - 0.3 * stage.night)), form: 1 }));

    look(dt, now);
    stage.aim();
    drawCable();
    drawLine();
    const picture = JSON.stringify([car, star, grip.shown, wire.out, stage.night]);
    if (eye.speed > 150) words.known = false;
    if (picture !== shown || flying || rings.length || stage.dirty) {
      shown = picture;
      stage.dirty = false;
      stage.draw();
      moved = now;
      if (!words.known && eye.speed < 60 && Math.abs(stage.night - nightTo) < 0.05) words(true);
      else if (now - (words.at ?? 0) > 200) (words.at = now), words();
    } else if (moved && now - moved > 160) { moved = 0; stage.draw(); words(true); } // one more picture, to see how bright it is behind the words
  }

  stage.resize();
  new ResizeObserver(() => { stage.resize(); eye.slow = 0; if (steps.length) showSteps(); }).observe(canvas);
  for (const line of world.words()) hear(line);
  {
    // The eye comes to rest from a little farther off, once at the beginning.
    const f = frame();
    Object.assign(eye, { x: f.ahead * Math.cos(eye.turn), y: f.ahead * Math.sin(eye.turn), share: f.share });
    if (!still.matches) Object.assign(eye, { turn: HOME.turn + 0.5, tilt: HOME.tilt - 0.2, share: f.share * 0.7, x: eye.x + 90, slow: 0.42 });
  }
  addEventListener("visibilitychange", () => { last = performance.now(); if (document.hidden) sound.whirr([0, 0]); });
  stage.aim();
  stage.draw();
  canvas.classList.add("there");
  requestAnimationFrame((t) => { last = t; tick(t); });
  self.toy = { world, stage, sound, state, steps, star, hand, eye, wire, run, key, home, closer };
})();
