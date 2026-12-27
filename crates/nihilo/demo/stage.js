// The device on a table, in three dimensions: WebGL2 without a library. Millimetres; the table is z = 0.
//
// The light is worked out here, in the first second and whenever something has moved: the graphics card looks at the
// scene from some hundred directions, one after the other, and adds up for each place of a grid around the device, and for
// each spot of the table, how much of the window, of the room and of the lamp it sees. That gives the soft shadows. While
// somebody turns the device nothing of that has to be done again, so a phone keeps up. A grid does not mind how the
// triangles of a body are cut, and so it does for any device.

/** Half the angle of view: a long lens, as for pictures of things that are small. */
const LENS = Math.tan((9.5 * Math.PI) / 180);
const SHADE = 1024, FLOOR = 512;
/** Looks for each kind of light: window, room, night lamp, what the table throws back. */
const LOOKS = [110, 130, 36, 40];
/** Places of the grid along its longest side, and at most along the others. */
const PLACES = 88, HIGHEST = 48;
/** Of the lights of the device at most so many shine on what is around them. */
const GLOWS = 8;
const TRAVEL = 0.7;
const OPEN_SECONDS = 0.7;
/** Where the light comes from. `key`: middle of the window as seen from the device, its half width and height as tangents;
 *  `lamp`: the same of the lamp by night. Colours are what a white sheet throws back. */
const SUN = { key: [[-0.78, 0.5, 0.66], 0.42, 0.52], lamp: [[-0.62, 0.6, 0.6], 0.17],
  day: { key: [1.62, 1.5, 1.32], dome: [0.42, 0.47, 0.54], lamp: [0, 0, 0], bounce: [0.34, 0.24, 0.15] },
  dark: { key: [0, 0, 0], dome: [0.03, 0.042, 0.075], lamp: [0.34, 0.2, 0.095], bounce: [0.03, 0.02, 0.014] } };

/** Colour, roughness, metal of what stands around, by the numbers in shapes.js. */
const THINGS = { [STUFF.plug]: ["#e8e6e1", 0.5], [STUFF.cable]: ["#e4e2dd", 0.55], [STUFF.metal]: ["#c9ccd0", 0.25, 1], [STUFF.china]: ["#f3f1ec", 0.12], [STUFF.tea]: ["#7a3208", 0.05],
  [STUFF.paint]: ["#e0a526", 0.28], [STUFF.wood]: ["#d9b283", 0.7], [STUFF.lead]: ["#2c2c30", 0.35], [STUFF.tin]: ["#c9b27a", 0.3, 1], [STUFF.rubber]: ["#c9807a", 0.75] };

const HEAD = `#version 300 es
precision highp float;
precision highp int;
precision highp sampler3D;
precision highp sampler2DShadow;
// A direction of no length looks up: what is not a number makes black dots, or worse.
vec3 unit(vec3 v) { float l = dot(v, v); return l > 1e-12 ? v * inversesqrt(l) : vec3(0., 0., 1.); }
`;
/** The whole surface of a target. */
const SHEET = `${HEAD}
void main() { gl_Position = vec4(vec2(gl_VertexID == 1 ? 3. : -1., gl_VertexID == 2 ? 3. : -1.), 0., 1.); }`;

const SHADE_VERTEX = `${HEAD}
layout(location = 0) in vec3 place;
uniform mat4 sun;
uniform vec3 move;
void main() { gl_Position = sun * vec4(place + move, 1.); }`;
const NOTHING = `${HEAD}
void main() {}`;

/** Between -1 and 1, another pair for each spot and each look; those of one spot fill the square evenly (the R2 sequence). */
const SHAKE = `
vec2 shake(vec2 p, float turn) {
  vec3 q = fract(vec3(p.xyx) * vec3(.1031, .1030, .0973));
  q += dot(q, q.yzx + 33.33);
  return fract(fract((q.xx + q.yz) * q.zy) + turn * vec2(.7548777, .5698403)) * 2. - 1.;
}`;
/** What one look at the scene adds to the grid, two layers at a time: of the room, from where it comes; of the others, how
 *  much. */
const LOOK = `${HEAD}
uniform sampler2DShadow shade;
uniform mat4 sun;
uniform vec3 toward, low, cell;
uniform vec4 kind;
uniform float layer, turn;
layout(location = 0) out vec4 dome0;
layout(location = 1) out vec4 rest0;
layout(location = 2) out vec4 dome1;
layout(location = 3) out vec4 rest1;
${SHAKE}
float open(vec3 p) {
  // Somewhere in its cell, every time elsewhere: no steps are seen.
  p.xy += shake(gl_FragCoord.xy + layer * 7., turn) * cell.xy * .5;
  vec3 q = (sun * vec4(p, 1.)).xyz * .5 + .5;
  float seen = any(greaterThan(abs(q.xy - .5), vec2(.499))) ? 1. : texture(shade, vec3(q.xy, q.z - .0004));
  if (toward.z < 0.) seen *= smoothstep(0., 1., p.z / cell.z);
  return seen;
}
void main() {
  vec3 p = low + vec3(gl_FragCoord.xy, layer + .5) * cell;
  float a = open(p), b = open(p + vec3(0., 0., cell.z));
  dome0 = kind.g * a * vec4(1., toward);
  dome1 = kind.g * b * vec4(1., toward);
  rest0 = vec4(kind.rba, 0.) * a;
  rest1 = vec4(kind.rba, 0.) * b;
}`;
/** The same for the table: it is flat, and its picture finer. */
const LOOK_FLOOR = `${HEAD}
uniform sampler2DShadow shade;
uniform mat4 sun;
uniform vec3 toward;
uniform vec4 kind;
uniform float turn, fine, wide;
uniform vec2 around;
out vec4 result;
${SHAKE}
void main() {
  vec2 u = gl_FragCoord.xy / ${FLOOR}. * 2. - 1.;
  vec3 p = vec3(fine * tan(u * atan(wide / fine)), 0.);
  // The farther from the device, the higher is what throws the shadows, and the softer they are.
  vec2 beyond = max(abs(p.xy) - around, 0.);
  p.xy += shake(gl_FragCoord.xy, turn) * min(fine * .008 + .06 * length(beyond), fine * .09);
  vec3 q = (sun * vec4(p + vec3(0., 0., fine * .004), 1.)).xyz * .5 + .5;
  float open = any(greaterThan(abs(q.xy - .5), vec2(.499))) ? 1. : texture(shade, vec3(q.xy, q.z - .0004));
  result = kind * toward.z * open;
}`;

/** What the device itself shines on things: its lamps and displays. */
const GLOW = `
uniform vec4 glow[${GLOWS}]; // place, reach
uniform vec3 hue[${GLOWS}];
vec3 glowing(vec3 p, vec3 n) {
  vec3 all = vec3(0.);
  for (int i = 0; i < ${GLOWS}; i++) {
    if (glow[i].w <= 0.) continue;
    vec3 to = glow[i].xyz - p;
    float far = dot(to, to) / (glow[i].w * glow[i].w);
    all += hue[i] * (max(dot(n, to) / sqrt(dot(to, to) + .01), 0.) + .12) / (1. + 3. * far + 2. * far * far);
  }
  return all;
}`;

const ROOM = `
uniform vec3 eye;
uniform vec3 keyLight, domeLight, lampLight, bounceLight;
uniform vec3 keyAt, keySide, keyOver, lampAt;
uniform vec2 keySize;
uniform float lampSize, night;
uniform float size;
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
  float f = clamp(1. + dot(p.xy, normalize(keyAt.xy)) * .0022 / size, .25, 1.7);
   vec2 q = p.xy - keyAt.xy / keyAt.z * p.z;
  return f * mix(.42, 1.1, texture(leaves, q / (400. * size) + .5).r);
}
float fallLamp(vec3 p) { vec2 d = p.xy - lampAt.xy * 120. * size; float f = 1. / (1. + dot(d, d) / (15000. * size * size)); return f * f * 2.6; }

/** The room as a surface of this roughness mirrors it in direction d. */
vec3 room(vec3 d, float rough, float open) {
  float soft = .015 + rough * rough * 1.1;
  float up = d.z;
  vec3 c = (domeLight * 1.15 + .02 * keyLight) * mix(.35, 1.25, smoothstep(-.3 - soft, .9 + soft, up + .35 * dot(d, keyAt)));
  c = mix(bounceLight * 1.1, c, smoothstep(-soft - .05, soft + .05, up));
  float face = dot(d, keyAt);
  if (face > .05) {
    vec2 q = vec2(dot(d, keySide), dot(d, keyOver)) / face;
    vec2 edge = 1. - smoothstep(keySize - soft, keySize + soft, abs(q));
    float pane = edge.x * edge.y;
    // The bars of the window, which only a glossy thing shows.
    float bars = smoothstep(.0, .03 + soft, abs(q.x) - .012) * smoothstep(.0, .03 + soft, abs(q.y - keySize.y * .3) - .012);
    pane *= mix(bars, 1., clamp(soft * 5., 0., 1.));
    float spread = keySize.x * keySize.y / ((keySize.x + soft * .8) * (keySize.y + soft * .8));
    c += keyLight * 2.3 * pane * spread * open;
  }
  float near = acos(clamp(dot(d, lampAt), -1., 1.));
  float disc = 1. - smoothstep(max(lampSize - soft, 0.), lampSize + soft, near);
  c += lampLight * 9. * disc * (lampSize * lampSize) / ((lampSize + soft) * (lampSize + soft)) * open;
  return c;
}
`;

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

const FLOOR_VERTEX = `${HEAD}
uniform mat4 lens;
uniform float end;
out vec3 spot;
void main() {
  vec2 c = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2. - 1.;
  spot = vec3(c * end, 0.);
  gl_Position = lens * vec4(spot, 1.);
}`;
const FLOOR_FRAGMENT = `${HEAD}
in vec3 spot;
uniform sampler2D table, wood, grain;
uniform vec4 floorOver;
uniform float far, fine, wide;
uniform vec3 backdrop;
out vec4 result;
${ROOM}
${GLOW}
/** The table of light, a little out of focus: that takes the rest of its grain away. */
vec4 smoothed(vec2 u) {
  const float s = 1.1 / ${FLOOR}.;
  return texture(table, u) * .28 + (texture(table, u + vec2(s, s * .4)) + texture(table, u + vec2(-s * .4, s)) + texture(table, u - vec2(s, s * .4)) + texture(table, u - vec2(-s * .4, s))) * .18;
}
void main() {
  vec2 u = atan(spot.xy / fine) / atan(wide / fine) * .5 + .5;
  vec4 seen = smoothed(u) * floorOver;
  float edge = max(abs(u.x - .5), abs(u.y - .5));
  seen = mix(seen, vec4(keyAt.z, .5, lampAt.z, 0.), smoothstep(.46, .5, edge));
  vec3 toEye = unit(eye - spot);
  vec4 w = texture(wood, spot.xy / vec2(480., 240.));
  vec3 base = pow(w.rgb, vec3(2.2));
  vec3 n = normalize(vec3((texture(grain, spot.xy / vec2(60., 9.)).xy - .5) * .05, 1.));
  float key = max(dot(n, keyAt), 0.) / keyAt.z;
  vec3 light = keyLight * seen.r * key * fallKey(spot) + domeLight * seen.g * 2. + lampLight * seen.b * fallLamp(spot) * 2.2;
  light += glowing(spot, n);
  vec3 c = base * light;
  float glance = 1. - clamp(dot(n, toEye), 0., 1.);
  float f = .04 + .96 * pow(glance, 5.) * (1. - w.a);
  c += room(reflect(-toEye, n), w.a, seen.r / max(keyAt.z, .1)) * f * mix(.25, 1., min(seen.g * 2., 1.));
  c = mix(c, backdrop, smoothstep(far * .35, far, length(spot.xy - eye.xy * .15)));
  result = vec4(toned(c), 1.);
}`;

const BODY_VERTEX = `${HEAD}
layout(location = 0) in vec3 place;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec4 paint;
layout(location = 3) in uvec4 what;
layout(location = 4) in vec4 other; // of a strip that closes a gap: its other end, and the side of this corner; else 0
uniform mat4 lens;
uniform vec3 move;
uniform vec2 dots; // half the width and height of the picture
uniform float pressed[16];
// Centroid: a dot that a wall covers only in part must not be given a height beyond the wall.
centroid out vec3 spot, still, facing;
centroid out vec4 colour;
flat out int flags, part;
void main() {
  still = place;
  spot = place + move;
  // What moves under a finger, by the number of its button.
  vec3 down = vec3(0., 0., what.y > 0u ? pressed[int(what.y) - 1] * ${TRAVEL} : 0.);
  spot -= down;
  facing = normal;
  colour = paint;
  flags = int(what.x);
  part = int(what.z) + 256 * int(what.w);
  gl_Position = lens * vec4(spot, 1.);
  if (other.w != 0.) {
    vec4 end = lens * vec4(other.xyz + move - down, 1.);
    vec2 way = (end.xy / end.w - gl_Position.xy / gl_Position.w) * dots;
    way = dot(way, way) > 1e-8 ? normalize(way) : vec2(1., 0.);
    gl_Position.xy += (vec2(-way.y, way.x) * other.w * .75 - way * .5) / dots * gl_Position.w;
  }
}`;
const BODY_FRAGMENT = `${HEAD}
centroid in vec3 spot, still, facing;
centroid in vec4 colour;
flat in int flags, part;
uniform sampler3D dome, rest;
uniform vec3 low, span;
uniform float cell, near, here, domeOver;
uniform vec3 restOver;
uniform sampler2D topSide, bottomSide, grain, shine;
uniform vec4 board; // width, height, margin of the pictures, radius of the corners
uniform vec3 origin, metal;
uniform vec4 tint;
uniform mat4 lens;
uniform float back; // mm
uniform vec4 torch; // over an open device where no other light has been worked out: how bright, and how far
out vec4 result;
${ROOM}
${GLOW}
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
  vec3 n = unit(facing), toEye = unit(eye - spot);
  // Triangles without an area, which close gaps, face where a neighbour does. At the outline that may be the wall behind.
  if (dot(n, toEye) < -.1) discard;
  // How far away it is, from where it is: for a wall that is seen from its edge the card itself does not know that well, and such
  // walls would shine through the lid as specks.
  vec4 seat = lens * vec4(spot - toEye * back, 1.);
  gl_FragDepth = seat.z / seat.w * .5 + .5;
  vec3 base = pow(colour.rgb, vec3(2.2));
  float rough = colour.a, shiny = float(flags & 1);
  int kind = flags >> 2;
  if (kind == 1) {
    vec2 p = still.xy - origin.xy;
    if (abs(facing.z) > .5) base = painted(p, facing.z > 0.);
    shiny = 1. - smoothstep(.05, .14, distance(base, metal));
    rough = mix(.42, .34, shiny);
  } else if (kind == 2) {
    if (tint.a > 0. && shiny < .5) base = tint.rgb;
    // The fine grain of plastic, which one sees from near only.
    vec3 a = abs(n);
    vec2 g = (texture(grain, (a.z > .6 ? still.xy : a.x > a.y ? still.yz : still.xz) / 9.).xy - .5) * .34 * near;
    vec3 t = a.z > .6 ? vec3(1., 0., 0.) : vec3(0., 0., 1.), b = unit(cross(n, t));
    n = unit(n + cross(b, n) * g.x + b * g.y);
  }
  // From the grid, a little above the surface: the places inside of a body are dark.
  vec3 u = (spot + n * cell * 1.15 - low) / span;
  float beyond = max(max(abs(u.x - .5), abs(u.y - .5)), u.z - .5);
  float out_ = smoothstep(.47, .5, beyond);
  vec4 d = mix(texture(dome, u) * domeOver, vec4(1., 0., 0., .5), out_);
  vec3 s = mix(texture(rest, u).rgb * restOver, vec3(1., 1., .8), out_);
  // Half a sphere of light by its first two terms, 1 for whoever lies open below it.
  float sky = max(.5 * d.x + dot(n, d.yzw), 0.);
  float key = min(s.r * 1.08, 1.) * max(dot(n, keyAt), 0.), night_ = s.g * max(dot(n, lampAt), 0.);
  vec3 light = keyLight * key * fallKey(spot) + domeLight * sky + lampLight * night_ * fallLamp(spot) * 2.2 + bounceLight * s.b * (.5 - .5 * n.z);
  light += glowing(spot, n);
  light += torch.rgb * (.25 + .75 * max(dot(n, toEye), 0.)) * exp(-dot(spot.xy, spot.xy) / (torch.w * torch.w));
  vec3 f0 = mix(vec3(.04), base, shiny);
  float glance = 1. - clamp(dot(n, toEye), 0., 1.);
  vec3 f = f0 + (max(vec3(1. - rough), f0) - f0) * pow(glance, 5.);
  float open = smoothstep(.05, .8, d.x);
  vec3 c = base * (1. - shiny) * light + room(reflect(-toEye, n), rough, clamp(max(s.r, s.g * night), 0., 1.)) * f * open;
  if ((flags & 2) != 0) { vec4 own = texelFetch(shine, ivec2(max(part - 3, 0), 0), 0); c = mix(c, own.rgb * .5, .5 * min(own.a, 1.)) + own.rgb * own.a * (1.6 + 2. * base); }
  result = vec4(toned(c), 1.);
}`;

/** What a display shows: dots with the dark lines between them that a real one has, as far as one can see them. */
const SCREEN_VERTEX = `${HEAD}
uniform mat4 lens;
uniform vec3 corner, along, across;
out vec2 uv;
void main() {
  uv = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  gl_Position = lens * vec4(corner + along * uv.x + across * uv.y, 1.);
}`;
const SCREEN_FRAGMENT = `${HEAD}
in vec2 uv;
uniform sampler2D picture;
uniform vec2 dots;
uniform float power;
uniform bool paper;
out vec4 result;
void main() {
  vec2 at = vec2(uv.x, 1. - uv.y), p = at * dots, wide = fwidth(p);
  vec3 c = texture(picture, at).rgb;
  vec2 to = abs(fract(p) - .5), low = .48 - wide * .75, gap = smoothstep(low, max(.45 + wide * .25, low + .02), to);
  float seen = 1. - smoothstep(.18, .4, max(wide.x, wide.y));
  if (!paper) c *= 1. - .75 * seen * max(gap.x, gap.y);
  result = vec4(pow(c, vec3(.9)) * power, paper ? 1. : 0.);
}`;

/** Light and air without a body: the shine of a lamp, rings of sound. */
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
void main() {
  float r = length(u), s = 0.;
  if (form == 0) s = pow(max(1. - r, 0.), 2.2);
  else s = 1. - smoothstep(0., turn, abs(r - .8)); // a ring, as thick as turn says
  result = tint * s;
}`;


// ---------------------------------------------------------------------------

/** One of many numbers that fill the space between 0 and 1 evenly. */
function halton(i, base) {
  let [f, r] = [1, 0];
  for (i++; i > 0; i = Math.floor(i / base)) (f /= base), (r += f * (i % base));
  return r;
}
/** Corners of printed bodies closer together than this, in mm, become one. */
const WELD = 0.03;
/** Lower triangles than this are left out. */
const SPLINTER = 0.03;

/** Takes the splinters out of a body that is made of cuts and sums. A graphics card cannot say how far away a splinter is: it
 *  shines through what lies before it. Triangles that go lie in one point afterwards, and nothing of them is drawn. Returns
 *  the sides, as pairs of corners, that no other triangle shares: between them one would see through the body here and there,
 *  which strips() closes. */
function weld(floats, { first, count }) {
  const step = BYTES / 4, at = (v) => [floats[v * step], floats[v * step + 1], floats[v * step + 2]], key = (p) => p.map((c) => Math.round(c * 500)).join();
  const to = new Map(), place = new Map(), find = (k) => { while (to.has(k)) k = to.get(k); return k; };
  const names = Array.from({ length: count }, (_, i) => { const p = at(first + i), k = key(p); if (!place.has(k)) place.set(k, p); return k; });
  for (let t = 0; t < count; t += 3) for (let i = 0; i < 3; i++) {
    const [a, b] = [find(names[t + i]), find(names[t + ((i + 1) % 3)])];
    if (a !== b && Math.hypot(...V.add(place.get(a), place.get(b), -1)) < WELD) to.set(b, a);
  }
  for (let t = 0; t < count; t += 3) {
    let p = [0, 1, 2].map((i) => place.get(find(names[t + i])));
    const long = Math.max(...[0, 1, 2].map((i) => Math.hypot(...V.add(p[i], p[(i + 1) % 3], -1))));
    if (Math.hypot(...V.cross(V.add(p[1], p[0], -1), V.add(p[2], p[0], -1))) < SPLINTER * long) p = [p[0], p[0], p[0]];
    p.forEach((c, i) => floats.set(c, (first + t + i) * step));
  }
  const sides = new Map();
  for (let t = 0; t < count; t += 3) {
    const k = [0, 1, 2].map((i) => key(at(first + t + i)));
    if (k[0] !== k[1]) for (let i = 0; i < 3; i++) sides.set(`${k[i]}|${k[(i + 1) % 3]}`, [first + t + i, first + t + ((i + 1) % 3)]);
  }
  return [...sides].filter(([k]) => { const [a, b] = k.split("|"); return !sides.has(`${b}|${a}`); }).flatMap(([, pair]) => pair);
}
/** So far behind the faces beside it lies what closes a gap between them, mm. */
const BEHIND = 0.3;
/** Two triangles along each of these sides, whose corners the graphics card moves apart: one dot and a half on the screen, for a strip
 *  of fixed width would be too narrow from afar and stand out from near. After each corner stand the other end and its side. Not lines:
 *  under Direct3D 11, on which browsers draw on Windows, lines of this program came out as large black triangles. */
function strips(floats, pairs) {
  const own = BYTES / 4, step = own + 4, out = new Float32Array(3 * pairs.length * step);
  // Copied as whole numbers: bytes that happen to be no number have to stay what they are.
  const [from, to] = [new Uint32Array(floats.buffer), new Uint32Array(out.buffer)];
  let at = 0;
  for (let i = 0; i < pairs.length; i += 2) {
    const [a, b] = [pairs[i], pairs[i + 1]];
    // The way to the other end turns round at the second one, and so does the side.
    for (const [one, other, side] of [[a, b, 1], [a, b, -1], [b, a, -1], [a, b, -1], [b, a, 1], [b, a, -1]]) {
      to.set(from.subarray(one * own, (one + 1) * own), at);
      out.set([...floats.subarray(other * own, other * own + 3), side], at + own);
      at += step;
    }
  }
  return out;
}
/** Higher steps than this, in mm, are seen as steps. */
const STEP = 0.25;
/** A slanted edge comes out of a printer, and out of the source, as steps of a layer each. They are lower than a pixel is wide,
 *  and shine as a dotted line. Both sides of such a step get the direction of the slope, and the steps stay where they are. */
function slope(floats, bytes, { first, count }) {
  const step = BYTES / 4, at = (v) => [0, 1, 2].map((k) => floats[v * step + k]), level = (z) => Math.round(z * 500), key = (p) => p.map(level).join();
  const normals = new Int8Array(bytes.buffer, bytes.byteOffset), facing = (v) => [0, 1, 2].map((k) => normals[v * BYTES + 12 + k] / 127);
  const face = (v, n) => V.unit(n).forEach((c, k) => (normals[v * BYTES + 12 + k] = Math.round(c * 127)));
  // Where the walls of steps face, and between which heights they stand.
  const risers = [], ways = new Map(), ends = { 1: new Set(), [-1]: new Set() };
  for (let t = first; t < first + count; t += 3) {
    const p = [0, 1, 2].map((i) => at(t + i)), z = p.map((c) => c[2]), low = Math.min(...z), high = Math.max(...z);
    if (high - low < 0.01 || high - low > STEP || Math.abs(facing(t)[2]) > 0.1) continue;
    risers.push([t, low, high]), ends[1].add(level(low)), ends[-1].add(level(high));
    p.forEach((c, i) => ways.set(key(c), V.add(ways.get(key(c)) ?? [0, 0, 0], facing(t + i))));
  }
  if (!risers.length) return;
  const slanted = new Map();
  for (let t = first; t < first + count; t += 3) {
    const up = Math.sign(facing(t)[2]), z = level(floats[t * step + 2]);
    if (Math.abs(facing(t)[2]) < 0.9 || !ends[up].has(z)) continue;
    // The outer corners of the lowest step lie on a high wall: they get what the others have.
    const p = [0, 1, 2].map((i) => at(t + i)), long = Math.max(...[0, 1, 2].map((i) => Math.hypot(...V.add(p[i], p[(i + 1) % 3], -1))));
    if (Math.hypot(...V.cross(V.add(p[1], p[0], -1), V.add(p[2], p[0], -1))) > 1.5 * STEP * long) continue;
    const sides = p.map((c) => ways.get(key(c))), all = sides.reduce((sum, w) => V.add(sum, w ?? [0, 0, 0]), [0, 0, 0]);
    if (Math.hypot(...all) < 1e-6) continue;
    sides.forEach((w, i) => face(t + i, V.add(V.unit(w && Math.hypot(...w) > 1e-6 ? w : all), [0, 0, up])));
    slanted.set(z, up);
  }
  for (const [t, low, high] of risers) {
    const up = slanted.get(level(low)) === 1 ? 1 : slanted.get(level(high)) === -1 ? -1 : 0;
    if (up) for (let i = 0; i < 3; i++) face(t + i, V.add(facing(t + i), [0, 0, up]));
  }
}
const ease = (now, to, seconds, dt) => (Math.abs(to - now) < 2e-4 ? to : to + (now - to) * Math.exp(-dt / seconds));
const lin = (hex) => channels(hex).map(linear);

class Stage {
  /** `setup`, `model`: see src/demo.rs. `moved(project)` is called after each picture, for what lies over it. */
  constructor(canvas, setup, model, moved) {
    Object.assign(this, { canvas, setup, model, moved, inset: { left: 0, right: 0, top: 0, bottom: 0 } });
    const gl = (this.gl = canvas.getContext("webgl2", { antialias: true, alpha: false, powerPreference: "high-performance" }));
    if (!gl) throw new Error("no WebGL2");
    // Whoever has neither gets light without shadows.
    this.adds = !!(gl.getExtension("EXT_color_buffer_float") || gl.getExtension("EXT_color_buffer_half_float"));
    const sharp = gl.getExtension("EXT_texture_filter_anisotropic");
    this.sharpen = () => sharp && gl.texParameterf(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, Math.min(8, gl.getParameter(sharp.MAX_TEXTURE_MAX_ANISOTROPY_EXT)));
    this.programs = Object.fromEntries(Object.entries({ shade: [SHADE_VERTEX, NOTHING], look: [SHEET, LOOK], floorLook: [SHEET, LOOK_FLOOR], ground: [FLOOR_VERTEX, FLOOR_FRAGMENT],
      body: [BODY_VERTEX, BODY_FRAGMENT], screen: [SCREEN_VERTEX, SCREEN_FRAGMENT], air: [AIR_VERTEX, AIR_FRAGMENT] }).map(([name, texts]) => [name, this.program(...texts)]));
    this.nobody = gl.createVertexArray();
    this.takeDevice();
    this.furnish();
    this.makeTextures();
    this.makeTargets();
    const turn = this.turnHome;
    this.state = { night: 0, nightTo: 0, lid: 1, lidTo: 1, turn: turn - 0.3, turnTo: turn, tilt: 0.75, tiltTo: 1.05, zoom: 0.84, zoomTo: 1, spinning: 0, stale: 0 };
    this.calm = 0.42;
    this.pressed = new Float32Array(16);
    this.pressedTo = new Float32Array(16);
    this.lamps = setup.lamps.map(() => ({ level: 0, to: 0, hue: [1, 1, 1], unseen: false }));
    this.rings = [];
    this.still = matchMedia("(prefers-reduced-motion: reduce)");
    if (this.still.matches) Object.assign(this.state, { turn, tilt: 1.05, zoom: 1 });
    this.relight(true);
    this.steer();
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
    return { p, at: once((name) => gl.getUniformLocation(p, name)) };
  }

  // ------------------------------------------------------------------ bodies

  /** The device, moved so that its middle stands over the origin and its lowest point on the table. */
  takeDevice() {
    const { model, setup } = this, made = build(model), { floats, bytes, bodies, groups } = made;
    const low = [0, 1, 2].map((k) => Math.min(...bodies.map((b) => b.low[k]))), high = [0, 1, 2].map((k) => Math.max(...bodies.map((b) => b.high[k])));
    const shift = [-(low[0] + high[0]) / 2, -(low[1] + high[1]) / 2, -low[2]];
    for (let i = 0; i < floats.length; i += BYTES / 4) for (let k = 0; k < 3; k++) floats[i + k] += shift[k];
    const seams = groups.map(() => []);
    for (const b of bodies) if (PRINTED.has(b.kind)) { slope(floats, bytes, b); for (const v of weld(floats, b)) seams[b.group].push(v); }
    this.shift = shift;
    this.half = [(high[0] - low[0]) / 2, (high[1] - low[1]) / 2];
    this.tall = high[2] - low[2];
    this.size = Math.max(...this.half, this.tall / 2);
    // A case that is an assembly of the source stands around the board: it goes away as a lid does.
    const board = bodies.find((b) => b.kind === "board");
    this.cased = groups[1].count > 0 || (groups[4].count > 0 && groups[4].high[2] > board.high[2] + 1);
    this.lidTop = groups[1].count ? groups[1].high[2] + shift[2] : 0;
    this.items = new Map(model.items.filter((i) => i.part !== undefined).map((i) => [i.part, i]));
    // Fingers: what goes down under each, a plunger or the button itself.
    this.keys = setup.knobs.filter((k) => k.how === "press" && k.place).slice(0, 16);
    this.keyTop = [];
    this.keys.forEach((k, i) => {
      const p = this.scene(k.place.part, k.place.at), inside = (b) => [0, 1].every((c) => b.low[c] + shift[c] < p[c] && b.high[c] + shift[c] > p[c]);
      const plunger = bodies.find((b) => b.kind === "plunger" && inside(b));
      const body = plunger ?? bodies.find((b) => b.part === k.place.part);
      const reach = Math.max(...k.place.size) / 2 + 0.3, from = p[2] - 0.35 * Math.min(p[2], 2);
      this.keyTop[i] = plunger ? plunger.high[2] + shift[2] : p[2];
      for (let v = body?.first ?? 0, end = v + (body?.count ?? 0); v < end; v++) {
        const at = (v * BYTES) / 4;
        if (plunger || (floats[at + 2] > from && Math.hypot(floats[at] - p[0], floats[at + 1] - p[1]) < reach)) bytes[v * BYTES + 21] = i + 1;
      }
    });
    // Plugs, each at its socket.
    this.plugs = setup.knobs.filter((k) => k.how === "plug" && k.place).map((knob) => ({ knob, at: this.scene(knob.place.part, knob.place.at), out: this.turned(knob.place.part, knob.place.out), size: knob.place.size, is: 1, to: 1 }));
    // A display is read from below its picture.
    const read = setup.screens[0] && this.items.get(setup.screens[0].part);
    this.turnHome = (read ? Math.atan2(read.x[1], read.x[0]) : 0) - 0.24;
    this.groups = groups;
    this.device = this.bodyOf(floats);
    this.strips = seams.map((s) => (s.length ? this.bodyOf(strips(floats, s), BYTES + 16) : null));
    this.shine = new Float32Array(4 * Math.max(setup.parts.length, 1));
  }
  /** From the frame of a part to the scene. */
  scene(part, [px, py, pz]) {
    const { at: o, x, y, up } = this.items.get(part);
    return [o[0] + x[0] * px + y[0] * py + this.shift[0], o[1] + x[1] * px + y[1] * py + this.shift[1], o[2] + up * pz + this.shift[2]];
  }
  turned(part, [px, py]) {
    const { x, y } = this.items.get(part);
    return V.unit([x[0] * px + y[0] * py, x[1] * px + y[1] * py, 0]);
  }

  /** Corners as build() of view/bodies.js writes them, on the graphics card. */
  bodyOf(data, step = BYTES) {
    const { gl } = this, shape = gl.createVertexArray(), buffer = gl.createBuffer();
    gl.bindVertexArray(shape);
    gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    for (const at of [0, 1, 2, 3]) gl.enableVertexAttribArray(at);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, step, 0);
    gl.vertexAttribPointer(1, 3, gl.BYTE, true, step, 12);
    gl.vertexAttribPointer(2, 4, gl.UNSIGNED_BYTE, true, step, 16);
    gl.vertexAttribIPointer(3, 4, gl.UNSIGNED_BYTE, step, 20);
    if (step > BYTES) gl.enableVertexAttribArray(4), gl.vertexAttribPointer(4, 4, gl.FLOAT, false, step, BYTES);
    gl.bindVertexArray(null);
    return { shape, buffer, count: data.byteLength / step };
  }
  /** The same from a shape of shapes.js. */
  thing(shape) {
    shape.outward();
    const floats = new Float32Array((shape.index.length * BYTES) / 4), bytes = new Uint8Array(floats.buffer);
    shape.index.forEach((c, v) => {
      const [hex, rough, metal = 0] = THINGS[shape.stuffs[c]];
      floats.set(shape.places.slice(3 * c, 3 * c + 3), (v * BYTES) / 4);
      for (let k = 0; k < 3; k++) bytes[v * BYTES + 12 + k] = Math.round(shape.normals[3 * c + k] * 127) & 255;
      bytes.set([...channels(hex).map((u) => u * 255), rough * 255, metal], v * BYTES + 16);
    });
    return floats;
  }

  /** What stands around: a cup of 66 mm and a pencil, for one to see how large the device is, where no plug is in the way. */
  furnish() {
    const { half, size } = this, things = new Shape(), taken = (d) => this.plugs.some((p) => V.dot(p.out, d) > 0.5);
    if (size < 130) {
      const right = !taken([1, 0, 0]) || taken([-1, 0, 0]), s = right ? 1 : -1;
      this.cupAt = [s * (half[0] + 48), half[1] * 0.4 + 34];
      things.add(cup().put(0.3, [...this.cupAt, 0]));
      if (!taken([-s, 0, 0])) things.add(pencil().put(Math.PI / 2 + s * 0.16, [-s * (half[0] + 26), -half[1] - 40, 0]));
    }
    this.things = things.index.length ? this.bodyOf(this.thing(things)) : null;
    this.wires = this.plugs.map(() => null);
    this.plugs.forEach((_, i) => this.movePlug(i));
  }

  /** Puts a plug with its cable where it is now. Sockets for USB take that of the drawing, others one of their own size. */
  movePlug(i) {
    const { gl, size } = this, p = this.plugs[i], away = 1 - p.is, z = p.at[2];
    if (this.wires[i]) gl.deleteVertexArray(this.wires[i].shape), gl.deleteBuffer(this.wires[i].buffer);
    // Made towards -y, then turned to where the socket faces.
    const [wide, high] = [p.size[0] / 12.5, p.size[1] / 7], grow = Math.min(Math.max(Math.min(wide, high), 0.6), 2.2);
    const s = new Shape().add(plug()), back = 21.4 * grow, out = away * (back + 4), drop = Math.max(away - 0.35, 0) * Math.max(z - 3.2 * grow, 0) * 1.5, low = z - Math.min(drop, Math.max(z - 3.2 * grow, 0));
    for (let k = 0; k < s.places.length; k++) s.places[k] *= grow;
    s.put(0, [0, -out, low]);
    const y = -out - back + 0.8, far = Math.max(4 * size, 200), floor = 1.8;
    s.add(cable([[0, y, low], [0.2, y - 7, low - 0.3], [1.5, y - 18, Math.max(low * 0.55, floor)], [9, y - 34, floor], [34, y - 52, floor], [80, y - 58, floor], [140, y - 74, floor], [far + 90, y - 130 - far / 3, floor]]));
    s.put(Math.atan2(p.out[1], p.out[0]) + Math.PI / 2, [p.at[0], p.at[1], 0]);
    p.middle = [p.at[0] + p.out[0] * (out + back / 2), p.at[1] + p.out[1] * (out + back / 2), low];
    p.long = back;
    this.wires[i] = this.bodyOf(this.thing(s));
  }

  // ------------------------------------------------------------------- light

  texture(inside, format, type, width, height, data, filter, wrap) {
    const { gl } = this, t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, inside, width, height, 0, format, type, data);
    this.filter(gl.TEXTURE_2D, filter, wrap);
    return t;
  }
  filter(target, filter, wrap = this.gl.CLAMP_TO_EDGE) {
    const { gl } = this;
    gl.texParameteri(target, gl.TEXTURE_MIN_FILTER, filter);
    gl.texParameteri(target, gl.TEXTURE_MAG_FILTER, filter === gl.LINEAR_MIPMAP_LINEAR ? gl.LINEAR : filter);
    for (const side of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T, ...(target === gl.TEXTURE_3D ? [gl.TEXTURE_WRAP_R] : [])]) gl.texParameteri(target, side, wrap);
  }

  /** The grid around the device, and two sets of sums: the one that is shown, and the one that is being worked out. */
  makeTargets() {
    const { gl, half, tall } = this, cell = (2 * Math.max(...half, tall / 2)) / PLACES;
    this.cell = [cell, cell, Math.max(cell, tall / (HIGHEST - 8))];
    const count = [Math.ceil((2 * half[0]) / cell) + 8, Math.ceil((2 * half[1]) / cell) + 8, 2 * Math.ceil((tall / this.cell[2] + 5) / 2)];
    this.low = [(-count[0] / 2) * cell, (-count[1] / 2) * cell, -this.cell[2]];
    this.count = count;
    this.span = count.map((n, k) => n * this.cell[k]);
    this.reach = Math.hypot(...half, tall) + 60 + this.size;
    this.fine = 1.05 * this.size + 12;
    this.wide = 6.5 * this.fine;
    const half16 = (n) => [gl.RGBA16F, ...n, 0, gl.RGBA, gl.HALF_FLOAT, null];
    this.sums = [0, 1].map(() => {
      const grids = [0, 1].map(() => {
        const t = gl.createTexture();
        gl.bindTexture(gl.TEXTURE_3D, t);
        if (this.adds) gl.texImage3D(gl.TEXTURE_3D, 0, ...half16(count));
        // Open to all sides: 1 for the room, half of it from above, and the others whole.
        else gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGBA8, 1, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([255, 0, 0, 128]));
        this.filter(gl.TEXTURE_3D, gl.LINEAR);
        return t;
      });
      const table = this.adds ? this.texture(gl.RGBA16F, gl.RGBA, gl.HALF_FLOAT, FLOOR, FLOOR, null, gl.LINEAR) : this.texture(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, 1, 1, new Uint8Array([150, 118, 150, 0]), gl.LINEAR);
      const frame = (attach) => { const f = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, f); attach(); return f; };
      const four = [0, 1, 2, 3].map((k) => gl.COLOR_ATTACHMENT0 + k);
      const layers = !this.adds ? [] : Array.from({ length: count[2] / 2 }, (_, l) => frame(() => {
        four.forEach((to, k) => gl.framebufferTextureLayer(gl.FRAMEBUFFER, to, grids[k % 2], 0, 2 * l + (k >> 1)));
        gl.drawBuffers(four);
      }));
      const floor = this.adds && frame(() => gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, table, 0));
      return { grids, table, layers, floor, weight: [0, 0, 0, 0] };
    });
    this.shown = 0;
    this.todo = [];
    const depth = this.texture(gl.DEPTH_COMPONENT24, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT, SHADE, SHADE, null, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL);
    const frame = gl.createFramebuffer();
    gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, depth, 0);
    gl.drawBuffers([gl.NONE]);
    gl.readBuffer(gl.NONE);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    this.shadow = { depth, frame };
  }

  /** All looks at the scene that its light takes, the kinds mixed so that the first ones already tell most. */
  plan() {
    const all = [], toKey = V.unit(SUN.key[0]);
    const window = ([at, w, h = w], i) => {
      const n = V.unit(at), side = V.unit(V.cross([0, 0, 1], n)), over = V.cross(n, side);
      return V.unit(V.add(V.add(n, side, w * (2 * halton(i, 2) - 1)), over, h * (2 * halton(i, 3) - 1)));
    };
    const around = (z, i) => { const a = 2 * Math.PI * halton(i, 3), r = Math.sqrt(1 - z * z); return [r * Math.cos(a), r * Math.sin(a), z]; };
    const kinds = [
      (i) => [window(SUN.key, i), 1],
      (i) => { const d = around(1 - halton(i, 2) * 0.97, i); return [d, 0.75 + 0.45 * V.dot(d, toKey)]; }, // more from the side of the window
      (i) => [window(SUN.lamp, i), 1],
      (i) => [around(-0.05 - 0.95 * halton(i, 2), i), 1],
    ];
    LOOKS.forEach((count, kind) => { for (let i = 0; i < count; i++) { const [toward, weight] = kinds[kind](i); all.push({ kind, toward, weight, number: i, turn: (i + 0.5 + kind * 0.13) / count }); } });
    return all.sort((a, b) => a.turn - b.turn);
  }

  /** The light has to be worked out again. `now`: it is shown from its first looks on and gets better under the eyes; else the
   *  old one stays until the new one is there. */
  relight(now) {
    if (!this.adds) return;
    const { gl } = this;
    this.working = this.sums[now ? this.shown : 1 - this.shown];
    this.working.weight = [0, 0, 0, 0];
    gl.clearColor(0, 0, 0, 0);
    for (const f of [...this.working.layers, this.working.floor]) gl.bindFramebuffer(gl.FRAMEBUFFER, f), gl.clear(gl.COLOR_BUFFER_BIT);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    this.todo = this.plan();
    if (now) this.lights(48);
  }

  /** All that is drawn, or, where everything comes to rest, what throws shadows: a fast card has worked out the light before the lid
   *  is down, and a lid in the air would leave its shadow on itself. */
  each(draw, rest) {
    const { groups, state } = this, lid = rest ? state.lidTo : state.lid, up = [0, 0, (1 - lid) * (this.tall + 0.5 * this.size)];
    groups.forEach((g, i) => { if (g.count && ((i !== 1 && i !== 4) || lid > 0.02)) draw(this.device.shape, g.first, g.count, i === 1 ? up : [0, 0, 0], i === 1 || i === 4 ? smooth(lid) : 1, this.strips[i]); });
    for (const t of [this.things, ...this.wires]) if (t) draw(t.shape, 0, t.count, [0, 0, 0], 1);
  }

  /** So many looks at the scene, one after the other. */
  lights(count) {
    const { gl, working, reach, programs } = this, middle = [0, 0, this.tall / 2];
    gl.disable(gl.BLEND);
    for (const { kind, toward, weight, number } of this.todo.splice(0, count)) {
      const side = V.unit(V.cross(Math.abs(toward[2]) > 0.95 ? [0, 1, 0] : [0, 0, 1], toward)), over = V.cross(toward, side), sun = new Float32Array(16);
      [side, over, V.add([0, 0, 0], toward, -1)].forEach((axis, i) => { for (let k = 0; k < 3; k++) sun[4 * k + i] = axis[k] / reach; sun[12 + i] = -V.dot(axis, middle) / reach; });
      sun[15] = 1;
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.shadow.frame);
      gl.viewport(0, 0, SHADE, SHADE);
      gl.enable(gl.DEPTH_TEST);
      gl.depthMask(true);
      gl.clear(gl.DEPTH_BUFFER_BIT);
      gl.useProgram(programs.shade.p);
      gl.uniformMatrix4fv(programs.shade.at("sun"), false, sun);
      gl.enable(gl.POLYGON_OFFSET_FILL);
      gl.polygonOffset(1.5, 2);
      this.each((shape, first, n, move) => {
        gl.uniform3fv(programs.shade.at("move"), move);
        gl.bindVertexArray(shape);
        gl.drawArrays(gl.TRIANGLES, first, n);
      }, true);
      gl.disable(gl.POLYGON_OFFSET_FILL);
      gl.disable(gl.DEPTH_TEST);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE);
      gl.bindVertexArray(this.nobody);
      const say = ({ p, at }) => {
        gl.useProgram(p);
        this.bind(0, gl.TEXTURE_2D, this.shadow.depth, at("shade"));
        gl.uniformMatrix4fv(at("sun"), false, sun);
        gl.uniform3fv(at("toward"), toward);
        gl.uniform4fv(at("kind"), [0, 1, 2, 3].map((k) => (k === kind ? weight : 0)));
        gl.uniform1f(at("turn"), number);
        return at;
      };
      let at = say(programs.look);
      gl.uniform3fv(at("low"), this.low);
      gl.uniform3fv(at("cell"), this.cell);
      gl.viewport(0, 0, this.count[0], this.count[1]);
      working.layers.forEach((frame, l) => { gl.bindFramebuffer(gl.FRAMEBUFFER, frame); gl.uniform1f(at("layer"), 2 * l); gl.drawArrays(gl.TRIANGLES, 0, 3); });
      if (kind !== 3) {
        at = say(programs.floorLook);
        gl.uniform1f(at("fine"), this.fine);
        gl.uniform1f(at("wide"), this.wide);
        gl.uniform2fv(at("around"), this.half);
        gl.bindFramebuffer(gl.FRAMEBUFFER, working.floor);
        gl.viewport(0, 0, FLOOR, FLOOR);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      }
      gl.disable(gl.BLEND);
      working.weight[kind] += weight;
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    // As soon as most of the new light is there it is shown, and gets better under the eyes.
    if (this.todo.length < 200 && working !== this.sums[this.shown]) (this.shown = 1 - this.shown), this.wake();
  }

  bind(unit, target, texture, at) {
    const { gl } = this;
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(target, texture);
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
    const mipped = (t) => { gl.bindTexture(gl.TEXTURE_2D, t); gl.generateMipmap(gl.TEXTURE_2D); this.sharpen(); return t; };
    this.grain = mipped(this.texture(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, size, size, slopes, gl.LINEAR_MIPMAP_LINEAR, gl.REPEAT));
    this.wood = this.texture(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, 2048, 1024, null, gl.LINEAR_MIPMAP_LINEAR, gl.MIRRORED_REPEAT);
    this.paintOnce(this.wood, 2048, 1024, WOOD);
    mipped(this.wood);
    this.leaves = this.texture(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, 512, 512, null, gl.LINEAR);
    this.paintOnce(this.leaves, 512, 512, LEAVES);
    this.light = this.texture(gl.RGBA32F, gl.RGBA, gl.FLOAT, this.setup.parts.length, 1, this.shine, gl.NEAREST);
    // Both sides of the board, in the colour of its mask until they are there.
    this.sides = ["top", "bottom"].map((side) => {
      const t = this.texture(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, 1, 1, new Uint8Array([20, 70, 45, 255]), gl.LINEAR);
      const image = new Image();
      image.onload = () => {
        gl.bindTexture(gl.TEXTURE_2D, t);
        // Linear light, as everything else that is mixed here.
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.SRGB8_ALPHA8, gl.RGBA, gl.UNSIGNED_BYTE, image);
        this.filter(gl.TEXTURE_2D, gl.LINEAR_MIPMAP_LINEAR);
        mipped(t);
        this.wake();
      };
      image.src = this.model.board[side];
      return t;
    });
    this.screens = this.setup.screens.map((s) => ({ ...s, dots: null, texture: this.texture(gl.RGBA8, gl.RGBA, gl.UNSIGNED_BYTE, 1, 1, new Uint8Array(4), gl.LINEAR), mean: [0, 0, 0], paper: /e-?pa(per|d)/i.test(this.setup.parts[s.part].join(" ")) }));
  }

  /** What a part shows now. */
  picture({ part, wide, high, colours, pixels }) {
    const { gl } = this, s = this.screens.find((s) => s.part === part), at = (i, k) => pixels[colours === 3 ? 3 * i + k : i];
    if (!s) return this.lamp(this.setup.lamps.findIndex((l) => l.part === part), null, [0, 1, 2].map((k) => at(0, k) / 255));
    const data = new Uint8Array(4 * wide * high), sum = [0, 0, 0];
    // A display of one colour is taken for one of those that shine white, a little blue.
    const own = colours === 3 || s.paper ? [1, 1, 1] : [0.72, 0.9, 1], more = colours === 3 || s.paper ? 1 : 1.9;
    for (let i = 0; i < wide * high; i++) {
      for (let k = 0; k < 3; k++) { const v = Math.min(at(i, k) * more, 255) * own[k]; data[4 * i + k] = v; sum[k] += v; }
      data[4 * i + 3] = 255;
    }
    s.mean = sum.map((v) => (s.paper ? 0 : linear(v / 255 / (wide * high))));
    if (s.dots?.[0] !== wide || s.dots?.[1] !== high) {
      // As large as fits into its window with the same margin on all sides, as `glass` in src/view/shapes.rs says.
      const [w, h] = s.size, ratio = wide / high, margin = (ratio * h - w) / (2 * (ratio - 1));
      const lit = margin >= 0 && margin < 0.15 * Math.min(w, h) ? [w - 2 * margin, h - 2 * margin] : [Math.min(w, h * ratio), Math.min(h, w / ratio)];
      Object.assign(s, { dots: [wide, high], corner: this.scene(part, [s.at[0] - lit[0] / 2, s.at[1] - lit[1] / 2, s.at[2] + 0.04]), middle: this.scene(part, [s.at[0], s.at[1], s.at[2] + 2]) });
      const { x, y } = this.items.get(part);
      Object.assign(s, { along: [x[0] * lit[0], x[1] * lit[0], 0], across: [y[0] * lit[1], y[1] * lit[1], 0], lit: Math.max(...lit) });
    }
    gl.bindTexture(gl.TEXTURE_2D, s.texture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, wide, high, 0, gl.RGBA, gl.UNSIGNED_BYTE, data);
    this.filter(gl.TEXTURE_2D, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.generateMipmap(gl.TEXTURE_2D);
    this.sharpen();
    this.wake();
  }

  // ------------------------------------------------------- what the page says

  wake() { this.dirty = true; }
  /** Pixels per millimetre at zoom 1, so that the device fills its share of what no control covers. */
  share() {
    const { inset, canvas, half, turnHome: t } = this, wide = canvas.clientWidth, high = Math.max(canvas.clientHeight, 1);
    const [c, s] = [Math.abs(Math.cos(t)), Math.abs(Math.sin(t))], w = 2 * (half[0] * c + half[1] * s), h = 2 * (half[0] * s + half[1] * c);
    return Math.min(((wide - inset.left - inset.right) * 0.72) / w, ((high - inset.top - inset.bottom) * 0.62) / (h * 0.9 + this.tall * 0.5));
  }
  home() { Object.assign(this.state, { turnTo: this.turnHome, tiltTo: 1.05, zoomTo: 1, spinning: 0 }); this.wake(); }
  night(on, now) { this.state.nightTo = on ? 1 : 0; if (now) this.state.night = this.state.nightTo; this.wake(); }
  lid(on) { this.state.lidTo = on ? 1 : 0; this.wake(); }
  press(key, on) { this.pressedTo[key] = on ? 1 : 0; this.wake(); }
  plugged(i, on, now) { const p = this.plugs[i]; p.to = on ? 1 : 0; if (now && p.is !== p.to) (p.is = p.to), this.movePlug(i), this.relight(true); this.wake(); }
  /** How bright a lamp looks: `amps` through it, or a colour that it says itself. A flash may be shorter than the time between
   *  two pictures: it stays until one picture has shown it. */
  lamp(i, amps, colour) {
    const l = this.lamps[i];
    if (!l) return;
    const top = colour ? Math.max(...colour) : 0;
    // Eyes see a tenth of the light as a third of it. 5 mA is what most of them get here.
    const to = colour ? Math.sqrt(top) * 1.2 : Math.min((amps / 5e-3) ** 0.4, 1.5) * (amps > 2e-6);
    if (to < 0.05 && l.unseen) l.over = true;
    else Object.assign(l, { to, unseen: to >= 0.05, over: false });
    if (colour) { if (top > 0) l.hue = colour.map((v) => linear(v / top)); } else l.hue = lin(this.setup.lamps[i].colour);
    this.wake();
  }
  tone(sounder, hertz) { this.sounding = hertz ? sounder : null; this.wake(); }
  /** Colour of what is printed, or null for that of the source. */
  colour(hex) { this.tint = hex ? [...lin(hex), 1] : [0, 0, 0, 0]; this.wake(); }

  resize() {
    const { canvas } = this, wide = canvas.clientWidth, high = canvas.clientHeight;
    if (!wide || !high) return;
    // No more dots than a phone can fill sixty times in a second.
    const scale = Math.min(devicePixelRatio || 1, 2, Math.sqrt(3.2e6 / (wide * high)));
    canvas.width = Math.round(wide * scale);
    canvas.height = Math.round(high * scale);
    this.wake();
  }

  // ---------------------------------------------------------------- the hand

  steer() {
    const { canvas, state } = this, fingers = new Map();
    let apart = 0;
    canvas.addEventListener("pointerdown", (e) => {
      canvas.setPointerCapture(e.pointerId);
      fingers.set(e.pointerId, [e.clientX, e.clientY]);
      state.spinning = apart = 0;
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
  nearer(by) { this.state.zoomTo = clamp(this.state.zoomTo * by, 0.4, 5); this.wake(); }

  // ------------------------------------------------------------- the picture

  step(time) {
    const dt = clamp(time - (this.time ?? time), 0, 0.1), s = this.state;
    this.time = time;
    if (this.lost || document.hidden) return;
    let moves = false;
    const go = (o, key, to, seconds) => { const v = ease(o[key], to, seconds, dt); if (v !== o[key]) (o[key] = v), (moves = true); };
    s.tiltTo = clamp(s.tiltTo, 0.16, 1.5);
    go(s, "turn", s.turnTo, this.calm ?? 0.07);
    go(s, "tilt", s.tiltTo, this.calm ?? 0.07);
    go(s, "zoom", s.zoomTo, this.calm ?? 0.09);
    go(s, "night", s.nightTo, 0.28);
    go(s, "stale", this.adds && this.working !== this.sums[this.shown] ? 1 : 0, 0.2);
    if (s.turn === s.turnTo && s.zoom === s.zoomTo) this.calm = null;
    this.pressedTo.forEach((to, i) => go(this.pressed, i, to, 0.022));
    for (const l of this.lamps) {
      go(l, "level", l.to, l.to > l.level ? 0.008 : 0.05);
      if (l.unseen && l.level > 0.05) { l.unseen = false; if (l.over) l.to = 0; }
    }
    if (s.lid !== s.lidTo) {
      const was = s.lid;
      s.lid = clamp(s.lid + Math.sign(s.lidTo - s.lid) * (dt / OPEN_SECONDS), 0, 1);
      moves = true;
      if (was < 0.5 !== s.lid < 0.5) this.relight(false);
    }
    this.plugs.forEach((p, i) => {
      if (p.is === p.to) return;
      p.is += Math.sign(p.to - p.is) * Math.min(dt / 0.26, Math.abs(p.to - p.is));
      this.movePlug(i);
      moves = true;
      if (p.is === p.to) this.relight(false);
    });
    const busy = this.todo.length > 0;
    if (busy) {
      // As many looks as leave the page smooth.
      this.pace = clamp((this.pace ?? 8) * (dt > 0.03 ? 0.7 : 1.15), 2, 24);
      this.lights(Math.round(this.pace));
    }
    if (this.sounding != null && !this.still.matches && (this.beat = (this.beat ?? 0) - dt) <= 0) (this.beat = 0.09), this.rings.push({ age: 0, of: this.sounding });
    for (const r of this.rings) r.age += dt;
    this.rings = this.rings.filter((r) => r.age < 0.5);
    if (this.dirty || moves || busy || this.rings.length) (this.dirty = false), this.draw();
  }

  lens() {
    const { canvas, state, inset } = this, { turn, tilt, zoom } = state, wide = canvas.clientWidth, high = canvas.clientHeight;
    const far = high / (this.share() * zoom * 2 * LENS);
    const back = [Math.sin(turn) * Math.cos(tilt), -Math.cos(turn) * Math.cos(tilt), Math.sin(tilt)], eye = V.add([0, 0, this.tall / 2], back, far);
    const side = [Math.cos(turn), Math.sin(turn), 0], over = V.cross(back, side);
    const near = Math.max(far - 4 * this.size - 160, far * 0.03), end = far + 6000, m = new Float32Array(16);
    const [sx, sy] = [1 / (LENS * (wide / high)), 1 / LENS], [ox, oy] = [(inset.left - inset.right) / wide, (inset.bottom - inset.top) / high];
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
    return [((c[0] / c[3] + 1) / 2) * this.canvas.clientWidth, ((1 - c[1] / c[3]) / 2) * this.canvas.clientHeight, this.canvas.clientHeight / 2 / LENS / c[3]];
  }

  lightOf(at, eye) {
    const { gl } = this, n = this.state.night, light = (k) => SUN.day[k].map((v, i) => mix(v, SUN.dark[k][i], n));
    const key = V.unit(SUN.key[0]), side = V.unit(V.cross([0, 0, 1], key));
    gl.uniform3fv(at("eye"), eye);
    for (const k of ["key", "dome", "lamp", "bounce"]) gl.uniform3fv(at(`${k}Light`), light(k));
    gl.uniform3fv(at("keyAt"), key);
    gl.uniform3fv(at("keySide"), side);
    gl.uniform3fv(at("keyOver"), V.cross(key, side));
    gl.uniform2fv(at("keySize"), [SUN.key[1], SUN.key[2]]);
    gl.uniform3fv(at("lampAt"), V.unit(SUN.lamp[0]));
    gl.uniform1f(at("lampSize"), SUN.lamp[1]);
    gl.uniform1f(at("night"), n);
    gl.uniform1f(at("size"), Math.max(this.size / 30, 1));
    gl.uniform4fv(at("glow[0]"), this.glow.place);
    gl.uniform3fv(at("hue[0]"), this.glow.hue);
    this.bind(5, gl.TEXTURE_2D, this.leaves, at("leaves"));
    this.bind(4, gl.TEXTURE_2D, this.grain, at("grain"));
  }

  /** Over the lid where there is a hole for it, else at the lamp itself. */
  lampAt(i) { const l = this.setup.lamps[i], p = this.scene(l.part, l.at); return this.lidTop > p[2] && this.state.lid > 0.5 ? [p[0], p[1], this.lidTop] : p; }

  /** The brightest of what shines. */
  glows() {
    const night = this.state.night, all = [];
    this.lamps.forEach((l, i) => { if (l.level > 0.01) all.push({ at: V.add(this.lampAt(i), [0, 0, 1], 1.2), reach: 5 + this.setup.lamps[i].size, hue: l.hue.map((v) => v * l.level * (0.55 + 0.5 * night)) }); });
    for (const s of this.screens) if (s.dots && Math.max(...s.mean) > 0) all.push({ at: s.middle, reach: s.lit * 0.6, hue: s.mean.map((v) => v * (1.2 + 2 * night)) });
    all.sort((a, b) => Math.max(...b.hue) * b.reach - Math.max(...a.hue) * a.reach);
    this.glow = { place: new Float32Array(4 * GLOWS), hue: new Float32Array(3 * GLOWS) };
    all.slice(0, GLOWS).forEach((g, i) => { this.glow.place.set([...g.at, g.reach], 4 * i); this.glow.hue.set(g.hue, 3 * i); });
    this.shine.fill(0);
    this.lamps.forEach((l, i) => { const at = 4 * this.setup.lamps[i].part; for (let k = 0; k < 3; k++) this.shine[at + k] += l.hue[k] * l.level; this.shine[at + 3] = Math.max(this.shine[at + 3], Math.min(l.level * 1.4, 1)); });
  }

  draw() {
    const { gl, canvas, state, programs } = this, view = this.lens(), { m, eye, far } = view, n = state.night, sums = this.sums[this.shown];
    const over = sums.weight.map((w) => (this.adds ? (w ? 1 / w : 0) : 1));
    const backdrop = [0, 1, 2].map((i) => mix((SUN.day.key[i] * 0.3 + SUN.day.dome[i] * 0.5) * [0.8, 0.77, 0.72][i], SUN.dark.lamp[i] * 0.02 + SUN.dark.dome[i] * 0.6, n));
    this.glows();
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(...backdrop, 1);
    gl.enable(gl.DEPTH_TEST);
    gl.depthMask(true);
    gl.disable(gl.BLEND);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);

    let { p, at } = programs.ground;
    gl.useProgram(p);
    this.lightOf(at, eye);
    this.bind(0, gl.TEXTURE_2D, sums.table, at("table"));
    this.bind(2, gl.TEXTURE_2D, this.wood, at("wood"));
    gl.uniform4fv(at("floorOver"), over);
    gl.uniformMatrix4fv(at("lens"), false, m);
    const end = Math.max(1800, 24 * this.size);
    gl.uniform1f(at("end"), end);
    gl.uniform1f(at("far"), end * 0.83);
    gl.uniform1f(at("fine"), this.fine);
    gl.uniform1f(at("wide"), this.wide);
    gl.uniform3fv(at("backdrop"), backdrop);
    gl.bindVertexArray(this.nobody);
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);

    ({ p, at } = programs.body);
    gl.useProgram(p);
    this.lightOf(at, eye);
    this.bind(0, gl.TEXTURE_3D, sums.grids[0], at("dome"));
    this.bind(1, gl.TEXTURE_3D, sums.grids[1], at("rest"));
    this.bind(2, gl.TEXTURE_2D, this.sides[0], at("topSide"));
    this.bind(3, gl.TEXTURE_2D, this.sides[1], at("bottomSide"));
    this.bind(6, gl.TEXTURE_2D, this.light, at("shine"));
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, this.setup.parts.length, 1, gl.RGBA, gl.FLOAT, this.shine);
    gl.uniform1f(at("domeOver"), over[1]);
    gl.uniform3fv(at("restOver"), [over[0], over[2], over[3]]);
    gl.uniform3fv(at("low"), this.low);
    gl.uniform3fv(at("span"), this.span);
    gl.uniform1f(at("cell"), this.cell[0]);
    gl.uniform1f(at("near"), clamp((canvas.height / (far * 2 * LENS) - 3) / 12, 0, 1));
    gl.uniform1fv(at("pressed[0]"), this.pressed);
    gl.uniform2f(at("dots"), canvas.width / 2, canvas.height / 2);
    gl.vertexAttrib4f(4, 0, 0, 0, 0);
    const b = this.model.board;
    gl.uniform4fv(at("board"), [b.width, b.height, b.margin, b.corner]);
    gl.uniform3fv(at("origin"), this.shift);
    gl.uniform3fv(at("metal"), b.metal.map((v) => linear(v / 255)));
    gl.uniform4fv(at("tint"), this.tint ?? [0, 0, 0, 0]);
    // Somebody who opens it by night brings a little light along. By day that is what one sees by until a slow card has worked out
    // how the room shines into the open device.
    const open = this.cased ? mix(state.stale * 2.4, 1, n) * (1 - state.lid) : 0;
    gl.uniform4fv(at("torch"), [0.3 * open, 0.29 * open, 0.26 * open, 1.6 * this.size]);
    gl.uniformMatrix4fv(at("lens"), false, m);
    gl.depthFunc(gl.LEQUAL);
    this.each((shape, first, count, move, here, strip) => {
      gl.uniform3fv(at("move"), move);
      gl.uniform1f(at("here"), here);
      gl.bindVertexArray(shape);
      gl.drawArrays(gl.TRIANGLES, first, count);
      if (!strip) return;
      // Behind what is there, so that it shows in the gap alone and not as a dotted line on the face beside it.
      gl.uniform1f(at("back"), BEHIND);
      gl.bindVertexArray(strip.shape);
      gl.drawArrays(gl.TRIANGLES, 0, strip.count);
      gl.uniform1f(at("back"), 0);
    });

    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.depthMask(false);
    gl.bindVertexArray(this.nobody);
    ({ p, at } = programs.screen);
    gl.useProgram(p);
    gl.uniformMatrix4fv(at("lens"), false, m);
    for (const s of this.screens) {
      if (!s.dots) continue;
      gl.uniform3fv(at("corner"), s.corner);
      gl.uniform3fv(at("along"), s.along);
      gl.uniform3fv(at("across"), s.across);
      gl.uniform2fv(at("dots"), s.dots);
      gl.uniform1f(at("power"), s.paper ? mix(0.95, 0.3, n) : 1);
      gl.uniform1i(at("paper"), s.paper);
      this.bind(0, gl.TEXTURE_2D, s.texture, at("picture"));
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }

    // What glows lies over everything: the lid it comes from must not cut it off.
    ({ p, at } = programs.air);
    gl.useProgram(p);
    gl.uniformMatrix4fv(at("lens"), false, m);
    gl.disable(gl.DEPTH_TEST);
    const sprite = (p, side, over, tint, form, turn = 0) => {
      gl.uniform3fv(at("at"), p);
      gl.uniform3fv(at("side"), side);
      gl.uniform3fv(at("over"), over);
      gl.uniform4fv(at("tint"), tint);
      gl.uniform1i(at("form"), form);
      gl.uniform1f(at("turn"), turn);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }, scaled = (v, s) => v.map((x) => x * s);
    this.lamps.forEach((l, i) => {
      if (l.level < 0.01) return;
      const size = this.setup.lamps[i].size;
      for (const [r, a] of [[0.7 + size, 0.5], [6 + 2.6 * size, 0.1 + 0.16 * n]]) sprite(V.add(this.lampAt(i), view.back, 1), scaled(view.side, r), scaled(view.over, r), [...l.hue.map((v) => v * a * l.level), 0], 0);
    });
    gl.enable(gl.DEPTH_TEST);
    for (const r of this.rings) {
      const s = this.setup.sounders[r.of], from = this.scene(s.part, s.at), top = [from[0], from[1], Math.max(from[2], state.lid > 0.5 ? this.lidTop : 0) + 0.6], grow = 3 + r.age * 60, a = 0.5 * (1 - r.age / 0.5);
      sprite(top, [grow, 0, 0], [0, grow, 0], n > 0.5 ? [a * 0.6, a * 0.65, a * 0.7, 0] : [0, 0, 0, a * 0.6], 2, Math.min(1.5 / grow, 0.19));
    }
    gl.depthMask(true);
    gl.disable(gl.BLEND);
    this.moved({ keys: this.keys.map((k, i) => { const p = this.scene(k.place.part, k.place.at); return this.project([p[0], p[1], this.keyTop[i]], view); }), plugs: this.plugs.map((p) => [...this.project(p.middle, view), p.long]) });
  }
}
