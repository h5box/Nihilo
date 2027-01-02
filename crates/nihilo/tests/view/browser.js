// What a person sees, read from pages in a real browser. `view.rs` starts this with the name of a check and a file that describes the job;
// the answer on the standard output is `{ problems: [..], numbers: {..} }`.
"use strict";
const { chromium } = require("playwright");
const fs = require("fs");
const path = require("path");

const GL = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"];
const NO_GL = ["--disable-3d-apis"];

const job = JSON.parse(fs.readFileSync(process.argv[3], "utf8"));
const problems = [];
const numbers = {};
const wrong = (...what) => problems.length < 40 && problems.push(what.join(" "));
const near = (a, b, by) => Math.abs(a - b) <= by;
const tidy = (text) => text.replace(/[\u00a0\s]+/g, " ").trim();

/** Opens a page and complains about every error, warning and request. */
async function open(browser, file, o = {}) {
  const context = await browser.newContext({
    viewport: o.phone ? { width: 390, height: 844 } : { width: 1280, height: 860 },
    hasTouch: !!o.phone, isMobile: !!o.phone, locale: o.locale ?? "en-US", colorScheme: o.dark ? "dark" : "light",
    // Most checks need not wait until something has slid to its place.
    reducedMotion: o.moves ? "no-preference" : "reduce", javaScriptEnabled: o.script !== false,
  });
  if (o.before) await context.addInitScript(o.before);
  const page = await context.newPage(), name = path.basename(file);
  // A computer without a graphics card says so itself.
  const usual = /GPU stall due to ReadPixels/, blind = /WebGL|WEBGL/;
  page.on("console", (m) => usual.test(m.text()) || (o.blind && blind.test(m.text())) || wrong(name, "console:", m.type(), m.text()));
  page.on("pageerror", (e) => wrong(name, "error:", e.message));
  page.on("request", (r) => r.url() === `file://${file}` || /^(data|blob):/.test(r.url()) || wrong(name, "requests", r.url()));
  await page.goto(`file://${file}`);
  if (o.script !== false) {
    await until(page, "the page", () => !!self.nihilo);
    if (!o.blind) await until(page, "the scene", () => !nihilo.scene().boards.length || !!nihilo.stage());
  }
  return page;
}
/** The rules of the page allow no text as a program, and waitForFunction is one. */
async function until(page, what, look, arg) {
  for (const end = Date.now() + 180000; !(await page.evaluate(look, arg)); await page.waitForTimeout(50)) if (Date.now() > end) throw new Error(`never: ${what}`);
}
/** What `look` tells as soon as it is as wanted, or what it still tells after a minute. */
async function becomes(page, look, wanted) {
  for (const end = Date.now() + 60000; ; await page.waitForTimeout(50)) {
    const is = await look();
    if (wanted(is) || Date.now() > end) return is;
  }
}
/** Two pictures of the browser later: whatever was asked of the page is drawn. */
const drawn = (page) => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
const settled = (page) => until(page, "a scene at rest", () => !nihilo.stage() || nihilo.stage().motions.size === 0);
const dataOf = async (page) => JSON.parse(await page.locator("#data").evaluate((e) => e.textContent));
const tabs = (page) => page.evaluate(() => nihilo.panels().filter((p) => p.when?.() ?? true).map((p) => p.id));

/** Where only words are read nobody waits for a picture, which without a graphics card takes all processors. */
const unseen = (page, yes) => page.evaluate((yes) => nihilo.stage()?.rests(yes), yes);

/** The sheet of this name with everything unfolded: a line for each thing that it tells, `## ` before what is above several. */
async function sheet(page, tab) {
  await page.evaluate((tab) => nihilo.view.tab.set(tab), tab);
  for (;;) {
    await drawn(page);
    if (!(await page.evaluate(() => { const shut = [...document.querySelectorAll(".sheet details.more:not([open])")]; shut.forEach((d) => (d.open = true)); return shut.length; }))) break;
  }
  return page.evaluate(() => {
    const out = [], words = (e) => {
      const all = [], walk = document.createTreeWalker(e, NodeFilter.SHOW_TEXT);
      while (walk.nextNode()) if (walk.currentNode.data.trim()) all.push(walk.currentNode.data.trim());
      return all.join(" ");
    };
    for (const e of document.querySelectorAll(".sheet h2, .sheet summary, .sheet li, .sheet p, .sheet .facts > :nth-child(odd), .sheet figcaption")) {
      if (e.localName === "li" && e.querySelector("li, details")) continue;
      if (e.localName === "h2") out.push(`## ${words(e)}`);
      else out.push(e.parentElement.className === "facts" ? `${words(e)} ${words(e.nextElementSibling)}` : words(e));
    }
    return out;
  });
}

const checks = {};

/** What the sheets say against what the reports say, worked out without the page; and the other language has the same numbers. */
checks.sheets = async (browser) => {
  for (const { page: file, wanted } of job.looks) {
    const page = await open(browser, file, { blind: true });
    for (const w of await page.evaluate(() => nihilo.sources().includes("recorded") ? [] : ["nothing was recorded"])) wrong(w);
    const zh = await open(browser, file, { locale: "zh-CN", blind: true });
    for (const [tab, lines] of Object.entries(wanted)) {
      const seen = (await sheet(page, tab)).map(tidy), should = lines.map(tidy);
      const i = should.findIndex((l, k) => l !== seen[k]);
      if (i >= 0 || seen.length !== should.length) wrong(tab, "line", i, "of", seen.length, "for", should.length, "should be", JSON.stringify(should[i] ?? null), "but is", JSON.stringify(seen[i < 0 ? should.length : i] ?? null));
      const digits = (all) => all.map((l) => (l.match(/\d[\d,.]*\d|\d/g) ?? []).sort().join(" "));
      const [a, b] = [digits(seen), digits((await sheet(zh, tab)).map(tidy))], k = a.findIndex((d, n) => d !== b[n]);
      if (k >= 0 || a.length !== b.length) wrong(tab, "in Chinese line", k, "has the numbers", b[k], "instead of", a[k], "of", seen[k]);
      numbers[tab] = seen.length;
    }
    await page.context().close();
    await zh.context().close();
  }
};

/** Both languages say the same things. */
checks.texts = async (browser) => {
  const flat = (o, ahead = "") => Object.entries(o).flatMap(([k, v]) => (typeof v === "string" ? [[ahead + k, v]] : flat(v, `${ahead}${k}.`)));
  for (const file of ["texts.js", "report-texts.js"]) {
    const text = fs.readFileSync(path.join(__dirname, "../../page", file), "utf8"), table = new Function(`${text.replace(/^export const \w+ =/m, "return")}`)();
    const [en, zh] = [new Map(flat(table.en)), new Map(flat(table.zh))], places = (t) => String((t.match(/\{\w+\}|`[^`]+`/g) ?? []).sort());
    // The names of the source are English already.
    for (const key of new Set([...en.keys(), ...zh.keys()])) {
      if (key.startsWith("names.") && !en.has(key)) continue;
      if (!en.has(key) || !zh.has(key)) wrong(file, key, "is there in one language only");
      else if (places(en.get(key)) !== places(zh.get(key))) wrong(file, key, "says something else in the other language");
    }
    numbers[file] = en.size;
  }
  const told = async (locale) => {
    const p = await open(browser, job.page, { locale, blind: true }), lang = await p.evaluate(() => document.documentElement.lang);
    if (!locale.startsWith(lang)) wrong("a browser in", locale, "gets a page in", lang);
    await p.context().close();
  };
  await told("en-US");
  await told("zh-CN");
};

/** What is shown of a run at one moment, at several of each run. */
checks.moments = async (browser) => {
  const page = await open(browser, job.page, { blind: true });
  const data = await dataOf(page);
  await page.evaluate(() => (nihilo.use("recorded"), nihilo.view.tab.set("run")));
  for (const run of data.played.runs) {
    await page.evaluate((name) => (nihilo.begin(name), nihilo.run(false)), run.name);
    for (const t of [0, 0.13, 0.5, 0.77, 1].map((s) => s * run.seconds)) {
      const seen = await page.evaluate(async (t) => {
        nihilo.run(false), nihilo.seek(t);
        await new Promise((done) => setTimeout(done, 160));
        const text = (e) => e?.textContent ?? "";
        return {
          at: nihilo.now.row.at, bar: text(document.querySelector(".bar")), marks: [...document.querySelectorAll(".sheet .mark")].map((e) => [e.classList.contains("good"), e.classList.contains("bad")]),
          said: [...document.querySelectorAll(".sheet pre.said")].map(text), lights: Object.fromEntries([...nihilo.now.shows].map(([id, m]) => [id, [...m.pixels.slice(0, 3)]])), faults: nihilo.now.faults().map((f) => f.text),
        };
      }, t);
      const where = `${run.name} at ${t}:`;
      if (!near(seen.at, t, 1e-9) || !tidy(seen.bar).includes(`${t.toFixed(1)} s / ${run.seconds.toFixed(1)} s`)) wrong(where, "the clock says", seen.at, tidy(seen.bar));
      run.promises.forEach((p, i) => {
        const [good, bad] = seen.marks[i] ?? [], open = t < (p.at ?? run.seconds) - 1e-9;
        if (good !== (!open && p.passed === true) || bad !== (!open && p.passed === false)) wrong(where, p.text, "is", open ? "open" : p.passed, "shown as", good, bad);
      });
      run.consoles.forEach((c, i) => {
        const lines = c.text.split("\n").map((l) => l.replace(/\r$/, "")), said = c.at ? lines.slice(0, c.at.filter((x) => x <= t + 1e-9).length) : lines;
        if (said.join("").trim() && seen.said[i]?.trimEnd() !== said.join("\n").trimEnd()) wrong(where, "the console shows", JSON.stringify(seen.said[i]?.slice(-60)), "for", JSON.stringify(said.join("\n").slice(-60)));
      });
      for (const l of run.lights) {
        const now = l.colours[Math.max(l.at.filter((x) => x <= t + 1e-9).length - 1, 0)];
        if (String(seen.lights[l.id]) !== String(now)) wrong(where, l.id, "shines", now, "shown as", seen.lights[l.id]);
      }
      const faults = run.log.filter((l) => l.at <= t + 1e-9).map((l) => l.text);
      if (String(faults) !== String(seen.faults)) wrong(where, "faults", seen.faults, "for", faults);
    }
  }
  numbers.runs = data.played.runs.length;
};

/** The moment at which a page shows its first run. */
checks.first = async (browser) => {
  for (const [file, wanted] of job.opens) {
    const page = await open(browser, file, { blind: true });
    const [time, share, end] = await page.evaluate(() => (nihilo.use("recorded"), [nihilo.now.row.at, Number(document.querySelector(".bar input[type=range]").value) / 1000, nihilo.history.recording.seconds]));
    if (!near(time, wanted, 1e-9) || !near(share * end, wanted, end / 1000)) wrong(file, "opens at", time, "with the slider at", share * end, "instead of", wanted);
    await page.context().close();
  }
};

/** Unpacked in the page is what was recorded. */
checks.samples = async (browser) => {
  const page = await open(browser, job.page, { blind: true }), data = await dataOf(page);
  await page.evaluate(() => nihilo.use("recorded"));
  let exact = 0;
  for (const run of data.played.runs) {
    await page.evaluate((name) => nihilo.begin(name), run.name);
    const mine = job.volts.filter((v) => v.run === run.name), units = new Map(run.waves.map((w) => [w.id, w.unit]));
    const volts = await page.evaluate((list) => { const at = new Map(nihilo.curves().map((c, i) => [c.id, i])); return list.map((s) => nihilo.history.recording.between(at.get(s.id), s.at)); }, mine);
    mine.forEach((s, i) => {
      if (!volts[i]) return wrong(s.id, "of", run.name, "is not there");
      const [low, high] = volts[i], slack = 1.01 * units.get(s.id) + 1e-5 + s.steep * 1e-9;
      // Known to the point and the nanosecond, or, in a wave that is too long, within the range of a two-thousandth of the run.
      exact += low === high;
      if (s.volts < low - slack || s.volts > high + slack) wrong(s.id, "at", s.at, "has", s.volts, "but shows", volts[i]);
    });
    const films = job.films.filter((f) => f.run === run.name);
    const shown = await page.evaluate((list) => list.map((f) => (nihilo.run(false), nihilo.seek(f.at), [...(nihilo.now.shows.get(f.id)?.pixels ?? [])])), films);
    films.forEach((f, i) => {
      const pixels = Buffer.from(f.pixels, "base64"), off = shown[i].filter((v, k) => v !== pixels[k]).length;
      if (off || shown[i].length !== pixels.length) wrong("picture of", f.id, "at", f.at, "has", off, "wrong dots of", shown[i].length);
    });
  }
  Object.assign(numbers, { points: job.volts.length, exact, pictures: job.films.length });
};

// ---------------------------------------------------------------------------
// The device in 3D

/** Inside the page: draws until shadows and edges are fine and gives the colours at points of the canvas. */
function colours(points) {
  const s = nihilo.stage(), { canvas } = s;
  s.fit(false, performance.now());
  for (let i = 0; i < 6; i++) s.draw(i);
  const copy = Object.assign(document.createElement("canvas"), { width: canvas.width, height: canvas.height }), c = copy.getContext("2d", { willReadFrequently: true });
  c.drawImage(canvas, 0, 0);
  const dense = canvas.width / canvas.clientWidth, all = c.getImageData(0, 0, copy.width, copy.height).data;
  return points.map((p) => {
    const [x, y] = s.project(p).map((v) => Math.floor(v * dense));
    if (x < 0 || y < 0 || x >= copy.width || y >= copy.height) return null;
    return [...all.subarray(4 * (y * copy.width + x), 4 * (y * copy.width + x) + 3)];
  });
}

/** Inside the page: the colours of the picture of the board at places of it. */
async function painted([points, top]) {
  const { board } = nihilo.scene().models[0], kept = (self.photos ??= {}), side = top ? "top" : "bottom";
  if (!kept[side]) {
    const image = Object.assign(new Image(), { src: board[side] });
    await image.decode();
    const copy = Object.assign(document.createElement("canvas"), { width: image.naturalWidth, height: image.naturalHeight }), c = copy.getContext("2d", { willReadFrequently: true });
    c.drawImage(image, 0, 0);
    kept[side] = c.getImageData(0, 0, copy.width, copy.height);
  }
  const { data: all, width } = kept[side];
  return points.map(([x, y]) => {
    // A pixel on the screen covers some of the picture.
    const covered = [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1]].map((d) => {
      const [px, py] = [(top ? x : board.width - x) + board.margin, board.height - y + board.margin].map((v, k) => Math.round(v * board.pixels_per_mm) + d[k]);
      return all.subarray(4 * (py * width + px), 4 * (py * width + px) + 3);
    });
    return [0, 1, 2].map((k) => covered.reduce((sum, c) => sum + c[k], 0) / covered.length);
  });
}

/** Metal reflects grey or gold, the mask is green or blue: told apart by what they have more than red. */
const metallic = ([r, g, b]) => r > 45 && Math.max(g, b) - r < 0.16 * Math.max(r, g, b);
/** Around a place of the board, mm. */
const STEPS = [-1.5, -1, -0.5, 0, 0.5, 1, 1.5];
/** So much beside it the picture must not fit any more, mm. */
const SHIFT = 0.25;
const bright = ([r, g, b]) => r + g + b;
/** The parts are gone, or back. */
const alone = (page, yes) => page.evaluate((yes) => { const s = nihilo.stage(); s.hide(s.shape.bodies.filter((b) => b.part !== undefined).map((b) => b.id), yes); }, yes);

function correlation(pairs) {
  const mean = (k) => pairs.reduce((sum, p) => sum + p[k], 0) / pairs.length, [a, b] = [mean(0), mean(1)];
  const sum = (of) => pairs.reduce((sum, p) => sum + of(p[0] - a, p[1] - b), 0);
  return sum((x, y) => x * y) / Math.sqrt(sum((x) => x * x) * sum((_, y) => y * y));
}
/** Inside the page: what is hit at points of the world, by the number of the part. */
const hits = ([points, reach]) => points.map((p) => nihilo.stage().pick(...nihilo.stage().project(p), reach)?.body.part ?? null);
/** Only the bare board with its parts is there. */
const bare = (page, yes) => page.evaluate((yes) => { const s = nihilo.stage(); s.hide(s.shape.bodies.filter((b) => b.board !== undefined && b.group !== 0).map((b) => b.id), yes); }, yes);

checks.places = async (browser) => {
  const page = await open(browser, job.page), data = await dataOf(page), [model] = data.scene.models, parts = data.report[0].parts;
  await page.evaluate(() => nihilo.run(false));
  await settled(page);
  const bodies = await page.evaluate(() => nihilo.stage().shape.bodies.filter((b) => b.part !== undefined).map((b) => ({ part: b.part, low: b.low, high: b.high, group: b.group, kind: b.kind })));

  // Every real part is there once, where the layout puts it, and on its side.
  const own = bodies.filter((b) => b.kind !== "plunger"), found = new Map(own.map((b) => [b.part, b]));
  if (found.size !== own.length || own.length !== job.parts.length) wrong(own.length, "bodies for", job.parts.length, "parts");
  for (const p of job.parts) {
    const b = found.get(p.part);
    if (!b) return wrong(p.path, "is not in the picture");
    for (const k of [0, 1, 2]) {
      const [low, high] = [b.low[k], b.high[k]];
      if (low > p.inner[0][k] + 0.35 || high < p.inner[1][k] - 0.35) wrong(p.path, "does not fill its place in", "xyz"[k], [low, high], "for", [p.inner[0][k], p.inner[1][k]]);
      if (low < p.outer[0][k] - 0.35 || high > p.outer[1][k] + 0.35) wrong(p.path, "leaves its place in", "xyz"[k], [low, high], "of", [p.outer[0][k], p.outer[1][k]]);
    }
  }

  // Closed means closed, with everything inside.
  const [lid, base, apart, top] = await page.evaluate(() => {
    const s = nihilo.stage(), box = (kind) => { const all = s.shape.bodies.filter((b) => b.kind === kind); return { low: [0, 1, 2].map((k) => Math.min(...all.map((b) => b.low[k]))), high: [0, 1, 2].map((k) => Math.max(...all.map((b) => b.high[k]))) }; };
    return [box("lid"), box("base"), s.apart, Math.max(...s.shape.bodies.filter((b) => b.group === 1).map((b) => b.high[2]))];
  });
  if (apart !== 0) wrong("the device is not closed at first");
  if (!near(lid.low[2], base.high[2], 0.02)) wrong("a gap between base and lid:", base.high[2], lid.low[2]);
  const { mm } = data.report[0].facts.size;
  for (const k of [0, 1]) if (!near(lid.high[k] - lid.low[k], mm[k], 0.02)) wrong("the lid is", lid.high[k] - lid.low[k], "wide, not", mm[k]);
  const shafts = new Map(job.parts.filter((p) => p.shaft).map((p) => [p.part, p.outer]));
  for (const b of own) for (const k of [0, 1, 2]) {
    const [low, high] = [Math.min(lid.low[k], base.low[k]), Math.max(k === 2 ? top : lid.high[k], base.high[k])];
    // Nothing but a shaft for a knob, and that up to its tip.
    const [least, most] = k === 2 && shafts.has(b.part) ? shafts.get(b.part).map((c) => c[k]) : [low, high];
    if (b.low[k] < Math.min(low, least) - 0.01 || b.high[k] > Math.max(high, most) + 0.01) wrong(parts[b.part].path, "sticks out of the case in", "xyz"[k]);
  }

  // The board as it is drawn is the picture of the board, seen from anywhere.
  await bare(page, true);
  const { board } = model, look = async (o) => { await page.evaluate((o) => nihilo.stage().look({ near: 0.8, shift: [0, 0], aim: [0, 0, 0], ...o }), o); await settled(page); };
  for (const [side, turn, tilt] of [["top", 0, 1.5], ["top", -0.6, 0.9], ["bottom", 0, -1.5], ["bottom", 0.7, -0.8]]) {
    const top = side === "top", z = top ? 0 : -board.thickness;
    await look({ turn, tilt });
    const free = await page.evaluate(([all, z]) => {
      const s = nihilo.stage(), known = new Map(), bare = (x, y) => {
        const place = String([x, y]);
        if (!known.has(place)) { const hit = s.pick(...s.project([x, y, z])); known.set(place, !hit || hit.body.part === undefined); }
        return known.get(place);
      };
      return all.filter(([x, y]) => bare(x, y) && bare(x + 0.5, y) && bare(x - 0.5, y) && bare(x, y + 0.5) && bare(x, y - 0.5));
    }, [job.grid, z]);
    const pads = job.pads.filter((p) => p.top === top).map((p) => [...p.at, z]);
    const shown = await page.evaluate(colours, free.map((p) => [...p, z]));
    // Light and shadow lie softly over the picture, so a place counts by how much brighter it is than its surroundings.
    const places = new Map(free.map((p, i) => [String(p), i]));
    const beside = free.map(([x, y]) => STEPS.flatMap((dx) => STEPS.map((dy) => places.get(String([x + dx, y + dy])))).filter((j) => j !== undefined && shown[j]));
    const kept = free.map((_, i) => i).filter((i) => shown[i]);
    const contrast = (of) => kept.map((i) => bright(of[i]) - beside[i].reduce((sum, j) => sum + bright(of[j]), 0) / beside[i].length), is = contrast(shown);
    const alike = async (dx, dy) => { const should = contrast(await page.evaluate(painted, [free.map(([x, y]) => [x + dx, y + dy]), top])); return correlation(is.map((v, i) => [v, should[i]])); };
    const right = await alike(0, 0);
    let off = 0;
    for (const [dx, dy] of [[SHIFT, 0], [-SHIFT, 0], [0, SHIFT], [0, -SHIFT]]) off = Math.max(off, await alike(dx, dy));
    numbers[`${side} ${tilt}`] = { places: kept.length, alike: right, shifted: off };
    if (kept.length < 1000) wrong(side, "only", kept.length, "places of the board to compare");
    if (!(right > 0.75)) wrong(side, "at", turn, tilt, "is drawn unlike its picture:", right.toFixed(3));
    if (!(off < right - 0.2)) wrong(side, "shifted it looks as good:", off, "against", right);

    // Every pad is metal in both. The parts are taken off for that: beside a foot one sees a pad and that foot in one dot, and which, hangs on where the
    // eye stands to a hair, and so on how high the letters of this computer are.
    await alone(page, true);
    await look({ turn, tilt });
    const was = await page.evaluate(painted, [pads, top]), now = await page.evaluate(colours, pads);
    pads.forEach((p, i) => {
      if (!metallic(was[i])) wrong("the picture has no metal at the pad", p);
      if (!now[i] || !metallic(now[i])) wrong(side, "no metal is drawn at the pad", p, now[i]);
    });
    numbers[`pads ${side} ${tilt}`] = pads.length;
    await alone(page, false);
  }

  // A click on a part finds that part.
  for (const top of [true, false]) {
    await look({ turn: 0, tilt: top ? 1.55 : -1.55, near: 1 });
    const mine = job.parts.filter((p) => p.top === top && !p.covered), got = await page.evaluate(hits, [mine.map((p) => p.click), 3]);
    mine.forEach((p, i) => got[i] !== p.part && wrong("a click on", p.path, "finds", parts[got[i]]?.path));
  }

  // The displays show what the firmware drew, the right way up.
  for (const s of job.screens) {
    const screen = await page.evaluate((part) => { const { corner, lit } = nihilo.stage().screens.get(`0 ${part}`); return { part, corner, size: lit }; }, s.part);
    await page.evaluate(([run, at]) => (nihilo.use("recorded"), nihilo.begin(run), nihilo.run(false), nihilo.seek(at)), [s.run, s.at]);
    await look({ turn: 0, tilt: 1.55, near: 0.42 });
    const points = await page.evaluate(({ part, corner, size, width, height }) => {
      const st = nihilo.stage(), all = [];
      for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) all.push(st.placed(0, part, [corner[0] + ((x + 0.5) / width) * size[0], corner[1] + (1 - (y + 0.5) / height) * size[1], corner[2] + 0.03]).at);
      return all;
    }, { ...screen, ...s });
    const middle = points[(s.height >> 1) * s.width + (s.width >> 1)];
    await page.evaluate((m) => { const st = nihilo.stage(), { centre } = st.frame_; st.eye.aim = [0, 1, 2].map((k) => m[k] - centre[k] - st.walked[k]); }, middle);
    const shown = await page.evaluate(colours, points), pixels = Buffer.from(s.pixels, "base64");
    let [same, lit] = [0, 0];
    shown.forEach((c, i) => {
      if (!c) return wrong("the display is not in sight");
      same += (Math.max(...c) > 150) === pixels[i] > 127;
      lit += pixels[i] > 127;
    });
    numbers.display = same / shown.length;
    if (!lit || same / shown.length < 0.97) wrong("the display shows", (same / shown.length).toFixed(3), "of its picture");
  }
};

// ---------------------------------------------------------------------------
// Pages of all kinds

/** Inside the page: text over text, text that is cut off, things wider than the window, text one can hardly read. */
function crowded() {
  const out = [], width = document.documentElement.clientWidth;
  if (document.documentElement.scrollWidth > width) out.push(`the page is ${document.documentElement.scrollWidth} wide in a window of ${width}`);
  const short = (e) => `${e.tagName.toLowerCase()}.${e.className} "${e.textContent.trim().slice(0, 40)}"`;
  const dots = Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", { willReadFrequently: true });
  // Whatever way a colour is written in.
  const colour = (text) => { dots.clearRect(0, 0, 1, 1), (dots.fillStyle = text), dots.fillRect(0, 0, 1, 1); const [r, g, b, a] = dots.getImageData(0, 0, 1, 1).data; return [r, g, b, a / 255]; };
  const over = (a, b) => [0, 1, 2].map((i) => a[i] * a[3] + b[i] * (1 - a[3]));
  const ground = (e) => {
    const layers = [];
    for (let x = e; x; x = x.parentElement) {
      const c = colour(getComputedStyle(x).backgroundColor);
      if (c[3] > 0) layers.push(c);
      if (c[3] === 1) break;
    }
    return layers.reverse().reduce((under, c) => over(c, under), [255, 255, 255]);
  };
  const bright = (c) => c.slice(0, 3).map((v) => (v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
  const places = [], walk = document.createTreeWalker(document.getElementById("page"), NodeFilter.SHOW_TEXT);
  // Above the picture lies what floats there: that may lie over it, and over nothing else.
  const floats = (e) => !e.closest(".sheet");
  while (walk.nextNode()) {
    const node = walk.currentNode, e = node.parentElement;
    if (!node.data.trim() || e.closest("option, svg") || !e.checkVisibility()) continue;
    const style = getComputedStyle(e), under = ground(e), [fore, back] = [bright(over(colour(style.color), under)), bright(under)];
    const contrast = (Math.max(fore, back) + 0.05) / (Math.min(fore, back) + 0.05), large = parseFloat(style.fontSize) >= 24 || (parseFloat(style.fontSize) >= 18.6 && style.fontWeight >= 700);
    if (!e.closest(":disabled") && contrast < (large ? 3 : 4.5)) out.push(`contrast ${contrast.toFixed(2)}: ${short(e)}`);
    const range = document.createRange();
    range.selectNodeContents(node);
    for (const r of range.getClientRects()) {
      let box = { left: r.left, right: r.right, top: r.top, bottom: r.bottom };
      for (let x = e; x && x.id !== "page"; x = x.parentElement) {
        const { overflowX, overflowY } = getComputedStyle(x);
        if (overflowX === "visible" && overflowY === "visible") continue;
        const b = x.getBoundingClientRect();
        if (overflowX === "hidden" && (box.right > b.right + 1 || box.left < b.left - 1)) out.push(`cut off: ${short(e)}`);
        box = { left: Math.max(box.left, b.left), right: Math.min(box.right, b.right), top: Math.max(box.top, b.top), bottom: Math.min(box.bottom, b.bottom) };
      }
      if (box.right - box.left < 1 || box.bottom - box.top < 1) continue;
      if (box.right > width + 1 || box.left < -1) out.push(`beside the window: ${short(e)}`);
      places.push({ ...box, e, floats: floats(e) });
    }
  }
  places.sort((a, b) => a.top - b.top);
  places.forEach((a, i) => {
    for (let j = i + 1; j < places.length && places[j].top < a.bottom - 5; j++) {
      const b = places[j];
      if (a.floats === b.floats && a.e !== b.e && Math.min(a.right, b.right) - Math.max(a.left, b.left) > 2 && Math.min(a.bottom, b.bottom) - b.top > 5) out.push(`text over text: ${short(a.e)} and ${short(b.e)}`);
    }
  });
  const broken = [...document.querySelectorAll("#page *")].filter((e) => !e.children.length && !e.closest("pre, code") && /undefined|NaN|\[object|\bnull\b|Infinity|(^|[^{])\{\w+\}/.test(e.textContent)).map((e) => `broken text: ${short(e)}`);
  return [...new Set([...out, ...broken])].slice(0, 12);
}

/** Every sheet with all that is folded in it, and nothing wrong with any. */
async function sound(page, name, o) {
  const where = `${name} ${JSON.stringify(o)}`;
  await unseen(page, true);
  for (const tab of await tabs(page)) {
    const lines = await sheet(page, tab);
    if (!lines.join("").trim() && !["run", "plots", "explode"].includes(tab)) wrong(where, tab, "is empty");
    for (const c of await page.evaluate(crowded)) wrong(where, tab, c);
  }
  await unseen(page, false);
  if ((await page.evaluate(() => typeof hacked)) !== "undefined") wrong(where, "text of the device was run");
}

/** A window as it is dragged smaller: down to the smallest phone, and there with letters as wide as those of another system. */
async function narrowed(page, name) {
  const usual = page.viewportSize();
  for (const [width, spacing] of [[1024, ""], [768, ""], [360, ""], [320, ""], [320, "0.06em"]]) {
    await page.setViewportSize({ width, height: 800 });
    await page.evaluate((s) => new Promise((done) => ((document.body.style.letterSpacing = s), requestAnimationFrame(() => requestAnimationFrame(done)))), spacing);
    for (const tab of await tabs(page)) {
      await sheet(page, tab);
      for (const c of await page.evaluate(crowded)) wrong(name, "in a window of", width, spacing && "with wide letters", tab, c);
    }
  }
  await page.evaluate(() => (document.body.style.letterSpacing = ""));
  await page.setViewportSize(usual);
}

checks.odd = async (browser, launch) => {
  const none = await launch(NO_GL);
  for (const { name, file, verdict, board } of job.pages) {
    for (const [b, o] of [[browser, { phone: true, locale: "zh-CN", dark: true }], [none, { blind: true }]]) {
      const page = await open(b, file, o);
      await sound(page, name, o);
      await page.evaluate(() => nihilo.view.tab.set("checks"));
      const is = await becomes(page, () => page.evaluate(() => document.querySelector(".sheet .verdict")?.className.replace("verdict", "").trim()), (is) => is === verdict);
      if (is !== verdict) wrong(name, "is", JSON.stringify(is), "instead of", JSON.stringify(verdict));
      // Without a graphics card everything but the picture is there, and somebody says why it is not.
      if (board && (await page.evaluate(() => !!nihilo.stage())) !== (b === browser)) wrong(name, "the scene:", !!o.blind);
      if (b === none) await narrowed(page, name);
      await page.context().close();
    }
    const page = await open(browser, file, { script: false });
    const [title, pictures] = [await page.locator("h1").first().textContent(), await page.locator(".still img").evaluateAll((all) => all.filter((i) => i.naturalWidth > 100 && i.checkVisibility()).length)];
    if (!title || pictures !== (board ? 2 : 0)) wrong(name, "without scripts:", title, pictures, "pictures");
    await page.context().close();
  }
};

/** The whole page in every size and language, light and dark, live and recorded. */
checks.looks = async (browser) => {
  for (const o of [{ locale: "en-US" }, { locale: "zh-CN", dark: true }, { phone: true, locale: "en-US", dark: true }, { phone: true, locale: "zh-CN" }]) {
    const page = await open(browser, job.page, o);
    for (const source of await page.evaluate(() => nihilo.sources())) {
      await page.evaluate((s) => nihilo.use(s), source);
      await sound(page, source, o);
      // Each part, with all that is told about it.
      if (!o.phone) continue;
      await unseen(page, true);
      for (const id of (await page.evaluate(() => [...nihilo.tree().keys()])).slice(0, 60)) {
        await page.evaluate((id) => nihilo.choose(id), id);
        await drawn(page);
        for (const c of await page.evaluate(crowded)) wrong(id, JSON.stringify(o), c);
      }
      await page.evaluate(() => nihilo.choose(null));
      await unseen(page, false);
    }
    await page.context().close();
  }
};

// ---------------------------------------------------------------------------
// Rest and hands

/** Counts whatever a page does by itself. */
const WATCH = () => {
  self.done = 0;
  for (const name of ["requestAnimationFrame", "setTimeout"]) { const real = self[name]; self[name] = (f, ...rest) => real((...a) => (self.done++, f(...a)), ...rest); }
};

checks.rest = async (browser) => {
  for (const [name, o] of [["page", {}], ["open", {}], ["page", { phone: true }]]) {
    const page = await open(browser, job[name], { before: WATCH, moves: true, ...o }), where = `${name} ${JSON.stringify(o)}`;
    const session = await page.context().newCDPSession(page);
    await session.send("Performance.enable");
    const spent = async () => (await session.send("Performance.getMetrics")).metrics.find((m) => m.name === "ScriptDuration").value;
    // Nothing runs in it: the recording stands. The picture may become finer for a while, so a second and a half has to come in which nothing happens.
    await page.evaluate(() => (nihilo.use("recorded"), nihilo.run(false)));
    const rests = async (when) => {
      for (let tries = 1; ; tries++) {
        const state = () => page.evaluate(() => [nihilo.stage().frames, self.done]), [before, busy] = [await state(), await spent()];
        await page.waitForTimeout(1500);
        const [now, idle] = [await state(), (await spent()) - busy], quiet = String(now) === String(before);
        if (!quiet && tries < 16) continue;
        if (!quiet) wrong(where, when, "the page works while nobody moves it: frames, calls", before, now);
        if (idle > 0.05) wrong(where, when, "scripts ran for", idle, "s of an idle second and a half");
        numbers[`${where} ${when}`] = idle;
        return now[0];
      }
    };
    const still = await rests("at first");
    // It wakes up when somebody does something, and rests again.
    await page.evaluate(() => nihilo.stage().look({ near: 0.8 }));
    await until(page, "another picture", (n) => nihilo.stage().frames > n, still);
    await rests("after it was moved");
    await page.context().close();
  }
};

/** A long plate with a rounded edge, all but one of its triangles slivers from a corner that lies almost in line with the edge: still all of the
 *  plate is one shade. */
checks.shades = async (browser) => {
  const [corners, triangles, step] = [[], [], 0.01];
  const add = (...p) => corners.push(p.map((x) => Math.round(x / step))) - 1, [far, other] = [add(-50, -1, 0), add(200, -40, 0)];
  const rows = Array.from({ length: 101 }, (_, i) => [0, 15, 30, 45].map((a) => add(i, 3 * Math.sin((a * Math.PI) / 180), 3 * Math.cos((a * Math.PI) / 180) - 3)));
  for (let i = 0; i < 100; i++) {
    triangles.push([far, rows[i + 1][0], rows[i][0]]);
    for (let k = 0; k < 3; k++) triangles.push([rows[i][k], rows[i + 1][k], rows[i + 1][k + 1]], [rows[i][k], rows[i + 1][k + 1], rows[i][k + 1]]);
  }
  triangles.push([far, other, rows[100][0]]);
  // As the shape of a link: seven bits a corner's direction has on the graphics card.
  const skin = { corners: corners.flatMap((p, i) => p.map((x, a) => x - (i ? corners[i - 1][a] : 0))), triangles: triangles.flat().map((x, i, all) => x - (i ? all[i - 1] : 0)) };
  const text = fs.readFileSync(job.page, "utf8"), from = text.indexOf('id="data">') + 'id="data">'.length, to = text.indexOf("</script>", from), data = JSON.parse(text.slice(from, to)), none = { at: [0, 0, 0], turn: [1, 0, 0, 0] };
  data.scene = { links: [{ name: "plate", parent: null, moves: "Not", pose: none, stands: none, solids: [], skins: [{ shape: 0, pose: none }] }], shapes: [skin], models: [], boards: [] };
  Object.assign(data, { report: null, played: null, own: null, what: { ...data.what, tree: [] } });
  const plate = job.page.replace(/\.html$/, "-plate.html");
  fs.writeFileSync(plate, text.slice(0, from) + JSON.stringify(data).replaceAll("</", "<\\/") + text.slice(to));
  const page = await open(browser, plate);
  await until(page, "the plate", () => nihilo.stage()?.shape.bodies.length === 1);
  const list = await page.evaluate(() => { const { bytes } = nihilo.stage().shape, d = new DataView(bytes.buffer), out = []; for (let i = 0; i < bytes.length; i += 24) out.push(Math.abs(d.getInt8(i + 14)) / 127); return out; });
  let [worst, bent] = [0, 0];
  if (list.length !== 3 * triangles.length) wrong(list.length, "corners are drawn, not", 3 * triangles.length);
  triangles.forEach((t, f) => {
    const off = [0, 1, 2].map((k) => (Math.acos(Math.min(1, list[3 * f + k])) * 180) / Math.PI);
    if (t.every((i) => corners[i][2] === 0)) worst = Math.max(worst, ...off);
    else bent = Math.max(bent, ...off);
  });
  if (!(worst < 7.3) || !(bent > 35)) wrong("a flat face bends by", worst, "degrees at its corners, the rounding beside it by", bent);
  numbers.degrees = worst;
};

checks.hands = async (browser) => {
  const page = await open(browser, job.page), eye = () => page.evaluate(() => ({ ...nihilo.stage().eye }));
  await page.evaluate(() => (nihilo.use("recorded"), nihilo.run(false)));
  await settled(page);
  const changed = async (what, act, test) => {
    const before = await eye();
    await act();
    await settled(page);
    const now = await eye();
    if (!test(before, now)) wrong(what, JSON.stringify(before), "to", JSON.stringify(now));
  };
  const canvas = page.locator("canvas.scene"), box = await canvas.boundingBox(), cx = box.x + box.width / 2, cy = box.y + box.height * 0.45;
  const pull = async (dx, dy) => {
    await page.mouse.move(cx, cy);
    await page.mouse.down();
    await page.mouse.move(cx + dx / 2, cy + dy / 2);
    await page.mouse.move(cx + dx, cy + dy);
    await page.mouse.up();
  };
  await changed("a drag to the right turns it", () => pull(120, 0), (a, b) => b.turn < a.turn - 0.2 && near(a.tilt, b.tilt, 1e-9));
  await changed("a drag down shows it from above", () => pull(0, 60), (a, b) => b.tilt > a.tilt + 0.1);
  await changed("the wheel zooms", () => page.mouse.wheel(0, -240), (a, b) => b.near < a.near);
  await canvas.focus();
  for (const [key, test] of [
    ["ArrowLeft", (a, b) => b.turn > a.turn], ["ArrowRight", (a, b) => b.turn < a.turn], ["ArrowUp", (a, b) => b.tilt < a.tilt], ["ArrowDown", (a, b) => b.tilt > a.tilt],
    ["+", (a, b) => b.near < a.near], ["-", (a, b) => b.near > a.near], ["Home", (_, b) => b.near === 1 && !b.shift[0] && !b.shift[1]],
  ]) await changed(`the key ${key}`, () => page.keyboard.press(key), test);

  // Taken apart and put together again, also when a hand turns it meanwhile.
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.evaluate(() => nihilo.view.tab.set("explode"));
  await page.getByRole("button", { name: "Exploded", exact: true }).click();
  await pull(40, 10);
  await settled(page);
  if (!near(await page.evaluate(() => nihilo.stage().apart), 1, 1e-6)) wrong("it stays half open");
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.getByRole("button", { name: "Assembled", exact: true }).click();
  await settled(page);
  if ((await page.evaluate(() => nihilo.stage().apart)) !== 0) wrong("it does not close");

  // A part from the tree, then by a click, then none.
  const chosen = () => page.evaluate(() => nihilo.view.chosen());
  await page.evaluate((id) => nihilo.choose(id), job.part);
  if (!(await page.locator(".one h2").count())) wrong("nobody says what is chosen");
  await page.evaluate(() => (nihilo.choose(null), nihilo.view.tab.set("board")));
  await page.evaluate(() => nihilo.stage().look({ turn: 0, tilt: 1.5, near: 1, shift: [0, 0], aim: [0, 0, 0] }));
  await settled(page);
  await drawn(page);
  const spot = await page.evaluate((p) => nihilo.stage().project(p), job.click);
  await page.mouse.click(box.x + spot[0], box.y + spot[1]);
  if ((await chosen()) !== job.clicked) wrong("a click on", job.clicked, "finds", await chosen());
  await canvas.press("Escape");
  if (await chosen()) wrong("Escape leaves", await chosen());

  // The temperature lies over the board, the hottest place darkest.
  await page.evaluate(() => nihilo.view.tab.set("heat"));
  if (!(await becomes(page, () => page.locator(".scale").isVisible(), (is) => is))) wrong("no scale for the temperature");
  await drawn(page);
  await settled(page);
  const [hot, cold] = await page.evaluate(colours, job.warm);
  if (!(bright(hot) < bright(cold) - 60 && hot[0] > hot[2] + 30)) wrong("hot and cold look like", hot, cold);

  // Another language keeps what one has chosen.
  await page.evaluate((id) => (nihilo.seek(1.7), nihilo.choose(id)), job.part);
  const state = () => page.evaluate(() => JSON.stringify([nihilo.now.scenario(), nihilo.now.row.at, nihilo.view.chosen(), nihilo.view.tab()])), before = await state();
  await page.locator(".eye button").last().click();
  if (!(await page.evaluate(() => document.documentElement.lang)).startsWith("zh") || (await state()) !== before) wrong("another language gives", await state(), "for", before);
  await page.locator(".eye button").last().click();

  // Time: play, pause, a click on an event, the ends of the slider.
  await page.evaluate(() => (nihilo.choose(null), nihilo.view.tab.set("run"), nihilo.seek(0), nihilo.pace(0.1)));
  // At a tenth, or a recording of one second is over before a busy machine has clicked again.
  const play = page.locator(".bar button").first(), at = () => page.evaluate(() => nihilo.now.row.at), end = await page.evaluate(() => nihilo.history.recording.seconds);
  await play.click();
  await until(page, "it plays", () => nihilo.now.row.at > 0.1);
  await play.click();
  await until(page, "it is stopped", () => !nihilo.view.running());
  await drawn(page);
  const stood = await at();
  await page.waitForTimeout(200);
  if ((await at()) !== stood || stood >= end) wrong("pause does not pause", stood, await at());
  await page.evaluate(() => nihilo.pace(1));
  await page.locator(".bar select").first().selectOption(job.second.run);
  await page.evaluate(() => nihilo.run(false));
  await page.locator(".sheet .tree button").first().click();
  if (!near(await at(), job.second.at, 1e-9)) wrong("the event leads to", await at(), "not", job.second.at);
  // The slider follows a beat later. A key that comes before finds it where it was, and at its end already it would not move.
  await until(page, "the slider at the event", () => Math.abs(document.querySelector(".bar input[type=range]").value / 1000 - nihilo.now.row.at / nihilo.history.recording.seconds) < 0.001);
  await page.locator(".bar input[type=range]").press("End");
  if (!near(await at(), await page.evaluate(() => nihilo.history.recording.seconds), 1e-6)) wrong("the End of the slider is", await at());

  // Another size, a lost graphics card, light instead of dark.
  await page.evaluate(() => (nihilo.view.tab.set("run"), nihilo.stage().look({ turn: -0.6, tilt: 0.5, near: 1, shift: [0, 0], aim: [0, 0, 0] })));
  await settled(page);
  await drawn(page);
  const looksLike = () => page.evaluate(colours, [[25, 19, 8], [10, 10, 8], [40, 30, 8]]), picture = await looksLike();
  const fits = () => { const { canvas } = nihilo.stage(); return Math.abs(canvas.width - canvas.clientWidth * devicePixelRatio) < 2; };
  await page.setViewportSize({ width: 800, height: 700 });
  await until(page, "the smaller canvas", fits);
  await page.setViewportSize({ width: 1280, height: 860 });
  await until(page, "the larger canvas", fits);
  await page.evaluate(async () => {
    const s = nihilo.stage(), lost = s.gl.getExtension("WEBGL_lose_context"), event = (name) => new Promise((done) => s.canvas.addEventListener(name, done, { once: true }));
    const [gone, back] = [event("webglcontextlost"), event("webglcontextrestored")];
    lost.loseContext();
    await gone;
    await new Promise((done) => setTimeout(done, 50));
    lost.restoreContext();
    await back;
  });
  const alike = (again) => picture.every((c, i) => c.every((v, k) => near(v, again[i]?.[k], 12))), again = await becomes(page, looksLike, alike);
  if (!alike(again)) wrong("after a lost card it looks like", again, "before", picture);
  await page.context().close();

  // Fingers: sideways turns, two zoom.
  const phone = await open(browser, job.page, { phone: true });
  await phone.evaluate(() => (nihilo.use("recorded"), nihilo.run(false)));
  await settled(phone);
  const b = await phone.locator("canvas.scene").boundingBox(), session = await phone.context().newCDPSession(phone);
  const touch = (type, ...points) => session.send("Input.dispatchTouchEvent", { type, touchPoints: points.map(([x, y], id) => ({ x: b.x + x, y: b.y + y, id })) });
  const seen = () => phone.evaluate(() => ({ ...nihilo.stage().eye })), start = await seen(), low = b.height * 0.55;
  await touch("touchStart", [100, low]);
  for (const x of [120, 150, 190]) await touch("touchMove", [x, low]);
  await touch("touchEnd");
  const turned = await seen();
  if (!(turned.turn < start.turn - 0.1)) wrong("a finger turns it from", start.turn, "to", turned.turn);
  await touch("touchStart", [150, low], [200, low]);
  for (const x of [15, 40, 60]) await touch("touchMove", [150 - x, low], [200 + x, low]);
  await touch("touchEnd");
  if (!((await seen()).near < turned.near * 0.8)) wrong("two fingers zoom from", turned.near, "to", (await seen()).near);
  await phone.context().close();
};

/** The page of a machine: its scenarios can be played again, its joints go along, and nobody claims what was not computed. */
checks.machine = async (browser) => {
  for (const [locale, words, others] of [["en-US", "Not judged", "未判定"], ["zh-CN", "未判定", "Not judged"]]) {
    const page = await open(browser, job.page, { locale });
    await page.evaluate(() => nihilo.use("recorded"));
    let text = await page.locator("body").innerText();
    for (const [i, { name, says, at }] of job.runs.entries()) {
      await page.evaluate((name) => (nihilo.begin(name), nihilo.run(false), nihilo.seek(1e9)), name);
      const told = await becomes(page, () => page.locator("body").innerText(), (told) => says.every((w) => told.includes(w)));
      await drawn(page);
      text += told;
      for (const w of says) if (!told.includes(w)) wrong(locale, name, "does not say", w);
      // Where each link stands at the end is what the full machine had.
      const poses = await page.evaluate(() => nihilo.now.row.poses.length / 7 || nihilo.now.row.poses.length), angle = await page.evaluate(() => { const [w, x, y, z] = nihilo.stage().poses.at(-1).turn; return (2 * Math.atan2(Math.hypot(x, y, z), Math.abs(w)) * 180) / Math.PI; });
      if (!poses || !near(angle, at, 0.15)) wrong("run", i, "ends with the link at", angle, "degrees, not", at);
    }
    await page.evaluate(() => nihilo.view.tab.set("checks"));
    await drawn(page);
    text += await becomes(page, () => page.locator("body").innerText(), (told) => (text + told).includes(words));
    if (!text.includes(words)) wrong(locale, "does not say", words);
    if (text.includes(others)) wrong(locale, "says", others);
    await sound(page, "machine", { locale });
    await page.context().close();
  }
  const phone = await open(browser, job.page, { phone: true });
  await sound(phone, "machine", { phone: true });
};

// ---------------------------------------------------------------------------

(async () => {
  const open = [], launch = async (args) => (open.push(await chromium.launch({ args })), open.at(-1)), [, , name] = process.argv;
  try {
    // What only reads the text does without the graphics.
    await checks[name](await launch(["sheets", "texts", "moments", "samples", "first"].includes(name) ? NO_GL : GL), launch);
  } catch (e) { wrong(e.stack); }
  for (const b of open) await b.close();
  console.log(JSON.stringify({ problems, numbers }));
})();
