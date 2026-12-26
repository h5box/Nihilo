// The page around the device: what hands, air and room do to it, and what it answers.

"use strict";

(async () => {
  const $ = (id) => document.getElementById(id);
  const fail = (text) => { $("broken").textContent = text; $("broken").hidden = false; };
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  const root = document.documentElement;
  const dark = () => (root.dataset.theme ? root.dataset.theme === "dark" : matchMedia("(prefers-color-scheme: dark)").matches);

  // Inside of another page the way back is that page's.
  if (location.hash === "#in") document.querySelector("header a").remove();

  // Whoever reads by night finds the lamp lit.
  $("room").classList.toggle("night", dark());

  if (!self.WebAssembly) return fail("这个浏览器不能运行 WebAssembly，换一个新一点的浏览器就能用。");
  // ----------------------------------------------------------------- the device

  /** All files at once. The simulator starts as soon as it is here. */
  const get = async (name, how) => { const r = await fetch(name); if (!r.ok) throw new Error(`${name}: ${r.status}`); return r[how](); };
  // Bodies as text: not every reader of the page is given a file of bytes.
  const shape = get("sentinel-shape.txt", "text").then((s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0)).buffer), rest = Promise.all([get("sentinel.json", "json"), get("sentinel.wasm", "arrayBuffer"), get("simulator.js", "text")]);
  const missing = (e) => { console.error(e); fail("有文件没有加载下来，请刷新再试一次。"); };

  let stage = null, wakes = 0;
  const sound = new Sound(), lines = [], told = { pace: null, tone: 0, picture: 0 }, early = [];
  const hear = (m) => {
    if (!stage) return early.push(m); // no picture yet to show it in
    if (m.is === "picture") {
      stage.picture(m.pixels);
      told.picture = m.pixels.reduce((n, p) => n + (p > 0), 0);
      if (told.picture) stage.patient = false;
    } else if (m.is === "lamp") stage.lamp(m.amps);
    else if (m.is === "tone") { sound.tone(m.hertz, m.duty); stage.tone(m.hertz); told.tone = m.hertz; if (m.hertz) asks(true); }
    else if (m.is === "line") { write(m.line); if (/^(MUTED|OK)$/.test(m.line)) asks(false); }
    else if (m.is === "pace") told.pace = m;
    else if (m.is === "broken") { console.error(m.why); sound.tone(0); fail("仿真停了，请刷新页面再来一次。"); }
  };

  /** The simulator in a worker: it goes on while the page draws. */
  const inWorker = (setup, wasm, code) => new Promise((done, not) => {
    const worker = new Worker(URL.createObjectURL(new Blob([code], { type: "text/javascript" })));
    let ready = false;
    worker.onerror = (e) => (ready ? hear({ is: "broken", why: e.message }) : not(new Error(e.message)));
    worker.onmessage = ({ data }) => {
      if (data.is === "ready") (ready = true), done((message) => worker.postMessage(message));
      else if (data.is === "broken" && !ready) not(new Error(data.why));
      else hear(data);
    };
    worker.postMessage({ do: "start", wasm, setup });
  });
  /** Where a page gets no worker: the same simulator between two pictures. */
  const onPage = async (setup, wasm) => {
    await new Promise((done, not) => document.head.append(Object.assign(document.createElement("script"), { src: "simulator.js", onload: done, onerror: not })));
    const own = new Simulator(await WebAssembly.compile(wasm), setup, hear);
    let runs = true;
    setInterval(() => runs && own.keep(performance.now() / 1000), 8);
    return (m) => {
      if (m.do === "set") own.set(m.name, m.value);
      else if (m.do === "say") own.say(m.text);
      else if (m.do === "run") (runs = m.on), (own.origin = null);
    };
  };
  const waiting = [];
  let send = (message) => waiting.push(message);
  const ask = (message) => send(message), set = (name, value) => ask({ do: "set", name, value });
  // It is plugged in and running before anybody sees it.
  set("temperature", 23);
  set("humidity", 45);
  set("plug", 1);
  const started = rest.then(async ([setup, wasm, code]) => {
    wakes = setup.wakes;
    try {
      send = await inWorker(setup, wasm, code).catch(() => onPage(setup, wasm));
      waiting.forEach(send);
    } catch (e) {
      console.error(e);
      fail("仿真没有起来，请刷新页面再来一次。");
    }
  }, missing);

  /** What the words cover: where the picture is not wide, the device lies below them. */
  const inset = () => ({ left: 0, right: 0, top: $("room").clientWidth < 1.2 * $("room").clientHeight ? 96 : 0, bottom: 0 });
  let file;
  try { file = await shape; } catch (e) { return missing(e); }
  // The first picture keeps the page busy for a moment. If the simulator can begin before that, it is awake when one sees it.
  await Promise.race([started, new Promise((go) => setTimeout(go, 400))]);
  try {
    stage = new Stage($("device"), file, (at) => follow(at), inset());
  } catch (e) {
    console.error(e);
    return fail("这个浏览器画不出三维画面（WebGL2），换一个新一点的浏览器就能用。");
  }
  stage.night(dark(), true);
  early.splice(0).forEach(hear);
  $("device").classList.add("there");
  setTimeout(() => (stage.patient = false), 2500);

  addEventListener("visibilitychange", () => { ask({ do: "run", on: !document.hidden }); if (document.hidden) sound.tone(0); });
  addEventListener("pointerdown", () => sound.wake(), true);
  addEventListener("keydown", () => sound.wake(), true);

  // ------------------------------------------------------------------- the air

  /** Vapour pressure over water, hPa (Magnus). Warm air is drier than the same air when it was cold. */
  const full = (t) => 6.112 * Math.exp((17.62 * t) / (243.12 + t));
  const vapour = (t, h) => (h / 100) * full(t);
  const rooms = { home: { t: 23, h: 45, name: "屋里" }, fridge: { t: 4, h: 50, name: "冰箱里" } };
  let room = rooms.home;
  const air = { t: 23, e: vapour(23, 45), blow: 0, breath: 0, slow: 3 };
  const humidity = () => Math.min(Math.max((100 * air.e) / full(air.t), 1), 98);
  let sent = [null, null], shown = "";
  const breeze = (dt) => {
    // What the air at the sensor becomes, and how many seconds it takes for most of the way.
    let [t, e, slow] = [room.t, vapour(room.t, room.h), air.slow];
    if (air.breath > 0) (air.breath -= dt), ([t, e, slow] = [32, vapour(32, 92), 0.55]);
    if (air.blow) ([t, e, slow] = [Math.max(57, room.t + 10), vapour(room.t, room.h), 3]);
    const s = 1 - Math.exp(-dt / slow);
    air.t += (t - air.t) * s;
    air.e += (e - air.e) * s;
    const now = [Math.round(air.t * 50) / 50, Math.round(humidity() * 10) / 10];
    if (now[0] !== sent[0]) set("temperature", now[0]);
    if (now[1] !== sent[1]) set("humidity", now[1]);
    sent = now;
    const text = `${air.t.toFixed(1)} °C|${Math.round(humidity())} %`;
    if (text !== shown) [$("degrees").textContent, $("damp").textContent] = (shown = text).split("|");
  };
  let then = performance.now();
  setInterval(() => { const now = performance.now(); if (!document.hidden) breeze(Math.min((now - then) / 1000, 0.5)); then = now; }, 80);

  // ----------------------------------------------------------------- the hands

  // Nobody is told that the button can be pressed: a ring breathes around it at the beginning, and whenever it is asked for.
  $("key").classList.add("once");
  function asks(on) { $("key").classList.toggle("show", on); }

  /** Buttons of the page lie where those of the device are, so that fingers, keys and screen readers find them. */
  function follow(at) {
    const lay = (node, [x, y, mm], width, height = width) => {
      const [w, h] = [Math.max(48, width * mm), Math.max(48, height * mm)];
      node.style.width = `${w}px`;
      node.style.height = `${h}px`;
      node.style.transform = `translate(${x - w / 2}px, ${y - h / 2}px)`;
    };
    lay($("key"), at.button, 9);
    lay($("plug"), at.plug, 12, 22);
    $("rocker").hidden = !at.switch;
    if (at.switch) lay($("rocker"), at.switch, 60);
  }

  /** Held down with a finger, the mouse or a key. `least`: milliseconds that it stays down even after a short touch. */
  function held(node, down, up, least) {
    let since = 0, timer = 0, on = false;
    const begin = () => { clearTimeout(timer); if (!on) (on = true), (since = performance.now()), down(); };
    const end = () => { if (on) (clearTimeout(timer)), (timer = setTimeout(() => { on = false; up(); }, Math.max(0, least - (performance.now() - since)))); };
    node.addEventListener("pointerdown", (e) => { if (e.button) return; node.setPointerCapture(e.pointerId); begin(); });
    for (const kind of ["pointerup", "pointercancel", "lostpointercapture", "blur"]) node.addEventListener(kind, end);
    node.addEventListener("keydown", (e) => { if ((e.key === " " || e.key === "Enter") && !e.repeat) e.preventDefault(), begin(); else if (e.key === " ") e.preventDefault(); });
    node.addEventListener("keyup", (e) => { if (e.key === " " || e.key === "Enter") end(); });
    node.addEventListener("contextmenu", (e) => e.preventDefault());
  }
  const shake = (ms) => { try { navigator.vibrate?.(ms); } catch { /* not in this frame */ } };

  held($("key"), () => { stage.press(true); set("button", 1); sound.key(true); shake(12); asks(false); $("key").classList.remove("once"); }, () => { stage.press(false); set("button", 0); sound.key(false); shake(6); }, 75);
  $("key").addEventListener("pointerenter", (e) => stage.near(e.pointerType === "mouse"));
  $("key").addEventListener("pointerleave", () => stage.near(false));
  // The space bar presses the button of the device wherever one is on the page, but for things that use it themselves.
  const typing = () => document.activeElement && document.activeElement !== document.body && document.activeElement !== $("device");
  addEventListener("keydown", (e) => { if (e.key === " " && !e.repeat && !typing()) e.preventDefault(), $("key").dispatchEvent(new KeyboardEvent("keydown", { key: " " })); });
  addEventListener("keyup", (e) => { if (e.key === " " && !typing()) $("key").dispatchEvent(new KeyboardEvent("keyup", { key: " " })); });

  held($("blow"), () => { air.blow = 1; stage.hot(true); sound.dryer(true); $("blow").classList.add("busy"); }, () => { air.blow = 0; air.slow = 14; stage.hot(false); sound.dryer(false); $("blow").classList.remove("busy"); }, 3200);
  $("breathe").addEventListener("click", () => { air.breath = 1.1; air.slow = 6; stage.breathe(); sound.breath(); });

  let powered = true, later = 0;
  const plugged = (on) => {
    powered = on;
    clearTimeout(later);
    stage.plugged(on);
    sound.plug(on);
    // The plug has to get there, and then a USB-C source looks for the device before it switches its 5 V on.
    if (on) later = setTimeout(() => set("plug", 1), 230 + wakes * 1000);
    else set("plug", 0), asks(false);
    $("pull").textContent = on ? "拔插头" : "插回去";
    $("plug").setAttribute("aria-label", on ? "拔掉插头" : "插上插头");
    $("plug").classList.toggle("show", !on);
  };
  for (const id of ["plug", "pull"]) $(id).addEventListener("click", () => plugged(!powered));

  const choose = (group, node) => { for (const b of group.children) b.setAttribute("aria-checked", b === node), (b.tabIndex = b === node ? 0 : -1); };
  for (const group of [$("places"), $("tints")]) {
    choose(group, group.querySelector('[aria-checked="true"]'));
    group.addEventListener("keydown", (e) => {
      const by = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
      if (!by) return;
      e.preventDefault();
      const all = [...group.children], next = all[(all.indexOf(document.activeElement) + by + all.length) % all.length];
      next.focus();
      next.click();
    });
  }
  /** The old picture stays for a moment and fades over the new one. */
  const fade = (change) => {
    const canvas = $("device"), old = document.createElement("canvas");
    stage.draw();
    [old.width, old.height, old.className] = [canvas.width, canvas.height, "over"];
    old.getContext("2d").drawImage(canvas, 0, 0);
    if (!still.matches) canvas.after(old);
    change();
    requestAnimationFrame(() => requestAnimationFrame(() => (old.style.opacity = 0)));
    setTimeout(() => old.remove(), 700);
  };
  $("places").addEventListener("click", ({ target }) => {
    const place = target.dataset.place;
    if (!place || place === stage.state.place) return;
    choose($("places"), target);
    fade(() => stage.place(place, true));
    room = place === "fridge" ? rooms.fridge : rooms.home;
    air.slow = 6;
    sound.put();
    $("where").textContent = room.name;
    sliders();
  });
  $("tints").addEventListener("click", ({ target }) => { if (target.dataset.colour) choose($("tints"), target), ($("room").dataset.case = target.dataset.colour), fade(() => stage.colour(target.dataset.colour)); });

  const lit = (on, now) => {
    stage.night(!on, now);
    $("room").classList.toggle("night", !on);
    $("light").textContent = on ? "关灯" : "开灯";
    $("light").setAttribute("aria-pressed", !on);
  };
  let isLit = !dark();
  const follows = () => { isLit = !dark(); lit(isLit); };
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", follows);
  new MutationObserver(follows).observe(root, { attributes: true, attributeFilter: ["data-theme"] });
  for (const id of ["light", "rocker"]) $(id).addEventListener("click", () => { isLit = !isLit; lit(isLit); sound.rocker(); });
  $("mute").addEventListener("click", () => { const off = sound.on; sound.mute(off); $("mute").textContent = off ? "开声音" : "静音"; $("mute").setAttribute("aria-pressed", off); });

  // ------------------------------------------------------------------ the rest

  const sliders = () => { [$("t").value, $("h").value] = [room.t, room.h]; $("tOut").textContent = `${room.t.toFixed(1)} °C`; $("hOut").textContent = `${room.h} %`; };
  for (const id of ["t", "h"]) $(id).addEventListener("input", () => { [room.t, room.h] = [+$("t").value, +$("h").value]; air.slow = 0.35; sliders(); });
  function write(line) {
    lines.push(line);
    if (lines.length > 60) lines.shift();
    if ($("more").open) list();
  }
  const list = () => { $("words").textContent = lines.join("\n"); $("words").scrollTop = 1e6; };
  $("more").addEventListener("toggle", list);
  document.querySelector(".say").addEventListener("click", ({ target }) => { if (target.dataset.say) ask({ do: "say", text: `${target.dataset.say}\n` }); });

  addEventListener("resize", () => { stage.inset = inset(); stage.resize(); });
  lit(isLit, true);
  self.sentinel = { stage, sound, lines, told, air };
})();
