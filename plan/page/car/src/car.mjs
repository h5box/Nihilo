#!/usr/bin/env node
// The car as it will stand on the table: the parts of the board from the 3D page of `nihilo view`, and by hand what that page does
// not hold: motors as one buys them, wheels, discs, cell, straps, ties, wires, feet, caps on the keys.
//
//   car.mjs VIEW.html WORK        writes WORK/triangles.bin and WORK/corners.bin for light.c, WORK/car.json for pack.mjs
//
// Millimetres. Up to the end everything is in the coordinates of the board: x to the right, y to the front, z up from its upper
// side. At the end the car stands: x forward, y to its left, z up from the table, the middle of the axle above the origin.
import fs from 'node:fs';
import { bodies } from '../../src/meshes.mjs';
import * as M from './mesh.mjs';

const [page, work] = process.argv.slice(2), { parts, items } = bodies(page);

/** What things are made of. The first 21 are those of the 3D page, in its order; car-stage.js has their colours. */
export const STUFF = Object.fromEntries(['laminate', 'black', 'metal', 'dark', 'print', 'tan', 'plastic', 'resistor', 'ceramic', 'redLens', 'greenLens', 'cream', 'gold', 'blue', 'bead', 'steel', 'old',
  'nylon', 'shell', 'quartz', 'solid',
  'top', 'bottom', 'edge', 'yellow', 'can', 'endcap', 'hub', 'tyre', 'shaft', 'orange', 'cell', 'strap', 'tie', 'red', 'blackWire', 'foam', 'brass', 'cap', 'disc', 'ring', 'screw', 'plugWhite', 'copper', 'groove',
  'ledUp', 'ledDown', 'ledLeft', 'ledRight', 'ledBad', 'ledCharging', 'ledFull', 'clear', 'cellEnd'].map((n, i) => [n, i]));
const S = STUFF, LAMPS = { dup: S.ledUp, ddown: S.ledDown, dleft: S.ledLeft, dright: S.ledRight, dbad: S.ledBad, dred: S.ledCharging, dgrn: S.ledFull };
/** What moves by itself: 0 nothing, 1 to 6 the keys, 7 and 8 the left and the right wheel with its disc. */
const KEYS = { up: [28, 103], down: [28, 83], left: [18, 93], right: [38, 93], go: [70, 88], clear: [86, 88] };
const AXLE = [50, 60, 14.75], all = [];
const put = (tris) => { for (const t of tris) all.push(t); };

// ------------------------------------------------------------------------------------------------ the board and its small parts

const outline = M.rounded(100, 120, 4, 6, [50, 60]);
{
  const t = [];
  M.extrude(t, outline, 2, -1.6, 0, 0.16, S.edge);
  for (const f of t) if (f.n.every((n) => n[2] > 0.99)) f.m = S.top; else if (f.n.every((n) => n[2] < -0.99)) f.m = S.bottom;
  put(t);
}
const leave = new Set(['seatl', 'seatr', 'skidf', 'skidr', 'strapf', 'strapr', 'tgnd', 'tsay']);
for (const item of items) {
  const name = item.part === undefined ? item.kind : parts[item.part].path;
  if (item.part === undefined || leave.has(name) || name.startsWith('tp.')) continue;
  const tris = item.triangles.filter(({ p }) => M.size(M.cross(M.add(p[1], p[0], -1), M.add(p[2], p[0], -1))) > 1e-6).map(({ p, stuff }) => ({ p, m: stuff, g: 0 }));
  M.shade(tris);
  if (LAMPS[name]) for (const t of tris) if (t.m === S.redLens || t.m === S.greenLens) t.m = LAMPS[name];
  // Text that a printer of chips leaves there lies in its surface; so thin a layer flickers.
  if (/^(fla|flb|fra|frb|eye..)$/.test(name)) for (const t of tris) if (t.m === S.plastic || t.m === S.print) t.m = S.black;
  put(tris);
}

// ------------------------------------------------------------------------------------------------ keys with their caps

for (const [i, [x, y]] of Object.values(KEYS).entries()) {
  const t = [], cap = (grow) => M.rounded(6.2 + 2 * grow, 6.2 + 2 * grow, 1.5 + grow, 5, [x, y]);
  // A cap is a little narrower at its top, and its top is a little hollow, as fingers like it.
  const levels = [[-0.25, 1.45, 0], [0, 1.5, 0], [0, 1.8, 0.1], [-0.32, 3.4, 0.25], [-0.45, 3.72, 0.75], [-0.8, 3.92, 1.2], [-1.15, 3.95, 1.5]];
  const rows = levels.map(([g, z, tilt]) => cap(g).map(([px, py]) => { const d = M.unit([px - x, py - y, 0]); return [[px, py, z], M.unit([d[0] * Math.cos(tilt), d[1] * Math.cos(tilt), Math.sin(tilt)])]; }));
  M.skin(t, rows, S.cap, i + 1);
  const rim = rows.at(-1), n = rim.length, low = rim.map(([p]) => [M.mix(p, [x, y, 3.8], 0.5).map((v, k) => (k === 2 ? 3.82 : v)), M.unit([(x - p[0]) * 0.05, (y - p[1]) * 0.05, 1])]);
  M.skin(t, [rim, low], S.cap, i + 1);
  for (let k = 0; k < n; k++) M.tri(t, low[k][0], low[(k + 1) % n][0], [x, y, 3.78], low[k][1], low[(k + 1) % n][1], [0, 0, 1], S.cap, i + 1);
  put(t);
}

// ------------------------------------------------------------------------------------------------ motors on their seats

/** The left one; the right one is its mirror image. The usual yellow gear motor: two halves of a box with the axle through it, and the
 *  motor behind, its white end with two lugs of copper. */
function motor() {
  const t = [], [x0, x1, mid] = [0.8, 19.6, 10.2], [y0, z0] = [AXLE[1], AXLE[2]];
  // The printed seat, with its layers.
  M.box(t, [0.4, 1.4, 0], [20, 69, 3.5], 0.5, S.orange);
  // Outline from the side: [y, z] for an extrusion along x.
  const side = [...M.arc(66.6, 21.6, 4.4, 90, 0, 6).reverse().map(([a, b]) => [a, b]), [45, 26], [37.6, 26], [35.4, 24.4], [23.6, 24.4], [22.4, 23.2], [22.4, 6.3], [23.6, 5.1], [35.4, 5.1], [37.6, 3.5], ...M.arc(66.6, 7.9, 4.4, -90, 0, 6)];
  for (const [a, b] of [[x0, mid - 0.14], [mid + 0.14, x1]]) M.extrude(t, side, 0, a, b, 0.55, S.yellow);
  M.extrude(t, side.map(([y, z]) => [y + (y > 45 ? -0.5 : 0.5), z + (z > 14 ? -0.5 : 0.5)]), 0, mid - 0.2, mid + 0.2, 0, S.groove, { ends: [false, false] });
  // The tongue in front with its hole.
  M.extrude(t, [...M.arc(73.6, 14.75, 2.6, -90, 90, 8), [70.4, 17.35], [70.4, 12.15]], 0, mid - 1.6, mid + 1.6, 0.35, S.yellow);
  for (const s of [-1, 1]) {
    const face = s < 0 ? x0 : x1, o = { axis: 0, at: [face, 0, 0], around: 28 };
    const boss = (y, z, r, h, m = S.yellow) => M.turn(t, s < 0 ? [[0, -h], [r - 0.4, -h], [r, -h + 0.4], [r, 0.3]].reverse() : [[r, -0.3], [r, h - 0.4], [r - 0.4, h], [0, h]], m, { ...o, at: [face, y, z] });
    boss(y0, z0, 4.6, 0.9);
    boss(y0 - 14.4, z0, 1.9, 0.6);
    // Three screws hold the halves together; they come in from outside.
    if (s < 0) for (const [y, z] of [[66.6, 7.6], [66.6, 21.9], [41.4, 22.4], [41.4, 7.1]]) { M.turn(t, [[2.3, 0.05], [2.3, -0.5], [1.9, -0.9], [0, -1.0]], S.screw, { ...o, at: [face, y, z], around: 18 }); M.box(t, [face - 1.06, y - 1.3, z - 0.22], [face - 0.9, y + 1.3, z + 0.22], 0, S.groove); M.box(t, [face - 1.06, y - 0.22, z - 1.3], [face - 0.9, y + 0.22, z + 1.3], 0, S.groove); }
  }
  // The motor in its sleeve: round with two flat sides, a steel can, the white end, the lugs.
  const can = (r, flat, n = 40) => { const out = []; for (let i = 0; i < n; i++) { const a = (2 * Math.PI * i) / n; out.push([mid + Math.max(-flat, Math.min(flat, r * Math.cos(a))), 14.75 + r * Math.sin(a)]); } return out; };
  const along = (tris, outline_, a, b, r, m) => { const e = []; M.extrude(e, outline_.map(([x, z]) => [z, x]).reverse(), 1, a, b, r, m); for (const f of e) tris.push(f); };
  along(t, can(9.6, 7.9), 6.6, 23, 0.7, S.can);
  along(t, can(9.7, 8), 3.2, 6.7, 0.6, S.endcap);
  M.turn(t, [[2.6, 0.4], [2.6, -1.4], [2.1, -1.8], [0, -1.8]], S.endcap, { axis: 1, at: [mid, 3.2, 14.75], around: 20 });
  for (const dx of [-5, 5]) M.box(t, [mid + dx - 1.1, 0.6, 13.3], [mid + dx + 1.1, 3.4, 13.8], 0.1, S.copper);
  // A clear band over the motor, hooked to the yellow part at both sides.
  along(t, can(9.95, 8.35), 11, 17.5, 0.2, S.clear);
  // Two ties around motor, seat and board, the head of each at the inner upper corner.
  for (const y of [42, 26]) {
    const top = y > 36 ? 26 : 24.4, way = [];
    for (const [cx, cz, a] of [[x1 - 1.5, top - 1.5, 90], [x0 + 1.5, top - 1.5, 180], [x0 + 1.5, -0.4, 270], [x1 - 1.5, -0.4, 0]].map(([a, b, c]) => [a, b, c])) for (let k = 0; k <= 4; k++) { const v = ((a - 90 + (k / 4) * 90) * Math.PI) / 180; way.push([cx + 2.15 * Math.cos(v), y, cz + 2.15 * Math.sin(v)]); }
    // Through the long holes the tie goes below the seat only: it does not go around the board.
    for (const p of way) if (p[2] < 0.6) p[2] = 0.7;
    M.sweep(t, way, M.band(4.8, 1.25), S.tie, { side: [0, 1, 0], closed: true });
    M.box(t, [x1 + 0.7, y - 3.7, top - 7.4], [x1 + 5.4, y + 3.7, top - 1.0], 0.7, S.tie);
    M.box(t, [x1 + 5.35, y - 2.4, top - 5.0], [x1 + 7.2, y + 2.4, top - 3.7], 0.25, S.tie);
  }
  return t;
}
/** The axle, white, flat on two sides, with a disc of 20 slots on it. */
function axle() {
  const t = [], flat = (n = 24) => { const o = []; for (let i = 0; i < n; i++) { const a = (2 * Math.PI * i) / n; o.push([AXLE[1] + 2.7 * Math.cos(a), AXLE[2] + Math.max(-1.85, Math.min(1.85, 2.7 * Math.sin(a)))]); } return o; };
  M.extrude(t, flat(), 0, -9, 29.4, 0.3, S.shaft, { g: 7 });
  const [cx, cy, cz] = [26.8, AXLE[1], AXLE[2]], o = { axis: 0, at: [cx, cy, cz], around: 60, g: 7 };
  // Rim and middle; between them the bars that the light forks count.
  M.turn(t, [[11.9, -1], [13, -1], [13, 1], [11.9, 1], [11.9, -1]], S.disc, o);
  M.turn(t, [[0, -1], [8.4, -1], [8.4, 1], [0, 1]], S.disc, o);
  M.turn(t, [[4.6, 0.9], [4.6, 2.6], [4.2, 3], [2.6, 3]], S.disc, o);
  M.turn(t, [[2.6, -3], [4.2, -3], [4.6, -2.6], [4.6, -0.9]], S.disc, o);
  for (let i = 0; i < 20; i++) {
    const a = (2 * Math.PI * (i + 0.5)) / 20, [c, s] = [Math.cos(a), Math.sin(a)], w = 0.85, P = (r, u, x) => [cx + x, cy + r * c - u * s, cz + r * s + u * c], D = (r, u) => [0, r * c - u * s, r * s + u * c];
    for (const x of [-1, 1]) { const n = [x, 0, 0]; M.tri(t, P(8.3, -w, x), P(12, -w, x), P(12, w, x), n, n, n, S.disc, 7); M.tri(t, P(8.3, -w, x), P(12, w, x), P(8.3, w, x), n, n, n, S.disc, 7); }
    for (const u of [-w, w]) { const n = D(0, Math.sign(u)); M.tri(t, P(8.3, u, -1), P(12, u, -1), P(12, u, 1), n, n, n, S.disc, 7); M.tri(t, P(8.3, u, -1), P(12, u, 1), P(8.3, u, 1), n, n, n, S.disc, 7); }
  }
  return t;
}

// ------------------------------------------------------------------------------------------------ wheels

/** The left wheel: middle at x -15, 26 wide, 65 across. A black tyre with ribs, a yellow hub with five spokes, both sides alike. */
function wheel() {
  const t = [], cx = -15, [, cy, cz] = AXLE, o = { axis: 0, at: [cx, cy, cz], around: 72, g: 7 };
  // The tyre from its inner lip over the shoulder; between its blocks it is 0.95 mm lower.
  const R = 32.5, low = R - 0.95;
  M.turn(t, [[25.6, -11.6], [26.2, -12.5], [27.6, -13], [29.4, -13], [29.9, -12.7], [30.9, -12.3], [31.35, -11.6], [low, -10.9], [low, 10.9], [31.35, 11.6], [30.9, 12.3], [29.9, 12.7], [29.4, 13], [27.6, 13], [26.2, 12.5], [25.6, 11.6]], S.tyre, o);
  // Two rows of blocks that lean against each other, as on the wheel one buys, 36 around.
  const count = 36, half = 0.0665, lean = 0.055;
  for (let i = 0; i < count; i++) for (const side of [-1, 1]) {
    const a0 = (2 * Math.PI * (i + (side > 0 ? 0.5 : 0))) / count, xs = [side * 0.55, side * 6, side * 11.3, side * 12.0];
    const P = (x, a, r) => [cx + x, cy + r * Math.cos(a), cz + r * Math.sin(a)], N = (a, u = 0, v = 0) => M.unit([u, Math.cos(a) - v * Math.sin(a), Math.sin(a) + v * Math.cos(a)]);
    const at = (x) => a0 + lean * (Math.abs(x) / 12 - 0.5) * 2, h = [R, R, R - 0.05, R - 0.65], edge = 0.009;
    // Across a block: foot, edge, top, edge, foot; along it from the middle groove to the shoulder.
    const rows = xs.map((x, k) => { const a = at(x), u = k === 0 ? -side * 0.25 : k === 3 ? side * 0.9 : 0, foot = k === 3 ? 30.9 : low - 0.05; return [[-half, foot, -2.2], [-half + 0.002, h[k] - 0.22, -1.1], [-half + edge, h[k], -0.12], [half - edge, h[k], 0.12], [half - 0.002, h[k] - 0.22, 1.1], [half, foot, 2.2]].map(([d, r, v]) => [P(x, a + d, r), N(a + d, u, v)]); });
    M.skin(t, rows, S.tyre, 7, false);
    const inner = rows[0], n = [-side, 0, 0]; // the wall at the middle groove
    M.skin(t, [[inner[0], inner[5]].map(([p]) => [p, n]), [inner[1], inner[4]].map(([p]) => [p, n]), [inner[2], inner[3]].map(([p]) => [p, n])], S.tyre, 7, false);
    const outer = rows[3], m = [side, 0, 0]; // and the one at the shoulder
    M.skin(t, [[outer[0], outer[5]].map(([p]) => [p, m]), [outer[1], outer[4]].map(([p]) => [p, m]), [outer[2], outer[3]].map(([p]) => [p, m])], S.tyre, 7, false);
  }
  // The rim, and inside of it a web with five windows, 4 mm behind the face of the tyre at both sides.
  const dish = (r) => 3.2 + 4.6 * Math.max(0, Math.min(1, (23 - r) / 14.6)) ** 1.5; // the web rises towards the boss
  const [IN, OUT, FIFTH] = [10.6, 21.7, (2 * Math.PI) / 5];
  /** How far a place in a fifth of the web lies outside of its window, negative inside: 3.1 mm from the middle of a spoke, corners round. */
  const beyond = (r, a) => { const round = 2.7, [lo, hi] = [11.3, 21.0], p = Math.abs(r - (lo + hi) / 2) - (hi - lo) / 2 + round, q = 3.1 + round - r * Math.sin(FIFTH / 2 - Math.abs(a)); return Math.hypot(Math.max(p, 0), Math.max(q, 0)) + Math.min(Math.max(p, q), 0) - round; };
  // Seen from the middle of the window: where it ends, and where its fifth of the web ends. The same to the left and to the right, so that
  // the fifths meet at the same points.
  const rc = 16.3, polar = (d, l) => { const [u, v] = [rc + l * Math.cos(d), l * Math.sin(d)]; return [Math.hypot(u, v), Math.atan2(v, u)]; };
  const until = (d, outside) => { let l = 0; while (!outside(...polar(d, l))) l += 0.05; let [m, n] = [l - 0.05, l]; for (let i = 0; i < 24; i++) { const h = (m + n) / 2; if (outside(...polar(d, h))) n = h; else m = h; } return (m + n) / 2; };
  const corners = [IN, OUT].map((r) => Math.atan2(r * Math.sin(FIFTH / 2), r * Math.cos(FIFTH / 2) - rc)), ways = [...Array.from({ length: 33 }, (_, i) => (Math.PI * i) / 32), ...corners].sort((a, b) => a - b);
  const right = ways.map((d) => { const hole = until(d, (r, a) => beyond(r, a) > 0), end = until(d, (r, a) => r < IN || r > OUT || Math.abs(a) > FIFTH / 2); return [0, 0.5, 1].map((k) => polar(d, hole + (end - hole) * k)); });
  const fifth = [...right, ...right.slice(1, -1).reverse().map((row) => row.map(([r, a]) => [r, -a]))], n = fifth.length;
  for (const s of [-1, 1]) {
    const f = (list) => (s > 0 ? list : list.map(([r, h]) => [r, -h]).reverse()), under = (r, at = r) => [r, dish(at) - 0.08];
    M.turn(t, f([[26.0, 10.6], [26.0, 12.3], [25.6, 12.8], [24.6, 12.8], [24.1, 12.3], [23.3, 5], [22.6, 3.6], [OUT, dish(OUT)]]), S.hub, { ...o, around: 72 });
    M.turn(t, f([[IN, dish(IN)], [8.6, 7.9], [7.9, 9.4], [7.4, 11.1], [6.9, 11.6], [4.9, 11.6], [4.5, 11.2], [4.5, 8]]), S.hub, { ...o, around: 40 });
    M.turn(t, f([[4.5, 8], [2.4, 8], [2.4, 8.5], [2.1, 9.0], [1.2, 9.4], [0, 9.5]]), S.screw, { ...o, around: 24 });
    // Rings of so many corners do not meet the web exactly. Under each seam lies a strip of the same yellow.
    M.turn(t, f([under(22.0, OUT), under(21.2)]), S.hub, { ...o, around: 72 });
    M.turn(t, f([under(11.1), under(10.2, IN)]), S.hub, { ...o, around: 40 });
    const P = (r, a, h = s * dish(r)) => [cx + h, cy + r * Math.cos(a), cz + r * Math.sin(a)], N = (r, a) => { const k = (dish(r - 0.2) - dish(r + 0.2)) / 0.4; return M.unit([s, k * Math.cos(a), k * Math.sin(a)]); };
    for (let k = 0; k < 5; k++) {
      const at = FIFTH * (k + 0.5);
      M.skin(t, [0, 1, 2].map((j) => fifth.map((row) => { const [r, a] = row[j]; return [P(r, a + at), N(r, a + at)]; })), S.hub, 7);
      if (s > 0) { // the walls of the window, through the web
        const flat = fifth.map(([[r, a]]) => [r * Math.cos(a + at), r * Math.sin(a + at)]), mid = [rc * Math.cos(at), rc * Math.sin(at)];
        const facing = flat.map((p, i) => { const [q, w] = [flat[(i + n - 1) % n], flat[(i + 1) % n]], d = M.unit([0, w[1] - q[1], q[0] - w[0]]); return M.dot(d, [0, mid[0] - p[0], mid[1] - p[1]]) < 0 ? d.map((v) => -v) : d; });
        M.skin(t, [1, 0, -1].map((h) => fifth.map(([[r, a]], i) => [P(r, a + at, h * dish(r)), facing[i]])), S.hub, 7);
      }
    }
  }
  return t;
}
{
  const left = [...motor(), ...axle(), ...wheel()], right = M.mirror(left, 50);
  for (const t of right) if (t.g === 7) t.g = 8;
  put(left); put(right);
}

// ------------------------------------------------------------------------------------------------ cell, straps, wires

{
  const t = [], [x, z, r] = [50, 12.2, 9.2];
  // Wrap, its folded ends, a white ring in front, a steel lid behind.
  M.turn(t, [[5.4, 0.35], [8.0, 0.3], [8.8, 0.45], ...Array.from({ length: 33 }, (_, i) => [r, 1.2 + (63.6 * i) / 32]), [8.8, 65.55], [8.0, 65.7], [5.6, 65.6]], S.cell, { axis: 1, at: [x, 5, z], around: 44 });
  M.turn(t, [[5.7, 65.55], [5.7, 65.2], [4.5, 65.2], [3.1, 65.2], [1.6, 65.2], [0, 65.2]], S.ring, { axis: 1, at: [x, 5, z], around: 40 });
  M.turn(t, [[0, 0.5], [1.6, 0.5], [3.1, 0.5], [4.5, 0.5], [5.5, 0.5], [5.5, 0.35]], S.cellEnd, { axis: 1, at: [x, 5, z], around: 40 });
  for (const [a, b] of [[7, 34], [42, 69]]) M.box(t, [x - 7.5, a, 0], [x + 7.5, b, 3.1], 0.3, S.foam);
  // The straps: out of one slot, over the cell, into the other one, and back over themselves.
  for (const y of [58, 12]) for (const s of [-1, 1]) {
    const R = r + 0.75, foot = [12.45, -1.9], d = Math.hypot(foot[0], z - 0), way = [];
    const from = Math.atan2(0.4 - z, foot[0]) + Math.acos(R / d); // where the band touches the cell
    way.push([x + s * foot[0], y, -2.2], [x + s * foot[0], y, -0.6], [x + s * (foot[0] - 0.02), y, 0.4]);
    for (let i = 0; i <= 14; i++) { const a = from + ((Math.PI / 2 - from) * i) / 14; way.push([x + s * R * Math.cos(a), y, z + R * Math.sin(a)]); }
    M.sweep(t, way, M.band(10, 1.3, 0.4), S.strap, { side: [0, 1, 0], caps: false });
    if (s > 0) { // the end that lies on it
      const over = []; for (let i = 0; i <= 18; i++) { const a = 2.35 - ((2.35 - from - 0.3) * i) / 18; over.push([x + (R + 1.25) * Math.cos(a), y, z + (R + 1.25) * Math.sin(a)]); }
      M.sweep(t, over, M.band(10, 1.3, 0.4), S.strap, { side: [0, 1, 0] });
    }
  }
  // The white plug on the pins, and the two wires of the cell that go into it.
  M.box(t, [46.4, 77.0, 3.4], [53.6, 82.0, 9.6], 0.4, S.plugWhite);
  for (const s of [-1, 1]) M.sweep(t, M.smoothWay([[x + s * 2.4, 69.6, z + 1.6 + s * 0.7], [x + s * 2.6, 72.6, z + 2.6 + s * 0.6], [x + s * 2.1, 76.4, z + 2.8], [x + s * 1.3, 79.2, z + 1.0], [x + s * 1.25, 79.6, 9.0]], 6), M.circle(0.8, 10), s < 0 ? S.red : S.blackWire);
  // The wires of the motors go round the edge behind into the screws. RED is the left hole of each.
  for (const [mx, jx] of [[10.2, 28], [89.8, 72]]) for (const s of [-1, 1]) {
    const out = mx < 50 ? 1 : -1, from = [mx + s * 5 * out * -1, 0.9, 13.4], to = [jx + s * 2.5, 1.0, 4.4], deep = s * out < 0 ? 0 : 1.6;
    M.sweep(t, M.smoothWay([[from[0], 2.4, 13.9], from, [from[0] + out * 1.2, -3.0 - deep, 12.6], [M.mix(from, to, 0.45)[0], -7.2 - deep * 1.6, 8.6], [to[0] - out * 2.2, -5.6 - deep, 5.0], [to[0], -2.0, 4.4], [to[0], 1.6, 4.4]], 7), M.circle(0.85, 10), s < 0 ? S.red : S.blackWire);
  }
  // Feet: brass below the board, a round nylon head under it, a steel screw above.
  for (const y of [95, 25]) {
    const hex = Array.from({ length: 6 }, (_, i) => [50 + 3.1 * Math.cos((i * Math.PI) / 3), y + 3.1 * Math.sin((i * Math.PI) / 3)]);
    M.extrude(t, hex, 2, -13.6, -1.6, 0.25, S.brass, { crease: 20 });
    M.turn(t, [...M.arc(0, -12.9, 3.1, -90, -13, 6), [2.8, -13.6], [0, -13.6]], S.nylon, { at: [50, y, 0], around: 24 });
    M.turn(t, [[2.9, 0], [2.9, 0.7], [2.5, 1.35], [1.7, 1.8], [0, 1.95]], S.screw, { at: [50, y, 0], around: 28 });
    for (const [a, b] of [[1.5, 0.28], [0.28, 1.5]]) M.box(t, [50 - a, y - b, 1.5], [50 + a, y + b, 2.0], 0, S.groove);
  }
  put(t);
}

// ------------------------------------------------------------------------------------------------ on its wheels and its foot

const LEAN = (3 * Math.PI) / 180, [cl, sl] = [Math.cos(LEAN), Math.sin(LEAN)], HIGH = 32.5;
const stands = ([x, y, z]) => { const [u, w] = [y - AXLE[1], z - AXLE[2]]; return [u * cl - w * sl, AXLE[0] - x, u * sl + w * cl + HIGH]; };
const stand = ([x, y, z]) => [y * cl - z * sl, -x, y * sl + z * cl];
let car = M.move(all, stands, stand);
// Corners for the light: close together where large faces lie in the shadow of others.
const LIMIT = { [S.yellow]: 6, [S.can]: 8, [S.orange]: 8, [S.strap]: 6, [S.foam]: 8, [S.edge]: 16, [S.bottom]: 25, [S.clear]: 9, [S.black]: 4, [S.blue]: 4, [S.shell]: 4 };
car = M.refine(car, (a, b, t) => LIMIT[t.m] ?? 1e9);

const flat = new Float32Array(car.length * 10);
car.forEach((t, i) => { flat.set(t.p.flat(), 10 * i); flat[10 * i + 9] = t.g; });
fs.mkdirSync(work, { recursive: true });
fs.writeFileSync(`${work}/triangles.bin`, Buffer.from(flat.buffer));
fs.writeFileSync(`${work}/car.json`, JSON.stringify({ stuff: STUFF, keys: KEYS, tris: car.map((t) => [t.p.flat().map((v) => +v.toFixed(3)), t.n.flat().map((v) => +v.toFixed(3)), t.m, t.g]) }));
const by = {}; for (const t of car) { const n = Object.keys(S)[t.m]; by[n] = (by[n] ?? 0) + 1; }
console.log(car.length, 'triangles', JSON.stringify(by));
