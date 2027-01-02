// The page of plan/view.md in a browser: look.mjs PAGE SCREENSHOT. What is wrong comes out as JSON, with the sheets that are there and
// how it keeps up. It knows no device: what it does comes out of the description of the page itself.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");

const [, , file, shot] = process.argv, problems = [], wrong = (...words) => problems.push(words.join(" "));
const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
async function open(options) {
  const page = await (await browser.newContext({ viewport: { width: 1200, height: 800 }, locale: "en-US", ...options })).newPage();
  page.on("pageerror", (e) => wrong(e.message));
  page.on("console", (m) => m.type() === "error" && wrong(m.text()));
  page.on("request", (r) => /^(file|blob|data):/.test(r.url()) || wrong("fetches", r.url()));
  await page.goto(`file://${file}`);
  await until(page, "the scene", () => page.evaluate(() => !!self.nihilo?.stage()));
  return page;
}
/** The rules of the page allow no text as a program, and waitForFunction is one. */
async function until(page, what, look) {
  for (const end = Date.now() + 60000; !(await look()); await page.waitForTimeout(50)) if (Date.now() > end) throw new Error(`never: ${what}`);
}
/** Two pictures of the browser later: whatever was asked of the page is drawn. */
const painted = (page) => page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
/** Where only words are read nobody waits for a picture, which without a graphics card takes all processors. */
const unseen = (page, yes) => page.evaluate((yes) => nihilo.stage()?.rests(yes), yes);
/** The scene draws nothing any more, as fine as it gets. */
async function still(page) {
  let last = -1;
  const frames = () => page.evaluate(() => (nihilo.stage().motions.size ? -1 : nihilo.stage().frames));
  await until(page, "a scene at rest", async () => { const was = last; await page.waitForTimeout(400); return (last = await frames()) >= 0 && last === was; });
}
/** What nobody could read or reach at this width. */
const seen = (page) => page.evaluate(() => {
  const out = [], root = document.documentElement;
  if (root.scrollWidth > innerWidth) out.push(`${root.scrollWidth - innerWidth} px wider than the screen`);
  for (const node of document.querySelectorAll("#page *")) {
    const text = [...node.childNodes].some((c) => c.nodeType === 3 && c.data.trim()), size = parseFloat(getComputedStyle(node).fontSize);
    if (text && node.getClientRects().length && size < 13) out.push(`${size} px: ${node.textContent.slice(0, 30)}`);
  }
  for (const node of document.querySelectorAll("button, input, canvas[role=application], select")) {
    const name = node.getAttribute("aria-label") || node.textContent.trim() || node.closest("label")?.textContent.trim();
    if (node.getClientRects().length && !name) out.push(`nobody says what this is: ${node.outerHTML.slice(0, 80)}`);
  }
  return out;
});

const told = {};
try {
  const page = await open({});
  Object.assign(told, await page.evaluate(() => ({ tabs: nihilo.panels().filter((p) => p.when?.() ?? true).map((p) => p.id), can: nihilo.own()?.can ?? [] })));
  const can = (deed) => told.can.includes(deed), values = () => page.evaluate(() => [...(nihilo.now.row?.values ?? [])]), at = () => page.evaluate(() => nihilo.now.row?.at ?? 0);
  if (can("run")) {
    await until(page, "it runs", async () => (await at()) > 0.2);
    // Whoever pulls a cable reads what it leads to, and not in which state it is.
    const pulls = await page.evaluate(() => [...document.querySelectorAll("button")].map((b) => b.textContent.trim()).filter((text) => /^(Connect|Disconnect) (connected|plugged|disconnected)$/i.test(text)));
    if (pulls.length) wrong("a button of a cable is called", ...pulls);
    // Stood still it stays, and goes on when somebody wants it.
    await page.focus("canvas.scene");
    await page.keyboard.press("Space");
    await until(page, "it is stopped", () => page.evaluate(() => !nihilo.view.running()));
    await painted(page);
    const stood = await at();
    await page.waitForTimeout(300);
    if ((await at()) !== stood) wrong("it does not stand still");
    await page.keyboard.press("Space");
    await until(page, "it goes on", async () => (await at()) > stood);
    // A scenario runs to its end and lets go.
    const name = await page.evaluate(() => nihilo.what().scenarios.reduce((a, b) => (b.seconds < a.seconds ? b : a)).name);
    await page.locator(".bar select").first().selectOption(name);
    await until(page, `the end of ${name}`, () => page.evaluate(() => nihilo.now.scenario() === null));
    if ((await page.locator(".bar select").first().inputValue()) !== "") wrong("the scenario is over and still chosen");
  }
  if (can("joint")) {
    // The slider of a joint moves that joint, and the scene goes along.
    await page.locator("nav button").first().click();
    const slider = page.locator('.sheet .knob input[type="range"]');
    if (!(await slider.count())) await page.locator(".sheet details.more summary").first().click();
    const pose = () => page.evaluate(() => JSON.stringify([...nihilo.now.row.poses])), before = await pose();
    await slider.first().focus();
    for (let i = 0; i < 40; i++) await page.keyboard.press("ArrowRight");
    if (!(await slider.first().evaluate((n) => n === document.activeElement))) wrong("the slider loses the focus while it moves");
    await until(page, "the joint moves", async () => (await pose()) !== before);
  }
  await unseen(page, true);
  // Whatever the page has to say comes and goes without moving what a finger reaches for.
  if (await page.locator(".sheet input").count()) {
    const at = () => page.evaluate(() => document.querySelector(".sheet input").getBoundingClientRect().y), stood = await at();
    const says = [(n) => n.pace.set(0.5), (n) => n.broken.set("a test"), (n) => n.faults.set([{ at: 0, who: "x", text: "too hot" }]), (n) => n.pace.set(1), (n) => n.broken.set(null), (n) => n.faults.set([])];
    for (const f of says) {
      await page.evaluate(`(${f})(nihilo.now)`);
      await painted(page);
      if ((await at()) !== stood) wrong(`the slider jumps by ${(await at()) - stood} px: ${f}`);
    }
  }
  // Every sheet, and in each something.
  for (const tab of await page.locator("nav button").all()) {
    await tab.click();
    await painted(page);
    await until(page, `something on the sheet ${await tab.innerText()}`, async () => (await page.locator(".sheet").innerText()).trim().length >= 3);
    (await seen(page)).forEach((x) => wrong("on a sheet:", x));
  }
  await unseen(page, false);
  // The board alone, one of its nets, and its temperatures: each is another picture, and afterwards all is there again.
  if (told.tabs.includes("board")) {
    const shot_ = async () => { await painted(page), await still(page); return (await page.locator("canvas.scene").screenshot()).toString("base64"); }, go = (tab) => page.evaluate((tab) => nihilo.view.tab.set(tab), tab);
    const hidden = () => page.evaluate(() => nihilo.stage().shape.bodies.filter((b) => nihilo.stage().hidden.has(b.id) && b.kind !== "part" && b.kind !== "board").length);
    // What goes on changes the picture too, and a second look would always see another one.
    const goes = await page.evaluate(() => nihilo.view.running());
    await page.evaluate(() => nihilo.run(false));
    await go("board");
    // Each board, however it stands: one looks straight at it, so its corners make a rectangle, and that is most of the picture one way or the other.
    for (let i = await page.evaluate(() => nihilo.scene().boards.length); i-- > 0; ) {
      await page.evaluate((i) => nihilo.view.board.set(i), i);
      for (const side of [0, 1]) {
        if (side) await page.locator(".sheet .do button").nth(1).click();
        await until(page, "the eye at the board", () => page.evaluate(() => !nihilo.stage().motions.size));
        const [a, b, c, d, wide, high, turned] = await page.evaluate((i) => {
          const s = nihilo.stage(), lot = s.lots().find((l) => l.board === i && l.bodies.some((b) => b.kind === "board")), { low, high } = lot.bodies.find((b) => b.kind === "board");
          const corner = (x, y) => s.project(lot.rows.map((r, k) => lot.at[k] + r[0] * x + r[1] * y + r[2] * high[2]));
          const { eye } = s.lens(), out = lot.rows.reduce((sum, r, k) => sum + r[2] * (eye[k] - lot.at[k]), 0);
          return [corner(low[0], low[1]), corner(high[0], low[1]), corner(high[0], high[1]), corner(low[0], high[1]), s.canvas.clientWidth, s.canvas.clientHeight, out > 0 ? 0 : 1];
        }, i);
        const xs = [a, b, c, d].map((p) => p[0]), ys = [a, b, c, d].map((p) => p[1]), size = [Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys)];
        const square = [a, b, c, d].every((p, k, all) => { const q = all[(k + 1) % 4]; return Math.min(Math.abs(p[0] - q[0]), Math.abs(p[1] - q[1])) < 0.02 * Math.max(...size); });
        if (!square || turned !== side || Math.max(size[0] / wide, size[1] / high) < 0.6 || size[0] > wide || size[1] > high) wrong("board", i, "side", side, "is not seen from before:", JSON.stringify([a, b, c, d]), "in", wide, high);
      }
    }
    await page.evaluate(() => nihilo.view.board.set(0));
    // It lies clear of the title and the bar, however one came to it, and on a telephone that somebody turns round as well.
    const clear = async (how) => {
      await until(page, "the eye at the board", () => page.evaluate(() => !nihilo.stage().motions.size));
      await painted(page);
      const [high, low, over, under, share] = await page.evaluate(() => {
        const s = nihilo.stage(), lot = s.lots().find((l) => l.board === 0 && l.bodies.some((b) => b.kind === "board")), b = lot.bodies.find((b) => b.kind === "board"), ys = [], xs = [];
        for (let i = 0; i < 8; i++) { const p = b.low.map((v, k) => ((i >> k) & 1 ? b.high[k] : v)), [x, y] = s.project(lot.rows.map((r, k) => lot.at[k] + r[0] * p[0] + r[1] * p[1] + r[2] * p[2])); xs.push(x), ys.push(y); }
        const room = s.canvas.parentElement.getBoundingClientRect(), bar = document.querySelector(".bar").getBoundingClientRect(), title = document.querySelector(".top header").getBoundingClientRect();
        const free = (bar.height ? bar.top : room.bottom) - room.top - (s.covered[0] ? title.bottom - room.top : 0);
        return [Math.min(...ys), Math.max(...ys), s.covered[0] ? title.bottom - room.top : 0, bar.height ? bar.top - room.top : room.height, Math.max((Math.max(...ys) - Math.min(...ys)) / free, (Math.max(...xs) - Math.min(...xs)) / room.width)];
      });
      if (high < over - 1 || low > under + 1 || share < 0.6) wrong(`${how}: the board reaches from ${high} to ${low}, free is ${over} to ${under}, and it takes ${share} of that`);
    };
    const size = page.viewportSize(), press = (n) => page.locator(".sheet .do button").nth(n).click();
    await clear("at once");
    await go("explode"), await press(1);
    await until(page, "it is apart", () => page.evaluate(() => nihilo.stage().apart === 1 && !nihilo.stage().motions.size));
    await press(0), await go("board"), await clear("while it is put together");
    await page.setViewportSize({ width: 390, height: 844 }), await clear("on a telephone");
    await page.setViewportSize(size), await clear("and back");
    await go("parts");
    await until(page, "the eye goes back", () => page.evaluate(() => !nihilo.stage().motions.size));
    const home = await page.evaluate(() => { const s = nihilo.stage(); return [s.eye.near * s.frame_.far, s.framing().far]; });
    if (Math.abs(home[0] - home[1]) > 0.01 * home[1]) wrong("the eye comes back to another place than it had at first:", home);
    await go("board"), await clear("once more");
    const whole = await shot_(), covered = await hidden(), nets = page.locator(".sheet select").last();
    if (await page.evaluate(() => nihilo.scene().models[0]?.routed)) {
      await nets.selectOption({ index: 1 });
      if ((await shot_()) === whole) wrong("nobody sees the net that is chosen");
      await nets.selectOption({ index: 0 });
    }
    if (await page.evaluate(() => nihilo.report()?.[0]?.heat)) {
      await go("heat");
      if ((await shot_()) === whole) wrong("nobody sees the temperatures");
    }
    await go("parts");
    if (goes) await page.evaluate(() => nihilo.run(true));
    if (covered) await until(page, "what was taken off to see the board comes back", async () => (await hidden()) < covered);
  }
  // A machine that needs 160 ms for a picture gets fewer pixels to draw within a second, one that was held up once keeps them, and as long as
  // something moves none is drawn with all of them, however long the last one took.
  const slow = await page.evaluate(async () => {
    const s = nihilo.stage(), had = { scale: s.scale, busy: s.busy, pace: s.pace, judged: s.judged }, anew = () => Object.assign(s, { scale: 1, busy: 0, pace: 16, judged: 0, before: undefined, gap: undefined });
    const after = (gaps) => { anew(); let now = 1e6; s.fit(true, now); for (const gap of gaps) s.fit(true, (now += gap)); return s.scale; };
    const told = { slow: after(Array(6).fill(160)), once: after([16, 16, 160, 16, 16, 16, 16]) };
    Object.assign(s, { scale: 0.5, busy: 0 });
    s.redraw(), (s.changed -= 1000);
    const drawn = s.frames;
    while (s.frames === drawn) await new Promise((done) => setTimeout(done, 1));
    told.share = s.size[0] / s.canvas.width;
    Object.assign(s, had, { before: undefined, gap: undefined }), s.redraw();
    return told;
  });
  if (slow.slow > 0.6 || slow.once !== 1 || slow.share > 0.6) wrong("a slow machine:", JSON.stringify(slow));
  // Whole and taken apart it fills the picture, and all of it is in there.
  for (const share of [1, 0]) {
    const size = await page.evaluate((share) => {
      const s = nihilo.stage();
      Object.assign(s.eye, { turn: -0.42, tilt: 0.62, near: 1, shift: [0, 0], aim: [0, 0, 0] });
      s.take(share, true);
      const seen = s.lots().flatMap((l) => l.bodies.filter((b) => b.count && b.kind !== "thing").flatMap((b) => [0, 1, 2, 3, 4, 5, 6, 7].map((i) => { const p = b.low.map((v, k) => ((i >> k) & 1 ? b.high[k] : v)); return s.project(l.rows.map((r, k) => l.at[k] + r[0] * p[0] + r[1] * p[1] + r[2] * p[2])); })));
      return [s.canvas.clientWidth, s.canvas.clientHeight].map((whole, k) => [Math.min, Math.max].map((f) => f(...seen.map((p) => p[k])) / whole));
    }, share);
    if (size.flat().some((x) => !(x > -0.01 && x < 1.01)) || Math.max(...size.map(([a, b]) => b - a)) < 0.25) wrong(share ? "taken apart" : "whole", "its pieces lie from", JSON.stringify(size), "of the picture");
  }
  // Something of the tree: it is chosen, and the eye goes there.
  await page.evaluate(() => nihilo.view.tab.set("parts"));
  const near = () => page.evaluate(() => nihilo.stage().eye.near);
  // From farther away than any of them is looked at: the first may be all there is.
  await page.evaluate(() => nihilo.stage().zoom(1.5));
  const far = await near();
  await page.locator(".tree button").first().click();
  // A browser that paints with a crowded processor may take longer than a second for the first picture on the way.
  await until(page, "the eye goes to what is chosen", async () => (await near()) !== far && !(await page.evaluate(() => nihilo.stage().motions.has("eye"))));
  if (!(await page.locator(".one h2").count())) wrong("nobody says what is chosen");
  if (shot) await page.screenshot({ path: shot });

  // Another scene and another description in the place of these: what is chosen and where one stands stays.
  await page.evaluate(() => nihilo.view.tab.set("explode"));
  await page.locator(".choice button").nth(1).click();
  const kept = () => page.evaluate(() => JSON.stringify([nihilo.view.chosen(), nihilo.view.cut(), nihilo.view.tab(), nihilo.stage().eye.turn, nihilo.stage().eye.near])), was = await kept();
  await page.evaluate(() => { nihilo.change("scene", structuredClone(nihilo.scene())); nihilo.change("what", structuredClone(nihilo.what())); nihilo.change("found", [{ place: "hw/main.nhl:3", message: "something is wrong here" }]); });
  await until(page, "somebody says what is wrong with the source", async () => (await page.locator(".found").allInnerTexts()).join().includes("something is wrong here"));
  await painted(page);
  if ((await kept()) !== was) wrong("another scene changes where one was:", was, await kept());
  if (can("run")) {
    await unseen(page, true);
    // Another simulation goes through what was done, up to the same moment, or begins at 0 and says so where that takes long.
    const [stood, numbers] = [await at(), (await values()).length];
    await page.evaluate(async () => { nihilo.run(false); await nihilo.change("own", structuredClone(nihilo.own())); });
    await until(page, "the new simulation", async () => (await page.evaluate(() => nihilo.now.anew())) ? (await at()) < 1 : (await at()) >= stood - 0.1);
    // A slider stands where the new one has it, soon after the beginning and later.
    const slides = await page.evaluate(() => nihilo.controls().find((c) => c.kind === "slider")?.id);
    if (slides) for (const seconds of [0.05, 1.5]) {
      const told = () => page.evaluate((id) => nihilo.controlValue(nihilo.controls().find((c) => c.id === id)), slides);
      await page.evaluate((id) => { const c = nihilo.controls().find((c) => c.id === id); nihilo.begin(null), nihilo.set(c, c.range[1]); }, slides);
      const set = await told();
      await until(page, `${seconds} s`, async () => { const t = await at(); return t >= seconds && t < seconds + 5; });
      await page.evaluate(async () => { nihilo.run(false); await nihilo.change("own", structuredClone(nihilo.own())); });
      // Right after the change the old value may still stand there.
      await page.waitForTimeout(500);
      await until(page, `${slides} at ${set} with another simulation too`, async () => (await told()) === set);
    }
    if ((await values()).length !== numbers) wrong("the new simulation has other numbers");
  }

  // On a phone, in the dark, in the other language.
  const phone = await open({ viewport: { width: 360, height: 740 }, locale: "zh-CN", colorScheme: "dark", hasTouch: true, isMobile: true });
  await unseen(phone, true);
  for (const tab of await phone.locator("nav button").all()) {
    await tab.click();
    await painted(phone);
    (await seen(phone)).forEach((x) => wrong("on a phone", x));
  }
} catch (e) { wrong(e.stack); }
await browser.close();
console.log(JSON.stringify({ problems, ...told }));
