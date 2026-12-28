// Reads the bodies that `nihilo view` has written into its page: board, parts and case, in millimetres, z up from the
// component side of the board.
import fs from 'node:fs';

function unpack(text) {
  const packed = Uint8Array.from(Buffer.from(text, 'base64')), from = new Numbers(packed), out = new Uint8Array(from.next());
  let i = from.at, o = 0;
  const length = (n) => { if (n < 15) return n; let more; do n += more = packed[i++]; while (more === 255); return n; };
  while (i < packed.length) {
    const token = packed[i++], literals = length(token >> 4);
    out.set(packed.subarray(i, i + literals), o); i += literals; o += literals;
    if (i >= packed.length) break;
    let back = o - (packed[i] | (packed[i + 1] << 8)); i += 2;
    for (const end = o + 4 + length(token & 15); o < end; ) out[o++] = out[back++];
  }
  return out;
}
class Numbers {
  constructor(bytes) { this.bytes = bytes; this.at = 0; }
  next() { let value = 0, scale = 1; for (;;) { const byte = this.bytes[this.at++]; value += (byte & 127) * scale; if (byte < 128) return value; scale *= 128; } }
  signed() { const v = this.next(); return v % 2 ? -(v + 1) / 2 : v / 2; }
}

/** Triangles of one mesh: nine numbers each, and the number of its stuff. */
function triangles(m) {
  const list = new Numbers(unpack(m.data)), points = new Float64Array(m.points * 3), last = [0, 0, 0];
  for (let i = 0; i < points.length; i++) points[i] = (last[i % 3] += list.signed()) * m.step;
  const out = []; let k = 0;
  for (const [count, stuff] of m.runs) for (let f = 0; f < count; f++) { const t = []; for (let c = 0; c < 3; c++) { k += list.signed(); t.push(points[3 * k], points[3 * k + 1], points[3 * k + 2]); } out.push({ t, stuff }); }
  return out;
}

/** All bodies in place: kind, part, and triangles. */
export function bodies(page) {
  const html = fs.readFileSync(page, 'utf8'), data = JSON.parse(html.match(/<script type="application\/json" id="data">(.*?)<\/script>/s)[1]);
  const model = data.scene.models[0], meshes = model.meshes.map((m) => triangles(m));
  return { model, parts: data.report[0].parts, items: model.items.map((item) => {
    const { at: o, x, y, up } = item, flip = (x[0] * y[1] - x[1] * y[0]) * up < 0;
    return { kind: item.kind, part: item.part, triangles: meshes[item.mesh].map(({ t, stuff }) => {
      const p = [0, 1, 2].map((c) => { const [a, b, z] = t.slice(3 * c, 3 * c + 3); return [o[0] + x[0] * a + y[0] * b, o[1] + x[1] * a + y[1] * b, o[2] + up * z]; });
      return { p: flip ? [p[0], p[2], p[1]] : p, stuff };
    }) };
  }) };
}
