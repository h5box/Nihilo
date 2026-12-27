// Shows a film of nihilo-motion: the links with their solids, at any moment. Metres, radians, z up.
// `filmPlayer(film)` gives a node for a page and what moves it; `filmPoses` does what `Film::poses` does.

const FILM_STEP = 1e-4;

/** Unit and digits of what is measured, in the order in which it is shown. */
const FILM_QUANTITIES = { Torque: ["N\u00a0m", 2], Force: ["N", 1], Current: ["A", 2], Voltage: ["V", 2], Temperature: ["\u00b0C", 1] };

const FILM_TEXTS = {
  en: { play: "Play", inside: "See inside", pause: "Pause", time: "Time", hint: (grid) => `Drag to turn, scroll or use + and \u2212 to come closer. One square is ${grid}.`, choose: "Choose a joint to see it alone, with its limit.", joint: "Joint", position: "Position", limit: "limit", Torque: "Torque", Force: "Force", Current: "Current", Voltage: "Voltage", Temperature: "Temperature", blind: "This browser cannot draw in three dimensions. The joints below still follow the time." },
  zh: { inside: "\u770b\u5185\u90e8", play: "\u64ad\u653e", pause: "\u6682\u505c", time: "\u65f6\u95f4", hint: (grid) => `\u62d6\u52a8\u53ef\u65cb\u8f6c\uff0c\u6eda\u8f6e\u6216\u6309 + \u548c \u2212 \u53ef\u7f29\u653e\u3002\u6bcf\u4e2a\u65b9\u683c\u4e3a ${grid}\u3002`, choose: "\u9009\u62e9\u4e00\u4e2a\u5173\u8282\uff0c\u53ef\u5355\u72ec\u67e5\u770b\u5b83\u53ca\u5176\u9650\u503c\u3002", joint: "\u5173\u8282", position: "\u4f4d\u7f6e", limit: "\u9650\u503c", Torque: "\u529b\u77e9", Force: "\u529b", Current: "\u7535\u6d41", Voltage: "\u7535\u538b", Temperature: "\u6e29\u5ea6", blind: "\u6b64\u6d4f\u89c8\u5668\u65e0\u6cd5\u7ed8\u5236\u4e09\u7ef4\u56fe\u5f62\u3002\u4e0b\u65b9\u7684\u5173\u8282\u6570\u503c\u4ecd\u4f1a\u968f\u65f6\u95f4\u53d8\u5316\u3002" },
};

// ---------------------------------------------------------------------------
// Poses: `{ at, turn }` with the turn as w x y z

const filmMath = {
  times: ([a, b, c, d], [e, f, g, h]) => [a * e - b * f - c * g - d * h, a * f + b * e + c * h - d * g, a * g - b * h + c * e + d * f, a * h + b * g - c * f + d * e],
  /** Rows of the matrix of a turn. */
  rows: ([w, x, y, z]) => [
    [1 - 2 * (y * y + z * z), 2 * (x * y - w * z), 2 * (x * z + w * y)],
    [2 * (x * y + w * z), 1 - 2 * (x * x + z * z), 2 * (y * z - w * x)],
    [2 * (x * z - w * y), 2 * (y * z + w * x), 1 - 2 * (x * x + y * y)],
  ],
  dot: (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2],
  apply: (pose, p) => filmMath.rows(pose.turn).map((r, i) => pose.at[i] + filmMath.dot(r, p)),
  then: (a, b) => ({ at: filmMath.apply(a, b.at), turn: filmMath.times(a.turn, b.turn) }),
};

/** The moments of a track as they are, not as differences. */
function filmTrack({ after, by, step = FILM_STEP, ...rest }) {
  let [t, v] = [0, 0];
  return { ...rest, when: after.map((d) => (t += d)), what: by.map((d) => (v += d) * step) };
}

function filmValue({ when, what }, picture) {
  if (!when.length) return 0;
  let [low, high] = [0, when.length - 1];
  if (picture >= when[high]) return what[high];
  while (high - low > 1) {
    const middle = (low + high) >> 1;
    if (when[middle] <= picture) low = middle;
    else high = middle;
  }
  const share = (picture - when[low]) / (when[high] - when[low]);
  return what[low] + share * (what[high] - what[low]);
}

const filmPicture = (film, seconds) => Math.min(Math.max(seconds / film.every, 0), Math.max(film.pictures - 1, 0));

/** Seven values of every link; those of a joint that has one stand first. */
function filmValues(film, tracks, seconds) {
  const picture = filmPicture(film, seconds);
  const values = film.links.map(() => [0, 0, 0, 0, 0, 0, 0]);
  for (const t of tracks) values[t.link][t.value] = filmValue(t, picture);
  return values;
}

function filmPoses(film, values) {
  const out = [];
  film.links.forEach(({ parent, pose, moves }, i) => {
    const v = values[i];
    if (moves === "Free") {
      const long = Math.hypot(...v.slice(3));
      out.push({ at: v.slice(0, 3), turn: long > 0 ? v.slice(3).map((x) => x / long) : [1, 0, 0, 0] });
      return;
    }
    let inside = pose;
    if (moves.About) inside = filmMath.then(pose, { at: [0, 0, 0], turn: [Math.cos(v[0] / 2), ...moves.About.map((x) => x * Math.sin(v[0] / 2))] });
    if (moves.Along) inside = filmMath.then(pose, { at: moves.Along.map((x) => x * v[0]), turn: [1, 0, 0, 0] });
    out.push(parent == null ? inside : filmMath.then(out[parent], inside));
  });
  return out;
}

// ---------------------------------------------------------------------------
// Triangles: three corners each, every corner with its place and the direction the surface faces

/** Flat sides of a round thing. */
const FILM_SIDES = 32;

/** Turns a line of `[radius, z, how much it faces outwards, upwards]` round the z axis. */
function filmLathe(line, stretch = [1, 1, 1]) {
  const out = [];
  const corner = ([r, z, side, up], k) => {
    const [c, s] = [Math.cos((2 * Math.PI * k) / FILM_SIDES), Math.sin((2 * Math.PI * k) / FILM_SIDES)];
    const facing = [(side * c) / stretch[0], (side * s) / stretch[1], up / stretch[2]];
    const long = Math.hypot(...facing) || 1;
    out.push(r * c * stretch[0], r * s * stretch[1], z * stretch[2], ...facing.map((x) => x / long));
  };
  for (let i = 0; i + 1 < line.length; i += 1) {
    for (let k = 0; k < FILM_SIDES; k++) {
      for (const [p, q] of [[i, k], [i, k + 1], [i + 1, k + 1], [i, k], [i + 1, k + 1], [i + 1, k]]) corner(line[p], q);
    }
  }
  return out;
}

function filmSolid(shape) {
  const [[kind, { half, radius }]] = Object.entries(shape);
  const arc = (from, to, r, z) => Array.from({ length: 13 }, (_, i) => from + ((to - from) * i) / 12).map((a) => [r * Math.cos(a), z + r * Math.sin(a), Math.cos(a), Math.sin(a)]);
  const right = Math.PI / 2;
  switch (kind) {
    case "Box": {
      const out = [];
      for (let axis = 0; axis < 3; axis++) {
        for (const side of [-1, 1]) {
          for (const [a, b] of [[-1, -1], [1, -1], [1, 1], [-1, -1], [1, 1], [-1, 1]]) {
            const p = [0, 0, 0];
            [p[axis], p[(axis + 1) % 3], p[(axis + 2) % 3]] = [side, a, b];
            out.push(...p.map((x, i) => x * half[i]), ...[0, 1, 2].map((i) => (i === axis ? side : 0)));
          }
        }
      }
      return out;
    }
    case "Cylinder":
      return [
        [[0, -half, 0, -1], [radius, -half, 0, -1]],
        [[radius, -half, 1, 0], [radius, half, 1, 0]],
        [[radius, half, 0, 1], [0, half, 0, 1]],
      ].flatMap((line) => filmLathe(line));
    case "Capsule":
      return filmLathe([...arc(-right, 0, radius, -half), ...arc(0, right, radius, half)]);
    default:
      return filmLathe(arc(-right, right, 1, 0), kind === "Ball" ? [radius, radius, radius] : half);
  }
}

/** Two faces that meet more sharply than this have an edge between them. */
const FILM_CREASE = Math.cos((35 * Math.PI) / 180);
/** Two that differ by less, some 0.1 degrees, are one flat face. */
const FILM_FLAT = 1 - 1e-6;

function filmSkin({ corners, triangles }) {
  const last = [0, 0, 0];
  const points = [];
  corners.forEach((d, i) => ((last[i % 3] += d), i % 3 === 2 && points.push(last.map((x) => x * 1e-5))));
  let k = 0;
  const index = triangles.map((d) => (k += d));
  // Corners in the same place are one, however often they are listed.
  const place = points.map((p) => p.join());
  const around = new Map(place.map((key) => [key, []]));
  const faces = [];
  for (let f = 0; 3 * f < index.length; f++) {
    const [a, b, c] = [0, 1, 2].map((j) => points[index[3 * f + j]]);
    const [u, v] = [b, c].map((q) => q.map((x, i) => x - a[i]));
    const n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    faces.push({ n, size: Math.hypot(...n) });
    for (let j = 0; j < 3; j++) around.get(place[index[3 * f + j]]).push(f);
  }
  // Triangles of one flat face belong together. Beside a rounding the whole face says where its corners look, not the sliver of
  // it that happens to end there, or the sliver's shade would run across all of the face.
  const flat = faces.map(() => -1);
  const areas = [];
  faces.forEach((face, f) => {
    if (flat[f] >= 0 || !face.size) return;
    const [group, open] = [areas.length, [f]];
    areas.push(0);
    flat[f] = group;
    while (open.length) {
      const g = open.pop();
      areas[group] += faces[g].size;
      for (let j = 0; j < 3; j++) {
        for (const h of around.get(place[index[3 * g + j]])) {
          if (flat[h] < 0 && filmMath.dot(face.n, faces[h].n) > FILM_FLAT * face.size * faces[h].size) (flat[h] = group), open.push(h);
        }
      }
    }
  });
  faces.forEach((face, f) => (face.weight = face.size ? areas[flat[f]] ** 2 : 0));
  return index.flatMap((i, j) => {
    const own = faces[Math.floor(j / 3)];
    const n = [0, 0, 0];
    for (const f of around.get(place[i])) {
      const other = faces[f];
      if (filmMath.dot(own.n, other.n) >= FILM_CREASE * own.size * other.size) other.n.forEach((x, a) => (n[a] += (x / (other.size || 1)) * other.weight));
    }
    const long = Math.hypot(...n) || 1;
    return [...points[i], ...n.map((x) => x / long)];
  });
}

// ---------------------------------------------------------------------------
// The picture

const FILM_AROUND = "#9e9ea3";
const filmChannels = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
/** Half the angle of view, as a tangent. */
const FILM_LENS = Math.tan((16 * Math.PI) / 180);
const FILM_GRID = 10;
/** How much a cover hides of what is behind it while somebody looks through. */
const FILM_THROUGH = 0.35;

const FILM_VERTEX = `attribute vec3 place, facing; uniform mat4 view; uniform vec4 pose[3]; varying vec3 way;
void main() {
  vec4 p = vec4(place, 1.0);
  way = vec3(dot(pose[0].xyz, facing), dot(pose[1].xyz, facing), dot(pose[2].xyz, facing));
  gl_Position = view * vec4(dot(pose[0], p), dot(pose[1], p), dot(pose[2], p), 1.0);
}`;
const FILM_FRAGMENT = `precision mediump float; varying vec3 way; uniform vec3 colour; uniform float lit, solid;
void main() {
  vec3 n = normalize(way + vec3(0.0, 0.0, 1e-6));
  float light = 0.42 + 0.5 * max(dot(n, vec3(0.36, -0.48, 0.8)), 0.0) + 0.16 * max(dot(n, vec3(-0.8, 0.6, 0.0)), 0.0);
  gl_FragColor = vec4(colour * mix(1.0, light, lit) * solid, solid);
}`;

/** Everything a graphics card needs, or null if there is none. */
function filmStage(canvas, film) {
  const gl = canvas.getContext("webgl", { antialias: true, preserveDrawingBuffer: true });
  if (!gl) return null;
  const program = gl.createProgram();
  for (const [kind, text] of [[gl.VERTEX_SHADER, FILM_VERTEX], [gl.FRAGMENT_SHADER, FILM_FRAGMENT]]) {
    const shader = gl.createShader(kind);
    gl.shaderSource(shader, text);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
  gl.useProgram(program);
  const place = Object.fromEntries(["view", "pose", "colour", "lit", "solid"].map((n) => [n, gl.getUniformLocation(program, n)]));

  const floats = [];
  const body = (link, pose, corners, colour) => {
    const one = { link, pose, colour, first: floats.length / 6, count: corners.length / 6 };
    for (const x of corners) floats.push(x);
    return one;
  };
  // However many links wear a shape, the graphics card has it once.
  const shapes = [];
  const shape = (k) => (shapes[k] ??= body(-1, null, filmSkin(film.shapes[k])));
  const bodies = [
    ...film.around.map((s) => body(-1, s.pose, filmSolid(s.shape), FILM_AROUND)),
    ...film.links.flatMap((l, i) => [
      ...l.skins.map((s) => ({ ...shape(s.shape), link: i, pose: s.pose, colour: s.colour, cover: s.cover })),
      ...l.solids.map((s) => body(i, s.pose, filmSolid(s.shape))),
    ]),
  ];
  const lines = { first: floats.length / 6, count: 8 * FILM_GRID + 4 };
  for (let i = -FILM_GRID; i <= FILM_GRID; i++) {
    for (const [x, y] of [[i, -FILM_GRID], [i, FILM_GRID], [-FILM_GRID, i], [FILM_GRID, i]]) floats.push(x, y, 0, 0, 0, 1);
  }
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  const corners = new Float32Array(floats);
  gl.bufferData(gl.ARRAY_BUFFER, corners, gl.STATIC_DRAW);
  ["place", "facing"].forEach((name, i) => {
    const at = gl.getAttribLocation(program, name);
    gl.enableVertexAttribArray(at);
    gl.vertexAttribPointer(at, 3, gl.FLOAT, false, 24, 12 * i);
  });
  gl.enable(gl.DEPTH_TEST);
  gl.depthFunc(gl.LEQUAL);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);

  const put = (pose, size = 1) => {
    const rows = filmMath.rows(pose.turn);
    gl.uniform4fv(place.pose, rows.flatMap((r, i) => [...r.map((x) => x * size), pose.at[i]]));
  };
  /** The same, pressed flat on the floor along the light. */
  const flat = (pose) => {
    const [x, y, z] = filmMath.rows(pose.turn).map((r, i) => [...r, pose.at[i]]);
    gl.uniform4fv(place.pose, [...x.map((v, i) => v - 0.45 * z[i]), ...y.map((v, i) => v + 0.6 * z[i]), 0, 0, 0, 0]);
  };
  return {
    gl, bodies, corners,
    /** `middle`: what the camera looks at; `colours` of the links that have none of their own; `only`: a single link, for a test; `through`: covers are seen through; `square`: how
     * far the lines on the floor are apart, or null; `shadow`: the colour of one on the floor. */
    draw(poses, view, square, middle, dark, colours, only = null, through = false, shadow = null) {
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.uniformMatrix4fv(place.view, false, view);
      gl.uniform1f(place.lit, 1);
      gl.uniform1f(place.solid, 1);
      const paint = (some) => {
        for (const b of bodies.filter(some)) {
          if (only !== null && b.link !== only) continue;
          put(b.link < 0 ? b.pose : filmMath.then(poses[b.link], b.pose));
          gl.uniform3fv(place.colour, filmChannels(b.colour ?? colours[b.link]));
          gl.drawArrays(gl.TRIANGLES, b.first, b.count);
        }
      };
      if (shadow) {
        gl.uniform1f(place.lit, 0);
        gl.uniform3fv(place.colour, shadow);
        for (const b of bodies.filter((b) => b.link >= 0)) flat(filmMath.then(poses[b.link], b.pose)), gl.drawArrays(gl.TRIANGLES, b.first, b.count);
        gl.uniform1f(place.lit, 1);
      }
      paint((b) => !(through && b.cover));
      if (through) {
        // Only the nearest side of a cover is seen: first how far it is, then its colour.
        gl.colorMask(false, false, false, false);
        paint((b) => b.cover);
        gl.colorMask(true, true, true, true);
        gl.enable(gl.BLEND);
        gl.uniform1f(place.solid, FILM_THROUGH);
        paint((b) => b.cover);
        gl.disable(gl.BLEND);
        gl.uniform1f(place.solid, 1);
      }
      if (only !== null || square === null) return;
      // The squares lie still under a camera that moves: they are laid again by whole ones.
      put({ at: [Math.round(middle[0] / square) * square, Math.round(middle[1] / square) * square, 0], turn: [1, 0, 0, 0] }, square);
      gl.uniform1f(place.lit, 0);
      gl.uniform3fv(place.colour, dark ? [0.27, 0.27, 0.29] : [0.74, 0.75, 0.78]);
      gl.drawArrays(gl.LINES, lines.first, lines.count);
    },
  };
}

/** Radius of a ball around the middle of a solid that holds all of it. */
function filmReach(shape) {
  const [[kind, { half, radius }]] = Object.entries(shape);
  if (kind === "Box") return Math.hypot(...half);
  if (kind === "Ellipsoid") return Math.max(...half);
  if (kind === "Cylinder") return Math.hypot(radius, half);
  return radius + (half ?? 0);
}

/** Middle and radius of a ball that holds a skin. */
function filmSkinBall({ corners }) {
  const [last, low, high] = [[0, 0, 0], [Infinity, Infinity, Infinity], [-Infinity, -Infinity, -Infinity]];
  corners.forEach((d, i) => {
    const a = i % 3;
    last[a] += d;
    [low[a], high[a]] = [Math.min(low[a], last[a]), Math.max(high[a], last[a])];
  });
  if (!corners.length) return [[0, 0, 0], 0];
  return [low.map((x, a) => ((x + high[a]) / 2) * 1e-5), (Math.hypot(...low.map((x, a) => high[a] - x)) / 2) * 1e-5];
}

/** Middle and half diagonal of the box around some balls. */
function filmBox(balls) {
  const low = [Infinity, Infinity, Infinity];
  const high = low.map((x) => -x);
  for (const [at, r] of balls) at.forEach((x, a) => ([low[a], high[a]] = [Math.min(low[a], x - r), Math.max(high[a], x + r)]));
  if (!(high[0] >= low[0])) return [[0, 0, 0], 0];
  return [low.map((x, a) => (x + high[a]) / 2), Math.hypot(...low.map((x, a) => high[a] - x)) / 2];
}

/** Where the camera looks, and the radius of the ball that it has to show. It stands still for what stays at its place. A machine that goes away would be tiny
 * on a picture of its whole way, so the camera goes along with it. `seen`: the balls of moments that are equally far apart. */
function filmCamera(seen, end) {
  const [still, whole] = filmBox(seen.flat());
  const centres = seen.map((balls) => filmBox(balls)[0]);
  // Over some moments, or it would sway with every step.
  const calm = centres.map((_, i) => {
    const n = Math.min(3, i, centres.length - 1 - i);
    const near = centres.slice(i - n, i + n + 1);
    return [0, 1, 2].map((a) => near.reduce((sum, c) => sum + c[a], 0) / near.length);
  });
  const along = Math.max(0, ...seen.map((balls, i) => Math.max(0, ...balls.map(([at, r]) => Math.hypot(...at.map((x, a) => x - calm[i][a])) + r))));
  if (along * 1.5 > whole || end === 0) return { size: whole || 1, middle: () => still };
  return {
    size: along,
    middle: (seconds) => {
      const at = (seconds / end) * (calm.length - 1);
      const i = Math.min(Math.floor(at), calm.length - 2);
      return calm[i].map((x, a) => x + (calm[i + 1][a] - x) * (at - i));
    },
  };
}

// ---------------------------------------------------------------------------
// Curves

const filmSvg = (tag, props, ...children) => {
  const node = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [k, v] of Object.entries(props)) node.setAttribute(k, v);
  node.append(...children);
  return node;
};

/** Round numbers from `low` to `high`: as few as there can be, but at least `least`. */
function filmTicks(low, high, least) {
  const ten = 10 ** Math.ceil(Math.log10(high - low));
  const within = (step) => [Math.ceil(low / step - 1e-9), Math.floor(high / step + 1e-9)];
  const step = [1, 0.5, 0.2, 0.1, 0.05, 0.02, 0.01].map((x) => x * ten).find((x) => within(x)[1] - within(x)[0] + 1 >= least);
  const [first, last] = within(step);
  return { ticks: Array.from({ length: last - first + 1 }, (_, i) => (first + i) * step), digits: Math.max(0, -Math.floor(Math.log10(step) + 1e-9)) };
}

const FILM_CHART = { height: 150, left: 52, right: 14, top: 10, bottom: 24 };

/** One quantity of all joints over the time. `to(seconds)` is called where somebody points while pressing. */
function filmChart({ title, unit, digits, curves, end, every, names, texts, number, to }) {
  const svg = filmSvg("svg", { height: FILM_CHART.height, role: "img", "aria-label": title });
  const tip = document.createElement("div");
  tip.className = "tip";
  tip.hidden = true;
  const node = document.createElement("figure");
  const caption = document.createElement("figcaption");
  caption.textContent = `${title} (${unit})`;
  node.append(caption, svg, tip);
  let [x, y, now, dots, hover] = [null, null, null, [], null];

  function paint(chosen, colour, seconds) {
    const wide = Math.max(svg.clientWidth, 160);
    const { height, left, right, top, bottom } = FILM_CHART;
    svg.setAttribute("viewBox", `0 0 ${wide} ${height}`);
    const limits = curves.filter((c) => c.link === chosen && c.limit != null).map((c) => c.limit);
    const all = curves.flatMap((c) => c.what);
    // Heat and voltage mean something far from 0; of the others 0 is the middle.
    if (unit !== "\u00b0C" && unit !== "V") all.push(0);
    let [low, high] = [Infinity, -Infinity];
    for (const v of all) [low, high] = [Math.min(low, v), Math.max(high, v)];
    for (const l of limits) [low, high] = [low < 0 ? Math.min(low, -l) : low, Math.max(high, l)];
    if (!(high > low)) [low, high] = [low - 1, low + 1];
    const { ticks, digits: places } = filmTicks(low, high, 3);
    const spare = (high - low) * 0.05;
    [low, high] = [low - spare, high + spare];
    x = (t) => left + (end > 0 ? t / end : 0) * (wide - left - right);
    y = (v) => top + ((high - v) / (high - low)) * (height - top - bottom);
    const line = (x1, y1, x2, y2, name) => filmSvg("line", { x1, y1, x2, y2, class: name });
    const text = (tx, ty, anchor, words, props = {}) => filmSvg("text", { x: tx, y: ty, "text-anchor": anchor, ...props }, words);
    const parts = ticks.flatMap((v) => [line(left, y(v), wide - right, y(v), "grid"), text(left - 8, y(v) + 4, "end", number(v, places), { "data-value": v })]);
    if (end > 0) {
      const times = filmTicks(0, end, wide > 300 ? 3 : 2);
      parts.push(...times.ticks.map((t) => text(x(t), height - 6, t > end * 0.97 ? "end" : "middle", `${number(t, times.digits)} s`)));
    }
    for (const limit of new Set(limits)) {
      for (const v of [limit, -limit].filter((v) => v >= low && v <= high)) parts.push(line(left, y(v), wide - right, y(v), "limit"));
      parts.push(text(wide - right, y(limit) - 4 < 14 ? y(limit) + 14 : y(limit) - 4, "end", `${texts.limit} ${number(limit, digits)} ${unit}`));
    }
    // The chosen one lies above the others.
    for (const c of [...curves].sort((a, b) => (a.link === chosen) - (b.link === chosen))) {
      const points = c.when.map((t, i) => `${x(t * every).toFixed(2)},${y(c.what[i]).toFixed(2)}`).join(" ");
      parts.push(filmSvg("polyline", { points, stroke: colour(c.link), class: chosen === null || c.link === chosen ? "" : "back" }));
    }
    now = line(0, top, 0, height - bottom, "now");
    hover = line(0, top, 0, height - bottom, "hover");
    hover.style.display = "none";
    dots = curves.map((c) => [c, filmSvg("circle", { r: 4, fill: colour(c.link), "data-link": c.link, class: chosen === null || c.link === chosen ? "" : "back" })]);
    svg.replaceChildren(...parts, hover, now, ...dots.map((d) => d[1]));
    move(seconds);
  }

  function move(seconds) {
    if (!now) return;
    now.setAttribute("x1", x(seconds));
    now.setAttribute("x2", x(seconds));
    for (const [c, dot] of dots) {
      dot.setAttribute("cx", x(seconds));
      dot.setAttribute("cy", y(filmValue(c, every > 0 ? seconds / every : 0)));
    }
  }

  const time = (e) => {
    const { left, right } = FILM_CHART;
    const box = svg.getBoundingClientRect();
    return Math.min(Math.max((e.clientX - box.left - left) / (box.width - left - right), 0), 1) * end;
  };
  const leave = () => {
    tip.hidden = true;
    if (hover) hover.style.display = "none";
  };
  svg.addEventListener("pointerdown", (e) => (svg.setPointerCapture(e.pointerId), to(time(e))));
  svg.addEventListener("pointermove", (e) => {
    const t = time(e);
    if (svg.hasPointerCapture(e.pointerId)) to(t);
    if (!hover) return;
    hover.style.display = "";
    hover.setAttribute("x1", x(t));
    hover.setAttribute("x2", x(t));
    const rows = curves.map((c) => {
      const [row, key, value] = [document.createElement("div"), document.createElement("i"), document.createElement("b")];
      key.style.background = dots.find((d) => d[0] === c)[1].getAttribute("fill");
      value.textContent = `${number(filmValue(c, every > 0 ? t / every : 0), digits)} ${unit}`;
      row.append(key, value, ` ${names[c.link]}`);
      return row;
    });
    const head = document.createElement("div");
    head.textContent = `${t.toFixed(2)} s`;
    tip.replaceChildren(head, ...rows);
    tip.hidden = false;
    const side = x(t) > svg.clientWidth / 2;
    tip.style.left = side ? "" : `${x(t) + 12}px`;
    tip.style.right = side ? `${svg.clientWidth - x(t) + 12}px` : "";
  });
  svg.addEventListener("pointerleave", leave);
  return { node, svg, paint, move };
}

// ---------------------------------------------------------------------------

const filmLanguage = () => (navigator.languages ?? [navigator.language]).map((l) => l.slice(0, 2)).find((l) => l in FILM_TEXTS) ?? "en";

function filmPlayer(film, lang = filmLanguage()) {
  const texts = FILM_TEXTS[lang];
  const el = (tag, props = {}, ...children) => {
    const node = Object.assign(document.createElement(tag), props);
    node.append(...children);
    return node;
  };
  const number = (v, digits) => {
    const text = v.toFixed(digits);
    return (/^-0(\.0*)?$/.test(text) ? text.slice(1) : text).replace("-", "\u2212");
  };

  const tracks = film.tracks.map(filmTrack);
  const end = Math.max(film.pictures - 1, 0) * film.every;
  let seconds = 0;
  let values = filmValues(film, tracks, 0);
  let poses = filmPoses(film, values);

  /** Balls that hold what is seen of each link. */
  const around = (film.shapes ?? []).map(filmSkinBall);
  const balls = film.links.map((l) => [
    ...l.skins.map((s) => [filmMath.apply(s.pose, around[s.shape][0]), around[s.shape][1]]),
    ...l.solids.map((s) => [s.pose.at, filmReach(s.shape)]),
  ]);

  const moments = Math.min(film.pictures, 60) || 1;
  const seenAt = Array.from({ length: moments }, (_, i) => {
    const there = filmPoses(film, filmValues(film, tracks, moments > 1 ? (end * i) / (moments - 1) : 0));
    return balls.flatMap((of, k) => of.map(([at, r]) => [filmMath.apply(there[k], at), r]));
  });
  const { size, middle } = filmCamera(seenAt, end);
  // Squares of 1, 2 or 5 times a power of ten metres.
  const square = [1, 2, 5, 10].map((x) => x * 10 ** Math.floor(Math.log10(size / 4))).find((x) => x >= size / 5);
  const camera = { turn: -0.6, tilt: 0.45, far: size / Math.sin(Math.atan(FILM_LENS)) };

  const canvas = el("canvas", { tabIndex: 0 });
  canvas.setAttribute("role", "img");
  const stage = filmStage(canvas, film);
  const dark = matchMedia("(prefers-color-scheme: dark)");

  /** By columns, as graphics cards want it. */
  function view() {
    const [ct, st, cu, su] = [Math.cos(camera.turn), Math.sin(camera.turn), Math.cos(camera.tilt), Math.sin(camera.tilt)];
    const right = [ct, st, 0];
    const up = [-st * su, ct * su, cu];
    const back = [st * cu, -ct * cu, su];
    const wide = canvas.width / canvas.height || 1;
    const lens = FILM_LENS * Math.max(1, 1 / wide);
    const [near, far] = [camera.far / 100, camera.far * 10 + size];
    const row = (axis, s) => [...axis.map((x) => x * s), -filmMath.dot(axis, middle(seconds)) * s];
    const x = row(right, 1 / (lens * wide));
    const y = row(up, 1 / lens);
    const depth = row(back, 1);
    depth[3] -= camera.far;
    const w = depth.map((v) => -v);
    const z = depth.map((v, i) => (-v * (far + near)) / (far - near) - (i === 3 ? (2 * far * near) / (far - near) : 0));
    return [0, 1, 2, 3].flatMap((c) => [x[c], y[c], z[c], w[c]]);
  }

  /** Where a place in the world is on the canvas, in its own pixels from the upper left corner. */
  function project(p) {
    const m = view();
    const [x, y, , w] = [0, 1, 2, 3].map((r) => m[r] * p[0] + m[r + 4] * p[1] + m[r + 8] * p[2] + m[r + 12]);
    return [((x / w + 1) / 2) * canvas.width, ((1 - y / w) / 2) * canvas.height];
  }

  let asked = false;
  let only = null;
  let through = film.links.some((l) => l.skins.some((s) => s.cover));
  function draw() {
    asked = false;
    if (!stage) return;
    const scale = Math.min(devicePixelRatio || 1, 2);
    const [w, h] = [canvas.clientWidth, canvas.clientHeight].map((x) => Math.max(1, Math.round(x * scale)));
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
    stage.draw(poses, view(), square, middle(seconds), dark.matches, colours(), only, through);
  }
  const redraw = () => {
    if (!asked) requestAnimationFrame(draw);
    asked = true;
  };

  const button = el("button", { type: "button", textContent: texts.play, disabled: end === 0 });
  const inside = el("button", { type: "button", textContent: texts.inside, hidden: !through });
  const see = (yes) => {
    through = yes;
    inside.setAttribute("aria-pressed", yes);
    redraw();
  };
  inside.addEventListener("click", () => see(!through));
  inside.setAttribute("aria-pressed", through);
  const slider = el("input", { type: "range", min: 0, max: Math.max(film.pictures - 1, 0), step: 1, value: 0, disabled: end === 0 });
  slider.setAttribute("aria-label", texts.time);
  const clock = el("output");
  const curves = (film.curves ?? []).map(filmTrack);
  const kinds = Object.keys(FILM_QUANTITIES).filter((q) => curves.some((c) => c.quantity === q));
  const joints = film.links.flatMap((l, i) => (l.moves === "Not" && !curves.some((c) => c.link === i) ? [] : [i]));

  // A colour belongs to a joint wherever it appears. More than eight cannot be told apart: then only the
  // chosen one has a colour. What sits on a joint without moving by itself looks like the joint.
  let chosen = null;
  const node = el("div", { className: "film" });
  const styles = getComputedStyle(node);
  // Outside of a page nothing has a colour yet; it is painted again when it gets there.
  const ink = (name) => styles.getPropertyValue(name).trim() || "#9e9ea3";
  const few = joints.length <= 8;
  const colour = (link) => {
    const slot = joints.indexOf(link);
    if (few && slot >= 0) return ink(`--film-${slot + 1}`);
    return slot >= 0 && link === chosen ? ink("--film-1") : ink("--film-other");
  };
  const owner = [];
  film.links.forEach((l, i) => owner.push(joints.includes(i) ? i : l.parent == null ? null : owner[l.parent]));
  const colours = () => owner.map((i) => (i === null ? ink("--film-other") : colour(i)));

  const charts = kinds.map((q) => filmChart({
    title: texts[q], unit: FILM_QUANTITIES[q][0], digits: FILM_QUANTITIES[q][1], curves: curves.filter((c) => c.quantity === q),
    end, every: film.every, names: film.links.map((l) => l.name), texts, number, to: (t) => (pause(), show(t)),
  }));
  const rows = joints.map((i) => {
    const key = el("i");
    const name = el("button", { type: "button", className: "name" }, key, film.links[i].name);
    name.addEventListener("click", () => ((chosen = chosen === i ? null : i), paint()));
    const cells = ["position", ...kinds].map(() => el("td"));
    return { i, key, name, cells, row: el("tr", {}, el("th", { scope: "row" }, name), ...cells) };
  });
  const heads = [texts.joint, texts.position, ...kinds.map((q) => `${texts[q]} (${FILM_QUANTITIES[q][0]})`)];
  const table = el("div", { className: "wide" }, el("table", {},
    el("thead", {}, el("tr", {}, ...heads.map((h) => el("th", { scope: "col", textContent: h })))), el("tbody", {}, ...rows.map((r) => r.row))));

  /** After a choice, another size or other colours. */
  function paint() {
    for (const r of rows) {
      r.key.style.background = colour(r.i);
      r.name.setAttribute("aria-pressed", chosen === r.i);
    }
    for (const c of charts) c.paint(chosen, colour, seconds);
    redraw();
  }

  function show(t) {
    seconds = Math.min(Math.max(t, 0), end);
    values = filmValues(film, tracks, seconds);
    poses = filmPoses(film, values);
    slider.value = film.every > 0 ? Math.round(seconds / film.every) : 0;
    clock.textContent = `${seconds.toFixed(2)} / ${end.toFixed(2)} s`;
    slider.setAttribute("aria-valuetext", `${seconds.toFixed(2)} s`);
    for (const { i, cells } of rows) {
      const [v, { moves }] = [values[i], film.links[i]];
      if (moves === "Not") cells[0].textContent = "\u2013";
      else if (moves.About) cells[0].textContent = `${number((v[0] * 180) / Math.PI, 1)}\u00b0`;
      else if (moves.Along) cells[0].textContent = `${number(v[0] * 1000, 1)} mm`;
      else cells[0].textContent = `${v.slice(0, 3).map((x) => number(x, 3)).join(", ")} m`;
      kinds.forEach((q, k) => {
        const curve = curves.find((c) => c.link === i && c.quantity === q);
        cells[k + 1].textContent = curve ? number(filmValue(curve, filmPicture(film, seconds)), FILM_QUANTITIES[q][1]) : "\u2013";
      });
    }
    for (const c of charts) c.move(seconds);
    redraw();
  }

  let playing = null;
  function pause() {
    if (playing !== null) cancelAnimationFrame(playing);
    playing = null;
    button.textContent = texts.play;
  }
  function play() {
    pause();
    if (end === 0) return;
    if (seconds >= end) show(0);
    button.textContent = texts.pause;
    let last = null;
    const next = (now) => {
      show(seconds + (last === null ? 0 : (now - last) / 1000));
      last = now;
      if (seconds >= end) pause();
      else playing = requestAnimationFrame(next);
    };
    playing = requestAnimationFrame(next);
  }

  button.addEventListener("click", () => (playing === null ? play() : pause()));
  slider.addEventListener("input", () => (pause(), show(slider.value * film.every)));
  const turn = (dx, dy) => {
    camera.turn -= dx;
    camera.tilt = Math.min(Math.max(camera.tilt + dy, -1.5), 1.5);
    redraw();
  };
  const closer = (by) => {
    camera.far = Math.min(Math.max(camera.far * by, size / 4), size * 40);
    redraw();
  };
  canvas.addEventListener("pointerdown", (e) => canvas.setPointerCapture(e.pointerId));
  canvas.addEventListener("pointermove", (e) => canvas.hasPointerCapture(e.pointerId) && turn(e.movementX * 0.008, e.movementY * 0.008));
  canvas.addEventListener("wheel", (e) => (e.preventDefault(), closer(Math.exp(Math.sign(e.deltaY) * 0.1))), { passive: false });
  canvas.addEventListener("keydown", (e) => {
    const act = { ArrowLeft: () => turn(-0.1, 0), ArrowRight: () => turn(0.1, 0), ArrowUp: () => turn(0, -0.1), ArrowDown: () => turn(0, 0.1), "+": () => closer(0.9), "-": () => closer(1.1) }[e.key];
    if (act) e.preventDefault(), act();
  });
  dark.addEventListener("change", paint);
  const sizes = new ResizeObserver(paint);

  const grid = square >= 1 ? `${square} m` : `${Number((square * 1000).toPrecision(1))} mm`;
  node.append(stage ? canvas : "", el("div", { className: "bar" }, button, slider, clock, inside),
    el("p", { textContent: stage ? texts.hint(grid) : texts.blind }), el("div", { className: "charts" }, ...charts.map((c) => c.node)), charts.length ? el("p", { textContent: texts.choose }) : "", table);
  sizes.observe(node);
  show(0);
  paint();
  return { node, canvas, stage, camera, charts, value: (k) => filmValue(curves[k], filmPicture(film, seconds)), show, play, pause, see, project, draw, now: () => ({ seconds, poses, playing: playing !== null }), alone: (link) => ((only = link), draw()) };
}
