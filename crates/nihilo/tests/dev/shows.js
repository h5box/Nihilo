// What a device shows is seen on the page that nihilo dev serves, also after its source was saved again and again: shows.js WIRE lamps|display.
"use strict";
const { chromium } = require("playwright");
const fs = require("fs");
const path = require("path");

/** All of it at once: nobody may read half of a file. */
const save = (file, text) => { const beside = `${path.dirname(file)}/.${path.basename(file)}`; fs.writeFileSync(beside, text), fs.renameSync(beside, file); };
const at = process.argv[2].replace(/^ws/, "http").replace(/wire$/, "");

(async () => {
  const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await browser.newPage({ viewport: { width: 1000, height: 700 } }), problems = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.setDefaultTimeout(240000);
  // What the page takes from the server all the time: whatever it was given and has not ended.
  await page.addInitScript(() => {
    const Usual = WebSocket;
    [self.taken, self.refused] = [new Set(), []];
    // The last change that it was told of, and the last round that runs.
    [self.changed, self.runs] = [0, 0];
    self.WebSocket = class extends Usual {
      constructor(...a) {
        super(...a);
        // The page has more than one connection, and each counts for itself.
        this.asked = new Map();
        this.addEventListener("message", ({ data }) => {
          const m = typeof data === "string" ? JSON.parse(data) : {}, was = this.asked.get(m.id);
          if (m.told === "changed") self.changed = m.round;
          if (m.told === "new" || m.told === "same") self.runs = m.round;
          if (!was) return;
          this.asked.delete(m.id);
          if (m.error) self.refused.push([was, m.error[0].message]);
          else was.do === "stop" ? self.taken.delete(was.rows) : self.taken.add(m.rows);
        });
      }
      send(data) {
        const m = typeof data === "string" ? JSON.parse(data) : {};
        if (["rows", "shows", "stop"].includes(m.do)) this.asked.set(m.id, m);
        super.send(data);
      }
    };
  });
  await page.goto(at);
  const there = (what, f, arg) => page.waitForFunction(f, arg).catch((e) => { throw new Error(`${what}: ${e.message}`); });
  const check = (what, ok, seen) => { if (!ok) throw new Error(`${what}: ${JSON.stringify(seen)}`); };
  await there("a device", () => self.nihilo?.from() === "wire" && self.nihilo.now.row?.at > 0.1);

  if (process.argv[3] === "lamps") {
    // A lamp with a chip of its own is a picture of one pixel.
    await page.evaluate(() => { const [t] = self.nihilo.terminals(); self.nihilo.tell({ do: "say", id: t.id, text: "red\n" }); });
    await there("a red lamp", () => [...self.nihilo.now.shows.values()].some((m) => m.pixels?.length === 3 && m.pixels[0] > 20 && m.pixels[1] + m.pixels[2] < m.pixels[0] / 4));
  } else {
    const lit = () => self.nihilo.now.shows.get("oled")?.pixels?.filter((v) => v > 0).length > 100;
    await there("a picture", lit);
    await there("a board", () => !self.nihilo.now.stale() && !self.nihilo.now.behind());
    // What is ended is so when the server has said it: one that nobody ends stays.
    const taken = async () => { await there("one kind of rows and one of pictures, and no more", () => self.taken.size === 2); check("nothing is refused", !(await page.evaluate(() => self.refused.length)), await page.evaluate(() => self.refused)); };
    await taken();
    // For 20 s in which its lamp blinks, and for more than ten pictures, however long a busy computer without a graphics card takes for each: whatever has changed is drawn in the
    // next frame that the browser gives, or in the one after it if that had begun, every time, and the case is never black.
    const watched = await page.evaluate(async () => {
      const stage = self.nihilo.stage(), usual = stage.draw, wide = 80, dots = new Uint8Array(4 * wide * wide), black = [], late = [];
      let frames = 0, changes = 0, given = 0, waits = null;
      stage.draw = function (...a) {
        usual.apply(this, a);
        waits = null;
        const { gl, canvas } = this;
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        gl.readPixels((canvas.width - wide) / 2, (canvas.height - wide) / 2, wide, wide, gl.RGBA, gl.UNSIGNED_BYTE, dots);
        let dark = 0;
        for (let i = 0; i < dots.length; i += 4) dark += Math.max(dots[i], dots[i + 1], dots[i + 2]) < 12;
        frames++;
        if (dark > 0.6 * wide * wide) black.push(Math.round(performance.now()));
      };
      for (const name of ["freshen", "redraw"]) stage[name] = function () { changes++, (waits ??= given); return Object.getPrototypeOf(this)[name].call(this); };
      const begin = performance.now();
      await new Promise((done) => {
        const next = () => {
          // Two frames have been given since, and nothing was drawn in either.
          if (waits !== null && given - waits > 1) late.push([changes, given - waits]), (waits = given);
          given++;
          if (performance.now() - begin > 20000 && frames > 10) done();
          else requestAnimationFrame(next);
        };
        requestAnimationFrame(next);
      });
      for (const name of ["draw", "freshen", "redraw"]) delete stage[name];
      return { frames, changes, given, late, black };
    });
    check("whatever changed was drawn at once, and never black", watched.changes > 10 && !watched.late.length && !watched.black.length, watched);
    const main = fs.readFileSync("fw/main.c", "utf8");
    for (let round = 1; round <= 3; round++) {
      const before = await page.evaluate(() => self.changed);
      save("fw/main.c", `${main}\nconst char round_of_the_test[] __attribute__((used)) = "${round}";\n`);
      // How long the page is older than the source nobody can say: it may be over before the next frame.
      await there("a change is told", (before) => self.changed > before, before);
      await there("up to date", () => self.runs >= self.changed && !self.nihilo.now.stale() && !self.nihilo.now.behind());
      // Another temperature is another picture.
      await page.evaluate(() => (self.before = self.nihilo.now.shows.get("oled")));
      await page.evaluate((celsius) => self.nihilo.set(self.nihilo.controls().find((c) => c.id === "env.temperature"), celsius), 30 + round);
      await there(`a new picture after ${round} times`, () => { const now = self.nihilo.now.shows.get("oled"); return now !== self.before && now.pixels.some((v, i) => v !== self.before.pixels[i]); });
      await taken();
    }
  }
  if (problems.length) throw new Error(problems.join("\n"));
  await browser.close();
})().catch((e) => {
  console.error(e.message);
  process.exit(1);
});
