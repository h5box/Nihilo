// A page whose connection breaks finds back by itself, has what has been saved meanwhile, and is never loaded anew: again.js WIRE, in the directory of the project.
"use strict";
const { chromium } = require("playwright");
const fs = require("fs");

const at = process.argv[2].replace(/^ws/, "http").replace(/wire$/, "");

(async () => {
  const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await browser.newPage({ viewport: { width: 1280, height: 860 }, locale: "en-US" }), problems = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.setDefaultTimeout(120000);
  // Between the page and `nihilo dev` somebody can pull the cable.
  let cut = false, tries = 0;
  const open = new Set();
  await page.routeWebSocket(/wire$/, (mine) => {
    if (cut) return tries++, mine.close();
    const ends = [mine, mine.connectToServer()];
    open.add(ends);
  });
  await page.goto(at);
  await page.waitForFunction(() => self.nihilo?.from() === "wire" && self.nihilo.now.row?.at > 0.2 && !self.nihilo.now.stale() && !self.nihilo.now.behind());
  await page.evaluate(() => (self.marked = "still the same page"));
  const lost = page.getByText("The connection to").first();

  for (const saves of [false, true]) {
    cut = true, tries = 0;
    for (const ends of open) for (const end of ends) await end.close();
    open.clear();
    await lost.waitFor();
    const stood = await page.evaluate(() => self.nihilo.now.row.at);
    if (saves) {
      const file = "hw/main.nhl", text = fs.readFileSync(file, "utf8");
      fs.writeFileSync(`${file}.new`, text.replace(/brief "[^"]*"/, 'brief "Written while nobody was told"')), fs.renameSync(`${file}.new`, file);
    }
    for (const end = Date.now() + 60000; tries < 4; await page.waitForTimeout(50)) if (Date.now() > end) throw new Error(`it has tried ${tries} times`);
    if (!(await lost.isVisible())) throw new Error("it says nothing of a connection that is not there");
    cut = false;
    await lost.waitFor({ state: "detached" });
    await page.waitForFunction((stood) => self.nihilo.now.row.at > stood + 0.2, stood);
    if (saves) await page.getByText("Written while nobody was told").first().waitFor();
  }
  // And it does what somebody asks for, once.
  await page.getByRole("button", { name: "Pause" }).click();
  await page.waitForFunction(() => { const { at } = self.nihilo.now.row, was = self.was; self.was = at; return at === was; }, null, { polling: 400 });
  const same = await page.evaluate(() => self.marked);
  if (same !== "still the same page") throw new Error("it has been loaded anew");
  if (problems.length) throw new Error(problems.join("\n"));
  await browser.close();
})().catch((e) => { console.error(e), process.exit(1); });
