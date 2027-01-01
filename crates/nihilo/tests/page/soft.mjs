// Shadows are soft, also in the one picture that somebody sees of a machine that moves: soft.mjs PAGE [PICTURE]. On a flat top and on a round wall nothing but the light
// changes, so there brightness goes up and down evenly, without steps from one dot to the next. Numbers and what is wrong come out as JSON.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");

const [, , file, picture] = process.argv, problems = [];
const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await (await browser.newContext({ viewport: { width: 1000, height: 640 }, colorScheme: "light" })).newPage();
page.on("pageerror", (e) => problems.push(e.message));
await page.goto(`file://${file}`);
for (const end = Date.now() + 60000; !(await page.evaluate(() => !!self.nihilo?.stage())); await page.waitForTimeout(50)) if (Date.now() > end) throw new Error("never: the scene");
await page.evaluate(() => nihilo.can("run") && nihilo.run(false));
await page.waitForTimeout(500);
const look = (coarse) => page.evaluate((coarse) => {
  const s = nihilo.stage(), { gl, canvas } = s, name = (b) => b?.name?.split("/")[0], tops = new Map();
  for (const lot of s.lots()) for (const b of lot.bodies) tops.set(b.id, lot.at[2] + b.high[2]);
  s.tick = () => {};
  clearTimeout(s.rest);
  s.eye = { turn: -0.5, tilt: 0.5, near: 0.55, shift: [0, 0], aim: [0, 0, 0] };
  s.unlit(), s.fit(false, performance.now()), (s.before_ = null), s.draw(0, coarse);
  const wide = canvas.width, high = canvas.height, p = new Uint8Array(4 * wide * high), dense = wide / canvas.clientWidth, what = new Array(wide * high);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  gl.readPixels(0, 0, wide, high, gl.RGBA, gl.UNSIGNED_BYTE, p);
  const light = (x, y) => p[4 * (y * wide + x) + 1], out = {};
  for (let y = 0; y < high; y++) for (let x = 0; x < wide; x++) what[y * wide + x] = s.hit(s.ray((x + 0.5) / dense, (high - y - 0.5) / dense));
  // What one sees is a step: two dots beside each other that differ by more than those on either side of them do. Level tops are looked at, and the wall of the cup.
  const face = (h) => (Math.abs(h.at[2] - tops.get(h.body.id)) < 0.01 ? "top" : name(h.body) === "cup" ? "wall" : null), same = (a, b) => b && a.body === b.body && a.face === b.face;
  for (const h of what) if (h) h.face = face(h);
  for (let y = 3; y < high - 3; y++) for (let x = 3; x < wide - 3; x++) {
    const here = what[y * wide + x];
    if (!here?.face) continue;
    for (const [dx, dy] of [[1, 0], [0, 1]]) {
      const at = (k) => [x + k * dx, y + k * dy], all = [-2, -1, 1, 2, 3].map((k) => { const [u, v] = at(k); return what[v * wide + u]; });
      if (!all.every((h) => same(here, h))) continue;
      const v = [-2, -1, 0, 1, 2, 3].map((k) => light(...at(k))), step = Math.abs(v[3] - v[2]) - Math.max(Math.abs(v[1] - v[0]), Math.abs(v[5] - v[4]));
      const of = (out[`${name(here.body)} ${here.face}`] ??= { dots: 0, steps: 0, worst: 0, dark: 255, bright: 0 });
      of.dots++, (of.steps += step > 3), (of.worst = Math.max(of.worst, step)), (of.dark = Math.min(of.dark, v[2])), (of.bright = Math.max(of.bright, v[2]));
    }
  }
  return out;
}, coarse);
// As a machine draws that keeps up, and as one that does not.
const told = { usual: await look(false), coarse: await look(true) };
if (picture) await page.screenshot({ path: picture });
await browser.close();
for (const [how, seen] of Object.entries(told)) for (const what of ["table top", "cup wall", "stand top"]) {
  const { dots = 0, steps, worst, dark, bright } = seen[what] ?? {};
  if (!(dots > 5000 && bright - dark > 20)) problems.push(`${how}: nobody sees a shadow on the ${what}`);
  else if (steps > dots / 1000) problems.push(`${how}: the light on the ${what} goes in steps: ${steps} of ${dots} dots, the worst ${worst}`);
}
console.log(JSON.stringify({ problems, ...told }));
