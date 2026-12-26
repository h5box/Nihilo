#!/usr/bin/env node
// Plays with the page as a visitor does, and says what does not work: play.mjs [PICTURES]
//
// The page is served from out/ on this machine and opened in a browser whose graphics card is made of software. Whoever
// has no Playwright gets an error, not a green run.
import fs from 'node:fs';
import { serve, browse } from './serve.mjs';

const pictures = process.argv[2];
const { url, close } = await serve(), browser = await browse(), faults = [];
const page = await browser.newPage({ viewport: { width: 390, height: 844 }, hasTouch: true });
page.on('console', (m) => { if (m.type() === 'error') faults.push(`console: ${m.text()}`); });
page.on('pageerror', (e) => faults.push(`error: ${e.message}`));
page.on('request', (r) => { if (!/^(blob|data):/.test(r.url()) && !r.url().startsWith(url)) faults.push(`asks another host: ${r.url()}`); });

const begun = Date.now(), since = () => ((Date.now() - begun) / 1000).toFixed(1);
/** Waits until the page says so, and writes down how long that took. */
const until = async (what, test, seconds, ...given) => {
  const from = Date.now();
  try { await page.waitForFunction(test, given[0], { timeout: 1000 * seconds, polling: 20 }); console.log(`ok   ${what} (${((Date.now() - from) / 1000).toFixed(2)} s)`); }
  catch { faults.push(`not within ${seconds} s: ${what}`); console.log(`NOT  ${what}`); }
};
const shot = async (name) => { if (pictures) { fs.mkdirSync(pictures, { recursive: true }); await page.screenshot({ path: `${pictures}/${name}.png` }); } };
const hold = (id, kind) => page.dispatchEvent(id, kind, { button: 0, pointerId: 1, bubbles: true });
const last = (text) => `sentinel.lines.slice(-4).some((l) => l.startsWith('${text}'))`;

await page.goto(`${url}sentinel.html`);
await until('the device shows its picture', () => window.sentinel && sentinel.told.picture > 300, 30);
console.log(`     ${since()} s after the page was asked for`);
await until('the temperature of the room is measured', `${last('T=23.0')}`, 6);
await until('the lamp blinks', () => sentinel.stage.state.lamp > 0.05, 6);
await page.evaluate(() => { sentinel.sound.wake(); });

// What the owner of the page found on 26 December: the word that ends an alarm did not end a beep that one had asked for.
// Before it has ever been hot: the end of an alarm ends a beep as well.
await page.evaluate(() => { document.querySelector('.say').closest('details').open = true; });
await page.tap('[data-say="beep"]');
await until('it beeps when it is told to', () => sentinel.told.tone > 2600 && sentinel.told.tone < 2800, 2);
await page.waitForTimeout(1500);
await page.tap('[data-say="mute"]');
await page.evaluate(() => { window.loud = performance.now(); });
await until('and stops when it is told to', () => { if (sentinel.told.tone) loud = performance.now(); return performance.now() - loud > 2000; }, 5);
await page.evaluate(() => { document.querySelector('.say').closest('details').open = false; scrollTo(0, 0); });

await hold('#blow', 'pointerdown');
await until('hot air: it gets loud', () => sentinel.told.tone > 2600 && sentinel.told.tone < 2800, 9);
await until('the button asks to be pressed', () => document.getElementById('key').classList.contains('show'), 1);
await until('one hears it', () => sentinel.sound.air.state === 'running' && !!sentinel.sound.buzz, 2);
await shot('alarm');
await hold('#blow', 'pointerup');
await page.tap('#key');
await until('one press makes it quiet', `${last('MUTED')}`, 2);
await page.evaluate(() => { window.loud = performance.now(); });
await until('and it stays quiet', () => { if (sentinel.told.tone) loud = performance.now(); return performance.now() - loud > 2000; }, 6);

await page.tap('#pull');
await until('the plug is out: dark and silent', () => sentinel.told.picture === 0 && sentinel.told.tone === 0, 3);
await page.tap('#pull');
await until('the plug is in: it starts again', () => sentinel.told.picture > 300, 5);

for (const place of ['wall', 'fridge']) { await page.tap(`[data-place="${place}"]`); await until(`it goes: ${place}`, (p) => sentinel.stage.state.place === p, 3, place); }
await until('the fridge cools it', () => sentinel.air.t < 12, 25);
await page.tap('[data-colour="sage"]');
await page.tap('#light');
await until('it is night', () => sentinel.stage.state.night > 0.95, 10);
await shot('fridge');

const pace = await page.evaluate(() => sentinel.told.pace);
console.log(`     ${pace.work.toFixed(0)} ms of work for each second of the device, ${pace.behind.toFixed(3)} s behind the clock`);
if (pace.behind > 0.05) faults.push('it does not keep pace with the clock');
if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)) faults.push('wider than the screen');
await browser.close();
close();
for (const f of faults) console.log('FAULT', f);
console.log(faults.length ? 'failed' : 'passed');
process.exit(faults.length ? 1 : 0);
