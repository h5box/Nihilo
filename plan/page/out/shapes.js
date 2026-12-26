// What stands around the device: plug and cable, a tea cup and a pencil on the desk, a switch on the wall, two eggs in the
// fridge. Their sizes are those of the real things, because they are there to tell how large the device is.
// Millimetres; the surface on which everything lies or hangs is z = 0, the device lies around the origin.

"use strict";

/** Numbers of the materials in stage.js. Those below 20 come with the device. */
const STUFF = { case: 20, plunger: 21, plug: 22, cable: 23, metal: 24, china: 25, tea: 26, paint: 27, wood: 28, lead: 29, tin: 30, rubber: 31,
  plate: 32, rocker: 33, egg: 34 };

const V = {
  add: (a, b, s = 1) => [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s],
  dot: (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2],
  cross: (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]],
  unit: (a) => { const l = Math.hypot(...a) || 1; return a.map((v) => v / l); },
  mix: (a, b, s) => a.map((v, i) => v + (b[i] - v) * s),
};

/** Triangles with the direction of each corner. */
class Shape {
  constructor() {
    this.places = [];
    this.normals = [];
    this.stuffs = [];
    this.index = [];
  }
  corner(p, n, stuff) {
    this.places.push(...p);
    this.normals.push(...n);
    this.stuffs.push(stuff);
    return this.stuffs.length - 1;
  }
  /** Rows of points with their directions, joined to a skin. `round`: the last point of a row meets the first. */
  skin(rows, stuff, round = true) {
    const first = this.stuffs.length, wide = rows[0].length;
    for (const row of rows) for (const [p, n] of row) this.corner(p, n, stuff);
    for (let i = 0; i + 1 < rows.length; i++) {
      for (let k = 0; k < (round ? wide : wide - 1); k++) {
        const [a, b] = [first + i * wide + k, first + i * wide + ((k + 1) % wide)];
        this.index.push(a, b, b + wide, a, b + wide, a + wide);
      }
    }
    return this;
  }
  /** Turns a profile around z: [radius, height] from the outside bottom on, corners rounded by who gives more points. */
  turn(profile, stuff, around = 48, at = [0, 0, 0]) {
    const rows = profile.map(([r, z], i) => {
      const [a, b] = [profile[Math.max(i - 1, 0)], profile[Math.min(i + 1, profile.length - 1)]];
      const n = V.unit([b[1] - a[1], -(b[0] - a[0]), 0]);
      return Array.from({ length: around }, (_, k) => {
        const [c, s] = [Math.cos((2 * Math.PI * k) / around), Math.sin((2 * Math.PI * k) / around)];
        return [[at[0] + r * c, at[1] + r * s, at[2] + z], [n[0] * c, n[0] * s, n[1]]];
      });
    });
    return this.skin(rows, stuff);
  }
  /** A tube along points; `radius` may be a pair for a flat one, whose wide side lies along `flat`, or say it for each point. */
  tube(path, radius, stuff, around = 12, flat = [0, 0, 1]) {
    const rows = path.map((p, i) => {
      const r = typeof radius === "function" ? radius(i) : radius, [wide, thin] = Array.isArray(r) ? r : [r, r];
      const along = V.unit(V.add(path[Math.min(i + 1, path.length - 1)], path[Math.max(i - 1, 0)], -1));
      const side = V.unit(V.cross(along, flat)), up = V.cross(side, along);
      return Array.from({ length: around }, (_, k) => {
        const [c, s] = [Math.cos((2 * Math.PI * k) / around), Math.sin((2 * Math.PI * k) / around)];
        return [V.add(V.add(p, side, wide * c), up, thin * s), V.unit(V.add(V.add([0, 0, 0], side, c / wide), up, s / thin))];
      });
    });
    return this.skin(rows, stuff);
  }
  /** Turned by `a` around z, then moved. */
  put(a, [x, y, z]) {
    const [c, s] = [Math.cos(a), Math.sin(a)];
    for (const [list, moves] of [[this.places, 1], [this.normals, 0]]) {
      for (let i = 0; i < list.length; i += 3) {
        const [u, v, w] = [list[i], list[i + 1], list[i + 2]];
        list[i] = c * u - s * v + moves * x;
        list[i + 1] = s * u + c * v + moves * y;
        list[i + 2] = w + moves * z;
      }
    }
    return this;
  }
  /** Turns each triangle so that it faces where its corners say; what faces away is not drawn. */
  outward() {
    const { places, normals, index } = this;
    for (let i = 0; i < index.length; i += 3) {
      const [a, b, c] = [0, 1, 2].map((k) => places.slice(3 * index[i + k], 3 * index[i + k] + 3)), n = V.cross(V.add(b, a, -1), V.add(c, a, -1));
      let along = 0;
      for (let k = 0; k < 3; k++) for (let j = 0; j < 3; j++) along += n[j] * normals[3 * index[i + k] + j];
      if (along < 0) [index[i + 1], index[i + 2]] = [index[i + 2], index[i + 1]];
    }
    return this;
  }
  add(other) {
    const first = this.stuffs.length;
    for (const v of other.places) this.places.push(v);
    for (const v of other.normals) this.normals.push(v);
    for (const v of other.stuffs) this.stuffs.push(v);
    for (const v of other.index) this.index.push(v + first);
    return this;
  }
}

/** A quarter of a circle in a profile, from angle a to b, in degrees. */
const arc = (r, z, radius, a, b, steps = 5) => Array.from({ length: steps + 1 }, (_, i) => {
  const t = ((a + ((b - a) * i) / steps) * Math.PI) / 180;
  return [r + radius * Math.cos(t), z + radius * Math.sin(t)];
});

/** A small tea cup: 66 mm wide, 39 mm high. */
const CUP = { rim: 33, tea: 30.5 };
function cup() {
  const s = new Shape();
  s.turn([[0, 1.4], [13.4, 1.4], [14, 0.3], [14.6, 0], [15.8, 0], [16.5, 0.6], [16.6, 3], [17.6, 4.4], [21.5, 6], [25.6, 9.4], [28.8, 14.4], [31, 21], [32.3, 29], [33, 37.6], ...arc(32.4, 38.3, 0.75, 0, 180, 6),
    [31.4, 36], [30.9, 29], [29.6, 21.4], [27.4, 15.2], [24.2, 10.4], [20, 7.4], [14, 6.1], [0, 5.7]], STUFF.china, 72);
  s.turn([[31.5, 31.4], [31.1, 30.8], [30.6, 30.5], [20, 30.5], [10, 30.5], [0, 30.5]], STUFF.tea, 72);
  return s;
}

/** A pencil as everybody knows it: six sides, 7 mm, 175 mm long. */
function pencil() {
  const s = new Shape(), r = 3.65, side = (k) => (k * Math.PI) / 3 + Math.PI / 6;
  const z = r * Math.cos(Math.PI / 6);
  for (let k = 0; k < 6; k++) {
    const [a, b, m] = [side(k), side(k + 1), side(k + 0.5)], n = [0, Math.cos(m), Math.sin(m)];
    const at = (x, t) => [x, r * Math.cos(t), z + r * Math.sin(t)];
    // The edges are round to the hand: directions lean towards them.
    const lean = (t) => V.unit(V.add(n, [0, Math.cos(t), Math.sin(t)], 0.55));
    s.skin([[[at(22, a), lean(a)], [at(22, m), n], [at(22, b), lean(b)]].map(([p, d], i) => (i === 1 ? [[p[0] - 1.6, (at(22, a)[1] + at(22, b)[1]) / 2, (at(22, a)[2] + at(22, b)[2]) / 2], d] : [p, d])),
      [[at(160, a), lean(a)], [at(160, m), n], [at(160, b), lean(b)]].map(([p, d], i) => (i === 1 ? [[p[0], (at(160, a)[1] + at(160, b)[1]) / 2, (at(160, a)[2] + at(160, b)[2]) / 2], d] : [p, d]))].map((row) => row.reverse()), STUFF.paint, false);
  }
  const cone = (x0, r0, x1, r1, stuff) => {
    const slope = (r1 - r0) / (x1 - x0), row = (x, q) => Array.from({ length: 24 }, (_, k) => { const t = (k * Math.PI) / 12; return [[x, q * Math.cos(t), z + q * Math.sin(t)], V.unit([-slope, Math.cos(t), Math.sin(t)])]; }).reverse();
    s.skin([row(x0, r0), row(x1, r1)], stuff);
  };
  cone(0, 0.25, 5, 1.0, STUFF.lead);
  cone(5, 1.0, 21.8, 3.5, STUFF.wood);
  for (let i = 0; i < 6; i++) cone(160 + i * 2, i % 2 ? 3.7 : 3.9, 162 + i * 2, i % 2 ? 3.9 : 3.7, STUFF.tin);
  cone(172, 3.4, 178, 3.4, STUFF.rubber);
  cone(178, 3.4, 180, 2.2, STUFF.rubber);
  cone(180, 2.2, 180.4, 0, STUFF.rubber);
  return s;
}

/** An egg, 57 mm long and 43 mm thick, on its side. */
function egg() {
  const s = new Shape(), n = 28;
  const row = (i) => {
    const t = (Math.PI * i) / n, x = -28.5 * Math.cos(t), r = 21.6 * Math.sin(t) * (1 - 0.11 * Math.cos(t)) ;
    const u = 0.01, x2 = -28.5 * Math.cos(t + u), r2 = 21.6 * Math.sin(t + u) * (1 - 0.11 * Math.cos(t + u)), d = V.unit([-(r2 - r), x2 - x, 0]);
    return Array.from({ length: 40 }, (_, k) => { const a = (k * Math.PI) / 20; return [[x, r * Math.cos(a), 21.4 + r * Math.sin(a)], [d[0], d[1] * Math.cos(a), d[1] * Math.sin(a)]]; }).reverse();
  };
  return s.skin(Array.from({ length: n + 1 }, (_, i) => row(i)), STUFF.egg);
}

/** The outline of a rectangle with round corners, from the inside to the outside and down: the front of a switch or of a plug. */
function slab(shape, width, height, radius, levels, stuff, at = [0, 0, 0]) {
  const outline = (grow) => {
    const out = [], [w, h, r] = [width / 2 + grow, height / 2 + grow, Math.max(radius + grow, 0.05)];
    for (let q = 0; q < 4; q++) {
      const [cx, cy] = [(q === 0 || q === 3 ? 1 : -1) * (w - r), (q < 2 ? 1 : -1) * (h - r)];
      for (let i = 0; i <= 8; i++) { const t = ((q + i / 8) * Math.PI) / 2; out.push([cx + r * Math.cos(t), cy + r * Math.sin(t), Math.cos(t), Math.sin(t)]); }
    }
    return out;
  };
  const rows = levels.map(([grow, z, tilt]) => outline(grow).map(([x, y, nx, ny]) => [[at[0] + x, at[1] + y, at[2] + z], [nx * Math.cos(tilt), ny * Math.cos(tilt), Math.sin(tilt)]]));
  shape.skin(rows, stuff);
  const top = levels.at(-1), last = outline(top[0]);
  const middle = shape.corner([at[0], at[1], at[2] + top[1]], [0, 0, 1], stuff);
  const ring = last.map(([x, y]) => shape.corner([at[0] + x, at[1] + y, at[2] + top[1]], [0, 0, 1], stuff));
  ring.forEach((a, i) => shape.index.push(middle, a, ring[(i + 1) % ring.length]));
  return shape;
}

const UP = Math.PI / 2;
/** Rounded front edge of a slab: `z` high, broken by `r`. */
const edge = (z, r) => [[0, 0, 0], [0, z - r, 0], [-0.3 * r, z - 0.3 * r, UP / 2], [-r, z, UP]];

/** The switch beside the doors of Chinese homes: a plate of 86 mm, with one large rocker. */
function wallSwitch() {
  const s = new Shape();
  slab(s, 86, 86, 5, edge(7.2, 1.6), STUFF.plate);
  slab(s, 60, 60, 2.2, [[1.1, 7.21, UP], [1.1, 7.0, 0.3], [0.4, 6.9, 0.3], [0, 7.1, 0], [0, 9.0, 0], [-0.8, 9.8, UP]], STUFF.rocker);
  return s;
}

/** The plug of a USB-C cable, its mouth at the origin, its back towards -y. */
function plug() {
  const s = new Shape(), lie = (shape) => {
    // Slabs are made along z; this one points along y.
    for (const list of [shape.places, shape.normals]) for (let i = 0; i < list.length; i += 3) { const [x, y, z] = [list[i], list[i + 1], list[i + 2]]; list[i] = x; list[i + 1] = z; list[i + 2] = -y; }
    return shape;
  };
  s.add(lie(slab(new Shape(), 8.3, 2.5, 1.2, edge(6.6, 0.3), STUFF.metal)));
  const body = slab(new Shape(), 11.6, 6.2, 2.6, [[-3.08, -21.4, -UP], [-1.7, -21.4, -UP * 0.85], [-0.8, -21, -UP * 0.55], [-0.2, -20.2, -UP * 0.25], [0, -19, 0], [0, -1.2, 0], [-0.4, -0.2, 0.7], [-1.0, 0, UP]], STUFF.plug);
  s.add(lie(body));
  return s;
}

/** The cable from the back of the plug on: `points` in space, made smooth. */
function cable(points) {
  const path = [];
  for (let i = 0; i + 1 < points.length; i++) {
    const [a, b, c, d] = [points[Math.max(i - 1, 0)], points[i], points[i + 1], points[Math.min(i + 2, points.length - 1)]];
    for (let k = 0; k < 10; k++) {
      const t = k / 10, t2 = t * t, t3 = t2 * t;
      path.push([0, 1, 2].map((j) => 0.5 * (2 * b[j] + (c[j] - a[j]) * t + (2 * a[j] - 5 * b[j] + 4 * c[j] - d[j]) * t2 + (3 * b[j] - a[j] - 3 * c[j] + d[j]) * t3)));
    }
  }
  path.push(points.at(-1));
  // Behind the plug a sleeve keeps it from kinking.
  return new Shape().tube(path, (i) => (i < 9 ? 1.75 + 1.05 * (1 - i / 9) : 1.75), STUFF.cable, 14);
}
