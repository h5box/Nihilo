// The device in three dimensions. It stands still until something changes: a
// frame is drawn only when one is asked for. Millimetres, z up from the
// component side of the board, as everywhere in Nihilo.

/** Lights that throw a shadow each: a cluster for the lamp, the rest for the
 *  bright room around it. */
const LAMPS = 6;
const LIGHTS = 16;
/** While nothing moves, the picture is drawn again with other lights and laid
 *  over itself, until its shadows are soft and its edges smooth. */
const ROUNDS = 24;
const PATIENCE_MS = 1500;
/** What slides together: the board with its parts, the lid with its buttons, the
 *  base, the screws, what stands around the device. */
const GROUP = { board: 0, part: 0, lid: 1, plunger: 1, base: 2, screw: 3, solid: 4 };
const PRINTED = new Set(["lid", "plunger", "base", "solid"]);
/** Between lid and base one sees a line even when they touch, millimetres. */
const SEAM = 0.15;
const MOVE_MS = 550;
/** Half the angle of view, as a tangent. */
const LENS = Math.tan((14 * Math.PI) / 180);
const HOME = { turn: -0.42, tilt: 0.72 };
const STILL_MS = 140;
/** Of the picture of the shadows on the table. */
const TABLE_PIXELS = 256;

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

  // Points in the same place are one point, however often they are listed.
  const places = new Map();
  const place = new Uint32Array(m.points);
  for (let i = 0; i < m.points; i++) {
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
  return { points, index, normals, runs: m.runs };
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
    const body = { ...box(v), part: item.part, group: GROUP[item.kind] };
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

// ---------------------------------------------------------------------------
// Programs of the graphics card

const VERTEX = `#version 300 es
precision highp float;
layout(location = 0) in vec3 place;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec4 paint;
layout(location = 3) in uvec4 what;
uniform mat4 lens;
uniform float lift;
out vec3 spot;
out vec3 facing;
out vec4 colour;
flat out int flags;
flat out int part;
void main() {
  spot = place + vec3(0., 0., lift);
  facing = normal;
  colour = paint;
  flags = int(what.x);
  part = int(what.z) + 256 * int(what.w);
  gl_Position = lens * vec4(spot, 1.);
}`;

/** How far everything is from one of the lights. */
const SHADE_VERTEX = `#version 300 es
precision highp float;
layout(location = 0) in vec3 place;
uniform vec3 side, over, toward, centre;
uniform float lift, radius;
void main() {
  vec3 q = (place + vec3(0., 0., lift) - centre) / radius;
  gl_Position = vec4(dot(q, side), dot(q, over), -dot(q, toward), 1.);
}`;
const NOTHING = `#version 300 es
void main() {}`;

const LIGHT = `
const int LIGHTS = ${LIGHTS};
const int LAMPS = ${LAMPS};
uniform vec3 centre;
uniform float radius, grain;
uniform vec3 side[LIGHTS], over[LIGHTS], toward[LIGHTS], shine[LIGHTS];
uniform highp sampler2DArrayShadow shades;

/** What arrives at a surface; how much of the room and of the lamp it sees. */
vec3 arriving(vec3 p, vec3 n, vec2 aside, out float room, out float lamp) {
  // From a little above the surface, so that it does not shade itself.
  vec3 q = (p + n * grain * 1.6 - centre) / radius;
  vec3 all = vec3(0.);
  vec2 seen = vec2(0.), whole = vec2(1e-4);
  for (int i = 0; i < LIGHTS; i++) {
    float slant = dot(n, toward[i]);
    if (slant <= 0.) continue;
    vec3 at = vec3(dot(q, side[i]), dot(q, over[i]), -dot(q, toward[i])) * .5 + .5;
    float open = texture(shades, vec4(at.xy + aside, float(i), at.z - .0008));
    all += shine[i] * slant * open;
    vec2 which = i < LAMPS ? vec2(0., slant) : vec2(slant, 0.);
    seen += which * open;
    whole += which;
  }
  room = seen.x / whole.x;
  lamp = seen.y / whole.y;
  return all;
}
`;

const BODY = `#version 300 es
precision highp float;
in vec3 spot;
in vec3 facing;
in vec4 colour;
flat in int flags;
flat in int part;
uniform vec3 eye;
uniform float way;        // -1 for a look from below
uniform sampler2D topSide, bottomSide, warmth, parts;
uniform vec4 board;       // width, height, margin of the pictures, radius of the corners
uniform vec3 metal;       // of the pads
uniform float heat;       // 1 where temperatures are shown
uniform vec3 ramp[5];
uniform float here;       // how much of what slides away is still there
uniform int chosen;
uniform vec3 accent;
uniform vec4 glow[4];     // place and strength of the lights of the device
uniform vec3 hue[4];
out vec4 result;
${LIGHT}

vec3 warm(float t) {
  float x = clamp(t, 0., 1.) * 4.;
  int i = min(int(x), 3);
  return mix(ramp[i], ramp[i + 1], x - float(i));
}

/** A studio: a grey room with a light box overhead and one on either side. Rough
 *  surfaces see it blurred. */
vec3 studio(vec3 d, float rough) {
  d.z *= way;
  float soft = .03 + rough * rough;
  float near = 1. / (1. + 2. * soft);
  vec3 c = mix(vec3(.14), vec3(.56, .57, .6), smoothstep(-.2 - soft, .75 + soft, d.z));
  float box = smoothstep(-soft, soft, d.z - .8) * near;
  float left = smoothstep(-soft, soft, .2 - abs(d.z - .42)) * smoothstep(-soft, soft, dot(d, vec3(-.8, -.6, 0.)) - .35) * near;
  float right = smoothstep(-soft, soft, .13 - abs(d.z - .3)) * smoothstep(-soft, soft, dot(d, vec3(.94, -.34, 0.)) - .55) * near;
  return c + vec3(1.35, 1.34, 1.3) * box + vec3(1.5, 1.46, 1.4) * left + vec3(.9, .95, 1.) * right;
}

vec3 toned(vec3 c) {
  // Bright colours give way to white instead of being cut off.
  float peak = max(c.r, max(c.g, c.b));
  const float start = .74;
  if (peak > start) {
    float now = 1. - (1. - start) * (1. - start) / (peak + 1. - 2. * start);
    c = mix(c * now / peak, vec3(now), 1. - 1. / (.12 * (peak - now) + 1.));
  }
  return mix(c * 12.92, 1.055 * pow(max(c, vec3(0.)), vec3(1. / 2.4)) - .055, step(.0031308, c));
}

vec3 painted(vec2 p, bool top) {
  // The white around the board is no part of it.
  vec2 r = p - board.xy * .5, d = abs(r) - board.xy * .5 + board.w;
  vec2 out_ = min(d.x, d.y) > 0. ? normalize(d) : d.x > d.y ? vec2(1., 0.) : vec2(0., 1.);
  float inside = -(length(max(d, 0.)) + min(max(d.x, d.y), 0.) - board.w);
  p -= sign(r) * out_ * max(.1 - inside, 0.);
  vec2 at = (p + board.z) / (board.xy + 2. * board.z);
  return top ? texture(topSide, vec2(at.x, 1. - at.y)).rgb : texture(bottomSide, 1. - at).rgb;
}

void main() {
  if (here < 1. && fract(52.9829189 * fract(dot(gl_FragCoord.xy, vec2(.06711056, .00583715)))) > here) discard;
  vec3 n = normalize(facing);
  vec3 toEye = normalize(eye - spot);
  // Triangles without an area, which close gaps, face where a neighbour does. At
  // the outline of a body that may be the wall behind.
  if (dot(n, toEye) < -.1) discard;
  vec3 base = pow(colour.rgb, vec3(2.2));
  float rough = colour.a;
  float shiny = float(flags & 1);
  int kind = flags >> 2;
  if (kind == 1) {
    if (abs(facing.z) > .5) base = painted(spot.xy, facing.z > 0.);
    else if (all(greaterThan(spot.xy, vec2(.3))) && all(lessThan(spot.xy, board.xy - .3))) {
      // The wall of a hole is plated where there is a pad around it.
      vec3 rim = painted(spot.xy - facing.xy * .2, true);
      if (distance(rim, metal) < .12) base = rim;
    }
    shiny = 1. - smoothstep(.05, .14, distance(base, metal));
    rough = mix(.45, .34, shiny);
  } else if (kind == 2) {
    // Printed in layers of 0.2 mm, which one sees from near.
    float layers = spot.z / .2;
    float fine = 1. - smoothstep(.12, .45, fwidth(layers));
    n = normalize(n + vec3(0., 0., .2 * sin(6.2832 * layers) * fine * (1. - abs(n.z))));
  }

  float room, lamp;
  vec3 light = arriving(spot, n, vec2(0.), room, lamp);
  float bright = dot(light, vec3(.3333));
  float slant = max(dot(n, toEye), 1e-3);
  // The mask of a board is a little matt, which keeps its colour deep.
  vec3 own = mix(vec3(kind == 1 ? .018 : .04), base, shiny);
  vec3 c = base * (1. - shiny) * (light + .07 * (.3 + room));
  // How much a surface mirrors, by how flat one looks at it.
  vec4 r = rough * vec4(-1., -.0275, -.572, .022) + vec4(1., .0425, 1.04, -.04);
  float bend = min(r.x * r.x, exp2(-9.28 * slant)) * r.x + r.y;
  vec2 share = vec2(-1.04, 1.04) * bend + r.zw;
  float open = clamp(pow(slant + room, exp2(-16. * rough - 1.)) - 1. + room, 0., 1.);
  vec3 mirrored = studio(reflect(-toEye, n), rough) * (own * share.x + share.y) * open;

  vec4 state = texelFetch(parts, ivec2(max(part - 3, 0), 0), 0);
  for (int i = 0; i < 4; i++) {
    vec3 to = glow[i].xyz - spot;
    float far = dot(to, to);
    c += base * hue[i] * glow[i].w * (max(dot(n, to) / sqrt(far), 0.) + .15) / (1. + .22 * far);
  }
  c += mirrored;
  if ((flags & 2) != 0) c += state.rgb * (2.2 + base);
  if (heat > 0. && (kind == 1 || part >= 3)) {
    vec3 tint = warm(part >= 3 ? state.a : texture(warmth, spot.xy / board.xy).r) * (bright * .75 + .2);
    if (kind == 1) tint *= mix(1., .55 + dot(base, vec3(.3, .6, .1)), .6);
    c = mix(c, tint + mirrored * .2, .9);
  }
  // Not over a temperature, which would become another one.
  else if (chosen == part && chosen >= 3) c = mix(c, accent * (.25 + bright), .2);
  result = vec4(toned(c), 1.);
}`;

/** The table on which the device lies, of which one sees nothing but shadows:
 *  first how much light gets to each place, then that seen from the eye. */
const TABLE_VERTEX = `#version 300 es
precision highp float;
uniform mat4 lens;
uniform vec3 middle;
uniform float reach;
uniform bool flat_;
out vec3 spot;
out vec2 at;
void main() {
  at = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  spot = middle + vec3((at * 2. - 1.) * reach, 0.);
  gl_Position = flat_ ? vec4(at * 2. - 1., 0., 1.) : lens * vec4(spot, 1.);
}`;
const TABLE_LIGHT = `#version 300 es
precision highp float;
in vec3 spot;
out vec4 result;
${LIGHT}
void main() {
  // Soft from the start: it is seen all the time and drawn only once.
  float all = 0.;
  for (int i = 0; i < 12; i++) {
    float room, lamp, far = sqrt((float(i) + .5) / 12.), turn = 2.4 * float(i);
    arriving(spot, vec3(0., 0., 1.), .055 * far * vec2(cos(turn), sin(turn)), room, lamp);
    all += .62 * room + .38 * lamp;
  }
  result = vec4(all / 12.);
}`;
const TABLE = `#version 300 es
precision highp float;
in vec2 at;
uniform sampler2D lit;
uniform float dark;
out vec4 result;
void main() {
  float edge = 1. - smoothstep(.55, 1., length(at * 2. - 1.));
  result = vec4(0., 0., 0., (1. - texture(lit, at).r) * dark * edge);
}`;

/** Flat things in space: what a display shows, and the shine around a light. */
const FLAT_VERTEX = `#version 300 es
precision highp float;
uniform mat4 lens;
uniform vec3 corner, along, across;
out vec2 uv;
void main() {
  uv = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  gl_Position = lens * vec4(corner + along * uv.x + across * uv.y, 1.);
}`;
const FLAT = `#version 300 es
precision highp float;
in vec2 uv;
uniform sampler2D picture;
uniform vec4 halo;
out vec4 result;
void main() {
  float r = length(uv * 2. - 1.);
  float s = max(1. - r, 0.);
  if (halo.a > 0.) result = vec4(halo.rgb * halo.a * (s * s * .55 + .8 * exp(-26. * r * r)), 0.);
  else result = vec4(texture(picture, vec2(uv.x, 1. - uv.y)).rgb, 0.);
}`;

const WHOLE = `#version 300 es
void main() { gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4. - 1., 0., 1.); }`;
/** The picture itself, or the average of all pictures so far. */
const COPY = `#version 300 es
precision highp float;
uniform sampler2D picture;
out vec4 result;
void main() { result = vec4(texelFetch(picture, ivec2(gl_FragCoord.xy), 0).rgb, 1.); }`;
/** The chosen part alone, and a line around it. */
const MASK = `#version 300 es
precision highp float;
flat in int part;
uniform int chosen;
out vec4 result;
void main() {
  if (part != chosen) discard;
  result = vec4(1.);
}`;
const OUTLINE = `#version 300 es
precision highp float;
uniform sampler2D mask;
uniform vec3 accent;
uniform float wide;
out vec4 result;
void main() {
  vec2 size = vec2(textureSize(mask, 0)), at = gl_FragCoord.xy / size;
  float around = 0.;
  for (int i = 0; i < 16; i++) around = max(around, texture(mask, at + wide / size * vec2(cos(.3927 * float(i)), sin(.3927 * float(i)))).r);
  result = vec4(accent, 1.) * around * (1. - texture(mask, at).r);
}`;

/** A program and the places of what one can set in it. */
function program(gl, vertex, fragment) {
  const p = gl.createProgram();
  for (const [kind, text] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
    const s = gl.createShader(kind);
    gl.shaderSource(s, text);
    gl.compileShader(s);
    gl.attachShader(p, s);
  }
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS) && !gl.isContextLost()) {
    throw new Error([gl.getProgramInfoLog(p), ...gl.getAttachedShaders(p).map((s) => gl.getShaderInfoLog(s))].join("\n"));
  }
  return { p, at: once((name) => gl.getUniformLocation(p, name)) };
}

// ---------------------------------------------------------------------------

class Stage {
  /** `tell` has `picked(part)` and `hovered(part, x, y)`. */
  constructor(canvas, model, tell) {
    this.canvas = canvas;
    this.model = model;
    this.tell = tell;
    this.shape = build(model);
    this.items = new Map(model.items.filter((i) => i.part !== undefined).map((i) => [i.part, i]));
    this.closable = model.items.some((i) => ["lid", "base", "solid"].includes(i.kind));
    this.mode = this.closable ? "closed" : "board";
    this.heat = 0;
    this.chosen = null;
    [this.frames, this.scale, this.pace, this.round] = [0, 1, 16, 0];
    [this.shots, this.shining] = [new Map(), new Map()];
    /** What moves by itself: the parts of the device, and the eye. */
    this.motions = new Map();
    this.pose = this.goal(this.mode);
    this.eye = { ...HOME, near: 1, shift: [0, 0] };
    this.start();
    canvas.addEventListener("webglcontextlost", (e) => {
      e.preventDefault();
      this.gl = null;
    });
    canvas.addEventListener("webglcontextrestored", () => this.start());
    new ResizeObserver(() => this.redraw()).observe(canvas);
    // Nothing is drawn while another part of the page is read, but one picture is
    // ready for whoever comes.
    this.inSight = false;
    new IntersectionObserver((entries) => {
      this.inSight = entries.at(-1).isIntersecting;
      this.unhurried = 0;
      this.tick();
    }, { rootMargin: "120px" }).observe(canvas);
    this.controls();
  }

  /** Everything the graphics card needs; again when it has lost it all. */
  start() {
    const gl = this.canvas.getContext("webgl2", { antialias: false, depth: false, powerPreference: "low-power" });
    if (!gl) throw new Error("no WebGL 2");
    [this.gl, this.painted, this.ready] = [gl, 0, false];
    // Averages of many pictures need more than 8 bits.
    this.fine = gl.getExtension("EXT_color_buffer_float") || gl.getExtension("EXT_color_buffer_half_float") ? gl.RGBA16F : gl.RGBA8;
    this.programs = {
      body: program(gl, VERTEX, BODY),
      shade: program(gl, SHADE_VERTEX, NOTHING),
      tableLight: program(gl, TABLE_VERTEX, TABLE_LIGHT),
      table: program(gl, TABLE_VERTEX, TABLE),
      flat: program(gl, FLAT_VERTEX, FLAT),
      copy: program(gl, WHOLE, COPY),
      mask: program(gl, VERTEX, MASK),
      outline: program(gl, WHOLE, OUTLINE),
    };
    this.bodies = gl.createVertexArray();
    gl.bindVertexArray(this.bodies);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, this.shape.bytes, gl.STATIC_DRAW);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, BYTES, 0);
    gl.vertexAttribPointer(1, 3, gl.BYTE, true, BYTES, 12);
    gl.vertexAttribPointer(2, 4, gl.UNSIGNED_BYTE, true, BYTES, 16);
    gl.vertexAttribIPointer(3, 4, gl.UNSIGNED_BYTE, BYTES, 20);
    for (let i = 0; i < 4; i++) gl.enableVertexAttribArray(i);
    this.empty = gl.createVertexArray();

    // The lights of moving pictures stay; those that refine a still one change.
    this.shadeSize = this.canvas.clientWidth < 600 ? 768 : 1024;
    this.shades = [this.shadeMaps(), this.shadeMaps()];
    this.target = gl.createFramebuffer();
    this.top = this.photo("board-top");
    this.bottom = this.photo("board-bottom");
    this.warmth = this.texture(gl.LINEAR);
    this.partStates = this.texture(gl.NEAREST);
    this.pictures = new Map(this.model.screens.map((s) => [s.part, this.texture(gl.NEAREST)]));
    this.table = this.texture(gl.LINEAR);
    gl.texStorage2D(gl.TEXTURE_2D, 1, this.fine, TABLE_PIXELS, TABLE_PIXELS);
    [this.canvasSize, this.frame, this.layers, this.pictureLayers] = [null, {}, [], []];
    this.warmMap();
    this.moment(this.shots, this.shining);
    this.unlit();
  }

  /** The device has changed its shape: all shadows are wrong. */
  unlit() {
    [this.baked, this.tableRounds] = [null, 0];
    this.redraw();
  }

  texture(filter) {
    const gl = this.gl;
    const t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return t;
  }

  shadeMaps() {
    const gl = this.gl;
    const t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, t);
    gl.texStorage3D(gl.TEXTURE_2D_ARRAY, 1, gl.DEPTH_COMPONENT16, this.shadeSize, this.shadeSize, LIGHTS);
    for (const [k, v] of [
      [gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE], [gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL],
      [gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR],
      [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE],
    ]) gl.texParameteri(gl.TEXTURE_2D_ARRAY, k, v);
    return t;
  }

  /** The picture of one side of the board. */
  photo(id) {
    const gl = this.gl;
    const t = this.texture(gl.LINEAR);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.SRGB8_ALPHA8, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([20, 80, 50, 255]));
    PICTURES[id].decode().then(() => {
      if (this.gl !== gl || gl.isContextLost()) return;
      gl.bindTexture(gl.TEXTURE_2D, t);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.SRGB8_ALPHA8, gl.RGBA, gl.UNSIGNED_BYTE, PICTURES[id]);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      const sharp = gl.getExtension("EXT_texture_filter_anisotropic");
      if (sharp) gl.texParameteri(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 8);
      this.painted++;
      this.redraw();
    });
    return t;
  }

  /** Temperatures of the board, from the coldest to the hottest thing on it. */
  warmMap() {
    const { gl } = this;
    const { heat } = DATA;
    const cells = heat ? warmCells(heat).map((c) => Math.round(warmShare(c) * 255)) : [0];
    gl.bindTexture(gl.TEXTURE_2D, this.warmth);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, heat?.columns ?? 1, heat?.rows ?? 1, 0, gl.RED, gl.UNSIGNED_BYTE, Uint8Array.from(cells));
  }

  // --- what is where

  /** How far each group slides and how much of it is there in a state. */
  goal(mode) {
    const [board, lid, base] = this.shape.groups;
    const height = (g) => (g.count ? g.high[2] - g.low[2] : 0);
    const wide = Math.max(board.high[0] - board.low[0], board.high[1] - board.low[1]);
    if (mode === "closed") return { lift: [0, SEAM, 0, 0, 0], here: [1, 1, 1, 1, 1] };
    const up = 0.42 * wide + 0.6 * height(lid);
    const down = -0.3 * wide - 0.4 * height(base);
    return { lift: [0, up, down, down - 0.24 * wide, 0], here: mode === "opened" ? [1, 1, 1, 1, 0] : [1, 0, 0, 0, 0] };
  }

  /** The box around everything that is there. */
  extent(pose) {
    const [low, high] = [[1e9, 1e9, 1e9], [-1e9, -1e9, -1e9]];
    this.shape.groups.forEach((g, i) => {
      if (!g.count || pose.here[i] < 0.5) return;
      for (let k = 0; k < 3; k++) {
        const lift = k === 2 ? pose.lift[i] : 0;
        low[k] = Math.min(low[k], g.low[k] + lift);
        high[k] = Math.max(high[k], g.high[k] + lift);
      }
    });
    return { low, high, centre: low.map((v, k) => (v + high[k]) / 2), radius: Math.hypot(...low.map((v, k) => high[k] - v)) / 2 };
  }

  homeTilt() {
    return this.mode === "opened" ? 0.34 : HOME.tilt;
  }

  /** Where the eye has to be to see all of it: from where one starts, and from
   *  above unless it is open, so that turning it cuts nothing off. */
  framing(pose) {
    const { low, high, centre } = this.extent(pose);
    const aspect = this.canvas.clientWidth / Math.max(this.canvas.clientHeight, 1) || 1;
    let far = 0;
    for (const [turn, tilt] of this.mode === "opened" ? [[HOME.turn, this.homeTilt()]] : [[HOME.turn, HOME.tilt], [0, 1.5]]) {
      const { right, up, back } = directions(turn, tilt);
      for (let i = 0; i < 8; i++) {
        const p = [0, 1, 2].map((k) => ((i >> k) & 1 ? high[k] : low[k]) - centre[k]);
        far = Math.max(far, v3.dot(p, back) + Math.max(Math.abs(v3.dot(p, right)) / (LENS * aspect), Math.abs(v3.dot(p, up)) / LENS));
      }
    }
    return { centre, far: far * 1.1 };
  }

  /** From the world to the screen, as rows of a matrix, and where the eye is.
   *  `off` moves the picture by a share of its size. */
  lens(off = [0, 0]) {
    const { turn, tilt, near, shift } = this.eye;
    const { right, up, back } = directions(turn, tilt);
    const { centre, far: whole } = this.between ?? this.framing(this.pose);
    const far = whole * near;
    const eye = v3.add(v3.add(v3.add(centre, right, shift[0]), up, shift[1]), back, far);
    const aspect = this.canvas.clientWidth / Math.max(this.canvas.clientHeight, 1) || 1;
    const [zn, zf] = [Math.max(far * 0.04, 0.5), far + 5 * this.extent(this.pose).radius];
    const row = (v, by) => [...v.map((x) => x / by), -v3.dot(v, eye) / by];
    const depth = row(back, -1);
    const rows = [
      row(right, LENS * aspect).map((v, i) => v + off[0] * depth[i]),
      row(up, LENS).map((v, i) => v + off[1] * depth[i]),
      depth.map((v, i) => (v * (zf + zn)) / (zf - zn) - (i === 3 ? (2 * zf * zn) / (zf - zn) : 0)),
      depth,
    ];
    return { rows, matrix: new Float32Array([0, 1, 2, 3].flatMap((c) => rows.map((r) => r[c]))), eye, right, up, back, aspect };
  }

  /** A point of the device on the canvas, in pixels of the page. */
  project(p) {
    const [x, y, , w] = this.lens().rows.map((r) => r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3]);
    return [((x / w + 1) / 2) * this.canvas.clientWidth, ((1 - y / w) / 2) * this.canvas.clientHeight];
  }

  /** From the frame of a part to the world. */
  placed(part, [px, py, pz]) {
    const { at: o, x, y, up } = this.items.get(part);
    return [o[0] + x[0] * px + y[0] * py, o[1] + x[1] * px + y[1] * py, o[2] + up * pz];
  }

  // --- changes

  /** Lets the device slide open, shut, or down to the board. */
  show(mode) {
    if (mode === this.mode) return;
    const [from, before, flat] = [this.between ?? this.framing(this.pose), this.pose, this.homeTilt()];
    this.mode = mode;
    const goal = this.goal(mode);
    const to = this.framing(goal);
    this.look({ tilt: clamp(this.eye.tilt + this.homeTilt() - flat, -1.55, 1.55), near: 1, shift: [0, 0] });
    this.animate("pose", (s) => {
      this.pose = {
        lift: goal.lift.map((v, i) => mix(before.lift[i], v, s)),
        here: goal.here.map((v, i) => mix(before.here[i], v, v < before.here[i] ? Math.min(1.6 * s, 1) : s)),
      };
      this.between = s < 1 ? { centre: from.centre.map((v, k) => mix(v, to.centre[k], s)), far: mix(from.far, to.far, s) } : null;
      this.unlit();
    });
  }

  /** Swings the eye to another place. */
  look(to) {
    const from = this.eye;
    this.animate("eye", (s) => {
      this.eye = {
        turn: mix(from.turn, to.turn ?? from.turn, s),
        tilt: mix(from.tilt, to.tilt ?? from.tilt, s),
        near: mix(from.near, to.near ?? from.near, s),
        shift: from.shift.map((v, k) => mix(v, (to.shift ?? from.shift)[k], s)),
      };
    });
  }

  reset() {
    this.look({ turn: HOME.turn, tilt: this.homeTilt(), near: 1, shift: [0, 0] });
  }

  turnOver() {
    this.look({ tilt: this.eye.tilt > 0 ? -Math.max(this.eye.tilt, 0.5) : Math.max(-this.eye.tilt, 0.5) });
  }

  zoom(by) {
    this.motions.delete("eye");
    this.eye = { ...this.eye, near: clamp(this.eye.near * by, 0.12, 2.2) };
    this.redraw();
  }

  /** Calls `step` with 0 to 1 until it has arrived. */
  animate(what, step) {
    const begin = performance.now();
    const time = still.matches ? 0 : MOVE_MS;
    this.motions.set(what, (now) => {
      const s = time ? clamp((now - begin) / time, 0, 1) : 1;
      if (s === 1) this.motions.delete(what);
      step(smooth(s));
    });
    this.redraw();
  }

  warm(on) {
    this.heat = on ? 1 : 0;
    this.redraw();
  }

  choose(part) {
    this.chosen = part;
    this.redraw();
  }

  /** What displays and lights show: pictures as canvases, colours as `#rrggbb`. */
  moment(shots, shining) {
    [this.shots, this.shining] = [shots, shining];
    const { gl } = this;
    if (!gl) return;
    for (const [part, texture] of this.pictures) {
      gl.bindTexture(gl.TEXTURE_2D, texture);
      const shot = shots.get(part);
      if (shot) gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, shot);
      else gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    }
    // Colour of its light and temperature of every part.
    const states = new Uint8Array(4 * DATA.parts.length);
    DATA.parts.forEach((p, i) => {
      const light = shining.get(i);
      if (light) states.set(channels(light).map((v) => Math.round(255 * linear(v))), 4 * i);
      if (DATA.heat && p.outline) states[4 * i + 3] = Math.round(255 * warmShare(p.heat?.chip_c ?? warmAt(p.outline)));
    });
    gl.bindTexture(gl.TEXTURE_2D, this.partStates);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, DATA.parts.length, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, states);
    this.redraw();
  }

  // --- drawing

  /** Something has changed. */
  redraw() {
    this.round = 0;
    this.changed = this.asked = performance.now();
    this.tick();
  }

  tick() {
    const due = this.inSight || (this.painted === 2 && !this.ready);
    if (this.waiting || !this.gl || !due) return;
    this.waiting = requestAnimationFrame((now) => {
      this.waiting = 0;
      if (!this.gl || this.gl.isContextLost()) return;
      for (const step of [...this.motions.values()]) step(now);
      const moving = this.inSight && (this.motions.size > 0 || performance.now() - this.changed < STILL_MS);
      this.fit(moving);
      if (moving) this.unhurried = 0;
      else this.unhurried ||= performance.now();
      this.draw(this.round++);
      this.ready = this.painted === 2;
      clearTimeout(this.rest);
      if (this.motions.size) this.redraw();
      else if (moving) this.rest = setTimeout(() => this.tick(), STILL_MS);
      else if (this.round < ROUNDS && performance.now() - this.unhurried < PATIENCE_MS) this.tick();
    });
  }

  /** As many pixels as the machine can draw while things move, all of them as
   *  soon as they rest. */
  fit(moving) {
    const { canvas } = this;
    if (moving) {
      this.pace = mix(this.pace, performance.now() - this.asked, 0.3);
      if (this.pace > 45) this.scale = Math.max(this.scale * 0.8, 0.3);
      else if (this.pace < 24) this.scale = Math.min(this.scale * 1.05, 1);
    }
    const dense = Math.min(devicePixelRatio || 1, 2) * (moving ? this.scale : 1);
    const size = [canvas.clientWidth, canvas.clientHeight].map((v) => Math.max(Math.round(v * dense), 1));
    if (String(size) === String(this.canvasSize)) return;
    [canvas.width, canvas.height] = this.canvasSize = size;
    this.round = 0;
    const { gl } = this;
    for (const r of this.layers) gl.deleteRenderbuffer(r);
    for (const t of this.pictureLayers) gl.deleteTexture(t);
    for (const f of Object.values(this.frame)) gl.deleteFramebuffer(f);
    const samples = Math.min(4, gl.getParameter(gl.MAX_SAMPLES));
    const layer = (format) => {
      const r = gl.createRenderbuffer();
      gl.bindRenderbuffer(gl.RENDERBUFFER, r);
      gl.renderbufferStorageMultisample(gl.RENDERBUFFER, samples, format, ...size);
      return r;
    };
    const picture = (format) => {
      const t = this.texture(gl.LINEAR);
      gl.texStorage2D(gl.TEXTURE_2D, 1, format, ...size);
      return t;
    };
    const target = (attach) => {
      const f = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, f);
      attach();
      return f;
    };
    const flat = (t) => target(() => gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0));
    const [colours, depths] = [layer(gl.RGBA8), layer(gl.DEPTH_COMPONENT24)];
    const [fresh, sum, mask] = [picture(gl.RGBA8), picture(this.fine), picture(gl.R8)];
    this.frame = {
      scene: target(() => {
        gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.RENDERBUFFER, colours);
        gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depths);
      }),
      fresh: flat(fresh), sum: flat(sum), mask: flat(mask),
    };
    [this.fresh, this.sum, this.mask] = [fresh, sum, mask];
    [this.layers, this.pictureLayers] = [[colours, depths], [fresh, sum, mask]];
  }

  /** What is to be seen, on a canvas that keeps it. */
  copy() {
    this.fit(false);
    for (let round = 0; round < 8; round++) this.draw(round);
    const { width, height } = this.canvas;
    const copy = el("canvas", { class: "paper", width, height });
    copy.getContext("2d").drawImage(this.canvas, 0, 0);
    this.redraw();
    return copy;
  }

  /** One picture; from the second round on it is laid over those before. */
  draw(round) {
    const { gl, canvas, programs, model } = this;
    this.frames++;
    const [w, h] = [canvas.width, canvas.height];
    const lens = this.lens([(halton(round, 2) - 0.5) / w * 2, (halton(round, 3) - 0.5) / h * 2]);
    this.light(round, this.eye.tilt < -0.06);

    const bind = (unit, target, texture) => (gl.activeTexture(gl.TEXTURE0 + unit), gl.bindTexture(target, texture), unit);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.frame.scene);
    gl.viewport(0, 0, w, h);
    gl.clearColor(...channels(ink("stage")), 1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST);
    if (!this.rig.below) {
      const { p, at } = programs.table;
      gl.useProgram(p);
      gl.bindVertexArray(this.empty);
      gl.uniformMatrix4fv(at("lens"), false, lens.matrix);
      gl.uniform3fv(at("middle"), this.rig.table);
      gl.uniform1f(at("reach"), this.rig.reach);
      gl.uniform1i(at("lit"), bind(1, gl.TEXTURE_2D, this.table));
      gl.uniform1f(at("dark"), Number(ink("shadow")) * clamp((this.eye.tilt + 0.06) * 6, 0, 1));
      gl.enable(gl.BLEND);
      gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE);
      gl.depthMask(false);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      gl.depthMask(true);
      gl.disable(gl.BLEND);
    }

    const { p, at } = programs.body;
    this.lit(programs.body);
    gl.uniformMatrix4fv(at("lens"), false, lens.matrix);
    gl.uniform3fv(at("eye"), lens.eye);
    gl.uniform1f(at("way"), this.rig.below ? -1 : 1);
    const { board } = model;
    gl.uniform4f(at("board"), board.width, board.height, board.margin, board.corner);
    gl.uniform3fv(at("metal"), board.metal.map((v) => linear(v / 255)));
    gl.uniform1f(at("heat"), this.heat);
    gl.uniform3fv(at("ramp"), WARM.flatMap((c) => channels(c).map(linear)));
    gl.uniform1i(at("chosen"), this.chosen == null ? -1 : this.chosen + 3);
    gl.uniform3fv(at("accent"), channels(ink("accent")).map(linear));
    gl.uniform1i(at("topSide"), bind(1, gl.TEXTURE_2D, this.top));
    gl.uniform1i(at("bottomSide"), bind(2, gl.TEXTURE_2D, this.bottom));
    gl.uniform1i(at("warmth"), bind(3, gl.TEXTURE_2D, this.warmth));
    gl.uniform1i(at("parts"), bind(4, gl.TEXTURE_2D, this.partStates));
    const shining = this.lamps();
    gl.uniform4fv(at("glow"), [0, 1, 2, 3].flatMap((i) => (shining[i] ? [...shining[i].at, 0.55] : [0, 0, 0, 0])));
    gl.uniform3fv(at("hue"), [0, 1, 2, 3].flatMap((i) => shining[i]?.hue ?? [0, 0, 0]));
    gl.bindVertexArray(this.bodies);
    // All bodies are closed: whoever sees a back looks through a gap finer than a
    // pixel.
    gl.enable(gl.CULL_FACE);
    this.groups(at, 0.01);
    gl.disable(gl.CULL_FACE);
    this.flats(lens, shining);
    if (this.chosen != null && this.items.has(this.chosen)) this.outline(lens);

    gl.disable(gl.DEPTH_TEST);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, this.frame.scene);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, this.frame.fresh);
    gl.blitFramebuffer(0, 0, w, h, 0, 0, w, h, gl.COLOR_BUFFER_BIT, gl.NEAREST);
    gl.useProgram(programs.copy.p);
    gl.bindVertexArray(this.empty);
    gl.uniform1i(programs.copy.at("picture"), 1);
    bind(1, gl.TEXTURE_2D, this.fresh);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.frame.sum);
    this.average(round, () => gl.drawArrays(gl.TRIANGLES, 0, 3));
    bind(1, gl.TEXTURE_2D, this.sum);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  /** Draws so that the result is the average of this round and those before. */
  average(round, draw) {
    const { gl } = this;
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.CONSTANT_ALPHA, gl.ONE_MINUS_CONSTANT_ALPHA);
    gl.blendColor(0, 0, 0, 1 / (round + 1));
    draw();
    gl.disable(gl.BLEND);
  }

  /** Draws the groups of which more than `least` is there, where they have slid to. */
  groups(at, least) {
    const { gl } = this;
    this.shape.groups.forEach((g, i) => {
      if (!g.count || this.pose.here[i] <= least) return;
      gl.uniform1f(at("lift"), this.pose.lift[i]);
      gl.uniform1f(at("here"), this.pose.here[i]);
      gl.drawArrays(gl.TRIANGLES, g.first, g.count);
    });
  }

  /** The lights of a round and what they cannot reach. */
  light(round, below) {
    const { gl } = this;
    if (this.rig?.below !== below) [this.baked, this.tableRounds] = [null, 0];
    const box = this.extent(this.pose);
    const radius = box.radius * 1.04;
    this.rig = { ...lights(below, round), below, radius, centre: box.centre, reach: 3.4 * radius, table: [box.centre[0], box.centre[1], box.low[2] - 0.02] };
    this.rig.shades = this.shades[round ? 1 : 0];
    if (round || !this.baked) {
      const { p, at } = this.programs.shade;
      gl.useProgram(p);
      gl.bindVertexArray(this.bodies);
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.target);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, null, 0);
      gl.viewport(0, 0, this.shadeSize, this.shadeSize);
      gl.enable(gl.DEPTH_TEST);
      gl.enable(gl.POLYGON_OFFSET_FILL);
      gl.polygonOffset(1.5, 3);
      gl.uniform3fv(at("centre"), box.centre);
      gl.uniform1f(at("radius"), radius);
      for (let i = 0; i < LIGHTS; i++) {
        gl.framebufferTextureLayer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, this.rig.shades, 0, i);
        gl.clear(gl.DEPTH_BUFFER_BIT);
        for (const name of ["side", "over", "toward"]) gl.uniform3fv(at(name), this.rig[name][i]);
        this.groups(at, 0.5);
      }
      gl.framebufferTextureLayer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, null, 0, 0);
      gl.disable(gl.POLYGON_OFFSET_FILL);
      if (!round) this.baked = true;
    }
    if (below || this.tableRounds > round) return;
    const { at } = this.programs.tableLight;
    this.lit(this.programs.tableLight);
    gl.bindVertexArray(this.empty);
    gl.uniform1i(at("flat_"), 1);
    gl.uniform3fv(at("middle"), this.rig.table);
    gl.uniform1f(at("reach"), this.rig.reach);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.target);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.table, 0);
    gl.viewport(0, 0, TABLE_PIXELS, TABLE_PIXELS);
    gl.disable(gl.DEPTH_TEST);
    this.average(this.tableRounds++, () => gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4));
  }

  /** Starts a program that knows the lights. */
  lit({ p, at }) {
    const { gl, rig } = this;
    gl.useProgram(p);
    gl.uniform3fv(at("centre"), rig.centre);
    gl.uniform1f(at("radius"), rig.radius);
    gl.uniform1f(at("grain"), (2 * rig.radius) / this.shadeSize);
    for (const name of ["side", "over", "toward", "shine"]) gl.uniform3fv(at(name), rig[name].flat());
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, rig.shades);
    gl.uniform1i(at("shades"), 0);
  }

  /** The lights of the device that shine at the moment, brightest first. */
  lamps() {
    return this.model.lights
      .filter((l) => this.shining.has(l.part) && this.items.has(l.part))
      .map((l) => ({ at: this.placed(l.part, [l.at[0], l.at[1], l.at[2] + 0.2]), hue: channels(this.shining.get(l.part)).map(linear), size: l.size }))
      .filter((l) => Math.max(...l.hue) > 0.01)
      .sort((a, b) => Math.max(...b.hue) - Math.max(...a.hue));
  }

  /** Displays and the shine of lights add to what is there. */
  flats(lens, shining) {
    const { gl } = this;
    const { p, at } = this.programs.flat;
    gl.useProgram(p);
    gl.bindVertexArray(this.empty);
    gl.uniformMatrix4fv(at("lens"), false, lens.matrix);
    gl.uniform1i(at("picture"), 1);
    gl.activeTexture(gl.TEXTURE1);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE);
    gl.depthMask(false);
    const draw = (corner, along, across) => {
      gl.uniform3fv(at("corner"), corner);
      gl.uniform3fv(at("along"), along);
      gl.uniform3fv(at("across"), across);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    };
    gl.uniform4f(at("halo"), 0, 0, 0, 0);
    for (const s of this.heat ? [] : this.model.screens) {
      const [x, y, z] = s.corner;
      const corner = this.placed(s.part, [x, y, z + 0.03]);
      const to = (dx, dy) => v3.add(this.placed(s.part, [x + dx, y + dy, z + 0.03]), corner, -1);
      gl.bindTexture(gl.TEXTURE_2D, this.pictures.get(s.part));
      draw(corner, to(s.size[0], 0), to(0, s.size[1]));
    }
    for (const l of shining) {
      const wide = 5 * l.size;
      gl.uniform4f(at("halo"), ...l.hue, 0.85);
      draw(v3.add(v3.add(l.at, lens.right, -wide / 2), lens.up, -wide / 2), lens.right.map((v) => v * wide), lens.up.map((v) => v * wide));
    }
    gl.depthMask(true);
    gl.disable(gl.BLEND);
  }

  /** A line around the chosen part, also where something stands before it. */
  outline(lens) {
    const { gl, canvas } = this;
    const body = this.shape.bodies.find((b) => b.part === this.chosen);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.frame.mask);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.disable(gl.DEPTH_TEST);
    const { mask, outline } = this.programs;
    gl.useProgram(mask.p);
    gl.uniformMatrix4fv(mask.at("lens"), false, lens.matrix);
    gl.uniform1i(mask.at("chosen"), this.chosen + 3);
    gl.uniform1f(mask.at("lift"), this.pose.lift[body.group]);
    gl.bindVertexArray(this.bodies);
    gl.drawArrays(gl.TRIANGLES, body.first, body.count);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.frame.scene);
    gl.useProgram(outline.p);
    gl.bindVertexArray(this.empty);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.mask);
    gl.uniform1i(outline.at("mask"), 1);
    gl.uniform1f(outline.at("wide"), (2.2 * canvas.width) / Math.max(canvas.clientWidth, 1));
    gl.uniform3fv(outline.at("accent"), channels(ink("accent")));
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.disable(gl.BLEND);
  }

  // --- hands

  /** The part at a point of the canvas, or within `wide` pixels of it; `null` for
   *  anything else. */
  pick(x, y, wide = 0) {
    const { eye, right, up, back, aspect } = this.lens();
    const [w, h] = [this.canvas.clientWidth, this.canvas.clientHeight];
    const seen = (px, py) => {
      const [sx, sy] = [((2 * px) / w - 1) * LENS * aspect, (1 - (2 * py) / h) * LENS];
      return this.hit(eye, v3.unit(right.map((v, k) => v * sx + up[k] * sy - back[k])));
    };
    let part = seen(x, y);
    for (let i = 0; part === null && wide && i < 8; i++) part = seen(x + wide * Math.cos(i * 0.785), y + wide * Math.sin(i * 0.785));
    return part;
  }

  /** The part of the first triangle on a ray. */
  hit(from, to) {
    const { floats, bodies } = this.shape;
    let [near, part] = [Infinity, null];
    for (const b of bodies) {
      if (this.pose.here[b.group] < 0.5) continue;
      const eye = [from[0], from[1], from[2] - this.pose.lift[b.group]];
      let [enter, leave] = [0, near];
      for (let k = 0; k < 3; k++) {
        const [a, c] = [(b.low[k] - eye[k]) / to[k], (b.high[k] - eye[k]) / to[k]];
        [enter, leave] = [Math.max(enter, Math.min(a, c)), Math.min(leave, Math.max(a, c))];
      }
      if (!(enter <= leave)) continue;
      const point = (i) => { const o = ((b.first + i) * BYTES) / 4; return [floats[o], floats[o + 1], floats[o + 2]]; };
      for (let i = 0; i < b.count; i += 3) {
        const a = point(i);
        const [u, v] = [v3.add(point(i + 1), a, -1), v3.add(point(i + 2), a, -1)];
        const p = v3.cross(to, v);
        const size = v3.dot(u, p);
        if (Math.abs(size) < 1e-12) continue;
        const s = v3.add(eye, a, -1);
        const alpha = v3.dot(s, p) / size;
        const q = v3.cross(s, u);
        const beta = v3.dot(to, q) / size;
        const t = v3.dot(v, q) / size;
        if (alpha >= 0 && beta >= 0 && alpha + beta <= 1 && t > 0 && t < near) [near, part] = [t, b.part ?? null];
      }
    }
    return part;
  }

  controls() {
    const { canvas } = this;
    const down = new Map();
    let [moved, wait] = [0, 0];
    const spot = (e) => {
      const box = canvas.getBoundingClientRect();
      return [e.clientX - box.left, e.clientY - box.top];
    };
    const change = (eye) => {
      this.motions.delete("eye");
      this.eye = { ...this.eye, ...eye };
      this.redraw();
    };
    const turn = (dx, dy) => {
      const by = 3.4 / canvas.clientHeight;
      change({ turn: this.eye.turn - dx * by, tilt: clamp(this.eye.tilt + dy * by, -1.55, 1.55) });
    };
    const slide = (dx, dy) => {
      const size = (2 * LENS * this.framing(this.pose).far * this.eye.near) / canvas.clientHeight;
      const reach = 1.4 * this.extent(this.pose).radius;
      change({ shift: [this.eye.shift[0] - dx * size, this.eye.shift[1] + dy * size].map((v) => clamp(v, -reach, reach)) });
    };
    canvas.addEventListener("pointerdown", (e) => {
      if (e.button > 2) return;
      canvas.setPointerCapture(e.pointerId);
      down.set(e.pointerId, spot(e));
      if (down.size === 1) moved = 0;
      this.tell.hovered(null);
    });
    canvas.addEventListener("pointermove", (e) => {
      const [now, before] = [spot(e), down.get(e.pointerId)];
      if (!before) {
        if (e.pointerType !== "mouse" || wait) return;
        wait = requestAnimationFrame(() => {
          wait = 0;
          if (!down.size) this.tell.hovered(this.pick(...now), ...now);
        });
        return;
      }
      const [dx, dy] = [now[0] - before[0], now[1] - before[1]];
      moved += Math.abs(dx) + Math.abs(dy);
      if (moved <= 4) return;
      down.set(e.pointerId, now);
      if (down.size > 1) {
        const [, other] = [...down].find(([id]) => id !== e.pointerId);
        const gap = (a) => Math.hypot(a[0] - other[0], a[1] - other[1]);
        this.zoom(clamp(gap(before) / Math.max(gap(now), 1), 0.7, 1.4));
        slide(dx / 2, dy / 2);
      } else if (e.shiftKey || e.buttons & 6) slide(dx, dy);
      else turn(dx, dy);
    });
    const up = (e) => {
      if (!down.delete(e.pointerId)) return;
      if (e.type === "pointerup" && moved <= 4 && !down.size && e.button === 0) {
        this.tell.picked(this.pick(...spot(e), e.pointerType === "mouse" ? 4 : 14));
      }
    };
    canvas.addEventListener("pointerup", up);
    canvas.addEventListener("pointercancel", up);
    canvas.addEventListener("pointerleave", () => this.tell.hovered(null));
    canvas.addEventListener("contextmenu", (e) => e.preventDefault());
    // The page scrolls as everywhere; the wheel zooms once the device was
    // touched, or with the key that zooms everywhere.
    canvas.addEventListener("wheel", (e) => {
      if (!e.ctrlKey && !e.metaKey && document.activeElement !== canvas) return;
      e.preventDefault();
      this.zoom(Math.exp(clamp(e.deltaY * (e.deltaMode ? 24 : 1), -120, 120) * (e.ctrlKey ? 0.006 : 0.0016)));
    }, { passive: false });
    canvas.addEventListener("keydown", (e) => {
      const step = canvas.clientHeight / 24;
      const keys = {
        ArrowLeft: () => turn(-step, 0), ArrowRight: () => turn(step, 0), ArrowUp: () => turn(0, -step), ArrowDown: () => turn(0, step),
        "+": () => this.zoom(0.88), "=": () => this.zoom(0.88), "-": () => this.zoom(1.14), Home: () => this.reset(),
        Escape: () => this.tell.picked(null),
      };
      if (e.ctrlKey || e.metaKey || e.altKey || !(e.key in keys)) return;
      e.preventDefault();
      keys[e.key]();
    });
  }
}

/** Where right, up and the eye are, for someone who has walked around the device
 *  by `turn` and looks down by `tilt`. */
function directions(turn, tilt) {
  const back = [Math.sin(turn) * Math.cos(tilt), -Math.cos(turn) * Math.cos(tilt), Math.sin(tilt)];
  const right = [Math.cos(turn), Math.sin(turn), 0];
  return { right, back, up: v3.cross(back, right) };
}

/** Numbers from 0 to 1 that fill the space between evenly, beginning in its
 *  middle. */
function halton(i, base) {
  let [f, r] = [1, 0];
  for (let k = i; k > 0; k = Math.floor(k / base)) r += (f /= base) * (k % base);
  return (r + 0.5) % 1;
}

/** The lamp and the room, or their mirror image for a look from below. Every
 *  round has them in other places of the same bright area. */
function lights(below, round) {
  const rig = { side: [], over: [], toward: [], shine: [] };
  const add = (d, strength, tint) => {
    const toward = v3.unit(below ? [d[0], d[1], -d[2]] : d);
    const side = v3.unit(v3.cross(Math.abs(toward[2]) > 0.95 ? [0, 1, 0] : [0, 0, 1], toward));
    rig.side.push(side);
    rig.over.push(v3.cross(toward, side));
    rig.toward.push(toward);
    rig.shine.push(tint.map((v) => v * strength));
  };
  const lamp = v3.unit([-0.5, -0.42, 1]);
  const a = v3.unit(v3.cross([0, 0, 1], lamp));
  const b = v3.cross(lamp, a);
  for (let i = 0; i < LAMPS; i++) {
    const [angle, wide] = [2.39996 * i + 1.9 * round, 0.13 * Math.sqrt((i + halton(round, 2)) / LAMPS)];
    add(v3.add(v3.add(lamp, a, wide * Math.cos(angle)), b, wide * Math.sin(angle)), 0.72 / LAMPS, [1, 0.985, 0.955]);
  }
  const rest = LIGHTS - LAMPS;
  for (let i = 0; i < rest; i++) {
    const z = 0.04 + (0.95 * (i + halton(round, 3))) / rest;
    const [angle, flat] = [2.39996 * i + 0.7 + 2.1 * round, Math.sqrt(1 - z * z)];
    add([flat * Math.cos(angle), flat * Math.sin(angle), z], 0.72 / rest, [0.94, 0.97, 1]);
  }
  return rig;
}

// ---------------------------------------------------------------------------
// Temperatures as colours: one hue, the hotter the darker

const WARM = ["#fdf0e6", "#fbc79b", "#f4853c", "#c2470d", "#6f2003"];

const warmCells = once((heat) => {
  const list = new Numbers(unpack(heat.cells));
  return Array.from({ length: heat.columns * heat.rows }, () => heat.low_c + list.next() * heat.step_c);
});

/** From the coldest place of the board to the hottest thing on it. */
function warmRange() {
  const chips = DATA.parts.flatMap((p) => (p.heat ? [p.heat.chip_c] : []));
  return [DATA.heat.low_c, Math.max(DATA.heat.board_c, ...chips, DATA.heat.low_c + 1)];
}

function warmShare(celsius) {
  const [low, high] = warmRange();
  return clamp((celsius - low) / (high - low), 0, 1);
}

/** The temperature of the board in the middle of an outline. */
function warmAt(outline) {
  const { heat } = DATA;
  const [x, y] = [0, 1].map((k) => (outline[0][k] + outline[2][k]) / 2);
  const cell = (v, n) => clamp(Math.floor(v / heat.cell_mm), 0, n - 1);
  return warmCells(heat)[cell(y, heat.rows) * heat.columns + cell(x, heat.columns)] ?? heat.low_c;
}
