// How the page of a device looks on two makes of graphics, neither of which needs a card: SwiftShader and, where it is there, Mesa.
// `node makes.mjs PAGE`; what is wrong comes out as JSON. No picture is compared with one of yesterday: a device has no large pieces that are
// quite black, and one that was taken apart looks afterwards as it did before.
import { createRequire } from "node:module";
import { readFileSync, writeFileSync } from "node:fs";
const { chromium } = createRequire(import.meta.url)("playwright");

const file = process.argv[2], problems = [], numbers = {};
const wrong = (...words) => problems.push(words.join(" "));
const MAKES = {
  SwiftShader: { args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] },
  Mesa: { args: ["--use-angle=gl-egl"], env: { ...process.env, LIBGL_ALWAYS_SOFTWARE: "1", EGL_PLATFORM: "surfaceless" } },
};

/** The page, whose picture stands still until it is told to go on. */
async function open(browser, path, colorScheme = "light") {
  const page = await (await browser.newContext({ viewport: { width: 420, height: 700 }, locale: "en-US", colorScheme, reducedMotion: "reduce" })).newPage();
  page.on("pageerror", (e) => wrong(e.message));
  await page.goto(`file://${path}`);
  // The rules of the page allow no text as a program, and waitForFunction is one.
  for (const end = Date.now() + 60000; !(await page.evaluate(() => !!self.nihilo?.stage())); await page.waitForTimeout(100)) if (Date.now() > end) throw new Error("the page does not show its device");
  await page.evaluate(() => nihilo.run(false));
  await page.waitForTimeout(1500);
  await page.evaluate(() => {
    const s = nihilo.stage(), { gl, canvas } = s;
    // Whoever walks around casts no shadow anew: the page does not either, and it takes ten times as long as the picture.
    s.unlit();
    self.look = {
      dots() {
        // However slow this computer is: with all its pixels.
        Object.assign(s, { scale: 1, pace: 16, judged: performance.now() });
        s.fit(true, performance.now()), s.draw(0, true);
        const px = new Uint8Array(canvas.width * canvas.height * 4);
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        gl.readPixels(0, 0, canvas.width, canvas.height, gl.RGBA, gl.UNSIGNED_BYTE, px);
        return px;
      },
      /** Dots where the device is, and how many of them are quite black. */
      dark() {
        const all = this.dots(), { each, flats } = s;
        s.each = s.flats = () => {};
        const table = this.dots();
        Object.assign(s, { each, flats });
        let [body, dark] = [0, 0];
        for (let i = 0; i < all.length; i += 4) {
          if (all[i] === table[i] && all[i + 1] === table[i + 1] && all[i + 2] === table[i + 2]) continue;
          body++;
          if (Math.max(all[i], all[i + 1], all[i + 2]) === 0) dark++;
        }
        return [body, dark];
      },
    };
  });
  return page;
}
/** As the slider does it. */
const apart = async (page, share) => {
  await page.evaluate((share) => (nihilo.stage().take(share, true), nihilo.view.apart.set(share)), share);
  if ((await page.evaluate(() => nihilo.stage().apart)) !== share) wrong("it does not come apart");
};

/** The largest share of black in the device, from eight sides and two heights. */
const around = (page) => page.evaluate(() => {
  const { eye } = nihilo.stage(), { turn, tilt } = eye, seen = [];
  for (const height of [1.05, 0.45]) for (let k = 0; k < 8; k++) {
    Object.assign(eye, { tilt: height, turn: turn + (k * Math.PI) / 4 });
    const [body, dark] = look.dark();
    seen.push([dark / Math.max(body, 1), `turned by ${45 * k} degrees, tilt ${height}`, body]);
  }
  Object.assign(eye, { turn, tilt });
  return seen.sort((a, b) => b[0] - a[0])[0];
});

// As a driver that throws away neither what looks away nor what it is told to: the test has to see that.
const page = readFileSync(file, "utf8"), good = "if (!within && dot(n, toEye) < -.1) discard;", culls = "else gl.enable(gl.CULL_FACE);";
if ([good, culls].some((text) => page.split(text).length !== 2)) wrong("the walls that look away are left out in another way now: spoil that one");
const spoilt = file.replace(/\.html$/, "-spoilt.html");
const bad = "gl_FragDepth = gl_FragCoord.z; if (!within && dot(n, toEye) < -.1) { gl_FragDepth = 0.; result = vec4(0., 0., 0., 1.); return; }";
writeFileSync(spoilt, page.replace(/<meta http-equiv="Content-Security[^>]*>/, "").replace(good, bad).replace(culls, "else gl.disable(gl.CULL_FACE);"));

for (const [make, how] of Object.entries(MAKES)) {
  const browser = await chromium.launch({ ...how, args: [...how.args, "--ignore-gpu-blocklist"] });
  const first = await open(browser, file);
  const name = await first.evaluate(() => { const { gl } = nihilo.stage(); return gl.getParameter(gl.getExtension("WEBGL_debug_renderer_info").UNMASKED_RENDERER_WEBGL); });
  if (!name.includes(make === "Mesa" ? "llvmpipe" : make)) {
    numbers[make] = `is not here: ${name}`;
    await browser.close();
    continue;
  }
  const told = (numbers[make] = {});
  for (const colours of ["light", "dark"]) {
    const page = colours === "light" ? first : await open(browser, file, colours);
    await page.evaluate(() => { self.kept = look.dots(); });
    for (const share of [0, 1]) {
      await apart(page, share);
      const [most, where, body] = await around(page), what = `${colours}, ${share ? "taken apart" : "whole"}`;
      told[what] = [most, where];
      if (body < 2000) wrong(make, what, "shows no device,", where);
      if (most > 0.02) wrong(`${make}, ${what}: ${(100 * most).toFixed(1)} % of the device are black,`, where);
    }
    // A lamp that is dark leaks a little, also backwards.
    const leaks = await page.evaluate((amps) => {
      const s = nihilo.stage(), all = [...s.lamps], lit = (amps) => all.forEach(([key, l]) => s.lamp(l.board, key.split(" ")[1], { ...l, colour: "#30ff50" }, amps));
      lit(amps);
      const [body, dark] = look.dark();
      const numbers = [...s.lamps.values()].every((l) => [...l.hue, l.level].every(Number.isFinite));
      lit(0);
      return { lamps: all.length, black: dark / Math.max(body, 1), numbers };
    }, -1e-7);
    if (!leaks.lamps) wrong(make, colours, "the device has no lamp, so nothing was looked at");
    if (leaks.black > 0.02 || !leaks.numbers) wrong(`${make}, ${colours}: a lamp that leaks backwards makes ${(100 * leaks.black).toFixed(1)} % of the device black`);
    await apart(page, 0);
    const off = await page.evaluate(() => { const now = look.dots(); let sum = 0; for (let i = 0; i < now.length; i++) sum += Math.abs(now[i] - kept[i]); return sum / now.length; });
    told[`${colours}, off`] = off;
    if (off > 0.5) wrong(`${make}, ${colours}: whole again it looks otherwise, by`, off, "steps of 255 on the average");
  }
  const share = (await around(await open(browser, spoilt)))[0];
  told.spoilt = share;
  if (share < 0.1) wrong(`${make}: the walls inside are painted black, and only ${(100 * share).toFixed(1)} % of the device are`);
  await browser.close();
}
console.log(JSON.stringify({ problems, numbers }));
