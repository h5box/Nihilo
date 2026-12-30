// The light of the page of plan/view.md: light.mjs PAGE [SCREENSHOTS]. A picture that moves and the one that has come to rest are seen from the same place,
// and nobody may see from their light which is which. Numbers and what is wrong come out as JSON.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");

const [, , file, shots] = process.argv, problems = [], told = {};
const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
for (const colorScheme of ["light", "dark"]) {
  const page = await (await browser.newContext({ viewport: { width: 1000, height: 700 }, colorScheme })).newPage();
  page.on("pageerror", (e) => problems.push(e.message));
  await page.goto(`file://${file}`);
  for (const end = Date.now() + 60000; !(await page.evaluate(() => !!self.nihilo?.stage())); await page.waitForTimeout(50)) if (Date.now() > end) throw new Error("never: the scene");
  await page.evaluate(() => nihilo.run(false));
  await page.waitForTimeout(2500);
  const seen = await page.evaluate(() => {
    const s = nihilo.stage(), { gl, canvas } = s, picture = () => {
      const out = new Uint8Array(4 * canvas.width * canvas.height);
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.readPixels(0, 0, canvas.width, canvas.height, gl.RGBA, gl.UNSIGNED_BYTE, out);
      return out;
    };
    // Nothing else draws meanwhile, and nothing has moved since the last picture.
    s.tick = () => {};
    clearTimeout(s.rest);
    const at = (moving) => {
      s.unlit();
      s.fit(moving, performance.now());
      s.draw(0, moving);
      if (!moving) for (let i = 1; i < 24; i++) s.draw(i, false);
      return picture();
    };
    const [moves, rests] = [at(true), at(false)];
    document.documentElement.style.setProperty("--shadow", "0");
    const bare = at(true);
    document.documentElement.style.removeProperty("--shadow");
    // Only the ground shows the shadow that is gone now.
    const bright = (p, i) => (p[i] + p[i + 1] + p[i + 2]) / 3, all = moves.length / 4;
    let [shadow, a, b, c, far] = [0, 0, 0, 0, 0];
    for (let i = 0; i < moves.length; i += 4) {
      if (Math.max(...[0, 1, 2].map((k) => Math.abs(moves[i + k] - rests[i + k]))) > 6) far++;
      if (Math.max(Math.abs(bright(moves, i) - bright(bare, i)), Math.abs(bright(rests, i) - bright(bare, i))) > 3) (shadow++), (a += bright(moves, i)), (b += bright(rests, i)), (c += bright(bare, i));
    }
    return { shadow: shadow / all, moves: a / shadow, rests: b / shadow, bare: c / shadow, far: far / all };
  });
  told[colorScheme] = seen;
  const { shadow, moves, rests, bare, far } = seen, wrong = (text) => problems.push(`${colorScheme}: ${text} ${JSON.stringify(seen)}`);
  if (!(shadow > 0.01) || !(rests < 0.95 * bare) || !(moves < 0.95 * bare)) wrong("nobody sees that it stands on the ground");
  if (Math.abs(moves - rests) > 0.02 * rests) wrong("the shadow on the ground changes when it comes to rest");
  if (far > 0.01) wrong("the picture changes when it comes to rest");
  if (shots) {
    for (const moving of [true, false]) {
      await page.evaluate((moving) => { const s = nihilo.stage(); s.unlit(); s.draw(0, moving); if (!moving) for (let i = 1; i < 24; i++) s.draw(i, false); }, moving);
      await page.screenshot({ path: `${shots}-${colorScheme}-${moving ? "moves" : "rests"}.png` });
    }
  }
}
await browser.close();
console.log(JSON.stringify({ problems, ...told }));
