
// What the worker of the page hears and does.
if (typeof WorkerGlobalScope !== "undefined" && self instanceof WorkerGlobalScope) {
  let engine = null, broken = false;
  const tell = (m) => self.postMessage(m, m.row ? [m.row.buffer] : []);
  const guard = (f) => (...a) => {
    if (broken) return;
    try { f(...a); } catch (e) { (broken = true), tell({ is: "broken", why: String(e?.message ?? e) }); }
  };
  const turn = guard(() => {
    if (engine.runs) engine.keep(performance.now());
    setTimeout(turn, NAP);
  });
  self.onmessage = guard(({ data }) => {
    if (data.do !== "begin") return engine.does(data);
    engine = new Engine(new WebAssembly.Module(data.wasm), data.setup, tell);
    engine.runs = true;
    tell({ is: "ready" });
    turn();
  });
}
