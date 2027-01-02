// The board on a cable is on the page beside the simulated one, and is gone from it when it is gone: cable.js WIRE NIHILO BOARD PICTURE. The port is that of
// relay.py, behind which `nihilo sim --live` plays the board, in the directory BOARD.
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
  // Between the page and `nihilo dev` somebody can pull the cable, and count how often the page says that the button is held.
  let board = null, holds = 0;
  const ends = new Set();
  await page.routeWebSocket(/wire$/, (mine) => {
    const server = mine.connectToServer();
    ends.add(mine).add(server);
    mine.onMessage((said) => { if (String(said).includes('"do":"hold"')) holds++; server.send(said); });
    // What the board has taken leaves no word on the page.
    server.onMessage((said) => { mine.send(said); if (String(said).includes('"told":"real-order"') && JSON.parse(said).taken === true) page.evaluate(() => { self.took = true; }).catch(() => {}); });
  });
  const relay = spawn(process.env.NIHILO_PYTHON ?? "python3", [`${__dirname}/relay.py`, `${there}/build/live/term`, `${there}/late`], { stdio: ["ignore", "pipe", "inherit"] });
  // It says when it has heard that: before, an order might still get through.
  const cable = (how) => new Promise((done) => { relay.stdout.once("data", done), relay.kill(how === "late" ? "SIGUSR1" : "SIGUSR2"); });
  try {
    await page.goto(at);
    await page.waitForFunction(() => self.nihilo?.from() === "wire" && self.nihilo.now.row?.at > 0.2);
    await page.getByRole("tab", { name: "Real board" }).click();
    const sheet = page.getByRole("tabpanel"), says = (text) => sheet.getByText(text).first().waitFor();
    await says("Not connected.");
    await says("cannot be used");
    board = spawn(nihilo, ["sim", "alone", "--live=600"], { cwd: there, stdio: "ignore" });
    await says("It runs the program of this source.");
    // The supply of the simulated one stands at another voltage than that of the board on the table.
    await page.evaluate((at) => new Promise((done) => {
      const wire = new WebSocket(at);
      wire.onopen = () => wire.send(JSON.stringify({ do: "step", seconds: 0.1, set: { "main.volts": 3.3 }, id: 1 }));
      wire.onmessage = ({ data }) => JSON.parse(data).id === 1 && (wire.close(), done());
    }), wire);
    const line = sheet.locator("li", { hasText: "volts VSENSE" });
    await line.getByText(/simulated: 1\.6/).waitFor();
    const text = await line.innerText(), [real, simulated] = [text.match(/([\d.]+)\sV\s*$/), text.match(/simulated: ([\d.]+)/)].map((m) => Number(m?.[1]));
    if (!(real > 1 && Math.abs(real - simulated) < 0.03 * simulated)) throw new Error(`real ${real}, simulated ${simulated}: ${text}`);
    // A finger on the button, and an order by hand. The board says itself what its lamp does.
    const hold = sheet.getByRole("button", { name: "Hold to allow commands" }), write = sheet.getByRole("textbox");
    const orders = async (text) => (await write.evaluate((x, text) => (x.value = text), text), await write.evaluate((x) => { (self.took = false), x.form.requestSubmit(); }));
    const held = (yes) => page.waitForFunction((yes) => self.nihilo.now.real().held === yes, yes);
    const presses = require("./presses.js")(page);
    await orders("1?");
    await says("nobody holds the button");
    // What somebody has typed still stands there when the button is pressed.
    await write.evaluate((x) => (x.value = "1?"));
    await hold.hover();
    await presses();
    if ((await write.inputValue()) !== "1?") throw new Error("the order that somebody had typed is gone as soon as the button is pressed");
    // On a crowded computer a sign may come too late. Only when it has been told that nobody holds the button any more, though the finger is still there, is it pressed and ordered once more.
    const answers = async (text, wanted) => {
      for (;;) {
        const had = await page.evaluate(() => self.nihilo.now.said().length);
        await orders(text);
        const what = await page.waitForFunction(([wanted, had]) => (self.nihilo.now.said().slice(had).endsWith(wanted) ? "said" : !self.nihilo.now.real().held && "stopped"), [wanted, had]);
        if (await what.jsonValue() === "said") return;
        await page.mouse.up();
        await presses();
      }
    };
    // The page says how the button stands, as long as it does: if a sign came too late meanwhile, it is pressed once more.
    const stands = async (button, text) => {
      for (const begin = performance.now(); ; ) {
        await presses(button);
        const what = await page.waitForFunction(([button, text]) => {
          if (self.nihilo.now.real().button !== button) return "over";
          const line = document.querySelector("[data-button]");
          return line.textContent.startsWith(text) && line.checkVisibility() && "said";
        }, [button, text]);
        if (await what.jsonValue() === "said") return;
        if (performance.now() - begin > 240000) throw new Error(`not once in 240 s has "${text}" stood there`);
        await page.mouse.up();
      }
    };
    await page.mouse.up();
    await held(false);
    await stands("held", "Held. The board has answered");
    await answers("1?", "lit\n");
    if (picture) await page.screenshot({ path: picture });
    // The page stands still for longer than a sign may be late, and the finger stays where it is: whoever it belongs to is told that it counts no more.
    await page.evaluate(() => { for (const end = performance.now() + 600; performance.now() < end; ); });
    await says("the button counts as let go");
    await held(false);
    await page.mouse.up();
    await presses();
    await page.mouse.up();
    await held(false);
    // Nothing gets to the board: a finger on the button is not yet a button that is held, and nobody may think so.
    await cable("late");
    // Whoever looks may be too slow for a line that stands there for a second.
    await sheet.locator("[data-button]").evaluate((x) => { self.lines = new Set(); new MutationObserver(() => self.lines.add(x.textContent)).observe(x, { childList: true, characterData: true, subtree: true, attributes: true }); });
    await stands("unanswered", "The board has not answered for a second");
    if (!(await page.evaluate(() => [...self.lines].some((x) => x.startsWith("Waiting for the board to answer"))))) throw new Error("nobody was told that the board is waited for");
    if (await page.evaluate(() => self.nihilo.now.real().held)) throw new Error("held, and the board knows nothing of it");
    await cable("on time");
    await page.mouse.up();
    await held(false);
    await presses();
    await answers("?", "dark\n");
    // Nothing gets to the board for a while. Two look for the signs of the button: the board stops by itself after 0.3 s without one, and the computer lets go of it after 0.25 s without one of the page.
    // Whoever is first has ended it, and the page says which, until the button is pressed once more: a board that stops when it has been let go of already has nothing to add.
    const told = sheet.getByText("The board has stopped by itself");
    const ended = async () => {
      await held(false);
      const by_itself = await page.evaluate(() => self.nihilo.now.real().stopped);
      await (by_itself ? told.waitFor() : says("the button counts as let go"));
      return by_itself;
    };
    const again = async () => {
      const by_itself = await ended();
      await page.mouse.up();
      if (by_itself) await told.waitFor();
      await presses();
      await told.waitFor({ state: "detached" });
    };
    // An order that got there after that has not been taken. If the board needs more than a second to say so, nobody knows, and those are two things on the page as well.
    const unknown = "whether it has taken it nobody knows", untaken = "it says that it has not taken this order", let_go = "nobody holds the button", stopped = "it has stopped by itself";
    const becomes = async (...all) => { const what = await page.waitForFunction((all) => all.find((x) => self.nihilo.now.unsent().includes(x)) ?? (self.took && "taken"), all), is = await what.jsonValue(); return is === "taken" || (await says(is)), is; };
    // A page that stands still hears of both at once, of the order and of the button: whoever looks reads both, and neither takes the place of the other.
    for (let seen = null; seen !== unknown; ) {
      await cable("late");
      await write.evaluate(async (x) => {
        (x.value = "1"), x.form.requestSubmit();
        // For one more sign, which the board does not get: so it is before the computer, if that is not too busy.
        await new Promise((done) => setTimeout(done, 150));
        for (const end = performance.now() + 3000; performance.now() < end; );
      });
      seen = await page.waitForFunction((all) => all.find((x) => self.nihilo.now.unsent().includes(x)), [unknown, let_go, stopped]).then((x) => x.jsonValue());
      await says("the button counts as let go");
      await says(seen);
      await cable("on time");
      await again();
    }
    for (const wanted of [untaken, unknown]) {
      const begin = performance.now();
      for (let seen = null, by_itself = false; seen !== wanted || !by_itself; ) {
        // The page gives its signs all the time, so it is the board that stops, if not every time.
        if (performance.now() - begin > 240000) throw new Error(`not once in 240 s has the board stopped by itself and an order become "${wanted}", but the last time: ${seen}, ${by_itself}`);
        await cable("late");
        await orders("1");
        by_itself = await ended();
        // It may have stopped a moment before the order. Then that has not gone anywhere.
        if (wanted === unknown) await becomes(unknown, let_go, stopped);
        await cable("on time");
        // Or it has been taken: if the computer was too busy for the signs of the page, the board may not have waited for long enough to stop.
        seen = await becomes(untaken, unknown, let_go, stopped);
        if (by_itself && seen === "taken") throw new Error("a board that had stopped by itself has taken an order");
        await again();
      }
    }
    // The connection of the page breaks under the finger and comes back: nothing is pressed until somebody presses it.
    for (const end of ends) await end.close();
    await page.getByText("The connection to").first().waitFor();
    holds = 0;
    await page.getByText("The connection to").first().waitFor({ state: "detached" });
    await sheet.getByRole("button", { name: "Hold to allow commands" }).waitFor();
    await page.waitForTimeout(1000);
    if (holds || (await page.evaluate(() => self.nihilo.now.real().button !== "free"))) throw new Error(`nobody has pressed it again, and it says ${holds} times that it is held`);
    await page.mouse.up();
    await hold.hover();
    await presses();
    // Another window comes before this one.
    await page.evaluate(() => dispatchEvent(new Event("blur")));
    await held(false);
    await page.mouse.up();
    board.kill("SIGKILL");
    await says("Not connected.");
    await page.waitForFunction(() => self.nihilo.now.measured() === null);
    if (problems.length) throw new Error(problems.join("\n"));
  } finally {
    board?.kill("SIGKILL");
    relay.kill("SIGKILL");
    await browser.close();
  }
})().catch((e) => { console.error(e), process.exit(1); });
