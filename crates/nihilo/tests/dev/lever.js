// The page of a machine that nihilo dev serves: what somebody does there happens to the boards and bodies of the full simulation.
"use strict";
const { chromium } = require("playwright");

const at = process.argv[2].replace(/^ws/, "http").replace(/wire$/, "");

(async () => {
  const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await browser.newPage({ viewport: { width: 1000, height: 700 } }), problems = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.setDefaultTimeout(240000);
  await page.goto(at);
  await page.waitForFunction(() => self.nihilo?.from() === "wire" && self.nihilo.now.row?.at > 0.3);
  const there = (what, f, arg) => page.waitForFunction(f, arg).catch((e) => { throw new Error(`${what}: ${e.message}`); });
  // The button of the board at the tip, as it stands on the page; the board in the foot hears of it over the cable, and writes it.
  const button = page.locator(".sheet .act", { hasText: "touch" }).first();
  const press = async () => {
    await button.dispatchEvent("pointerdown", { pointerId: 1 });
    await page.waitForTimeout(400);
    await button.dispatchEvent("pointerup", { pointerId: 1 });
  };
  const words = () => page.evaluate(() => [...self.nihilo.now.lines().values()].flat().length);
  await press();
  await there("the hub hears it", () => [...self.nihilo.now.lines().values()].flat().some((l) => l.endsWith("touched")));
  // Whoever pulls the lever over sees it lie: in the numbers, and in the picture that is made of them.
  await page.evaluate(() => {
    const link = self.nihilo.scene().links.findIndex((l) => l.name === "arm");
    self.nihilo.tell({ do: "hold", held: { link, point: [0, 0, 0.05], to: [0.3, 0, 0.1], most: 1, reach: 0.05 } });
  });
  await there("it falls", () => self.nihilo.valueOf("angle pivot") > 1);
  await page.evaluate(() => self.nihilo.tell({ do: "hold", held: null }));
  const turned = await page.evaluate(() => [...self.nihilo.now.row.poses].slice(-4));
  if (Math.abs(2 * Math.acos(turned[0]) - (await page.evaluate(() => self.nihilo.valueOf("angle pivot")))) > 0.02) throw new Error(`the picture is another one: ${turned}`);
  // From the beginning it stands, and nobody has said anything.
  await page.evaluate(() => self.nihilo.begin(null));
  await there("it stands", () => self.nihilo.now.row.at < 2 && Math.abs(self.nihilo.valueOf("angle pivot")) < 0.1);
  if (await words()) throw new Error("words of the run before");
  if (problems.length) throw new Error(problems.join("\n"));
  await browser.close();
})().catch((e) => {
  console.error(e.message);
  process.exit(1);
});
