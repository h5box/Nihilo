// The device in its place: on a desk, on a wall, in a fridge. WebGL2 without a library.
//
// The light is worked out here, in the first second and whenever something has moved: the graphics card looks at the
// scene from some hundred directions, one after the other, and adds up for each corner of each body, and for each spot
// of the desk, how much of the window, of the room and of the lamp it sees. That gives the soft shadows. While
// somebody turns the device nothing of that has to be done again, so a phone keeps up.

"use strict";

/** From the axes of the board to those of the scene: the middle of the device is the origin, its floor is z = 0. */
const BOARD = [-25, -19, 6.6];
const HALF = [27.4, 21.4], TALL = 14.9;
/** The lit part of the display: left, bottom, width, height, and how high it lies. */
const SCREEN = [-10.88, 1.26, 21.76, 10.88, 11.7];
const WINDOW = [-11.37, 0.77, 11.37, 12.63];
const BUTTON = [12, -12.25, 15.9], LAMP = [15.75, 0.25, 14.9], SOCKET = [0, -21.4, 8.23], HORN = [-22.5, 4.75, 14.9];
/** Millimetres that the button goes down, and that the plug goes out. */
const TRAVEL = 0.75, RISE = 0.4, PULLED = 21;

/** Half the angle of view: a long lens, as for pictures of things that are small. */
const LENS = Math.tan((9.5 * Math.PI) / 180);
/** Corners in a row of the table of light. */
const ROW = 256;
const SHADE = 1024, FLOOR = 512;
/** The floor's table of light is finest around the device: millimetres at which it has become half as fine, and its end. */
const FINE = 45, WIDE = 280;
/** Radius of what throws shadows. */
const REACH = 150;
/** Looks for each kind of light: window or strip lamp, room, night lamp, what the floor throws back. */
const LOOKS = [110, 130, 36, 40];

const lin = (hex) => [1, 3, 5].map((i) => { const v = parseInt(hex.slice(i, i + 2), 16) / 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; });

/** Colours of the case, darker than the dots on the page that stand for them: daylight makes them as bright as those. The button
 *  of each is a little apart from it. */
const COLOURS = {
  white: { case: "#e9e6df", plunger: "#d8d3c8" },
  graphite: { case: "#313338", plunger: "#42464c" },
  sage: { case: "#7b8c7c", plunger: "#6a7d6d" },
  brick: { case: "#a84830", plunger: "#bc5b40" },
};

/** Colour, roughness, metal, grain of each stuff; the first ones are those of nihilo, in its order. */
const PAINTS = [
  ["#b0a068", 0.7], ["#151515", 0.5], ["#cdcfd4", 0.34, 1], ["#18181b", 0.55], ["#96989c", 0.8], ["#b59a74", 0.5], ["#202020", 0.5], ["#1c1c20", 0.5],
  ["#e2e0d8", 0.6], ["#8cd89e", 0.18], ["#1a1a1a", 0.5], ["#eec86e", 0.28, 1], ["#0c1a2e", 0.5], ["#050608", 0.05], ["#b8bcc0", 0.3, 1], ["#bec2c8", 0.3, 1],
  ["#2b2f36", 0.5], ["#787a80", 0.35, 1], ["#5c687a", 0.5], ["#808080", 0.5],
  ["#ffffff", 0.46, 0, 1], ["#ffffff", 0.4, 0, 0.6], ["#e8e6e1", 0.5, 0, 0.5], ["#e4e2dd", 0.55, 0, 0.3], ["#c9ccd0", 0.25, 1], ["#f3f1ec", 0.1], ["#7a3208", 0.03],
  ["#e0a526", 0.28], ["#d9b283", 0.7], ["#2c2c30", 0.35], ["#c9b27a", 0.3, 1], ["#c9807a", 0.75], ["#f2f0ec", 0.3], ["#f7f5f1", 0.22], ["#d9a57e", 0.62, 0, 0.5],
];

/** Where the light comes from. `key`: middle of the window as seen from the device, its half width and height as tangents;
 *  `night`: the same of the lamp. Colours are what a white sheet throws back. */
const PLACES = {
  desk: {
    key: [[-0.78, 0.5, 0.66], 0.42, 0.52], night: [[-0.62, 0.6, 0.6], 0.17, 0.2],
    day: { key: [1.62, 1.5, 1.32], dome: [0.42, 0.47, 0.54], bounce: [0.34, 0.24, 0.15] },
    dark: { lamp: [0.34, 0.2, 0.095], dome: [0.03, 0.042, 0.075], bounce: [0.03, 0.02, 0.014] },
    turn: -0.24, tilt: 1.3, look: [1, 0, 6],
  },
  wall: {
    key: [[-0.8, 0.34, 0.56], 0.38, 0.55], night: [[-0.5, 0.72, 0.5], 0.17, 0.2],
    day: { key: [1.3, 1.22, 1.08], dome: [0.5, 0.52, 0.55], bounce: [0.4, 0.38, 0.34] },
    dark: { lamp: [0.36, 0.225, 0.115], dome: [0.03, 0.042, 0.075], bounce: [0.05, 0.034, 0.022] },
    turn: 0.36, tilt: -0.1, look: [2, -3, 6],
  },
  fridge: {
    key: [[0.1, 0.62, 0.78], 0.75, 0.16], night: [[0.1, 0.62, 0.78], 0.3, 0.1],
    day: { key: [1.3, 1.36, 1.38], dome: [0.46, 0.52, 0.56], bounce: [0.42, 0.47, 0.5] },
    dark: { lamp: [0.06, 0.075, 0.1], dome: [0.045, 0.06, 0.085], bounce: [0.03, 0.04, 0.055] },
    turn: -0.24, tilt: 1.22, look: [1, 0, 6],
  },
};
const MODES = { desk: 0, wall: 1, fridge: 2 };

// ---------------------------------------------------------------------------
// Programs of the graphics card

const HEAD = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler2DShadow;
`;

/** The whole surface of a target. */
const SHEET = `${HEAD}
void main() { gl_Position = vec4(vec2(gl_VertexID == 1 ? 3. : -1., gl_VertexID == 2 ? 3. : -1.), 0., 1.); }`;

const SHADE_VERTEX = `${HEAD}
layout(location = 0) in vec3 place;
uniform mat4 sun;
void main() { gl_Position = sun * vec4(place, 1.); }`;
const NOTHING = `${HEAD}
void main() {}`;

/** What one look at the scene adds: to the corners of bodies, or to the floor. */
const LOOK = `${HEAD}
uniform sampler2D places, normals;
uniform sampler2DShadow shade;
uniform mat4 sun;
uniform vec3 toward;
uniform vec4 kind;
uniform bool floors;
uniform float turn;
out vec4 result;
/** Between -1 and 1, another pair for each spot and each look; those of one spot fill the square evenly (the R2 sequence). */
vec2 shake(vec2 p) {
  vec3 q = fract(vec3(p.xyx) * vec3(.1031, .1030, .0973));
  q += dot(q, q.yzx + 33.33);
  return fract(fract((q.xx + q.yz) * q.zy) + turn * vec2(.7548777, .5698403)) * 2. - 1.;
}
void main() {
  vec3 p, n;
  if (floors) {
    vec2 u = gl_FragCoord.xy / ${FLOOR}. * 2. - 1.;
    p = vec3(${FINE}. * tan(u * atan(${WIDE / FINE})), 0.);
    n = vec3(0., 0., 1.);
    // Each spot looks a little beside itself, every time elsewhere: shadows get soft without steps. The farther from the
    // device, the higher is what throws them, and the softer they are.
    vec2 beyond = max(abs(p.xy) - vec2(27., 21.), 0.);
    p.xy += shake(gl_FragCoord.xy) * min(.35 + .06 * length(beyond), 4.);
  } else {
    p = texelFetch(places, ivec2(gl_FragCoord.xy), 0).xyz;
    n = normalize(texelFetch(normals, ivec2(gl_FragCoord.xy), 0).xyz);
  }
  float slant = dot(n, toward);
  if (slant <= 0.) discard;
  // From a little above the surface, so that it does not shade itself; from far off, more so.
  vec3 q = (sun * vec4(p + n * .3 + toward * .25, 1.)).xyz * .5 + .5;
  float open = any(greaterThan(abs(q.xy - .5), vec2(.499))) ? 1. : texture(shade, vec3(q.xy, q.z - .0006));
  // Nothing comes from below the floor to where the floor is not lit.
  if (toward.z < 0.) open *= smoothstep(-1., 14., p.z) * .7 + .3;
  result = kind * slant * open;
}`;

const LIGHT = `
uniform vec3 eye;
uniform vec3 keyLight, domeLight, lampLight, bounceLight;
uniform vec3 keyAt, keySide, keyOver, lampAt;
uniform vec2 keySize;
uniform float lampSize, night;
uniform int mode;
uniform vec3 heat;
uniform sampler2D leaves;

vec3 toned(vec3 c) {
  // Bright colours give way to white instead of being cut off.
  float peak = max(c.r, max(c.g, c.b));
  const float start = .72;
  if (peak > start) {
    float now = 1. - (1. - start) * (1. - start) / (peak + 1. - 2. * start);
    c = mix(c * now / peak, vec3(now), 1. - 1. / (.14 * (peak - now) + 1.));
  }
  return mix(c * 12.92, 1.055 * pow(max(c, vec3(0.)), vec3(1. / 2.4)) - .055, step(.0031308, c));
}
/** The light on a floor or a wall is not the same everywhere: more near the window, behind the leaves of a plant less, a pool
 *  under the lamp. */
float fallKey(vec3 p) {
  float f = clamp(1. + dot(p.xy, normalize(keyAt.xy)) * .0022, .25, 1.7);
  if (mode == 2) return f;
  vec2 q = p.xy - keyAt.xy / keyAt.z * p.z;
  return f * mix(.42, 1.1, texture(leaves, q / 400. + .5).r);
}
float fallLamp(vec3 p) { vec2 d = p.xy - lampAt.xy * 120.; float f = 1. / (1. + dot(d, d) / 15000.); return f * f * 2.6; }

/** The room as a surface of this roughness mirrors it in direction d. */
vec3 room(vec3 d, float rough, float open) {
  float soft = .015 + rough * rough * 1.1;
  float up = d.z;
  vec3 c = (domeLight * 1.15 + .02 * keyLight) * mix(.35, 1.25, smoothstep(-.3 - soft, .9 + soft, up + .35 * dot(d, keyAt)));
  c = mix(bounceLight * 1.1, c, smoothstep(-soft - .05, soft + .05, up));
  float face = dot(d, keyAt);
  if (face > .05) {
    vec2 q = vec2(dot(d, keySide), dot(d, keyOver)) / face;
    vec2 edge = smoothstep(keySize + soft, keySize - soft, abs(q));
    float pane = edge.x * edge.y;
    // The bars of the window, which only a glossy thing shows.
    float bars = smoothstep(.0, .03 + soft, abs(q.x) - .012) * smoothstep(.0, .03 + soft, abs(q.y - keySize.y * .3) - .012);
    pane *= mode == 2 ? 1. : mix(bars, 1., clamp(soft * 5., 0., 1.));
    float spread = keySize.x * keySize.y / ((keySize.x + soft * .8) * (keySize.y + soft * .8));
    c += keyLight * 2.3 * pane * spread * open;
  }
  float near = acos(clamp(dot(d, lampAt), -1., 1.));
  float disc = smoothstep(lampSize + soft, max(lampSize - soft, 0.), near);
  c += lampLight * 9. * disc * (lampSize * lampSize) / ((lampSize + soft) * (lampSize + soft)) * open;
  return c;
}
`;

const FLOOR_VERTEX = `${HEAD}
uniform mat4 lens;
out vec3 spot;
void main() {
  vec2 c = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2. - 1.;
  spot = vec3(c * 1800., 0.);
  gl_Position = lens * vec4(spot, 1.);
}`;

const NOISE = `
float hash(vec2 p) { vec3 q = fract(vec3(p.xyx) * .1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
float noise(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * (3. - 2. * f);
  return mix(mix(hash(i), hash(i + vec2(1., 0.)), f.x), mix(hash(i + vec2(0., 1.)), hash(i + 1.), f.x), f.y);
}
float cloud(vec2 p) { float s = 0., a = .5; for (int i = 0; i < 5; i++) { s += a * noise(p); p = p * 2.03 + 17.; a *= .5; } return s; }
`;

/** Oak, made once: colour, and in alpha how rough it is. The picture is 480 mm wide and 240 mm high. */
const WOOD = `${HEAD}
${NOISE}
out vec4 result;
void main() {
  vec2 p = gl_FragCoord.xy / vec2(2048., 1024.) * vec2(480., 240.) + vec2(300., 700.);
  float bend = cloud(p * vec2(.0022, .013));
  float ring = p.y * .16 + bend * 6. + .35 * noise(p * vec2(.006, .11));
  float f = fract(ring), late = smoothstep(.15, .95, f) * (1. - smoothstep(.95, 1., f));
  float fibre = noise(p * vec2(.05, 4.6)) * .5 + noise(p * vec2(.11, 9.)) * .5;
  float pore = smoothstep(.66, .9, noise(p * vec2(.07, 7.5) + 9.)) * (.35 + .65 * late);
  float broad = cloud(p * vec2(.003, .018) + 80.);
  vec3 c = mix(vec3(.815, .68, .52), vec3(.735, .575, .405), clamp(late * .55 + broad * .7 - .2, 0., 1.));
  c *= .955 + .085 * fibre;
  c = mix(c, vec3(.56, .41, .27), pore * .42);
  result = vec4(c, .44 + .12 * fibre + .16 * pore);
}`;

/** The shadow of a plant at the window, 400 mm wide, made once: 1 where the light comes through. */
const LEAVES = `${HEAD}
${NOISE}
out vec4 result;
void main() {
  vec2 p = gl_FragCoord.xy / 512. * 400. - 200.;
  float open = 1.;
  for (int twig = 0; twig < 3; twig++) {
    float w = float(twig);
    vec2 from = vec2(-190. + 62. * w, 150. + 36. * w), along = normalize(vec2(.94, -.44 - .1 * w));
    for (int i = 0; i < 9; i++) {
      float k = float(i), side = mod(k, 2.) * 2. - 1.;
      vec2 at = from + along * (k * 21. + 6. * hash(vec2(k, w))) + vec2(0., -.012 * k * k * 6.);
      vec2 axis = normalize(along + side * vec2(-along.y, along.x) * (.75 + .3 * hash(vec2(w, k + 4.)))), q = p - at - axis * 21.;
      vec2 u = vec2(dot(q, axis) / 23., dot(q, vec2(-axis.y, axis.x)) / 8.5);
      float x = clamp(u.x, -1., 1.), leaf = abs(u.y) - (1. - x * x) * (1. - .25 * x) + abs(u.x - x) * 5.;
      open = min(open, smoothstep(-.55, .75, leaf));
    }
  }
  // Two bars of the window.
  float bar = abs(dot(p - vec2(96., -30.), normalize(vec2(.93, .37)))), beam = abs(dot(p - vec2(10., -118.), normalize(vec2(-.3, .95))));
  open = min(open, smoothstep(2., 17., bar)) * mix(.25, 1., smoothstep(2., 17., beam));
  result = vec4(open);
}`;

const FLOOR_FRAGMENT = `${HEAD}
in vec3 spot;
uniform sampler2D before, after, wood, grain;
uniform vec4 wasOver, isOver;
uniform float blend, far;
uniform vec3 backdrop;
out vec4 result;
${LIGHT}
/** The table of light, a little out of focus: that takes the rest of its grain away. */
vec4 smoothed(sampler2D table, vec2 u) {
  const float s = 1.1 / ${FLOOR}.;
  return texture(table, u) * .28 + (texture(table, u + vec2(s, s * .4)) + texture(table, u + vec2(-s * .4, s)) + texture(table, u - vec2(s, s * .4)) + texture(table, u - vec2(-s * .4, s))) * .18;
}
void main() {
  vec2 u = atan(spot.xy / ${FINE}.) / atan(${WIDE / FINE}) * .5 + .5;
  vec4 seen = smoothed(before, u) * wasOver;
  if (blend > 0.) seen = mix(seen, smoothed(after, u) * isOver, blend);
  vec4 none = vec4(keyAt.z, 1., lampAt.z, 0.);
  float edge = max(abs(u.x - .5), abs(u.y - .5));
  seen = mix(seen, none, smoothstep(.46, .5, edge));
  vec3 toEye = normalize(eye - spot), n = vec3(0., 0., 1.);
  vec3 base; float rough, shine = 1.;
  if (mode == 0) {
    vec4 w = texture(wood, spot.xy / vec2(480., 240.));
    base = pow(w.rgb, vec3(2.2));
    rough = w.a;
    n = normalize(vec3((texture(grain, spot.xy / vec2(60., 9.)).xy - .5) * .05, 1.));
  } else if (mode == 1) {
    vec2 g = (texture(grain, spot.xy / 46.).xy - .5) * .16 + (texture(grain, spot.xy / 17.).xy - .5) * .05;
    n = normalize(vec3(g, 1.));
    base = vec3(.60, .565, .505);
    rough = .75;
    shine = .5;
  } else {
    base = vec3(.66, .715, .74);
    rough = .22;
  }
  float key = max(dot(n, keyAt), 0.) / keyAt.z;
  vec3 light = keyLight * seen.r * key * fallKey(spot) + domeLight * seen.g + lampLight * seen.b * fallLamp(spot) * 2.2 * max(dot(n, lampAt), 0.) / lampAt.z;
  vec3 c = base * light;
  float glance = 1. - max(dot(n, toEye), 0.);
  float f = (.04 + .96 * pow(glance, 5.) * (1. - rough)) * shine;
  vec3 r = reflect(-toEye, n);
  c += room(r, rough, seen.r / max(keyAt.z, .1)) * f * mix(.25, 1., seen.g);
  c += base * heat * .35 * exp(-dot(spot.xy, spot.xy) / 9000.);
  float away = length(spot.xy - eye.xy * .15);
  c = mix(c, backdrop, smoothstep(far * .35, far, away));
  result = vec4(toned(c), 1.);
}`;

const BODY_VERTEX = `${HEAD}
layout(location = 0) in vec3 place;
layout(location = 1) in vec3 normal;
layout(location = 2) in uint stuff;
uniform mat4 lens;
uniform vec3 move;
uniform float flip;
uniform sampler2D before, after;
uniform vec4 wasOver, isOver;
uniform float blend;
// Centroid: a dot that a wall covers only in part must not be given a height beyond the wall.
centroid out vec3 spot, facing;
centroid out vec4 seen;
flat out int matter;
void main() {
  ivec2 at = ivec2(gl_VertexID & ${ROW - 1}, gl_VertexID >> 8);
  seen = mix(texelFetch(before, at, 0) * wasOver, texelFetch(after, at, 0) * isOver, blend);
  spot = place + move;
  facing = normal;
  matter = int(stuff);
  gl_Position = lens * vec4(spot.xy, spot.z * flip, 1.);
}`;

const BODY_FRAGMENT = `${HEAD}
centroid in vec3 spot, facing;
centroid in vec4 seen;
flat in int matter;
uniform vec4 paint[40];  // colour, roughness
uniform vec4 trait[40];  // metal, grain
uniform sampler2D picture, halo, grain, wood;
uniform float lamp, fog, power, near, lit, press;
uniform vec2 cup;
uniform vec3 inkOf;
out vec4 result;
${LIGHT}
${NOISE}
/** Whether something inside the case is seen through one of its openings. Graphics cards do not know well how far away a wall is
 *  that they see from its edge, and without this such walls shine through the lid as specks and dotted lines. */
bool through(vec3 d) {
  // Where the edges of the openings are broken, 0.35 mm below the top, they are as narrow as they get.
  vec2 q = spot.xy + d.xy * ((${TALL - 0.35} - spot.z) / max(d.z, .001)), f = spot.xz + d.xz * ((-21.4 - spot.y) / min(d.y, -.001));
  bool window = abs(q.x) < 11.47 && abs(q.y - 6.7) < 6.03, vents = abs(q.x - 16.75) < 3.1 && abs(q.y - 8.03) < 3.13, pins = abs(q.x - 22.95) < 1.7 && abs(q.y) < 5.5;
  vec2 h = abs(q - vec2(-22.5, 4.75));
  bool horn = min(length(h), min(distance(h, vec2(2.2, 0.)), distance(h, vec2(1.1, 1.91)))) < .68;
  bool round_ = horn || distance(q, vec2(15.75, .25)) < 1.1 || distance(q, vec2(12., -12.25)) < 2.1;
  return window || vents || pins || round_ || (d.y < 0. && abs(f.x) < 6.5 && f.y > 3.5 && f.y < 13.);
}
void main() {
  vec3 n = normalize(facing), toEye = normalize(eye - spot);
  if (all(lessThan(abs(spot.xy), vec2(25.6, 19.6))) && spot.z < 14.2 && !through(eye - spot)) discard;
  vec3 base = paint[matter].rgb;
  float rough = paint[matter].a, metal = trait[matter].x, rich = trait[matter].y;
  vec3 a = abs(n);
  vec2 flat_ = a.z > .6 ? spot.xy : a.x > a.y ? spot.yz : spot.xz;
  if (rich > 0.) {
    // The fine grain of moulded plastic, which one sees from near only.
    vec2 g = (texture(grain, flat_ / 9.).xy - .5) * .34 * rich * near;
    vec3 t = a.z > .6 ? vec3(1., 0., 0.) : vec3(0., 0., 1.);
    vec3 b = normalize(cross(n, t));
    n = normalize(n + cross(b, n) * g.x + b * g.y);
  }
  vec4 s = clamp(seen, 0., 1.4);
  vec3 light = keyLight * s.r * fallKey(spot) + domeLight * s.g + lampLight * s.b * fallLamp(spot) * 2.2 + bounceLight * s.a;
  light += heat * max(dot(n, vec3(-.8, .1, .6)), 0.) * smoothstep(.2, .9, s.g);
  // The lid takes light from a cap that goes down, first at its edge.
  if (matter == 21) light *= 1. - press * (.12 + .3 * smoothstep(.9, 1.9, distance(spot.xy, vec2(${BUTTON[0]}, ${BUTTON[1]}))));
  bool glass = matter == 13;
  bool lid = matter == 20 && spot.z > ${TALL - 0.6};
  // The display lights the walls around it, the lamp those of its hole.
  bool well = spot.x > ${WINDOW[0] - 0.5} && spot.x < ${WINDOW[2] + 0.5} && spot.y > ${WINDOW[1] - 0.5} && spot.y < ${WINDOW[3] + 0.5} && spot.z > 11. && !glass;
  vec2 uv = (spot.xy - vec2(${SCREEN[0]}, ${SCREEN[1]})) / vec2(${SCREEN[2]}, ${SCREEN[3]});
  if (well) light += inkOf * textureLod(halo, clamp(uv, .03, .97), 1.).r * power * (.8 + .7 * night) * exp(-(spot.z - 11.7) * .5) * smoothstep(.0, .6, 1.2 - n.z);
  float hole = distance(spot.xy, vec2(${LAMP[0]}, ${LAMP[1]}));
  if (hole < 2.6 && spot.z < ${TALL + 0.05}) light += vec3(.05, 1., .22) * lamp * 5. * smoothstep(2.6, .9, hole) * (1.1 - n.z) * mix(.25, 1., smoothstep(14.9, 9., spot.z));
  float mist = 0.;
  if (fog > 0. && (lid || glass)) {
    float thick = cloud(spot.xy * .16) * .8 + .35 * noise(spot.xy * 1.9), rim = length((spot.xy - vec2(-2., 4.)) / vec2(26., 19.));
    mist = smoothstep(.0, .55, fog * 1.5 - rim * .62 - thick * .42) * (glass ? .5 : .82);
    rough = mix(rough, .7, mist);
  }
  vec3 f0 = mix(vec3(.04), base, metal);
  float glance = 1. - max(dot(n, toEye), 0.);
  vec3 f = f0 + (max(vec3(1. - rough), f0) - f0) * pow(glance, 5.);
  vec3 c = base * (1. - metal) * light;
  float open = smoothstep(.05, .8, s.g);
  // The metal of the plug shines as soon as it is out of its socket, before the light there is worked out anew.
  if (matter == ${STUFF.metal}) open = max(open, .85 * smoothstep(-21.6, -23., spot.y));
  vec3 mirror = room(reflect(-toEye, n), rough, clamp(max(s.r / max(dot(n, keyAt), .12), s.b * night), 0., 1.));
  c += mirror * f * open;
  if (matter == ${STUFF.tea}) {
    // Tea lets the white of the cup through where it is shallow.
    float deep = 1. - smoothstep(.55, 1., distance(spot.xy, cup) / 31.5);
    c = mix(vec3(.62, .26, .045), vec3(.30, .085, .012), deep) * light + mirror * f * open;
  }
  if (matter == ${STUFF.egg}) c += base * light * .16 * vec3(1., .55, .4) * pow(glance, 2.);
  if (glass) {
    // Dark glass: what is off is black, but for the window that it mirrors.
    c = mirror * f * open * mix(.16, 1., pow(glance, 2.));
    vec2 at = vec2(uv.x, 1. - uv.y);
    if (all(greaterThan(uv, vec2(0.))) && all(lessThan(uv, vec2(1.)))) {
      float dot_ = texture(picture, at, -.35).r, soft = texture(halo, at).r;
      c += inkOf * power * (mix(dot_ * 1.25, soft * 1.3, mist * .8) + soft * soft * (.13 + .15 * night));
    } else c += inkOf * power * .03 * texture(halo, clamp(at, 0., 1.)).r;
  }
  // By night its light lies on the case around it.
  if (lid) { vec2 off = max(abs(spot.xy - vec2(0., 6.7)) - vec2(11.4, 5.9), 0.); c += base * inkOf * power * lit * (.02 + .17 * night) * (.55 * exp(-length(off) / 2.2) + .45 * exp(-length(off) / 7.)); }
  if (matter == 9) c = mix(c, vec3(.35, 1., .5), .3) + vec3(.12, 1.2, .3) * lamp * 5.;
  c = mix(c, vec3(.62, .68, .74) * light * .95, mist);
  result = vec4(toned(c), 1.);
}`;

/** Light and air without a body: the shine of the lamp, warm streaks, breath, cold mist, rings of sound. */
const AIR_VERTEX = `${HEAD}
uniform mat4 lens;
uniform vec3 at, side, over;
out vec2 u;
void main() {
  u = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2. - 1.;
  gl_Position = lens * vec4(at + side * u.x + over * u.y, 1.);
}`;
const AIR_FRAGMENT = `${HEAD}
in vec2 u;
uniform vec4 tint;
uniform int form;
uniform float turn;
out vec4 result;
${NOISE}
void main() {
  float r = length(u), s = 0.;
  if (form == 0) s = pow(max(1. - r, 0.), 2.2);
  else if (form == 1) s = pow(max(1. - r, 0.), 1.2) * smoothstep(.25, .8, cloud(u * vec2(1.4, 3.) + turn));
  else s = smoothstep(turn, .0, abs(r - .8)); // a ring, as thick as turn says
  result = tint * s;
}`;

// ---------------------------------------------------------------------------

/** One of many numbers that fill the space between 0 and 1 evenly. */
function halton(i, base) {
  let [f, r] = [1, 0];
  for (i++; i > 0; i = Math.floor(i / base)) (f /= base), (r += f * (i % base));
  return r;
}

const ease = (now, to, seconds, dt) => to + (now - to) * Math.exp(-dt / seconds);

class Stage {
  /** `file`: sentinel.bin. `moved(places)` is told where button, plug and horn are on the screen after each picture. `inset`: how many
   *  pixels at each side words cover. */
  constructor(canvas, file, moved, inset) {
    this.canvas = canvas;
    this.moved = moved;
    this.inset = inset;
    const gl = (this.gl = canvas.getContext("webgl2", { antialias: true, alpha: false, powerPreference: "high-performance" }));
    if (!gl) throw new Error("no WebGL2");
    // Whoever has neither gets light without shadows.
    this.adds = !!(gl.getExtension("EXT_color_buffer_float") || gl.getExtension("EXT_color_buffer_half_float"));
    const sharp = gl.getExtension("EXT_texture_filter_anisotropic");
    this.sharpen = () => sharp && gl.texParameterf(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, Math.min(8, gl.getParameter(sharp.MAX_TEXTURE_MAX_ANISOTROPY_EXT)));

    this.shade = this.program(SHADE_VERTEX, NOTHING);
    this.look = this.program(SHEET, LOOK);
    this.ground = this.program(FLOOR_VERTEX, FLOOR_FRAGMENT);
    this.body = this.program(BODY_VERTEX, BODY_FRAGMENT);
    this.air = this.program(AIR_VERTEX, AIR_FRAGMENT);
    this.nobody = gl.createVertexArray();

    this.readDevice(file);
    this.makeTextures();
    this.state = {
      place: "desk", colour: "white", night: 0, nightTo: 0, press: 0, pressTo: 0, speed: 0, plug: 0, plugTo: 0, power: 1, lamp: 0, lampTo: 0,
      fog: 0, fogTo: 0, heat: 0, heatTo: 0, tone: 0,
      turn: 0, tilt: 1, turnTo: 0, tiltTo: 1, zoom: 1, zoomTo: 1, spinning: 0,
    };
    this.motes = [];
    this.rings = [];
    // At the beginning everything else goes first: the light gets better once the device is awake.
    this.patient = true;
    this.cupAt = [0, 0];
    this.picture(null);
    this.colour("white", true);
    this.place("desk", true);
    this.steer();
    this.still = matchMedia("(prefers-reduced-motion: reduce)");
    if (!this.still.matches) this.arrive();
    canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); this.lost = true; });
    // A phone takes the picture away from pages that it has put aside. There is nothing to lose here: begin again.
    canvas.addEventListener("webglcontextrestored", () => location.reload());
    new ResizeObserver(() => this.resize()).observe(canvas);
    this.resize();
    const loop = (t) => { this.step(t / 1000); requestAnimationFrame(loop); };
    requestAnimationFrame(loop);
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

  // ------------------------------------------------------------------ bodies

  readDevice(file) {
    const v = new DataView(file), corners = v.getUint32(0, true), count = v.getUint32(4, true);
    const index = new Uint32Array(file, 12, count), rest = new Int8Array(file, 12 + 4 * count, 4 * corners), at = new Int16Array(file, 12 + 4 * count + 4 * corners, 3 * corners);
    const s = (this.device = { corners, index, fixed: v.getUint32(8, true), places: new Float32Array(3 * corners), normals: new Int8Array(4 * corners) });
    for (let i = 0; i < corners; i++) {
      for (let k = 0; k < 3; k++) (s.places[3 * i + k] = at[3 * i + k] / 500 + BOARD[k]), (s.normals[4 * i + k] = rest[4 * i + k]);
      const stuff = rest[4 * i + 3] & 255;
      s.normals[4 * i + 3] = stuff >= 200 ? stuff - 200 + STUFF.case : stuff;
    }
  }

  /** What belongs to the place, plug and cable, behind the device in one list of corners. */
  furnish() {
    const { gl, device } = this, { place } = this.state, { tall, above } = this.layout();
    const things = new Shape();
    if (place === "desk") {
      this.cupAt = tall ? [32, Math.max(above + 5, 62)] : [76, 34];
      things.add(cup().put(0, [...this.cupAt, 0]));
      things.add(pencil().put(tall ? 4.36 : 4.2, tall ? [-24, -30, 0] : [-45, 14, 0]));
    } else if (place === "wall") {
      this.switchAt = tall ? [22, Math.max(above + 24, 68), 0] : [98, 6, 0];
      things.add(wallSwitch().put(0, this.switchAt));
    } else {
      things.add(egg().put(0.5, tall ? [30, Math.max(above + 2, 50), 0] : [72, 34, 0]));
      things.add(egg().put(-1.1, tall ? [61, 17, 0] : [98, -14, 0]));
    }
    const wire = this.wire(1);
    const lists = [things, plug().put(0, SOCKET), wire].map((l) => l.outward());
    const total = device.corners + lists.reduce((n, l) => n + l.stuffs.length, 0);
    this.rows = Math.ceil((total + 8) / ROW);
    const places = new Float32Array(this.rows * ROW * 3), normals = new Int8Array(this.rows * ROW * 4);
    places.set(device.places);
    normals.set(device.normals);
    const index = new Uint32Array(device.index.length + lists.reduce((n, l) => n + l.index.length, 0));
    index.set(device.index);
    let [corner, item] = [device.corners, device.index.length];
    const parts = lists.map((l) => {
      const part = { first: corner, from: item, count: l.index.length };
      places.set(l.places, 3 * corner);
      l.stuffs.forEach((stuff, i) => { for (let k = 0; k < 3; k++) normals[4 * (corner + i) + k] = Math.round(l.normals[3 * i + k] * 127); normals[4 * (corner + i) + 3] = stuff; });
      l.index.forEach((v, i) => (index[item + i] = v + corner));
      corner += l.stuffs.length;
      item += l.index.length;
      return part;
    });
    this.parts = { device: { from: 0, count: device.fixed }, plunger: { from: device.fixed, count: device.index.length - device.fixed }, things: parts[0], plug: parts[1], cable: parts[2] };
    this.corners = { places, normals, count: item };
    const buffer = (target, data) => { const b = gl.createBuffer(); gl.bindBuffer(target, b); gl.bufferData(target, data, target === gl.ARRAY_BUFFER ? gl.DYNAMIC_DRAW : gl.STATIC_DRAW); return b; };
    if (this.shape) { gl.deleteVertexArray(this.shape); this.buffers.forEach((b) => gl.deleteBuffer(b)); }
    this.shape = gl.createVertexArray();
    gl.bindVertexArray(this.shape);
    this.buffers = [buffer(gl.ARRAY_BUFFER, places)];
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
    this.buffers.push(buffer(gl.ARRAY_BUFFER, normals));
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 3, gl.BYTE, true, 4, 0);
    gl.enableVertexAttribArray(2);
    gl.vertexAttribIPointer(2, 1, gl.UNSIGNED_BYTE, 4, 3);
    this.buffers.push(buffer(gl.ELEMENT_ARRAY_BUFFER, index));
    gl.bindVertexArray(null);
    this.tableOfCorners();
    this.makeTargets();
  }

  /** The cable when the plug is `out`, 0 to 1, of its socket. */
  wire(out) {
    const y = SOCKET[1] - 20.5 - out * PULLED, z = SOCKET[2] - out * 4.6, { place } = this.state;
    if (place === "wall") return cable([[0, y, z], [0, y - 14, z], [0.6, y - 40, z - 1.5], [-1.5, y - 90, 4], [1.5, y - 170, 3], [0, -330, 3]]);
    return cable([[0, y, z], [0.4, y - 9, z - 0.4], [3, y - 24, 3.2], [16, y - 42, 1.8], [44, y - 52, 1.8], [84, y - 44, 1.8], [130, y - 52, 1.8], [240, y - 96, 1.8]]);
  }

  /** Puts plug and cable where they are now. */
  movePlug() {
    const { gl, corners, parts } = this, out = this.state.plug;
    const move = (shape, first) => {
      corners.places.set(shape.places, 3 * first);
      for (let i = 0; i < shape.stuffs.length; i++) for (let k = 0; k < 3; k++) corners.normals[4 * (first + i) + k] = Math.round(shape.normals[3 * i + k] * 127);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.buffers[0]);
      gl.bufferSubData(gl.ARRAY_BUFFER, 12 * first, corners.places, 3 * first, shape.places.length);
      gl.bindBuffer(gl.ARRAY_BUFFER, this.buffers[1]);
      gl.bufferSubData(gl.ARRAY_BUFFER, 4 * first, corners.normals, 4 * first, 4 * shape.stuffs.length);
    };
    move(plug().put(0, [0, SOCKET[1] - out * PULLED, SOCKET[2] - Math.max(out - 0.35, 0) * 7]), parts.plug.first);
    move(this.wire(out), parts.cable.first);
  }

  // ------------------------------------------------------------------- light

  texture(inside, format, type, width, height, data, filter, wrap) {
    const { gl } = this, t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, inside, width, height, 0, format, type, data);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter === gl.LINEAR_MIPMAP_LINEAR ? gl.LINEAR : filter);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, wrap ?? gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, wrap ?? gl.CLAMP_TO_EDGE);
    return t;
  }

  tableOfCorners() {
    const { gl, corners, rows } = this;
    if (this.tables) this.tables.forEach((t) => gl.deleteTexture(t));
    const wide = new Float32Array(rows * ROW * 4);
    for (let i = 0; i < rows * ROW; i++) for (let k = 0; k < 3; k++) wide[4 * i + k] = corners.places[3 * i + k];
    this.tables = [this.texture(gl.RGBA32F, gl.RGBA, gl.FLOAT, ROW, rows, wide, gl.NEAREST), this.texture(gl.RGBA8_SNORM, gl.RGBA, gl.BYTE, ROW, rows, corners.normals, gl.NEAREST)];
  }

  /** Two sets of sums: the one that is shown, and the one that is being worked out. */
  makeTargets() {
    const { gl } = this;
    for (const s of this.sums ?? []) for (const t of [s.corners, s.floor]) gl.deleteTexture(t.picture), gl.deleteFramebuffer(t.frame);
    const target = (width, height, filter) => {
      const picture = this.adds ? this.texture(gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT, width, height, null, filter)
        : this.texture(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, width, height, new Uint8Array(width * height * 4).fill(150), filter);
      const frame = gl.createFramebuffer();
      if (this.adds) {
        gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, picture, 0);
        gl.clearColor(0, 0, 0, 0);
        gl.clear(gl.COLOR_BUFFER_BIT);
      }
      return { picture, frame, width, height };
    };
    this.sums = [0, 1].map(() => ({ corners: target(ROW, this.rows, gl.NEAREST), floor: target(FLOOR, FLOOR, gl.LINEAR), weight: [0, 0, 0, 0] }));
    this.shown = 0;
    this.blend = 0;
    this.turning = false;
    this.todo = [];
    if (!this.shadow) {
      const depth = this.texture(gl.DEPTH_COMPONENT24, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT, SHADE, SHADE, null, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL);
      const frame = gl.createFramebuffer();
      gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, depth, 0);
      gl.drawBuffers([gl.NONE]);
      gl.readBuffer(gl.NONE);
      this.shadow = { depth, frame };
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  /** All looks at the scene that its light takes, the kinds mixed so that the first ones already tell most. */
  plan() {
    const { key, night } = PLACES[this.state.place], all = [];
    const window = ([at, w, h], i) => {
      const n = V.unit(at), side = V.unit(V.cross([0, 0, 1], n)), over = V.cross(n, side);
      return V.unit(V.add(V.add(n, side, w * (2 * halton(i, 2) - 1)), over, h * (2 * halton(i, 3) - 1)));
    };
    const toKey = V.unit(key[0]);
    const kinds = [
      (i) => [window(key, i), 1],
      (i) => { // more from the side of the window
        const z = 1 - halton(i, 2) * 0.97, a = 2 * Math.PI * halton(i, 3), r = Math.sqrt(1 - z * z), d = [r * Math.cos(a), r * Math.sin(a), z];
        return [d, 0.75 + 0.45 * V.dot(d, toKey)];
      },
      (i) => [window(night, i), 1],
      (i) => { const z = -0.05 - 0.95 * halton(i, 2), a = 2 * Math.PI * halton(i, 3), r = Math.sqrt(1 - z * z); return [[r * Math.cos(a), r * Math.sin(a), z], 1]; },
    ];
    LOOKS.forEach((count, kind) => { for (let i = 0; i < count; i++) { const [toward, weight] = kinds[kind](i); all.push({ kind, toward, weight, number: i, turn: (i + 0.5 + kind * 0.13) / count }); } });
    return all.sort((a, b) => a.turn - b.turn);
  }

  /** The light has to be worked out again. `now`: what is shown is not worth keeping, so the new light is shown from its
   *  first looks on and gets better under the eyes; else the old one stays until the new one is good. */
  relight(now) {
    if (!this.adds) return;
    const { gl } = this;
    if (this.turning) this.settle();
    this.working = this.sums[now ? this.shown : 1 - this.shown];
    this.working.weight = [0, 0, 0, 0];
    this.tableOfCorners();
    for (const t of [this.working.corners, this.working.floor]) {
      gl.bindFramebuffer(gl.FRAMEBUFFER, t.frame);
      gl.clearColor(0, 0, 0, 0);
      gl.clear(gl.COLOR_BUFFER_BIT);
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    this.todo = this.plan();
    if (now) this.lights(56);
  }
  /** What was the new light is the light. */
  settle() {
    this.shown = 1 - this.shown;
    this.blend = 0;
    this.turning = false;
  }

  /** So many looks at the scene, one after the other. */
  lights(count) {
    const { gl, working } = this;
    gl.disable(gl.BLEND);
    for (const { kind, toward, weight, number } of this.todo.splice(0, count)) {
      const side = V.unit(V.cross(Math.abs(toward[2]) > 0.95 ? [0, 1, 0] : [0, 0, 1], toward)), over = V.cross(toward, side), m = [0, 0, 6];
      const sun = new Float32Array(16);
      [side, over, V.add([0, 0, 0], toward, -1)].forEach((axis, i) => { for (let k = 0; k < 3; k++) sun[4 * k + i] = axis[k] / REACH; sun[12 + i] = -V.dot(axis, m) / REACH; });
      sun[15] = 1;
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.shadow.frame);
      gl.viewport(0, 0, SHADE, SHADE);
      gl.enable(gl.DEPTH_TEST);
      gl.depthMask(true);
      gl.clear(gl.DEPTH_BUFFER_BIT);
      gl.useProgram(this.shade.p);
      gl.uniformMatrix4fv(this.shade.at("sun"), false, sun);
      gl.bindVertexArray(this.shape);
      gl.enable(gl.POLYGON_OFFSET_FILL);
      gl.polygonOffset(1.5, 2);
      gl.drawElements(gl.TRIANGLES, this.corners.count, gl.UNSIGNED_INT, 0);
      gl.disable(gl.POLYGON_OFFSET_FILL);

      gl.useProgram(this.look.p);
      const { at } = this.look;
      this.bind(0, this.tables[0], at("places"));
      this.bind(1, this.tables[1], at("normals"));
      this.bind(2, this.shadow.depth, at("shade"));
      gl.uniformMatrix4fv(at("sun"), false, sun);
      gl.uniform3fv(at("toward"), toward);
      gl.uniform4fv(at("kind"), [0, 1, 2, 3].map((k) => (k === kind ? weight : 0)));
      gl.uniform1f(at("turn"), number);
      gl.bindVertexArray(this.nobody);
      gl.disable(gl.DEPTH_TEST);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE);
      for (const [t, floors] of [[working.corners, 0], [working.floor, 1]]) {
        if (floors && kind === 3) continue;
        gl.bindFramebuffer(gl.FRAMEBUFFER, t.frame);
        gl.viewport(0, 0, t.width, t.height);
        gl.uniform1i(at("floors"), floors);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      }
      gl.disable(gl.BLEND);
      working.weight[kind] += weight * (kind === 1 || kind === 3 ? 0.5 : 1);
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  bind(unit, texture, at) {
    const { gl } = this;
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.uniform1i(at, unit);
  }

  // ---------------------------------------------------------------- pictures

  /** Fills a picture with what a program of the graphics card says. */
  paintOnce(texture, width, height, fragment) {
    const { gl } = this, frame = gl.createFramebuffer(), { p } = this.program(SHEET, fragment);
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, texture, 0);
    gl.viewport(0, 0, width, height);
    gl.useProgram(p);
    gl.bindVertexArray(this.nobody);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.deleteFramebuffer(frame);
    gl.deleteProgram(p);
  }

  makeTextures() {
    const { gl } = this;
    // Grain: the slopes of a soft noise that goes on without a seam.
    const size = 256, height = new Float32Array(size * size);
    let seed = 7;
    const random = () => ((seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff);
    for (let i = 0; i < height.length; i++) height[i] = random();
    for (let pass = 0; pass < 2; pass++) { const h = height.slice(); for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) { let s = 0; for (let j = -1; j < 2; j++) for (let i = -1; i < 2; i++) s += h[((y + j) & 255) * size + ((x + i) & 255)]; height[y * size + x] = s / 9; } }
    const slopes = new Uint8Array(size * size * 4);
    for (let y = 0; y < size; y++) for (let x = 0; x < size; x++) {
      const dx = height[y * size + ((x + 1) & 255)] - height[y * size + ((x - 1) & 255)], dy = height[((y + 1) & 255) * size + x] - height[((y - 1) & 255) * size + x];
      slopes.set([128 + dx * 700, 128 + dy * 700, 128, 255].map((v) => Math.min(Math.max(v, 0), 255)), 4 * (y * size + x));
    }
    this.grain = this.texture(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, size, size, slopes, gl.LINEAR_MIPMAP_LINEAR, gl.REPEAT);
    gl.generateMipmap(gl.TEXTURE_2D);
    this.sharpen();
    // Wood.
    this.wood = this.texture(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, 2048, 1024, null, gl.LINEAR_MIPMAP_LINEAR, gl.MIRRORED_REPEAT);
    this.paintOnce(this.wood, 2048, 1024, WOOD);
    gl.bindTexture(gl.TEXTURE_2D, this.wood);
    gl.generateMipmap(gl.TEXTURE_2D);
    this.sharpen();
    // Leaves.
    this.leaves = this.texture(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, 512, 512, null, gl.LINEAR);
    this.paintOnce(this.leaves, 512, 512, LEAVES);
    // The display: every dot 8 x 8, with the dark lines between dots that a real one has.
    this.dots = this.texture(gl.R8, gl.RED, gl.UNSIGNED_BYTE, 1024, 512, null, gl.LINEAR_MIPMAP_LINEAR);
    this.sharpen();
    this.halo = this.texture(gl.R8, gl.RED, gl.UNSIGNED_BYTE, 64, 32, null, gl.LINEAR_MIPMAP_LINEAR);
  }

  /** What the display shows: 128 x 64 bytes, or nothing. */
  picture(pixels) {
    const { gl } = this, dots = new Uint8Array(1024 * 512), soft = new Float32Array(64 * 32);
    // How much light the display gives, 1 for what it shows most of the time.
    this.lit = pixels ? Math.min(pixels.reduce((n, p) => n + (p > 0), 0) / 1100, 2) : 0;
    if (pixels) {
      for (let y = 0; y < 64; y++) for (let x = 0; x < 128; x++) {
        const v = pixels[y * 128 + x];
        if (!v) continue;
        // 133 of 255 is what the firmware asks for, and what the eye sees as white beside black.
        const light = Math.min(255, v * 1.9);
        for (let j = 0; j < 7; j++) dots.fill(light, (y * 8 + j) * 1024 + x * 8, (y * 8 + j) * 1024 + x * 8 + 7);
        soft[(y >> 1) * 64 + (x >> 1)] += light / 4;
      }
      for (let pass = 0; pass < 3; pass++) for (const [w, h, step, line] of [[64, 32, 1, 64], [32, 64, 64, 1]]) {
        const was = soft.slice();
        for (let j = 0; j < h; j++) for (let i = 0; i < w; i++) { let s = 0; for (let k = -2; k <= 2; k++) s += was[j * line + Math.min(Math.max(i + k, 0), w - 1) * step]; soft[j * line + i * step] = s / 5; }
      }
    }
    gl.bindTexture(gl.TEXTURE_2D, this.dots);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 1024, 512, gl.RED, gl.UNSIGNED_BYTE, dots);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.bindTexture(gl.TEXTURE_2D, this.halo);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 64, 32, gl.RED, gl.UNSIGNED_BYTE, Uint8Array.from(soft));
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    this.wake();
  }

  // ------------------------------------------------------- what the page says

  wake() { this.dirty = true; }
  /** Pixels per millimetre at zoom 1, so that the device fills its share of what no control covers; whether there is more room
   *  above the device than beside it, for what stands around it; and how many millimetres of it. */
  layout() {
    const { inset, canvas } = this, wide = canvas.clientWidth, high = Math.max(canvas.clientHeight, 1);
    const share = Math.min(((wide - inset.left - inset.right) * 0.76) / 60, ((high - inset.top - inset.bottom) * 0.6) / 50);
    return { share, tall: wide / high < 1.2, above: Math.round((high + inset.top - inset.bottom) / 2 / share) };
  }
  colour(name) {
    this.state.colour = name;
    this.tints = [COLOURS[name].case, COLOURS[name].plunger].map(lin);
    this.wake();
  }
  place(name, now) {
    this.state.place = name;
    const p = PLACES[name];
    this.furnish();
    this.home();
    if (now) Object.assign(this.state, { turn: p.turn, tilt: p.tilt, zoom: 1 });
    this.movePlug();
    this.relight(true);
    this.wake();
  }
  /** The eye comes to rest from a little farther off, once at the beginning. */
  arrive() { const s = this.state; (s.turn -= 0.3), (s.tilt -= 0.24), (s.zoom = 0.84); this.calm = 0.42; }
  home() { const p = PLACES[this.state.place]; Object.assign(this.state, { turnTo: p.turn, tiltTo: p.tilt, zoomTo: 1, spinning: 0 }); this.wake(); }
  night(on, now) { this.state.nightTo = on ? 1 : 0; if (now) this.state.night = this.state.nightTo; this.wake(); }
  /** A pointer is over the button. */
  near(on) { this.state.near = on; this.wake(); }
  press(on) { this.state.pressTo = on ? 1 : 0; this.wake(); }
  plugged(on, now) { this.state.plugTo = on ? 0 : 1; if (now) { this.state.plug = this.state.plugTo; this.movePlug(); this.relight(true); } this.wake(); }
  /** A flash may be shorter than the time between two pictures. It stays until one picture has shown it. */
  lamp(amps) {
    const to = Math.min(amps / 1e-3, 1.5);
    if (to < 0.05 && this.unseen) this.over = true;
    else (this.state.lampTo = to), (this.unseen = to >= 0.05), (this.over = false);
    this.wake();
  }
  hot(on) { this.state.heatTo = on ? 1 : 0; this.wake(); }
  breathe() { this.state.fogTo = 1; this.puff = 0.9; this.wake(); }
  tone(hertz) { this.state.tone = hertz; this.wake(); }

  resize() {
    const { canvas } = this, wide = canvas.clientWidth, high = canvas.clientHeight;
    if (!wide || !high) return;
    // No more dots than a phone can fill sixty times in a second.
    const scale = Math.min(devicePixelRatio || 1, 2, Math.sqrt(3.2e6 / (wide * high)));
    canvas.width = Math.round(wide * scale);
    canvas.height = Math.round(high * scale);
    // What stands around moves when the picture gets another shape.
    const { tall, above } = this.layout(), laid = tall ? `tall ${above}` : "wide";
    if (this.laid !== undefined && this.laid !== laid) this.place(this.state.place);
    this.laid = laid;
    this.wake();
  }

  // ---------------------------------------------------------------- the hand

  steer() {
    const { canvas, state } = this, fingers = new Map();
    let apart = 0;
    canvas.addEventListener("pointerdown", (e) => {
      canvas.setPointerCapture(e.pointerId);
      fingers.set(e.pointerId, [e.clientX, e.clientY]);
      state.spinning = 0;
      apart = 0;
      this.calm = null;
    });
    canvas.addEventListener("pointermove", (e) => {
      const was = fingers.get(e.pointerId);
      if (!was) return;
      fingers.set(e.pointerId, [e.clientX, e.clientY]);
      if (fingers.size === 2) {
        const [a, b] = [...fingers.values()], now = Math.hypot(a[0] - b[0], a[1] - b[1]);
        if (apart) this.nearer(now / apart);
        apart = now;
        return;
      }
      const [dx, dy] = [e.clientX - was[0], e.clientY - was[1]];
      state.turnTo -= dx * 0.0075;
      state.tiltTo += dy * 0.006;
      state.spinning = -dx * 0.0075;
      this.touched = true;
      this.wake();
    });
    const up = (e) => { fingers.delete(e.pointerId); apart = 0; this.wake(); };
    canvas.addEventListener("pointerup", up);
    canvas.addEventListener("pointercancel", up);
    canvas.addEventListener("wheel", (e) => { e.preventDefault(); this.nearer(Math.exp(-e.deltaY * 0.0015)); }, { passive: false });
    canvas.addEventListener("dblclick", () => this.home());
    canvas.addEventListener("keydown", (e) => {
      const by = { ArrowLeft: [0.15, 0], ArrowRight: [-0.15, 0], ArrowUp: [0, 0.12], ArrowDown: [0, -0.12] }[e.key];
      if (by) (state.turnTo += by[0]), (state.tiltTo += by[1]), e.preventDefault(), this.wake();
      if (e.key === "+" || e.key === "=") this.nearer(1.15);
      if (e.key === "-") this.nearer(1 / 1.15);
      if (e.key === "Home") this.home();
    });
  }
  nearer(by) { this.state.zoomTo = Math.min(Math.max(this.state.zoomTo * by, 0.55), 3.2); this.wake(); }

  // ------------------------------------------------------------- the picture

  step(time) {
    const dt = Math.min(Math.max(time - (this.time ?? time), 0), 0.1), s = this.state;
    this.time = time;
    if (this.lost || document.hidden) return;
    const before = JSON.stringify(s);
    // A finger presses with a spring under it.
    const to = s.pressTo || (s.near ? -RISE / TRAVEL : 0);
    for (let left = dt; left > 0; left -= 0.003) { const h = Math.min(left, 0.003); s.speed += ((to - s.press) * 5200 - s.speed * 95) * h; s.press += s.speed * h; }
    if (Math.abs(to - s.press) < 1e-3 && Math.abs(s.speed) < 0.05) (s.press = to), (s.speed = 0);
    if (s.place === "wall") (s.tiltTo = Math.min(Math.max(s.tiltTo, -1.0), 1.1)), (s.turnTo = Math.min(Math.max(s.turnTo, -1.2), 1.2));
    else s.tiltTo = Math.min(Math.max(s.tiltTo, 0.42), 1.5);
    if (Math.abs(s.spinning) > 1e-4) s.spinning *= Math.exp(-dt * 5);
    else s.spinning = 0;
    s.turn = ease(s.turn, s.turnTo, this.calm ?? 0.07, dt);
    s.tilt = ease(s.tilt, s.tiltTo, this.calm ?? 0.07, dt);
    s.zoom = ease(s.zoom, s.zoomTo, this.calm ?? 0.09, dt);
    if (s.turn === s.turnTo && s.zoom === s.zoomTo) this.calm = null;
    s.night = ease(s.night, s.nightTo, 0.28, dt);
    s.heat = ease(s.heat, s.heatTo, s.heatTo > s.heat ? 0.35 : 0.6, dt);
    s.lamp = ease(s.lamp, s.lampTo, s.lampTo > s.lamp ? 0.008 : 0.05, dt);
    if (this.unseen && s.lamp > 0.05) {
      this.unseen = false;
      if (this.over) s.lampTo = 0;
    }
    if (this.puff > 0) this.puff -= dt;
    else s.fogTo = 0;
    s.fog = ease(s.fog, s.fogTo, s.fogTo ? 0.4 : 2.4, dt);
    for (const k of ["turn", "tilt", "zoom", "night", "heat", "lamp", "fog"]) if (Math.abs(s[k] - (s[`${k}To`] ?? s[k])) < 2e-4) s[k] = s[`${k}To`] ?? s[k];
    if (s.plug !== s.plugTo) {
      s.plug += Math.sign(s.plugTo - s.plug) * Math.min(dt / 0.26, Math.abs(s.plugTo - s.plug));
      this.movePlug();
      if (s.plug === s.plugTo) this.relight(false);
    }
    const busy = this.todo.length > 0 && !this.patient;
    if (busy) {
      // As many looks as leave the page smooth.
      this.pace = Math.min(Math.max((this.pace ?? 8) * (dt > 0.03 ? 0.7 : 1.15), 6), 24);
      this.lights(Math.round(this.pace));
    }
    // The new light fades in as soon as most of it is there.
    if (this.working && this.working !== this.sums[this.shown] && this.todo.length < 120) this.turning = true;
    if (this.turning) {
      this.blend = Math.min(this.blend + dt / 0.2, 1);
      if (this.blend === 1) this.settle();
    }
    this.blow(dt);
    if (this.dirty || busy || this.turning || this.motes.length || this.rings.length || before !== JSON.stringify(s)) {
      this.dirty = false;
      this.draw();
    }
  }

  /** Air that one can see. */
  blow(dt) {
    const { heat, tone, place } = this.state;
    const born = (rate) => { if (this.still.matches) return false; this.due = (this.due ?? 0) + dt * rate; if (this.due >= 1) { this.due -= 1; return true; } return false; };
    if (heat > 0.25 && this.state.heatTo && born(26)) this.motes.push({ at: [-62, -14 + Math.random() * 40, 17 + Math.random() * 26], speed: [150 + Math.random() * 80, 6, 2], size: [30, 2.6], age: 0, life: 0.75, tint: [0.32, 0.12, 0.03, 0], form: 0, along: [1, 0.05, 0] });
    if (this.puff > 0 && born(16)) this.motes.push({ at: [(Math.random() - 0.5) * 16, -34 + Math.random() * 6, 46], speed: [(Math.random() - 0.5) * 26, 50, -34], size: [17, 15], age: 0, life: 1.1, tint: [0.09, 0.095, 0.1, 0.02], form: 1 });
    if (place === "fridge" && born(1.4)) this.motes.push({ at: [-70 + Math.random() * 120, 60 + Math.random() * 20, 12], speed: [5, -16, -0.5], size: [46, 26], age: 0, life: 5, tint: [0.055, 0.065, 0.07, 0.015], form: 1 });
    for (const m of this.motes) (m.age += dt), (m.at = V.add(m.at, m.speed, dt));
    this.motes = this.motes.filter((m) => m.age < m.life);
    if (tone && !this.still.matches && (this.beat = (this.beat ?? 0) - dt) <= 0) (this.beat = 0.07), this.rings.push({ age: 0 });
    for (const r of this.rings) r.age += dt;
    this.rings = this.rings.filter((r) => r.age < 0.5);
  }

  lens() {
    const { canvas, state, inset } = this, { turn, tilt, zoom, place } = state;
    const wide = canvas.clientWidth, high = canvas.clientHeight, { share } = this.layout();
    const far = high / (share * zoom * 2 * LENS);
    // On a wall `up` is up; on a desk it is away from who sits there.
    const wall = place === "wall";
    const back = wall ? [Math.sin(turn) * Math.cos(tilt), Math.sin(tilt), Math.cos(turn) * Math.cos(tilt)] : [Math.sin(turn) * Math.cos(tilt), -Math.cos(turn) * Math.cos(tilt), Math.sin(tilt)];
    const target = PLACES[place].look, eye = V.add(target, back, far);
    const side = wall ? [Math.cos(turn), 0, -Math.sin(turn)] : [Math.cos(turn), Math.sin(turn), 0], over = V.cross(back, side);
    const near = Math.max(far - 220, 20), end = far + 3000, m = new Float32Array(16);
    const [sx, sy] = [1 / (LENS * (wide / high)), 1 / LENS];
    const [ox, oy] = [(inset.left - inset.right) / wide, (inset.bottom - inset.top) / high];
    for (let k = 0; k < 3; k++) {
      m[4 * k] = side[k] * sx - back[k] * ox;
      m[4 * k + 1] = over[k] * sy - back[k] * oy;
      m[4 * k + 2] = (-back[k] * (end + near)) / (end - near);
      m[4 * k + 3] = -back[k];
    }
    // Clip coordinates: w is the distance along the look, x and y are moved by the insets.
    const w = V.dot(back, eye);
    m[12] = -V.dot(side, eye) * sx + w * ox;
    m[13] = -V.dot(over, eye) * sy + w * oy;
    m[14] = (w * (end + near)) / (end - near) - (2 * end * near) / (end - near);
    m[15] = w;
    return { m, eye, far, side, over, back };
  }

  /** Where a point of the scene is on the page, and how many pixels a millimetre has there. */
  project([x, y, z], { m }) {
    const c = [0, 1, 2, 3].map((i) => m[i] * x + m[4 + i] * y + m[8 + i] * z + m[12 + i]);
    return [((c[0] / c[3] + 1) / 2) * this.canvas.clientWidth, ((1 - c[1] / c[3]) / 2) * this.canvas.clientHeight, (this.canvas.clientHeight / 2 / LENS) / c[3]];
  }

  lightOf(at, eye) {
    const { gl, state } = this, p = PLACES[state.place], n = state.night, mix = (a, b) => a.map((v, i) => v * (1 - n) + b[i] * n);
    const key = V.unit(p.key[0]), side = V.unit(V.cross([0, 0, 1], key)), over = V.cross(key, side), zero = [0, 0, 0];
    gl.uniform3fv(at("eye"), eye);
    gl.uniform3fv(at("keyLight"), mix(p.day.key, p.dark.key ?? zero));
    gl.uniform3fv(at("domeLight"), mix(p.day.dome, p.dark.dome));
    gl.uniform3fv(at("lampLight"), mix(zero, p.dark.lamp));
    gl.uniform3fv(at("bounceLight"), mix(p.day.bounce, p.dark.bounce));
    gl.uniform3fv(at("keyAt"), key);
    gl.uniform3fv(at("keySide"), side);
    gl.uniform3fv(at("keyOver"), over);
    gl.uniform2fv(at("keySize"), [p.key[1], p.key[2]]);
    gl.uniform3fv(at("lampAt"), V.unit(p.night[0]));
    gl.uniform1f(at("lampSize"), p.night[1]);
    gl.uniform1f(at("night"), n);
    gl.uniform1i(at("mode"), MODES[state.place]);
    gl.uniform3fv(at("heat"), [0.55, 0.2, 0.05].map((v) => v * state.heat));
    const over_ = (s) => s.weight.map((w) => (w ? 1 / w : 0));
    const [was, now] = [this.sums[this.shown], this.sums[1 - this.shown]];
    gl.uniform4fv(at("wasOver"), this.adds ? over_(was) : [1.2, 1.2, 1, 0.4]);
    gl.uniform4fv(at("isOver"), this.adds ? over_(now) : [1, 1, 1, 1]);
    gl.uniform1f(at("blend"), this.blend);
    return [was, now];
  }

  drawFloor(m, eye, backdrop) {
    const { gl } = this, { p, at } = this.ground;
    gl.useProgram(p);
    const [was, now] = this.lightOf(at, eye);
    this.bind(0, was.floor.picture, at("before"));
    this.bind(1, now.floor.picture, at("after"));
    this.bind(2, this.wood, at("wood"));
    this.bind(3, this.grain, at("grain"));
    this.bind(5, this.leaves, at("leaves"));
    gl.uniformMatrix4fv(at("lens"), false, m);
    gl.uniform1f(at("far"), 1500);
    gl.uniform3fv(at("backdrop"), backdrop);
    gl.bindVertexArray(this.nobody);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
  }

  /** Device, plug and what stands around. `flip` is -1 for the mirror image of the device below the floor. */
  drawBodies(m, eye, far, flip) {
    const { gl, canvas, state } = this, { p, at } = this.body;
    gl.enable(gl.CULL_FACE);
    gl.cullFace(flip > 0 ? gl.BACK : gl.FRONT);
    gl.useProgram(p);
    const [was, now] = this.lightOf(at, [eye[0], eye[1], eye[2] * flip]);
    this.bind(0, was.corners.picture, at("before"));
    this.bind(1, now.corners.picture, at("after"));
    this.bind(2, this.dots, at("picture"));
    this.bind(3, this.halo, at("halo"));
    this.bind(4, this.grain, at("grain"));
    this.bind(5, this.leaves, at("leaves"));
    gl.uniform1f(at("flip"), flip);
    gl.uniform2fv(at("cup"), this.cupAt);
    gl.uniform1f(at("lit"), this.lit);
    gl.uniform1f(at("press"), state.press);
    gl.uniformMatrix4fv(at("lens"), false, m);
    const paint = new Float32Array(160), trait = new Float32Array(160);
    PAINTS.forEach(([hex, rough, metal = 0, grain = 0], i) => {
      const c = i === STUFF.case ? this.tints[0] : i === STUFF.plunger ? this.tints[1] : lin(hex);
      paint.set([...c, rough], 4 * i);
      trait.set([metal, grain, 0, 0], 4 * i);
    });
    gl.uniform4fv(at("paint"), paint);
    gl.uniform4fv(at("trait"), trait);
    gl.uniform1f(at("lamp"), state.lamp);
    gl.uniform1f(at("fog"), state.fog);
    gl.uniform1f(at("power"), 1.4);
    gl.uniform3fv(at("inkOf"), [0.62, 0.86, 1.0]);
    gl.uniform1f(at("near"), Math.min(Math.max((canvas.height / (far * 2 * LENS) - 3) / 12, 0), 1));
    gl.bindVertexArray(this.shape);
    const part = ({ from, count }, move = [0, 0, 0]) => { gl.uniform3fv(at("move"), move); gl.drawElements(gl.TRIANGLES, count, gl.UNSIGNED_INT, 4 * from); };
    part(this.parts.device);
    part(this.parts.plunger, [0, 0, -TRAVEL * state.press]);
    if (flip > 0) part(this.parts.things);
    part({ from: this.parts.plug.from, count: this.parts.plug.count + this.parts.cable.count });
    gl.disable(gl.CULL_FACE);
  }

  draw() {
    const { gl, canvas, state } = this, view = this.lens(), { m, eye, far } = view;
    const n = state.night, day = PLACES[state.place].day, dark = PLACES[state.place].dark;
    const backdrop = [0, 1, 2].map((i) => (day.key[i] * 0.3 + day.dome[i] * 0.5) * (1 - n) * [0.8, 0.77, 0.72][i] + (dark.lamp[i] * 0.02 + dark.dome[i] * 0.6) * n);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, canvas.width, canvas.height);
    // Below the glass of a fridge's shelf it is a little darker than on it.
    const under = [0.7, 0.77, 0.8].map((v, i) => v * (1 - n) + [0.05, 0.07, 0.1][i] * n);
    gl.clearColor(...under, 1);
    gl.enable(gl.DEPTH_TEST);
    gl.depthMask(true);
    gl.disable(gl.BLEND);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    if (state.place === "fridge") {
      // The shelf mirrors what stands on it: hardly from above, more from the side.
      this.drawBodies(m, eye, far, -1);
      gl.enable(gl.BLEND);
      gl.blendColor(0, 0, 0, 0.92 - 0.45 * (1 - Math.sin(state.tilt)) ** 1.5);
      gl.blendFunc(gl.CONSTANT_ALPHA, gl.ONE_MINUS_CONSTANT_ALPHA);
    }
    this.drawFloor(m, eye, backdrop);
    gl.disable(gl.BLEND);
    this.drawBodies(m, eye, far, 1);

    // Air and light without a body.
    gl.useProgram(this.air.p);
    const { at } = this.air;
    gl.uniformMatrix4fv(at("lens"), false, m);
    gl.bindVertexArray(this.nobody);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.depthMask(false);
    const sprite = (p, side, over, tint, form, turn = 0) => {
      gl.uniform3fv(at("at"), p);
      gl.uniform3fv(at("side"), side);
      gl.uniform3fv(at("over"), over);
      gl.uniform4fv(at("tint"), tint);
      gl.uniform1i(at("form"), form);
      gl.uniform1f(at("turn"), turn);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    };
    const scaled = (v, s) => v.map((x) => x * s);
    // What glows lies over everything: the lid it comes from must not cut it off.
    gl.disable(gl.DEPTH_TEST);
    if (state.lamp > 0.01) for (const [r, a] of [[2.6, 0.5], [11, 0.1 + 0.16 * n]]) sprite(V.add(LAMP, view.back, 1.5), scaled(view.side, r), scaled(view.over, r), [0.1, 1, 0.3, 0].map((v) => v * a * state.lamp), 0);
    if (this.lit && n > 0.02) sprite(V.add([0, 6.7, 15.2], view.back, 4), scaled(view.side, 30), scaled(view.over, 21), [0.62, 0.86, 1, 0].map((v) => v * 0.075 * n * this.lit), 0);
    gl.enable(gl.DEPTH_TEST);
    for (const o of this.motes) {
      const fade = Math.sin((Math.PI * o.age) / o.life);
      sprite(o.at, scaled(o.along ?? view.side, o.size[0]), scaled(view.over, o.size[1]), o.tint.map((v) => v * fade), o.form, o.at[0] * 0.02 + o.life);
    }
    for (const r of this.rings) {
      const grow = 3 + r.age * 60, a = 0.55 * (1 - r.age / 0.5);
      sprite(V.add(HORN, [0, 0, 1], 0.6), [grow, 0, 0], [0, grow, 0], n > 0.5 ? [a * 0.6, a * 0.65, a * 0.7, 0] : [0, 0, 0, a * 0.6], 2, Math.min(1.5 / grow, 0.19));
    }
    gl.depthMask(true);
    gl.disable(gl.BLEND);

    const out = state.plug;
    this.moved({ button: this.project(BUTTON, view), plug: this.project([0, SOCKET[1] - 11 - out * PULLED, SOCKET[2] - out * 4], view), horn: this.project(HORN, view),
      switch: state.place === "wall" ? this.project([this.switchAt[0], this.switchAt[1], 9], view) : null });
  }
}
