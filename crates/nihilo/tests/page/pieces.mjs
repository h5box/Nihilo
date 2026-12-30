// What lies above the board of a device, and what below it, while it is whole and when it is taken apart: `node pieces.mjs PAGE [PICTURE]`.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");

const [, , file, picture] = process.argv, problems = [];
const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
const page = await (await browser.newContext({ viewport: { width: 1100, height: 900 }, locale: "en-US", reducedMotion: "reduce" })).newPage();
page.on("pageerror", (e) => problems.push(e.message));
await page.goto(`file://${file}`);
// The rules of the page allow no text as a program, and waitForFunction is one.
for (const end = Date.now() + 60000; !(await page.evaluate(() => !!self.nihilo?.stage())); await page.waitForTimeout(100)) if (Date.now() > end) throw new Error("the page does not show its scene");
const [whole, apart] = await page.evaluate(() => [0, 1].map((share) => {
  const s = nihilo.stage();
  (s.apart = s.apartTo = share), (s.lots_ = null), (s.extent_ = null);
  const out = [];
  for (const lot of s.lots()) for (const b of lot.bodies.filter((b) => b.board === 0 && b.kind !== "part")) {
    const [low, high] = [[1e9, 1e9, 1e9], [-1e9, -1e9, -1e9]];
    s.box(lot, b, low, high);
    out[b.id] = { kind: b.kind, low, high };
  }
  if (share) (s.frame_ = s.framing()), s.redraw();
  return out.filter(Boolean);
}));
if (picture) await page.waitForTimeout(2500), await page.screenshot({ path: picture });
await browser.close();
console.log(JSON.stringify({ problems, whole, apart }));
