// Somebody has the page open while the source is written: what is saved is seen there, without the page being loaded again.
"use strict";
const { chromium } = require("playwright");
const fs = require("fs");

const at = process.argv[2].replace(/^ws/, "http").replace(/wire$/, "");
const edit = (file, old, now) => {
  const text = fs.readFileSync(file, "utf8");
  if (!text.includes(old)) throw new Error(`no ${old} in ${file}`);
  fs.writeFileSync(file, text.replaceAll(old, now));
  return Date.now();
};

(async () => {
  const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await browser.newPage({ viewport: { width: 1280, height: 860 }, deviceScaleFactor: 2 });
  const problems = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.setDefaultTimeout(240000);
  await page.goto(at);
  // The page that waits has gone by itself, and this one runs.
  await page.waitForFunction(() => self.nihilo?.own() && self.nihilo.now.row?.at > 0.2 && !self.nihilo.now.stale());
  // The page is opened once from here on.
  await page.evaluate(() => (self.marked = "still the same page"));
  const value = (id) => page.evaluate((id) => self.nihilo.tree().get(id)?.value, id);
  const said = () => page.evaluate(() => [...self.nihilo.now.lines().values()].flat().map((l) => l.text ?? l).join("\n"));
  const there = (what, f, arg) => page.waitForFunction(f, arg).catch((e) => { throw new Error(`${what}: ${e.message}`); });
  const check = (what, ok, seen) => { if (!ok) throw new Error(`${what}: ${JSON.stringify(seen)}`); };
  const shown = () => page.locator(".found").innerText();

  await page.evaluate(() => { self.nihilo.choose("rtx"), self.nihilo.tell({ do: "set", id: "touch.pressed", value: 1 }); });
  await page.waitForTimeout(500);
  await page.evaluate(() => self.nihilo.tell({ do: "set", id: "touch.pressed", value: 0 }));
  await there("it says so", () => JSON.stringify([...self.nihilo.now.lines().values()]).includes("touched"));
  check("a resistor", /^1\s?k/.test(await value("rtx")), await value("rtx"));

  // Another value
  let began = edit("hw/main.nhl", "rtx: Res(1k)", "rtx: Res(2k)");
  await there("another resistor", () => /^2\s?k/.test(self.nihilo.tree().get("rtx")?.value));
  const resistor = Date.now() - began;
  await there("up to date", () => !self.nihilo.now.stale());
  check("what was chosen stays", (await page.evaluate(() => self.nihilo.chosen()?.id)) === "rtx");

  // Another program: the page's own simulation is another one, and gets what was done to the last.
  began = edit("fw/main.c", "touched", "poked");
  await there("another program", () => JSON.stringify([...self.nihilo.now.lines().values()]).includes("poked"));
  const firmware = Date.now() - began;
  await there("up to date", () => !self.nihilo.now.stale());

  // A mistake is told where it is, over the last one that worked.
  edit("hw/main.nhl", "rtx: Res(2k)", "rtx: Rez(2k)");
  await there("a mistake", () => self.nihilo.found().some((d) => d.severity === "error"));
  await there("it is old", () => document.querySelector(".room.stale"));
  const complaint = await shown();
  check("the place", complaint.includes("hw/main.nhl:") && /version before/.test(complaint), complaint);
  await page.screenshot({ path: "seen.png" });
  check("the last one goes on", /^2\s?k/.test(await value("rtx")), await value("rtx"));
  edit("hw/main.nhl", "rtx: Rez(2k)", "rtx: Res(2k)");
  await there("repaired", () => !self.nihilo.now.stale() && !self.nihilo.found().some((d) => d.severity === "error"));

  // A part more
  edit("hw/main.nhl", "plug.P4 -- GND\n", "plug.P4 -- GND\n    V3V3 -- cmore: Cap(100nF) -- GND\n");
  await there("a part more", () => self.nihilo.tree().has("cmore"));
  await there("up to date", () => !self.nihilo.now.stale());
  check("never loaded again", (await page.evaluate(() => self.marked)) === "still the same page");
  check("no errors", problems.length === 0, problems);
  console.log(`on the page after it was saved: a resistor ${resistor / 1000} s, a line of the firmware ${firmware / 1000} s`);
  await browser.close();
})().catch((e) => {
  console.error(e.message);
  process.exit(1);
});
