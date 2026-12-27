// Where the numbers come from. Whatever it is, the page speaks to it by the ids of the description (`what`, see src/page.rs) and hears the same messages:
//   { is: "row", at, values, poses }        numbers of all curves in their order, seven numbers for each link or null
//   { is: "set", id, value }                a control stands elsewhere now, moved by a scenario
//   { is: "show", id, .. }                  what a display, a lamp or something that sounds does
//   { is: "line" | "fault" | "marks" | "left" | "air" | "done" | "pace" | "broken", .. }
// and says `{ do: "begin" | "set" | "say" | "joint" | "stop" | "hold" | "run" | "rate" | "redo", .. }`. `can` says which of these it hears.

/** Both kinds of simulation run in a worker: they go on while the page draws. */
export class OwnSource {
  /** `setup`: gives what the simulation needs to know. */
  constructor(hear, { setup }) { Object.assign(this, { hear, setup, send: null, waiting: [] }); }
  async open() {
    this.code ??= JSON.parse(document.getElementById("worker").textContent);
    this.wasm ??= module(document.getElementById("module"));
    const { code, wasm } = this, setup = this.setup();
    const send = await this.inWorker(code, { wasm, setup }).catch((e) => (console.warn(e.message), this.onPage(code, { wasm, setup })));
    this.send = send;
    this.waiting.splice(0).forEach(send);
  }
  /** Another simulation in the place of this one: `setup` gives that of the new one, and `module_` is its module if that is another too. */
  async again(module_) {
    this.close?.();
    this.send = null;
    if (module_) this.wasm = module_;
    await this.open();
  }
  do(message) { this.send ? this.send(message) : this.waiting.push(message); }

  inWorker(code, given) {
    return new Promise((done, not) => {
      const worker = new Worker(URL.createObjectURL(new Blob([code], { type: "text/javascript" })));
      let ready = false;
      this.close = () => worker.terminate();
      worker.onerror = (e) => (ready ? this.hear({ is: "broken", why: e.message }) : not(new Error(e.message)));
      worker.onmessage = ({ data }) => {
        if (data.is === "ready") (ready = true), done((m) => worker.postMessage(m));
        else if (data.is === "broken" && !ready) not(new Error(data.why));
        else this.hear(data);
      };
      worker.postMessage({ do: "wake", ...given });
    });
  }
  /** Where a page gets no worker, as some do that are opened from a file: the same between two pictures. */
  async onPage(code, { wasm, setup }) {
    const url = URL.createObjectURL(new Blob([`(() => {${code}\nself.hosted = hosted;})();`], { type: "text/javascript" }));
    await new Promise((done, not) => document.head.append(Object.assign(document.createElement("script"), { src: url, onload: done, onerror: () => not(new Error("no script")) })));
    const host = self.hosted(await WebAssembly.compile(wasm), setup, (m) => this.hear(m));
    let gone = false;
    const beat = setInterval(() => { try { host.keep(performance.now()); } catch (e) { clearInterval(beat), this.hear({ is: "broken", why: e.message }); } }, 6);
    this.close = () => ((gone = true), clearInterval(beat));
    return (m) => gone || host.does(m);
  }
}

/** What the page has of the module, and the empty flash of a chip that was left out of it: runs of 0xFF, each with its place. */
function module(node) {
  const kept = Uint8Array.from(atob(node.textContent), (c) => c.charCodeAt(0));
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
