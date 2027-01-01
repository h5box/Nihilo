// A person with one mouse and one keyboard moves a servo on the board beside the simulated one: servo.js WIRE NIHILO BOARD PICTURE, as cable.js.
"use strict";
const { chromium } = require("playwright");
const { spawn } = require("child_process");

const [, , wire, nihilo, there, picture] = process.argv;
const at = wire.replace(/^ws/, "http").replace(/wire$/, "");

(async () => {
  const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await browser.newPage({ viewport: { width: 1280, height: 860 }, deviceScaleFactor: picture ? 2 : 1 }), problems = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.setDefaultTimeout(240000);
  const board = spawn(nihilo, ["sim", "alone", "--live=600"], { cwd: there, stdio: "ignore" });
  try {
    await page.goto(at);
    await page.waitForFunction(() => self.nihilo?.from() === "wire" && self.nihilo.now.row?.at > 0.2);
    await page.getByRole("tab", { name: "Real board" }).click();
    const sheet = page.getByRole("tabpanel"), says = (text) => sheet.getByText(text).first().waitFor();
    await says("It runs the program of this source.");
    await says("Accepts 1450 to 1550 us.");
    await sheet.getByRole("textbox", { name: "Type a command" }).waitFor();
    // A number of a row, by its name: pulse and target in s, orders, refused, lost.
    const of = (name) => page.evaluate((name) => self.nihilo.now.measured()?.[self.nihilo.now.real().channels.findIndex((c) => c.name === name)], name);
    const is = (name, value, timeout) => page.waitForFunction(([name, value]) => {
      const { real, measured } = self.nihilo.now;
      return measured()?.[real().channels.findIndex((c) => c.name === name)] === value;
    }, [name, value], { timeout });
    const hold = sheet.getByRole("button", { name: "Hold to allow commands" }), write = sheet.getByRole("spinbutton", { name: "pulse" });
    const held = (yes) => page.waitForFunction((yes) => self.nihilo.now.real().held === yes, yes);
    await is("pulse", 0);
    // Where a page stands still for longer than the grip lasts, the hand counts as gone and what is ordered is refused: a person sees that,
    // lets go, presses again and orders again.
    const orders = async (text, done) => {
      for (let left = 20; ; left--) {
        await page.keyboard.press("Control+A");
        await page.keyboard.type(text);
        await page.keyboard.press("Enter");
        try { return await done(5000); } catch (e) { if (!left) throw e; }
        await page.mouse.up();
        await held(false);
        await page.mouse.down();
        await held(true);
      }
    };
    // The number is typed first, and goes with Enter while the mouse holds the button: the text field keeps the keys.
    await write.click();
    await page.keyboard.type("1530");
    await hold.hover();
    await page.mouse.down();
    await held(true);
    await is("pulse", 0);
    await orders("1530", (timeout) => is("pulse", 1530e-6, timeout));
    const taken = await of("orders");
    if (picture) await page.screenshot({ path: picture });
    await orders("1700", (timeout) => sheet.getByText("takes 1450 to 1550 us for `pulse`, and this is 1700").first().waitFor({ timeout }));
    if (await of("orders") !== taken) throw new Error("the board has got a number that it does not take");
    await is("refused", 0);
    await page.mouse.up();
    await held(false);
    await is("pulse", 0);
    await is("target", 0);
    if (problems.length) throw new Error(problems.join("\n"));
  } finally {
    board.kill("SIGKILL");
    await browser.close();
  }
})().catch((e) => { console.error(e), process.exit(1); });
