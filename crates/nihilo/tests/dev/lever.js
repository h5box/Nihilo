// The page of a machine that nihilo dev serves: what somebody does there happens to the boards and bodies of the full simulation.
"use strict";
const { chromium } = require("playwright");
const fs = require("fs");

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
  // What somebody says about a part and about a body stands in a file, with its place in the source, until somebody has done it.
  const notes = () => (fs.existsSync("build/dev/notes.json") ? JSON.parse(fs.readFileSync("build/dev/notes.json", "utf8")) : []);
  const says = async (id, text) => {
    await page.evaluate((id) => self.nihilo.choose(id), id);
    await page.locator(".one form.write input").fill(text);
    await page.locator(".one form.write input").press("Enter");
    await there("the note", (text) => self.nihilo.now.notes().some((n) => n.text === text), text);
  };
  await says("tip/touch", "at the other edge");
  await says("link arm", "20 mm longer");
  const [part, body] = notes(), line = (from) => { const [file, n] = from.split(":"); return fs.readFileSync(file, "utf8").split("\n")[n - 1]; };
  if (part?.about !== "tip/touch" || !part.from.startsWith("tip/hw/main.nhl:") || !line(part.from).includes("touch")) throw new Error(`a note about a part: ${JSON.stringify(part)}`);
  if (body?.about !== "link arm" || !/link arm|joint pivot|body/.test(line(body.from))) throw new Error(`a note about a body: ${JSON.stringify(body)}`);
  // Notes come and go, also those of others, while somebody writes the next one.
  const next = page.locator(".one form.write input");
  await next.fill("half of a");
  await page.locator(".one .notes .close").first().click();
  await there("it is gone", () => self.nihilo.now.notes().length === 1);
  if ((await next.inputValue()) !== "half of a") throw new Error("what somebody was writing is gone with the note of somebody else");
  await next.fill("");
  if (notes().length !== 1 || notes()[0].number !== part.number) throw new Error(`the wrong one is gone: ${JSON.stringify(notes())}`);
  // Whoever cannot open the page has a picture of the same scene.
  if (!fs.readFileSync("build/dev/now.png").subarray(1, 4).equals(Buffer.from("PNG"))) throw new Error("no picture");
  if (problems.length) throw new Error(problems.join("\n"));
  await browser.close();
})().catch((e) => {
  console.error(e.message);
  process.exit(1);
});
