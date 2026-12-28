// The bodies of the device as triangles for a graphics card. Millimetres, z up
// from the component side of the board.

import { Numbers, once, unpack } from "./kit/pack.js";

/** What slides together: the board with its parts, the lid with its buttons, the
 *  base, the screws, what stands around the device. */
const GROUP = { board: 0, part: 0, lid: 1, plunger: 1, base: 2, screw: 3, solid: 4 };
const PRINTED = new Set(["lid", "plunger", "base", "solid"]);

const v3 = {
  add: (a, b, s = 1) => [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s],
  dot: (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2],
  cross: (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]],
  unit: (a) => a.map((v) => v / (Math.hypot(...a) || 1)),
};
const mix = (a, b, s) => a + (b - a) * s;
const smooth = (s) => s * s * (3 - 2 * s);
const linear = (v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
/** `#rrggbb` as three numbers from 0 to 1. */
const channels = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);

// ---------------------------------------------------------------------------
// Triangles

/** Two faces that meet more sharply than this have an edge between them. */
const CREASE = Math.cos((38 * Math.PI) / 180);
/** Two that differ by less, some 0.1 degrees, are one flat face. */
const LEVEL = 1 - 1e-6;
/** Triangles lower than this have no direction of their own. */
const FLAT_MM = 0.003;

/** Corners of all triangles of a mesh with the direction the surface faces there. */
function corners(m) {
  const list = new Numbers(unpack(m.data));
  const points = new Float32Array(m.points * 3);
  const last = [0, 0, 0];
  for (let i = 0; i < points.length; i++) points[i] = (last[i % 3] += list.signed()) * m.step;
  const count = m.runs.reduce((n, r) => n + r[0], 0);
  const index = new Uint32Array(count * 3);
  for (let i = 0, k = 0; i < index.length; i++) index[i] = k += list.signed();

  return { points, index, normals: faced(points, index), runs: m.runs };
}

/** The direction in which the surface looks at each corner of each triangle, sharp edges left sharp. */
function faced(points, index) {
  const count = index.length / 3;
  // Points in the same place are one point, however often they are listed.
  const places = new Map();
  const place = new Uint32Array(points.length / 3);
  for (let i = 0; i < place.length; i++) {
    const key = `${points[3 * i]},${points[3 * i + 1]},${points[3 * i + 2]}`;
    if (!places.has(key)) places.set(key, places.size);
    place[i] = places.get(key);
  }
  const around = Array.from({ length: places.size }, () => []);
  const faces = new Float32Array(count * 4);
  for (let f = 0; f < count; f++) {
    const [a, b, c] = [0, 1, 2].map((k) => points.subarray(3 * index[3 * f + k], 3 * index[3 * f + k] + 3));
    const n = v3.cross(v3.add(b, a, -1), v3.add(c, a, -1));
    faces.set([...n, Math.hypot(...n) || 1], 4 * f);
    for (let k = 0; k < 3; k++) around[place[index[3 * f + k]]].push(f);
  }
  // A triangle without an area closes a gap and may still cover a pixel. It faces
  // where its largest neighbour does.
  for (let f = 0; f < count; f++) {
    const own = [0, 1, 2].map((k) => place[index[3 * f + k]]);
    const spread = Math.max(...[0, 1, 2].map((k) => Math.hypot(...[0, 1, 2].map((i) => points[3 * index[3 * f + k] + i] - points[3 * index[3 * f + ((k + 1) % 3)] + i]))));
    if (faces[4 * f + 3] > FLAT_MM * spread) continue;
    const shared = own.flatMap((p) => around[p]).filter((g) => own.filter((p) => around[p].includes(g)).length > 1);
    const best = shared.reduce((a, b) => (faces[4 * b + 3] > faces[4 * a + 3] ? b : a), f);
    const size = faces[4 * best + 3];
    faces.set([...faces.subarray(4 * best, 4 * best + 3)].map((v) => (v / size) * 1e-6).concat(1e-6), 4 * f);
  }
  // Triangles of one flat face belong together. Beside a rounding the whole face says where its corners look, not the sliver of
  // it that happens to end there, or the sliver's shade would run across all of the face.
  const flat = new Int32Array(count).fill(-1);
  const areas = [];
  for (let f = 0; f < count; f++) {
    if (flat[f] >= 0) continue;
    const [group, open] = [areas.length, [f]];
    areas.push(0);
    flat[f] = group;
    while (open.length) {
      const g = open.pop();
      const [x, y, z, size] = faces.subarray(4 * g, 4 * g + 4);
      areas[group] += size;
      for (let k = 0; k < 3; k++) {
        for (const h of around[place[index[3 * g + k]]]) {
          if (flat[h] >= 0) continue;
          const [hx, hy, hz, hs] = faces.subarray(4 * h, 4 * h + 4);
          if (x * hx + y * hy + z * hz > LEVEL * size * hs) (flat[h] = group), open.push(h);
        }
      }
    }
  }
  const normals = new Float32Array(count * 9);
  for (let f = 0; f < count; f++) {
    const [x, y, z, size] = faces.subarray(4 * f, 4 * f + 4);
    for (let k = 0; k < 3; k++) {
      const n = [0, 0, 0];
      for (const g of around[place[index[3 * f + k]]]) {
        const [gx, gy, gz, gs] = faces.subarray(4 * g, 4 * g + 4);
        if (x * gx + y * gy + z * gz < CREASE * size * gs) continue;
        const weight = areas[flat[g]] ** 2 / gs;
        n[0] += gx * weight, n[1] += gy * weight, n[2] += gz * weight;
      }
      normals.set(v3.unit(n), 9 * f + 3 * k);
    }
  }
  return normals;
}

const BYTES = 24;

/** All triangles in place, those that slide together next to each other. */
function build(model) {
  const meshes = once((i) => corners(model.meshes[i]));
  const items = model.items.slice().sort((a, b) => GROUP[a.kind] - GROUP[b.kind]);
  const total = items.reduce((n, i) => n + meshes(i.mesh).index.length, 0);
  const floats = new Float32Array((total * BYTES) / 4);
  const bytes = new Uint8Array(floats.buffer);
  const box = (first) => ({ first, count: 0, low: [1e9, 1e9, 1e9], high: [-1e9, -1e9, -1e9] });
  const groups = [0, 1, 2, 3, 4].map(() => box(0));
  const bodies = [];
  let v = 0;
  for (const item of items) {
    const { points, index, normals, runs } = meshes(item.mesh);
    const group = groups[GROUP[item.kind]];
    if (group.count === 0) group.first = v;
    const body = { ...box(v), part: item.part, kind: item.kind, group: GROUP[item.kind], out: item.out };
    bodies.push(body);
    const { at: o, x, y, up } = item;
    const id = item.part === undefined ? (item.kind === "board" ? 1 : 2) : item.part + 3;
    let [run, left] = [0, runs[0]?.[0] ?? 0];
    for (let i = 0; i < index.length; i++, v++) {
      if (i % 3 === 0 && left-- === 0) left = runs[++run][0] - 1;
      const stuff = model.stuffs[runs[run][1]];
      const [px, py, pz] = [points[3 * index[i]], points[3 * index[i] + 1], points[3 * index[i] + 2]];
      const p = [o[0] + x[0] * px + y[0] * py, o[1] + x[1] * px + y[1] * py, o[2] + up * pz];
      for (let k = 0; k < 3; k++) {
        floats[(v * BYTES) / 4 + k] = p[k];
        body.low[k] = Math.min(body.low[k], p[k]);
        body.high[k] = Math.max(body.high[k], p[k]);
      }
      const n = normals.subarray(3 * i, 3 * i + 3);
      const facing = [x[0] * n[0] + y[0] * n[1], x[1] * n[0] + y[1] * n[1], up * n[2]];
      const b = v * BYTES + 12;
      for (let k = 0; k < 3; k++) bytes[b + k] = Math.round(facing[k] * 127) & 255;
      bytes.set([...stuff.rgb, Math.round(stuff.rough * 255)], b + 4);
      const kind = item.kind === "board" ? 1 : PRINTED.has(item.kind) ? 2 : 0;
      bytes.set([(stuff.metal > 0.5 ? 1 : 0) | (stuff.glows ? 2 : 0) | (kind << 2), 0, id & 255, id >> 8], b + 8);
    }
    body.count = v - body.first;
    group.count = v - group.first;
    for (let k = 0; k < 3; k++) {
      group.low[k] = Math.min(group.low[k], body.low[k]);
      group.high[k] = Math.max(group.high[k], body.high[k]);
    }
  }
  return { bytes, floats, groups, bodies };
}

export { BYTES, build, channels, faced, linear, mix, smooth, v3 };
