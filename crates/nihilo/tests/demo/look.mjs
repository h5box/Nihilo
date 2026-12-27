// How the page of a device looks on two makes of graphics, neither of which needs a card: SwiftShader and, where it is there, Mesa.
// `node look.mjs PAGE`; what is wrong comes out as JSON. No picture is compared with one of yesterday: a device has no large pieces that
// are quite black, and a lid that was open looks afterwards as it did before.
import { createRequire } from "node:module";
import { readFileSync, writeFileSync } from "node:fs";
const { chromium } = createRequire(import.meta.url)("playwright");

const file = process.argv[2], problems = [], numbers = {};
const wrong = (...words) => problems.push(words.join(" "));
const MAKES = {
  SwiftShader: { args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] },
  Mesa: { args: ["--use-angle=gl-egl"], env: { ...process.env, LIBGL_ALWAYS_SOFTWARE: "1", EGL_PLATFORM: "surfaceless" } },
};

/** The page with its three dimensions, which stand still until they are told to go on. */
async function open(browser, path) {
  const page = await (await browser.newContext({ viewport: { width: 420, height: 700 }, locale: "en-US", colorScheme: "light" })).newPage();
  page.on("pageerror", (e) => wrong(e.message));
  await page.goto(`file://${path}`);
  // The rules of the page allow no text as a program, and waitForFunction is one.
  for (const end = Date.now() + 60000; !(await page.evaluate(() => !!self.demo?.stage)); ) {
    if (Date.now() > end) throw new Error("the page does not show its device");
    await page.waitForTimeout(100);
  }
  await page.evaluate(() => {
    const s = demo.stage, { gl, canvas } = s, step = s.step.bind(s);
    s.step = () => {};
    let clock = 1000;
    self.look = {
      /** So many pictures, a tenth of a second each. */
      go(count) { for (let i = 0; i < count; i++) step((clock += 0.1)); },
      still(state) { Object.assign(s.state, state); s.relight(true); while (s.todo.length) s.lights(64); },
      dots() { const px = new Uint8Array(canvas.width * canvas.height * 4); s.draw(); gl.readPixels(0, 0, canvas.width, canvas.height, gl.RGBA, gl.UNSIGNED_BYTE, px); return px; },
      /** Dots where the device is, and how many of them are no lighter than that. */
      dark(limit) {
        const all = this.dots(), { groups } = s;
        s.groups = groups.map((g) => ({ ...g, count: 0 }));
        const table = this.dots();
        s.groups = groups;
        let [body, dark] = [0, 0];
        for (let i = 0; i < all.length; i += 4) {
          if (all[i] === table[i] && all[i + 1] === table[i + 1] && all[i + 2] === table[i + 2]) continue;
          body++;
          if (Math.max(all[i], all[i + 1], all[i + 2]) <= limit) dark++;
        }
        return [body, dark];
      },
    };
  });
  return page;
}

/** The largest share of black in the device, from eight sides, by day and by night, open and shut. */
const around = (page, lids) => page.evaluate((lids) => {
  const s = demo.stage, seen = [];
  for (const lid of lids) {
    look.still({ lid, lidTo: lid, zoom: 1, zoomTo: 1 });
    for (const night of [0, 1]) for (const tilt of [1.05, 0.45]) for (let k = 0; k < 8; k++) {
      const turn = s.turnHome + (k * Math.PI) / 4;
      Object.assign(s.state, { night, nightTo: night, tilt, tiltTo: tilt, turn, turnTo: turn });
      const [body, dark] = look.dark(0);
      seen.push([dark / Math.max(body, 1), `${lid ? "shut" : "open"} by ${night ? "night" : "day"}, turned by ${45 * k} degrees, tilt ${tilt}`, body]);
    }
  }
  return seen.sort((a, b) => b[0] - a[0]);
}, lids);

// As a driver that does not throw away what it is told to: the test has to see that.
const page = readFileSync(file, "utf8"), good = "if (dot(n, toEye) < -.1) discard;";
if (page.split(good).length !== 2) wrong("the walls that look away are left out in another way now: spoil that one");
const spoilt = file.replace(/\.html$/, "-spoilt.html");
writeFileSync(spoilt, page.replace(/<meta http-equiv="Content-Security[^>]*>/, "").replace(good, "if (dot(n, toEye) < -.1) { gl_FragDepth = 0.; result = vec4(0., 0., 0., 1.); return; }"));

for (const [make, how] of Object.entries(MAKES)) {
  const browser = await chromium.launch({ ...how, args: [...how.args, "--ignore-gpu-blocklist"] });
  const first = await open(browser, file);
  const name = await first.evaluate(() => { const { gl } = demo.stage; return gl.getParameter(gl.getExtension("WEBGL_debug_renderer_info").UNMASKED_RENDERER_WEBGL); });
  if (!name.includes(make === "Mesa" ? "llvmpipe" : make)) {
    numbers[make] = `is not here: ${name}`;
    await browser.close();
    continue;
  }
  const told = (numbers[make] = {});

  const [most, where, body] = (await around(first, [1, 0]))[0];
  told.black = [most, where];
  if (body < 2000) wrong(make, "shows no device,", where);
  if (most > 0.02) wrong(`${make}: ${(100 * most).toFixed(1)} % of the device are black,`, where);
  const bad = (await around(await open(browser, spoilt), [1]))[0][0];
  told.spoilt = bad;
  if (bad < 0.1) wrong(`${make}: the walls inside are painted black, and only ${(100 * bad).toFixed(1)} % of the device are`);

  // A card on which all the light is worked out in one picture, long before the lid is down.
  told.lid = await (await open(browser, file)).evaluate(() => {
    const s = demo.stage, lights = s.lights.bind(s);
    look.go(30);
    look.still({});
    const before = look.dots();
    s.lights = () => lights(400);
    s.lid(false);
    look.go(20);
    s.lid(true);
    look.go(20);
    const after = look.dots();
    let sum = 0;
    for (let i = 0; i < after.length; i++) sum += Math.abs(after[i] - before[i]);
    return { off: sum / after.length, open: s.state.lid };
  });
  if (told.lid.open !== 1 || told.lid.off > 0.5) wrong(`${make}: a lid that was open looks otherwise, by`, told.lid.off, "steps of 255 on the average");

  // Display and chips are black themselves, and little light shows no more of them: a tenth of the device.
  // One that is slow: opened by night, and the lamp of the room goes on before the light inside is known.
  told.slow = await (await open(browser, file)).evaluate(() => {
    const s = demo.stage;
    look.go(30);
    look.still({ night: 1, nightTo: 1 });
    s.lights = () => {};
    s.lid(false);
    look.go(20);
    s.night(false);
    look.go(20);
    const [body, dark] = look.dark(4), waits = s.todo.length > 0;
    delete s.lights;
    while (s.todo.length) s.lights(64);
    look.go(10);
    const [size, rest] = look.dark(4);
    return { waits, dark: dark / body, rest: rest / size };
  });
  if (!told.slow.waits) wrong(make, "has worked out the light already");
  if (told.slow.dark > told.slow.rest + 0.2) wrong(`${make}: before its light is there ${(100 * told.slow.dark).toFixed(1)} % of an open device are black, afterwards ${(100 * told.slow.rest).toFixed(1)} %`);
  await browser.close();
}
console.log(JSON.stringify({ problems, numbers }));
