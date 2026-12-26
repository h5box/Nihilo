// node page.js <job.json> <directory for the pages and pictures>
const { chromium } = require("playwright");
const fs = require("fs");
const path = require("path");

const [jobs, dir] = [JSON.parse(fs.readFileSync(process.argv[2], "utf8")), process.argv[3]];
const GL = ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"];
const problems = [];
const wrong = (...what) => problems.push(what.join(" "));
// The page keeps its player for itself, so the test asks for it by a name that only it gives.
const KEEP = ["replaceChildren(filmPlayer(", "replaceChildren((window.player = filmPlayer("];

async function open(browser, job, options) {
  const file = path.join(dir, `${job.name}.html`);
  if (!job.page.includes(KEEP[0])) throw new Error("the page does not start its player");
  fs.writeFileSync(file, job.page.replace(KEEP[0], KEEP[1]).replace(".textContent)).node)", ".textContent))).node)"));
  const page = await browser.newPage({ viewport: { width: 900, height: 900 }, ...options });
  page.on("pageerror", (e) => wrong(job.name, e));
  page.on("console", (m) => ["error", "warning"].includes(m.type()) && !/GPU stall|GL Driver/.test(m.text()) && wrong(job.name, m.text()));
  page.on("request", (r) => r.url().startsWith("file:") || r.url().startsWith("data:") || wrong(job.name, "loads", r.url()));
  await page.goto(`file://${file}`);
  return page;
}

/** Where a link that is drawn alone leaves traces, and where the box around it is. */
const traces = ([link, points]) => {
  player.alone(link);
  const { gl } = player.stage;
  const [w, h] = [player.canvas.width, player.canvas.height];
  const bytes = new Uint8Array(w * h * 4);
  gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, bytes);
  const seen = [w, h, -1, -1];
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    if (!bytes[4 * (y * w + x) + 3]) continue;
    const down = h - 1 - y;
    [seen[0], seen[1], seen[2], seen[3]] = [Math.min(seen[0], x), Math.min(seen[1], down), Math.max(seen[2], x + 1), Math.max(seen[3], down + 1)];
  }
  const at = points.map((p) => player.project(p));
  const [xs, ys] = [at.map((p) => p[0]), at.map((p) => p[1])];
  return { seen, box: [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)], size: [w, h] };
};

async function moments(page, job) {
  let far = 0;
  for (const [i, t] of job.times.entries()) {
    const ours = await page.evaluate((t) => (player.show(t), player.now().poses), t);
    job.poses[i].forEach((p, k) => {
      const [a, b] = [[...p.at, ...p.turn], [...ours[k].at, ...ours[k].turn]];
      const same = a.slice(3).reduce((s, x, j) => s + x * b[3 + j], 0) < 0 ? -1 : 1;
      a.forEach((x, j) => (far = Math.max(far, Math.abs(x - (j < 3 ? 1 : same) * b[j]))));
    });
    if (ours.length !== job.poses[i].length) wrong(job.name, "has", ours.length, "links");
  }
  if (!(far < 1e-12)) wrong(job.name, "poses differ by", far);
  return far;
}

async function pictures(page, job) {
  let [widest, looked] = [0, 0];
  for (const i of [0, 7, 20]) {
    if (!job.boxes[i]) continue;
    for (const camera of [[-0.6, 0.45], [2.1, 1.2]]) {
      await page.evaluate(([t, [turn, tilt]]) => (Object.assign(player.camera, { turn, tilt }), player.show(t)), [job.times[i], camera]);
      for (const [link, points] of job.boxes[i].entries()) {
        if (!points.length) continue;
        const { seen, box, size } = await page.evaluate(traces, [link, points]);
        looked++;
        const at = `${job.name}: link ${link} at ${job.times[i]} s: drawn ${seen}, expected ${box.map(Math.round)}`;
        if (box[0] < 0 || box[1] < 0 || box[2] > size[0] || box[3] > size[1]) wrong(at, "is cut off");
        const out = Math.max(box[0] - seen[0], box[1] - seen[1], seen[2] - box[2], seen[3] - box[3]);
        const missing = Math.max(seen[0] - box[0], seen[1] - box[1], box[2] - seen[2], box[3] - seen[3]);
        if (out > 1.5) wrong(at, "stands out");
        if (job.exact[link]) widest = Math.max(widest, missing);
        if (missing > (job.exact[link] ? 1.5 : 0.35 * Math.max(box[2] - box[0], box[3] - box[1]) + 1.5)) wrong(at, "is too small");
      }
    }
  }
  await page.evaluate(() => player.alone(null));
  return [looked, widest];
}

/** Every curve: its value, its row in the table, and its dot between the numbers beside the chart. */
async function curves(page, job) {
  let far = 0;
  for (const [i, t] of job.times.entries()) {
    const seen = await page.evaluate(([t, many]) => {
      player.show(t);
      const numbers = (e) => Number(e.textContent.replace("\u2212", "-"));
      const dots = player.charts.flatMap(({ svg }) => {
        const ticks = [...svg.querySelectorAll("text[data-value]")].map((e) => [Number(e.dataset.value), Number(e.getAttribute("y")) - 4, numbers(e)]);
        const [a, b] = [ticks[0], ticks.at(-1)];
        const what = (y) => a[0] + ((y - a[1]) / (b[1] - a[1])) * (b[0] - a[0]);
        const wrong = ticks.some((k) => Math.abs(k[0] - k[2]) > 1e-9);
        return [...svg.querySelectorAll("circle")].map((c) => ({ link: Number(c.dataset.link), value: wrong ? NaN : what(Number(c.getAttribute("cy"))), pixel: Math.abs((b[0] - a[0]) / (b[1] - a[1])), title: svg.getAttribute("aria-label") }));
      });
      const heads = [...document.querySelectorAll("thead th")].map((e) => e.textContent);
      const table = [...document.querySelectorAll("tbody tr")].map((r) => Object.fromEntries([...r.children].map((c, k) => [heads[k], c.textContent])));
      return { values: Array.from({ length: many }, (_, k) => player.value(k)), dots, table };
    }, [t, job.curves.length]);
    job.curves.forEach((c, k) => {
      far = Math.max(far, Math.abs(seen.values[k] - c.values[i]));
      const dot = seen.dots.find((d) => d.link === c.link && d.title === c.quantity);
      if (!dot || !(Math.abs(dot.value - c.values[i]) < 0.02 * dot.pixel + 1e-9)) wrong(job.name, c.quantity, "of", c.link, "at", t, "s: the dot says", dot?.value, "not", c.values[i]);
      const row = seen.table.find((r) => r.Joint === job.links[c.link]);
      const cell = Object.entries(row).find(([head]) => head.startsWith(c.quantity))[1];
      if (!(Math.abs(Number(cell.replace("\u2212", "-")) - c.values[i]) <= 0.0501)) wrong(job.name, c.quantity, "of", c.link, "at", t, "s: the table says", cell, "not", c.values[i]);
    });
  }
  if (!(far < 1e-9)) wrong(job.name, "curves differ by", far);
  // A press in a chart goes to its time; a chosen joint shows its limit; another click lets it go.
  const chart = page.locator("figure svg").first();
  const box = await chart.boundingBox();
  await page.mouse.click(box.x + 52 + (box.width - 66) / 4, box.y + 60);
  const at = await page.evaluate(() => player.now().seconds);
  if (Math.abs(at - 0.5) > 0.02) wrong(job.name, "a click at a quarter goes to", at);
  if (!(await page.locator(".tip").first().textContent()).includes("0.50 s")) wrong(job.name, "tip", await page.locator(".tip").first().textContent());
  const name = page.locator("tbody button").nth(1);
  const colours = () => page.evaluate(() => {
    const lines = [...document.querySelector("figure svg").querySelectorAll("polyline")].map((l) => l.getAttribute("stroke"));
    return [lines.length, new Set(lines).size];
  });
  const [lines, different] = await colours();
  if (different !== (lines > 8 ? 1 : lines)) wrong(job.name, lines, "lines in", different, "colours");
  await name.click();
  if (lines > 8 && (await colours())[1] !== 2) wrong(job.name, "does not single out what was chosen");
  if ((await page.locator("line.limit").count()) < 1 || !(await page.locator("polyline.back").count())) wrong(job.name, "shows no limit");
  const ticks = await page.evaluate(() => player.charts.map((c) => c.svg.querySelectorAll("text[data-value]").length));
  if (ticks.some((n) => n < 3 || n > 7)) wrong(job.name, "numbers beside the charts:", ticks);
  await page.screenshot({ path: path.join(dir, `${job.name}-chosen.png`), fullPage: true });
  await name.click();
  if (await page.locator("line.limit").count()) wrong(job.name, "keeps the limit");
}

/** A blue box inside a yellow cover: who looks inside sees both colours in the middle, who does not only the cover. */
async function covered(browser, job) {
  const page = await open(browser, job, { locale: "en-US" });
  const button = page.getByRole("button", { name: "See inside" });
  const look = () => page.evaluate(() => {
    player.draw();
    const { gl } = player.stage;
    const one = new Uint8Array(4);
    gl.readPixels(player.canvas.width >> 1, player.canvas.height >> 1, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, one);
    return [...one];
  });
  const inside = await look();
  if ((await button.getAttribute("aria-pressed")) !== "true" || !(inside[2] > 60 && inside[0] > 30)) wrong(job.name, "does not show what is inside:", inside);
  await page.screenshot({ path: path.join(dir, `${job.name}.png`) });
  await shades(page);
  await button.click();
  const outside = await look();
  if ((await button.getAttribute("aria-pressed")) !== "false" || outside[2] > 5 || outside[0] < 60) wrong(job.name, "shows more than the cover:", outside);
  console.log(`${job.name}: inside ${inside}, outside ${outside}`);
}

/** A long plate with a rounded edge: a corner in the middle of the edge has slivers of the plate only, and still all of the plate is one shade. */
async function shades(page) {
  const [corners, triangles] = [[], []];
  const add = (...p) => corners.push(p.map((x) => Math.round(x * 100))) - 1;
  // All but one of its triangles are slivers from a corner that lies almost in line with the edge.
  const far = add(-50, -1, 0);
  const other = add(200, -40, 0);
  const rows = Array.from({ length: 101 }, (_, i) => [0, 15, 30, 45].map((a) => add(i, 3 * Math.sin((a * Math.PI) / 180), 3 * Math.cos((a * Math.PI) / 180) - 3)));
  for (let i = 0; i < 100; i++) {
    triangles.push([far, rows[i + 1][0], rows[i][0]]);
    for (let k = 0; k < 3; k++) triangles.push([rows[i][k], rows[i + 1][k], rows[i + 1][k + 1]], [rows[i][k], rows[i + 1][k + 1], rows[i][k + 1]]);
  }
  triangles.push([far, other, rows[100][0]]);
  const since = (list) => list.map((x, i) => x - (i ? list[i - 1] : 0));
  const skin = { corners: corners.flatMap((p, i) => p.map((x, a) => x - (i ? corners[i - 1][a] : 0))), triangles: since(triangles.flat()) };
  const list = await page.evaluate((skin) => filmSkin(skin), skin);
  let [worst, bent] = [0, 0];
  for (let f = 0; 18 * f < list.length; f++) {
    const up = [0, 1, 2].map((j) => (Math.acos(Math.min(1, Math.abs(list[18 * f + 6 * j + 5]))) * 180) / Math.PI);
    if ([0, 1, 2].every((j) => Math.abs(list[18 * f + 6 * j + 2]) < 1e-9)) worst = Math.max(worst, ...up);
    else bent = Math.max(bent, ...up);
  }
  if (!(worst < 0.5) || !(bent > 35)) wrong("a flat face bends by", worst, "degrees at its corners, the rounding beside it by", bent);
  console.log(`a flat face is flat within ${worst.toFixed(2)} degrees`);
}

/** A machine that goes away stays on the picture, large and near its middle, and the ground passes by. */
async function goes(browser, job) {
  const page = await open(browser, job, { locale: "en-US" });
  let [least, sways] = [1, 0];
  for (const [i, t] of job.times.entries()) {
    await page.evaluate((t) => player.show(t), t);
    const { seen, box, size } = await page.evaluate(traces, [0, job.boxes[i]]);
    if (box[0] < 0 || box[1] < 0 || box[2] > size[0] || box[3] > size[1]) wrong(job.name, "is cut off at", t, "s");
    least = Math.min(least, (seen[3] - seen[1]) / size[1]);
    if (t > 0.3 && t < 3.7) sways = Math.max(sways, Math.abs((seen[0] + seen[2]) / 2 / size[0] - 0.5));
  }
  if (least < 0.3) wrong(job.name, "is", least, "of the picture high");
  if (sways > 0.1) wrong(job.name, "leaves the middle by", sways, "of the picture");
  const ground = await page.evaluate(() => {
    player.alone(-2);
    const [a, b] = [player.project([3, 0, 0]), player.project([3.1, 0, 0])];
    player.show(2);
    return [a, b, player.project([3, 0, 0])];
  });
  if (!(Math.hypot(ground[0][0] - ground[2][0], ground[0][1] - ground[2][1]) > 50)) wrong(job.name, "the ground does not pass by", JSON.stringify(ground));
  await page.evaluate(() => player.alone(null));
  await page.screenshot({ path: path.join(dir, `${job.name}.png`) });
  console.log(`${job.name}: at least ${(100 * least).toFixed(0)} % of the picture high, at most ${(100 * sways).toFixed(1)} % beside its middle`);
}

(async () => {
  const browser = await chromium.launch({ args: GL });
  const blind = await chromium.launch({ args: ["--disable-3d-apis"] });
  await Promise.all(jobs.map(async (job) => {
    if (job.name === "covered") return covered(browser, job);
    if (job.name === "goes") return goes(browser, job);
    const page = await open(browser, job, { locale: "en-US" });
    const names = await page.locator("tbody th").allTextContents();
    if (await page.getByRole("button", { name: "See inside" }).count()) wrong(job.name, "has nothing to look into, but offers it");
    if (names.some((n) => !job.links.includes(n)) || !names.length) wrong(job.name, "names", names);
    if ((await page.locator("h1").textContent()) !== job.title || (await page.title()) !== job.title.trim()) wrong(job.name, "has the title", await page.title());
    // Looked at from the front, x goes to the right, z up, and y away from who looks.
    const axes = await page.evaluate(() => {
      Object.assign(player.camera, { turn: 0, tilt: 0.3 });
      return [[0, 0, 0], [0.01, 0, 0], [0, 0.01, 0], [0, 0, 0.01]].map(player.project);
    });
    if (!(axes[1][0] > axes[0][0] && axes[2][1] < axes[0][1] && axes[3][1] < axes[2][1])) wrong(job.name, "axes", JSON.stringify(axes));
    const far = await moments(page, job);
    const [looked, widest] = await pictures(page, job);
    console.log(`${job.name}: poses within ${far.toExponential(1)}, ${looked} pictures of links, boxes within ${widest.toFixed(2)} pixels`);
    const button = page.locator(".bar button").first();
    if (!job.boxes.length) {
      if (!(await button.isDisabled())) wrong(job.name, "can be played without pictures");
      return;
    }
    await curves(page, job);
    // The slider, the clock and the values of the joints go together.
    await page.locator("input").fill("50");
    const state = await page.evaluate(() => [player.now().seconds, document.querySelector("output").textContent]);
    if (Math.abs(state[0] - 1) > 1e-9 || state[1] !== "1.00 / 2.00 s") wrong(job.name, "slider", state);
    // Played from there it takes the time that is left, ends there and can begin again.
    const begun = Date.now();
    await button.click();
    if ((await button.textContent()) !== "Pause") wrong(job.name, "button says", await button.textContent());
    await page.waitForFunction(() => !player.now().playing);
    const took = Date.now() - begun;
    if (took < 900) wrong(job.name, "plays 1 s in", took, "ms");
    if ((await page.evaluate(() => player.now().seconds)) !== 2) wrong(job.name, "does not get to its end");
    // Dragging turns the camera, keys bring it closer.
    const before = await page.evaluate(() => ({ ...player.camera }));
    await page.locator("canvas").scrollIntoViewIfNeeded();
    const box = await page.locator("canvas").boundingBox();
    await page.mouse.move(box.x + 200, box.y + 200);
    await page.mouse.down();
    await page.mouse.move(box.x + 300, box.y + 220, { steps: 4 });
    await page.mouse.up();
    await page.locator("canvas").press("+");
    const after = await page.evaluate(() => ({ ...player.camera }));
    if (Math.abs(before.turn - after.turn - 0.8) > 0.05 || !(after.tilt > before.tilt) || !(after.far < before.far)) wrong(job.name, "camera", JSON.stringify([before, after]));
    await page.evaluate(() => (Object.assign(player.camera, { turn: -0.6, tilt: 0.45 }), player.show(0.7), player.draw()));
    await page.screenshot({ path: path.join(dir, `${job.name}.png`), fullPage: true });
    // A narrow screen, the other language and no graphics card.
    const phone = await open(browser, job, { locale: "zh-CN", viewport: { width: 360, height: 700 }, colorScheme: "dark" });
    if (await phone.evaluate(() => document.documentElement.scrollWidth > innerWidth)) wrong(job.name, "is too wide for a phone");
    const name = await phone.locator("tbody button").nth(1).boundingBox();
    if (name.height > 40) wrong(job.name, "breaks a short name on a phone");
    if ((await phone.locator(".bar button").first().textContent()) !== "\u64ad\u653e") wrong(job.name, "speaks no Chinese");
    await phone.screenshot({ path: path.join(dir, `${job.name}-phone.png`), fullPage: true });
    const plain = await open(blind, { ...job, name: `${job.name}-blind` }, { locale: "en-US" });
    if (!(await plain.locator(".bar + p").textContent()).includes("cannot draw")) wrong(job.name, "does not say that it cannot draw");
  }));
  await Promise.all([browser.close(), blind.close()]);
  if (problems.length) {
    console.log(problems.slice(0, 30).join("\n"));
    process.exit(1);
  }
})().catch((e) => {
  console.log(problems.join("\n"));
  console.error(e);
  process.exit(1);
});
