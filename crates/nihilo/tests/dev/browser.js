// A page that joins the wire in a real browser: from the address itself, from a file, and from another site.
"use strict";
const { chromium } = require("playwright");
const fs = require("fs");
const http = require("http");

const [wire, file] = process.argv.slice(2);
const own = wire.replace(/^ws/, "http").replace(/wire$/, "");

const join = (at) =>
  new Promise((done) => {
    const s = new WebSocket(at);
    s.binaryType = "arraybuffer";
    let hello;
    s.onerror = () => done("refused");
    s.onmessage = (m) => {
      if (m.data instanceof ArrayBuffer) {
        const v = new DataView(m.data);
        done({ clock: hello.clock, kind: v.getUint8(0), count: v.getUint32(4, true), seconds: v.getFloat64(8, true), volts: v.getFloat32(16, true) });
      } else if (!hello) {
        hello = JSON.parse(m.data);
        s.send(JSON.stringify({ do: "rows", of: ["volts hub/VBUS"], every: 0.02 }));
      }
    };
  });

(async () => {
  const browser = await chromium.launch();
  const check = (what, ok, said) => {
    if (!ok) throw new Error(`${what}: ${JSON.stringify(said)}`);
    console.log(what, JSON.stringify(said));
  };
  const works = (r) => r.clock === "wall" && r.kind === 1 && r.count === 1 && Math.abs(r.volts - 5) < 0.3;
  const page = await browser.newPage();
  await page.goto(own);
  let r = await page.evaluate(join, wire);
  check("from its own address", works(r), r);

  fs.writeFileSync(file, "<!DOCTYPE html><p>a file");
  const opened = await browser.newPage();
  await opened.goto(`file://${file}`);
  r = await opened.evaluate(join, wire);
  check("from a file", works(r), r);

  const site = http.createServer((_, a) => a.setHeader("Content-Type", "text/html").end("<p>another site")).listen(0, "127.0.0.1");
  await new Promise((done) => site.once("listening", done));
  const other = await browser.newPage();
  await other.goto(`http://127.0.0.1:${site.address().port}/`);
  r = await other.evaluate(join, wire);
  check("from another site", r === "refused", r);
  site.close();
  await browser.close();
})().catch((e) => {
  console.error(e.message);
  process.exit(1);
});
