// What nobody has judged of the boards is on the page in the language of the reader, and nothing is there without a package: judged.mjs PAGE SENTENCES, a list in JSON of
// `{ why, names }` as the stages say them, with the words that stay as they are in every language.
import { createRequire } from "node:module";
const { chromium } = createRequire(import.meta.url)("playwright");
const [, , file, list] = process.argv, all = JSON.parse(list), problems = [];

const browser = await chromium.launch({ args: ["--use-angle=swiftshader", "--enable-unsafe-swiftshader"] });
const told = {};
for (const [lang, title, count] of [["zh-CN", "未评估项", `${all.length + 1} 项未评估`], ["en-US", "Not evaluated", `${all.length + 1} open`]]) {
  const page = await browser.newPage({ viewport: { width: 1000, height: 800 }, locale: lang });
  page.on("pageerror", (e) => problems.push(e.message));
  await page.goto(`file://${file}`);
  await page.waitForFunction(() => self.nihilo?.stage?.()?.frames > 0);
  await page.evaluate(() => nihilo.view.tab.set("checks"));
  const sheet = page.getByRole("tabpanel"), head = sheet.getByRole("heading", { name: title });
  if (await head.count()) problems.push(`${lang}: something stands there without a package`);
  const open = [...all.map(({ why }) => ({ what: [], why })), { what: Array.from({ length: 14 }, (_, i) => `esd +${i}kV on tip1/plug.P1`), why: "no scenario would notice what it does" }];
  const verdict = { scenarios: ["a", "b"], promises: 3, attacks: 136, faults: null, found_by_test: 0.742, open };
  await page.evaluate((judged) => nihilo.judged.set(judged), [{ device: "tip", units: Array.from({ length: 60 }, (_, i) => `tip${i + 1}`), verdict }, { device: "hub", units: ["hub"], verdict: null }]);
  await head.waitFor();
  const board = sheet.locator("details", { hasText: "tip60" }), line = await board.locator("summary").innerText();
  if (![count, "136", "74"].every((x) => line.includes(x))) problems.push(`${lang}: ${line}`);
  const size = await board.locator("summary small").evaluate((x) => parseFloat(getComputedStyle(x).fontSize));
  if (size < 13) problems.push(`${lang}: letters of ${size} px`);
  if (!(await sheet.locator("p", { hasText: "hub" }).first().innerText()).includes("nihilo fab")) problems.push(`${lang}: nothing is said of a board without a package`);
  // A browser tells of a list that has been opened some time after it has opened it, and a busy one much later. What is in it is there at once, and neither another
  // list nor new numbers in that moment shut it again.
  const opens = await board.evaluate(async (board) => {
    const at = {}, stands = (when) => (at[when] = [board.open, board.querySelectorAll("li").length]);
    board.querySelector("summary").click();
    await null;
    stands("at once");
    nihilo.view.open.touch();
    await null;
    stands("beside another");
    nihilo.judged.set((old) => [...old]);
    await new Promise((done) => setTimeout(done, 100));
    const now = [...document.querySelectorAll("details")].find((d) => d.textContent.includes("tip60"));
    return { ...at, drawn: [now !== board, now.open, now.querySelectorAll("li").length] };
  });
  const whole = JSON.stringify([true, open.length]);
  if (![opens["at once"], opens["beside another"], opens.drawn.slice(1)].every((x) => JSON.stringify(x) === whole) || !opens.drawn[0]) problems.push(`${lang}: opened: ${JSON.stringify(opens)}`);
  for (const [does, count] of [[() => board.locator("summary").click(), 0], [() => board.locator("summary").press("Enter"), open.length]]) {
    await does();
    if ((await board.locator("li").count()) !== count) problems.push(`${lang}: ${await board.locator("li").count()} lines, and not ${count}`);
  }
  const lines = await board.locator("li").allInnerTexts();
  if (lines.length !== open.length) problems.push(`${lang}: ${lines.length} of ${open.length}`);
  all.forEach(({ why, names }, i) => {
    const text = lines[i] ?? "", missing = names.filter((name) => !text.includes(name));
    if (missing.length) problems.push(`${lang}: ${missing} is not in ${text}`);
    if (/[{}]|undefined/.test(text)) problems.push(`${lang}: ${text}`);
    if (text === why.replaceAll("`", "")) problems.push(`${lang}: nobody has put this in words: ${why}`);
    // What is left of another language are the names.
    const left = names.reduce((s, name) => s.replaceAll(name, " "), text).replace(/safety|°C/g, " ");
    if (lang === "zh-CN" && /[a-z]{2,}/i.test(left)) problems.push(`${lang}: this is not in the language of the reader: ${text}`);
  });
  if (!(lines.at(-1)?.includes("esd +11kV on tip1/plug.P1") && !lines.at(-1).includes("+12kV") && /2/.test(lines.at(-1).slice(-8)))) problems.push(`${lang}: ${lines.at(-1)}`);
  told[lang] = lines;
  await page.close();
}
await browser.close();
console.log(JSON.stringify({ problems, told }));
