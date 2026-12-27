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
  // When the page has begun with another simulation, and whether that is the last one of its round: that one knows what it has been tried with
  await page.addInitScript(() => {
    const Usual = Worker;
    self.Worker = class extends Usual {
      constructor(...a) { super(...a), (self.began = performance.now()), (self.first = null); }
      postMessage(m, ...a) {
        if (m.do === "wake") this.tried = !!m.setup.tried;
        if (m.do === "begin" || m.do === "redo") self.tried = this.tried;
        super.postMessage(m, ...a);
      }
    };
  });
  // What the page has been told of: the last change, and the last page with a simulation and a board
  await page.addInitScript(() => {
    const Usual = WebSocket;
    self.told = { changed: 0, page: 0 };
    const hears = ({ data }) => {
      const m = typeof data === "string" ? JSON.parse(data) : {};
      if (m.told in self.told && !m.lacks?.some((what) => what !== "tried")) self.told[m.told] = m.round;
    };
    self.WebSocket = class extends Usual { constructor(...a) { super(...a), this.addEventListener("message", hears); } };
  });
  await page.goto(at);
  // The page that waits has gone by itself, and this one runs.
  await page.waitForFunction(() => self.nihilo?.own() && self.nihilo.now.row?.at > 0.2 && !self.nihilo.now.stale());
  // The page is opened once from here on.
  await page.evaluate(() => (self.marked = "still the same page"));
  const value = (id) => page.evaluate((id) => self.nihilo.tree().get(id)?.value, id);
  const said = () => page.evaluate(() => [...self.nihilo.now.lines().values()].flat().map((l) => l.text ?? l).join("\n"));
  const there = (what, f, arg) => page.waitForFunction(f, arg).catch((e) => { throw new Error(`${what}: ${e.message}`); });
  const check = (what, ok, seen) => { if (!ok) throw new Error(`${what}: ${JSON.stringify(seen)}`); };
  /** Whenever the page says so, nothing has been saved since. */
  const fresh = async () => {
    const told = await (await there("up to date", () => !self.nihilo.now.stale() && { ...self.told })).jsonValue();
    check("nothing has been saved since", told.changed === told.page, told);
  };
  const shown = () => page.locator(".found").innerText();

  const says = (word) => there(word, (word) => JSON.stringify([...self.nihilo.now.lines().values()]).includes(word), word);
  /** By the clock of the device, which is no faster than this computer. */
  const goes = async (seconds) => { const from = await page.evaluate(() => self.nihilo.now.row.at); await there(`${seconds} s more`, (at) => self.nihilo.now.row.at > at, from + seconds); };
  /** Until then another simulation may take the place of this one at any moment, and whoever has a finger on something then does not get what it does. */
  const settled = () => there("the last one of its round", () => self.tried);
  const press = async () => { await settled(); for (const value of [1, 0]) { await goes(0.12); await page.evaluate((value) => self.nihilo.tell({ do: "set", id: "touch.pressed", value }), value); } await goes(0.05); };
  await page.evaluate(() => self.nihilo.choose("rtx"));
  await press();
  await says("touched");
  check("a resistor", /^1\s?k/.test(await value("rtx")), await value("rtx"));

  // Another value
  let began = edit("hw/main.nhl", "rtx: Res(1k)", "rtx: Res(2k)");
  await there("another resistor", () => /^2\s?k/.test(self.nihilo.tree().get("rtx")?.value));
  const resistor = Date.now() - began;
  await fresh();
  check("what was chosen stays", (await page.evaluate(() => self.nihilo.chosen()?.id)) === "rtx");

  // Another program: the page's own simulation is another one, and stands as the last one did.
  began = edit("fw/main.c", "touched", "poked");
  const another = async () => { await there("it is older than the source", () => self.nihilo.now.stale()), await fresh(); };
  await another();
  const firmware = Date.now() - began;
  await press();
  await says("poked");

  // Whatever somebody has moved stands on the page as it does in the device: after a short time all is gone through again, after a long one the
  // new program begins at 0, and what was moved stays where it is.
  const supply = async () => {
    await there("the supply stays", () => Math.abs(self.nihilo.valueOf("volts V5") - 4.6) < 0.1);
    const [control] = await page.evaluate(() => self.nihilo.controls().filter((c) => c.id === "bench.volts").map((c) => self.nihilo.controlValue(c)));
    check("the slider tells the same", control === 4.6, control);
  };
  await page.evaluate(() => {
    self.nihilo.hear((m) => { if (m.is === "row" && m.at < 0.5) self.zero = true; });
    self.nihilo.begin(null), self.nihilo.set(self.nihilo.controls().find((c) => c.id === "bench.volts"), 4.6);
  });
  await there("the beginning", () => self.zero);
  await press();
  await says("poked");
  await page.evaluate(() => self.nihilo.run(false));
  edit("fw/main.c", "poked", "pushed");
  await another();
  check("it was gone through again", !(await page.evaluate(() => self.nihilo.now.anew())), await page.evaluate(() => self.nihilo.now.row.at));
  await page.evaluate(() => self.nihilo.run(true));
  await says("pushed");
  await supply();
  // A minute of the device. Nobody waits until the new program has seen that, too.
  await page.evaluate(() => self.nihilo.pace(4));
  await there("a minute", () => self.nihilo.now.row.at > 60);
  await page.evaluate(() => { self.nihilo.pace(1), self.nihilo.hear((m) => { if (m.is === "row" && m.at < 30) self.first ??= performance.now(); }); });
  edit("fw/main.c", "pushed", "nudged");
  await there("it begins anew", () => self.nihilo.now.anew() && self.first);
  const took = await page.evaluate(() => self.first - self.began);
  check("it begins at once", took < 2000, took);
  await supply();
  await press();
  await says("nudged");
  await fresh();

  // One is saved, and while it is put in its place another one: the first is old when it stands there.
  let free;
  const last = await page.evaluate(() => self.told.changed);
  const held = new Promise((done) => page.route("**/module", async (route) => { await new Promise((goes) => { free = goes, done(); }), await route.continue(); }, { times: 1 }));
  edit("fw/main.c", "nudged", "tickled");
  await held;
  edit("fw/main.c", "tickled", "stroked");
  await there("the second one", (last) => self.told.changed === last + 2, last);
  free();
  await fresh();
  await press();
  await says("stroked");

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
  await fresh();
  check("never loaded again", (await page.evaluate(() => self.marked)) === "still the same page");
  check("no errors", problems.length === 0, problems);
  console.log(`on the page after it was saved: a resistor ${resistor / 1000} s, a line of the firmware ${firmware / 1000} s`);
  await browser.close();
})().catch((e) => {
  console.error(e.message);
  process.exit(1);
});
