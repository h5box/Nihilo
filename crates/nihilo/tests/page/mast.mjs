// The shadow of something thin and high on the ground is one soft shadow for each light, and none for each place from which a light is looked at: mast.mjs PAGE. What the
// ground should be is worked out here from the boxes of the scene, ray by ray. Numbers and what is wrong come out as JSON.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");

const [, , file, picture] = process.argv, problems = [];
const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await (await browser.newContext({ viewport: { width: 1000, height: 640 }, colorScheme: "light" })).newPage();
page.on("pageerror", (e) => problems.push(e.message));
await page.goto(`file://${file}`);
await page.waitForFunction(() => self.nihilo?.stage?.()?.frames > 0);
await page.evaluate(() => nihilo.can("run") && nihilo.run(false));
await page.waitForTimeout(500);
const look = (coarse) => page.evaluate((coarse) => {
  const s = nihilo.stage(), { gl, canvas } = s, sum = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2], PLACES = 600;
  s.tick = () => {}, clearTimeout(s.rest), (s.grid = null);
  s.eye = { turn: -0.5, tilt: 0.8, near: 1.1, shift: [0, 0], aim: [0, 0, 0] };
  const taken = () => {
    s.unlit(), s.fit(false, performance.now()), (s.before_ = null), s.draw(0, coarse);
    const p = new Uint8Array(4 * canvas.width * canvas.height);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null), gl.readPixels(0, 0, canvas.width, canvas.height, gl.RGBA, gl.UNSIGNED_BYTE, p);
    return p;
  };
  const is = taken(), pale = [], { rig } = s, { p: program, at } = s.programs.table, dark = gl.getUniform(program, at("dark")), ground = s.ground;
  // The same without any shadow.
  s.ground = () => 1e-9;
  const bare = taken();
  s.ground = ground;
  taken();
  const boxes = s.lots().flatMap((lot) => lot.bodies.map((b) => ({ at: lot.at, rows: lot.rows, low: b.low, high: b.high })));
  const back = (rows, v) => [0, 1, 2].map((k) => rows[0][k] * v[0] + rows[1][k] * v[1] + rows[2][k] * v[2]);
  const meets = (from, to) => boxes.some(({ at, rows, low, high }) => {
    const o = back(rows, from.map((v, k) => v - at[k])), d = back(rows, to);
    let [near, far] = [1e-3, Infinity];
    for (let k = 0; k < 3; k++) { const a = (low[k] - o[k]) / d[k], b = (high[k] - o[k]) / d[k]; (near = Math.max(near, Math.min(a, b))), (far = Math.min(far, Math.max(a, b))); }
    return near < far;
  });
  const up = rig.room[2], LIGHTS = rig.toward.length / 2;
  /** The share of a light that gets to a place of the ground. */
  const open = (i, spot, wide) => {
    const to = rig.toward[i], slant = sum(to, up);
    let free = 0;
    for (let k = 0; k < PLACES; k++) {
      const r = 2 * rig.radius * wide * rig.soft * Math.sqrt((k + 0.5) / PLACES), turn = 2.399963 * k, x = r * Math.cos(turn), y = r * Math.sin(turn), aside = [0, 1, 2].map((n) => x * rig.side[i][n] + y * rig.over[i][n]);
      // Beside the place, and on the ground again.
      const down = sum(aside, up) / slant, from = spot.map((v, n) => v + aside[n] - down * to[n]);
      free += !meets(from, to);
    }
    return free / PLACES;
  };
  const wide = canvas.width, high = canvas.height, dense = wide / canvas.clientWidth, off = [];
  const smooth = (x) => { const v = Math.min(Math.max((x - 0.55) / 0.45, 0), 1); return v * v * (3 - 2 * v); };
  for (let y = 4; y < high; y += 9) for (let x = 4; x < wide; x += 9) {
    const [px, py] = [(x + 0.5) / dense, (high - y - 0.5) / dense], ray = s.ray(px, py), from = ray.from ?? ray[0], to = ray.to ?? ray[1];
    if (s.hit(ray) || sum(to, up) > -1e-6) continue;
    const t = (sum(rig.table, up) - sum(from, up)) / sum(to, up), spot = from.map((v, k) => v + t * to[k]), rel = spot.map((v, k) => v - rig.table[k]), away = Math.hypot(sum(rel, rig.room[0]), sum(rel, rig.room[1])) / rig.reach;
    if (away > 0.95) continue;
    let room = 0, whole = 0;
    for (let i = 1; i < LIGHTS; i++) { const slant = sum(rig.toward[i], up); (room += slant * open(i, spot, 0.06)), (whole += slant); }
    const shadow = (1 - 0.5 * (room / whole) - 0.5 * open(0, spot, 0.016)) * dark * (1 - smooth(away)), k = 4 * (y * wide + x) + 1, want = bare[k] * (1 - shadow), apart = Math.abs(is[k] - want);
    off.push(apart);
    // Where one light after the other is hidden there is no edge, and the eye sees what is a level off.
    if (shadow > 0.002 && shadow < 0.05) pale.push(apart);
  }
  const told = (all) => ({ dots: all.length, mean: all.reduce((a, b) => a + b, 0) / all.length, most: all.sort((a, b) => a - b)[Math.floor(0.95 * all.length)], worst: all.at(-1) });
  return { all: told(off), pale: told(pale) };
}, coarse);
const told = { usual: await look(false), coarse: await look(true) };
for (const [how, { pale }] of Object.entries(told)) {
  if (!(pale.dots > 500)) problems.push(`${how}: nobody sees a pale shadow: ${pale.dots} dots`);
  else if (pale.most > 1.5) problems.push(`${how}: one dot in twenty of the pale shadow is off by more than ${pale.most.toFixed(2)} of 255`);
}
if (picture) await page.screenshot({ path: picture });
await browser.close();
console.log(JSON.stringify({ problems, ...told }));
