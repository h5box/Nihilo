// The page around the device. Every control follows from what src/demo.rs has found in the source.

const { setup: SETUP, model: MODEL } = DATA;
/** Languages of the page, and that in which the source has a table of its words. What the page says itself it says in English there,
 *  if it does not speak that language. */
const SPOKEN = SETUP.words, SPEAKS = [...new Set(["en", "zh", ...(SPOKEN ? [SPOKEN.lang] : [])])];
if (SPOKEN && !TEXTS[SPOKEN.lang]) (TEXTS[SPOKEN.lang] = TEXTS.en), (LOCALES[SPOKEN.lang] = SPOKEN.lang);
lang = (navigator.languages ?? [navigator.language]).map((l) => SPEAKS.find((s) => l.toLowerCase().startsWith(s.toLowerCase())) ?? SPEAKS.find((s) => s === l.slice(0, 2))).find(Boolean) ?? "en";
/** A sentence of the source in the language of the page; null where nobody has translated it. */
const ours = (text) => (lang === "en" ? text : lang === SPOKEN?.lang ? SPOKEN.table[text] ?? null : null);
/** Seconds after which a source of USB-C has looked for the device and switches its 5 V on. */
const PLUG_MS = 260;

/** What a language calls itself. */
const OWN_NAMES = (l) => new Intl.DisplayNames([l], { type: "language" }).of(l);
const page = document.getElementById("page");
const sound = new Sound();
const values = SETUP.knobs.map((k) => k.now), byNumber = new Map(SETUP.knobs.map((k, i) => [k.number, i]));
const lines = new Map(SETUP.terminals.map((t) => [t.part, []])), faults = [];
let stage = null, noStage = false, left = null, strayed = null, differs = false, air = 25, send = null, waiting = [], pace = null, slow = null, broken = null, playing = null, muted = false, lit = !matchMedia("(prefers-color-scheme: dark)").matches, shut = true, begun = false;
const early = [], show = {};
/** For tests: what the page has been told. */
const told = (self.demo = { SETUP, values, lines, faults, pictures: new Map(), tones: [], lamps: [], pace: null, slow: null });

const ask = (message) => (send ? send(message) : waiting.push(message));
const title = (name) => name.replace(/([a-z0-9])([A-Z])/g, "$1 $2").replace(/[-_]/g, " ").replace(/^./, (c) => c.toUpperCase());
const path = (part) => SETUP.parts[part]?.[0] ?? "";
/** What people call it. */
const called = (part) => ours(path(part)) ?? path(part);
const nameOf = (k) => {
  const name = TEXTS[lang].names[k.name] ?? (lang === "en" ? null : ours(k.brief)) ?? k.name.replace(/[_-]/g, " ").replace(/^./, (c) => c.toUpperCase());
  const alike = SETUP.knobs.filter((o) => o.name === k.name && o.main === k.main).length > 1;
  return alike || k.how === "press" ? `${name} ${called(k.part)}` : name;
};
/** What a package says about it, in its own words, where the name does not say it all. */
const briefOf = (k) => (k.main && k.name in TEXTS.zh.names && ["temperature", "humidity"].includes(k.name) ? null : ours(k.brief) && nameOf(k) !== ours(k.brief) ? el("small", {}, ours(k.brief)) : null);
/** The name of a part, where another one is handled like it. */
const which = (k) => (SETUP.knobs.filter((o) => o.how === k.how && o.main).length > 1 ? el("small", {}, called(k.part)) : null);
const valueOf = (k, v) => {
  if (k.how !== "slide") return v ? words("yes") : words("no");
  if (k.unit === "%") return `${plain(v * k.scale, { maximumFractionDigits: 1 })} %`;
  if (k.unit === "\u00b0C" || k.unit === "C") return `${plain(v, { maximumFractionDigits: 1 })} \u00b0C`;
  return k.unit ? si(v, k.unit) : plain(v, { maximumSignificantDigits: 4 });
};

// ------------------------------------------------------------------ the hands

/** The world does something to the device. `quiet`: the device has been told already. */
function set(i, value, quiet) {
  const k = SETUP.knobs[i], was = values[i];
  values[i] = value;
  if (k.how === "press") { stage?.press(stage.keys.indexOf(k), value > 0.5); if (value > 0.5 !== was > 0.5) sound.key(value > 0.5); }
  if (k.how === "plug") {
    const p = stage?.plugs.findIndex((p) => p.knob === k) ?? -1;
    if (p >= 0) stage.plugged(p, value > 0.5);
    if (value > 0.5 !== was > 0.5) sound.plug(value > 0.5);
  }
  // A hundredth of the slider is no other case.
  const more = 0.01 * (k.high - k.low);
  if (value < k.tried[0] - more || value > k.tried[1] + more) (told.strayed = strayed = { i, value }), show.left?.();
  show[i]?.();
  // The plug has to get there first.
  const tell = () => values[i] === value && ask({ do: "set", number: k.number, value });
  if (!quiet) k.how === "plug" && value > was ? setTimeout(tell, PLUG_MS) : tell();
}

/** Held down with a finger, the mouse or a key; at least so many milliseconds even after a short touch. */
function held(node, i, least = 90) {
  let since = 0, timer = 0, on = false;
  const begin = () => { clearTimeout(timer); if (on) return; on = true; since = performance.now(); sound.wake(); set(i, 1); try { navigator.vibrate?.(12); } catch { /* not in this frame */ } };
  const end = () => { if (!on) return; clearTimeout(timer); timer = setTimeout(() => { on = false; set(i, 0); }, Math.max(0, least - (performance.now() - since))); };
  const on_ = (kind, f) => node.addEventListener(kind, f);
  on_("pointerdown", (e) => { if (e.button) return; try { node.setPointerCapture(e.pointerId); } catch { /* a finger that is no more */ } begin(); });
  for (const kind of ["pointerup", "pointercancel", "lostpointercapture", "blur"]) on_(kind, end);
  on_("keydown", (e) => { if (e.key === " " || e.key === "Enter") e.preventDefault(), e.repeat || begin(); });
  on_("keyup", (e) => { if (e.key === " " || e.key === "Enter") end(); });
  on_("contextmenu", (e) => e.preventDefault());
  return node;
}

/** A slider over what is far apart goes by the square of its way, or nobody could set what is near its lower end. */
const bent = (k) => k.low >= 0 && k.high > 40 * Math.max(k.now, k.high / 1000);
const toSlider = (k, v) => { const u = (v - k.low) / (k.high - k.low); return bent(k) ? Math.cbrt(u) : u; };
const fromSlider = (k, u) => {
  const v = k.low + (k.high - k.low) * (bent(k) ? u ** 3 : u), step = 10 ** Math.floor(Math.log10(Math.max(bent(k) ? Math.abs(v) : k.high - k.low, 1e-30) / 100));
  return clamp(Math.round(v / step) * step, k.low, k.high);
};

function control(i) {
  const k = SETUP.knobs[i], also = (f) => (show[i] = f, f(), f);
  if (k.how === "press") {
    const b = held(el("button", { type: "button", title: k.brief }, words("press"), which(k) ?? ""), i);
    also(() => b.classList.toggle("busy", values[i] > 0.5));
    return b;
  }
  if (k.how === "plug" && k.main) {
    const b = el("button", { type: "button", title: k.brief, on: { click: () => (sound.wake(), set(i, values[i] > 0.5 ? 0 : 1)) } });
    also(() => { b.replaceChildren(words(values[i] > 0.5 ? "out" : "in"), which(k) ?? ""); b.setAttribute("aria-pressed", values[i] > 0.5); });
    return b;
  }
  const id = `knob-${i}`;
  if (k.how !== "slide") {
    const box = el("input", { type: "checkbox", id, on: { change: () => (sound.wake(), sound.rocker(), set(i, box.checked ? 1 : 0)) } });
    also(() => (box.checked = values[i] > 0.5));
    return el("div", { class: "knob tick" }, box, el("label", { for: id }, nameOf(k), briefOf(k)));
  }
  const out = el("output", { for: id }), slider = el("input", { type: "range", id, min: 0, max: 1, step: "any", on: { input: () => set(i, fromSlider(k, +slider.value)) } });
  also(() => { out.textContent = valueOf(k, values[i]); if (document.activeElement !== slider || playing) slider.value = toSlider(k, values[i]); });
  return el("div", { class: "knob" }, el("label", { for: id }, nameOf(k), out), slider, briefOf(k));
}

// ---------------------------------------------------------------- what it says

function hear(m) {
  if (!stage && !noStage && ["picture", "lamp", "tone"].includes(m.is)) return early.push(m); // nothing yet to show it in
  if (m.is === "picture") told.pictures.set(m.part, m), stage?.picture(m);
  else if (m.is === "lamp") (told.lamps[m.lamp] = m.amps), stage?.lamp(m.lamp, m.amps);
  else if (m.is === "tone") { told.tones[m.sounder] = m.hertz; if (!noStage) stage.tone(m.sounder, m.hertz); sound.tone(m.hertz, m.duty); }
  else if (m.is === "line") { const all = lines.get(m.part); if (!all) return; all.push(m.line); if (all.length > 200) all.shift(); show[`t${m.part}`]?.(); }
  else if (m.is === "fault") { const text = `${path(m.part)}: ${m.text}`; if (!faults.includes(text)) faults.push(text), faults.length > 6 && faults.shift(), show.faults?.(); }
  else if (m.is === "left") (told.left = left = m), show.left?.();
  else if (m.is === "pace") { told.pace = pace = m; if (m.pace > 0.99) told.slow = slow = null; show.pace?.(); }
  else if (m.is === "slow") (told.slow = slow = m), show.pace?.();
  else if (m.is === "broken") { console.error(m.why); broken = m.why; told.broken = m.why; sound.tone(0); show.broken?.(); }
}

/** What makes it slow, as far as somebody has looked. */
function reason() {
  if (!slow) return "";
  const [{ part, share }] = slow.most, about = (p) => ({ share: Math.round(share * 100), part: path(p), what: SETUP.parts[p]?.[1] ?? "" });
  return " " + words(part >= 0 ? "pace_part" : slow.driver >= 0 ? "pace_circuit" : "pace_whole", about(part >= 0 ? part : slow.driver));
}

// ----------------------------------------------------------------- the stories

/** Whether what one sees now has been held against the whole circuit; if not, why. */
function unchecked() {
  if (!SETUP.tried) return words("left_never");
  if (differs) return words("left_story");
  const [coldest, warmest] = SETUP.weather;
  if (air < coldest - 1 || air > warmest + 1) return words("left_air", { number: air, low: coldest, high: warmest });
  if (!left && strayed) {
    const k = SETUP.knobs[strayed.i], [low, high] = k.tried.map((v) => valueOf(k, v)), about = { what: nameOf(k), number: valueOf(k, strayed.value), low, high };
    return words(low === high ? "left_knob_one" : "left_knob", about);
  }
  if (!left) return "";
  const n = SETUP.tried.find((n) => n.net === left.net), unit = left.taken ? "A" : "V";
  return words(left.taken ? "left_amps" : "left_volts", { net: n.name, number: si(left.number, unit), low: si(n.low, unit), high: si(left.taken ? n.amps ?? 0 : n.high, unit) });
}

/** Plays what a scenario of the source does, by the clock. */
function play(story) {
  stop();
  again(story.ambient);
  const timers = [], later = (at, f) => timers.push(setTimeout(f, at * 1000));
  playing = { story, timers };
  differs = story.differs;
  show.left?.();
  for (const deed of story.steps) later(deed.at, () => {
    ask({ do: "deed", act: deed.act });
    if (deed.air !== null) (air = deed.air), show.left?.();
    if (!deed.knob) return;
    const [number, value, over] = deed.knob, i = byNumber.get(number);
    if (i === undefined) return;
    const was = values[i];
    if (deed.press) set(i, value, true), later(over, () => set(i, was, true));
    else if (over > 0.05) for (let s = 0; s <= 1; s += 0.05 / over) later(s * over, () => set(i, mix(was, value, Math.min(s + 0.05 / over, 1)), true));
    else set(i, value, true);
  });
  later(story.seconds, stop);
  show.stories?.();
}
function stop() {
  playing?.timers.forEach(clearTimeout);
  playing = null;
  show.stories?.();
  show.left?.();
}
/** As it comes out of its box. */
function again(ambient = 25) {
  differs = false;
  air = ambient;
  faults.length = 0;
  told.left = left = null;
  told.strayed = strayed = null;
  for (const all of lines.values()) all.length = 0;
  SETUP.knobs.forEach((k, i) => set(i, k.now, true));
  SETUP.lamps.forEach((_, i) => stage?.lamp(i, 0));
  sound.tone(0);
  ask({ do: "wake", ambient });
  for (const f of Object.values(show)) f();
}

// -------------------------------------------------------------------- the page

const canvas = el("canvas", { tabindex: 0 }), room = el("section", { class: "room" }), panel = el("section", { class: "panel" });
const spots = { keys: [], plugs: [] };
const inset = () => (stage.inset = room.clientWidth < 700 ? { left: 0, right: 0, top: 84, bottom: 40 } : { left: 0, right: 0, top: 60, bottom: 20 });

function tools() {
  const flip = (is, a, b, f) => { const node = el("button", { type: "button", on: { click: () => (sound.wake(), f(), name()) } }), name = () => (node.textContent = words(is() ? a : b)); name(); return node; };
  return el("div", { class: "tools" },
    stage?.cased && flip(() => shut, "open", "shut", () => { shut = !shut; stage.lid(shut); sound.rocker(); }),
    stage && flip(() => lit, "night", "day", () => { lit = !lit; stage.night(!lit); room.classList.toggle("night", !lit); sound.rocker(); }),
    SETUP.sounders.length > 0 && flip(() => !muted, "mute", "loud", () => { muted = !muted; sound.mute(muted); }),
    el("button", { type: "button", on: { click: () => (stop(), again()) } }, words("again")));
}

function write() {
  document.documentElement.lang = LOCALES[lang];
  for (const key of Object.keys(show)) delete show[key];
  canvas.setAttribute("aria-label", words("canvas", { name: title(SETUP.name) }));
  // Buttons of the page lie where those of the device are, so that fingers, keys and screen readers find them.
  const on = (kind, all, more) => (spots[kind] = (all ?? []).map((k) => { const i = SETUP.knobs.indexOf(k.knob ?? k); return more(el("button", { type: "button", class: `spot ${kind === "keys" ? "once" : "plug"}`, "aria-label": `${nameOf(SETUP.knobs[i])}` }), i); }));
  on("keys", stage?.keys, (node, i) => { node.addEventListener("pointerdown", () => node.classList.remove("once")); return held(node, i); });
  on("plugs", stage?.plugs, (node, i) => (node.addEventListener("click", () => (sound.wake(), set(i, values[i] > 0.5 ? 0 : 1))), node));
  const storyName = (s) => ours(s.name) ?? s.name.replace(/-/g, " ");
  const running = el("p", { class: "running", hidden: true });
  put(room, canvas, spots.keys, spots.plugs, el("header", {}, el("h1", {}, ours(SETUP.name) ?? title(SETUP.name)), ours(SETUP.brief) && el("p", {}, ours(SETUP.brief))), running, tools());
  const doubt = el("p", { class: "doubt", hidden: true }, words("left_short")), why = el("div", { class: "faults unsure", role: "status", hidden: true });
  room.append(doubt);
  show.left = () => { const text = unchecked(); doubt.hidden = why.hidden = !text; doubt.textContent = words(SETUP.tried && differs ? "left_differs" : "left_short"); put(why, el("p", {}, text), (left || strayed) && el("p", { class: "hint" }, words("left_help"))); };

  const all = SETUP.knobs.map((k, i) => i), main = all.filter((i) => SETUP.knobs[i].main), rest = all.filter((i) => !SETUP.knobs[i].main);
  const isDo = (i) => ["press", "plug"].includes(SETUP.knobs[i].how), section = (key, ...inner) => el("div", {}, el("h2", {}, words(key)), inner);
  const trouble = el("div", { class: "faults", role: "status", hidden: true }), wrong = el("p", { class: "broken", role: "alert", hidden: true }), speed = el("p", { class: "pace" });
  show.faults = () => { trouble.hidden = !faults.length; put(trouble, el("h2", {}, words("faults")), faults.map((f) => el("p", {}, f))); };
  show.broken = () => { wrong.hidden = !broken; wrong.textContent = broken ? words("broken", { why: broken }) : ""; };
  show.pace = () => {
    // One second may be anything; two in a row are slow.
    const late = pace && pace.pace < 0.97 && pace.busy > 0.8;
    speed.classList.toggle("slow", !!(late || slow));
    speed.textContent = !pace ? words("wake") : late || slow ? words("pace_slow", { pace: Math.min(Math.round(pace.pace * 100), 99) }) + reason() : words("pace_even");
  };
  const texts = SETUP.terminals.map((t) => {
    const pre = el("pre", { tabindex: 0, "aria-label": words("terminal") }), field = el("input", { type: "text", "aria-label": words("type"), placeholder: words("type"), autocapitalize: "off", autocomplete: "off", spellcheck: "false" });
    const say = (text) => (sound.wake(), ask({ do: "say", part: t.part, text }));
    let due = false;
    const fresh = () => { due = false; const all = lines.get(t.part); pre.textContent = all.length ? all.map(visible).join("\n") : words("quiet"); pre.scrollTop = 1e6; };
    show[`t${t.part}`] = () => { if (!due) (due = true), requestAnimationFrame(fresh); };
    const form = t.words.length > 0 && [el("div", { class: "chips" }, t.words.map((w) => el("button", { type: "button", on: { click: () => say(w) } }, visible(w.trim()) || JSON.stringify(w)))),
      el("form", { class: "row", on: { submit: (e) => (e.preventDefault(), say(`${field.value}\n`), (field.value = "")) } }, field, el("button", { type: "submit" }, words("send")))];
    return section("terminal", SETUP.terminals.length > 1 && el("p", { class: "hint" }, called(t.part)), pre, form && el("div", { style: { "margin-top": "8px" } }, form));
  });
  const chips = SETUP.stories.map((s) => el("button", { type: "button", title: `${s.seconds} s`, on: { click: () => (sound.wake(), playing?.story === s ? stop() : play(s)) } }, storyName(s)));
  show.stories = () => { chips.forEach((c, i) => c.classList.toggle("busy", playing?.story === SETUP.stories[i])); running.hidden = !playing; running.textContent = playing ? words("story", { name: storyName(playing.story) }) : ""; };
  // What belongs to one part stands together.
  const parts = [...new Set(rest.map((i) => SETUP.knobs[i].part))];
  put(panel, wrong, why,
    noStage && el("p", { class: "hint" }, words("no_webgl")),
    main.some(isDo) && section("device", el("div", { class: "do" }, main.filter(isDo).map(control))),
    main.some((i) => !isDo(i)) && section("world", main.filter((i) => !isDo(i)).map(control)),
    trouble, texts,
    chips.length > 0 && section("stories", el("p", { class: "hint" }, words("stories_note")), el("div", { class: "chips" }, chips)),
    rest.length > 0 && el("details", {}, el("summary", {}, words("more")), el("p", { class: "hint" }, words("more_note")), parts.map((p) => [el("h3", {}, called(p)), rest.filter((i) => SETUP.knobs[i].part === p).map(control)])),
    speed, el("p", { class: "note" }, words("note")),
    el("button", { type: "button", class: "link", on: { click: () => { lang = SPEAKS[(SPEAKS.indexOf(lang) + 1) % SPEAKS.length]; write(); } } }, OWN_NAMES(SPEAKS[(SPEAKS.indexOf(lang) + 1) % SPEAKS.length])));
  for (const f of Object.values(show)) f();
  stage?.wake();
}

/** Buttons follow what they stand for. */
function follow({ keys, plugs }) {
  const lay = (node, [x, y], width, height) => {
    const [w, h] = [Math.max(48, width), Math.max(48, height)];
    node.style.width = `${w}px`;
    node.style.height = `${h}px`;
    node.style.transform = `translate(${x - w / 2}px, ${y - h / 2}px)`;
  };
  keys.forEach((at, i) => { const mm = 1.35 * Math.max(...stage.keys[i].place.size); spots.keys[i] && lay(spots.keys[i], at, mm * at[2], mm * at[2]); });
  plugs.forEach((at, i) => { spots.plugs[i] && lay(spots.plugs[i], at, at[3] * at[2], at[3] * at[2]); });
}

// ------------------------------------------------------------------- beginning

/** The simulator in a worker: it goes on while the page draws. */
const inWorker = (code, wasm) => new Promise((done, not) => {
  const worker = new Worker(URL.createObjectURL(new Blob([code], { type: "text/javascript" })));
  let ready = false;
  worker.onerror = (e) => (ready ? hear({ is: "broken", why: e.message }) : not(new Error(e.message)));
  worker.onmessage = ({ data }) => {
    if (data.is === "ready") (ready = true), done((message) => worker.postMessage(message));
    else if (data.is === "broken" && !ready) not(new Error(data.why));
    else hear(data);
  };
  worker.postMessage({ do: "start", wasm, setup: SETUP });
});
/** Where a page gets no worker, as some do that are opened from a file: the same simulator between two pictures. */
const onPage = async (code, wasm) => {
  const url = URL.createObjectURL(new Blob([`${code}\nself.Simulator = Simulator;`], { type: "text/javascript" }));
  await new Promise((done, not) => document.head.append(Object.assign(document.createElement("script"), { src: url, onload: done, onerror: () => not(new Error("no script")) })));
  const own = new self.Simulator(await WebAssembly.compile(wasm), SETUP, hear);
  let runs = true, since = performance.now(), from = own.now();
  setInterval(() => {
    if (!runs || broken) return;
    try { own.keep(performance.now() / 1000); } catch (e) { return hear({ is: "broken", why: e.message }); }
    const now = performance.now();
    if (now - since > 1000) hear({ is: "pace", at: own.now(), pace: (own.now() - from) / ((now - since) / 1000), busy: own.worked / (now - since), behind: 0 }), ([since, from, own.worked] = [now, own.now(), 0]);
  }, 8);
  const does = { set: (m) => own.set(m.number, m.value), say: (m) => own.say(m.part, m.text), deed: (m) => own.deed(m.act), wake: (m) => { own.wake(m.ambient); from = own.now(); }, run: (m) => { runs = m.on; own.origin = null; } };
  return (m) => does[m.do](m);
};

/** What the page has of the module, and the empty flash of the chip that was left out of it: runs of 0xFF, each with its place. */
function module() {
  const node = document.getElementById("module"), kept = Uint8Array.from(atob(node.textContent), (c) => c.charCodeAt(0));
  const blank = (node.dataset.blank.match(/\d+/g) ?? []).map(Number);
  let all = kept.length, from = 0, at = 0;
  for (let i = 1; i < blank.length; i += 2) all += blank[i];
  const out = new Uint8Array(all).fill(255);
  for (let i = 0; i < blank.length; i += 2) {
    out.set(kept.subarray(from, from + blank[i] - at), at);
    (from += blank[i] - at), (at = blank[i] + blank[i + 1]);
  }
  out.set(kept.subarray(from), at);
  return out;
}

(async () => {
  page.append(room, panel);
  room.classList.toggle("night", !lit);
  write();
  if (!self.WebAssembly) return hear({ is: "broken", why: words("no_wasm") });
  const code = JSON.parse(document.getElementById("simulator").textContent), wasm = module();
  const started = (async () => {
    const start = await inWorker(code, wasm).catch((e) => (console.warn(e.message), onPage(code, wasm)));
    // Shells that stand around in the page are no use any more.
    document.getElementById("module").remove();
    send = start;
    waiting.splice(0).forEach(send);
    begun = true;
  })().catch((e) => hear({ is: "broken", why: e.message }));
  // The first picture keeps the page busy for a moment. If the simulator can begin before that, it is awake when one sees it.
  await Promise.race([started, new Promise((go) => setTimeout(go, 400))]);
  try {
    stage = new Stage(canvas, SETUP, MODEL, follow);
    self.demo.stage = stage;
    inset();
    stage.night(!lit, true);
    canvas.classList.add("there");
  } catch (e) {
    console.error(e);
    noStage = true;
  }
  write();
  early.splice(0).forEach(hear);
  addEventListener("resize", () => stage && inset());
  addEventListener("visibilitychange", () => { ask({ do: "run", on: !document.hidden }); if (document.hidden) sound.tone(0); });
  // Browsers allow sound only after somebody has touched the page.
  addEventListener("pointerdown", () => sound.wake(), true);
  addEventListener("keydown", () => sound.wake(), true);
})();
