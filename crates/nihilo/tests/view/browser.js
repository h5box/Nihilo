// What a person sees, read from pages in a real browser. `view.rs` starts this
// with the name of a check and a file that describes the job; the answer on the
// standard output is `{ problems: [..], numbers: {..} }`.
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

/** Opens a page and complains about every error, warning and request. */
async function open(browser, file, o = {}) {
  const context = await browser.newContext({
    viewport: o.phone ? { width: 390, height: 844 } : { width: 1280, height: 860 },
    // Where nobody looks at the drawing, a quarter of the pixels saves time.
    deviceScaleFactor: o.coarse ? 0.5 : 1,
    hasTouch: Boolean(o.phone),
    isMobile: Boolean(o.phone),
    locale: o.locale ?? "en-US",
    colorScheme: o.dark ? "dark" : "light",
    // Most checks need not wait until something has slid to its place.
    reducedMotion: o.moves ? "no-preference" : "reduce",
    javaScriptEnabled: o.script !== false,
  });
  // How long things take is asked elsewhere; a busy machine is no mistake of the page.
  context.setDefaultTimeout(180000);
  if (o.before) await context.addInitScript(o.before);
  const page = await context.newPage();
  const name = path.basename(file);
  // Reading pixels back is what the tests do, not the page.
  page.on("console", (m) => /GPU stall due to ReadPixels/.test(m.text()) || wrong(name, "console:", m.type(), m.text()));
  page.on("pageerror", (e) => wrong(name, "error:", e.message));
  page.on("request", (r) => r.url() === `file://${file}` || /^(data|blob):/.test(r.url()) || wrong(name, "requests", r.url()));
  await page.goto(`file://${file}`);
  if (o.script !== false && !o.films) {
    await page.waitForFunction(() => stage === false || !DATA.model || (stage && stage.painted === 2));
    // Nor until a resting picture has become as fine as it gets.
    if (!o.moves) await page.evaluate(() => stage && Object.defineProperty(stage, "unhurried", { get: () => -Infinity, set() {} }));
    await settled(page);
  }
  return page;
}

/** Nothing slides or turns any more. */
const settled = (page) => page.waitForFunction(() => !stage || stage.motions.size === 0);

/** Goes to the device, which is drawn only while it can be seen. */
async function seeDevice(page) {
  await page.locator(".stage canvas").scrollIntoViewIfNeeded();
  await page.waitForFunction(() => stage.inSight && stage.frames > 0);
}

async function openDevice(browser, file, o) {
  const page = await open(browser, file, o);
  await seeDevice(page);
  return page;
}

const dataOf = async (page) => JSON.parse(await page.locator("#data").evaluate((e) => e.textContent));
const at = (data, place) => place.split(".").reduce((o, key) => o?.[key], data);
const tidy = (text) => text.replace(/\u00a0/g, " ").replace(/\s+/g, " ").trim();

// ---------------------------------------------------------------------------
// Numbers

const BASE = new Set(["V", "A", "W", "\u03a9", "s", "Hz", "F", "H", "m", "J"]);
const PREFIX = { G: 1e9, M: 1e6, k: 1e3, m: 1e-3, "\u00b5": 1e-6, n: 1e-9, p: 1e-12 };
const PLAIN = new Set(["", "%", "\u00b0C", "dB\u00b5V/m", "B"]);
const MONTHS = "January February March April May June July August September October November December".split(" ");

/** A number as people read it: its value and what its last digit is worth. */
function read(text) {
  const money = text.match(/^(-?)(?:US)?\$([\d,]+(?:\.(\d+))?)$/);
  const [, sign, digits, decimals, unit = ""] = money ?? text.match(/^(-?)([\d,]+(?:\.(\d+))?)(?: (\S+))?$/) ?? [];
  if (digits === undefined) return null;
  let scale = null;
  if (unit === "KiB") scale = 1024;
  else if (PLAIN.has(unit) || BASE.has(unit)) scale = 1;
  else if (BASE.has(unit.slice(1))) scale = PREFIX[unit[0]];
  if (!scale) return null;
  return { value: Number(sign + digits.replace(/,/g, "")) * scale, step: 10 ** -(decimals?.length ?? 0) * scale };
}

function readDay(text) {
  const zh = text.match(/^(\d+)\u5e74(\d+)\u6708(\d+)\u65e5$/);
  const en = text.match(/^(\w+) (\d+), (\d+)$/);
  const [y, m, d] = zh ? zh.slice(1) : en ? [en[3], MONTHS.indexOf(en[1]) + 1, en[2]] : [];
  return y && `${y}-${String(m).padStart(2, "0")}-${String(d).padStart(2, "0")}`;
}

/** Whether a rendered number is the one of the data. */
function compare(data, [place, scale, text], where) {
  const value = at(data, place);
  const shown = tidy(text);
  if (value === undefined) return wrong(where, "no", place, "in the data");
  if (value === null) return shown === "\u2013" || wrong(where, place, "is unknown, shown as", shown);
  if (typeof value === "string") return readDay(shown) === value || wrong(where, place, value, "shown as", shown);
  if (scale && !shown.endsWith("%")) return wrong(where, place, "scaled by", scale, "without being a percentage");
  const real = value * (scale || 1);
  const seen = read(shown);
  if (!seen) return wrong(where, place, "cannot read", shown);
  // Rounded, but never so far that it tells something else. 99.97 % is not 100 %.
  const rounded = shown.endsWith("%") && real > 99 ? seen.step : seen.step / 2;
  if (!near(seen.value, real, rounded * 1.000001) || !near(seen.value, real, Math.abs(real) * 0.06)) wrong(where, place, real, "shown as", shown);
}

/** Inside the page: all that shows data, and digits that do not say where they
 *  come from. */
function collect(root) {
  const all = (name) => [...root.querySelectorAll(`[${name}]`)].map((e) => [e.getAttribute(name), Number(e.dataset.scale ?? 0), e.textContent, e.dataset.piece]);
  const loose = [];
  const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) {
    const { data, parentElement } = walk.currentNode;
    if (/\d/.test(data) && !parentElement.closest("[data-from],[data-tick],[data-live],[data-text],[data-count],[data-lines],[data-pattern]")) loose.push(data);
  }
  const place = (e) => `${e.closest("section")?.id}: ${e.textContent.slice(0, 40)}`;
  const broken = [...root.querySelectorAll("*")].filter((e) => !e.children.length && /undefined|NaN|\[object|null|Infinity|\{\w+\}/.test(e.textContent) && !e.closest("[data-text],[data-lines],[data-live]")).map(place);
  const patterns = [...root.querySelectorAll("[data-pattern]")].map((e) => [e.dataset.pattern, 0, [...e.childNodes].map((c) => (c.className === "range" ? "{}" : c.textContent)).join("")]);
  return { from: all("data-from"), text: all("data-text").concat(patterns), count: all("data-count"), loose, broken };
}

/** Controls that would do something to the terminal of a person or to the order
 *  in which text reads are shown as symbols. */
const plainText = (t) => String(t ?? "").replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u200e\u200f\u202a-\u202e\u2066-\u2069]/g, "").replace(/[\n\t]/g, "");
const shownText = (t) => t.replace(/[\u2400-\u2421\ufffd\n\t]/g, "");

function judge(data, seen, where) {
  seen.from.forEach((x) => compare(data, x, where));
  for (const [place, , text, piece] of seen.text) {
    const whole = at(data, place);
    const told = piece === undefined ? whole : whole.split(" ")[piece];
    if (shownText(text) !== plainText(told)) wrong(where, place, JSON.stringify(told), "shown as", JSON.stringify(text));
  }
  for (const [place, , text] of seen.count) if (Number(text) !== at(data, place).length) wrong(where, place, "has", at(data, place).length, "shown as", text);
  for (const text of seen.loose) wrong(where, "a number without origin:", JSON.stringify(text));
  for (const text of seen.broken) wrong(where, "broken text in", text);
}

/** Inside the page: what is wrong with its dictionaries. Digits in a sentence
 *  would be numbers that come from nowhere. */
function dictionaries() {
  const [en, zh] = [TEXTS.en, TEXTS.zh];
  const places = (text) => String((text.match(/\{\w+\}/g) ?? []).sort());
  const out = [];
  // English tells one from many, Chinese does not.
  for (const key of new Set([...Object.keys(en), ...Object.keys(zh)])) {
    if (!(key in en)) out.push(`${key} is not there in English`);
    else if (!(key in zh)) key.endsWith("_1") || out.push(`${key} is not there in Chinese`);
    else if (places(en[key]) !== places(zh[key])) out.push(`${key} says something else in the other language`);
    if (/\d/.test((en[key] ?? "") + (zh[key] ?? ""))) out.push(`${key} holds a number`);
  }
  return out;
}

const checks = {};

/** Every number in the text is the one of the data, in both languages and at any
 *  moment of any run. */
checks.numbers = async (browser) => {
  let compared = 0;
  const first = await open(browser, job.page);
  for (const text of await first.evaluate(dictionaries)) wrong(text);
  for (const locale of ["en-US", "zh-CN"]) {
    const page = await open(browser, job.page, { locale });
    const data = await dataOf(page);
    const told = await page.evaluate(() => document.documentElement.lang);
    if (told !== locale) wrong("a browser in", locale, "gets a page in", told);
    const whole = await page.evaluate(`(${collect})(document.getElementById("page"))`);
    if (whole.from.length < 200) wrong("only", whole.from.length, "numbers on the whole page");
    judge(data, whole, locale);
    compared += whole.from.length;
    const cards = await page.evaluate(`DATA.parts.map((p, i) => (choosePart(i), (${collect})(document.getElementById("info"))))`);
    cards.forEach((c, i) => judge(data, c, `${locale} card of ${data.parts[i].path}`));
    for (const [i, run] of data.runs.entries()) {
      for (const k of run.devices.keys()) {
        const moments = [0, 0.13, 0.5, 0.77, 1].map((s) => s * run.seconds);
        const states = await page.evaluate(
          `(chooseRun(${i}, ${k}), ${JSON.stringify(moments)}.map((t) => {
            moveTo(t);
            const does = document.getElementById("does");
            return {
              ...(${collect})(does),
              marks: [...does.querySelectorAll(".promises li")].map((li) => li.querySelector(".mark").textContent),
              console: [...does.querySelectorAll("pre")].map((p) => p.textContent),
              lamps: [...does.querySelectorAll(".lamp")].map((l) => l.style.getPropertyValue("--light")),
              clock: does.querySelector(".clock").textContent,
            };
          }))`,
        );
        states.forEach((s, j) => moment(data, i, k, moments[j], s, locale));
        compared += states[0].from.length * states.length;
      }
    }
    await page.context().close();
  }
  numbers.compared = compared;
};

const MARKS = { "en-US": ["not yet decided", "kept", "broken"], "zh-CN": ["\u5c1a\u65e0\u7ed3\u8bba", "\u5df2\u5151\u73b0", "\u672a\u5151\u73b0"] };

/** What is shown of a run at one moment. */
function moment(data, i, k, t, s, locale) {
  const [run, device] = [data.runs[i], data.runs[i].devices[k]];
  const where = `${locale} ${run.name} device ${k} at ${t}:`;
  judge(data, s, where);
  if (!near(read(tidy(s.clock).split(/ of | \/ /)[0])?.value, t, 0.0051)) wrong(where, "the clock says", s.clock);
  const [open, kept, broken] = MARKS[locale];
  run.promises.forEach((p, j) => {
    const due = t < (p.at ?? run.seconds) ? open : p.passed ? kept : broken;
    if (s.marks[j] !== due) wrong(where, p.text, "is", due, "shown as", s.marks[j]);
  });
  device.consoles.forEach((c, j) => {
    const lines = c.text.split("\n");
    const said = c.at ? lines.slice(0, c.at.filter((x) => x <= t).length) : lines;
    if (said.join("").trim() && shownText(s.console[j]) !== plainText(said.join(""))) wrong(where, "the console shows", JSON.stringify(s.console[j].slice(-60)));
  });
  device.lights.forEach((l, j) => {
    const now = l.colours[l.at.filter((x) => x <= t).length - 1];
    if (s.lamps[j] !== now) wrong(where, data.parts[l.part].path, "shines", now, "shown as", s.lamps[j]);
  });
}

/** Tiles and tables against what the reports say, worked out without the page. */
checks.tables = async (browser) => {
  const page = await open(browser, job.page);
  const seen = await page.evaluate(() => {
    const text = (e) => e.textContent;
    const all = (selector, of = text) => [...document.querySelectorAll(selector)].map(of);
    // Long tables stand in two pieces.
    const rows = (card) => [...card.querySelectorAll("tbody tr")].map((tr) => [...tr.cells].map(text));
    const [heat, rails, emissions] = all("#physics .card", rows);
    return {
      verdict: all(".verdict h2"),
      tiles: Object.fromEntries(all(".tile", (t) => [text(t.querySelector(".label")), [text(t.querySelector(".value")), ...[...t.querySelectorAll(".note")].map(text)]])),
      heat, rails, emissions,
      edges: all("#signals .card", rows).at(-1),
      attacks: all("#attacks .kinds > details", (d) => [...d.querySelectorAll("summary strong, summary .cell > :last-child")].map(text)),
      bearable: all("#attacks .attacks > li > p:first-child", text).filter((t) => t.includes("tolerated:")).sort(),
      findings: [all("#attacks .findings li", (li) => text(li.querySelector("p"))).sort(), all("#attacks .again").sort()],
      bars: all("#cost .bars li", (li) => ["label", "value", "share", "basis"].map((c) => li.querySelector(`.${c}`)?.textContent ?? "")),
      bom: all("#cost .card", rows)[1],
      steps: all("#test .steps li", (li) => text(li.querySelector("p"))),
      faults: all("#test .found li", (li) => ["label", "value"].map((c) => text(li.querySelector(`.${c}`)))),
      missed: all("#test .missed li"),
      gaps: all("#gaps li", (li) => {
        const many = /(\d+|one) (?=(parts?|pieces?|slots?|possible|situations?)\b)/i.exec(text(li.querySelector("p")));
        return [text(li.querySelector("strong")), many?.[1].toLowerCase() ?? ""];
      }),
    };
  });
  for (const [name, wanted] of Object.entries(job.wanted)) {
    const [a, b] = [wanted, seen[name]].map((x) => JSON.stringify(x, (_, v) => (typeof v === "string" ? tidy(v) : v), 1).split("\n"));
    const i = a.findIndex((line, k) => line !== b[k]);
    if (i >= 0 || a.length !== b.length) wrong(name, "line", i, "should be", a.slice(Math.max(i - 1, 0), i + 2).join(" "), "but is", b.slice(Math.max(i - 1, 0), i + 2).join(" "));
  }
};

/** Sentences that depend on how much there is, in both languages. */
checks.sentences = async (browser) => {
  for (const { page: file, locale, wanted } of job.looks) {
    const page = await open(browser, file, { locale });
    const seen = await page.evaluate((plan) => {
      const intros = [...document.querySelectorAll("#page main > section")].map((s) => [s.id, [...s.querySelectorAll(":scope > .intro")].map((e) => e.textContent)]);
      const tried = (...names) => {
        const all = DATA.attacks;
        DATA.attacks = names.map((name) => ({ name }));
        const told = textOf(attacksTold());
        DATA.attacks = all;
        return told;
      };
      const planned = (test, ...queries) => {
        const all = DATA.test;
        DATA.test = { ...all, ...test };
        const section = testSection();
        DATA.test = all;
        return queries.flatMap((q) => [...section.querySelectorAll(q)].map((e) => e.textContent));
      };
      const received = (part) => words("promise_not_received", { part, text: "ERR" });
      return {
        ...Object.fromEntries(intros),
        kinds: [tried("esd"), tried("power-loss", "esd"), tried("miswire", "bus", "esd", "temperature"), tried("meteor")],
        nameless: KINDS.filter((k) => !has(`kind_${keyOf(k)}`) || !has(`short_${keyOf(k)}`)),
        spaces: [received("term"), received("\u7535\u8111")],
        steps: planned(plan, ".steps li p:first-child"),
        slips: planned(plan, ":scope > .intro", "h3", "summary", ".missed p", ".findings p:first-child"),
        events: [...document.querySelectorAll(".events li button > span")].map((e) => e.textContent.trim()),
        holes: [".verdict h2 ~ p:nth-of-type(2)", ".tile[href='#does'] .value:has(.icon) ~ .note", "#does .unplayed", "#gaps li:first-child strong"].flatMap((q) => [...document.querySelectorAll(q)].map((e) => e.textContent)),
        marks: [...document.querySelectorAll(".tile .value .icon")].map((e) => e.classList[1]),
        harmless: planned({ missed: plan.missed.filter((m) => m.harmless).slice(1) }, ".missed", "h3 + .muted", "summary"),
        situations: [...document.querySelectorAll("#gaps li p")].filter((_, i) => DATA.gaps[i].gap === "situations").map((e) => e.textContent),
      };
    }, job.plan);
    for (const [name, texts] of Object.entries(wanted)) {
      texts.forEach((text, i) => tidy(seen[name][i] ?? "") !== tidy(text) && wrong(locale, name, "should be", text, "but is", seen[name][i]));
      if (seen[name].length !== texts.length) wrong(locale, name, "has", seen[name].length, "sentences");
    }
    await page.context().close();
  }
};

// ---------------------------------------------------------------------------
// Waves, pictures of displays

/** The moment at which a page shows its first run. */
checks.first = async (browser) => {
  for (const [file, wanted] of job.opens) {
    const page = await open(browser, file);
    const [time, slider, step] = await page.evaluate(() => [state.time, Number(document.querySelector(".track input").value), run().seconds / 1000]);
    if (!near(time, wanted, 1e-9) || !near(slider, wanted, step)) wrong(file, "opens at", time, "with the slider at", slider, "instead of", wanted);
    await page.context().close();
  }
};

/** Unpacked in the page is what was recorded. */
checks.samples = async (browser) => {
  const page = await open(browser, job.page);
  const data = await dataOf(page);
  const volts = await page.evaluate((list) => list.map((s) => voltage(DATA.runs[s.run].devices[s.device].waves.find((w) => w.net === s.net), s.at)), job.volts);
  let exact = 0;
  job.volts.forEach((s, i) => {
    const wave = data.runs[s.run].devices[s.device].waves.find((w) => w.net === s.net);
    const [low, high] = volts[i];
    // Known to the point and the nanosecond, or, in a wave that is too long,
    // within the range of a two-thousandth of the run.
    exact += low === high;
    const slack = 1.01 * wave.unit + 1e-5 + s.steep * 1e-9;
    if (s.volts < low - slack || s.volts > high + slack) wrong("net", s.net, "at", s.at, "has", s.volts, "but shows", volts[i]);
  });
  numbers.points = job.volts.length;
  numbers.exact = exact;
  const films = await page.evaluate((list) =>
    list.map((f) => {
      const film = DATA.runs[f.run].devices[f.device].films.find((x) => x.part === f.part);
      const canvas = filmCanvas(film);
      showFilm(film, f.at, canvas);
      const image = canvas.getContext("2d").getImageData(0, 0, film.width, film.height).data;
      return Array.from({ length: film.width * film.height }, (_, i) => image[4 * i + 2]);
    }), job.films);
  job.films.forEach((f, i) => {
    const pixels = Buffer.from(f.pixels, "base64");
    const off = films[i].filter((v, k) => v !== pixels[k]).length;
    if (off || !pixels.some((v) => v)) wrong("picture of part", f.part, "at", f.at, "has", off, "wrong pixels");
  });
  numbers.pictures = films.length;
  // Whoever sees nothing is told that there is nothing to see.
  const told = await page.evaluate((list) =>
    list.map((f) => {
      if (state.run !== f.run || state.device !== f.device) chooseRun(f.run, f.device);
      moveTo(f.at);
      const i = deviceRun().films.findIndex((x) => x.part === f.part);
      return getComputedStyle(document.querySelectorAll("#does .screen + figcaption")[i]).visibility === "visible";
    }), [...job.films, ...job.dark]);
  told.forEach((dark, i) => dark !== i >= films.length && wrong("picture", i, "is", dark ? "said" : "not said", "to be dark"));
  numbers.dark = job.dark.length;
};

// ---------------------------------------------------------------------------
// The device in 3D

/** Inside the page: draws until shadows and edges are fine and gives the colours
 *  at points of the canvas. */
function colours(points) {
  const { canvas } = stage;
  stage.fit(false);
  for (let i = 0; i < 6; i++) stage.draw(i);
  const copy = Object.assign(document.createElement("canvas"), { width: canvas.width, height: canvas.height });
  const c = copy.getContext("2d", { willReadFrequently: true });
  c.drawImage(canvas, 0, 0);
  const dense = canvas.width / canvas.clientWidth;
  const all = c.getImageData(0, 0, copy.width, copy.height).data;
  return points.map((p) => {
    const [x, y] = stage.project(p).map((v) => Math.floor(v * dense));
    if (x < 0 || y < 0 || x >= copy.width || y >= copy.height) return null;
    return [...all.subarray(4 * (y * copy.width + x), 4 * (y * copy.width + x) + 3)];
  });
}

/** Inside the page: the colours of the picture of the board at places of it. */
async function painted(points, top) {
  const image = PICTURES[top ? "board-top" : "board-bottom"];
  const { board } = DATA.model;
  if (!image.pixels) {
    await image.decode();
    const copy = Object.assign(document.createElement("canvas"), { width: image.naturalWidth, height: image.naturalHeight });
    const c = copy.getContext("2d", { willReadFrequently: true });
    c.drawImage(image, 0, 0);
    image.pixels = c.getImageData(0, 0, copy.width, copy.height);
  }
  const { data: all, width } = image.pixels;
  return points.map(([x, y]) => {
    // A pixel on the screen covers some of the picture.
    const covered = [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1]].map((d) => {
      const [px, py] = [(top ? x : board.width - x) + board.margin, board.height - y + board.margin].map((v, k) => Math.round(v * board.pixels_per_mm) + d[k]);
      return all.subarray(4 * (py * width + px), 4 * (py * width + px) + 3);
    });
    return [0, 1, 2].map((k) => covered.reduce((sum, c) => sum + c[k], 0) / covered.length);
  });
}

/** Metal reflects grey or gold, the mask is green or blue: told apart by what
 *  they have more than red. */
const metallic = ([r, g, b]) => r > 45 && Math.max(g, b) - r < 0.16 * Math.max(r, g, b);

/** Around a place of the board, mm. */
const STEPS = [-1.5, -1, -0.5, 0, 0.5, 1, 1.5];
/** So much beside it the picture must not fit any more, mm. */
const SHIFT = 0.25;
const bright = ([r, g, b]) => r + g + b;

function correlation(pairs) {
  const mean = (k) => pairs.reduce((sum, p) => sum + p[k], 0) / pairs.length;
  const [a, b] = [mean(0), mean(1)];
  const sum = (of) => pairs.reduce((sum, p) => sum + of(p[0] - a, p[1] - b), 0);
  return sum((x, y) => x * y) / Math.sqrt(sum((x) => x * x) * sum((_, y) => y * y));
}

checks.places = async (browser) => {
  const page = await openDevice(browser, job.page);
  const data = await dataOf(page);
  const bodies = await page.evaluate(() => stage.shape.bodies.filter((b) => b.part !== undefined).map((b) => ({ part: b.part, low: b.low, high: b.high, group: b.group })));

  // Every real part is there once, where the layout puts it, and on its side.
  const found = new Map(bodies.map((b) => [b.part, b]));
  if (found.size !== bodies.length || bodies.length !== job.parts.length) wrong(bodies.length, "bodies for", job.parts.length, "parts");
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
  const boxes = await page.evaluate(() => ({ groups: stage.shape.groups, pose: stage.pose, mode: stage.mode }));
  if (boxes.mode !== "closed" || boxes.pose.lift.some((v) => Math.abs(v) > 0.2)) wrong("the device is not closed at first");
  const [, lid, base] = boxes.groups;
  if (!near(lid.low[2], base.high[2], 0.02)) wrong("a gap between base and lid:", base.high[2], lid.low[2]);
  // Buttons stand out of the lid, so its height is not that of the device.
  const { mm } = data.facts.size;
  for (const k of [0, 1]) if (!near(lid.high[k] - lid.low[k], mm[k], 0.02)) wrong("the lid is", lid.high[k] - lid.low[k], "wide, not", mm[k]);
  for (const b of bodies) {
    for (const k of [0, 1, 2]) {
      const [low, high] = [Math.min(lid.low[k], base.low[k]), Math.max(lid.high[k], base.high[k])];
      if (b.low[k] < low - 0.01 || b.high[k] > high + 0.01) wrong(data.parts[b.part].path, "sticks out of the case in", "xyz"[k]);
    }
  }

  // The board as it is drawn is the picture of the board, seen from anywhere.
  await page.evaluate(() => (stage.show("board"), stage.choose(null)));
  await settled(page);
  const { board } = data.model;
  for (const [side, turn, tilt] of [["top", 0, 1.5], ["top", -0.6, 0.9], ["bottom", 0, -1.5], ["bottom", 0.7, -0.8]]) {
    const top = side === "top";
    await page.evaluate(([turn, tilt]) => stage.look({ turn, tilt }), [turn, tilt]);
    await settled(page);
    const z = top ? 0 : -board.thickness;
    const free = await page.evaluate(([all, z]) => {
      const known = new Map();
      const bare = (x, y) => {
        const place = String([x, y]);
        if (!known.has(place)) known.set(place, stage.pick(...stage.project([x, y, z])) === null);
        return known.get(place);
      };
      return all.filter(([x, y]) => bare(x, y) && bare(x + 0.5, y) && bare(x - 0.5, y) && bare(x, y + 0.5) && bare(x, y - 0.5));
    }, [job.grid, z]);
    const pads = job.pads.filter((p) => p.top === top).map((p) => [...p.at, z]);
    const drawn = await page.evaluate(`(${colours})(${JSON.stringify([...free.map((p) => [...p, z]), ...pads])})`);
    const shown = drawn.slice(0, free.length);
    // Light and shadow lie softly over the picture, so a place counts by how much
    // brighter it is than its surroundings.
    const places = new Map(free.map((p, i) => [String(p), i]));
    const beside = free.map(([x, y]) => STEPS.flatMap((dx) => STEPS.map((dy) => places.get(String([x + dx, y + dy])))).filter((j) => j !== undefined && shown[j]));
    const contrast = (of) => beside.map((all, i) => bright(of[i]) - all.reduce((sum, j) => sum + bright(of[j]), 0) / all.length);
    const is = contrast(shown);
    const alike = async (dx, dy) => {
      const at = free.map(([x, y]) => [x + dx, y + dy]);
      const should = contrast(await page.evaluate(`(${painted})(${JSON.stringify(at)}, ${top})`));
      return correlation(is.map((v, i) => [v, should[i]]));
    };
    const right = await alike(0, 0);
    let off = 0;
    for (const [dx, dy] of [[SHIFT, 0], [-SHIFT, 0], [0, SHIFT], [0, -SHIFT]]) off = Math.max(off, await alike(dx, dy));
    numbers[`${side} ${tilt}`] = { places: free.length, alike: right, shifted: off };
    if (free.length < 1000) wrong(side, "only", free.length, "places of the board to compare");
    if (!(right > 0.75)) wrong(side, "at", turn, tilt, "is drawn unlike its picture:", right.toFixed(3));
    if (!(off < right - 0.2)) wrong(side, "shifted it looks as good:", off, "against", right);

    // Every pad that no part covers, not even the pixels beside it, is metal in both.
    const seen = await page.evaluate((all) => all.map((p) => stage.pick(...stage.project(p), 2) === null), pads);
    const [now, was] = [drawn.slice(free.length), await page.evaluate(`(${painted})(${JSON.stringify(pads)}, ${top})`)];
    let bare = 0;
    pads.forEach((p, i) => {
      if (!seen[i] || !now[i]) return;
      bare++;
      if (!metallic(was[i])) wrong("the picture has no metal at the pad", p);
      if (!metallic(now[i])) wrong(side, "no metal is drawn at the pad", p, now[i]);
    });
    numbers[`pads ${side} ${tilt}`] = bare;
  }

  // A click on a part finds that part.
  for (const top of [true, false]) {
    await page.evaluate((tilt) => stage.look({ turn: 0, tilt }), top ? 1.55 : -1.55);
    await settled(page);
    const mine = job.parts.filter((p) => p.top === top && !p.covered);
    const hits = await page.evaluate((all) => all.map((p) => stage.pick(...stage.project(p), 3)), mine.map((p) => p.click));
    mine.forEach((p, i) => hits[i] !== p.part && wrong("a click on", p.path, "finds", data.parts[hits[i]]?.path));
  }

  // The displays show what the firmware drew, the right way up.
  for (const s of job.screens) {
    await page.evaluate(([run, at]) => (chooseRun(run), moveTo(at)), [s.run, s.at]);
    const eye = await page.evaluate(({ part, corner, size }) => {
      const at = stage.placed(part, [corner[0] + size[0] / 2, corner[1] + size[1] / 2, corner[2]]);
      const { centre } = stage.framing(stage.pose);
      stage.eye = { turn: 0, tilt: 1.55, near: 0.42, shift: [at[0] - centre[0], at[1] - centre[1]] };
      return at;
    }, data.model.screens.find((x) => x.part === s.part));
    const screen = data.model.screens.find((x) => x.part === s.part);
    const points = await page.evaluate(({ part, corner, size, width, height }) => {
      const all = [];
      for (let y = 0; y < height; y++) for (let x = 0; x < width; x++) all.push(stage.placed(part, [corner[0] + ((x + 0.5) / width) * size[0], corner[1] + (1 - (y + 0.5) / height) * size[1], corner[2] + 0.03]));
      return all;
    }, { ...screen, ...s });
    const shown = await page.evaluate(`(${colours})(${JSON.stringify(points)})`);
    const pixels = Buffer.from(s.pixels, "base64");
    let [same, lit] = [0, 0];
    shown.forEach((c, i) => {
      if (!c) return wrong("the display is not in sight", eye);
      const bright = Math.max(...c) > 150;
      same += bright === pixels[i] > 127;
      lit += pixels[i] > 127;
    });
    numbers.display = same / shown.length;
    if (!lit || same / shown.length < 0.97) wrong("the display shows", (same / shown.length).toFixed(3), "of its picture");
  }
};

// ---------------------------------------------------------------------------
// Pages of all kinds

/** Inside the page: text over text, text that is cut off, things wider than the
 *  window, text one can hardly read. */
function crowded() {
  const out = [];
  const width = document.documentElement.clientWidth;
  if (document.documentElement.scrollWidth > width) out.push(`the page is ${document.documentElement.scrollWidth} wide in a window of ${width}`);
  const short = (e) => `${e.closest("section")?.id ?? e.tagName} "${e.textContent.trim().slice(0, 40)}"`;
  const colour = (text) => {
    const v = (text.match(/[\d.]+/g) ?? [0, 0, 0, 0]).map(Number);
    return text.startsWith("color(srgb") ? [...v.slice(0, 3).map((x) => x * 255), v[3] ?? 1] : [v[0], v[1], v[2], v[3] ?? 1];
  };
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
  const places = [];
  const walk = document.createTreeWalker(document.getElementById("page"), NodeFilter.SHOW_TEXT);
  while (walk.nextNode()) {
    const node = walk.currentNode;
    const e = node.parentElement;
    if (!node.data.trim() || e.closest(".sr, option, .tip") || !e.checkVisibility()) continue;
    const style = getComputedStyle(e);
    const [fore, back] = [bright(over(colour(style.color), ground(e))), bright(ground(e))];
    const contrast = (Math.max(fore, back) + 0.05) / (Math.min(fore, back) + 0.05);
    if (contrast < (parseFloat(style.fontSize) >= 24 ? 3 : 4.5)) out.push(`contrast ${contrast.toFixed(2)}: ${short(e)}`);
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
      if (!e.closest("header") && (box.right > width + 1 || box.left < -1)) out.push(`beside the window: ${short(e)}`);
      places.push({ ...box, e, moves: Boolean(e.closest("header")) });
    }
  }
  places.sort((a, b) => a.top - b.top);
  places.forEach((a, i) => {
    for (let j = i + 1; j < places.length && places[j].top < a.bottom - 5; j++) {
      const b = places[j];
      if (a.moves === b.moves && a.e !== b.e && Math.min(a.right, b.right) - Math.max(a.left, b.left) > 2 && Math.min(a.bottom, b.bottom) - b.top > 5) out.push(`text over text: ${short(a.e)} and ${short(b.e)}`);
    }
  });
  return [...new Set(out)].slice(0, 12);
}

const SECTIONS = ["overview", "device", "does", "signals", "physics", "attacks", "cost", "test", "gaps"];

/** Unfolds everything, so that all of it is looked at. */
const unfold = (page) => page.evaluate(() => document.querySelectorAll("#page details").forEach((d) => (d.open = true)));

async function sound(page, name, o) {
  const about = await page.evaluate(() => ({
    sections: [...document.querySelectorAll("#page main > section")].map((s) => s.id),
    verdict: document.querySelector(".verdict")?.className.replace("verdict ", ""),
    images: document.images.length,
    hacked: typeof hacked,
    flat: document.querySelectorAll(".flat polygon").length,
    broken: document.querySelectorAll(".empty").length,
    stage: Boolean(stage),
  }));
  const where = `${name} ${JSON.stringify(o)}:`;
  if (String(about.sections) !== String(SECTIONS)) wrong(where, "sections", about.sections);
  if (about.hacked !== "undefined") wrong(where, "text of the device was run");
  await unfold(page);
  for (const c of await page.evaluate(crowded)) wrong(where, c);
  return about;
}

/** A window as it is dragged smaller: down to the smallest phone, and there with letters
 *  as wide as those of another system. */
async function narrowed(page, name) {
  const usual = page.viewportSize();
  for (const [width, spacing] of [[1024, ""], [768, ""], [360, ""], [320, ""], [320, "0.06em"]]) {
    await page.setViewportSize({ width, height: 800 });
    // Charts follow the window before the next frame is over.
    await page.evaluate((s) => new Promise((done) => {
      document.body.style.letterSpacing = s;
      requestAnimationFrame(() => requestAnimationFrame(done));
    }), spacing);
    for (const c of await page.evaluate(crowded)) wrong(name, "in a window of", width, spacing && "with wide letters", c);
  }
  await page.evaluate(() => (document.body.style.letterSpacing = ""));
  await page.setViewportSize(usual);
}

checks.odd = async (browser, launch) => {
  const blind = await launch(NO_GL);
  for (const { name, file, verdict, board } of job.pages) {
    for (const [b, o] of [[browser, { phone: true, locale: "zh-CN", dark: true }], [blind, {}]]) {
      const page = await open(b, file, o);
      const data = await dataOf(page);
      const about = await sound(page, name, o);
      if (about.verdict !== verdict) wrong(name, "is", about.verdict, "instead of", verdict);
      // Without a graphics card a picture takes the place of the board.
      const [there, flat] = [b === browser && board, b === blind && board];
      if (about.stage !== there) wrong(name, "3D:", about.stage);
      if (there) await seeDevice(page);
      const parts = data.parts.filter((p) => p.outline && !p.below).length;
      if (flat && (about.images !== 3 || about.flat !== parts)) wrong(name, "without 3D shows", about.images, "pictures and", about.flat, "of", parts, "parts");
      judge(data, await page.evaluate(`(${collect})(document.getElementById("page"))`), name);
      if (b === blind) await narrowed(page, name);
      if (flat && parts) {
        await page.locator(".flat polygon").last().click({ force: true });
        const [shown, asked] = await page.evaluate(() => [document.querySelector("#info h3 [data-text]")?.textContent, DATA.parts[document.querySelector(".flat polygon.chosen")?.dataset.part]?.path]);
        if (!shown || shown !== asked) wrong(name, "a click on", asked, "in the picture tells about", shown);
      }
      await page.context().close();
    }
    const page = await open(browser, file, { script: false });
    const [title, pictures] = [await page.locator("#still h1").textContent(), await page.locator("#still img").evaluateAll((all) => all.filter((i) => i.naturalWidth > 100 && i.checkVisibility()).length)];
    if (!title || pictures !== (board ? 2 : 0)) wrong(name, "without scripts:", title, pictures, "pictures");
    await page.context().close();
  }
};

/** The whole page in every size and language, light and dark. */
checks.looks = async (browser) => {
  const ways = [{ locale: "en-US" }, { locale: "zh-CN", dark: true }, { phone: true, locale: "en-US", dark: true }, { phone: true, locale: "zh-CN" }];
  for (const [i, o] of ways.entries()) {
    const page = await open(browser, job.page, o);
    // Each run once, and all of them where there is least room.
    for (const run of (await dataOf(page)).runs.keys()) {
      if (i < ways.length - 1 && run !== i) continue;
      await page.evaluate((i) => (chooseRun(i), choosePart(i)), run);
      await sound(page, `run ${run}`, o);
    }
    await page.context().close();
  }
};

// ---------------------------------------------------------------------------
// Rest and hands

/** Counts whatever a page does by itself, and knows which timers are still to come. */
const WATCH = () => {
  [window.done, window.due] = [0, new Set()];
  for (const name of ["requestAnimationFrame", "setTimeout", "setInterval"]) {
    const real = window[name];
    window[name] = (f, ...rest) => {
      const id = real((...a) => (window.done++, window.due.delete(id), f(...a)), ...rest);
      if (name === "setTimeout") window.due.add(id);
      return id;
    };
  }
  const clear = window.clearTimeout;
  window.clearTimeout = (id) => (window.due.delete(id), clear(id));
};

checks.rest = async (browser) => {
  const page = await open(browser, job.page, { before: WATCH, moves: true });
  Object.assign(numbers, await page.evaluate(() => {
    const [n] = performance.getEntriesByType("navigation");
    return { ready: n.domContentLoadedEventEnd, painted: performance.getEntriesByName("first-contentful-paint")[0]?.startTime };
  }));
  const session = await page.context().newCDPSession(page);
  await session.send("Performance.enable");
  const state = async () => page.evaluate(() => [stage.frames, window.done, stage.waiting]);
  const spent = async () => (await session.send("Performance.getMetrics")).metrics.find((m) => m.name === "ScriptDuration").value;
  // The picture may become finer for a while, and on a busy machine it begins with that late: after a timer, or when the
  // browser says at last how large the picture is and that somebody sees it. So a second and a half has to come in
  // which nothing happens and nothing is still to come.
  const rests = async (where) => {
    for (let tries = 1; ; tries++) {
      const [before, busy] = [await state(), await spent()];
      await page.waitForTimeout(1500);
      const [now, idle, due] = [await state(), (await spent()) - busy, await page.evaluate(() => window.due.size)];
      const quiet = String(now) === String(before) && !now[2] && !due;
      if (!quiet && tries < 12) continue;
      if (!quiet) wrong(where, "the page works while nobody moves it: frames, calls, waiting", before, now, "timers", due);
      if (idle > 0.05) wrong(where, "scripts ran for", idle, "s of an idle second and a half");
      numbers[`idle ${where}`] = idle;
      return now[0];
    }
  };
  const frames = () => page.evaluate(() => stage.frames);
  await page.locator(".stage canvas").scrollIntoViewIfNeeded();
  // Its first picture comes before it knows that somebody sees it, and only then it becomes finer.
  await page.waitForFunction(() => stage.frames > 0 && stage.inSight);
  const still = await rests("at the device");
  // It wakes up when somebody does something, but only where one sees it.
  await page.evaluate(() => stage.zoom(0.9));
  await page.waitForFunction((n) => stage.frames > n, still);
  await page.evaluate(() => document.getElementById("cost").scrollIntoView({ behavior: "instant" }));
  await page.waitForFunction(() => !stage.inSight);
  await rests("elsewhere");
  const unseen = await frames();
  await page.evaluate(() => stage.show("opened"));
  await rests("elsewhere, while the device is open");
  if ((await frames()) !== unseen) wrong("the device is drawn where nobody sees it");
  await page.locator(".stage canvas").scrollIntoViewIfNeeded();
  await page.waitForFunction((n) => stage.frames > n && stage.motions.size === 0, unseen);
  // Whoever left a picture that was still coarse, and comes back much later, sees it
  // become fine: the time for that begins anew.
  await page.evaluate(() => document.getElementById("cost").scrollIntoView({ behavior: "instant" }));
  // Nor may a frame from before still be under way: it would pass for the one after coming back.
  await page.waitForFunction(() => !stage.inSight && !stage.waiting);
  const left = await page.evaluate(() => ((stage.round = 1), (stage.unhurried = -1e6), stage.frames));
  await page.locator(".stage canvas").scrollIntoViewIfNeeded();
  await page.waitForFunction((n) => stage.frames > n, left);
  if (await page.evaluate(() => stage.unhurried < 0)) wrong("whoever comes back late sees a coarse picture");
  await page.context().close();
  for (const name of ["page", "open"]) await waitsBelow(browser, name);
};

/** On a phone the device lies below the first screen. Whoever jumps there finds it
 *  drawn at once: what waits there is what one sees after scrolling. */
async function waitsBelow(browser, name) {
  const page = await open(browser, job[name], { phone: true });
  // Taking a picture may change the size of the window; no slow machine is to
  // draw the device in fewer pixels because of that.
  await page.waitForFunction(() => stage.ready);
  await page.evaluate(() => (stage.fit = () => Stage.prototype.fit.call(stage, false)));
  const place = await page.locator(".stage").boundingBox();
  const shot = async () => (await page.screenshot({ fullPage: true, clip: place })).toString("base64");
  const waiting = await shot();
  if (await page.evaluate(() => stage.inSight)) wrong(name, "is seen on this phone without scrolling");
  await seeDevice(page);
  await page.waitForFunction(() => stage.frames > 1 && !stage.waiting);
  await page.evaluate(() => {
    stage.fit();
    for (let round = 0; round < 8; round++) stage.draw(round);
  });
  const apart = await page.evaluate(async (pictures) => {
    const [a, b] = await Promise.all(pictures.map(async (png) => {
      const image = Object.assign(new Image(), { src: `data:image/png;base64,${png}` });
      await image.decode();
      const { width, height } = image;
      const c = Object.assign(document.createElement("canvas"), { width, height }).getContext("2d", { willReadFrequently: true });
      c.drawImage(image, 0, 0);
      return c.getImageData(0, 0, width, height).data;
    }));
    return a.reduce((sum, v, i) => sum + Math.abs(v - b[i]), 0) / a.length;
  }, [waiting, await shot()]);
  numbers[`waiting ${name}`] = apart;
  if (!(apart < 0.8)) wrong(name, "waits below the first screen with another picture:", apart);
  await page.context().close();
}

/**
 * A long plate with a rounded edge, all but one of its triangles slivers from a corner that lies almost in line with the edge:
 * still all of the plate is one shade.
 */
checks.shades = async (browser) => {
  const page = await openDevice(browser, job.page);
  const [corners, triangles, step] = [[], [], 0.01];
  const add = (...p) => corners.push(p.map((x) => Math.round(x / step))) - 1;
  const [far, other] = [add(-50, -1, 0), add(200, -40, 0)];
  const rows = Array.from({ length: 101 }, (_, i) => [0, 15, 30, 45].map((a) => add(i, 3 * Math.sin((a * Math.PI) / 180), 3 * Math.cos((a * Math.PI) / 180) - 3)));
  for (let i = 0; i < 100; i++) {
    triangles.push([far, rows[i + 1][0], rows[i][0]]);
    for (let k = 0; k < 3; k++) triangles.push([rows[i][k], rows[i + 1][k], rows[i + 1][k + 1]], [rows[i][k], rows[i + 1][k + 1], rows[i][k + 1]]);
  }
  triangles.push([far, other, rows[100][0]]);
  const signed = [corners.flatMap((p, i) => p.map((x, a) => x - (i ? corners[i - 1][a] : 0))), triangles.flat().map((x, i, all) => x - (i ? all[i - 1] : 0))].flat();
  const mesh = { points: corners.length, step, runs: [[triangles.length, 0]] };
  const list = await page.evaluate(({ mesh, signed }) => {
    // As the page finds them, but not packed.
    const many = (n) => (n < 128 ? [n] : [128 + (n % 128), ...many(Math.floor(n / 128))]);
    const plain = signed.flatMap((v) => many(v < 0 ? -2 * v - 1 : 2 * v));
    const more = (n) => (n < 255 ? [n] : [255, ...more(n - 255)]);
    const packed = [...many(plain.length), 0xf0, ...more(plain.length - 15), ...plain];
    return [...corners({ ...mesh, data: btoa(packed.map((b) => String.fromCharCode(b)).join("")) }).normals];
  }, { mesh, signed });
  let [worst, bent] = [0, 0];
  triangles.forEach((t, f) => {
    const off = [0, 1, 2].map((k) => (Math.acos(Math.min(1, Math.abs(list[9 * f + 3 * k + 2]))) * 180) / Math.PI);
    const level = t.every((i) => corners[i][2] === 0);
    if (level) worst = Math.max(worst, ...off);
    else bent = Math.max(bent, ...off);
  });
  if (!(worst < 0.5) || !(bent > 35)) wrong("a flat face bends by", worst, "degrees at its corners, the rounding beside it by", bent);
  numbers.degrees = worst;
};

checks.hands = async (browser) => {
  const page = await openDevice(browser, job.page, { coarse: true });
  const eye = () => page.evaluate(() => ({ ...stage.eye }));
  const changed = async (what, act, test) => {
    const before = await eye();
    await act();
    await settled(page);
    const now = await eye();
    if (!test(before, now)) wrong(what, JSON.stringify(before), "to", JSON.stringify(now));
  };
  const canvas = page.locator(".stage canvas");
  await canvas.scrollIntoViewIfNeeded();
  const box = await canvas.boundingBox();
  const [cx, cy] = [box.x + box.width / 2, box.y + box.height / 2];
  const pull = async (dx, dy) => {
    await page.mouse.move(cx, cy);
    await page.mouse.down();
    await page.mouse.move(cx + dx / 2, cy + dy / 2);
    await page.mouse.move(cx + dx, cy + dy);
    await page.mouse.up();
  };
  await changed("a drag to the right turns it", () => pull(120, 0), (a, b) => b.turn < a.turn - 0.2 && near(a.tilt, b.tilt, 1e-9));
  await changed("a drag down shows it from above", () => pull(0, 60), (a, b) => b.tilt > a.tilt + 0.1);
  const scroll = () => page.evaluate(() => scrollY);
  const y = await scroll();
  await page.evaluate(() => document.activeElement.blur());
  await changed("the wheel alone does not zoom", () => page.mouse.wheel(0, 120), (a, b) => a.near === b.near);
  await page.waitForFunction((y) => scrollY > y, y);
  await canvas.scrollIntoViewIfNeeded();
  await page.keyboard.down("Control");
  await changed("Ctrl and wheel zoom", () => page.mouse.wheel(0, -120), (a, b) => b.near < a.near);
  await page.keyboard.up("Control");
  await canvas.focus();
  for (const [key, test] of [
    ["ArrowLeft", (a, b) => b.turn > a.turn], ["ArrowRight", (a, b) => b.turn < a.turn], ["ArrowUp", (a, b) => b.tilt < a.tilt], ["ArrowDown", (a, b) => b.tilt > a.tilt],
    ["+", (a, b) => b.near < a.near], ["-", (a, b) => b.near > a.near], ["Home", (_, b) => b.near === 1 && !b.shift[0] && !b.shift[1]],
  ]) await changed(`the key ${key}`, () => page.keyboard.press(key), test);

  // Something that moves the eye does not stop the device from opening.
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await page.getByRole("radio", { name: "Opened" }).click();
  await pull(40, 10);
  await settled(page);
  const pose = await page.evaluate(() => [stage.pose.lift, stage.goal("opened").lift]);
  if (String(pose[0]) !== String(pose[1])) wrong("it stays half open:", pose[0], "of", pose[1]);
  await page.emulateMedia({ reducedMotion: "reduce" });

  // A part from the list, then by a click, then none.
  const told = () => page.locator("#info h3 [data-text]").first().textContent({ timeout: 2000 }).catch(() => null);
  await page.locator(".find select").first().selectOption({ label: job.part });
  if ((await told()) !== job.part) wrong("the list finds", await told());
  await page.getByRole("radio", { name: "Board alone" }).click();
  await settled(page);
  await page.evaluate(() => stage.look({ turn: 0, tilt: 1.5, near: 1, shift: [0, 0] }));
  await settled(page);
  const spot = await page.evaluate((p) => stage.project(p), job.click);
  await canvas.scrollIntoViewIfNeeded();
  const now = await canvas.boundingBox();
  await page.mouse.click(now.x + spot[0], now.y + spot[1]);
  if ((await told()) !== job.clicked) wrong("a click on", job.clicked, "finds", await told());
  await canvas.press("Escape");
  if (await told()) wrong("Escape leaves", await told());

  // The temperature lies over the board, the hottest place darkest.
  const looks = () => page.evaluate(`(${colours})(${JSON.stringify(job.warm)})`);
  const cold = await looks();
  await page.locator(".switch").click();
  if (!(await page.locator(".legend").isVisible())) wrong("no legend for the temperature");
  const warm = await looks();
  const light = (c) => c[0] + c[1] + c[2];
  if (!(light(warm[0]) < light(warm[1]) - 60 && warm[0][0] > warm[0][2] + 30)) wrong("hot and cold look like", warm, "without the switch", cold);
  await page.locator(".switch").click();

  // Paper gets a picture of the device, on white even from a dark screen.
  await page.emulateMedia({ colorScheme: "dark" });
  const paper = await page.evaluate(() => {
    dispatchEvent(new Event("beforeprint"));
    const copies = document.querySelectorAll("canvas.paper");
    const seen = [...copies].map((copy) => {
      const { width, height, data } = copy.getContext("2d").getImageData(0, 0, copy.width, copy.height);
      const at = (x, y) => [...data.subarray(4 * (width * y + x)).subarray(0, 3)];
      return [at(9, 9), at(width >> 1, height >> 1)];
    });
    dispatchEvent(new Event("afterprint"));
    return { seen, left: document.querySelectorAll("canvas.paper").length };
  });
  await page.emulateMedia({ colorScheme: "light" });
  const [around, board] = (paper.seen[0] ?? []).map(light);
  if (!(around > 750 && board < 600) || paper.left) wrong("the device on paper looks like", JSON.stringify(paper));

  // Another language keeps what one has chosen.
  await page.getByRole("tab").nth(1).click();
  await page.evaluate(() => moveTo(1.7));
  await page.evaluate((i) => choosePart(i), 2);
  const chosen = () => page.evaluate(() => JSON.stringify([state.run, state.time, state.part, stage.mode, document.querySelector("#does [aria-selected=true]").textContent.length > 0]));
  const before = await chosen();
  await page.getByRole("radio", { name: "\u4e2d\u6587" }).click();
  if ((await page.locator("#device h2").textContent()) === "The device" || (await chosen()) !== before) wrong("another language gives", await chosen(), "for", before);
  if ((await page.evaluate(() => document.querySelectorAll("canvas").length)) < 3) wrong("canvases are gone");
  await page.getByRole("radio", { name: "EN" }).click();

  // Time: play, pause, a click on an event.
  const played = await page.evaluate(async () => {
    moveTo(0);
    const button = document.querySelector(".play");
    const frame = () => new Promise(requestAnimationFrame);
    button.click();
    while (state.time < 0.1) await frame();
    const [now, end] = [state.time, run().seconds];
    if (now < end) button.click();
    for (let i = 0; i < 5; i++) await frame();
    return { now, end, later: state.time };
  });
  if (played.now >= played.end) wrong("the machine is too slow to play", played.end, "s");
  if (played.later !== played.now) wrong("pause does not pause", played.now, played.later);
  await page.locator(".events button").first().click();
  if (!near(await page.evaluate(() => state.time), job.event, 1e-9)) wrong("the event leads to", await page.evaluate(() => state.time));
  await page.locator(".track input").focus();
  await page.keyboard.press("End");
  if (!near(await page.evaluate(() => state.time - run().seconds), 0, 1e-6)) wrong("the End of the slider is", await page.evaluate(() => state.time));

  // Waves: zoom, move, look at something, read a value.
  const view = () => page.evaluate(() => state.view ?? [0, run().seconds]);
  const wide = (v) => v[1] - v[0];
  const waves = page.locator(".plot canvas");
  await waves.scrollIntoViewIfNeeded();
  const whole = await view();
  await page.locator("#signals").getByRole("button", { name: "Nearer" }).click();
  if (!near(wide(await view()), wide(whole) / 2, 1e-6)) wrong("nearer shows", await view());
  await waves.focus();
  await page.keyboard.press("ArrowLeft");
  if (!((await view())[0] < wide(whole) / 4)) wrong("the arrow leads to", await view());
  await page.locator("#signals select").selectOption({ index: 2 });
  if (wide(await view()) > 0.05) wrong("a bus message is shown in", wide(await view()), "s");
  const plot = await waves.boundingBox();
  await page.mouse.move(plot.x + plot.width / 2, plot.y + 40);
  if (!/ V/.test(tidy(await page.locator(".tip").textContent()))) wrong("the pointer reads", await page.locator(".tip").textContent());
  const lanes = await page.locator(".lane").count();
  await page.locator(".chips button[aria-pressed=true]").first().click();
  if ((await page.locator(".lane").count()) !== lanes - 1) wrong("a net does not go away");
  await page.locator("#signals").getByRole("button", { name: "Whole run" }).click();
  if (wide(await view()) !== wide(whole)) wrong("the whole run is", await view());

  // Another size, a lost graphics card, light instead of dark.
  await canvas.scrollIntoViewIfNeeded();
  await page.evaluate(() => (stage.show("closed"), choosePart(null), stage.reset()));
  await settled(page);
  const looksLike = () => page.evaluate(`(${colours})([[25, 19, 8], [10, 10, 8], [40, 30, 8]])`);
  const picture = await looksLike();
  await page.setViewportSize({ width: 800, height: 700 });
  await page.waitForFunction(() => stage.canvasSize[0] !== 0 && Math.abs(stage.canvas.width - stage.canvas.clientWidth * devicePixelRatio) < 2);
  await page.setViewportSize({ width: 1280, height: 860 });
  await page.evaluate(async () => {
    const lost = stage.gl.getExtension("WEBGL_lose_context");
    const event = (name) => new Promise((done) => stage.canvas.addEventListener(name, done, { once: true }));
    const [gone, back] = [event("webglcontextlost"), event("webglcontextrestored")];
    lost.loseContext();
    await gone;
    await new Promise((done) => setTimeout(done, 50));
    lost.restoreContext();
    await back;
  });
  await page.waitForFunction(() => stage.painted === 2 && Math.abs(stage.canvas.width - stage.canvas.clientWidth * devicePixelRatio) < 2);
  const again = await looksLike();
  if (picture.some((c, i) => c.some((v, k) => !near(v, again[i][k], 12)))) wrong("after a lost card it looks like", again, "before", picture);
  await page.emulateMedia({ colorScheme: "dark" });
  await page.waitForFunction(() => getComputedStyle(document.body).backgroundColor !== "rgb(247, 247, 248)");
  await page.context().close();

  // Fingers: sideways turns, two zoom.
  const phone = await open(browser, job.page, { phone: true });
  await phone.locator(".stage canvas").scrollIntoViewIfNeeded();
  const b = await phone.locator(".stage canvas").boundingBox();
  const session = await phone.context().newCDPSession(phone);
  const touch = (type, ...points) => session.send("Input.dispatchTouchEvent", { type, touchPoints: points.map(([x, y], id) => ({ x: b.x + x, y: b.y + y, id })) });
  const seen = () => phone.evaluate(() => ({ ...stage.eye }));
  const start = await seen();
  await touch("touchStart", [100, 200]);
  for (const x of [120, 150, 190]) await touch("touchMove", [x, 200]);
  await touch("touchEnd");
  const turned = await seen();
  if (!(turned.turn < start.turn - 0.1)) wrong("a finger turns it from", start.turn, "to", turned.turn);
  await touch("touchStart", [150, 200], [200, 200]);
  for (const x of [15, 40, 60]) await touch("touchMove", [150 - x, 200], [200 + x, 200]);
  await touch("touchEnd");
  if (!((await seen()).near < turned.near * 0.8)) wrong("two fingers zoom from", turned.near, "to", (await seen()).near);
  await phone.context().close();
};

/** The page of a machine: a player for every scenario, and words in the language of the reader. */
checks.machine = async (browser) => {
  for (const [locale, words, others] of [["en-US", "not judged", "未判定"], ["zh-CN", "未判定", "not judged"]]) {
    const page = await open(browser, job.page, { films: true, locale });
    const text = await page.locator("body").innerText();
    for (const w of [words, ...job.says]) if (!text.includes(w)) wrong(locale, "does not say", w);
    if (text.includes(others)) wrong(locale, "says", others);
    const bars = page.locator(".film input[type=range]");
    if ((await bars.count()) !== job.ends.length) wrong(await bars.count(), "films, not", job.ends.length);
    for (const [i, end] of job.ends.entries()) {
      const film = page.locator(".film").nth(i);
      await bars.nth(i).evaluate((e) => {
        e.value = e.max;
        e.dispatchEvent(new Event("input"));
      });
      const shown = (await film.locator("tbody td").first().innerText()).trim();
      if (!near(parseFloat(shown), end, 0.15)) wrong("film", i, "ends at", shown, "not", end);
      const blank = await film.locator("canvas").evaluate((c) => c.width === 0 || c.height === 0);
      if (blank) wrong("film", i, "has no picture");
    }
    await page.context().close();
  }
  const phone = await open(browser, job.page, { films: true, phone: true });
  const [wide, seen] = await phone.evaluate(() => [document.documentElement.scrollWidth, innerWidth]);
  if (wide > seen) wrong("on a phone the page is", wide, "wide, the window", seen);
};

// ---------------------------------------------------------------------------

(async () => {
  const open = [];
  const launch = async (args) => {
    open.push(await chromium.launch({ args }));
    return open.at(-1);
  };
  const [, , name] = process.argv;
  try {
    // What only reads the text does without the graphics.
    await checks[name](await launch(["numbers", "tables", "samples", "sentences"].includes(name) ? NO_GL : GL), launch);
  } catch (e) {
    wrong(e.stack);
  }
  for (const b of open) await b.close();
  console.log(JSON.stringify({ problems, numbers }));
})();
