// A closed box with a red cylinder in it, seen from all around on two makes of graphics that need no card: nothing red may be seen.
// `node closed.mjs PAGE`: the page of any machine, whose scene is exchanged for the box. What is wrong comes out as JSON.
import { createRequire } from "node:module";
import { readFileSync, writeFileSync } from "node:fs";
const { chromium } = createRequire(import.meta.url)("playwright");

const file = process.argv[2], problems = [], seen = {};
const MAKES = {
  SwiftShader: { args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] },
  Mesa: { args: ["--use-angle=gl-egl"], env: { ...process.env, LIBGL_ALWAYS_SOFTWARE: "1", EGL_PLATFORM: "surfaceless" } },
};

/** The same page with a box of 40 x 40 x 90 mm, and in it a cylinder that leaves `gap` metres on every side. */
function boxed(gap) {
  const page = readFileSync(file, "utf8"), [head, open] = [page.indexOf('id="data">'), 'id="data">'.length], end = page.indexOf("</script>", head);
  const data = JSON.parse(page.slice(head + open, end)), here = { at: [0, 0, 0.05], turn: [1, 0, 0, 0] }, none = { at: [0, 0, 0], turn: [1, 0, 0, 0] };
  const solids = [
    { name: "shell", pose: here, shape: { Box: { half: [0.02, 0.02, 0.045] } }, hard: true, colour: "#808080" },
    { name: "cell", pose: here, shape: { Cylinder: { half: 0.045 - gap, radius: 0.02 - gap } }, hard: true, colour: "#ff0000" },
  ];
  data.scene = { links: [{ name: "stand", parent: null, pose: none, moves: "Not", skins: [], stands: none, solids }], boards: [], models: [], shapes: [] };
  data.report = data.own = null;
  const to = file.replace(/\.html$/, `-boxed-${gap}.html`);
  writeFileSync(to, page.slice(0, head + open) + JSON.stringify(data).replaceAll("</", "<\\/") + page.slice(end));
  return to;
}

for (const [make, how] of Object.entries(MAKES)) {
  const browser = await chromium.launch({ ...how, args: [...how.args, "--ignore-gpu-blocklist"] });
  for (const gap of [0.0015, 0.0001]) {
    const page = await (await browser.newContext({ viewport: { width: 900, height: 700 }, locale: "en-US", reducedMotion: "reduce" })).newPage();
    page.on("pageerror", (e) => problems.push(e.message));
    await page.goto(`file://${boxed(gap)}`);
    // The rules of the page allow no text as a program, and waitForFunction is one.
    for (const end = Date.now() + 60000; !(await page.evaluate(() => !!self.nihilo?.stage())); await page.waitForTimeout(100)) if (Date.now() > end) throw new Error("the page does not show its scene");
    await page.waitForTimeout(500);
    const { name, open, shut } = await page.evaluate(() => {
      const s = nihilo.stage(), { gl, canvas, eye } = s, shut = [];
      const red = () => {
        s.fit(true, performance.now()), s.draw(0, true);
        const px = new Uint8Array(canvas.width * canvas.height * 4);
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        gl.readPixels(0, 0, canvas.width, canvas.height, gl.RGBA, gl.UNSIGNED_BYTE, px);
        let n = 0;
        for (let i = 0; i < px.length; i += 4) if (px[i] > px[i + 1] + 12) n++;
        return n;
      };
      // Whoever walks around casts no shadow anew: the page does not either, and it takes ten times as long as the picture.
      s.unlit();
      for (const tilt of [0.05, 0.5, 1.1]) for (let k = 0; k < 360; k += 6) Object.assign(eye, { tilt, turn: (k * Math.PI) / 180 }), shut.push([red(), k, tilt]);
      // Without the box it is there: the test has eyes.
      s.hide([0], true);
      return { name: gl.getParameter(gl.getExtension("WEBGL_debug_renderer_info").UNMASKED_RENDERER_WEBGL), open: red(), shut: shut.filter(([n]) => n > 0).sort((a, b) => b[0] - a[0]) };
    });
    if (!name.includes(make === "Mesa" ? "llvmpipe" : make)) seen[make] = `is not here: ${name}`;
    else {
      seen[make] = (seen[make] ?? 0) + 1;
      if (open < 1000) problems.push(`${make}: without the box ${open} dots are red`);
      if (shut.length) problems.push(`${make}, ${gap * 1000} mm between them: seen from ${shut.length} of 180 sides, ${shut[0][0]} dots when turned by ${shut[0][1]} degrees, tilt ${shut[0][2]}`);
    }
  }
  await browser.close();
}
console.log(JSON.stringify({ problems, seen }));
