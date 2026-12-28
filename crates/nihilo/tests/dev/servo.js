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
    // A number of a row, by its name: pulse and target in s, orders, refused, lost.
    const is = (name, value) => page.waitForFunction(([name, value]) => {
      const { real, measured } = self.nihilo.now;
      return measured()?.[real().channels.findIndex((c) => c.name === name)] === value;
    }, [name, value]);
    const hold = sheet.getByRole("button", { name: "Hold to allow commands" }), write = sheet.getByRole("textbox");
    const held = (yes) => page.waitForFunction((yes) => self.nihilo.now.real().held === yes, yes);
    await is("pulse", 0);
    // The number is typed first, and goes with Enter while the mouse holds the button: the text field keeps the keys.
    await write.click();
    await page.keyboard.type("1530");
    await hold.hover();
    await page.mouse.down();
    await held(true);
    await is("pulse", 0);
    await page.keyboard.press("Enter");
    await is("pulse", 1530e-6);
    if (picture) await page.screenshot({ path: picture });
    await page.keyboard.type("1700");
    await page.keyboard.press("Enter");
    await says("takes 1450 to 1550 us, and this is 1700");
    await is("orders", 1);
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
