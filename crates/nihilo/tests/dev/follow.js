// Somebody has the page open while the source is written: what is saved is seen there, without the page being loaded again.
"use strict";
const { chromium } = require("playwright");
const fs = require("fs");
const path = require("path");

const at = process.argv[2].replace(/^ws/, "http").replace(/wire$/, "");
/** All of it at once: nobody may read half of a file. */
const save = (file, text) => { const beside = `${path.dirname(file)}/.${path.basename(file)}`; fs.writeFileSync(beside, text), fs.renameSync(beside, file); };
const edit = (file, old, now) => {
  const text = fs.readFileSync(file, "utf8");
  if (!text.includes(old)) throw new Error(`no ${old} in ${file}`);
  save(file, text.replaceAll(old, now));
  return Date.now();
};

(async () => {
  const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await browser.newPage({ viewport: { width: 1280, height: 860 }, deviceScaleFactor: 1 });
  const problems = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.setDefaultTimeout(240000);
  // What the page has been told of: the last change, and the last page with a board. `holds`: what the page asks for when
  // the next one with a board is told of is kept back until `free`.
  await page.addInitScript(() => {
    const Usual = WebSocket;
    self.told = { changed: 0, page: 0 };
    // What the page says of its age, again and again, beside the last round that runs.
    self.running = 0, self.notices = [];
    // For each change whether it called itself old when the news came that this one runs, before it had heard them; and the last change that was waited for.
    self.aged = [], self.followed = 0;
    setInterval(() => { const n = self.nihilo?.now; n && self.notices.push({ ...self.told, runs: self.running, stale: n.stale(), behind: n.behind() }); }, 20);
    const hears = ({ data }) => {
      const m = typeof data === "string" ? JSON.parse(data) : {};
      if (m.told === "new" || m.told === "same") {
        self.running = m.round;
        // The page has two connections: once it has heard that on one of them it is not old any more, and the other one tells nothing new.
        self.aged[m.round] ??= self.nihilo?.now.stale();
      }
      if (!(m.told in self.told) || m.lacks?.includes("layout")) return;
      self.told[m.told] = m.round;
      if (m.told === "page" && self.holds) [self.holds, self.hold] = [false, true];
    };
    self.WebSocket = class extends Usual {
      constructor(...a) { super(...a), this.addEventListener("message", hears); }
      send(data) {
        if (self.hold && typeof data === "string" && JSON.parse(data).do === "page") return (self.hold = false), void (self.free = () => super.send(data));
        super.send(data);
      }
    };
  });
  await page.goto(at);
  // The page that waits has gone by itself, and this one runs.
  await page.waitForFunction(() => self.nihilo?.from() === "wire" && self.nihilo.now.row?.at > 0.2 && !self.nihilo.now.stale() && !self.nihilo.now.behind());
  // The page is opened once from here on.
  await page.evaluate(() => (self.marked = "still the same page"));
  const value = (id) => page.evaluate((id) => self.nihilo.tree().get(id)?.value, id);
  const said = () => page.evaluate(() => [...self.nihilo.now.lines().values()].flat().map((l) => l.text ?? l).join("\n"));
  const there = (what, f, arg) => page.waitForFunction(f, arg).catch((e) => { throw new Error(`${what}: ${e.message}`); });
  const check = (what, ok, seen) => { if (!ok) throw new Error(`${what}: ${JSON.stringify(seen)}`); };
  /** Whenever the page says so, nothing has been saved since. */
  const fresh = async () => {
    const told = await (await there("up to date", () => !self.nihilo.now.stale() && !self.nihilo.now.behind() && { ...self.told })).jsonValue();
    check("nothing has been saved since", told.changed === told.page, told);
    await page.evaluate((round) => (self.followed = round), told.changed);
  };
  const shown = () => page.locator(".found").innerText();

  const says = (word) => there(word, (word) => JSON.stringify([...self.nihilo.now.lines().values()]).includes(word), word);
  /** By the clock of the device, which is no faster than this computer. */
  const goes = async (seconds) => { const from = await page.evaluate(() => self.nihilo.now.row.at); await there(`${seconds} s more`, (at) => self.nihilo.now.row.at > at, from + seconds); };
  const press = async () => { for (const value of [1, 0]) { await goes(0.12); await page.evaluate((value) => self.nihilo.tell({ do: "set", id: "touch.pressed", value }), value); } await goes(0.05); };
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

  // The page has more than one connection, and what runs may be told on another one a moment earlier: looks in a row, 20 ms apart or more.
  const lasts = (all, wrong) => all.reduce(([now, most], n) => (wrong(n) ? [now + 1, Math.max(most, now + 1)] : [0, most]), [0, 0])[1];
  // Another program: the device is another one, and stands as the last one did.
  began = edit("fw/main.c", "touched", "poked");
  // Another program: the page is old from when the change is told until that runs, which may be less than a frame.
  const another = async () => {
    await there("a change is told", () => self.told.changed > self.followed && self.running >= self.told.changed);
    const aged = await page.evaluate(() => ({ of: self.told.changed, all: self.aged }));
    check("it was older than the source until then", aged.all[aged.of] === true, aged);
    await fresh();
  };
  await another();
  const firmware = Date.now() - began;
  // The new program runs, and only the rest of the page is still on its way: that is told apart, and goes with the page.
  const seen = (await page.evaluate(() => self.notices)).filter((n) => n.changed);
  check("the program is told to be old until the new one runs", lasts(seen, (n) => n.runs >= n.changed && n.stale) < 25, seen.filter((n) => n.runs >= n.changed && n.stale).slice(0, 5));
  // Where the board is known already the page may be there before the program runs, and then nothing of it is on its way.
  const sooner = seen.some((n) => n.page >= n.changed && n.runs < n.changed);
  check("the page is told to be on its way after that", sooner || seen.some((n) => n.runs >= n.changed && n.page < n.changed && n.behind), seen.slice(-5));
  const silent = (n) => n.runs >= n.changed && n.page < n.changed && !n.behind;
  check("nobody is left to find out that it is old", lasts(seen, silent) < 25, seen.filter(silent).slice(0, 5));
  await press();
  await says("poked");

  // Whatever somebody has moved stands on the page as it does in the device, whichever program that has.
  // The device tells its voltage and what was moved one after the other, and nothing old may come behind them.
  const supply = async (volts) => {
    const both = () => page.evaluate(() => ({ is: self.nihilo.valueOf("volts V5"), told: self.nihilo.controlValue(self.nihilo.controls().find((c) => c.id === "bench.volts")) }));
    await there(`${volts} V`, (volts) => Math.abs(self.nihilo.valueOf("volts V5") - volts) < 0.05 && self.nihilo.controlValue(self.nihilo.controls().find((c) => c.id === "bench.volts")) === volts, volts);
    await goes(0.1);
    const later = await both();
    check(`it stays at ${volts} V`, Math.abs(later.is - volts) < 0.05 && later.told === volts, later);
  };
  const turn = (volts) => page.evaluate((volts) => self.nihilo.set(self.nihilo.controls().find((c) => c.id === "bench.volts"), volts), volts);
  await turn(4.6);
  await supply(4.6);
  edit("fw/main.c", "poked", "pushed");
  await another();
  await supply(4.6);
  await press();
  await says("pushed");

  // One is saved, and while it is put in its place another one: the first is old when it stands there.
  await page.evaluate(() => (self.holds = true));
  const last = await page.evaluate(() => self.told.changed);
  edit("hw/main.nhl", "rtx: Res(2k)", "rtx: Res(3k)");
  await there("the first one", () => self.free);
  edit("hw/main.nhl", "rtx: Res(3k)", "rtx: Res(4.7k)");
  await there("the second one", (last) => self.told.changed === last + 2, last);
  await page.evaluate(() => self.free());
  await fresh();
  check("the second value", /^4\.7\s?k/.test(await value("rtx")), await value("rtx"));

  // It stands still, and slowly it goes on.
  const clock = () => page.evaluate(() => self.nihilo.now.row.at);
  await page.evaluate(() => self.nihilo.run(false));
  await there("it stands", () => !self.nihilo.view.running());
  await page.waitForTimeout(300);
  const stood = await clock();
  await page.waitForTimeout(300);
  check("it stands still", (await clock()) === stood, stood);
  await page.evaluate(() => (self.nihilo.pace(0.25), self.nihilo.run(true)));
  await goes(0.1);
  await page.evaluate(() => self.nihilo.pace(1));

  // A scenario begins at 0 with everything as it was at first, presses the button itself, and ends.
  await page.evaluate(() => self.nihilo.begin("touched"));
  await says("pushed");
  const first = await page.evaluate(() => self.nihilo.history.rows[0].at);
  check("the curves begin with it", first < 0.1, first);
  await there("it is over", () => self.nihilo.now.scenario() === null);
  await supply(5);
  // What is moved right after a beginning is not lost with what was before.
  await page.evaluate(() => { self.nihilo.history.rows[0].before = true, self.nihilo.begin(null), self.nihilo.set(self.nihilo.controls().find((c) => c.id === "bench.volts"), 4.7); });
  await there("the beginning", () => { const [first] = self.nihilo.history.rows; return first && !first.before && first.at < 0.1; });
  await supply(4.7);

  // Somebody else does something: this page tells it, too.
  const other = new WebSocket(process.argv[2]);
  await new Promise((done) => (other.onmessage = done));
  other.send(JSON.stringify({ do: "step", seconds: 0, set: { "bench.volts": 4.8 } }));
  await supply(4.8);
  other.close();

  // A mistake is told where it is, over the last one that worked.
  edit("hw/main.nhl", "rtx: Res(4.7k)", "rtx: Rez(4.7k)");
  await there("a mistake", () => self.nihilo.found().some((d) => d.severity === "error"));
  await there("it is old", () => document.querySelector(".room.stale"));
  const complaint = await shown();
  check("the place", complaint.includes("hw/main.nhl:") && /version before/.test(complaint), complaint);
  await page.screenshot({ path: "seen.png" });
  check("the last one goes on", /^4\.7\s?k/.test(await value("rtx")), await value("rtx"));
  edit("hw/main.nhl", "rtx: Rez(4.7k)", "rtx: Res(4.7k)");
  await there("repaired", () => !self.nihilo.now.stale() && !self.nihilo.found().some((d) => d.severity === "error"));

  // Taken back before anything of it was made: what is there is of these files, and is not old.
  await fresh();
  edit("hw/main.nhl", "rtx: Res(4.7k)", "rtx: Rez(4.7k)");
  await there("a mistake again", () => self.nihilo.now.stale() && self.nihilo.found().some((d) => d.severity === "error"));
  const wrong = await page.evaluate(() => (self.notices.length = 0, self.told.changed));
  edit("hw/main.nhl", "rtx: Rez(4.7k)", "rtx: Res(4.7k)");
  await there("not old at once", () => !self.nihilo.now.stale() && !self.nihilo.now.behind());
  await there("it has been looked at", () => self.running === self.told.changed);
  const back = (await page.evaluate(() => self.notices)).filter((n) => n.changed > wrong);
  check("before it was checked", back.some((n) => n.runs < n.changed) && lasts(back, (n) => n.stale) < 25, back.slice(0, 5));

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
