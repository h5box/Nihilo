// The car on its desk, seen through a long lens. WebGL2 without a library.
//
// The light on the car was worked out beforehand (src/light.c): for each corner of each body, for each half millimetre of the board and
// for the table around the car, how much of the room it sees, and how much of the window for a window all around it. Here a picture
// only looks up what belongs to the way the car is turned. So its soft shadow turns and moves with it and costs next to nothing.
//
// Millimetres, z up from the desk. The car's own axes: x forward, y to its left, the origin on the desk below the middle of the axle.

"use strict";

/** Half the angle of view. */
const LENS = Math.tan((13 * Math.PI) / 180);
/** The window, as src/light.c has it: how high it stands, half its width and height. Its side is chosen here. */
const KEY_UP = 0.678, KEY_SIDE = 2.15, KEY_SIZE = [0.3, 0.36];
/** The desk and the sheet of paper on it: left out are 100 mm squares, numbered from the one in which the car starts. */
const DESK = { x0: -175, x1: 575, y0: -500, y1: 400, round: 14, high: 740 };
const SHEET = { x0: -62, x1: 462, y0: -362, y1: 262, rows: [0, 4], columns: [-3, 2] };
const LEAN = (3 * Math.PI) / 180, AXLE = 32.5;
/** How far a key goes down, and how high a hand lifts the car. */
const TRAVEL = 0.8, HIGH = 40;

const lin = (hex) => [1, 3, 5].map((i) => { const v = parseInt(hex.slice(i, i + 2), 16) / 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });

/** Colour, roughness, metal, grain of each stuff, in the order of src/car.mjs. */
const PAINTS = [
  ["#b0a068", 0.7], ["#1b1b1c", 0.42], ["#cdcfd4", 0.3, 1], ["#1c1c1f", 0.5], ["#8b8e94", 0.8], ["#b08d5f", 0.45], ["#232324", 0.45], ["#1d1d22", 0.4], ["#e6e4dc", 0.5], ["#f0b0a8", 0.2], ["#c8eccf", 0.2],
  ["#efe9d6", 0.45], ["#eec86e", 0.28, 1], ["#2a6fc0", 0.4], ["#141416", 0.35], ["#c3c6ca", 0.32, 1], ["#e0c020", 0.5], ["#efeee9", 0.4], ["#c6c9ce", 0.27, 1], ["#d2d5d9", 0.3, 1], ["#5c687a", 0.5],
  ["#1c6e3c", 0.3], ["#1a6437", 0.32], ["#5d7046", 0.5], ["#f7b50c", 0.36, 0, 0.5], ["#b9bdc3", 0.3, 1], ["#efede6", 0.42], ["#f9bd12", 0.3, 0, 0.3], ["#1d1d1f", 0.72, 0, 1], ["#f3f1ea", 0.35], ["#e8641c", 0.5, 0, 0.6],
  ["#2263c4", 0.24], ["#1b1b1d", 0.92, 0, 1.6], ["#f1f0ec", 0.38], ["#c8241c", 0.36], ["#1d1d20", 0.36], ["#3a3b3f", 0.95, 0, 1], ["#d9ab55", 0.26, 1], ["#f4f2ec", 0.34, 0, 0.25], ["#1a1a1c", 0.4], ["#f1efe8", 0.6],
  ["#c9ccd1", 0.24, 1], ["#f2f0e9", 0.4], ["#c98a5c", 0.35, 1], ["#2a2016", 0.8],
  ["#d5efd9", 0.18], ["#d5efd9", 0.18], ["#d5efd9", 0.18], ["#d5efd9", 0.18], ["#f3cdc6", 0.18], ["#f3cdc6", 0.18], ["#d5efd9", 0.18], ["#c9cdd2", 0.12], ["#cfd2d6", 0.3, 1],
  // Things on the desk: 54 pencil, 55 its wood, 56 lead, 57 tin, 58 rubber, 59 sleeve of the eraser, 60 plug, 61 cable, 62 metal of the plug, 63 to 68 paper of the stars, 69 clip, 70 its spring.
  ["#d9482f", 0.3], ["#dfb98c", 0.7], ["#2c2c30", 0.35], ["#c9b27a", 0.3, 1], ["#f3f0ea", 0.8, 0, 0.5], ["#3d6e8e", 0.6], ["#35566e", 0.42], ["#3d6079", 0.45], ["#c9ccd0", 0.25, 1],
  ["#f4b62a", 0.75, 0, 0.4], ["#e0573f", 0.75, 0, 0.4], ["#7fa58d", 0.75, 0, 0.4], ["#5d93b0", 0.75, 0, 0.4], ["#f6efe0", 0.75, 0, 0.4], ["#eab0a0", 0.75, 0, 0.4], ["#d8b285", 0.65, 0, 0.4], ["#c9ccd0", 0.3, 1],
];
const LED = 45, TOPPED = 21, CELL = 31;
/** Where the lamps are, in the axes of the board, and what they shine. */
const LIGHTS = [["up", 28, 97.5, 0], ["down", 28, 88.5, 0], ["left", 24, 93, 0], ["right", 32, 93, 0], ["bad", 78, 94, 1], ["charging", 69.7, 106.5, 1], ["full", 65.2, 100.5, 0]];
const SHINE = [[0.1, 1, 0.22], [1, 0.09, 0.05]];
const KEYS_AT = { up: [28, 103], down: [28, 83], left: [18, 93], right: [38, 93], go: [70, 88], clear: [86, 88] };

const DAY = { key: [1.3, 1.15, 0.94], dome: [0.235, 0.27, 0.33], bounce: [0.6, 0.53, 0.42], lamp: [0, 0, 0] };
const NIGHT = { key: [0.012, 0.016, 0.03], dome: [0.03, 0.039, 0.066], bounce: [0.12, 0.078, 0.042], lamp: [0.8, 0.5, 0.25] };
/** By night a lamp stands beside the desk, in the direction of the window. */
const LAMP_AT = [250, 330, 420];

// --------------------------------------------------------------------------- vectors

const V3 = {
  add: (a, b, s = 1) => [a[0] + b[0] * s, a[1] + b[1] * s, a[2] + b[2] * s],
  dot: (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2],
  cross: (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]],
  unit: (a) => { const l = Math.hypot(...a) || 1; return a.map((v) => v / l); },
  mix: (a, b, s) => a.map((v, i) => v + (b[i] - v) * s),
};
const ease = (now, to, seconds, dt) => to + (now - to) * Math.exp(-dt / seconds);
const clamp = (v, lo, hi) => Math.min(Math.max(v, lo), hi);
/** From the axes of the board to those of the standing car. */
const onCar = ([x, y, z]) => { const u = y - 60, w = z - 14.75; return [u * Math.cos(LEAN) - w * Math.sin(LEAN), 50 - x, u * Math.sin(LEAN) + w * Math.cos(LEAN) + AXLE]; };

// --------------------------------------------------------------------------- programs of the graphics card

const HEAD = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
`;
const SHEET_VERTEX = `${HEAD}
void main() { gl_Position = vec4(vec2(gl_VertexID == 1 ? 3. : -1., gl_VertexID == 2 ? 3. : -1.), 0., 1.); }`;

const NOISE = `
float hash(vec2 p) { vec3 q = fract(vec3(p.xyx) * .1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3. - 2. * f);
  return mix(mix(hash(i), hash(i + vec2(1., 0.)), f.x), mix(hash(i + vec2(0., 1.)), hash(i + 1.), f.x), f.y);
}
float cloud(vec2 p) { float s = 0., a = .5; for (int i = 0; i < 5; i++) { s += a * noise(p); p = p * 2.03 + 17.; a *= .5; } return s; }
`;

/** Oak in glued strips, made once for the whole desk: colour, and in alpha how much of it is late wood, where the pores are. */
const WOOD = `${HEAD}
${NOISE}
out vec4 result;
void main() {
  vec2 q = gl_FragCoord.xy / 2048. * vec2(${DESK.y1 - DESK.y0}., ${DESK.x1 - DESK.x0}.);   // along the desk, across it
  float strip = floor(q.y / 107. + .3), in_ = fract(q.y / 107. + .3) * 107.;
  vec2 p = q + vec2(strip * 377. + 300., strip * 213. + 700.);
  float bend = cloud(p * vec2(.0022, .013));
  float ring = p.y * .16 + bend * 6. + .35 * noise(p * vec2(.006, .11));
  float f = fract(ring), late = smoothstep(.15, .95, f) * (1. - smoothstep(.95, 1., f));
  float broad = cloud(p * vec2(.003, .018) + 80.);
  vec3 c = mix(vec3(.80, .65, .48), vec3(.715, .55, .38), clamp(late * .6 + broad * .7 - .2, 0., 1.));
  c *= .955 + .09 * hash(vec2(strip, 3.));
  float joint = min(in_, 107. - in_);
  c *= 1. - .2 * smoothstep(.75, .15, joint);
  result = vec4(c, .35 + .65 * late);
}`;
/** Its fibres and pores, 300 mm wide and 150 mm high. */
const FIBRES = `${HEAD}
${NOISE}
out vec4 result;
void main() {
  vec2 p = gl_FragCoord.xy / vec2(1024., 1024.) * vec2(300., 150.);
  float fibre = noise(p * vec2(.05, 3.1)) * .45 + noise(p * vec2(.11, 6.3) + 40.) * .35 + noise(p * vec2(.3, 13.) + 7.) * .2;
  float pore = smoothstep(.70, .93, noise(p * vec2(.085, 5.2) + 9.)) * smoothstep(.25, .6, noise(p * vec2(.4, .7) + 90.));
  result = vec4(fibre, pore, 0., 1.);
}`;

/** What stands at the window: the shadow of a plant and of two bars, 1300 mm wide, made once: 1 where the light comes through. */
const LEAVES = `${HEAD}
${NOISE}
out vec4 result;
void main() {
  vec2 p = gl_FragCoord.xy / 512. * 400. - 200.;
  float open = 1.;
  for (int twig = 0; twig < 3; twig++) {
    float w = float(twig);
    vec2 from = vec2(-196. + 50. * w, 128. + 38. * w), along = normalize(vec2(.94, -.44 - .1 * w));
    for (int i = 0; i < 8; i++) {
      float k = float(i), side = mod(k, 2.) * 2. - 1.;
      vec2 at = from + along * (k * 19. + 6. * hash(vec2(k, w))) + vec2(0., -.012 * k * k * 6.);
      vec2 axis = normalize(along + side * vec2(-along.y, along.x) * (.75 + .3 * hash(vec2(w, k + 4.)))), q = p - at - axis * 21.;
      vec2 u = vec2(dot(q, axis) / 21., dot(q, vec2(-axis.y, axis.x)) / 7.5);
      float x = clamp(u.x, -1., 1.), leaf = abs(u.y) - (1. - x * x) * (1. - .25 * x) + abs(u.x - x) * 5.;
      open = min(open, smoothstep(-.6, 1.0, leaf));
    }
  }
  float bar = abs(dot(p - vec2(118., -30.), normalize(vec2(.93, .37)))), beam = abs(dot(p - vec2(10., -152.), normalize(vec2(-.3, .95))));
  open = min(open, smoothstep(1., 15., bar)) * mix(.3, 1., smoothstep(1., 15., beam));
  result = vec4(open);
}`;

const LIGHT = `
uniform vec3 eye;
uniform vec3 keyLight, domeLight, lampLight, bounceLight;
uniform vec3 keyAt, lampPlace;
uniform float night;
uniform sampler2D leaves;

vec3 toned(vec3 c) {
  // Bright colours give way to white instead of being cut off.
  float peak = max(c.r, max(c.g, c.b));
  const float start = .74;
  if (peak > start) {
    float now = 1. - (1. - start) * (1. - start) / (peak + 1. - 2. * start);
    c = mix(c * now / peak, vec3(now), 1. - 1. / (.14 * (peak - now) + 1.));
  }
  return mix(c * 12.92, 1.055 * pow(max(c, vec3(0.)), vec3(1. / 2.4)) - .055, step(.0031308, c));
}
/** The light on a desk is not the same everywhere: less behind the leaves of a plant and away from the window. */
float fallKey(vec3 p) {
  vec2 q = p.xy - keyAt.xy / keyAt.z * p.z - vec2(200., -50.);
  float f = clamp(1. + dot(q, normalize(keyAt.xy)) * .00055, .7, 1.25);
  return f * mix(.4, 1.05, texture(leaves, vec2(-q.y - 40., q.x + 60.) / 1080. + .5).r);
}
/** By night: a pool under the lamp, and far from it a little of what the walls give back. */
float fallLamp(vec3 p) { vec3 d = lampPlace - p; float r = dot(d, d) / dot(lampPlace, lampPlace), aside = length(d.xy) / (d.z * 1.9); return 1. / (r * sqrt(r)) * smoothstep(1.62, .3, aside) + .15 * smoothstep(.55, 1.2, aside); }

/** The room as a surface of this roughness mirrors it in direction d. */
vec3 room(vec3 d, float rough, float open) {
  float soft = .015 + rough * rough * 1.1;
  vec3 c = (domeLight * 1.15 + .02 * keyLight) * mix(.35, 1.3, smoothstep(-.3 - soft, .9 + soft, d.z + .35 * dot(d, keyAt)));
  c = mix(bounceLight * 1.1, c, smoothstep(-soft - .05, soft + .05, d.z));
  float face = dot(d, keyAt);
  if (face > .05) {
    vec3 side = normalize(cross(vec3(0., 0., 1.), keyAt)), over = cross(keyAt, side);
    vec2 size = vec2(${KEY_SIZE[0]}, ${KEY_SIZE[1]}), q = vec2(dot(d, side), dot(d, over)) / face, e = smoothstep(size + soft, size - soft, abs(q));
    float bars = smoothstep(.0, .03 + soft, abs(q.x) - .012) * smoothstep(.0, .03 + soft, abs(q.y - size.y * .3) - .012);
    float spread = size.x * size.y / ((size.x + soft * .8) * (size.y + soft * .8));
    c += (keyLight + lampLight * .5) * 3. * e.x * e.y * mix(bars, 1., clamp(soft * 5., night, 1.)) * spread * open;
  }
  return c;
}
`;

/** The shadow of the car on whatever lies on the desk: how much window and how much room is left at p. */
const UNDER = `
uniform sampler2D floorLight;
uniform vec4 carAt;       // place, and how the car is turned
uniform vec4 look;        // two of the 32 sides from which the light comes for the car, the share of the second one, and tangent of the slope
uniform vec2 lookAt;      // that side in the axes of the car
float tile(float layer, vec2 u) { return texture(floorLight, (vec2(mod(layer, 11.), floor(layer / 11.)) + clamp(u, .003, .997)) / vec2(11., 6.)).r; }
float inside(vec2 u) { vec2 e = smoothstep(vec2(0.), vec2(.06), u) * smoothstep(vec2(1.), vec2(.94), u); return e.x * e.y; }
vec2 under(vec3 p) {
  vec2 d = p.xy - carAt.xy;
  float c = cos(carAt.w), s = sin(carAt.w), high = max(carAt.z - p.z, 0.);
  if (dot(d, d) > 90000.) return vec2(1.);
  vec2 q = vec2(c * d.x + s * d.y, c * d.y - s * d.x), w = lookAt * look.w;
  float up = clamp(high / 45., 0., 1.);
  vec2 a = (q + w * high) / 380. + .5, b = (q - w * (45. - high)) / 380. + .5, m = q / 380. + .5;
  float key = 1.;
  key = mix(mix(1., mix(tile(1. + look.x, a), tile(1. + look.y, a), look.z), inside(a)), mix(1., mix(tile(34. + look.x, b), tile(34. + look.y, b), look.z), inside(b)), up);
  float sky = mix(1., mix(tile(0., m), tile(33., m), up), inside(m));
  return vec2(key, sky);
}
`;

const DESK_VERTEX = `${HEAD}
layout(location = 0) in vec3 place;
layout(location = 1) in vec3 dir;
uniform mat4 lens;
out vec3 spot, facing;
void main() { spot = place; facing = dir; gl_Position = lens * vec4(place, 1.); }`;

const DESK_FRAGMENT = `${HEAD}
in vec3 spot, facing;
uniform sampler2D wood, fibres, grain, paper;
uniform vec4 rods[4];     // what lies on the desk: from, to
uniform vec4 rodSize[4];  // its half width, its height, how dark
uniform vec4 star;        // place, how much it shines, its size
out vec4 result;
${LIGHT}
${UNDER}
float rod(vec2 p, vec4 r, float wide) { vec2 a = p - r.xy, b = r.zw - r.xy; return length(a - b * clamp(dot(a, b) / dot(b, b), 0., 1.)) - wide; }
void main() {
  vec3 toEye = normalize(eye - spot), n = normalize(facing);
  bool flat_ = n.z > .999;
  vec2 q = vec2(-(spot.y - ${DESK.y1}.), spot.x - (${DESK.x0}.)) / vec2(${DESK.y1 - DESK.y0}., ${DESK.x1 - DESK.x0}.);
  if (spot.z < -1.) q.y += (spot.x < 200. ? 1. : -1.) * spot.z * .0014;
  vec4 w = texture(wood, q);
  vec4 fine_ = texture(fibres, vec2(${DESK.y1}. - spot.y, spot.x + spot.z) / vec2(300., 150.));
  vec3 base = pow(mix(w.rgb * (.94 + .12 * fine_.r), vec3(.53, .38, .245), fine_.g * w.a * .55), vec3(2.2));
  float rough = .44 + .12 * fine_.r + .16 * fine_.g, shine = 1.;
  vec2 g = (texture(grain, vec2(-spot.y, spot.x) / vec2(60., 9.)).xy - .5) * .05;
  // The sheet of paper: its corners a little round, its edge a hair above the wood.
  vec2 middle = vec2(${(SHEET.x0 + SHEET.x1) / 2}., ${(SHEET.y0 + SHEET.y1) / 2}.), half_ = vec2(${(SHEET.x1 - SHEET.x0) / 2}., ${(SHEET.y1 - SHEET.y0) / 2}.);
  vec2 e = abs(spot.xy - middle) - half_ + 5.;
  float edge = length(max(e, 0.)) + min(max(e.x, e.y), 0.) - 5., pixel = max(fwidth(edge), .02);
  float sheet = flat_ ? smoothstep(pixel, -pixel, edge) : 0.;
  vec2 lee = abs(spot.xy + keyAt.xy * 1.6 - middle) - half_ + 5.;
  float lift = length(max(lee, 0.)) + min(max(lee.x, lee.y), 0.) - 5.;
  base *= 1. - (1. - sheet) * .42 * smoothstep(1.8, -.6, lift) * smoothstep(3.5, .0, edge);
  if (sheet > 0.) {
    vec2 u = vec2(${SHEET.y1}. - spot.y, ${SHEET.x1}. - spot.x) / vec2(${SHEET.y1 - SHEET.y0}., ${SHEET.x1 - SHEET.x0}.);
    vec3 print = pow(texture(paper, u).rgb, vec3(2.2));
    vec2 fine = texture(grain, spot.xy / 21.).xy - .5;
    print *= .985 + .05 * fine.x;
    base = mix(base, print, sheet);
    rough = mix(rough, .8, sheet);
    shine = mix(1., .35, sheet);
    g = mix(g, fine * .06 + (texture(grain, spot.xy / 330.).xy - .5) * .05, sheet);
  }
  if (flat_) n = normalize(vec3(g, 1.));
  vec2 seen = under(spot);
  float key = seen.x, sky = seen.y;
  for (int i = 0; i < 4; i++) {
    if (rodSize[i].z == 0. || !flat_) continue;
    float h = rodSize[i].y, near = rod(spot.xy, rods[i], rodSize[i].x), away = rod(spot.xy + keyAt.xy / keyAt.z * h * .5, rods[i], rodSize[i].x * .8);
    key *= 1. - rodSize[i].z * .8 * smoothstep(h * .75, -h * .4, away);
    sky *= 1. - rodSize[i].z * .55 * exp(-max(near, 0.) / (h * .45));
  }
  // The edge of the desk.
  if (!flat_) sky *= mix(.35, 1., smoothstep(-26., 0., spot.z));
  vec3 toLamp = normalize(lampPlace - spot);
  vec3 light = keyLight * key * max(dot(n, keyAt), 0.) * fallKey(spot) + domeLight * sky * (.5 + .5 * n.z) + lampLight * key * max(dot(n, toLamp), 0.) * fallLamp(spot);
  vec3 c = base * light;
  // The star under the car lights the paper around it.
  if (star.z > 0.) {
    vec2 d = spot.xy - star.xy; float r = length(d), a = atan(d.y, d.x);
    float ray = .5 + .5 * cos(a * 10. + .6 * sin(a * 3.)), glow = exp(-r * r / 9000.) * (.55 + .45 * ray * smoothstep(40., 90., r));
    c += base * vec3(1., .62, .12) * star.z * glow * 1.15 + vec3(1., .7, .2) * star.z * glow * .05;
  }
  float glance = 1. - max(dot(n, toEye), 0.);
  float f = (.04 + .96 * pow(glance, 5.) * (1. - rough)) * shine;
  c += room(reflect(-toEye, n), rough, key) * f * mix(.25, 1., sky);
  result = vec4(toned(c), 1.);
}`;

/** The floor of the room, far below and out of focus. */
const FLOOR_VERTEX = `${HEAD}
uniform mat4 lens;
out vec2 spot;
void main() { vec2 c = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2. - 1.; spot = c * 40000.; gl_Position = lens * vec4(spot, -${DESK.high}., 1.); }`;
const FLOOR_FRAGMENT = `${HEAD}
in vec2 spot;
out vec4 result;
${LIGHT}
void main() {
  // A rug with broad stripes, soft because it is out of focus; the desk throws its shadow on it.
  float away = smoothstep(900., 3600., length(spot)), s = spot.y * .94 + spot.x * .34, stripe = mix(smoothstep(-.35, .35, sin(s / 74.)), .5, away), fine = mix(smoothstep(-.6, .6, sin(s / 24. + 1.)), .5, away);
  vec3 base = mix(vec3(.40, .41, .37), vec3(.52, .49, .42), stripe) * mix(.96, 1.02, fine);
  vec2 q = spot - keyAt.xy / keyAt.z * -520., e = abs(q - vec2(200., -50.)) - vec2(375., 450.);
  vec2 o = abs(spot - vec2(200., -50.)) - vec2(375., 450.);
  float shade = smoothstep(-190., 260., max(e.x, e.y)), near = smoothstep(-300., 520., max(o.x, o.y));
  vec3 light = keyLight * .62 * shade + domeLight * mix(.35, 1., near) + lampLight * .10 * shade;
  result = vec4(toned(base * light * mix(.62, .45, smoothstep(1500., 12000., length(spot)))), 1.);
}`;

const CAR_VERTEX = `${HEAD}
layout(location = 0) in vec3 place;      // 1/250 mm
layout(location = 1) in vec3 dir;
layout(location = 2) in uvec2 stuff;     // what it is made of, what it moves with
layout(location = 3) in vec2 open;       // of the room above and of the table below; for what turns: of its own wheel
layout(location = 4) in vec4 k0;
layout(location = 5) in vec4 k1;
layout(location = 6) in vec4 k2;
layout(location = 7) in vec4 k3;
uniform mat4 lens;
uniform mat3 axes;
uniform vec3 at;
uniform vec4 wheels;                     // cosine and sine of what the left and the right wheel have turned
uniform float press[6];
uniform mat4 share;                      // of the 16 sides from which the window can stand
uniform vec3 side;                       // the two of them that count, and the share of the second one
uniform vec3 keyCar;
uniform sampler2D wheelLight;
uniform vec4 paint[54];
uniform vec4 trait[54];
// Centroid: a dot that a body covers only in part must not be given a direction from beyond its edge.
centroid out vec3 spot, facing, own, seen;
flat out vec4 coat;
flat out vec3 kind;                      // metal, grain, number of the stuff
float table(float u, float row, float layer, float wheel) { return texture(wheelLight, vec2(u, (wheel * 90. + layer * 5. + row + .5) / 180.)).r; }
void main() {
  vec3 p = place / 250., n = dir;
  int g = int(stuff.y);
  if (g < 7) {
    if (g > 0) p += vec3(${Math.sin(LEAN).toFixed(5)}, 0., -${Math.cos(LEAN).toFixed(5)}) * press[g - 1];
    seen = vec3(dot(k0, share[0]) + dot(k1, share[1]) + dot(k2, share[2]) + dot(k3, share[3]), open);
  } else {
    vec2 t = g == 7 ? wheels.xy : wheels.zw;
    p.z -= ${AXLE};
    p.xz = vec2(t.x * p.x + t.y * p.z, t.x * p.z - t.y * p.x);
    n.xz = vec2(t.x * n.x + t.y * n.z, t.x * n.z - t.y * n.x);
    float hand = g == 7 ? 1. : -1., across = hand * p.y - 65., u = atan(p.z, p.x) / 6.2831853 + .5 / 48., wheel = float(g - 7);
    p.z += ${AXLE};
    if (across < -15.) seen = vec3(.12 * max(dot(n, keyCar), 0.), .3 * open.y + .1, .1);
    else {
      float row = abs(n.y) > .75 ? (n.y * hand > 0. ? 4. : 0.) : clamp(2. + across / 9., 1., 3.), r0 = floor(row), r1 = min(r0 + 1., 4.), f = row - r0;
      vec2 a = vec2(mix(table(u, r0, 0., wheel), table(u, r1, 0., wheel), f), mix(table(u, r0, 1., wheel), table(u, r1, 1., wheel), f));
      float k = mix(mix(table(u, r0, 2. + side.x, wheel), table(u, r1, 2. + side.x, wheel), f), mix(table(u, r0, 2. + side.y, wheel), table(u, r1, 2. + side.y, wheel), f), side.z);
      float up = .5 + .5 * n.z;
      seen = vec3(k * max(dot(n, keyCar) * .92 + .08, 0.) * open.x * mix(open.x, 1., .5), max(a.x, up * .25) * open.x, a.y * open.x);
    }
  }
  own = p;
  spot = axes * p + at;
  facing = axes * n;
  int m = int(stuff.x);
  coat = paint[m];
  kind = vec3(trait[m].xy, float(m));
  gl_Position = lens * vec4(spot, 1.);
}`;

const CAR_FRAGMENT = `${HEAD}
centroid in vec3 spot, facing, own, seen;
flat in vec4 coat;
flat in vec3 kind;
uniform sampler2D board, boardLight, grain, label;
uniform mat3 axes;
uniform vec3 side;
uniform vec3 lampAt[7];
uniform vec3 lampShine[7];
uniform float near, warm;
out vec4 result;
${LIGHT}
float tile(float layer, vec2 u) { return texture(boardLight, (vec2(mod(layer, 5.), floor(layer / 5.)) + clamp(u, .003, .997)) / vec2(5., 4.)).r; }
void main() {
  vec3 n = normalize(facing), toEye = normalize(eye - spot), base = coat.rgb, s = clamp(seen, 0., 1.2);
  float rough = coat.a, metal = kind.x, rich = kind.y;
  int m = int(kind.z + .5);
  float open = smoothstep(.02, .5, s.y);
  // Along the cell and around it, millimetres.
  float along = 60. + own.x * ${Math.cos(LEAN).toFixed(5)} + (own.z - ${AXLE}) * ${Math.sin(LEAN).toFixed(5)}, above = (own.z - ${AXLE}) * ${Math.cos(LEAN).toFixed(5)} - own.x * ${Math.sin(LEAN).toFixed(5)} + 2.55;
  float print_ = texture(label, vec2((along - 19.) / 32., .5 + (atan(-own.y, above) * 9.2 + 2.5) / 8.)).r;
  if (m == ${CELL}) base = mix(base, vec3(.80, .84, .90), print_ * .9 * step(abs(along - 35.), 16.) * step(abs(atan(-own.y, above) * 9.2 + 2.5), 4.));
  if (m == ${TOPPED}) {
    // The board: its picture, with copper that lies a little higher than the gaps, tinned pads that shine and matt print.
    vec2 b = vec2(50. - own.y, 60. + own.x * ${Math.cos(LEAN).toFixed(5)} + (own.z - ${AXLE}) * ${Math.sin(LEAN).toFixed(5)}), u = vec2((b.x + 1.) / 102., (121. - b.y) / 122.);   // the picture has a margin of 1 mm
    vec3 c = texture(board, u).rgb;
    float grey = 1. - smoothstep(.02, .10, max(c.r, max(c.g, c.b)) - min(c.r, min(c.g, c.b)));
    float print = grey * smoothstep(.84, .94, c.g), hole = grey * smoothstep(.32, .2, c.g);
    metal = grey * smoothstep(.5, .7, c.g) * (1. - print);
    vec2 step_ = vec2(.0011, 0.);
    vec2 slope = vec2(texture(board, u + step_.xy).g - texture(board, u - step_.xy).g, texture(board, u + step_.yx).g - texture(board, u - step_.yx).g);
    n = normalize(n + axes * vec3(slope.y * .30, slope.x * .30, 0.) * (1. - print) * near);
    base = pow(c, vec3(2.2));
    base = mix(base * vec3(.82, 1.02, .9), vec3(.80, .81, .83), max(metal, 0.));
    base = mix(base, vec3(.93, .93, .90), print);
    rough = mix(mix(.27, .33, metal), .7, print);
    base = mix(base, vec3(.012), hole);
    vec2 v = vec2(b.x / 100., b.y / 120.);
    s = vec3(mix(tile(1. + side.x, v), tile(1. + side.y, v), side.z) * max(dot(n, keyAt), 0.), tile(0., v), 0.);
    open = smoothstep(.05, .6, s.y);
  }
  if (rich > 0.) {
    vec3 a = abs(n);
    vec2 flat_ = a.z > .6 ? own.xy : a.x > a.y ? own.yz : own.xz, g = (texture(grain, flat_ / 9.).xy - .5) * .3 * rich * near;
    vec3 t = a.z > .6 ? vec3(1., 0., 0.) : vec3(0., 0., 1.), b = normalize(cross(n, t));
    n = normalize(n + cross(b, n) * g.x + b * g.y);
  }
  vec3 toLamp = normalize(lampPlace - spot);
  vec3 light = keyLight * s.x * fallKey(spot) + domeLight * s.y + bounceLight * s.z + lampLight * s.x * fallLamp(spot);
  // What the lamps of the car throw on their neighbours.
  for (int i = 0; i < 7; i++) {
    vec3 d = own - lampAt[i];
    light += lampShine[i] * (1.5 / (1. + dot(d, d) * .13) - .015) * step(dot(d, d), 600.) * (.35 + .65 * max(n.z, 0.));
  }
  vec3 f0 = mix(vec3(.04), base, metal);
  float glance = 1. - max(dot(n, toEye), .1);
  vec3 f = f0 + (max(vec3(1. - rough), f0) - f0) * pow(glance, 5.);
  vec3 c = base * (1. - metal) * light;
  float facingKey = max(dot(n, keyAt), .15);
  c += room(reflect(-toEye, n), rough, clamp(s.x / facingKey, 0., 1.)) * f * open;
  if (m >= ${LED} && m < ${LED + 7}) { vec3 own_ = lampShine[m - ${LED}]; c = mix(c, own_ * 1.5 + .12, clamp(max(own_.r, own_.g) * 1.4, 0., 1.)); }
  result = vec4(toned(c), 1.);
}`;

/** Things that lie on the desk or fly above it. */
const THING_VERTEX = `${HEAD}
layout(location = 0) in vec3 place;
layout(location = 1) in vec3 dir;
layout(location = 2) in vec2 stuff;      // what it is made of, how open it is
uniform mat4 lens;
uniform mat3 axes;
uniform vec3 at;
uniform float size;
uniform vec4 paint[17];
uniform vec4 trait[17];
out vec3 spot, facing;
out float open;
flat out vec4 coat;
flat out vec3 kind;
void main() {
  spot = axes * (place * size) + at;
  facing = axes * dir;
  open = stuff.y;
  int m = int(stuff.x + .5) - 54;
  coat = paint[m];
  kind = vec3(trait[m].xy, stuff.x);
  gl_Position = lens * vec4(spot, 1.);
}`;
const THING_FRAGMENT = `${HEAD}
in vec3 spot, facing;
in float open;
flat in vec4 coat;
flat in vec3 kind;
uniform sampler2D grain;
uniform float glow, clear;
out vec4 result;
${LIGHT}
${UNDER}
void main() {
  vec3 toEye = normalize(eye - spot), n = normalize(facing);
  if (dot(n, toEye) < 0.) n = -n;
  vec2 g = (texture(grain, spot.xy / 14.).xy - .5) * .22 * kind.y;
  n = normalize(n + vec3(g, 0.));
  vec2 seen = under(spot);
  // Stars are of thin paper: what shines on one side is seen on the other as well.
  float thin = step(62.5, kind.z) * step(kind.z, 68.5) * .6, front = dot(n, keyAt), beside = dot(n, normalize(lampPlace - spot));
  float key = max(front, -thin * front) * mix(1., open, .3) * seen.x, sky = (.5 + .5 * n.z) * open * seen.y;
  vec3 light = keyLight * key * fallKey(spot) + domeLight * sky + bounceLight * (.5 - .5 * n.z) * open + lampLight * max(beside, -thin * beside) * seen.x * fallLamp(spot);
  vec3 f0 = mix(vec3(.04), coat.rgb, kind.x);
  float glance = 1. - max(dot(n, toEye), .1);
  vec3 f = f0 + (max(vec3(1. - coat.a), f0) - f0) * pow(glance, 5.);
  vec3 c = coat.rgb * (1. - kind.x) * light + room(reflect(-toEye, n), coat.a, seen.x) * f * open;
  c += coat.rgb * glow;
  result = vec4(toned(c), 1.) * clear;
}`;

/** The way the car has gone, and the shadow of the cable: a band on the desk. */
const BAND_VERTEX = `${HEAD}
layout(location = 0) in vec4 place;      // x, y, across from -1 to 1, along in mm
uniform mat4 lens;
out vec2 spot, u;
void main() { spot = place.xy; u = place.zw; gl_Position = lens * vec4(place.xy, .12, 1.); }`;
const BAND_FRAGMENT = `${HEAD}
in vec2 spot, u;
uniform vec4 tint;
uniform int form;
uniform sampler2D grain;
out vec4 result;
${LIGHT}
${UNDER}
void main() {
  float a;
  if (form == 0) {
    // A soft pencil on paper: more on the ridges of its grain.
    float g = texture(grain, spot / 17.).x + .5 * texture(grain, spot / 6.).y - .75;
    a = smoothstep(1., .45, abs(u.x) + g * .5) * (.86 + g * .8);
    vec2 seen = under(vec3(spot, 0.));
    vec3 light = keyLight * seen.x * keyAt.z * fallKey(vec3(spot, 0.)) + domeLight * seen.y + lampLight * seen.x * fallLamp(vec3(spot, 0.)) * .8;
    result = vec4(toned(tint.rgb * light), 1.) * clamp(a * tint.a, 0., 1.);
  } else {
    a = form == 1 ? pow(max(1. - abs(u.x), 0.), 1.3) : smoothstep(1., .15, length(u));
    result = vec4(0., 0., 0., a * tint.a);
  }
}`;

/** Light without a body: the shine of a lamp. */
const GLOW_VERTEX = `${HEAD}
uniform mat4 lens;
uniform vec3 at, side, over;
out vec2 u;
void main() { u = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2. - 1.; gl_Position = lens * vec4(at + side * u.x + over * u.y, 1.); }`;
const GLOW_FRAGMENT = `${HEAD}
in vec2 u;
uniform vec4 tint;
uniform int form;
out vec4 result;
void main() {
  float r = length(u);
  float s = form == 0 ? pow(max(1. - r, 0.), 3.) + .8 * smoothstep(.16, .05, r) : smoothstep(.13, .0, abs(r - .84));
  result = tint * s;
}`;

// ---------------------------------------------------------------------------

class CarStage {
  /** `files`: { shape: ArrayBuffer, board, boardLight, floorLight: pictures, paper: canvas }. `drawn(stage)` is called after each picture. */
  constructor(canvas, files, drawn = () => {}) {
    this.canvas = canvas;
    this.drawn = drawn;
    const gl = (this.gl = canvas.getContext("webgl2", { antialias: true, alpha: false, powerPreference: "high-performance" }));
    if (!gl) throw new Error("no WebGL2");
    const sharp = gl.getExtension("EXT_texture_filter_anisotropic");
    this.sharpen = () => sharp && gl.texParameterf(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, Math.min(8, gl.getParameter(sharp.MAX_TEXTURE_MAX_ANISOTROPY_EXT)));
    this.programs = {
      desk: this.program(DESK_VERTEX, DESK_FRAGMENT), floor: this.program(FLOOR_VERTEX, FLOOR_FRAGMENT), car: this.program(CAR_VERTEX, CAR_FRAGMENT),
      thing: this.program(THING_VERTEX, THING_FRAGMENT), band: this.program(BAND_VERTEX, BAND_FRAGMENT), glow: this.program(GLOW_VERTEX, GLOW_FRAGMENT),
    };
    this.nobody = gl.createVertexArray();
    this.readCar(files.shape);
    this.makePictures(files);
    this.makeDesk();
    this.things = new Map();
    this.bands = new Map();
    this.still = matchMedia("(prefers-reduced-motion: reduce)");
    this.car = { x: 0, y: 0, yaw: 0, lift: 0, pitch: 0, roll: 0, wheel: [0, 0], press: [0, 0, 0, 0, 0, 0], lamps: [0, 0, 0, 0, 0, 0, 0] };
    this.star = { x: 0, y: 0, shine: 0 };
    this.night = 0;
    this.rods = [];
    this.view = { x: 60, y: 0, turn: 0, tilt: 0.95, share: 2 };
    this.glows = [];
    this.dirty = true;
    canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); this.lost = true; });
    canvas.addEventListener("webglcontextrestored", () => location.reload());
  }

  program(vertex, fragment) {
    const { gl } = this, p = gl.createProgram();
    for (const [kind, text] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
      const s = gl.createShader(kind);
      gl.shaderSource(s, text);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error(gl.getShaderInfoLog(s));
      gl.attachShader(p, s);
    }
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS) && !gl.isContextLost()) throw new Error(gl.getProgramInfoLog(p));
    const known = new Map();
    const at = (name) => { if (!known.has(name)) known.set(name, gl.getUniformLocation(p, name)); return known.get(name); };
    return { p, at };
  }
  buffer(target, data, how) { const { gl } = this, b = gl.createBuffer(); gl.bindBuffer(target, b); gl.bufferData(target, data, how ?? gl.STATIC_DRAW); return b; }

  // ------------------------------------------------------------------ bodies

  readCar(file) {
    const { gl } = this, [corners, still, count, wheels] = new Uint32Array(file, 0, 4);
    let at = 16;
    const take = (Kind, n) => { const list = new Kind(file.slice(at, at + n * Kind.BYTES_PER_ELEMENT)); at += n * Kind.BYTES_PER_ELEMENT; return list; };
    const places = take(Int16Array, 3 * corners), index = take(Uint16Array, count), dirs = take(Int8Array, 3 * corners), stuffs = take(Uint8Array, 2 * corners);
    const stay = take(Uint8Array, 18 * still), own = take(Uint8Array, 2 * (corners - still)), table = take(Uint8Array, wheels);
    // 32 bytes for each corner, everything where a graphics card likes to find it: place, stuff, direction, window from 16 sides, room and table.
    const all = new ArrayBuffer(32 * corners), words = new Int16Array(all), signed = new Int8Array(all), bytes = new Uint8Array(all);
    for (let i = 0; i < corners; i++) {
      const b = 32 * i, light = i < still ? 18 * i : 2 * (i - still), from = i < still ? stay : own;
      words[16 * i] = places[3 * i]; words[16 * i + 1] = places[3 * i + 1]; words[16 * i + 2] = places[3 * i + 2];
      bytes[b + 6] = stuffs[2 * i]; bytes[b + 7] = stuffs[2 * i + 1];
      signed[b + 8] = dirs[3 * i]; signed[b + 9] = dirs[3 * i + 1]; signed[b + 10] = dirs[3 * i + 2];
      bytes[b + 28] = from[light]; bytes[b + 29] = from[light + 1];
      if (i < still) for (let k = 0; k < 16; k++) bytes[b + 12 + k] = stay[light + 2 + k];
    }
    this.body = gl.createVertexArray();
    gl.bindVertexArray(this.body);
    this.buffer(gl.ARRAY_BUFFER, all);
    for (let k = 0; k < 8; k++) gl.enableVertexAttribArray(k);
    gl.vertexAttribPointer(0, 3, gl.SHORT, false, 32, 0);
    gl.vertexAttribIPointer(2, 2, gl.UNSIGNED_BYTE, 32, 6);
    gl.vertexAttribPointer(1, 3, gl.BYTE, true, 32, 8);
    for (let k = 0; k < 4; k++) gl.vertexAttribPointer(4 + k, 4, gl.UNSIGNED_BYTE, true, 32, 12 + 4 * k);
    gl.vertexAttribPointer(3, 2, gl.UNSIGNED_BYTE, true, 32, 28);
    this.buffer(gl.ELEMENT_ARRAY_BUFFER, index);
    gl.bindVertexArray(null);
    this.count = count;
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    this.wheelLight = this.texture(gl.R8, gl.RED, gl.UNSIGNED_BYTE, 48, 180, table, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
  }

  /** The desk: a flat top, an edge that is round to the hand, and what one sees of its side. */
  makeDesk() {
    const { gl } = this, places = [], dirs = [], index = [], { x0, x1, y0, y1, round } = DESK, r = 5, steps = 10;
    const ring = (grow, z, tilt) => {
      const first = places.length / 3;
      for (let q = 0; q < 4; q++) for (let i = 0; i <= steps; i++) {
        const t = ((q + i / steps) * Math.PI) / 2, [c, s] = [Math.cos(t), Math.sin(t)], cx = q === 0 || q === 3 ? x1 - round : x0 + round, cy = q < 2 ? y1 - round : y0 + round;
        places.push(cx + (round + grow) * c, cy + (round + grow) * s, z);
        dirs.push(c * Math.cos(tilt), s * Math.cos(tilt), Math.sin(tilt));
      }
      return first;
    };
    const n = 4 * (steps + 1), join = (a, b) => { for (let i = 0; i < n; i++) { const j = (i + 1) % n; index.push(a + i, b + i, b + j, a + i, b + j, a + j); } };
    const top = ring(-r, 0, Math.PI / 2);
    for (let i = 1; i + 1 < n; i++) index.push(top, top + i, top + i + 1);
    let last = ring(-r, 0, Math.PI / 2 - 0.05);
    for (let k = 1; k <= 6; k++) { const t = Math.PI / 2 - (k / 6) * (Math.PI / 2), next = ring(-r + r * Math.cos(t), -r + r * Math.sin(t), t); join(last, next); last = next; }
    for (const [grow, z, tilt] of [[0, -21, 0], [-2, -25, -0.9], [-30, -26, -1.5]]) { const next = ring(grow, z, tilt); join(last, next); last = next; }
    this.desk = gl.createVertexArray();
    gl.bindVertexArray(this.desk);
    this.buffer(gl.ARRAY_BUFFER, new Float32Array(places)); gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
    this.buffer(gl.ARRAY_BUFFER, new Float32Array(dirs)); gl.enableVertexAttribArray(1); gl.vertexAttribPointer(1, 3, gl.FLOAT, false, 0, 0);
    this.buffer(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(index));
    gl.bindVertexArray(null);
    this.deskCount = index.length;
  }

  /** Something on the desk. `shape`: { places, normals, stuffs, opens, index }. Put again under the same name it takes the place of the old one. */
  thing(name, shape, pose = {}) {
    const { gl } = this;
    let t = this.things.get(name);
    if (!shape) { this.things.delete(name); this.dirty = true; return null; }
    if (!t) {
      t = { array: gl.createVertexArray(), buffers: [gl.createBuffer(), gl.createBuffer(), gl.createBuffer(), gl.createBuffer()], at: [0, 0, 0], axes: [1, 0, 0, 0, 1, 0, 0, 0, 1], size: 1, glow: 0, clear: 1 };
      gl.bindVertexArray(t.array);
      [[0, 3], [1, 3], [2, 2]].forEach(([k, n]) => { gl.bindBuffer(gl.ARRAY_BUFFER, t.buffers[k]); gl.enableVertexAttribArray(k); gl.vertexAttribPointer(k, n, gl.FLOAT, false, 0, 0); });
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, t.buffers[3]);
      gl.bindVertexArray(null);
      this.things.set(name, t);
    }
    const kinds = new Float32Array(2 * shape.stuffs.length);
    shape.stuffs.forEach((s, i) => { kinds[2 * i] = s; kinds[2 * i + 1] = shape.opens?.[i] ?? 1; });
    [shape.places, shape.normals, kinds].forEach((list, k) => { gl.bindBuffer(gl.ARRAY_BUFFER, t.buffers[k]); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(list), gl.DYNAMIC_DRAW); });
    gl.bindVertexArray(t.array);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(shape.index), gl.DYNAMIC_DRAW);
    gl.bindVertexArray(null);
    t.count = shape.index.length;
    this.dirty = true;
    return Object.assign(t, pose);
  }

  /** A band on the desk along `points` ([x, y]), `wide` mm. */
  band(name, points, wide, tint, form = 0) {
    const { gl } = this;
    let b = this.bands.get(name);
    if (!points || points.length < 2) { this.bands.delete(name); this.dirty = true; return; }
    if (!b) {
      b = { array: gl.createVertexArray(), buffer: gl.createBuffer() };
      gl.bindVertexArray(b.array);
      gl.bindBuffer(gl.ARRAY_BUFFER, b.buffer);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 4, gl.FLOAT, false, 0, 0);
      gl.bindVertexArray(null);
      this.bands.set(name, b);
    }
    const list = [], n = points.length, w = wide / 2;
    let along = 0;
    // Each piece by itself, longer by half its width at both ends: corners close without a mitre.
    for (let i = 0; i + 1 < n; i++) {
      const [a, c] = [points[i], points[i + 1]], l = Math.hypot(c[0] - a[0], c[1] - a[1]);
      if (l < 1e-6) continue;
      const before = points[i - 1], after = points[i + 2], dir = (p, q) => { const k = Math.hypot(q[0] - p[0], q[1] - p[1]) || 1; return [(q[0] - p[0]) / k, (q[1] - p[1]) / k]; }, d = dir(a, c);
      const bend = (e) => { if (!e) return [-d[1], d[0], 1]; const m = [d[0] + e[0], d[1] + e[1]], k = Math.hypot(...m); if (k < 0.8) return [-d[1], d[0], 0]; const u = [m[0] / k, m[1] / k], long = 1 / Math.max(u[0] * d[0] + u[1] * d[1], 0.5); return [-u[1] * long, u[0] * long, 1]; };
      const na = bend(before && dir(before, a)), nb = bend(after && dir(c, after)), ea = na[2] ? 0 : w * 0.8, eb = nb[2] ? 0 : w * 0.8;
      const P = (p, m, s, v, e) => [p[0] + m[0] * w * s + d[0] * e, p[1] + m[1] * w * s + d[1] * e, s, v];
      const [p, q, r, s] = [P(a, na, 1, along, -ea), P(a, na, -1, along, -ea), P(c, nb, -1, along + l, eb), P(c, nb, 1, along + l, eb)];
      list.push(...p, ...q, ...r, ...p, ...r, ...s);
      along += l;
    }
    gl.bindBuffer(gl.ARRAY_BUFFER, b.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(list), gl.DYNAMIC_DRAW);
    Object.assign(b, { count: list.length / 4, tint, form });
    this.dirty = true;
  }

  /** A soft round shadow below something that a finger has lifted. */
  blob(name, x, y, radius, dark) {
    if (dark <= 0) return this.bands.has(name) && this.band(name);
    if (!this.bands.has(name)) this.band(name, [[0, 0], [1, 0]], 1, [0, 0, 0, 0], 2);
    const { gl } = this, b = this.bands.get(name), at = (u, v) => [x + u * radius, y + v * radius, u, v];
    gl.bindBuffer(gl.ARRAY_BUFFER, b.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([at(-1, -1), at(1, -1), at(1, 1), at(-1, -1), at(1, 1), at(-1, 1)].flat()), gl.DYNAMIC_DRAW);
    Object.assign(b, { count: 6, tint: [0, 0, 0, dark], form: 2 });
    this.dirty = true;
  }

  // ---------------------------------------------------------------- pictures

  texture(inside, format, type, width, height, data, filter, wrap) {
    const { gl } = this, t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    if (data && !ArrayBuffer.isView(data)) gl.texImage2D(gl.TEXTURE_2D, 0, inside, format, type, data);
    else gl.texImage2D(gl.TEXTURE_2D, 0, inside, width, height, 0, format, type, data);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter === gl.LINEAR_MIPMAP_LINEAR ? gl.LINEAR : filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap ?? gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap ?? gl.CLAMP_TO_EDGE);
    if (filter === gl.LINEAR_MIPMAP_LINEAR && data) gl.generateMipmap(gl.TEXTURE_2D), this.sharpen();
    return t;
  }
  paintOnce(texture, width, height, fragment) {
    const { gl } = this, frame = gl.createFramebuffer(), { p } = this.program(SHEET_VERTEX, fragment);
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
    gl.viewport(0, 0, width, height);
    gl.useProgram(p);
    gl.bindVertexArray(this.nobody);
    gl.disable(gl.DEPTH_TEST);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.deleteFramebuffer(frame);
    gl.deleteProgram(p);
  }
  makePictures({ board, boardLight, floorLight, paper }) {
    const { gl } = this, { RGBA: C, UNSIGNED_BYTE: U, LINEAR: L, LINEAR_MIPMAP_LINEAR: M } = gl;
    gl.pixelStorei(gl.UNPACK_COLORSPACE_CONVERSION_WEBGL, gl.NONE);
    this.board = this.texture(gl.RGBA8, C, U, 0, 0, board, M);
    this.boardLight = this.texture(gl.R8, gl.RED, U, 0, 0, boardLight, L);
    this.floorLight = this.texture(gl.R8, gl.RED, U, 0, 0, floorLight, L);
    this.paper = this.texture(gl.RGBA8, C, U, 0, 0, paper, M);
    // Grain: the slopes of a soft noise that goes on without a seam.
    const size = 256, height = new Float32Array(size * size);
    let seed = 7;
    const random = () => ((seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
    for (let i = 0; i < height.length; i++) height[i] = random();
    for (let pass = 0; pass < 2; pass++) { const h = height.slice(); for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) { let s = 0; for (let j = -1; j < 2; j++) for (let i = -1; i < 2; i++) s += h[((y + j) & 255) * size + ((x + i) & 255)]; height[y * size + x] = s / 9; } }
    const slopes = new Uint8Array(size * size * 4);
    for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
      const dx = height[y * size + ((x + 1) & 255)] - height[y * size + ((x - 1) & 255)], dy = height[((y + 1) & 255) * size + x] - height[((y - 1) & 255) * size + x];
      slopes.set([128 + dx * 700, 128 + dy * 700, 128, 255].map((v) => clamp(v, 0, 255)), 4 * (y * size + x));
    }
    this.grain = this.texture(gl.RGBA8, C, U, size, size, slopes, M, gl.REPEAT);
    this.wood = this.texture(gl.RGBA8, C, U, 2048, 2048, null, M);
    this.paintOnce(this.wood, 2048, 2048, WOOD);
    gl.bindTexture(gl.TEXTURE_2D, this.wood);
    gl.generateMipmap(gl.TEXTURE_2D);
    this.sharpen();
    this.fibres = this.texture(gl.RGBA8, C, U, 1024, 1024, null, M, gl.MIRRORED_REPEAT);
    this.paintOnce(this.fibres, 1024, 1024, FIBRES);
    gl.bindTexture(gl.TEXTURE_2D, this.fibres);
    gl.generateMipmap(gl.TEXTURE_2D);
    this.sharpen();
    // What stands on the cell.
    const label = document.createElement("canvas"), c = label.getContext("2d");
    [label.width, label.height] = [512, 128];
    c.fillStyle = "#000"; c.fillRect(0, 0, 512, 128);
    c.fillStyle = "#fff"; c.textBaseline = "middle";
    c.font = "700 58px Arial, Helvetica, sans-serif"; c.fillText("18650", 14, 46);
    c.font = "600 30px Arial, Helvetica, sans-serif"; c.fillText("2600 mAh   3.7 V", 16, 98);
    c.fillRect(262, 24, 232, 5); c.font = "700 44px Arial, Helvetica, sans-serif"; c.fillText("+", 466, 60);
    this.label = this.texture(gl.R8, gl.RED, U, 0, 0, label, M);
    this.leaves = this.texture(gl.RGBA8, C, U, 512, 512, null, L);
    this.paintOnce(this.leaves, 512, 512, LEAVES);
  }

  // ------------------------------------------------------------------ the eye

  resize() {
    const { canvas } = this, wide = canvas.clientWidth, high = canvas.clientHeight;
    if (!wide || !high) return;
    // No more dots than a phone can fill sixty times in a second.
    const scale = Math.min(devicePixelRatio || 1, 2, Math.sqrt(3.2e6 / (wide * high)));
    [canvas.width, canvas.height] = [Math.round(wide * scale), Math.round(high * scale)];
    this.dirty = true;
  }
  /** Lens and eye for the view: `share` is how many pixels of the page a millimetre has where the view looks at, `drop` how many pixels
   *  below the middle of the canvas that place lies. */
  aim() {
    const { canvas, view: v } = this, wide = Math.max(canvas.clientWidth, 1), high = Math.max(canvas.clientHeight, 1);
    const far = high / 2 / v.share / LENS, look = [Math.cos(v.turn) * Math.cos(v.tilt), Math.sin(v.turn) * Math.cos(v.tilt), -Math.sin(v.tilt)];
    const at = [v.x, v.y, v.z ?? 12], eye = V3.add(at, look, -far), right = V3.unit(V3.cross(look, [0, 0, 1])), up = V3.cross(right, look);
    const [near, end] = [clamp(far * 0.2, 12, 200), far + 40000], f = 1 / LENS, a = f / (wide / high), shift = (-2 * (v.drop ?? 0)) / high, aside = (2 * (v.aside ?? 0)) / wide;
    const row = (axis, s) => [axis[0] * s, axis[1] * s, axis[2] * s, -V3.dot(axis, eye) * s];
    const x = row(right, a), y = row(up, f), w = row(look, 1), zs = (end + near) / (end - near), zo = (-2 * end * near) / (end - near);
    const lens = new Float32Array(16);
    for (let k = 0; k < 4; k++) (lens[4 * k] = x[k] + aside * w[k]), (lens[4 * k + 1] = y[k] + shift * w[k]), (lens[4 * k + 2] = zs * w[k] + (k === 3 ? zo : 0)), (lens[4 * k + 3] = w[k]);
    return (this.now = { lens, eye, right, up, look, wide, high, f, a, shift, aside });
  }
  /** Where a place is on the canvas, in pixels of the page, and how many of them a millimetre has there. */
  where([x, y, z]) {
    const { lens: m, wide, high, f } = this.now, w = m[3] * x + m[7] * y + m[11] * z + m[15];
    return [((m[0] * x + m[4] * y + m[8] * z + m[12]) / w * 0.5 + 0.5) * wide, (0.5 - (m[1] * x + m[5] * y + m[9] * z + m[13]) / w * 0.5) * high, (f * high) / 2 / w];
  }
  /** The ray through a pixel of the page: from the eye, into a direction. */
  ray(px, py) {
    const { eye, right, up, look, wide, high, f, a, shift, aside } = this.now, x = ((px / wide) * 2 - 1 - aside) / a, y = (1 - (py / high) * 2 - shift) / f;
    return { from: eye, to: V3.unit(V3.add(V3.add(look, right, x), up, y)) };
  }
  /** The place at height z that lies under a pixel. */
  ground(px, py, z = 0) { const { from, to } = this.ray(px, py); if (to[2] > -1e-3) return null; const s = (z - from[2]) / to[2]; return [from[0] + to[0] * s, from[1] + to[1] * s]; }

  /** From the axes of the car to the desk, as the car stands or hangs now. */
  pose() {
    const { car } = this, [c, s] = [Math.cos(car.yaw), Math.sin(car.yaw)], [cp, sp] = [Math.cos(car.pitch), Math.sin(car.pitch)], [cr, sr] = [Math.cos(car.roll), Math.sin(car.roll)];
    // Pitch around the axle, then roll, then the turn on the desk.
    const x = [cp, 0, sp], y = [sr * sp, cr, -sr * cp], z = [-cr * sp, sr, cr * cp];
    const turn = ([a, b, d]) => [c * a - s * b, s * a + c * b, d], cols = [turn(x), turn(y), turn(z)];
    const axes = cols.flat(), off = [0, 1, 2].map((k) => cols[2][k] * AXLE), at = [car.x - off[0], car.y - off[1], car.lift + AXLE - off[2]];
    return { axes, at };
  }
  onDesk(p) { const { axes: m, at } = this.pose(); return [0, 1, 2].map((k) => at[k] + m[k] * p[0] + m[3 + k] * p[1] + m[6 + k] * p[2]); }

  // ------------------------------------------------------------- the picture

  bind(unit, texture, at) { const { gl } = this; gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, texture); gl.uniform1i(at, unit); }

  light(p) {
    const { gl, night: n, now } = this, mix = (k) => V3.mix(DAY[k], NIGHT[k], n);
    gl.useProgram(p.p);
    gl.uniformMatrix4fv(p.at("lens"), false, now.lens);
    gl.uniform3fv(p.at("eye"), now.eye);
    gl.uniform3fv(p.at("keyLight"), mix("key"));
    gl.uniform3fv(p.at("domeLight"), mix("dome"));
    gl.uniform3fv(p.at("bounceLight"), mix("bounce"));
    gl.uniform3fv(p.at("lampLight"), mix("lamp"));
    gl.uniform3fv(p.at("lampPlace"), LAMP_AT);
    gl.uniform3fv(p.at("keyAt"), this.key);
    gl.uniform1f(p.at("night"), n);
    this.bind(0, this.leaves, p.at("leaves"));
    this.bind(1, this.grain, p.at("grain"));
    if (p.at("floorLight")) {
      const { car } = this;
      this.bind(2, this.floorLight, p.at("floorLight"));
      gl.uniform4f(p.at("carAt"), car.x, car.y, car.lift, car.yaw);
      const at = ((this.angle / (2 * Math.PI)) * 32 + 64) % 32, a = Math.floor(at);
      gl.uniform4f(p.at("look"), a % 32, (a + 1) % 32, at - a, Math.sqrt(1 - KEY_UP * KEY_UP) / KEY_UP);
      gl.uniform2f(p.at("lookAt"), Math.cos(this.angle), Math.sin(this.angle));
    }
  }

  draw() {
    const { gl, canvas, car } = this, { programs: P } = this;
    this.aim();
    const flat = Math.sqrt(1 - KEY_UP * KEY_UP);
    // By night the light comes from the lamp: seen from the car it stands elsewhere wherever the car goes.
    const lampSide = Math.atan2(LAMP_AT[1] - car.y, LAMP_AT[0] - car.x), side = this.night > 0.5 ? lampSide : KEY_SIDE;
    this.key = [flat * Math.cos(side), flat * Math.sin(side), KEY_UP];
    this.angle = side - car.yaw;
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(0.2, 0.2, 0.2, 1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    gl.disable(gl.BLEND);
    gl.disable(gl.CULL_FACE);

    // The car first: what it covers need not be painted.
    this.light(P.car);
    let p = P.car;
    const { axes, at } = this.pose();
    gl.uniformMatrix3fv(p.at("axes"), false, axes);
    gl.uniform3fv(p.at("at"), at);
    gl.uniform4f(p.at("wheels"), ...car.wheel.flatMap((w) => [Math.cos(w), Math.sin(w)]));
    gl.uniform1fv(p.at("press"), car.press.map((v) => v * TRAVEL));
    const turn16 = ((this.angle / (2 * Math.PI)) * 16 + 64) % 16, a = Math.floor(turn16) % 16, b = (a + 1) % 16, m = turn16 - Math.floor(turn16), share = new Float32Array(16);
    share[a] += 1 - m;
    share[b] += m;
    gl.uniformMatrix4fv(p.at("share"), false, share);
    gl.uniform3f(p.at("side"), a, b, m);
    gl.uniform3f(p.at("keyCar"), flat * Math.cos(this.angle), flat * Math.sin(this.angle), KEY_UP);
    gl.uniform4fv(p.at("paint"), this.paints ??= PAINTS.slice(0, 54).flatMap(([c, r]) => [...lin(c), r]));
    gl.uniform4fv(p.at("trait"), this.traits ??= PAINTS.slice(0, 54).flatMap(([, , metal = 0, grain = 0]) => [metal, grain, 0, 0]));
    gl.uniform3fv(p.at("lampAt"), this.lampAt ??= LIGHTS.flatMap(([, x, y]) => onCar([x, y, 0.8])));
    const bright = 0.75 + 1.0 * this.night;
    gl.uniform3fv(p.at("lampShine"), LIGHTS.flatMap(([, , , c], i) => SHINE[c].map((v) => v * car.lamps[i] * bright)));
    gl.uniform1f(p.at("near"), clamp((this.view.share * (canvas.width / this.now.wide) - 1.6) / 3, 0.15, 1));
    this.bind(3, this.board, p.at("board"));
    this.bind(4, this.boardLight, p.at("boardLight"));
    this.bind(5, this.wheelLight, p.at("wheelLight"));
    this.bind(6, this.label, p.at("label"));
    gl.enable(gl.CULL_FACE);
    gl.bindVertexArray(this.body);
    gl.drawElements(gl.TRIANGLES, this.count, gl.UNSIGNED_SHORT, 0);
    gl.disable(gl.CULL_FACE);

    this.drawThings((t) => t.clear === 1);

    this.light(P.desk);
    p = P.desk;
    this.bind(3, this.wood, p.at("wood"));
    this.bind(4, this.paper, p.at("paper"));
    this.bind(5, this.fibres, p.at("fibres"));
    const rods = new Float32Array(16), sizes = new Float32Array(16);
    this.rods.slice(0, 4).forEach((r, i) => { rods.set([...r.from, ...r.to], 4 * i); sizes.set([r.wide, r.high, r.dark ?? 1, 0], 4 * i); });
    gl.uniform4fv(p.at("rods"), rods);
    gl.uniform4fv(p.at("rodSize"), sizes);
    gl.uniform4f(p.at("star"), this.star.x, this.star.y, this.star.shine, 1);
    gl.bindVertexArray(this.desk);
    gl.drawElements(gl.TRIANGLES, this.deskCount, gl.UNSIGNED_SHORT, 0);

    this.light(P.floor);
    gl.bindVertexArray(this.nobody);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);

    // What lets something through comes last, from below to above.
    gl.enable(gl.BLEND);
    gl.depthMask(false);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    if (this.bands.size) {
      this.light(P.band);
      for (const b of this.bands.values()) { gl.uniform4fv(P.band.at("tint"), b.tint); gl.uniform1i(P.band.at("form"), b.form); gl.bindVertexArray(b.array); gl.drawArrays(gl.TRIANGLES, 0, b.count); }
    }
    this.drawThings((t) => t.clear < 1);
    const glows = [];
    LIGHTS.forEach(([, x, y, c], i) => {
      if (car.lamps[i] < 0.01) return;
      const place = this.onDesk(onCar([x, y, 1.2])), s = SHINE[c].map((v) => v * car.lamps[i]);
      glows.push({ at: place, size: 11 + 5 * this.night, tint: [...s.map((v) => v * (0.62 + 0.1 * this.night)), 0] });
    });
    for (const g of [...glows, ...this.glows]) this.glow(g);
    gl.depthMask(true);
    gl.disable(gl.BLEND);
    gl.bindVertexArray(null);
    this.drawn(this);
  }

  /** How bright the picture that has just been drawn is at a place of the page, 0 to 1: black or white words can be read there? */
  brightness({ x, y, width, height }) {
    const { gl, canvas } = this, k = canvas.width / Math.max(canvas.clientWidth, 1), w = Math.max(Math.round(width * k), 1), h = Math.max(Math.round(height * k), 1), dots = new Uint8Array(4 * w * h);
    gl.readPixels(Math.round(x * k), canvas.height - Math.round((y + height) * k), w, h, gl.RGBA, gl.UNSIGNED_BYTE, dots);
    let sum = 0;
    for (let i = 0; i < dots.length; i += 4) sum += 0.2126 * dots[i] + 0.7152 * dots[i + 1] + 0.0722 * dots[i + 2];
    return sum / (255 * w * h);
  }

  drawThings(which) {
    const { gl } = this, p = this.programs.thing, all = [...this.things.values()].filter(which);
    if (!all.length) return;
    this.light(p);
    gl.uniform4fv(p.at("paint"), this.thingPaints ??= PAINTS.slice(54).flatMap(([c, r]) => [...lin(c), r]));
    gl.uniform4fv(p.at("trait"), this.thingTraits ??= PAINTS.slice(54).flatMap(([, , metal = 0, grain = 0]) => [metal, grain, 0, 0]));
    for (const t of all) {
      gl.uniformMatrix3fv(p.at("axes"), false, t.axes);
      gl.uniform3fv(p.at("at"), t.at);
      gl.uniform1f(p.at("size"), t.size);
      gl.uniform1f(p.at("glow"), t.glow);
      gl.uniform1f(p.at("clear"), t.clear);
      gl.bindVertexArray(t.array);
      gl.drawElements(gl.TRIANGLES, t.count, gl.UNSIGNED_SHORT, 0);
    }
  }
  glow({ at, size, tint, form = 0, flat = false }) {
    const { gl, now } = this, p = this.programs.glow;
    // It floats before the thing that shines, else the board would cut it in two.
    if (!flat) at = V3.add(at, V3.unit(V3.add(now.eye, at, -1)), size * 1.05);
    gl.useProgram(p.p);
    gl.uniformMatrix4fv(p.at("lens"), false, now.lens);
    gl.uniform3fv(p.at("at"), at);
    gl.uniform3fv(p.at("side"), (flat ? [1, 0, 0] : now.right).map((v) => v * size));
    gl.uniform3fv(p.at("over"), (flat ? [0, 1, 0] : now.up).map((v) => v * size));
    gl.uniform4fv(p.at("tint"), tint);
    gl.uniform1i(p.at("form"), form);
    gl.bindVertexArray(this.nobody);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }
}
