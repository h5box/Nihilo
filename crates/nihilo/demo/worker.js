
// What the worker of the page hears and does.
if (typeof WorkerGlobalScope !== "undefined" && self instanceof WorkerGlobalScope) {
  const tell = (message) => self.postMessage(message);
  let device = null, runs = true, told = 0, from = 0, latest = 0, searching = 0;
  const guard = (f) => (...a) => {
    try {
      return f(...a);
    } catch (e) {
      runs = false;
      tell({ is: "broken", why: String(e?.message ?? e) });
    }
  };
  const anew = () => ([told, from, latest, device.worked, device.lost] = [performance.now() / 1000, device.now(), 0, 0, 0]);
  const turn = guard(() => {
    if (!runs || !device) return;
    const now = performance.now() / 1000;
    latest = Math.max(latest, device.keep(now));
    if (now - told > 1) {
      // How fast it was by the clock, and how much of the time it had to work for that.
      const pace = (device.now() - from) / (now - told), busy = device.worked / 1000 / (now - told);
      tell({ is: "pace", at: device.now(), pace, busy, behind: latest });
      if (searching && now > searching) {
        tell({ is: "slow", ...device.reasons() });
        device.x.clocked(false);
        searching = 0;
      } else if (!searching && pace < SLOW && busy > 0.9) {
        device.x.clocked(true);
        searching = now + SEARCH;
      }
      anew();
    }
    setTimeout(turn, NAP);
  });
  const does = {
    start({ wasm, setup }) {
      device = new Simulator(new WebAssembly.Module(wasm), setup, tell);
      anew();
      tell({ is: "ready" });
      turn();
    },
    // Not at the time of the last turn, but now: a press has no turn to wait for.
    set({ number, value }) { if (runs) device.keep(performance.now() / 1000); device.set(number, value); },
    say({ part, text }) { device.say(part, text); },
    deed({ act }) { device.deed(act); },
    wake({ ambient }) { device.wake(ambient); searching = 0; anew(); tell({ is: "awake" }); },
    run({ on }) {
      if (runs === on) return;
      runs = on;
      device.origin = null;
      if (on) anew(), turn();
    },
  };
  self.onmessage = guard(({ data }) => does[data.do](data));
}
