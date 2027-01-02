// What is loose in the scene of a machine is on the page where the simulation has it, each of several at its own place, and a hand there moves it: cup.js WIRE [PICTURE].
"use strict";
const { chromium } = require("playwright");

const wire = process.argv[2], at = wire.replace(/^ws/, "http").replace(/wire$/, "");

(async () => {
  const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await browser.newPage({ viewport: { width: 1280, height: 860 }, locale: "en-US" }), problems = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.setDefaultTimeout(240000);
  const until = async (what, look) => { for (const end = Date.now() + 240000; !(await look()); await page.waitForTimeout(50)) if (Date.now() > end) throw new Error(`never: ${what()}`); };

  const brain = new WebSocket(wire), waiting = new Map();
  brain.onmessage = ({ data }) => { if (typeof data === "string") { const said = JSON.parse(data); waiting.get(said.id)?.(said); } };
  await new Promise((done, not) => { brain.onopen = done, brain.onerror = not; });
  let count = 0;
  const ask = (request) => new Promise((done, not) => { const id = ++count; waiting.set(id, (said) => (said.error ? not(new Error(JSON.stringify(said.error))) : done(said))), brain.send(JSON.stringify({ ...request, id })); });

  await page.goto(at);
  await until(() => "the page listens", () => page.evaluate(() => self.nihilo?.from() === "wire" && !!nihilo.stage()).catch(() => false));
  const shown = () => page.evaluate(() => Object.fromEntries(nihilo.stage().scene.links.map((l, i) => [l.name, nihilo.stage().poses[i]])));
  /** How far each of them is on the page from where the simulation has it, mm, and how far it is turned away. */
  const apart = async (things) => {
    const there = await shown();
    return Math.max(...Object.entries(things).map(([name, { at, turn }]) => {
      const is = there[name];
      return Math.hypot(...at.map((x, k) => x * 1000 - is.at[k])) + 100 * (1 - Math.abs(turn.reduce((sum, v, k) => sum + v * is.turn[k], 0)));
    }));
  };
  const same = async (things, what) => { let last; await until(() => `${what}: ${last} mm apart`, async () => (last = await apart(things)) < 0.05); };

  const first = await ask({ do: "step", seconds: 0.3 });
  if (Object.keys(first.things).sort().join() !== "ball,cup") throw new Error(JSON.stringify(first.things));
  await same(first.things, "at first");
  // One is put down elsewhere and turned, the other falls.
  await ask({ do: "touch", place: { cup: { at: [0.35, -0.2, 0.06], turn: [Math.cos(0.5), 0, 0, Math.sin(0.5)] }, ball: { at: [0.5, 0.1, 0.16], turn: [1, 0, 0, 0] } } });
  const falls = await ask({ do: "step", seconds: 0.1 });
  if (!(falls.things.ball.at[2] < 0.13 && falls.things.ball.at[2] > 0.07 && falls.things.cup.at[1] < -0.19)) throw new Error(JSON.stringify(falls.things));
  await same(falls.things, "while one falls");
  const rests = await ask({ do: "step", seconds: 0.5 });
  await same(rests.things, "at rest");
  // Who comes while time stands still sees what is, not how it began.
  await page.reload();
  await until(() => "the page listens again", () => page.evaluate(() => self.nihilo?.from() === "wire" && !!nihilo.stage()).catch(() => false));
  await same(rests.things, "on a page opened while nothing moves");
  if (process.argv[3]) await page.screenshot({ path: process.argv[3] });

  // What stands still stands where the source has it, however many there are: the middle of each box.
  const still = await page.evaluate(() => nihilo.stage().lots().flatMap((l) => l.bodies.filter((b) => b.kind === "thing").map((b) => [b.name, l.at.map((x) => Math.round(x * 10) / 10)])));
  if (JSON.stringify(still) !== JSON.stringify([["table/0", [450, 0, 50]], ["shelf/1", [100, 500, 97.5]]])) throw new Error(`what stands around: ${JSON.stringify(still)}`);

  // A hand takes the cup by its middle and pulls it to the right of the picture.
  const spot = await page.evaluate(() => {
    const s = nihilo.stage(), i = s.scene.links.findIndex((l) => l.name === "cup"), [x, y] = s.project(s.on(i, [0, 0, 0.045])), box = s.canvas.getBoundingClientRect();
    return { x: box.x + x, y: box.y + y, right: s.ray(x, y) && [s.project(s.on(i, [0, 0, 0.045])), s.pick(x, y)?.link === i] };
  });
  if (!spot.right[1]) throw new Error(`the cup is not where a hand takes it: ${JSON.stringify(spot)}`);
  await page.mouse.move(spot.x, spot.y);
  await page.mouse.down();
  await page.mouse.move(spot.x + 60, spot.y, { steps: 4 });
  const before = rests.things.cup.at;
  let now = before;
  await until(() => `the cup goes along with a hand: from ${before} to ${now}`, async () => ((now = (await ask({ do: "step", seconds: 0.05 })).things.cup.at), Math.hypot(now[0] - before[0], now[1] - before[1]) > 0.005));
  await page.mouse.up();
  await same((await ask({ do: "step", seconds: 0.5 })).things, "after a hand has let go");
  if (problems.length) throw new Error(problems.join("\n"));
  brain.close();
  await browser.close();
})().catch((e) => { console.error(e), process.exit(1); });
