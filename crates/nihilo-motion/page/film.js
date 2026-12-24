// Shows a film of nihilo-motion: the links with their solids, at any moment. Metres, radians, z up.
// `filmPlayer(film)` gives a node for a page and what moves it; `filmPoses` does what `Film::poses` does.

const FILM_STEP = 1e-4;

const FILM_TEXTS = {
  en: { play: "Play", pause: "Pause", time: "Time", hint: (grid) => `Drag to turn, scroll or use + and \u2212 to come closer. One square is ${grid}.`, blind: "This browser cannot draw in three dimensions. The joints below still follow the time." },
  zh: { play: "\u64ad\u653e", pause: "\u6682\u505c", time: "\u65f6\u95f4", hint: (grid) => `\u62d6\u52a8\u53ef\u65cb\u8f6c\uff0c\u6eda\u8f6e\u6216\u6309 + \u548c \u2212 \u53ef\u7f29\u653e\u3002\u6bcf\u4e2a\u65b9\u683c\u4e3a ${grid}\u3002`, blind: "\u6b64\u6d4f\u89c8\u5668\u65e0\u6cd5\u7ed8\u5236\u4e09\u7ef4\u56fe\u5f62\u3002\u4e0b\u65b9\u7684\u5173\u8282\u6570\u503c\u4ecd\u4f1a\u968f\u65f6\u95f4\u53d8\u5316\u3002" },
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
function filmTrack({ link, value, after, by }) {
  let [t, v] = [0, 0];
  return { link, value, when: after.map((d) => (t += d)), what: by.map((d) => (v += d)) };
}

function filmValue({ when, what }, picture) {
  if (!when.length) return 0;
  let [low, high] = [0, when.length - 1];
  if (picture >= when[high]) return what[high] * FILM_STEP;
  while (high - low > 1) {
    const middle = (low + high) >> 1;
    if (when[middle] <= picture) low = middle;
    else high = middle;
  }
  const share = (picture - when[low]) / (when[high] - when[low]);
  return (what[low] + share * (what[high] - what[low])) * FILM_STEP;
}

/** Seven values of every link; those of a joint that has one stand first. */
function filmValues(film, tracks, seconds) {
  const picture = Math.min(Math.max(seconds / film.every, 0), Math.max(film.pictures - 1, 0));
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

// ---------------------------------------------------------------------------
// The picture

const FILM_COLOURS = [[0.36, 0.55, 0.8], [0.88, 0.6, 0.3], [0.42, 0.68, 0.55], [0.72, 0.5, 0.72], [0.78, 0.73, 0.4], [0.5, 0.68, 0.76]];
const FILM_AROUND = [0.62, 0.62, 0.64];
/** Half the angle of view, as a tangent. */
const FILM_LENS = Math.tan((16 * Math.PI) / 180);
const FILM_GRID = 10;

const FILM_VERTEX = `attribute vec3 place, facing; uniform mat4 view; uniform vec4 pose[3]; varying vec3 way;
void main() {
  vec4 p = vec4(place, 1.0);
  way = vec3(dot(pose[0].xyz, facing), dot(pose[1].xyz, facing), dot(pose[2].xyz, facing));
  gl_Position = view * vec4(dot(pose[0], p), dot(pose[1], p), dot(pose[2], p), 1.0);
}`;
const FILM_FRAGMENT = `precision mediump float; varying vec3 way; uniform vec3 colour; uniform float lit;
void main() {
  vec3 n = normalize(way + vec3(0.0, 0.0, 1e-6));
  float light = 0.42 + 0.5 * max(dot(n, vec3(0.36, -0.48, 0.8)), 0.0) + 0.16 * max(dot(n, vec3(-0.8, 0.6, 0.0)), 0.0);
  gl_FragColor = vec4(colour * mix(1.0, light, lit), 1.0);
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
  const place = Object.fromEntries(["view", "pose", "colour", "lit"].map((n) => [n, gl.getUniformLocation(program, n)]));

  const floats = [];
  const body = (link, solid, colour) => {
    const corners = filmSolid(solid.shape);
    const one = { link, pose: solid.pose, colour, first: floats.length / 6, count: corners.length / 6 };
    for (const x of corners) floats.push(x);
    return one;
  };
  const bodies = [
    ...film.around.map((s) => body(-1, s, FILM_AROUND)),
    ...film.links.flatMap((l, i) => l.solids.map((s) => body(i, s, FILM_COLOURS[i % FILM_COLOURS.length]))),
  ];
  const lines = { first: floats.length / 6, count: 8 * FILM_GRID + 4 };
  for (let i = -FILM_GRID; i <= FILM_GRID; i++) {
    for (const [x, y] of [[i, -FILM_GRID], [i, FILM_GRID], [-FILM_GRID, i], [FILM_GRID, i]]) floats.push(x, y, 0, 0, 0, 1);
  }
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(floats), gl.STATIC_DRAW);
  ["place", "facing"].forEach((name, i) => {
    const at = gl.getAttribLocation(program, name);
    gl.enableVertexAttribArray(at);
    gl.vertexAttribPointer(at, 3, gl.FLOAT, false, 24, 12 * i);
  });
  gl.enable(gl.DEPTH_TEST);

  const put = (pose, size = 1) => {
    const rows = filmMath.rows(pose.turn);
    gl.uniform4fv(place.pose, rows.flatMap((r, i) => [...r.map((x) => x * size), pose.at[i]]));
  };
  return {
    gl,
    /** `only`: a single link, for a test. */
    draw(poses, view, square, dark, only = null) {
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.uniformMatrix4fv(place.view, false, view);
      gl.uniform1f(place.lit, 1);
      for (const b of bodies) {
        if (only !== null && b.link !== only) continue;
        put(b.link < 0 ? b.pose : filmMath.then(poses[b.link], b.pose));
        gl.uniform3fv(place.colour, b.colour);
        gl.drawArrays(gl.TRIANGLES, b.first, b.count);
      }
      if (only !== null) return;
      put({ at: [0, 0, 0], turn: [1, 0, 0, 0] }, square);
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

// ---------------------------------------------------------------------------

function filmPlayer(film) {
  const lang = (navigator.languages ?? [navigator.language]).map((l) => l.slice(0, 2)).find((l) => l in FILM_TEXTS) ?? "en";
  const texts = FILM_TEXTS[lang];
  document.documentElement.lang = { en: "en-US", zh: "zh-CN" }[lang];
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

  // The camera stands still for the whole film, so it has to see every moment of it.
  const low = [Infinity, Infinity, Infinity];
  const high = low.map((x) => -x);
  const moments = Math.min(film.pictures, 60) || 1;
  for (let i = 0; i < moments; i++) {
    const there = filmPoses(film, filmValues(film, tracks, moments > 1 ? (end * i) / (moments - 1) : 0));
    film.links.forEach((l, k) => l.solids.forEach((s) => {
      const [p, r] = [filmMath.apply(there[k], s.pose.at), filmReach(s.shape)];
      p.forEach((x, a) => ([low[a], high[a]] = [Math.min(low[a], x - r), Math.max(high[a], x + r)]));
    }));
  }
  const seen = high[0] >= low[0];
  const middle = seen ? low.map((x, a) => (x + high[a]) / 2) : [0, 0, 0];
  const size = seen ? Math.hypot(...low.map((x, a) => high[a] - x)) / 2 || 1 : 1;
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
    const row = (axis, s) => [...axis.map((x) => x * s), -filmMath.dot(axis, middle) * s];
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
  function draw() {
    asked = false;
    if (!stage) return;
    const scale = Math.min(devicePixelRatio || 1, 2);
    const [w, h] = [canvas.clientWidth, canvas.clientHeight].map((x) => Math.max(1, Math.round(x * scale)));
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
    stage.draw(poses, view(), square, dark.matches, only);
  }
  const redraw = () => {
    if (!asked) requestAnimationFrame(draw);
    asked = true;
  };

  const button = el("button", { type: "button", textContent: texts.play, disabled: end === 0 });
  const slider = el("input", { type: "range", min: 0, max: Math.max(film.pictures - 1, 0), step: 1, value: 0, disabled: end === 0 });
  slider.setAttribute("aria-label", texts.time);
  const clock = el("output");
  const joints = film.links.flatMap((l, i) => (l.moves === "Not" ? [] : [{ l, i, cell: el("td") }]));
  const table = el("table", {}, el("tbody", {}, ...joints.map(({ l, cell }) => el("tr", {}, el("th", { scope: "row", textContent: l.name }), cell))));

  function show(t) {
    seconds = Math.min(Math.max(t, 0), end);
    values = filmValues(film, tracks, seconds);
    poses = filmPoses(film, values);
    slider.value = film.every > 0 ? Math.round(seconds / film.every) : 0;
    clock.textContent = `${seconds.toFixed(2)} / ${end.toFixed(2)} s`;
    slider.setAttribute("aria-valuetext", `${seconds.toFixed(2)} s`);
    for (const { l, i, cell } of joints) {
      const v = values[i];
      if (l.moves.About) cell.textContent = `${number((v[0] * 180) / Math.PI, 1)}\u00b0`;
      else if (l.moves.Along) cell.textContent = `${number(v[0] * 1000, 1)} mm`;
      else cell.textContent = `${v.slice(0, 3).map((x) => number(x, 3)).join(", ")} m`;
    }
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
  dark.addEventListener("change", redraw);
  new ResizeObserver(redraw).observe(canvas);

  const grid = square >= 1 ? `${square} m` : `${Number((square * 1000).toPrecision(1))} mm`;
  const node = el("div", { className: "film" }, stage ? canvas : "", el("div", { className: "bar" }, button, slider, clock),
    el("p", { textContent: stage ? texts.hint(grid) : texts.blind }), table);
  show(0);
  return { node, canvas, stage, camera, show, play, pause, project, draw, now: () => ({ seconds, poses, playing: playing !== null }), alone: (link) => ((only = link), draw()) };
}
