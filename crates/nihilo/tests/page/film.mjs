// A crate that goes 6 m in 4 s with an arm on it, as `motion --play` writes it: at every moment, played or jumped to, the links stand where the
// table has them, a click finds them there and the rod between them, and the machine is large and near the middle of the picture. `node film.mjs PAGE`.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");

const problems = [], browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const wrong = (...what) => problems.push(what.join(" ")), near = (a, b, by) => a.every((x, i) => Math.abs(x - b[i]) <= by);
let farthest = 0, smallest = Infinity;

/** What the table of the test has at this time, millimetres. */
const crate = (t) => [1500 * t, 20 * Math.sin(12 * t), 100];
const tip = (t) => [crate(t)[0] + 200 * Math.sin(0.4 * t), crate(t)[1], 200 + 200 * Math.cos(0.4 * t)];

// The second time with five frames a second, as on a computer without a graphics card that has other things to do.
for (const [locale, slow] of [["en-US", false], ["zh-CN", true]]) {
  const page = await (await browser.newContext({ viewport: { width: 1000, height: 700 }, locale, reducedMotion: "reduce" })).newPage();
  page.on("pageerror", (e) => wrong("error", e.message)), page.on("request", (r) => /^(file|data|blob):/.test(r.url()) || wrong("requests", r.url()));
  if (slow) await page.addInitScript(() => {
    const usual = self.requestAnimationFrame.bind(self), asked = [];
    self.requestAnimationFrame = (f) => asked.push(f);
    setInterval(() => { for (const f of asked.splice(0)) usual(f); }, 200);
  });
  await page.goto(`file://${process.argv[2]}`);
  for (const end = Date.now() + 60000; !(await page.evaluate(() => !!self.nihilo?.stage())); await page.waitForTimeout(100)) if (Date.now() > end) throw new Error("the page does not show its scene");
  const text = await page.locator("body").innerText(), says = { "en-US": "Motion playback", "zh-CN": "动作回放" };
  for (const [of, words] of Object.entries(says)) if (text.includes(words) !== (of === locale)) wrong(locale, "says", words, text.includes(words));
  const look = async (t) => {
    const seen = await page.evaluate(() => {
      const s = nihilo.stage(), at = (name) => s.scene.links.findIndex((l) => l.name === name), of = s.poses[at("crate")].at, arm = s.poses[at("arm")];
      const [w, x, y, z] = arm.turn, end = [2 * (x * z + w * y), 2 * (y * z - w * x), 1 - 2 * (x * x + y * y)].map((v, k) => arm.at[k] + 200 * v);
      const middle = s.project(of), top = s.project([of[0], of[1], of[2] + 100]), low = s.project([of[0], of[1], of[2] - 100]), hit = s.pick(...s.project(end.map((v, k) => arm.at[k] + 0.9 * (v - arm.at[k]))));
      return { at: nihilo.now.row.at, of, end, middle, high: Math.hypot(top[0] - low[0], top[1] - low[1]), hit: hit && s.scene.links[hit.body.link].name, rod: s.pick(...s.project([end[0], end[1] - 80, end[2]]))?.body.name, size: [s.canvas.clientWidth, s.canvas.clientHeight] };
    });
    if (t !== null && Math.abs(seen.at - t) > 1e-9) wrong("asked for", t, "and got", seen.at);
    if (!near(seen.of, crate(seen.at), 1) || !near(seen.end, tip(seen.at), 1.2)) wrong("at", seen.at, "the crate is at", seen.of, "and the tip at", seen.end);
    if (seen.hit !== "arm") wrong("at", seen.at, "a click on the arm finds", seen.hit);
    if (seen.rod !== "stay") wrong("at", seen.at, "a click on the rod beside the arm finds", seen.rod);
    farthest = Math.max(farthest, Math.abs(seen.middle[0] / seen.size[0] - 0.5)), smallest = Math.min(smallest, seen.high / seen.size[1]);
    return seen.at;
  };
  // Until it is painted, however long that takes: the first frame after a jump begins with it, and the second comes when that one is done.
  const painted = () => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  for (const t of [0, 0.1, 2, 4, 0.7, 3.3]) {
    await page.evaluate((t) => nihilo.seek(t), t);
    await painted();
    await look(t);
  }
  await page.evaluate(() => nihilo.seek(0)), await painted();
  const shelf = await page.evaluate(() => { const s = nihilo.stage(), hit = s.pick(...s.project([0, 200, 290])); return hit && hit.body.name; });
  if (!shelf?.startsWith("shelf")) wrong("where the shelf stands there is", shelf);
  // While the page still owes a frame: whatever it does for a row then stands before the one who makes the next row, and stays there.
  await page.evaluate(async () => { nihilo.seek(0.01), nihilo.seek(0); await null; await null; nihilo.run(true); });
  const begun = Date.now();
  await page.waitForTimeout(150);
  for (let last = 0; (await page.evaluate(() => nihilo.view.running())) && Date.now() - begun < 60000; await page.waitForTimeout(200)) {
    const at = await look(null);
    if (at < last) wrong("goes back from", last, "to", at);
    last = at;
  }
  if ((await page.evaluate(() => nihilo.now.row.at)) !== 4) wrong("does not get to its end");
  // Taken apart where it has gone to it is still what one looks at, and put together again it is as it was.
  await page.evaluate(() => nihilo.stage().take(1, true));
  const [beside, high] = await page.evaluate(() => {
    const s = nihilo.stage(), of = s.poses[s.scene.links.findIndex((l) => l.name === "crate")].at, end = (z) => s.project([of[0], of[1], of[2] + z]), [a, b] = [end(-100), end(100)];
    return [Math.abs((a[0] + b[0]) / 2 / s.canvas.clientWidth - 0.5), Math.hypot(a[0] - b[0], a[1] - b[1]) / s.canvas.clientHeight];
  });
  if (beside > 0.35 || high < 0.1) wrong("taken apart far away it is", beside, "of the picture beside its middle and", high, "of it high");
  await page.evaluate(() => nihilo.stage().take(0, true));
  await page.waitForTimeout(150);
  await look(4);
}
if (farthest > 0.12) wrong("the machine is", farthest, "of the picture beside its middle");
if (smallest < 0.15) wrong("the machine is only", smallest, "of the picture high");
await browser.close();
console.log(JSON.stringify({ problems, farthest, smallest }));
