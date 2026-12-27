// What lies on the desk besides the car: a pencil, an eraser, strips of paper tape on the corners of the sheet, the star, the small stars
// that fly up, a clothes peg that holds a wheel, a USB-C plug and its cable. True sizes, millimetres; the desk is z = 0.

"use strict";

/** Numbers of their stuffs in car-stage.js. */
const STUFF = { paint: 54, wood: 55, lead: 56, tin: 57, rubber: 58, sleeve: 59, plug: 60, cable: 61, metal: 62, gold: 63, brick: 64, sage: 65, blue: 66, cream: 67, rose: 68, peg: 69, spring: 70 };

/** Triangles with the direction of each corner, its stuff, and how open to the room it is. */
class Shape {
  constructor() { Object.assign(this, { places: [], normals: [], stuffs: [], opens: [], index: [] }); }
  corner(p, n, stuff, open = 1) { this.places.push(...p); this.normals.push(...n); this.stuffs.push(stuff); this.opens.push(open); return this.stuffs.length - 1; }
  /** Rows of [place, direction, open] joined to a skin. */
  skin(rows, stuff, round = true) {
    const first = this.stuffs.length, wide = rows[0].length;
    for (const row of rows) for (const [p, n, o] of row) this.corner(p, n, stuff, o);
    for (let i = 0; i + 1 < rows.length; i++) for (let k = 0; k < (round ? wide : wide - 1); k++) { const [a, b] = [first + i * wide + k, first + i * wide + ((k + 1) % wide)]; this.index.push(a, b, b + wide, a, b + wide, a + wide); }
    return this;
  }
  /** A tube along points; `radius` may be a pair for a flat one, or say it for each point. */
  tube(path, radius, stuff, around = 12, flat = [0, 0, 1]) {
    const rows = path.map((p, i) => {
      const r = typeof radius === "function" ? radius(i) : radius, [wide, thin] = Array.isArray(r) ? r : [r, r];
      const along = V3.unit(V3.add(path[Math.min(i + 1, path.length - 1)], path[Math.max(i - 1, 0)], -1)), side = V3.unit(V3.cross(along, Math.abs(V3.dot(along, flat)) > 0.95 ? [1, 0, 0] : flat)), up = V3.cross(side, along);
      return Array.from({ length: around }, (_, k) => { const [c, s] = [Math.cos((2 * Math.PI * k) / around), Math.sin((2 * Math.PI * k) / around)], n = V3.unit(V3.add(V3.add([0, 0, 0], side, c / wide), up, s / thin)); return [V3.add(V3.add(p, side, wide * c), up, thin * s), n, 0.72 + 0.28 * n[2]]; });
    });
    return this.skin(rows, stuff);
  }
  /** Turned by `a` around z, then moved. */
  put(a, [x, y, z]) {
    const [c, s] = [Math.cos(a), Math.sin(a)];
    for (const [list, moves] of [[this.places, 1], [this.normals, 0]]) for (let i = 0; i < list.length; i += 3) { const [u, v, w] = [list[i], list[i + 1], list[i + 2]]; list[i] = c * u - s * v + moves * x; list[i + 1] = s * u + c * v + moves * y; list[i + 2] = w + moves * z; }
    return this;
  }
}

/** The outline of a rectangle with round corners pulled up through levels [grow, z, tilt], closed on top. */
function slab(shape, width, height, radius, levels, stuff) {
  const outline = (grow) => {
    const out = [], [w, h, r] = [width / 2 + grow, height / 2 + grow, Math.max(radius + grow, 0.05)];
    for (let q = 0; q < 4; q++) { const [cx, cy] = [(q === 0 || q === 3 ? 1 : -1) * (w - r), (q < 2 ? 1 : -1) * (h - r)]; for (let i = 0; i <= 6; i++) { const t = ((q + i / 6) * Math.PI) / 2; out.push([cx + r * Math.cos(t), cy + r * Math.sin(t), Math.cos(t), Math.sin(t)]); } }
    return out;
  };
  const rows = levels.map(([grow, z, tilt, open = 1]) => outline(grow).map(([x, y, nx, ny]) => [[x, y, z], [nx * Math.cos(tilt), ny * Math.cos(tilt), Math.sin(tilt)], open]));
  shape.skin(rows, stuff);
  const [grow, z] = levels.at(-1), middle = shape.corner([0, 0, z], [0, 0, 1], stuff), ring = outline(grow).map(([x, y]) => shape.corner([x, y, z], [0, 0, 1], stuff));
  ring.forEach((a, i) => shape.index.push(middle, a, ring[(i + 1) % ring.length]));
  return shape;
}

/** A pencil as everybody knows it: six sides, 7 mm, 175 mm long, from its point at 0, 0 along x. */
function pencil() {
  const s = new Shape(), r = 3.65, side = (k) => (k * Math.PI) / 3 + Math.PI / 6, z = r * Math.cos(Math.PI / 6), open = (t) => 0.62 + 0.38 * Math.sin(t);
  for (let k = 0; k < 6; k++) {
    const [a, b, m] = [side(k), side(k + 1), side(k + 0.5)], n = [0, Math.cos(m), Math.sin(m)], at = (x, t) => [x, r * Math.cos(t), z + r * Math.sin(t)], lean = (t) => V3.unit(V3.add(n, [0, Math.cos(t), Math.sin(t)], 0.55));
    const row = (x, cut) => [[at(x, a), lean(a), open(a)], [V3.add(V3.mix(at(x, a), at(x, b), 0.5), [cut, 0, 0]), n, open(m)], [at(x, b), lean(b), open(b)]];
    s.skin([row(22, -1.6), row(160, 0)], STUFF.paint, false);
  }
  const cone = (x0, r0, x1, r1, stuff) => { const slope = (r1 - r0) / (x1 - x0), row = (x, q) => Array.from({ length: 24 }, (_, k) => { const t = (k * Math.PI) / 12; return [[x, q * Math.cos(t), z + q * Math.sin(t)], V3.unit([-slope, Math.cos(t), Math.sin(t)]), open(t)]; }); s.skin([row(x0, r0), row(x1, r1)], stuff); };
  cone(0, 0.25, 5, 1.0, STUFF.lead);
  cone(5, 1.0, 21.8, 3.5, STUFF.wood);
  for (let i = 0; i < 6; i++) cone(160 + i * 2, i % 2 ? 3.7 : 3.9, 162 + i * 2, i % 2 ? 3.9 : 3.7, STUFF.tin);
  cone(172, 3.4, 178, 3.4, STUFF.rubber); cone(178, 3.4, 180, 2.2, STUFF.rubber); cone(180, 2.2, 180.4, 0, STUFF.rubber);
  return s;
}

/** An eraser in its paper sleeve, used on one corner: 43 x 18 x 11 mm. */
function eraser() {
  const s = new Shape();
  slab(s, 43, 17.6, 2.4, [[-0.8, 0, -0.8, 0.4], [0, 1, 0, 0.6], [0, 9.4, 0, 1], [-0.5, 10.5, 0.8, 1], [-1.6, 11, 1.45, 1]], STUFF.rubber);
  const sleeve = slab(new Shape(), 28, 18.3, 0.5, [[0, 0.05, 0, 0.5], [0, 10.9, 0, 1], [-0.3, 11.35, 0.8, 1], [-0.6, 11.4, 1.5, 1]], STUFF.sleeve).put(0, [6.5, 0, 0]), first = s.stuffs.length;
  for (const k of ["places", "normals", "stuffs", "opens"]) for (const v of sleeve[k]) s[k].push(v);
  for (const v of sleeve.index) s.index.push(v + first);
  return s;
}

/** A strip of paper tape, its ends torn. */
function tape(long, wide, stuff) {
  const s = new Shape(), n = 9, up = [0, 0, 1];
  const edge = (x, sign) => Array.from({ length: n }, (_, i) => [[x + sign * (i % 2 ? 0.9 : 0), -wide / 2 + (wide * i) / (n - 1), 0.32], up, 1]);
  return s.skin([edge(-long / 2, 1), edge(-long / 2 + 3, 0), edge(long / 2 - 3, 0), edge(long / 2, -1)], stuff, false);
}

/** A star cut out of paper and folded along its rays: flat, but one half of each ray faces a little to the other side. */
function paperStar(radius, stuff, fold = 0.2, round = 0.07) {
  const s = new Shape(), at = (k, r) => [r * Math.cos((k * Math.PI) / 5), r * Math.sin((k * Math.PI) / 5)], inner = radius * 0.5;
  for (let k = 0; k < 10; k++) {
    const [a, b] = k % 2 ? [at(k, inner), at(k + 1, radius)] : [at(k, radius), at(k + 1, inner)], m = ((k + 0.5) * Math.PI) / 5, side = (k % 2 ? -1 : 1) * fold, n = V3.unit([-Math.sin(m) * side + Math.cos(m) * 0.05, Math.cos(m) * side + Math.sin(m) * 0.05, 1]);
    // The tips are cut round.
    const [tip, foot] = k % 2 ? [b, a] : [a, b], cut = V3.mix(tip, foot, round * 1.4), blunt = tip.map((v) => v * (1 - round * 0.8));
    const [o, p, q, r] = [[0, 0], blunt, cut, foot].map(([x, y]) => s.corner([x, y, 0], n, stuff));
    s.index.push(o, p, q, o, q, r);
  }
  return s;
}

/** A wooden clothes peg, 72 mm long: two legs, a spring. Its mouth is at the origin, open by `gap`; it lies along x. */
function peg(gap = 26) {
  const s = new Shape(), leg = (side) => {
    const rows = [], w = 4.6, outer = [[0, 3], [3, 4.4], [30, 6.2], [52, 5.2], [72, 4.0]];
    for (const [x, h] of outer) { const spread = side * (gap / 2 * Math.max(0, 1 - x / 40) + Math.max(0, x - 40) * 0.12); rows.push([[x, spread, -w, 0.7], [x, spread, w, 1], [x, spread + side * h, w, 1], [x, spread + side * h, -w, 0.7]]); }
    const out = [];
    for (let k = 0; k < 4; k++) { const j = (k + 1) % 4, n = [[0, -side, 0], [0, 0, 1], [0, side, 0], [0, 0, -1]][k]; out.push(rows.map((r) => [r[k], r[j]].map(([x, y, z, o]) => [[x, y, z], n, o]))); }
    for (const face of out) s.skin(face, STUFF.peg, false);
    for (const r of [rows[0], rows.at(-1)]) { const n = [r === rows[0] ? -1 : 1, 0, 0], [a, b, c, d] = r.map(([x, y, z, o]) => s.corner([x, y, z], n, STUFF.peg, o)); s.index.push(a, b, c, a, c, d); }
  };
  leg(1); leg(-1);
  for (let i = 0; i < 4; i++) { const way = []; for (let k = 0; k <= 16; k++) { const t = (k * Math.PI) / 8; way.push([40 + 4.4 * Math.cos(t), (gap ? 1.5 : 0) + 4.4 * Math.sin(t) * 0.8, -3.6 + i * 2.4]); } s.tube(way, 0.8, STUFF.spring, 6); }
  return s;
}

/** The plug of a USB-C cable: its mouth at the origin, its back towards +x. */
function plug() {
  const s = new Shape(), lie = (part) => {
    for (const list of [part.places, part.normals]) for (let i = 0; i < list.length; i += 3) { const [x, y, z] = [list[i], list[i + 1], list[i + 2]]; list[i] = -z; list[i + 1] = x; list[i + 2] = y; }
    const first = s.stuffs.length;
    for (const k of ["places", "normals", "stuffs", "opens"]) for (const v of part[k]) s[k].push(v);
    for (const v of part.index) s.index.push(v + first);
  };
  lie(slab(new Shape(), 8.3, 2.5, 1.2, [[0, 0, 0], [0, 6.3, 0], [-0.1, 6.5, 0.8], [-0.3, 6.6, Math.PI / 2]], STUFF.metal));
  lie(slab(new Shape(), 11.6, 6.2, 2.6, [[-3.08, -21.4, -1.57], [-1.7, -21.4, -1.33], [-0.8, -21, -0.86], [-0.2, -20.2, -0.4], [0, -19, 0], [0, -1.2, 0], [-0.4, -0.2, 0.7], [-1.0, 0, 1.57]], STUFF.plug));
  return s;
}

/** Points made smooth, without loops where they lie close together (Catmull and Rom's curve, its time by the root of the distance). */
function smoothWay(points, steps = 9) {
  const way = [], P = [V3.add(points[0], V3.add(points[0], points[1], -1), 0.5), ...points, V3.add(points.at(-1), V3.add(points.at(-1), points.at(-2), -1), 0.5)];
  for (let i = 1; i + 2 < P.length; i++) {
    const q = P.slice(i - 1, i + 3), t = [0];
    for (let k = 1; k < 4; k++) t.push(t[k - 1] + Math.sqrt(Math.max(Math.hypot(...V3.add(q[k], q[k - 1], -1)), 1e-3)));
    const between = (a, b, ta, tb, u) => V3.mix(a, b, (u - ta) / (tb - ta));
    for (let k = 0; k < steps; k++) {
      const u = t[1] + ((t[2] - t[1]) * k) / steps, a = between(q[0], q[1], t[0], t[1], u), b = between(q[1], q[2], t[1], t[2], u), c = between(q[2], q[3], t[2], t[3], u);
      way.push(between(between(a, b, t[0], t[2], u), between(b, c, t[1], t[3], u), t[1], t[2], u));
    }
  }
  way.push(points.at(-1));
  return way;
}
/** The cable along a way; behind the plug a sleeve keeps it from kinking. */
const cable = (way) => new Shape().tube(way, (i) => (i < 8 ? 1.75 + 1.05 * (1 - i / 8) : 1.75), STUFF.cable, 12);
