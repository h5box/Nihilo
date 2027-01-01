// How a curve is drawn, without a page: one short pulse must not press all the rest flat, and is not hidden either. `node curves.mjs`.
// The page asks for its colours as soon as it is read.
globalThis.matchMedia = () => ({ matches: false, addEventListener() {} });
const { range } = await import("../../page/curves.js");

const problems = [], is = (what, got, wanted) => JSON.stringify(got) === JSON.stringify(wanted) || problems.push(`${what}: ${JSON.stringify(got)} and not ${JSON.stringify(wanted)}`);
const line = (of) => Array.from({ length: 260 }, (_, i) => { const v = of(i); return Array.isArray(v) ? [i, ...v] : [i, v, v, v]; });
const some = (i) => 0.1 + 0.05 * Math.sin(i / 9), ends = (r) => [r.low, r.top].map((v) => +v.toFixed(3));

// The current that fills the capacitors when a cable is put in: 100 A for some microseconds, then 0.1 A.
const rush = range([line((i) => (i < 2 ? [0, 100, 0.1] : some(i)))], []);
is("with an inrush", ends(rush), [0, 0.15]);
is("the inrush", rush.cut.map((c) => [c[0], c[1]]), [[0, 100]]);
// The same downwards, as a supply that is gone for a moment.
is("a gap", range([line((i) => (i === 130 ? [-50, 3.3, 3.3] : 3.3 + 0.2 * (i % 2)))], []).cut.map((c) => c[1]), [-50]);
// Whatever happens more often than now and then is the curve itself, and so is a pulse that leaves enough of the rest to be seen.
is("a clock", range([line((i) => (i % 10 ? 0 : [0, 5, 0]))], []).top, 5);
is("a small pulse", range([line((i) => (i < 2 ? 0.5 : some(i)))], []).cut, []);
is("a button that is pressed", range([line((i) => (i < 200 ? 0 : 5))], []).top, 5);
// A supply that is switched on and then stays has its zero.
is("a supply that comes on", range([line((i) => (i < 3 ? i : 3.3))], []).low, 0);
is("one pulse on a line that rests", range([line((i) => (i === 9 ? [0, 5, 0] : 0))], [], 0.05).top, 5);
is("nothing", range([], []), { low: 0, top: 1, cut: [] });
console.log(JSON.stringify({ problems }));
