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

(async () => {
  const browser = await chromium.launch({ args: GL });
  const blind = await chromium.launch({ args: ["--disable-3d-apis"] });
  await Promise.all(jobs.map(async (job) => {
    const page = await open(browser, job, { locale: "en-US" });
    const names = await page.locator("th").allTextContents();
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
    const button = page.locator("button");
    if (!job.boxes.length) {
      if (!(await button.isDisabled())) wrong(job.name, "can be played without pictures");
      return;
    }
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
    if ((await phone.locator("button").textContent()) !== "\u64ad\u653e") wrong(job.name, "speaks no Chinese");
    await phone.screenshot({ path: path.join(dir, `${job.name}-phone.png`), fullPage: true });
    const plain = await open(blind, { ...job, name: `${job.name}-blind` }, { locale: "en-US" });
    if (!(await plain.locator(".film p").textContent()).includes("cannot draw")) wrong(job.name, "does not say that it cannot draw");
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
