// What somebody sees who is sensitive to light that changes by itself: calm.mjs PAGE. The eye goes evenly from above the device to below it, and no step of that
// may change the picture much more than the steps beside it do; a display that shows something else leaves the edges of the device alone; and where a
// machine moves one arm, the light on what stands still stays as it is. Numbers and what is wrong come out as JSON.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");

const [, , file] = process.argv, problems = [], told = {};
const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const page = await (await browser.newContext({ viewport: { width: 900, height: 560 }, colorScheme: "light" })).newPage();
page.on("pageerror", (e) => problems.push(e.message));
await page.goto(`file://${file}`);
for (const end = Date.now() + 60000; !(await page.evaluate(() => !!self.nihilo?.stage())); await page.waitForTimeout(50)) if (Date.now() > end) throw new Error("never: the scene");
await page.evaluate(() => nihilo.can("run") && nihilo.run(false));
await page.waitForTimeout(1000);
/** The picture as it would stand on the canvas after so many rounds, and nothing else draws meanwhile. */
await page.evaluate(() => {
  const s = nihilo.stage(), { gl, canvas } = s;
  s.tick = () => {};
  clearTimeout(s.rest);
  self.picture = (rounds = 1, from = 0) => {
    s.fit(false, performance.now()), (s.before_ = null);
    for (let i = from; i < from + rounds; i++) s.draw(i, false);
    const out = new Uint8Array(4 * canvas.width * canvas.height);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.readPixels(0, 0, canvas.width, canvas.height, gl.RGBA, gl.UNSIGNED_BYTE, out);
    return out;
  };
  /** Mean brightness of squares of 20 dots: what an eye takes for light, and not the edges that go by. */
  self.squares = (p) => {
    const size = 20, w = Math.floor(canvas.width / size), h = Math.floor(canvas.height / size), out = new Float64Array(w * h);
    for (let y = 0; y < h * size; y++) for (let x = 0; x < w * size; x++) { const i = 4 * (y * canvas.width + x); out[Math.floor(y / size) * w + Math.floor(x / size)] += (p[i] + p[i + 1] + p[i + 2]) / 3 / size / size; }
    return out;
  };
  self.apart = (a, b) => a.reduce((sum, v, i) => sum + Math.abs(v - b[i]), 0) / a.length;
});

// Across the horizon, in steps of a hundredth of a radian.
const steps = await page.evaluate(() => {
  const s = nihilo.stage(), out = [], tilts = Array.from({ length: 61 }, (_, i) => 0.1 - 0.01 * i);
  let last = null;
  for (const tilt of tilts) {
    s.eye = { turn: -0.42, tilt, near: 1, shift: [0, 0], aim: [0, 0, 0] };
    const now = squares(picture());
    if (last) out.push(apart(now, last));
    last = now;
  }
  return out;
});
const usual = [...steps].sort((a, b) => a - b)[Math.floor(steps.length / 2)], worst = Math.max(...steps);
told.horizon = { usual, worst, at: 0.1 - 0.01 * (steps.indexOf(worst) + 1) };
if (worst > 1.5 * usual + 0.5) problems.push(`the light jumps on the way below the device: ${JSON.stringify(told.horizon)}`);

// A display or a lamp has changed: what is beside it stays as smooth as it was.
const seen = await page.evaluate(() => {
  const s = nihilo.stage();
  s.eye = { turn: -0.42, tilt: 0.62, near: 1, shift: [0, 0], aim: [0, 0, 0] };
  s.redraw();
  const fine = picture(24), far = (a, b, by) => { let n = 0; for (let i = 0; i < a.length; i += 4) if (Math.max(...[0, 1, 2].map((k) => Math.abs(a[i + k] - b[i + k]))) > by) n++; return n; };
  s.round = 24;
  s.freshen();
  const same = far(fine, picture(1, s.round), 4);
  // What does change is there at once, and as it would be in a picture of its own.
  s.round = 25;
  s.tell_(new Map(s.place.map((link) => [link, [1, 0, 0, 0.9]])));
  const mended = picture(1, s.round), anew = picture(24);
  return { same, changed: far(fine, anew, 24), wrong: far(mended, anew, 60) };
});
told.display = seen;
if (seen.same > 0) problems.push(`${seen.same} dots jump when a display shows something else`);
if (seen.changed < 50 || seen.wrong > 0.1 * seen.changed) problems.push(`what has another colour is not seen: ${JSON.stringify(seen)}`);

// An arm that reaches a little farther with each picture makes the box around a machine larger. What stands still keeps its light and its shadow.
told.box = await page.evaluate(() => {
  const s = nihilo.stage(), { extent } = s, out = [];
  if (s.scene.links.length < 2) return null;
  let last = null;
  for (let i = 0; i < 8; i++) {
    s.extent = () => { const box = extent.call(s); return { ...box, radius: box.radius * (1 + 0.01 * i), centre: box.centre.map((v) => v + 0.002 * i * box.radius) }; };
    s.unlit();
    const now = picture();
    if (last) { let n = 0; for (let k = 0; k < now.length; k += 4) if (Math.abs(now[k + 1] - last[k + 1]) > 3) n++; out.push(n); }
    last = now;
  }
  s.extent = extent;
  return Math.max(...out);
});
if (told.box > 0) problems.push(`${told.box} dots of what stands still change while an arm moves`);
await browser.close();
console.log(JSON.stringify({ problems, ...told }));
