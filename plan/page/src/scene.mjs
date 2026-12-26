#!/usr/bin/env node
// Writes out/sentinel.bin from the bodies of the page that `nihilo view` has made: case, button, board and parts, ready
// for the graphics card.
//
//   scene.mjs VIEW.html OUT.bin
//
// The shapes are those of the device to a hundredth of a millimetre. What is added is what a drawing leaves out and
// what makes plastic look like plastic: edges that are 0.15 to 0.35 mm broken, as those of a real case are, and enough
// corners on the outside for the light, which stage.js works out for each corner.
import fs from 'node:fs';
import { bodies } from './meshes.mjs';

const [page, target] = process.argv.slice(2);
const { model, parts, items } = bodies(page);
const add = (a, b, s = 1) => [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const size = (a) => Math.hypot(...a);
const unit = (a) => { const l = size(a) || 1; return a.map((v) => v / l); };
const key = (p) => p.map((v) => Math.round(v * 500)).join(',');
const facing = (p) => cross(add(p[1], p[0], -1), add(p[2], p[0], -1));

/** Notes where each triangle faces. One that is thinner than the grid of the drawing has no direction of its own: it faces where
 *  the largest one beside it does. */
function orient(tris) {
  const sides = new Map(), thin = [];
  for (const t of tris) {
    const n = facing(t.p), long = Math.max(...[0, 1, 2].map((i) => size(add(t.p[i], t.p[(i + 1) % 3], -1))));
    t.u = unit(n); t.area = size(n);
    if (t.area < 0.012 * long) thin.push(t);
    for (let i = 0; i < 3; i++) sides.set(`${key(t.p[i])}|${key(t.p[(i + 1) % 3])}`, t);
  }
  for (let round = 0; round < 4; round++) for (const t of thin) {
    const near = [0, 1, 2].map((i) => sides.get(`${key(t.p[(i + 1) % 3])}|${key(t.p[i])}`)).filter(Boolean);
    const best = near.reduce((a, b) => (b.area > (a?.area ?? 0) ? b : a), null);
    if (best && best.area > t.area) { t.u = best.u; t.area = Math.max(t.area, best.area * 0.999); }
  }
}

/** Corners closer together than `limit` become one, and what was between them goes. A graphics card cannot say how far away a
 *  splinter is: it shines through what lies before it. */
function weld(tris, limit) {
  const to = new Map(), place = new Map(), find = (k) => { while (to.has(k)) k = to.get(k); return k; };
  for (const t of tris) for (const p of t.p) if (!place.has(key(p))) place.set(key(p), p);
  for (const t of tris) for (let i = 0; i < 3; i++) {
    const [a, b] = [find(key(t.p[i])), find(key(t.p[(i + 1) % 3]))];
    if (a !== b && size(add(place.get(a), place.get(b), -1)) < limit) to.set(b, a);
  }
  for (const t of tris) t.p = t.p.map((p) => place.get(find(key(p))));
  return tris.filter(({ p }) => { const [a, b, c] = p.map(key); return a !== b && b !== c && c !== a; });
}

/** How thin a triangle is: its smallest height. */
const thin = ({ p }) => size(facing(p)) / Math.max(...[0, 1, 2].map((i) => size(add(p[i], p[(i + 1) % 3], -1))));

/** Breaks the edges between a plane and the walls that stand on it, by `c` millimetres. The new strip has the direction of the
 *  plane on one side and that of the wall on the other, so that it looks round. */
function breakEdges(tris, normal, offset, c, where = () => true) {
  const flat = [], walls = new Map(), offsets = new Map(), edges = [];
  const edge = (a, b) => `${key(a)}|${key(b)}`;
  for (const t of tris) {
    const n = t.u;
    t.flat = dot(n, normal) > 0.999 && Math.abs(dot(t.p[0], normal) - offset) < 0.004;
    if (t.flat) flat.push(t);
    else if (Math.abs(dot(n, normal)) < 0.2) for (let i = 0; i < 3; i++) walls.set(edge(t.p[i], t.p[(i + 1) % 3]), { n, t });
  }
  for (const t of flat) for (let i = 0; i < 3; i++) {
    const a = t.p[i], b = t.p[(i + 1) % 3], wall = walls.get(edge(b, a));
    if (!wall || !where(a, wall.n) || !where(b, wall.n)) continue;
    edges.push({ a, b, n: wall.n, stuff: t.stuff });
    for (const p of [a, b]) { const k = key(p); if (!offsets.has(k)) offsets.set(k, []); const list = offsets.get(k); if (!list.some((m) => dot(m, wall.n) > 0.9999)) list.push(wall.n); }
  }
  const moved = (p) => { const list = offsets.get(key(p)); if (!list) return p; const m = unit(list.reduce((s, n) => add(s, n), [0, 0, 0])); return add(p, m, -c / Math.max(dot(m, list[0]), 0.4)); };
  const sunk = (p) => (offsets.has(key(p)) ? add(p, normal, -c) : p);
  const at = (p) => Math.abs(dot(p, normal) - offset) < 0.004;
  for (const t of tris) t.p = t.p.map((p) => (!at(p) ? p : t.flat ? moved(p) : Math.abs(dot(t.u, normal)) < 0.2 ? sunk(p) : p));
  for (const { a, b, n, stuff } of edges) {
    const round = (p) => unit(offsets.get(key(p)).filter((m) => dot(m, n) > 0.7).reduce((s, m) => add(s, m), [0, 0, 0]));
    const [a1, b1, a2, b2] = [moved(a), moved(b), sunk(a), sunk(b)];
    const u = unit(add(normal, n));
    tris.push({ p: [b1, a1, a2], n: [normal, normal, round(a)], stuff, strip: true, u }, { p: [b1, a2, b2], n: [normal, round(a), round(b)], stuff, strip: true, u });
  }
}

/** Directions at the corners. Faces that meet by less than 38 degrees look round; beside a rounding a flat face stays flat. */
function smooth(tris) {
  const around = new Map(), CREASE = Math.cos((38 * Math.PI) / 180);
  const faces = tris.map((t) => ({ n: t.u, area: size(facing(t.p)) }));
  tris.forEach((t, f) => t.p.forEach((p) => { const k = key(p); if (!around.has(k)) around.set(k, []); around.get(k).push(f); }));
  const flat = new Int32Array(tris.length).fill(-1), areas = [];
  tris.forEach((_, f) => {
    if (flat[f] >= 0) return;
    const group = areas.push(0) - 1, open = [f]; flat[f] = group;
    while (open.length) { const g = open.pop(); areas[group] += faces[g].area; for (const p of tris[g].p) for (const h of around.get(key(p))) if (flat[h] < 0 && dot(faces[g].n, faces[h].n) > 1 - 1e-6) { flat[h] = group; open.push(h); } }
  });
  tris.forEach((t, f) => { t.n ??= t.p.map((p) => { let n = [0, 0, 0]; for (const g of around.get(key(p))) if (!tris[g].strip && dot(faces[g].n, faces[f].n) >= CREASE) n = add(n, faces[g].n, areas[flat[g]] ** 2 + 1e-9); return size(n) > 1e-12 ? unit(n) : faces[f].n; }); });
}

/** Sides that no other triangle shares, from corner to corner. */
function openSides(tris) {
  const sides = new Map();
  for (const t of tris) for (let i = 0; i < 3; i++) { const [a, b] = [key(t.p[i]), key(t.p[(i + 1) % 3])]; if (a !== b) sides.set(`${a}|${b}`, [t, i]); }
  return [...sides].filter(([k]) => { const [a, b] = k.split('|'); return !sides.has(`${b}|${a}`); });
}

/** Closes the small gaps that broken edges leave where they end. */
function close(tris) {
  const next = new Map(openSides(tris).map(([k, [t, i]]) => { const [a, b] = k.split('|'); return [b, { to: a, p: t.p[i], stuff: t.stuff, u: t.u }]; }));
  const place = new Map(); for (const t of tris) for (const p of t.p) place.set(key(p), p);
  while (next.size) {
    const [start, first] = next.entries().next().value, loop = [start];
    for (let at = start; next.has(at); ) { const { to } = next.get(at); next.delete(at); at = to; if (at === start) break; loop.push(at); }
    for (let i = 1; i + 1 < loop.length; i++) tris.push({ p: [loop[0], loop[i], loop[i + 1]].map((k) => place.get(k)), stuff: first.stuff, strip: true, u: first.u });
  }
}

/** Triangles of a flat face, made less thin: `made` holds their corners, `loops` the outline that must stay. With `spacing`
 *  corners are added in the middle of the face, so far apart, for the light to be worked out at. */
function even(made, loops, spacing, lift) {
  const points = [], names = new Map(), name = (c) => { const k = key(c.q); if (!names.has(k)) names.set(k, points.push(c) - 1); return names.get(k); };
  const tris = made.map((t) => t.map(name)), fixed = new Set(), at = new Map(), edge = (a, b) => a * 65536 + b;
  for (const l of loops) l.forEach((a, i) => { const [m, n] = [name(a), name(l[(i + 1) % l.length])]; fixed.add(edge(m, n)); fixed.add(edge(n, m)); });
  const enter = (f) => tris[f].forEach((a, i) => at.set(edge(a, tris[f][(i + 1) % 3]), f));
  tris.forEach((_, f) => enter(f));
  const turn = (a, b, c) => { const [p, q, r] = [points[a], points[b], points[c]]; return (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x); };
  const angle = (p, q, r) => { const [a, b, c] = [points[p], points[q], points[r]]; return Math.abs(Math.atan2((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x), (b.x - a.x) * (c.x - a.x) + (b.y - a.y) * (c.y - a.y))); };
  const settle = (open) => {
    for (let left = 200000; open.length && left; left--) {
      const [a, b] = open.pop();
      if (fixed.has(edge(a, b))) continue;
      const [f, g] = [at.get(edge(a, b)), at.get(edge(b, a))];
      if (f === undefined || g === undefined || f === g) continue;
      const c = tris[f].find((k) => k !== a && k !== b), d = tris[g].find((k) => k !== a && k !== b);
      if (c === d || angle(c, a, b) + angle(d, a, b) < Math.PI + 1e-7 || turn(c, a, d) < 1e-9 || turn(c, d, b) < 1e-9) continue;
      tris[f] = [c, a, d]; tris[g] = [c, d, b]; at.delete(edge(a, b)); at.delete(edge(b, a)); enter(f); enter(g);
      open.push([a, d], [d, b], [b, c], [c, a], [d, a], [b, d], [c, b], [a, c]);
    }
  };
  settle(tris.flatMap((t) => t.map((a, i) => [a, t[(i + 1) % 3]])));
  if (spacing) {
    const all = loops.flat(), [x0, x1, y0, y1] = [Math.min(...all.map((c) => c.x)), Math.max(...all.map((c) => c.x)), Math.min(...all.map((c) => c.y)), Math.max(...all.map((c) => c.y))];
    const far = (x, y) => Math.min(...loops.flatMap((l) => l.map((a, i) => { const b = l[(i + 1) % l.length], [dx, dy] = [b.x - a.x, b.y - a.y], u = Math.min(Math.max(((x - a.x) * dx + (y - a.y) * dy) / (dx * dx + dy * dy || 1), 0), 1); return Math.hypot(x - a.x - u * dx, y - a.y - u * dy); })));
    for (let j = 1, y = y0 + spacing * 0.6; y < y1; j++, y += spacing * 0.866) for (let x = x0 + spacing * (j % 2 ? 0.55 : 1.05); x < x1; x += spacing) {
      if (far(x, y) < spacing * 0.5) continue;
      const n = points.push({ x, y, q: lift(x, y) }) - 1, f = tris.findIndex(([a, b, c]) => turn(a, b, n) > 1e-9 && turn(b, c, n) > 1e-9 && turn(c, a, n) > 1e-9);
      if (f < 0) continue; // outside, or just on an edge
      const [a, b, c] = tris[f];
      tris[f] = [a, b, n]; tris.push([b, c, n], [c, a, n]);
      enter(f); enter(tris.length - 2); enter(tris.length - 1);
      settle([[a, b], [b, c], [c, a]]);
    }
  }
  return tris.map((t) => t.map((k) => points[k].q));
}

/** Covers each large flat face anew, from its outline alone: a drawing made of cuts and sums is full of splinters. */
function cover(tris, spacing) {
  const sides = new Map(), group = new Map(), out = [];
  for (const t of tris) for (let i = 0; i < 3; i++) sides.set(`${key(t.p[i])}|${key(t.p[(i + 1) % 3])}`, t);
  for (const t of tris) {
    if (group.has(t)) continue;
    const all = [t], normal = t.u; group.set(t, all);
    for (let k = 0; k < all.length; k++) for (let i = 0; i < 3 && !t.strip; i++) {
      const o = sides.get(`${key(all[k].p[(i + 1) % 3])}|${key(all[k].p[i])}`);
      if (o && !group.has(o) && !o.strip && o.stuff === t.stuff && dot(o.u, normal) > 1 - 1e-7 && Math.abs(dot(add(o.p[0], t.p[0], -1), normal)) < 0.003) { group.set(o, all); all.push(o); }
    }
    if (all.length < 6 && !spacing(all)) { out.push(...all); continue; }
    // The outline: sides that no other triangle of the face shares, as loops, the outer one first.
    const own = new Map(), place = new Map();
    for (const u of all) for (let i = 0; i < 3; i++) { own.set(`${key(u.p[i])}|${key(u.p[(i + 1) % 3])}`, 1); place.set(key(u.p[i]), u.p[i]); }
    const side = unit(cross(Math.abs(normal[2]) > 0.9 ? [0, 1, 0] : [0, 0, 1], normal)), over = cross(normal, side);
    const flat = (k) => { const q = place.get(k); return { q, x: dot(q, side), y: dot(q, over) }; };
    const next = new Map();
    for (const k of own.keys()) { const [a, b] = k.split('|'); if (a === b || own.has(`${b}|${a}`)) continue; if (!next.has(a)) next.set(a, []); next.get(a).push(b); }
    const loops = []; let plain = true;
    while (next.size) {
      const [start] = next.keys(), loop = []; let at = start, before = null;
      do {
        const list = next.get(at); if (!list) { plain = false; break; }
        // Where two loops touch, the way goes on along the one it is on: as far to the left as it can.
        let pick = 0;
        if (list.length > 1 && before) { const [o, c] = [flat(before), flat(at)], left = (k) => { const d = flat(k), [ux, uy, vx, vy] = [c.x - o.x, c.y - o.y, d.x - c.x, d.y - c.y]; return Math.atan2(ux * vy - uy * vx, ux * vx + uy * vy); }; pick = list.reduce((m, k, i) => (left(k) > left(list[m]) ? i : m), 0); }
        const to = list.splice(pick, 1)[0]; if (!list.length) next.delete(at);
        loop.push(flat(at)); before = at; at = to;
      } while (at !== start);
      loops.push(loop);
    }
    const area = (l) => l.reduce((n, a, i) => { const b = l[(i + 1) % l.length]; return n + (a.x * b.y - b.x * a.y) / 2; }, 0);
    loops.sort((a, b) => area(b) - area(a));
    if (!plain || !loops.length || loops.slice(1).some((l) => area(l) > 1e-3)) { if (all.length > 20) console.log('  a face of', all.length, 'has no plain outline', plain, loops.map((l) => l.length + ':' + area(l).toFixed(4)).join(' ').slice(0, 400)); out.push(...all); continue; }
    const turn = (a, b, c) => (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    const crosses = (a, b, c, d) => a !== c && a !== d && b !== c && b !== d && turn(a, b, c) * turn(a, b, d) <= 1e-12 && turn(c, d, a) * turn(c, d, b) <= 1e-12 && !(Math.max(a.x, b.x) < Math.min(c.x, d.x) || Math.max(c.x, d.x) < Math.min(a.x, b.x) || Math.max(a.y, b.y) < Math.min(c.y, d.y) || Math.max(c.y, d.y) < Math.min(a.y, b.y));
    // Each hole is joined to the outline by the shortest cut that touches nothing.
    let ring = loops[0]; const holes = loops.slice(1);
    while (holes.length) {
      const walls = [ring, ...holes].flatMap((l) => l.map((a, i) => [a, l[(i + 1) % l.length]]));
      let best = null;
      holes.forEach((h, n) => h.forEach((a, i) => ring.forEach((b, k) => { const l = Math.hypot(a.x - b.x, a.y - b.y); if ((!best || l < best.l) && !walls.some(([c, d]) => crosses(a, b, c, d))) best = { l, n, i, k }; })));
      if (!best) break;
      const h = holes.splice(best.n, 1)[0];
      ring = [...ring.slice(0, best.k + 1), ...h.slice(best.i), ...h.slice(0, best.i + 1), ...ring.slice(best.k)];
    }
    // Ears: three corners in a row with nothing inside, the least pointed ones first.
    const made = [];
    while (ring.length > 3) {
      let best = null;
      for (let i = 0; i < ring.length; i++) {
        const [a, b, c] = [ring[(i + ring.length - 1) % ring.length], ring[i], ring[(i + 1) % ring.length]], twice = turn(a, b, c);
        if (twice < 1e-6 || a.q === c.q) continue;
        const long = Math.max(Math.hypot(a.x - b.x, a.y - b.y), Math.hypot(c.x - b.x, c.y - b.y), Math.hypot(a.x - c.x, a.y - c.y)), good = twice / (long * long);
        if (best && good <= best.good) continue;
        if (ring.some((p) => p.q !== a.q && p.q !== b.q && p.q !== c.q && turn(a, b, p) > -1e-9 && turn(b, c, p) > -1e-9 && turn(c, a, p) > -1e-9)) continue;
        best = { i, good, t: [a, b, c] };
      }
      if (!best) {
        // Only corners on one line are left. The triangle without a surface goes when it is made even.
        const i = ring.findIndex((b, k) => { const [a, c] = [ring[(k + ring.length - 1) % ring.length], ring[(k + 1) % ring.length]]; return a.q !== c.q && Math.abs(turn(a, b, c)) < 1e-6; });
        if (i < 0) break;
        best = { i, t: [ring[(i + ring.length - 1) % ring.length], ring[i], ring[(i + 1) % ring.length]] };
      }
      made.push(best.t);
      ring.splice(best.i, 1);
    }
    if (ring.length > 3) { if (all.length > 20) console.log('  a face of', all.length, 'stays as it is'); out.push(...all); continue; }
    made.push(ring);
    const high = dot(t.p[0], normal), lift = (x, y) => [0, 1, 2].map((k) => side[k] * x + over[k] * y + normal[k] * high);
    out.push(...even(made, loops, spacing(all), lift).map((p) => ({ p, stuff: t.stuff, u: normal, area: size(facing(p)) })));
  }
  return out;
}

/** Two triangles of one flat face take the other diagonal of their four corners where that makes them less thin. */
function flip(tris) {
  for (let round = 0; round < 12; round++) {
    const sides = new Map(), done = new Set(); let changed = 0;
    tris.forEach((t, f) => { for (let i = 0; i < 3; i++) sides.set(`${key(t.p[i])}|${key(t.p[(i + 1) % 3])}`, [f, i]); });
    tris.forEach((t, f) => {
      if (done.has(f) || t.strip) return;
      for (let i = 0; i < 3; i++) {
        const [a, b, c] = [t.p[i], t.p[(i + 1) % 3], t.p[(i + 2) % 3]], other = sides.get(`${key(b)}|${key(a)}`);
        if (!other || done.has(other[0]) || other[0] === f) continue;
        const u = tris[other[0]], d = u.p[(other[1] + 2) % 3];
        if (u.strip || u.stuff !== t.stuff) continue;
        const n = t.u;
        if (dot(n, u.u) < 1 - 1e-6) continue;
        // The angles across from the edge: more than 180 degrees together, and the other diagonal is better.
        const angle = (p, q, r) => { const x = add(q, p, -1), y = add(r, p, -1); return Math.atan2(size(cross(x, y)), dot(x, y)); };
        if (angle(c, a, b) + angle(d, a, b) < Math.PI + 1e-3) continue;
        if (dot(cross(add(d, c, -1), add(b, c, -1)), n) < 1e-6 || dot(cross(add(d, c, -1), add(a, c, -1)), n) > -1e-6) continue;
        const [na, nb, nc, nd] = [t.n[i], t.n[(i + 1) % 3], t.n[(i + 2) % 3], u.n[(other[1] + 2) % 3]];
        t.p = [c, a, d]; t.n = [nc, na, nd]; u.p = [c, d, b]; u.n = [nc, nd, nb];
        done.add(f); done.add(other[0]); changed++;
        return;
      }
    });
    if (!changed) break;
  }
}

/** Halves long edges until none is longer than `limit` says for it. Both triangles at an edge see it alike, so there are no gaps. */
function refine(tris, limit) {
  for (let round = 0; round < 14; round++) {
    flip(tris);
    const next = []; let cut = false;
    const long = (a, b) => { const l = size(add(a, b, -1)); return l > limit(a, b) ? l : 0; };
    // The longest edge of each triangle first: that keeps them from getting thinner.
    const marks = new Set();
    for (const t of tris) { const ls = [0, 1, 2].map((i) => long(t.p[i], t.p[(i + 1) % 3])), i = ls.indexOf(Math.max(...ls)); if (ls[i]) marks.add([key(t.p[i]), key(t.p[(i + 1) % 3])].sort().join('|')); }
    for (const t of tris) {
      const m = [0, 1, 2].map((i) => marks.has([key(t.p[i]), key(t.p[(i + 1) % 3])].sort().join('|')));
      const count = m.filter(Boolean).length;
      if (!count) { next.push(t); continue; }
      cut = true;
      const mid = (i) => { const j = (i + 1) % 3; return [t.p[i].map((v, k) => (v + t.p[j][k]) / 2), unit(add(t.n[i], t.n[j]))]; };
      const c = [0, 1, 2].map((i) => [t.p[i], t.n[i]]), out = (a, b, d) => next.push({ ...t, p: [a[0], b[0], d[0]], n: [a[1], b[1], d[1]] });
      if (count === 3) { const [x, y, z] = [mid(0), mid(1), mid(2)]; out(c[0], x, z); out(x, c[1], y); out(z, y, c[2]); out(x, y, z); }
      else if (count === 1) { const i = m.indexOf(true), x = mid(i); out(c[i], x, c[(i + 2) % 3]); out(x, c[(i + 1) % 3], c[(i + 2) % 3]); }
      else { const i = m.indexOf(false), a = c[(i + 1) % 3], b = c[(i + 2) % 3], d = c[i], x = mid((i + 1) % 3), y = mid((i + 2) % 3); out(a, x, d); out(x, y, d); out(x, b, y); }
    }
    tris = next;
    if (!cut) break;
  }
  return tris;
}

const all = [];
/** Lid, wall with the gap behind it, and the corners of the outline as the enclosure of the source has them. */
const TOP = 8.3, WALL = 2.4, ROUND = 3, W = model.board.width, H = model.board.height;
/** How far inside the outline of the case a point lies, seen from above. */
const inside = ([x, y]) => { const r = ROUND, dx = Math.abs(x - W / 2) - (W / 2 + WALL - r), dy = Math.abs(y - H / 2) - (H / 2 + WALL - r); return r - Math.hypot(Math.max(dx, 0), Math.max(dy, 0)) - Math.min(Math.max(dx, dy), 0); };
const STUFFS = { case: 200, plunger: 201 };
for (const item of items) {
  if (item.kind === 'screw') continue; // seen from below only
  let tris = item.triangles.map(({ p, stuff }) => ({ p, stuff }));
  const name = item.part === undefined ? item.kind : parts[item.part].path;
  tris = weld(tris, 0.03);
  orient(tris);
  const outer = (p) => inside(p) < 0.5 || p[2] > TOP - 0.5;
  tris = cover(tris, (face) => ((item.kind === 'lid' || item.kind === 'base') && face.every((t) => t.p.every(outer)) ? 2.3 : 0));
  orient(tris);
  if (item.kind === 'lid') {
    breakEdges(tris, [0, 0, 1], TOP, 0.35, (p) => inside(p) > 0.6);
    breakEdges(tris, [0, 0, -1], 0, 0.16, (p, n) => inside(p) < 0.01);
    breakEdges(tris, [0, -1, 0], WALL, 0.25, (p) => p[0] > 10 && p[0] < 40 && p[2] > 0.1 && p[2] < 7);
  } else if (item.kind === 'base') {
    breakEdges(tris, [0, 0, 1], 0, 0.16, (p) => inside(p) < 0.01);
    breakEdges(tris, [0, -1, 0], WALL, 0.25, (p) => p[0] > 10 && p[0] < 40 && p[2] < -0.1 && p[2] > -6);
  } else if (item.kind === 'plunger') {
    breakEdges(tris, [0, 0, 1], TOP + 1, 0.3);
  }
  tris = weld(tris, 0.03);
  const gaps = openSides(tris).length;
  if (['lid', 'base', 'plunger'].includes(item.kind)) close(tris);
  smooth(tris);
  const closed = openSides(tris).length;
  if (item.kind === 'lid') {
    // The rim is cut in two steps of a printer's layer. It is shaded as the rounding that they stand for.
    for (const t of tris) t.p.forEach((p, i) => {
      const d = inside(p), up = p[2] - (TOP - 0.4);
      if (up < -0.01 || d > 0.42 || t.strip) return;
      const s = Math.min(Math.max((up + d) / 0.8, 0), 1) * Math.PI / 2, near = (v, half) => half + Math.max(Math.min(v - half, half + WALL - ROUND), -(half + WALL - ROUND));
      const out = unit([p[0] - near(p[0], W / 2), p[1] - near(p[1], H / 2), 0]);
      t.n[i] = unit([out[0] * Math.cos(s), out[1] * Math.cos(s), Math.sin(s)]);
    });
  }
  const well = (p) => p[2] > 4.9 && p[0] > 12 && p[0] < 38 && p[1] > 18 && p[1] < 34;
  if (['lid', 'base', 'plunger'].includes(item.kind)) tris = refine(tris, (a, b) => (well(a) && well(b) && Math.min(a[2], b[2]) < TOP - 0.5 ? 1.4 : outer(a) && outer(b) ? 2.6 : 1e9));
  if (name === 'oled') tris = refine(tris, (a, b) => (a[2] > 5 && b[2] > 5 ? 1.5 : 1e9));
  for (const t of tris) all.push({ ...t, stuff: item.kind === 'plunger' ? STUFFS.plunger : item.kind === 'lid' || item.kind === 'base' ? STUFFS.case : t.stuff, board: item.kind === 'board', moves: item.kind === 'plunger' });
  console.log(name, tris.length, 'open sides', gaps, closed, openSides(tris).length);
}

/** Keeps what can be seen from in front, from any side: the device is looked at from many directions, and what is in no
 *  picture is left out. The floor of the case stays, so that no light comes through it. */
function visible(tris) {
  const STEP = 0.07, SIZE = 1100, COUNT = 420, LOW = 0.12, seen = new Uint8Array(tris.length);
  const facings = tris.map((t) => facing(t.p)), flat = Float64Array.from(tris.flatMap((t) => t.p.flat()));
  const depth = new Float32Array(SIZE * SIZE), who = new Int32Array(SIZE * SIZE), mid = [W / 2, H / 2, 0];
  for (let i = 0; i < COUNT; i++) {
    const z = 1 - (1 - LOW) * (i + 0.5) / COUNT, turn = i * 2.399963, r = Math.sqrt(1 - z * z), back = [r * Math.cos(turn), r * Math.sin(turn), z];
    const side = unit(cross(Math.abs(z) > 0.95 ? [0, 1, 0] : [0, 0, 1], back)), over = cross(back, side);
    depth.fill(-1e9); who.fill(-1);
    for (let f = 0; f < tris.length; f++) {
      if (dot(facings[f], back) <= 0) continue;
      const q = [];
      for (let k = 0; k < 3; k++) { const p = [flat[9 * f + 3 * k] - mid[0], flat[9 * f + 3 * k + 1] - mid[1], flat[9 * f + 3 * k + 2]]; q.push(dot(p, side) / STEP + SIZE / 2, dot(p, over) / STEP + SIZE / 2, dot(p, back)); }
      const [ax, ay, az, bx, by, bz, cx, cy, cz] = q, twice = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
      if (twice < 1e-9) continue;
      const x0 = Math.max(Math.ceil(Math.min(ax, bx, cx)), 0), x1 = Math.min(Math.floor(Math.max(ax, bx, cx)), SIZE - 1), y0 = Math.max(Math.ceil(Math.min(ay, by, cy)), 0), y1 = Math.min(Math.floor(Math.max(ay, by, cy)), SIZE - 1);
      for (let y = y0; y <= y1; y++) for (let x = x0; x <= x1; x++) {
        const u = ((bx - x) * (cy - y) - (by - y) * (cx - x)) / twice, v = ((cx - x) * (ay - y) - (cy - y) * (ax - x)) / twice, w = 1 - u - v;
        if (u < 0 || v < 0 || w < 0) continue;
        const d = u * az + v * bz + w * cz, at = y * SIZE + x;
        if (d > depth[at]) (depth[at] = d), (who[at] = f);
      }
    }
    for (const f of who) if (f >= 0) seen[f] = 1;
  }
  const touched = new Set();
  tris.forEach((t, f) => { if (seen[f]) for (const p of t.p) touched.add(key(p)); });
  return tris.filter((t, f) => seen[f] || (t.stuff === STUFFS.case && t.u[2] < -0.99) || t.p.some((p) => touched.has(key(p))));
}

const whole = all.length, few = all.filter((t) => thin(t) < 0.01).length, shown = visible(all).filter((t) => thin(t) > 0.01 || t.stuff === STUFFS.case);
console.log('seen from outside', shown.length, 'of', whole, 'splinters', few, 'left', shown.filter((t) => thin(t) < 0.01).length);
all.length = 0;
for (const t of shown) all.push(t);

// Corners that are the same are one. Positions in units of 1/500 mm.
all.sort((a, b) => a.moves - b.moves);
const known = new Map(), corners = [], index = [];
for (const t of all) for (let i = 0; i < 3; i++) {
  const p = t.p[i].map((v) => Math.round(v * 500)), n = t.n[i].map((v) => Math.round(v * 127)), k = [...p, ...n, t.stuff, +t.moves].join(',');
  if (!known.has(k)) known.set(k, corners.push([p, n, t.stuff]) - 1);
  index.push(known.get(k));
}
const fixed = all.filter((t) => !t.moves).length * 3;
const head = Buffer.alloc(12); head.writeUInt32LE(corners.length, 0); head.writeUInt32LE(index.length, 4); head.writeUInt32LE(fixed, 8);
const places = Buffer.alloc(corners.length * 6), rest = Buffer.alloc(corners.length * 4), order = Buffer.alloc(index.length * 4);
corners.forEach(([p, n, stuff], i) => { p.forEach((v, k) => places.writeInt16LE(v, 6 * i + 2 * k)); n.forEach((v, k) => rest.writeInt8(v, 4 * i + k)); rest.writeUInt8(stuff, 4 * i + 3); });
index.forEach((v, i) => order.writeUInt32LE(v, 4 * i));
fs.writeFileSync(target, Buffer.concat([head, order, rest, places]));
console.log(corners.length, 'corners', index.length / 3, 'triangles', fs.statSync(target).size, 'bytes'); console.log(JSON.stringify(model.stuffs.map((s) => [s.rgb.join(' '), s.metal, s.rough, s.glows])));
