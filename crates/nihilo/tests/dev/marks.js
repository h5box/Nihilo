// What `check` says of a part stands at that part in the picture, goes with it, and leads there; once it is repaired nothing is left of it.
"use strict";
const { chromium } = require("playwright");
const fs = require("fs");

const at = process.argv[2].replace(/^ws/, "http").replace(/wire$/, ""), FILE = "hw/main.nhl", LINE = "    ldo.EN -- VIN\n";

(async () => {
  const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 }, locale: "en-US", reducedMotion: "reduce" }), problems = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.setDefaultTimeout(240000);
  const until = async (what, look) => { for (const end = Date.now() + 240000; !(await look()); await page.waitForTimeout(50)) if (Date.now() > end) throw new Error(`never: ${what}`); };
  await page.goto(at);
  // The page that waits for the first one goes away by itself.
  await page.locator("canvas.scene").waitFor();
  await until("the board", async () => page.evaluate(() => !!self.nihilo?.stage() && nihilo.tree().get("ldo")?.at?.part !== undefined));
  const marks = page.locator(".mark"), source = fs.readFileSync(FILE, "utf8");
  if (await marks.count()) throw new Error("something is marked though nothing is wrong");
  if (!source.includes(LINE)) throw new Error("the device has another line there now");

  fs.writeFileSync(FILE, source.replace(LINE, ""));
  await until("a mark", async () => (await marks.count()) === 1 && (await marks.isVisible()));
  // Its middle is where the part is drawn, also after somebody has turned the scene.
  const off = () => page.evaluate(() => {
    const s = nihilo.stage(), { board, part } = nihilo.tree().get("ldo").at, [x, y] = s.middleOf(s.shape.bodies.filter((b) => b.board === board && b.part === part).map((b) => b.id));
    const canvas = s.canvas.getBoundingClientRect(), mark = document.querySelector(".mark").getBoundingClientRect();
    return Math.hypot(mark.x + mark.width / 2 - canvas.x - x, mark.y + mark.height / 2 - canvas.y - y);
  });
  await until("the mark at the part", async () => (await off()) < 1.5);
  await page.locator("canvas.scene").focus();
  for (let i = 0; i < 6; i++) await page.keyboard.press("ArrowLeft");
  await until("the mark at the part that was turned", async () => (await off()) < 1.5);

  // The line above the picture leads there as well as the mark does.
  await page.locator(".found button").first().click();
  if ((await page.evaluate(() => nihilo.view.chosen())) !== "ldo") throw new Error("the line does not lead to the part");
  await page.evaluate(() => nihilo.choose(null));
  await marks.click();
  if ((await page.evaluate(() => nihilo.view.chosen())) !== "ldo") throw new Error("the mark does not lead to the part");
  if (!(await page.locator(".one").textContent()).includes("ldo.EN must be connected")) throw new Error("the part does not say what is wrong with it");

  fs.writeFileSync(FILE, source);
  await until("no mark", async () => (await marks.count()) === 0 && !(await page.locator(".one").textContent()).includes("must be connected"));
  if (problems.length) throw new Error(problems.join("\n"));
  await browser.close();
})().catch((e) => { console.error(e); process.exit(1); });
