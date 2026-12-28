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

/** Which of the points are in the same place, however often they are listed: the number of the place of each, and how many there are. */
function placed(points) {
  const count = points.length / 3, place = new Uint32Array(count), bits = new Uint32Array(Float32Array.from(points, (v) => v + 0).buffer);
  // A table with room for twice as many: a string for each point took longer than all of the rest.
  let room = 16;
  while (room < 2 * count) room *= 2;
  const first = new Int32Array(room).fill(-1);
  let many = 0;
  for (let i = 0; i < count; i++) {
    const [a, b, c] = [bits[3 * i], bits[3 * i + 1], bits[3 * i + 2]];
    let at = Math.imul(a ^ Math.imul(b ^ Math.imul(c, 0x9e3779b1), 0x85ebca6b), 0xc2b2ae35);
    at = (at ^ (at >>> 15)) & (room - 1);
    for (;; at = (at + 1) & (room - 1)) {
      const o = first[at];
      if (o < 0) { first[at] = i, place[i] = many++; break; }
      if (bits[3 * o] === a && bits[3 * o + 1] === b && bits[3 * o + 2] === c) { place[i] = place[o]; break; }
    }
  }
  return { place, many };
}

/** The direction in which the surface looks at each corner of each triangle, sharp edges left sharp. A machine has some hundred thousand of
 *  them before the first picture: nothing here makes a list for each. */
function faced(points, index) {
  const count = index.length / 3, { place, many } = placed(points);
  // The triangles around each place, one after the other: those of place `p` from `from[p]` to `from[p + 1]`.
  const at = Uint32Array.from(index, (i) => place[i]), from = new Uint32Array(many + 1), around = new Uint32Array(index.length);
  for (const p of at) from[p + 1]++;
  for (let p = 0; p < many; p++) from[p + 1] += from[p];
  const next = from.slice();
  const faces = new Float32Array(count * 4);
  for (let f = 0; f < count; f++) {
    const a = 3 * index[3 * f], b = 3 * index[3 * f + 1], c = 3 * index[3 * f + 2];
    const px = points[b] - points[a], py = points[b + 1] - points[a + 1], pz = points[b + 2] - points[a + 2];
    const qx = points[c] - points[a], qy = points[c + 1] - points[a + 1], qz = points[c + 2] - points[a + 2];
    const x = py * qz - pz * qy, y = pz * qx - px * qz, z = px * qy - py * qx;
    faces[4 * f] = x, faces[4 * f + 1] = y, faces[4 * f + 2] = z, faces[4 * f + 3] = Math.hypot(x, y, z) || 1;
    for (let k = 0; k < 3; k++) around[next[at[3 * f + k]]++] = f;
  }
  const apart = (a, b) => Math.hypot(points[3 * a] - points[3 * b], points[3 * a + 1] - points[3 * b + 1], points[3 * a + 2] - points[3 * b + 2]);
  // A triangle without an area closes a gap and may still cover a pixel. It faces
  // where its largest neighbour does.
  for (let f = 0; f < count; f++) {
    const [a, b, c] = [index[3 * f], index[3 * f + 1], index[3 * f + 2]];
    if (faces[4 * f + 3] > FLAT_MM * Math.max(apart(a, b), apart(b, c), apart(c, a))) continue;
    const own = [0, 1, 2].map((k) => around.subarray(from[at[3 * f + k]], from[at[3 * f + k] + 1]));
    const shared = own.flatMap((some) => [...some]).filter((g) => own.filter((some) => some.includes(g)).length > 1);
    const best = shared.reduce((a, b) => (faces[4 * b + 3] > faces[4 * a + 3] ? b : a), f);
    const size = faces[4 * best + 3];
    faces.set([...faces.subarray(4 * best, 4 * best + 3)].map((v) => (v / size) * 1e-6).concat(1e-6), 4 * f);
  }
  // Triangles of one flat face belong together. Beside a rounding the whole face says where its corners look, not the sliver of
  // it that happens to end there, or the sliver's shade would run across all of the face.
  const flat = new Int32Array(count).fill(-1);
  const areas = [], open = [];
  for (let f = 0; f < count; f++) {
    if (flat[f] >= 0) continue;
    const group = areas.length;
    let area = 0;
    flat[f] = group, open.push(f);
    while (open.length) {
      const g = open.pop(), x = faces[4 * g], y = faces[4 * g + 1], z = faces[4 * g + 2], size = faces[4 * g + 3];
      area += size;
      for (let k = 0; k < 3; k++) {
        const p = at[3 * g + k];
        for (let i = from[p]; i < from[p + 1]; i++) {
          const h = around[i];
          if (flat[h] < 0 && x * faces[4 * h] + y * faces[4 * h + 1] + z * faces[4 * h + 2] > LEVEL * size * faces[4 * h + 3]) (flat[h] = group), open.push(h);
        }
      }
    }
    areas.push(area);
  }
  const normals = new Float32Array(index.length * 3);
  for (let f = 0; f < count; f++) {
    const x = faces[4 * f], y = faces[4 * f + 1], z = faces[4 * f + 2], size = faces[4 * f + 3];
    for (let k = 0; k < 3; k++) {
      const p = at[3 * f + k];
      let nx = 0, ny = 0, nz = 0;
      for (let i = from[p]; i < from[p + 1]; i++) {
        const g = around[i], gx = faces[4 * g], gy = faces[4 * g + 1], gz = faces[4 * g + 2], gs = faces[4 * g + 3];
        if (x * gx + y * gy + z * gz < CREASE * size * gs) continue;
        const weight = areas[flat[g]] ** 2 / gs;
        nx += gx * weight, ny += gy * weight, nz += gz * weight;
      }
      const long = Math.hypot(nx, ny, nz) || 1;
      normals[9 * f + 3 * k] = nx / long, normals[9 * f + 3 * k + 1] = ny / long, normals[9 * f + 3 * k + 2] = nz / long;
    }
  }
  return normals;
}

const BYTES = 24;
/** How much of the light the colour of a piece gives back, from 0 to 1; metal lets nothing through. */
const pale = (stuff) => (stuff && stuff.metal < 0.5 ? stuff.rgb.reduce((sum, v, k) => sum + [0.21, 0.72, 0.07][k] * linear(v / 255), 0) : 0);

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
    const body = { ...box(v), part: item.part, kind: item.kind, group: GROUP[item.kind], out: item.out, pale: pale(model.stuffs[runs[0]?.[1]]) };
    bodies.push(body);
    const { at: o, x, y, up } = item, [ox, oy, oz] = o, [xx, xy] = x, [yx, yy] = y, { low, high } = body;
    const id = item.part === undefined ? (item.kind === "board" ? 1 : 2) : item.part + 3, kind = item.kind === "board" ? 1 : PRINTED.has(item.kind) ? 2 : 0;
    // Runs over every corner of a machine before the first picture: nothing in here makes a list.
    for (let run = 0, i = 0; run < runs.length; run++) {
      const { rgb: [red, green, blue], rough, metal, glows } = model.stuffs[runs[run][1]], dull = Math.round(rough * 255);
      const flags = (metal > 0.5 ? 1 : 0) | (glows ? 2 : 0) | (kind << 2);
      for (const end = i + 3 * runs[run][0]; i < end; i++, v++) {
        const k = 3 * index[i], px = points[k], py = points[k + 1], pz = points[k + 2];
        const a = ox + xx * px + yx * py, b = oy + xy * px + yy * py, c = oz + up * pz, f = (v * BYTES) / 4;
        floats[f] = a, floats[f + 1] = b, floats[f + 2] = c;
        if (a < low[0]) low[0] = a;
        if (a > high[0]) high[0] = a;
        if (b < low[1]) low[1] = b;
        if (b > high[1]) high[1] = b;
        if (c < low[2]) low[2] = c;
        if (c > high[2]) high[2] = c;
        const nx = normals[3 * i], ny = normals[3 * i + 1], nz = normals[3 * i + 2], q = v * BYTES + 12;
        bytes[q] = Math.round((xx * nx + yx * ny) * 127), bytes[q + 1] = Math.round((xy * nx + yy * ny) * 127), bytes[q + 2] = Math.round(up * nz * 127);
        bytes[q + 4] = red, bytes[q + 5] = green, bytes[q + 6] = blue, bytes[q + 7] = dull;
        bytes[q + 8] = flags, bytes[q + 10] = id & 255, bytes[q + 11] = id >> 8;
      }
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
