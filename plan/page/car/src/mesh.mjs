// Small tools for bodies made of triangles. A triangle is { p: three places, n: three directions, m: its stuff, g: what it moves with }.

export const add = (a, b, s = 1) => [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s];
export const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const size = (a) => Math.hypot(...a);
export const unit = (a) => { const l = size(a) || 1; return a.map((v) => v / l); };
export const mix = (a, b, s) => a.map((v, i) => v + (b[i] - v) * s);
const key = (p) => p.map((v) => Math.round(v * 500)).join(',');
const facing = (p) => cross(add(p[1], p[0], -1), add(p[2], p[0], -1));

/** A triangle whose corners say where it faces: turned if it is the wrong way round. */
export function tri(out, a, b, c, na, nb, nc, m, g) {
  const f = cross(add(b, a, -1), add(c, a, -1));
  if (size(f) < 1e-9) return;
  if (dot(f, add(add(na, nb), nc)) < 0) out.push({ p: [a, c, b], n: [na, nc, nb], m, g });
  else out.push({ p: [a, b, c], n: [na, nb, nc], m, g });
}

/** Rows of [place, direction] joined to a skin. */
export function skin(out, rows, m, g = 0, round = true) {
  const wide = rows[0].length;
  for (let i = 0; i + 1 < rows.length; i++) for (let k = 0; k < (round ? wide : wide - 1); k++) {
    const j = (k + 1) % wide, [a, b, c, d] = [rows[i][k], rows[i][j], rows[i + 1][j], rows[i + 1][k]];
    tri(out, a[0], b[0], c[0], a[1], b[1], c[1], m, g);
    tri(out, a[0], c[0], d[0], a[1], c[1], d[1], m, g);
  }
  return out;
}

/** Turns a profile [radius, height] around an axis. Neighbours that meet by less than 40 degrees look round. `axis`: 0, 1, 2. */
export function turn(out, profile, m, { axis = 2, at = [0, 0, 0], around = 32, g = 0, from = 0, crease = 40 } = {}) {
  const [i1, i2] = [(axis + 1) % 3, (axis + 2) % 3], seg = [];
  for (let i = 0; i + 1 < profile.length; i++) { const [a, b] = [profile[i], profile[i + 1]], l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1; seg.push([(b[1] - a[1]) / l, -(b[0] - a[0]) / l]); }
  const soft = Math.cos((crease * Math.PI) / 180);
  const mean = (a, b) => { const s = [a[0] + b[0], a[1] + b[1]], l = Math.hypot(...s) || 1; return [s[0] / l, s[1] / l]; };
  const row = ([r, h], n) => Array.from({ length: around }, (_, k) => {
    const t = from + (2 * Math.PI * k) / around, [c, s] = [Math.cos(t), Math.sin(t)], p = [0, 0, 0], d = [0, 0, 0];
    p[i1] = at[i1] + r * c; p[i2] = at[i2] + r * s; p[axis] = at[axis] + h;
    d[i1] = n[0] * c; d[i2] = n[0] * s; d[axis] = n[1];
    return [p, d];
  });
  seg.forEach((n, i) => {
    const before = seg[i - 1], after = seg[i + 1];
    const a = before && before[0] * n[0] + before[1] * n[1] > soft ? mean(before, n) : n, b = after && after[0] * n[0] + after[1] * n[1] > soft ? mean(after, n) : n;
    skin(out, [row(profile[i], a), row(profile[i + 1], b)], m, g);
  });
  return out;
}

/** A quarter of a circle or less in a profile, degrees. */
export const arc = (x, y, r, a, b, steps = 5) => Array.from({ length: steps + 1 }, (_, i) => { const t = ((a + ((b - a) * i) / steps) * Math.PI) / 180; return [x + r * Math.cos(t), y + r * Math.sin(t)]; });

/** A box whose edges are broken by `r` and look round. */
export function box(out, [x0, y0, z0], [x1, y1, z1], r, m, g = 0) {
  const lo = [x0, y0, z0], hi = [x1, y1, z1];
  // Each corner of the box has three points, one on each of its faces.
  const at = (s, face) => [0, 1, 2].map((k) => { const v = s[k] ? hi[k] : lo[k]; return k === face ? v : v + (s[k] ? -r : r); });
  const dir = (s, face) => [0, 1, 2].map((k) => (k === face ? (s[k] ? 1 : -1) : 0));
  for (let f = 0; f < 3; f++) for (const side of [0, 1]) {
    const [u, v] = [(f + 1) % 3, (f + 2) % 3], corner = (a, b) => { const s = [0, 0, 0]; s[f] = side; s[u] = a; s[v] = b; return s; };
    const q = [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)], n = dir(q[0], f), p = q.map((s) => at(s, f));
    tri(out, p[0], p[1], p[2], n, n, n, m, g); tri(out, p[0], p[2], p[3], n, n, n, m, g);
  }
  if (r > 0) {
    for (let e = 0; e < 3; e++) { // edges along axis e
      const [u, v] = [(e + 1) % 3, (e + 2) % 3];
      for (const a of [0, 1]) for (const b of [0, 1]) {
        const s0 = [0, 0, 0], s1 = [0, 0, 0]; s0[e] = 0; s1[e] = 1; s0[u] = s1[u] = a; s0[v] = s1[v] = b;
        const [p, q, t, w] = [at(s0, u), at(s1, u), at(s1, v), at(s0, v)], [nu, nv] = [dir(s0, u), dir(s0, v)];
        tri(out, p, q, t, nu, nu, nv, m, g); tri(out, p, t, w, nu, nv, nv, m, g);
      }
    }
    for (let i = 0; i < 8; i++) { const s = [i & 1, (i >> 1) & 1, (i >> 2) & 1]; tri(out, at(s, 0), at(s, 1), at(s, 2), dir(s, 0), dir(s, 1), dir(s, 2), m, g); }
  }
  return out;
}

/** The outline of a rectangle with round corners, anticlockwise: [x, y]. */
export function rounded(w, h, r, steps = 6, at = [0, 0]) {
  const out = [];
  for (let q = 0; q < 4; q++) {
    const [cx, cy] = [(q === 0 || q === 3 ? 1 : -1) * (w / 2 - r), (q < 2 ? 1 : -1) * (h / 2 - r)];
    for (let i = 0; i <= steps; i++) { const t = ((q + i / steps) * Math.PI) / 2; out.push([at[0] + cx + r * Math.cos(t), at[1] + cy + r * Math.sin(t)]); }
  }
  return out;
}

/** Triangles of a plain outline (anticlockwise), ears first cut where they are least pointed. */
export function cover(outline) {
  const ring = outline.map((p, i) => i), out = [], P = outline;
  const twice = (a, b, c) => (P[b][0] - P[a][0]) * (P[c][1] - P[a][1]) - (P[b][1] - P[a][1]) * (P[c][0] - P[a][0]);
  while (ring.length > 3) {
    let best = null;
    for (let i = 0; i < ring.length; i++) {
      const [a, b, c] = [ring[(i + ring.length - 1) % ring.length], ring[i], ring[(i + 1) % ring.length]], t = twice(a, b, c);
      if (t < 1e-9) continue;
      const long = Math.max(Math.hypot(P[a][0] - P[b][0], P[a][1] - P[b][1]), Math.hypot(P[c][0] - P[b][0], P[c][1] - P[b][1]), Math.hypot(P[a][0] - P[c][0], P[a][1] - P[c][1])), good = t / (long * long);
      if (best && good <= best.good) continue;
      if (ring.some((k) => k !== a && k !== b && k !== c && twice(a, b, k) > -1e-9 && twice(b, c, k) > -1e-9 && twice(c, a, k) > -1e-9)) continue;
      best = { i, good, t: [a, b, c] };
    }
    if (!best) break;
    out.push(best.t); ring.splice(best.i, 1);
  }
  if (ring.length === 3) out.push(ring);
  return out;
}

/** An outline [u, v] pulled along `axis` from a to b, its edges broken by r. Corners below 40 degrees look round. */
export function extrude(out, outline, axis, a, b, r, m, { g = 0, crease = 40, ends = [true, true] } = {}) {
  const [iu, iv] = [(axis + 1) % 3, (axis + 2) % 3], n = outline.length, soft = Math.cos((crease * Math.PI) / 180);
  const P = (u, v, w) => { const p = [0, 0, 0]; p[iu] = u; p[iv] = v; p[axis] = w; return p; };
  const seg = outline.map((p, i) => { const q = outline[(i + 1) % n], l = Math.hypot(q[0] - p[0], q[1] - p[1]) || 1; return [(q[1] - p[1]) / l, -(q[0] - p[0]) / l]; });
  const mean = (s, t) => { const v = [s[0] + t[0], s[1] + t[1]], l = Math.hypot(...v) || 1; return [v[0] / l, v[1] / l]; };
  // The outline a little smaller, for the broken edge.
  const inner = outline.map((p, i) => { const s = seg[(i + n - 1) % n], t = seg[i], d = mean(s, t), k = r / Math.max(d[0] * t[0] + d[1] * t[1], 0.35); return [p[0] - d[0] * k, p[1] - d[1] * k]; });
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n, before = seg[(i + n - 1) % n], after = seg[j], t = seg[i];
    const na = before[0] * t[0] + before[1] * t[1] > soft ? mean(before, t) : t, nb = after[0] * t[0] + after[1] * t[1] > soft ? mean(after, t) : t;
    const [da, db] = [P(...na, 0), P(...nb, 0)], [p, q] = [outline[i], outline[j]], [pi, qi] = [inner[i], inner[j]];
    skin(out, [[[P(...p, a + (ends[0] ? r : 0)), da], [P(...q, a + (ends[0] ? r : 0)), db]], [[P(...p, b - (ends[1] ? r : 0)), da], [P(...q, b - (ends[1] ? r : 0)), db]]], m, g, false);
    if (r > 0) for (const [k, w, s] of [[0, a, -1], [1, b, 1]]) if (ends[k]) skin(out, [[[P(...p, w - s * r), da], [P(...q, w - s * r), db]], [[P(...pi, w), P(0, 0, s)], [P(...qi, w), P(0, 0, s)]]], m, g, false);
  }
  const faces = cover(inner);
  for (const [k, w, s] of [[0, a, -1], [1, b, 1]]) if (ends[k]) for (const t of faces) tri(out, ...t.map((i) => P(...inner[i], w)), P(0, 0, s), P(0, 0, s), P(0, 0, s), m, g);
  return out;
}

/** Points made smooth: the way through them, `steps` pieces between two of them. */
export function smoothWay(points, steps = 8) {
  const way = [];
  for (let i = 0; i + 1 < points.length; i++) {
    const [a, b, c, d] = [points[Math.max(i - 1, 0)], points[i], points[i + 1], points[Math.min(i + 2, points.length - 1)]];
    for (let k = 0; k < steps; k++) { const t = k / steps, t2 = t * t, t3 = t2 * t; way.push([0, 1, 2].map((j) => 0.5 * (2 * b[j] + (c[j] - a[j]) * t + (2 * a[j] - 5 * b[j] + 4 * c[j] - d[j]) * t2 + (3 * b[j] - a[j] - 3 * c[j] + d[j]) * t3))); }
  }
  way.push(points.at(-1));
  return way;
}

/** A section pulled along a way. `section`: [side, over, nSide, nOver]; `side`: what the section's first axis lies along, or nothing
 *  for a round wire. */
export function sweep(out, way, section, m, { g = 0, side = null, closed = false, caps = true } = {}) {
  let last = null;
  const rows = way.map((p, i) => {
    const n = way.length, along = unit(add(closed ? way[(i + 1) % n] : way[Math.min(i + 1, n - 1)], closed ? way[(i + n - 1) % n] : way[Math.max(i - 1, 0)], -1));
    let s = side ?? last ?? unit(cross(along, Math.abs(along[2]) > 0.8 ? [1, 0, 0] : [0, 0, 1]));
    s = unit(add(s, along, -dot(s, along))); last = s;
    const o = cross(s, along);
    return section.map(([a, b, na, nb]) => [add(add(p, s, a), o, b), unit(add(add([0, 0, 0], s, na), o, nb))]);
  });
  if (closed) rows.push(rows[0]);
  skin(out, rows, m, g);
  if (caps && !closed) for (const [row, p, q] of [[rows[0], way[0], way[1]], [rows.at(-1), way.at(-1), way.at(-2)]]) {
    const n = unit(add(p, q, -1)), flat = row.map(([v]) => v);
    for (let i = 1; i + 1 < flat.length; i++) tri(out, flat[0], flat[i], flat[i + 1], n, n, n, m, g);
  }
  return out;
}
export const circle = (r, around = 10) => Array.from({ length: around }, (_, k) => { const t = (2 * Math.PI * k) / around, [c, s] = [Math.cos(t), Math.sin(t)]; return [r * c, r * s, c, s]; });
/** A band `wide` and `thick`, its edges round. */
export function band(wide, thick, r = Math.min(wide, thick) * 0.35) {
  const out = [], [w, h] = [wide / 2, thick / 2];
  for (const [sx, sy, a] of [[1, 1, 0], [-1, 1, 90], [-1, -1, 180], [1, -1, 270]]) for (const d of [0, 45, 90]) { const t = ((a + d) * Math.PI) / 180, [c, s] = [Math.cos(t), Math.sin(t)]; out.push([sx * (w - r) + r * c, sy * (h - r) + r * s, c, s]); }
  return out;
}

/** Moves everything: f(place) for places, d(direction) for directions. */
export const move = (tris, f, d = (n) => n) => tris.map((t) => ({ ...t, p: t.p.map(f), n: t.n.map(d) }));
/** The same, mirrored at x = at: triangles are turned so that they face outwards again. */
export const mirror = (tris, at) => tris.map((t) => { const p = t.p.map(([x, y, z]) => [2 * at - x, y, z]), n = t.n.map(([x, y, z]) => [-x, y, z]); return { ...t, p: [p[0], p[2], p[1]], n: [n[0], n[2], n[1]] }; });

/** Directions for triangles that have none: faces that meet by less than 38 degrees look round, weighed by their size. */
export function shade(tris, crease = 38) {
  const near = new Map(), limit = Math.cos((crease * Math.PI) / 180), f = tris.map((t) => { const n = facing(t.p); return { u: unit(n), area: size(n) }; });
  tris.forEach((t, i) => t.p.forEach((p) => { const k = key(p); if (!near.has(k)) near.set(k, []); near.get(k).push(i); }));
  tris.forEach((t, i) => { t.n = t.p.map((p) => { let n = [0, 0, 0]; for (const j of near.get(key(p))) if (dot(f[j].u, f[i].u) >= limit) n = add(n, f[j].u, f[j].area ** 1.5 + 1e-9); return size(n) > 1e-12 ? unit(n) : f[i].u; }); });
  return tris;
}

/** Halves long edges until none is longer than `limit`: for the light, which is worked out at corners. */
export function refine(tris, limit) {
  const far = typeof limit === 'function' ? limit : () => limit;
  for (let round = 0; round < 12; round++) {
    const marks = new Set(), next = []; let cut = false;
    const name = (a, b) => [key(a), key(b)].sort().join('|');
    for (const t of tris) { const ls = [0, 1, 2].map((i) => { const [a, b] = [t.p[i], t.p[(i + 1) % 3]], l = size(add(a, b, -1)); return l > far(a, b, t) ? l : 0; }), i = ls.indexOf(Math.max(...ls)); if (ls[i]) marks.add(name(t.p[i], t.p[(i + 1) % 3])); }
    for (const t of tris) {
      const is = [0, 1, 2].map((i) => marks.has(name(t.p[i], t.p[(i + 1) % 3]))), count = is.filter(Boolean).length;
      if (!count) { next.push(t); continue; }
      cut = true;
      const mid = (i) => { const j = (i + 1) % 3; return [mix(t.p[i], t.p[j], 0.5), unit(add(t.n[i], t.n[j]))]; }, c = [0, 1, 2].map((i) => [t.p[i], t.n[i]]);
      const put = (a, b, d) => next.push({ ...t, p: [a[0], b[0], d[0]], n: [a[1], b[1], d[1]] });
      if (count === 3) { const [x, y, z] = [mid(0), mid(1), mid(2)]; put(c[0], x, z); put(x, c[1], y); put(z, y, c[2]); put(x, y, z); }
      else if (count === 1) { const i = is.indexOf(true), x = mid(i); put(c[i], x, c[(i + 2) % 3]); put(x, c[(i + 1) % 3], c[(i + 2) % 3]); }
      else { const i = is.indexOf(false), a = c[(i + 1) % 3], b = c[(i + 2) % 3], d = c[i], x = mid((i + 1) % 3), y = mid((i + 2) % 3); put(a, x, d); put(x, y, d); put(x, b, y); }
    }
    tris = next;
    if (!cut) break;
  }
  return tris;
}
