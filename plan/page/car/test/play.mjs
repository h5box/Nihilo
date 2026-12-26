#!/usr/bin/env node
// Plays with the page as a visitor does, and says what does not work: play.mjs [PICTURES]
//
// The page is served from out/ on this machine and opened in a browser whose graphics card is made of software. Whoever has no
// Playwright gets an error, not a green run. With a folder for PICTURES it takes one of each kind at each size; that takes minutes.
import fs from 'node:fs';
import { serve, browse } from './serve.mjs';

const pictures = process.argv[2], { url, close } = await serve(), browser = await browse(), faults = [];
if (pictures) fs.mkdirSync(pictures, { recursive: true });

async function open(width, height, colorScheme = 'light') {
  const page = await browser.newPage({ viewport: { width, height }, colorScheme, hasTouch: width < 800, deviceScaleFactor: width < 800 && pictures ? 2 : 1 });
  page.on('console', (m) => { if (m.type() === 'error') faults.push(`console: ${m.text()}`); });
  page.on('pageerror', (e) => faults.push(`error: ${e.message}`));
  page.on('request', (r) => { if (!/^(blob|data):/.test(r.url()) && !r.url().startsWith(url)) faults.push(`asks another host: ${r.url()}`); });
  const begun = Date.now();
  await page.goto(`${url}car.html`);
  await page.waitForFunction(() => window.toy && document.getElementById('desk').classList.contains('there'), null, { timeout: 60000 });
  page.there = (Date.now() - begun) / 1000;
  return page;
}
const until = async (page, what, test, seconds, given) => {
  const from = Date.now();
  try { await page.waitForFunction(test, given, { timeout: 1000 * seconds, polling: 50 }); console.log(`ok   ${what} (${((Date.now() - from) / 1000).toFixed(1)} s)`); }
  catch { faults.push(`not within ${seconds} s: ${what}`); console.log(`NOT  ${what}`); }
};
const ends = (page, what, word) => until(page, what, (w) => toy.state.said.length && toy.state.said.at(-1).startsWith(w), 90, word);
const same = (what, is, should) => { if (is === should) console.log(`ok   ${what}`); else { faults.push(`${what}: ${is}`); console.log(`NOT  ${what}: ${is}`); } };

const page = await open(390, 844);
console.log(`     the car is on the screen ${page.there.toFixed(1)} s after the page was asked for`);
await until(page, 'it is awake and says so', () => toy.state.said.includes('ready') && toy.world.at.awake, 5);
const below = await page.evaluate(() => document.getElementById('pad').getBoundingClientRect().bottom - innerHeight);
if (below > 0) faults.push(`the keys end ${below} px below the screen of a phone`);

await page.tap('[data-run="square"]');
await until(page, 'one hears it', () => toy.sound.air?.state === 'running', 5);
await ends(page, 'the square has been walked', 'done 8');
const home = await page.evaluate(() => { const { x, y, yaw } = toy.world.at; return [1000 * Math.hypot(x, y), (Math.abs(yaw - 2 * Math.PI) * 180) / Math.PI]; });
console.log(`     back where it began, but for ${home[0].toFixed(1)} mm and ${home[1].toFixed(1)} degrees`);
if (home[0] > 25 || home[1] > 6) faults.push(`the square does not close: ${home}`);
same('it says that it is done', await page.textContent('#says'), '走完了');

for (const key of ['up', 'left', 'clear']) await page.tap(`[data-key="${key}"]`);
await until(page, 'a finger on the keys: two more steps, and none', () => /^\+F 9\|\+L 10\|cleared$/.test(toy.state.said.slice(-3).join('|')) && !document.getElementById('steps').children.length, 10);
await page.tap('[data-run="star"]');
await ends(page, 'it goes to the star', 'done');
same('and finds it', await page.textContent('#says'), '找到星星了');
await page.tap('[data-run="edge"]');
await ends(page, 'it stops at the edge of the desk', 'stop');
same('and says why', await page.textContent('#says'), '到桌边了，停下');
await page.tap('#lift');
await until(page, 'it hangs in the hand', () => toy.world.at.lifted && toy.hand.lift > 30, 10);
await page.tap('[data-key="go"]');
await ends(page, 'in the hand it does not walk', 'stop 0: not on the table');
await page.tap('#lift');
await until(page, 'it stands again', () => !toy.world.at.lifted, 10);

const pace = await page.evaluate(() => new Promise((done) => { const { world } = toy, from = [performance.now(), world.now]; setTimeout(() => done([performance.now() - from[0], world.now - from[1]]), 3000); }));
console.log(`     in ${(pace[0] / 1000).toFixed(2)} s of the clock ${(pace[1] / 1000).toFixed(2)} s of the car have gone by`);
if (Math.abs(pace[0] - pace[1]) > 700) faults.push('the car does not keep pace with the clock');
if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)) faults.push('wider than the screen');
await page.close();

if (pictures) for (const [width, height] of [[390, 844], [720, 1000], [1440, 900]]) for (const look of ['light', 'dark']) {
  const p = await open(width, height, look), shot = async (name) => { await p.screenshot({ path: `${pictures}/${name}-${width}-${look}.png` }); };
  await p.waitForTimeout(3000);
  await shot('stands');
  await p.click('[data-run="star"]');
  await until(p, `${width} ${look}: it walks`, () => toy.state.step >= 1, 60);
  await p.waitForTimeout(500);
  await shot('walks');
  // What it says stays; its light lasts three seconds, and a slow machine takes longer for a picture.
  await until(p, `${width} ${look}: it is there`, () => toy.state.said.at(-1).startsWith('done') && document.getElementById('says').textContent === '找到星星了', 60);
  await p.waitForTimeout(300);
  await shot('star');
  await p.click('[data-run="edge"]');
  await until(p, `${width} ${look}: at the edge`, () => toy.state.said.at(-1).startsWith('stop'), 90);
  await p.waitForTimeout(700);
  await shot('edge');
  await p.evaluate(() => toy.closer());
  await p.waitForTimeout(2200);
  await p.evaluate(() => toy.key('clear', true)); await p.waitForTimeout(200); await p.evaluate(() => toy.key('clear', false));
  await p.waitForTimeout(400);
  await p.evaluate(() => toy.key('up', true));
  await p.waitForTimeout(160);
  await shot('keys');
  await p.evaluate(() => toy.key('up', false));
  await p.close();
}
await browser.close();
close();
for (const f of faults) console.log('FAULT', f);
console.log(faults.length ? 'failed' : 'passed');
process.exit(faults.length ? 1 : 0);
