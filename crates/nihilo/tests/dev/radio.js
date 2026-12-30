// A board that is reached through a network is looked at on the page, and there is no button: radio.js WIRE PICTURE.
"use strict";
const { chromium } = require("playwright");

const [, , wire, picture] = process.argv;

(async () => {
  const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
  const page = await browser.newPage({ viewport: { width: 1280, height: 860 }, deviceScaleFactor: picture ? 2 : 1 }), problems = [];
  page.on("pageerror", (e) => problems.push(e.message));
  page.on("console", (m) => m.type() === "error" && problems.push(m.text()));
  page.setDefaultTimeout(240000);
  try {
    await page.goto(wire.replace(/^ws/, "http").replace(/wire$/, ""));
    await page.waitForFunction(() => self.nihilo?.from() === "wire");
    await page.getByRole("tab", { name: "Real board" }).click();
    const sheet = page.getByRole("tabpanel");
    await sheet.getByText("It runs the program of this source.").waitFor();
    await sheet.getByText("you can watch the board, but not send it commands").waitFor();
    await sheet.locator("li", { hasText: "volts VSENSE" }).getByText(/1\.[12]\d*\sV/).first().waitFor();
    if (await sheet.getByRole("button", { name: "Hold to allow commands" }).count()) throw new Error("there is a button that does nothing");
    if (picture) await page.screenshot({ path: picture });
    if (problems.length) throw new Error(problems.join("\n"));
  } finally {
    await browser.close();
  }
})().catch((e) => { console.error(e), process.exit(1); });
