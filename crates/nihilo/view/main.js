// Puts the page together, and again when the language changes.

/** The pictures of the board stand in the part of the page that needs no script. */
const PICTURES = Object.fromEntries([...document.querySelectorAll("#still img")].map((img) => [img.id, img]));

const SECTIONS = [
  ["overview", overview], ["device", deviceSection], ["does", doesSection], ["signals", signalsSection], ["physics", physicsSection],
  ["attacks", attacksSection], ["cost", costSection], ["test", testSection], ["gaps", gapsSection],
];

/** A mistake in one section must not take the others away. */
function safely(id, make) {
  try {
    return make();
  } catch (e) {
    console.error(id, e);
    return el("section", { id }, el("p", { class: "empty" }, say("page_broken")));
  }
}

function render() {
  pause();
  repaint.clear();
  document.documentElement.lang = LOCALES[lang];
  document.title = `${visible(DATA.device.name)} ${visible(DATA.device.version)}`;
  const links = SECTIONS.map(([id]) => el("a", { href: `#${id}` }, say(`nav_${id}`)));
  const header = el("header", null, el("nav", { "aria-label": words("sections") }, links),
    choice("language", [["en", [el("abbr", { title: "English" }, "EN")]], ["zh", ["\u4e2d\u6587"]]], lang, (l) => ((lang = l), remember(l), render())));
  const main = el("main", null, SECTIONS.map(([id, make]) => safely(id, make)));
  document.getElementById("page").replaceChildren(header, main,
    el("footer", null, say("footer", { version: raw("device.nihilo") })), tip.node);
  moveTo(state.time ?? DATA.runs[state.run]?.seconds);
  if (stage) stage.redraw();
  follow(links);
}

/** Marks the section that is being read. */
let watching = null;
function follow(links) {
  watching?.disconnect();
  const seen = new Set();
  watching = new IntersectionObserver((entries) => {
    for (const e of entries) seen[e.isIntersecting ? "add" : "delete"](e.target.id);
    const now = SECTIONS.findIndex(([id]) => seen.has(id));
    links.forEach((a, i) => (i === now ? a.setAttribute("aria-current", "true") : a.removeAttribute("aria-current")));
    const [link, bar] = [links[now], links[now]?.parentElement];
    if (link) bar.scrollTo({ left: link.offsetLeft - bar.clientWidth / 2 + link.clientWidth / 2 });
  }, { rootMargin: "-20% 0px -70% 0px" });
  for (const [id] of SECTIONS) watching.observe(document.getElementById(id));
}

/** Pages opened from a disk may not be allowed to remember anything. */
function remember(value) {
  try {
    if (value) localStorage.setItem("nihilo-language", value);
    return localStorage.getItem("nihilo-language");
  } catch {
    return null;
  }
}

lang = remember() ?? (navigator.languages ?? [navigator.language]).map((l) => l.slice(0, 2)).find((l) => l in TEXTS) ?? "en";
if (!(lang in TEXTS)) lang = "en";
render();
// After the page has been painted for the first time.
requestAnimationFrame(() => setTimeout(wakeStage));

/** Whatever is drawn has the colours of its time. */
function paintAgain() {
  for (const paint of repaint.values()) paint();
  if (stage) stage.redraw();
}
matchMedia("(prefers-color-scheme: dark)").addEventListener("change", paintAgain);
// Paper is white, and what a graphics card has drawn is gone before a printer asks.
addEventListener("beforeprint", () => {
  document.documentElement.classList.add("print");
  paintAgain();
  if (stage?.gl && stage.painted === 2) stage.canvas.after(stage.copy());
});
addEventListener("afterprint", () => {
  document.documentElement.classList.remove("print");
  document.querySelectorAll(".paper").forEach((e) => e.remove());
  paintAgain();
});
