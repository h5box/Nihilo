// One engine for everything that is shown: a device with its board in its case, or a machine of many bodies that move. Millimetres,
// z up. A frame is drawn only when something has changed; while nothing does, the picture is drawn again and laid over itself, until
// its edges are smooth. The light is the same in both: what comes to rest gets finer, and neither brighter nor darker.

import { BYTES, build, channels, faced, linear, mix, smooth, v3 } from "./bodies.js";
import { filmMath, filmSolid } from "./solids.js";
import { ink, isDark, still } from "./kit/style.js";
import { clamp } from "./kit/numbers.js";
import { once } from "./kit/pack.js";

/** Lights that throw a shadow each: the lamp, and directions from which the bright room shines. They stand still. Whoever looks from below has
 *  the same once more from below, and on the way there the one gives way to the other. */
const ROOM = 6, LIGHTS = 1 + ROOM;
/** How far the eye is below the horizon when that begins and when it is over, radians. */
const UNDER = [0.02, 0.45];
/** How large the pictures of their shadows are drawn, as a share of the room for them: those of the room are only seen blurred. */
const FINE = [1, 0.5];
/** Milliseconds in which a picture gives way to a finer one, or the light to that from the other side. */
const FADE_MS = 200;
/** Milliseconds after which something that got another colour is made as smooth as all else, and how much what was there counts then, in pictures. */
const SETTLED_MS = 250, SETTLED = 8;
/** The room for shadows is so much larger than a machine that stands at rest: an arm that moves within it changes no light elsewhere. */
const ARMS = 1.25;
const ROUNDS = 24;
const PATIENCE_MS = 1500;
/** Between lid and base one sees a line even when they touch, millimetres. */
const SEAM = 0.15;
/** How deep a button goes, millimetres. */
const TRAVEL = 0.7;
const MOVE_MS = 550;
/** Half the angle of view, as a tangent. */
const LENS = Math.tan((14 * Math.PI) / 180);
const HOME = { turn: -0.42, tilt: 0.62 };
/** Temperatures as colours: one hue, the hotter the darker. */
export const WARM = ["#fdf0e6", "#fbc79b", "#f4853c", "#c2470d", "#6f2003"];
const STILL_MS = 140;
/** What a picture may take while things move: with less the machine gets more pixels to draw, with more fewer. */
const AIM_MS = 24;
/** Of the picture of the shadows on the ground. */
const TABLE_PIXELS = 256;
/** Where a shadow is soft its light is looked at from so many places: of the lamp, and of each other light, there fewer if the machine cannot keep up. So many at the
 *  rim come first, and where they agree the others are spared. */
const RIM = [5, 4], EDGE = [40, 16], FEW = 8;
/** So many places for the shadows on the ground, and none is spared: what is thin and high stands between those at the rim, and would throw one pale shadow for each of them.
 *  Of four dots in a square each looks from a quarter of them, and one sees the mean of the four. */
const GROUND = 96;
/** Lights of the device that shine on what is around them. */
const GLOWS = 4;
/** What light comes through: a pale piece no thicker and no wider than this, so far above the lamp at most, millimetres. An estimate: no source says
 *  of a plastic how much it lets through. */
const LENS_MM = { thick: 3, wide: 40, over: 15, pale: 0.35 };
/** How many places around a lamp are looked at to see how much of it is hidden. */
const LOOKS = 24;
/** How much one still sees of what fades. */
const FADED = 0.13;

// ---------------------------------------------------------------------------
// Programs of the graphics card

/** Where a corner is: `pose` has the rows of the matrix of its body. */
const POSED = `
uniform vec4 pose[3];
vec3 posed(vec3 p) { vec4 q = vec4(p, 1.); return vec3(dot(pose[0], q), dot(pose[1], q), dot(pose[2], q)); }
vec3 faced(vec3 n) { return vec3(dot(pose[0].xyz, n), dot(pose[1].xyz, n), dot(pose[2].xyz, n)); }`;

const VERTEX = `#version 300 es
precision highp float;
layout(location = 0) in vec3 place;
layout(location = 1) in vec3 normal;
layout(location = 2) in vec4 paint;
layout(location = 3) in uvec4 what;
uniform mat4 lens;
${POSED}
out vec3 spot;
out vec3 facing;
out vec3 own; // place and direction in the body itself
out vec3 front;
out vec4 colour;
flat out int flags;
flat out int part;
void main() {
  spot = posed(place);
  facing = faced(normal);
  own = place;
  front = normal;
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
uniform float radius;
${POSED}
out vec3 spot;
void main() {
  spot = posed(place);
  vec3 q = (spot - centre) / radius;
  gl_Position = vec4(dot(q, side), dot(q, over), -dot(q, toward), 1.);
}`;
const NOTHING = `#version 300 es
precision highp float;
in vec3 spot;
uniform vec4 section;
void main() { if (dot(spot, section.xyz) > section.w) discard; }`;

const LIGHT = `
const int LIGHTS = ${LIGHTS};
uniform float radius, grain, soft, under;   // under: how much of the light comes from below
uniform vec3 centre[2 * LIGHTS], side[2 * LIGHTS], over[2 * LIGHTS], toward[2 * LIGHTS];
uniform float fine[2 * LIGHTS];
uniform int looks;         // places for each light of the room
uniform vec3 frame[3];     // the room, of which the last one is up: where a board is looked at alone it stands as that does
uniform highp sampler2DArrayShadow shades;

/** What is seen of a light from the places \`first\`, \`first + by\`, .. before \`last\` of \`count\`, the outermost first. \`at\`: the point in the picture of its shadows. */
float seen_from(int i, vec3 at, vec2 slope, int first, int last, int by, int count, float wide) {
  float all = 0.;
  for (int k = first; k < last; k += by) {
    float number = float(count - 1 - k), far = sqrt((number + .5) / float(count)), turn = 2.39996 * number + float(i);
    vec2 aside = wide * soft * far * vec2(cos(turn), sin(turn));
    all += texture(shades, vec4((at.xy + aside) * fine[i], float(i), at.z + dot(slope, aside) - .0008));
  }
  return all;
}
/** Where a point of a surface is in the picture of the shadows of a light, a little above the surface, so that it does not shade itself. */
vec3 within(int i, vec3 p, vec3 n) {
  vec3 q = (p + n * grain * 1.6 / fine[i] - centre[i]) / radius;
  return vec3(dot(q, side[i]), dot(q, over[i]), -dot(q, toward[i])) * .5 + .5;
}
/** The surface itself goes on beside the point, nearer to the light or farther from it. */
vec2 sloping(int i, vec3 n, float slant) { return vec2(dot(n, side[i]), dot(n, over[i])) / max(slant, .2); }
/** How much of a light gets to a point, from \`count\` places around the one that belongs to it: a soft edge \`wide\` of the whole scene. Where those at the
 *  rim all see the same, as on most dots, the others are not looked at: what that spares pays for the many at an edge, which would be seen one by one if they
 *  were few. */
float open_to(int i, vec3 p, vec3 n, float slant, int rim, int count, float wide) {
  vec3 at = within(i, p, n);
  vec2 slope = sloping(i, n, slant);
  float all = seen_from(i, at, slope, 0, rim, 1, count, wide);
  if (all < .01 || all > float(rim) - .01) return all / float(rim);
  return (all + seen_from(i, at, slope, rim, count, 1, count, wide)) / float(count);
}

/** What arrives at a surface; how much of the room and of the lamp it sees. */
vec3 arriving(vec3 p, vec3 n, out float room, out float lamp) {
  vec3 light = vec3(0.);
  room = lamp = 0.;
  for (int from = 0; from < 2 * LIGHTS; from += LIGHTS) {
    float share = from == 0 ? 1. - under : under;
    if (share <= 0.) continue;
    float straight = dot(n, toward[from]), direct = 0., seen = 0., whole = 1e-4;
    if (straight > 0.) direct = open_to(from, p, n, straight, ${RIM[0]}, ${EDGE[0]}, .011);
    for (int i = from + 1; i < from + LIGHTS; i++) {
      float slant = dot(n, toward[i]);
      if (slant <= 0.) continue;
      seen += slant * open_to(i, p, n, slant, ${RIM[1]}, looks, .03);
      whole += slant;
    }
    float open = seen / whole;
    // Half a sky of even light: what a surface gets of it depends on how far it looks there.
    light += share * (.72 * vec3(1., .985, .955) * max(straight, 0.) * direct + .72 * vec3(.94, .97, 1.) * (.25 + (from == 0 ? .25 : -.25) * dot(n, frame[2])) * open);
    room += share * open, lamp += share * direct;
  }
  return light;
}
`;

const BODY = `#version 300 es
precision highp float;
in vec3 spot;
uniform vec4 pose[3];
vec3 faced(vec3 n) { return vec3(dot(pose[0].xyz, n), dot(pose[1].xyz, n), dot(pose[2].xyz, n)); }
in vec3 facing;
in vec3 own;
in vec3 front;
in vec4 colour;
flat in int flags;
flat in int part;
uniform vec3 eye;
uniform sampler2D topSide, bottomSide, warmth, parts;
uniform vec4 board;       // width, height, margin of the pictures, radius of the corners
uniform vec3 metal;       // of the pads
uniform float heat;       // 1 where temperatures are shown
uniform vec3 ramp[5];
uniform vec4 tint;        // the colour that this body gets here, if any
uniform vec4 mark;        // over all that, how much of what
uniform vec4 section;     // what is beyond this plane is cut off
uniform vec3 shines;      // light of a lamp behind this body, which comes through everywhere alike
uniform bool open_;
uniform vec4 glow[${GLOWS}];     // place and strength of the lights of the device
uniform vec3 hue[${GLOWS}];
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
  vec3 n = normalize(facing);
  vec3 toEye = normalize(eye - spot);
  // Triangles without an area, which close gaps, face where a neighbour does. At
  // the outline of a body that may be the wall behind.
  if (dot(spot, section.xyz) > section.w) discard;
  bool within = open_ && !gl_FrontFacing;
  if (!within && dot(n, toEye) < -.1) discard;
  vec3 base = pow(mix(colour.rgb, tint.rgb, tint.a), vec3(2.2));
  if (within) {
    // Where something is cut one looks into it: its inside has one flat colour, with the stripes of a drawing.
    float stripe = step(.5, fract((gl_FragCoord.x + gl_FragCoord.y) / 9.));
    result = vec4(toned(mix(base, vec3(.75, .3, .12), .55) * (.62 + .1 * stripe)), 1.);
    return;
  }
  float rough = colour.a;
  float shiny = float(flags & 1);
  int kind = flags >> 2;
  if (kind == 1) {
    if (abs(front.z) > .5) base = painted(own.xy, front.z > 0.);
    else if (all(greaterThan(own.xy, vec2(.3))) && all(lessThan(own.xy, board.xy - .3))) {
      // The wall of a hole is plated where there is a pad around it.
      vec3 rim = painted(own.xy - front.xy * .2, true);
      if (distance(rim, metal) < .12) base = rim;
    }
    shiny = 1. - smoothstep(.05, .14, distance(base, metal));
    rough = mix(.45, .34, shiny);
  } else if (kind == 2) {
    // Printed in layers of 0.2 mm, which one sees from near.
    float layers = own.z / .2;
    float fine = 1. - smoothstep(.12, .45, fwidth(layers));
    n = normalize(n + faced(vec3(0., 0., .2 * sin(6.2832 * layers) * fine * (1. - abs(front.z)))));
  }

  float room, lamp;
  vec3 light = arriving(spot, n, room, lamp);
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
  vec3 to = reflect(-toEye, n);
  to = vec3(dot(to, frame[0]), dot(to, frame[1]), dot(to, frame[2]));
  vec3 around = mix(studio(to, rough), studio(vec3(to.xy, -to.z), rough), under);
  vec3 mirrored = around * (own * share.x + share.y) * open;

  vec4 state = texelFetch(parts, ivec2(max(part - 3, 0), 0), 0);
  bool through = shines != vec3(0.);
  for (int i = 0; i < ${GLOWS}; i++) {
    if (glow[i].w == 0. || through) continue;
    vec3 to = glow[i].xyz - spot;
    float far = dot(to, to);
    c += base * hue[i] * glow[i].w * (max(dot(n, to) / sqrt(far), 0.) + .15) / (1. + .22 * far);
  }
  c += mirrored;
  if (through) c += shines * (1.6 + base);
  if ((flags & 2) != 0) c += state.rgb * (2.2 + base);
  if (heat > 0. && (kind == 1 || part >= 3)) {
    vec3 tint = warm(part >= 3 ? state.a : texture(warmth, own.xy / board.xy).r) * (bright * .75 + .2);
    if (kind == 1) tint *= mix(1., .55 + dot(base, vec3(.3, .6, .1)), .6);
    c = mix(c, tint + mirrored * .2, .9);
  }
  c = mix(c, mark.rgb * (.25 + bright), mark.a);
  result = vec4(toned(c), 1.);
}`;

/** The table on which the device lies, of which one sees nothing but shadows:
 *  first how much light gets to each place, then that seen from the eye. */
const TABLE_VERTEX = `#version 300 es
precision highp float;
uniform mat4 lens;
uniform vec3 middle, across, along;
uniform float reach;
uniform bool flat_;
out vec3 spot;
out vec2 at;
void main() {
  at = vec2(gl_VertexID & 1, gl_VertexID >> 1);
  spot = middle + ((at.x * 2. - 1.) * across + (at.y * 2. - 1.) * along) * reach;
  gl_Position = flat_ ? vec4(at * 2. - 1., 0., 1.) : lens * vec4(spot, 1.);
}`;
const TABLE_LIGHT = `#version 300 es
precision highp float;
in vec3 spot;
out vec4 result;
${LIGHT}
uniform vec4 hides[LIGHTS];   // where the bodies are in the picture of the shadows of each light
float quarter(int i, vec3 up, float slant, float wide) {
  vec3 at = within(i, spot, up);
  // Nothing stands between here and the light.
  if (any(lessThan(at.xy, hides[i].xy - wide * soft)) || any(greaterThan(at.xy, hides[i].zw + wide * soft))) return 1.;
  int mine = (int(gl_FragCoord.x) & 1) + 2 * (int(gl_FragCoord.y) & 1);
  return seen_from(i, at, sloping(i, up, slant), mine, ${GROUND}, 4, ${GROUND}, wide) / float(${GROUND / 4});
}
void main() {
  float room = 0., whole = 0.;
  vec3 up = frame[2];
  for (int i = 1; i < LIGHTS; i++) {
    float slant = dot(toward[i], up);
    room += slant * quarter(i, up, slant, .06);
    whole += slant;
  }
  float lamp = quarter(0, up, dot(toward[0], up), .016);
  result = vec4(.5 * room / whole + .5 * lamp);
}`;
/** The mean of each square of four dots, all of which have looked from other places. */
const TABLE_MEAN = `#version 300 es
precision highp float;
uniform sampler2D lit;
out vec4 result;
void main() {
  ivec2 at = ivec2(gl_FragCoord.xy), last = textureSize(lit, 0) - 1;
  result = vec4(0.);
  for (int k = 0; k < 4; k++) result += .25 * texelFetch(lit, min(at + ivec2(k & 1, k >> 1), last), 0);
}`;
const TABLE = `#version 300 es
precision highp float;
in vec2 at;
in vec3 spot;
uniform sampler2D lit;
uniform float dark, square;  // how far the lines are apart, or 0
uniform float share;         // of the pixels of the canvas
uniform float faint;         // the lines
uniform vec3 line;
out vec4 result;
void main() {
  float edge = 1. - smoothstep(.55, 1., length(at * 2. - 1.));
  // Each dot of it is the mean of a square of four and lies in their middle.
  float shadow = (1. - texture(lit, at - .5 / vec2(textureSize(lit, 0))).r) * dark * edge;
  float drawn = 0.;
  if (square > 0.) {
    vec2 g = spot.xy / square, w = fwidth(g), d = abs(fract(g - .5) - .5) / max(w, vec2(1e-6));
    drawn = (1. - min(min(d.x, d.y), 1.)) * edge * faint * share * (1. - smoothstep(.15, .6, max(w.x, w.y)));
  }
  result = vec4(line * drawn, 0.) + vec4(0., 0., 0., shadow) * (1. - drawn);
  result.a = shadow + drawn * (1. - shadow);
}`;

/** Flat things in space: what a display shows. */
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
out vec4 result;
void main() { result = vec4(texture(picture, vec2(uv.x, 1. - uv.y)).rgb, 0.); }`;

/** The shine around a lamp. It arises in the eye and not in space, so nothing cuts it: it is as bright as the lamp is free to be seen. */
const HALO_VERTEX = `#version 300 es
precision highp float;
uniform mat4 lens;
uniform vec3 middle, right, up;    // of the shine, and how far it goes
uniform vec3 along, across;        // of the lamp, half of its size
uniform vec3 nearer;               // a little towards the eye, so that a lamp does not hide itself
uniform highp sampler2D depth;
out vec2 uv;
flat out float seen;
void main() {
  uv = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2. - 1.;
  ivec2 size = textureSize(depth, 0);
  float free = 0.;
  for (int i = 0; i < ${LOOKS}; i++) {
    float far = sqrt((float(i) + .5) / ${LOOKS}.), turn = 2.39996 * float(i);
    vec4 p = lens * vec4(middle + nearer + far * (cos(turn) * along + sin(turn) * across), 1.);
    vec3 at = p.xyz / p.w * .5 + .5;
    free += step(at.z, texelFetch(depth, clamp(ivec2(at.xy * vec2(size)), ivec2(0), size - 1), 0).r);
  }
  seen = free / ${LOOKS}.;
  gl_Position = lens * vec4(middle + right * uv.x + up * uv.y, 1.);
}`;
const HALO = `#version 300 es
precision highp float;
in vec2 uv;
flat in float seen;
uniform vec4 halo;      // colour, and how much brighter its middle is
out vec4 result;
void main() {
  float r = length(uv), s = max(1. - r, 0.);
  result = vec4(halo.rgb * .85 * seen * (s * s * .55 + halo.a * exp(-26. * r * r)), 0.);
}`;

const WHOLE = `#version 300 es
void main() { gl_Position = vec4(vec2(gl_VertexID & 1, gl_VertexID >> 1) * 4. - 1., 0., 1.); }`;
/** The picture itself, or the average of all pictures so far. It may have fewer pixels than the canvas. */
const COPY = `#version 300 es
precision highp float;
uniform sampler2D picture;
uniform vec2 size;
out vec4 result;
void main() { result = vec4(texture(picture, gl_FragCoord.xy / size).rgb, 1.); }`;
/** What was there, and what is another colour since. Both new pictures are seen from the same dots, so where nothing has changed not one of them does. */
const MEND = `#version 300 es
precision highp float;
uniform sampler2D picture, before, after;
out vec4 result;
void main() {
  ivec2 at = ivec2(gl_FragCoord.xy);
  result = vec4(clamp(texelFetch(picture, at, 0).rgb + texelFetch(after, at, 0).rgb - texelFetch(before, at, 0).rgb, 0., 1.), 1.);
}`;
/** The same with its steps smoothed: along an edge between light and dark, dots are mixed with those beside them on the same edge, half a dot away at most. */
const SMOOTH = `#version 300 es
precision highp float;
uniform sampler2D picture;
uniform vec2 size;
out vec4 result;
vec3 seen(vec2 off) { return texture(picture, (gl_FragCoord.xy + off) / size).rgb; }
float light(vec3 c) { return dot(c, vec3(.3, .59, .11)); }
void main() {
  vec3 here = seen(vec2(0.));
  float a = light(seen(vec2(-1.))), b = light(seen(vec2(1., -1.))), c = light(seen(vec2(-1., 1.))), d = light(seen(vec2(1.))), own = light(here);
  float low = min(own, min(min(a, b), min(c, d))), high = max(own, max(max(a, b), max(c, d)));
  result = vec4(here, 1.);
  if (high - low < .03) return;
  vec2 along = vec2(c + d - a - b, a + c - b - d);
  along = clamp(along / (min(abs(along.x), abs(along.y)) + .03 * high + .004) / 6., -.5, .5);
  result.rgb = .5 * (seen(-along) + seen(along));
}`;
/** The bodies that are chosen, alone, and a line around them. */
const MASK = `#version 300 es
precision highp float;
in vec3 spot;
uniform vec4 section;
out vec4 result;
void main() {
  if (dot(spot, section.xyz) > section.w) discard;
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

/** A program and the places of what one can set in it. The card works at it while the page goes on: whether all is well is asked when it is first used. */
function program(gl, vertex, fragment) {
  const p = gl.createProgram();
  for (const [kind, text] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
    const s = gl.createShader(kind);
    gl.shaderSource(s, text);
    gl.compileShader(s);
    gl.attachShader(p, s);
  }
  gl.linkProgram(p);
  let tried = false;
  return {
    get p() {
      if (!tried && !gl.getProgramParameter(p, gl.LINK_STATUS) && !gl.isContextLost()) {
        throw new Error([gl.getProgramInfoLog(p), ...gl.getAttachedShaders(p).map((s) => gl.getShaderInfoLog(s))].join("\n"));
      }
      tried = true;
      return p;
    },
    at: once((name) => gl.getUniformLocation(p, name)),
  };
}

// ---------------------------------------------------------------------------

/** What is behind everything. */
const SKY = `#version 300 es
precision highp float;
uniform vec3 above, below;
uniform float high;
out vec4 result;
void main() { result = vec4(mix(below, above, smoothstep(.1, 1., gl_FragCoord.y / high)), 1.); }`;

// ---------------------------------------------------------------------------
// What there is, as triangles

/** The colour of what has none of its own: every second link of a chain is darker, so that one sees where a joint is. */
/** Of what stands around a machine, as src/brush.rs paints it. */
const THING = "#9e9ea3";
/** Of what reaches from one link to another. */
const ROD = "#b4b8bd";
const TONES = { light: ["#e9ecef", "#8d97a3"], dark: ["#b4bcc6", "#5f6973"] };

/** Triangles of a skin of nihilo-motion or of a simple solid, in millimetres. */
function skinned({ corners: steps, triangles }) {
  const points = new Float32Array(steps.length), last = [0, 0, 0];
  steps.forEach((d, i) => (points[i] = (last[i % 3] += d) * 0.01));
  let k = 0;
  const index = Uint32Array.from(triangles, (d) => (k += d));
  return { points, index, normals: faced(points, index) };
}
function solid(shape) {
  const all = filmSolid(shape), count = all.length / 6;
  const [points, normals, index] = [new Float32Array(3 * count), new Float32Array(3 * count), new Uint32Array(count)];
  for (let i = 0; i < count; i++) {
    for (let k = 0; k < 3; k++) (points[3 * i + k] = all[6 * i + k] * 1000), (normals[3 * i + k] = all[6 * i + 3 + k]);
    index[i] = i;
  }
  // Each triangle faces where its corners say.
  for (let i = 0; i < count; i += 3) {
    const [a, b, c] = [0, 1, 2].map((j) => points.subarray(3 * (i + j), 3 * (i + j) + 3)), n = v3.cross(v3.add(b, a, -1), v3.add(c, a, -1));
    const along = [0, 1, 2].reduce((s, j) => s + v3.dot(n, normals.subarray(3 * (i + j), 3 * (i + j) + 3)), 0);
    if (along >= 0) continue;
    [index[i + 1], index[i + 2]] = [i + 2, i + 1];
    const [p, q] = [normals.slice(3 * (i + 1), 3 * (i + 1) + 3), normals.slice(3 * (i + 2), 3 * (i + 2) + 3)];
    normals.set(q, 3 * (i + 1)), normals.set(p, 3 * (i + 2));
  }
  return { points, index, normals };
}

/** What stands on no link stands on the ground in a row beside the machine. Returns a function that gives the next place. */
function beside(scene, shapes) {
  let right = 0, front = Infinity;
  scene.links.forEach((l) => {
    for (const s of l.skins ?? []) {
      const { low, high } = shapes(s.shape), pose = filmMath.then(big(l.stands), big(s.pose));
      for (let i = 0; i < 8; i++) {
        const p = filmMath.apply(pose, [0, 1, 2].map((k) => ((i >> k) & 1 ? high[k] : low[k])));
        (right = Math.max(right, p[0])), (front = Math.min(front, p[1]));
      }
    }
  });
  if (front === Infinity) front = 0;
  const known = new Map();
  return (bodies) => {
    if (known.has(bodies)) return known.get(bodies);
    const [low, high] = [Math.min, Math.max].map((f, side) => [0, 1, 2].map((k) => f(...bodies.map((b) => (side ? b.high : b.low)[k]))));
    const gap = 0.25 * (high[0] - low[0]) + 10, pose = { at: [right + gap - low[0], front - low[1], -low[2]], turn: [1, 0, 0, 0] };
    right += gap + high[0] - low[0];
    known.set(bodies, pose);
    return pose;
  };
}

/** The axes of the room: right, back and up. */
const ROOM_AXES = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
const RIGID = { at: [0, 0, 0], turn: [1, 0, 0, 0] };
const big = (pose) => ({ at: pose.at.map((x) => x * 1000), turn: pose.turn });

/** All triangles of a scene in one piece of memory, and the bodies that they belong to. */
function gather(scene) {
  const piles = [], bodies = [];
  let total = 0;
  const pile = (bytes) => { const first = total; piles.push(bytes); total += bytes.length / BYTES; return first; };
  const box = () => ({ low: [1e9, 1e9, 1e9], high: [-1e9, -1e9, -1e9] });
  const mesh = ({ points, index, normals }) => {
    const floats = new Float32Array((index.length * BYTES) / 4), bytes = new Uint8Array(floats.buffer), size = box();
    for (let i = 0; i < index.length; i++) {
      for (let k = 0; k < 3; k++) {
        const v = points[3 * index[i] + k];
        floats[(i * BYTES) / 4 + k] = v;
        size.low[k] = Math.min(size.low[k], v), size.high[k] = Math.max(size.high[k], v);
        bytes[i * BYTES + 12 + k] = Math.round(normals[3 * i + k] * 127) & 255;
      }
      bytes.set([200, 200, 200, 115, 0, 0, 2, 0], i * BYTES + 16);
    }
    return { first: pile(bytes), count: index.length, ...size };
  };
  const shapes = once((i) => mesh(skinned(scene.shapes[i])));
  scene.links.forEach((l, link) => {
    for (const s of l.skins ?? []) bodies.push({ ...shapes(s.shape), link, pose: big(s.pose), colour: s.colour, cover: s.cover, out: s.out?.map((v) => v.map((x) => x * 1000)), name: s.name ?? l.name, kind: "skin" });
    for (const s of l.solids ?? []) bodies.push({ ...mesh(solid(s.shape)), link, pose: big(s.pose), name: s.name || l.name, kind: "skin", colour: s.colour });
  });
  // A rod goes with the two links that its ends are on.
  for (const r of scene.rods ?? []) bodies.push({ ...mesh(solid(r.shape)), ends: r.link.map((link, i) => ({ link, at: r.at[i].map((x) => x * 1000) })), pose: RIGID, name: r.name, kind: "rod", colour: ROD });
  // What stands in the scene of a machine belongs to nobody, and keeps its place.
  for (const s of scene.around ?? []) bodies.push({ ...mesh(solid(s.shape)), pose: big(s.pose), name: s.name, kind: "thing", colour: s.colour ?? THING });
  // Bare copper is a part and no body: a box around nothing would be the largest of all.
  const models = once((i) => { const shape = build(scene.models[i]); return { ...shape, bodies: shape.bodies.filter((b) => b.count), first: pile(shape.bytes) }; });
  let row = null;
  scene.boards.forEach((b, board) => {
    const shape = models(b.model), { first } = shape;
    for (const o of shape.bodies) bodies.push({ ...o, first: first + o.first, link: b.link ?? undefined, pose: b.pose ? big(b.pose) : b.link == null ? (row ??= beside(scene, shapes))(shape.bodies) : RIGID, board, group: o.group });
    if (b.out?.length) for (const o of bodies.slice(-shape.bodies.length)) o.ways = b.out.map((v) => v.map((x) => x * 1000));
  });
  const bytes = new Uint8Array(total * BYTES);
  let at = 0;
  for (const p of piles) bytes.set(p, at), (at += p.length);
  // How a link comes apart is known where any of its pieces has a way; the others stay.
  scene.links.forEach((_, link) => {
    const own = bodies.filter((b) => b.link === link && b.board === undefined && b.kind === "skin"), steps = (some) => Math.max(0, ...some.map((b) => (b.ways ?? b.out)?.length ?? 0));
    const on = bodies.filter((b) => b.board !== undefined && b.ways && b.link === link), most = scene.whole ? steps(bodies.filter((b) => b.board === undefined || b.ways)) : steps([...own, ...on]);
    if (most) for (const b of [...own, ...on]) b.ways = Object.assign(b.ways ?? b.out ?? [], { most });
  });
  bodies.forEach((b, i) => Object.assign(b, { id: i, middle: b.low.map((v, k) => (v + b.high[k]) / 2), reach: Math.hypot(...b.low.map((v, k) => b.high[k] - v)) / 2 }));
  return { bytes, floats: new Float32Array(bytes.buffer), bodies };
}

/** Which way a turned body's own axes lie: rows of a matrix, and back again. */
const forth = (rows, v) => rows.map((r) => v3.dot(r, v));
const back = (rows, v) => [0, 1, 2].map((c) => rows[0][c] * v[0] + rows[1][c] * v[1] + rows[2][c] * v[2]);

// ---------------------------------------------------------------------------

export class Scene {
  /** `scene`: what src/page.rs has written. `tell` has `picked(hit)`, `hovered(hit, x, y)`, `takes(hit)`: whether a hand on this body
   *  does something to it instead of turning the view, then `pulled(to)` and `left()`. */
  constructor(canvas, scene, tell) {
    Object.assign(this, { canvas, tell, poses: [], pressed: new Set(), screens: new Map(), lamps: new Map(), hidden: new Set(), lenses: new Set(), apart: 0, apartTo: 0, hides: 0 });
    Object.assign(this, { chosen: new Set(), alone: false, marks: new Map(), held: null, heat: null, traced: null, cut: null, busy: 0 });
    Object.assign(this, { frames: 0, scale: 1, pace: 16, round: 0, motions: new Map() });
    // First of all: while the card works at its programs the bodies are put together.
    this.programme();
    this.take_in(scene);
    this.eye = { ...HOME, near: 1, shift: [0, 0], aim: [0, 0, 0] };
    /** Where one begins, if not there; and whether there are lines on the ground. */
    this.home = undefined, this.grid = true;
    /** The room in which a board is looked at alone, as three axes, without the lines on the ground; and how much of the picture other things cover, pixels from above and from below. */
    this.bare = null, this.covered = [0, 0];
    /** The board and its side that the eye was sent to, as long as nobody has looked elsewhere. */
    this.faced = null;
    this.frame_ = this.framing();
    this.start();
    canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); this.gl = null; });
    canvas.addEventListener("webglcontextrestored", () => (this.programme(), this.start()));
    new ResizeObserver(() => this.refit()).observe(canvas);
    this.inSight = true;
    new IntersectionObserver((seen) => { this.inSight = seen.at(-1).isIntersecting; this.unhurried = 0; this.tick(); }, { rootMargin: "120px" }).observe(canvas);
    this.controls();
  }

  /** What there is. Where the eye is, what is chosen and how far it is taken apart are no matter of it. */
  take_in(scene) {
    this.scene = { ...scene, boards: scene.boards.map((b) => ({ ...b, model: scene.models[b.model] })) };
    this.shape = gather(scene);
    this.poses = scene.links.map((l) => big(l.stands));
    this.walked = [0, 0, 0];
    this.deep = [];
    /** Links in one place, as in a hip, look alike, for their shapes lie in each other. */
    this.place = [];
    scene.links.forEach((l, i) => {
      const same = l.parent != null && (l.moves === "Not" || Math.hypot(...l.pose.at) < 2e-3);
      this.deep.push(l.parent == null ? 0 : this.deep[l.parent] + (same ? 0 : 1));
      this.place.push(same ? this.place[l.parent] : i);
    });
    // A machine that walks begins with the link that does. Others that are free are things that lie there.
    this.goes = scene.links[0]?.moves === "Free" ? 0 : -1;
    this.lid = scene.boards.map((_, b) => Math.max(0, ...this.shape.bodies.filter((o) => o.board === b && o.kind === "lid").map((o) => o.high[2])));
    this.ways = this.middles = this.items = this.square_ = undefined;
    this.lots_ = this.extent_ = this.around_ = null;
  }

  /** Another device in the place of this one, seen from where one stood. */
  swap(scene) {
    this.take_in(scene);
    this.chosen.clear(), this.hidden.clear(), this.screens.clear(), this.lamps.clear(), this.lenses.clear();
    // They belong to the boards that are gone.
    this.heat = this.traced = null;
    this.frame_ = this.framing();
    if (this.faced) this.face(this.faced.board, this.faced.side, true);
    if (this.gl) this.start();
  }

  /** What the graphics card draws with; again when it has lost it all. */
  programme() {
    const gl = this.canvas.getContext("webgl2", { antialias: false, depth: false, powerPreference: "high-performance" });
    if (!gl) throw new Error("no WebGL 2");
    this.gl = gl;
    // Averages of many pictures need more than 8 bits.
    this.fine = gl.getExtension("EXT_color_buffer_float") || gl.getExtension("EXT_color_buffer_half_float") ? gl.RGBA16F : gl.RGBA8;
    // SwiftShader, which draws where there is no graphics card, takes the depth of a surface seen from its side far too near as soon as a dot
    // has more than one sample: what lies in a closed shell shines through as a line. There a dot has one, and a picture that moves is smoothed
    // afterwards; one that stands still is by its rounds.
    const drawer = gl.getExtension("WEBGL_debug_renderer_info");
    this.single = !!drawer && /swiftshader/i.test(gl.getParameter(drawer.UNMASKED_RENDERER_WEBGL));
    this.programs = {
      body: program(gl, VERTEX, BODY), shade: program(gl, SHADE_VERTEX, NOTHING), tableLight: program(gl, TABLE_VERTEX, TABLE_LIGHT), tableMean: program(gl, WHOLE, TABLE_MEAN), table: program(gl, TABLE_VERTEX, TABLE),
      flat: program(gl, FLAT_VERTEX, FLAT), halo: program(gl, HALO_VERTEX, HALO), copy: program(gl, WHOLE, COPY), smooth: program(gl, WHOLE, SMOOTH), mend: program(gl, WHOLE, MEND), sky: program(gl, WHOLE, SKY), mask: program(gl, VERTEX, MASK), outline: program(gl, WHOLE, OUTLINE),
    };
  }

  /** And what it draws. */
  start() {
    const { gl } = this;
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
    this.shadeSize = this.canvas.clientWidth < 600 ? 768 : 1024;
    this.shades = null;
    this.target = gl.createFramebuffer();
    this.boards = this.scene.boards.map((b) => ({ sides: [this.photo(b.model.board.top), this.photo(b.model.board.bottom)], states: this.texture(gl.NEAREST), warmth: this.texture(gl.LINEAR) }));
    this.blank = this.texture(gl.NEAREST);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
    for (const s of this.screens.values()) (s.texture = null), this.paint(s);
    if (this.heat) this.warm(this.heat.board, this.heat);
    [this.tableRaw, this.table] = [gl.NEAREST, gl.LINEAR].map((filter) => {
      const texture = this.texture(filter);
      gl.texStorage2D(gl.TEXTURE_2D, 1, this.fine, TABLE_PIXELS, TABLE_PIXELS);
      return texture;
    });
    [this.size, this.frame, this.layers, this.pictureLayers, this.before_] = [null, {}, [], [], null];
    this.states();
    this.unlit();
  }

  /** Something has moved: all shadows are wrong. */
  unlit() {
    [this.baked, this.lots_, this.extent_] = [null, null, null];
    this.redraw();
  }

  texture(filter) {
    const gl = this.gl, t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, filter], [gl.TEXTURE_MAG_FILTER, filter], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
    return t;
  }

  /** Room for the shadows of so many lights: those from below take theirs only when somebody looks from there. */
  shadeMaps(lights) {
    if (this.shades?.lights >= lights) return;
    const gl = this.gl, t = gl.createTexture();
    if (this.shades) gl.deleteTexture(this.shades.texture);
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, t);
    gl.texStorage3D(gl.TEXTURE_2D_ARRAY, 1, gl.DEPTH_COMPONENT16, this.shadeSize, this.shadeSize, lights);
    for (const [k, v] of [
      [gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE], [gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL], [gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR],
      [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE],
    ]) gl.texParameteri(gl.TEXTURE_2D_ARRAY, k, v);
    this.shades = { texture: t, lights };
    this.baked = null;
  }

  /** The picture of one side of a board: `{ texture, picture }`, the picture once it is there. */
  photo(address) {
    const gl = this.gl, t = this.texture(gl.LINEAR), out = { texture: t, picture: null };
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.SRGB8_ALPHA8, 1, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array([20, 80, 50, 255]));
    const picture = new Image();
    picture.src = address;
    picture.decode().then(() => {
      if (this.gl !== gl || gl.isContextLost()) return;
      out.picture = picture;
      this.develop(t, picture);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      const sharp = gl.getExtension("EXT_texture_filter_anisotropic");
      if (sharp) gl.texParameteri(gl.TEXTURE_2D, sharp.TEXTURE_MAX_ANISOTROPY_EXT, 8);
      if (this.traced) this.trace(...this.traced);
      this.redraw();
    });
    return out;
  }
  develop(texture, picture) {
    const { gl } = this;
    gl.bindTexture(gl.TEXTURE_2D, texture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.SRGB8_ALPHA8, gl.RGBA, gl.UNSIGNED_BYTE, picture);
    gl.generateMipmap(gl.TEXTURE_2D);
  }
  /** Shows the copper of one net on both sides of a board and dims the rest; `net` null: nothing of the kind. */
  trace(board, net) {
    const was = this.traced;
    this.traced = net === null ? null : [board, net];
    if (!this.gl) return;
    if (was && (net === null || was[0] !== board)) this.boards[was[0]]?.sides?.forEach((s) => s.picture && this.develop(s.texture, s.picture));
    const { copper, board: b } = this.scene.boards[board]?.model ?? {};
    if (net === null || !copper) return this.redraw();
    this.boards[board].sides.forEach(({ texture, picture }, side) => {
      if (!picture) return;
      const canvas = Object.assign(document.createElement("canvas"), { width: picture.width, height: picture.height }), c = canvas.getContext("2d"), scale = picture.width / (b.width + 2 * b.margin);
      c.drawImage(picture, 0, 0);
      c.fillStyle = "#0b0d10a8";
      c.fillRect(0, 0, canvas.width, canvas.height);
      // The lower side is seen from below.
      side ? c.setTransform(-scale, 0, 0, -scale, (b.width + b.margin) * scale, (b.height + b.margin) * scale) : c.setTransform(scale, 0, 0, -scale, b.margin * scale, (b.height + b.margin) * scale);
      c.lineCap = "round";
      const last = b.layers - 1, own = side ? last : 0, inside = (layer) => layer !== 0 && layer !== last;
      for (const [, layer, wide, ax, ay, bx, by] of copper.tracks.filter((x) => x[0] === net && (x[1] === own || inside(x[1])))) {
        // Copper inside the board is seen from both sides, dashed.
        c.setLineDash(inside(layer) ? [2 * wide + 0.3, 2 * wide + 0.3] : []);
        c.strokeStyle = "#ffd34d", c.lineWidth = Math.max(wide, 0.15);
        c.beginPath(), c.moveTo(ax, ay), c.lineTo(bx, by), c.stroke();
      }
      c.setLineDash([]);
      c.fillStyle = "#ffd34d";
      for (const [, , x, y, w, h, turn] of copper.pads.filter((x) => x[0] === net && (x[1] === side || x[1] === 2))) {
        c.save(), c.translate(x, y), c.rotate((turn * Math.PI) / 180), c.fillRect(-w / 2, -h / 2, w, h), c.restore();
      }
      for (const [, x, y, wide] of copper.vias.filter((x) => x[0] === net)) c.beginPath(), c.arc(x, y, wide / 2, 0, 7), c.fill();
      this.develop(texture, canvas);
    });
    this.redraw();
  }
  /** Temperatures of a board in the colours of `WARM`, 0 to 255: `{ columns, rows, cells, parts }`; null: none. */
  warm(board, what) {
    this.heat = what && { board, ...what };
    const { gl } = this;
    if (!gl) return;
    if (what) {
      gl.bindTexture(gl.TEXTURE_2D, this.boards[board].warmth);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, what.columns, what.rows, 0, gl.RED, gl.UNSIGNED_BYTE, what.cells);
      gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    }
    this.states();
    this.freshen();
  }

  // --- what is where

  /** How far a body of a device slides when the device is taken apart, by its group. */
  slides(b) {
    this.ways ??= this.scene.boards.map((_, board) => {
      const all = [0, 1, 2, 3, 4].map((g) => {
        const some = this.shape.bodies.filter((o) => o.board === board && o.group === g);
        return { some, low: [0, 1, 2].map((k) => Math.min(...some.map((o) => o.low[k]))), high: [0, 1, 2].map((k) => Math.max(...some.map((o) => o.high[k]))) };
      });
      const height = (g) => (g.some.length ? g.high[2] - g.low[2] : 0), [own, lid, base] = all;
      const wide = Math.max(own.high[0] - own.low[0], own.high[1] - own.low[1]);
      const down = -0.3 * wide - 0.4 * height(base);
      const middle = [0, 1].map((k) => (own.low[k] + own.high[k]) / 2);
      const steps = Math.max(1, ...all.flatMap((g) => g.some.map((o) => o.out?.length ?? 0)));
      return { steps, lift: [0, 0.42 * wide + 0.6 * height(lid), down, down - 0.24 * wide], wide, middle };
    });
    const { steps, lift, wide, middle } = this.ways[b.board], s = this.apart;
    const pressed = b.kind === "plunger" && this.pressed.has(b.part) ? -TRAVEL : 0;
    // An assembly says of all that it puts where it goes, of the case as well.
    if (b.out) return b.out.reduce((sum, v, i) => v3.add(sum, v, clamp(s * steps - i, 0, 1)), [0, 0, mix(b.group === 1 ? SEAM : 0, 0, s) + pressed]);
    if (b.group === 4) {
      // What stands around it goes outwards.
      const way = [b.middle[0] - middle[0], b.middle[1] - middle[1]], far = Math.hypot(...way) || 1;
      return [(way[0] / far) * wide * s * 0.9, (way[1] / far) * wide * s * 0.9, 0];
    }
    return [0, 0, mix(b.group === 1 ? SEAM : 0, lift[b.group], s) + pressed];
  }

  /** Where each link goes when a machine is taken apart: away from the one that carries it, along the way that it lies from there. */
  spread() {
    const middles = this.scene.links.map((_, i) => {
      const own = this.shape.bodies.filter((b) => b.link === i);
      const size = own.reduce((n, b) => n + b.reach, 0);
      const at = size ? [0, 1, 2].map((k) => own.reduce((n, b) => n + b.reach * filmMath.apply(b.pose, b.middle)[k], 0) / size) : [0, 0, 0];
      return { at, reach: Math.max(0, ...own.map((b) => b.reach + (b.ways ? 0.5 * Math.hypot(...b.ways.reduce((sum, v) => v3.add(sum, v), [0, 0, 0])) : 0))) };
    });
    this.middles ??= middles;
    const out = [], where = this.middles.map((m, i) => filmMath.apply(this.poses[i], m.at));
    this.scene.links.forEach((l, i) => {
      if (l.parent == null || !this.apart || this.scene.whole) return out.push([0, 0, 0]);
      const way = v3.add(where[i], where[l.parent], -1), far = Math.hypot(...way);
      const by = this.apart * 0.8 * (this.middles[i].reach + this.middles[l.parent].reach);
      out.push(far > 1e-6 ? v3.add(out[l.parent], way, by / far) : out[l.parent]);
    });
    return { offs: out, where };
  }

  /** Where a rod is: between the places of its ends, its z along the line. Taken apart it goes as far as both links do together. */
  tied(ends, offs) {
    const [a, b] = ends.map((e) => (e.link == null ? e.at : v3.add(filmMath.apply(this.poses[e.link], e.at), offs[e.link]))), [x, y, z] = v3.add(b, a, -1), long = Math.hypot(x, y, z) || 1;
    // The least turn that brings z there.
    const w = 1 + z / long, size = Math.hypot(w, x / long, y / long), turn = size > 1e-9 ? [w / size, -y / long / size, x / long / size, 0] : [0, 1, 0, 0];
    return { at: v3.add(a, [x, y, z], 0.5), turn };
  }

  /** What is drawn now, bodies that lie next to each other and look alike as one. */
  lots() {
    if (this.lots_) return this.lots_;
    const { offs, where } = this.spread(), dark = isDark(), tones = TONES[dark ? "dark" : "light"], lots = [];
    const some = this.chosen.size > 0;
    for (const b of this.shape.bodies) {
      if (this.hidden.has(b.id)) continue;
      const own = this.chosen.has(b.id), here = some && this.alone && !own ? FADED : 1;
      const on = b.ends ? this.tied(b.ends, offs) : this.poses[b.link] ?? RIGID;
      let off = offs[b.link] ?? [0, 0, 0];
      // As it was put together, backwards: first with all that it came with, then out of that.
      if (b.ways) off = v3.add(off, filmMath.apply({ at: [0, 0, 0], turn: on.turn }, b.ways.reduce((sum, v, i) => v3.add(sum, v, clamp(this.apart * b.ways.most - i, 0, 1)), [0, 0, 0])));
      if (b.board !== undefined) {
        const s = this.slides(b);
        off = v3.add(off, s[0] || s[1] || s[2] ? forth(filmMath.rows(filmMath.times(on.turn, b.pose.turn)), s) : [0, 0, 0]);
      } else if (!b.ways && this.apart > 0.35 && b.link != null) {
        // The pieces of one link part a little later.
        const way = v3.add(filmMath.apply(this.poses[b.link], filmMath.apply(b.pose, b.middle)), where[b.link], -1);
        off = v3.add(off, way, 0.9 * (this.apart - 0.35));
      }
      const mark = this.held && this.held.link === b.link ? [...this.accent(), 0.25] : this.marks.get(this.place[b.link]) ?? [0, 0, 0, 0];
      const tint = b.board !== undefined ? [0, 0, 0, 0] : [...channels(b.colour ?? tones[this.deep[b.link] % 2]), 1];
      const last = lots.at(-1), key = `${b.link} ${b.board} ${here} ${off} ${tint} ${mark} ${b.board === undefined || this.lenses.has(b.id) ? b.id : ""}`;
      if (last?.key === key && last.first + last.count === b.first) (last.count += b.count), last.bodies.push(b);
      else {
        const pose = filmMath.then(on, b.pose), rows = filmMath.rows(pose.turn), at = v3.add(pose.at, off);
        lots.push({ key, first: b.first, count: b.count, here, tint, mark, rows, at, board: b.board, bodies: [b], matrix: new Float32Array(rows.flatMap((r, i) => [...r, at[i]])) });
      }
    }
    return (this.lots_ = lots);
  }

  /** Around all bodies of a lot. */
  ball(lot) {
    return (lot.ball ??= (() => {
      const low = [0, 1, 2].map((k) => Math.min(...lot.bodies.map((b) => b.low[k]))), high = [0, 1, 2].map((k) => Math.max(...lot.bodies.map((b) => b.high[k])));
      return { middle: low.map((v, k) => lot.at[k] + v3.dot(lot.rows[k], low.map((a, i) => (a + high[i]) / 2))), reach: Math.hypot(...low.map((a, k) => high[k] - a)) / 2 };
    })());
  }
  /** The nearest first: of what those hide no light is worked out. */
  nearest(eye) {
    return this.lots().map((lot) => ({ lot, far: Math.hypot(...v3.add(this.ball(lot).middle, eye, -1)) - this.ball(lot).reach })).sort((a, b) => a.far - b.far).map((x) => x.lot);
  }

  /** Makes a box as large as it has to be for a body: the box of a turned box. */
  box(lot, b, low, high) {
    const half = b.high.map((v, k) => (v - b.low[k]) / 2);
    for (let k = 0; k < 3; k++) {
      const r = lot.rows[k], m = lot.at[k] + v3.dot(r, b.middle), w = Math.abs(r[0]) * half[0] + Math.abs(r[1]) * half[1] + Math.abs(r[2]) * half[2];
      low[k] = Math.min(low[k], m - w), high[k] = Math.max(high[k], m + w);
    }
  }

  /** The box around everything that is there. */
  extent() {
    if (this.extent_) return this.extent_;
    const [low, high] = [[1e9, 1e9, 1e9], [-1e9, -1e9, -1e9]];
    for (const lot of this.lots()) {
      for (const b of lot.bodies) {
        this.box(lot, b, low, high);
      }
    }
    if (low[0] > high[0]) return { low: [0, 0, 0], high: [1, 1, 1], centre: [0.5, 0.5, 0.5], radius: 1 };
    return (this.extent_ = { low, high, centre: low.map((v, k) => (v + high[k]) / 2), radius: Math.hypot(...low.map((v, k) => high[k] - v)) / 2 });
  }

  /** How much of the height lies free, where its middle is, and half the angles of view to its edges, as tangents: across and upwards. */
  free() {
    const high = Math.max(this.canvas.clientHeight, 1), [above, below] = this.covered, share = clamp(1 - (above + below) / high, 0.3, 1);
    return { share, middle: clamp((below - above) / high, share - 1, 1 - share) };
  }
  spans() { const { clientWidth: w, clientHeight: h } = this.canvas; return [LENS * (w / Math.max(h, 1) || 1), LENS * this.free().share]; }
  /** Other things cover the picture now: what was seen in the middle of the free part goes there. */
  cover(above, below) {
    if (Math.abs(above - this.covered[0]) < 1 && Math.abs(below - this.covered[1]) < 1) return;
    this.covered = [above, below];
    this.refit();
  }
  /** The picture has another size, or another part of it is free. A board that is looked at alone fills it again, unless somebody has turned it since; the things around it are out of sight then, and do not say how far away one is. */
  refit() {
    if (this.bare === null) this.frame_ = this.framing();
    this.faced ? this.face(this.faced.board, this.faced.side, true) : this.redraw();
  }
  /** Measures from elsewhere, and the eye stays where it is. */
  measures(frame, before = this.frame_) {
    const { centre, far } = before, { near, aim } = this.eye;
    this.frame_ = frame;
    this.eye = { ...this.eye, near: (near * far) / frame.far, aim: aim.map((v, k) => v + centre[k] - frame.centre[k]) };
  }

  /** Where the eye has to be to see all of it from where one starts. */
  framing() {
    const [across, upwards] = this.spans();
    if (this.apart > 0) return this.framed(across, upwards);
    const boxes = this.homely();
    if (!boxes.length) return { centre: [0.5, 0.5, 0.5], far: 5 };
    const [low, high] = [Math.min, Math.max].map((f, side) => [0, 1, 2].map((k) => f(...boxes.map((b) => b[side][k])))), centre = low.map((v, k) => (v + high[k]) / 2);
    // A machine moves its arms out of the picture in which it stood. Above and below there is the room of the title and the bar as well.
    const [beside, over] = this.scene.links.length > 1 ? [1.18, 1.06] : [1.12, 1.06];
    let far = 0;
    for (const [turn, tilt] of [[HOME.turn, HOME.tilt], [HOME.turn + 1.2, 0.2]]) {
      const { right, up, back } = directions(turn, tilt);
      for (let i = 0; i < 8; i++) {
        const p = [0, 1, 2].map((k) => ((i >> k) & 1 ? high[k] : low[k]) - centre[k]);
        far = Math.max(far, Math.max(beside * (v3.dot(p, back) + Math.abs(v3.dot(p, right)) / across), over * (v3.dot(p, back) + Math.abs(v3.dot(p, up)) / upwards)));
      }
    }
    return { centre, far };
  }

  /** The same for what is taken apart, which is long and narrow, without what stands around it: as near as all of its pieces allow, seen from where the eye is. */
  framed(wide, high) {
    const { right, up, back } = directions(this.eye.turn, this.eye.tilt, this.eye.roll), points = [];
    const boxes = this.homely(), own = boxes.filter((b) => b[2] !== "thing");
    for (const [low, high] of own.length ? own : boxes) {
      for (let i = 0; i < 8; i++) { const p = [0, 1, 2].map((k) => ((i >> k) & 1 ? high[k] : low[k])); points.push([v3.dot(p, right), v3.dot(p, up), v3.dot(p, back)]); }
    }
    if (!points.length) return this.frame_;
    const ends = [0, 1, 2].map((k) => [Math.min(...points.map((p) => p[k])), Math.max(...points.map((p) => p[k]))]), middle = ends.map(([a, b]) => (a + b) / 2);
    const far = Math.max(...points.map((p) => p[2] - middle[2] + Math.max(Math.abs(p[0] - middle[0]) / wide, Math.abs(p[1] - middle[1]) / high)));
    return { centre: right.map((v, k) => v * middle[0] + up[k] * middle[1] + back[k] * middle[2]), far: far * 1.1 };
  }

  /** The boxes of all bodies, with the machine back where it began: the eye goes with one that walks, and what stands around it does not. */
  homely() {
    return this.lots().flatMap((lot) => lot.bodies.map((b) => {
      const [low, high] = [[1e9, 1e9, 1e9], [-1e9, -1e9, -1e9]];
      this.box(lot, b, low, high);
      return [low, high].map((p) => (b.link == null && !b.ends ? p : v3.add(p, this.walked, -1))).concat(b.kind);
    }));
  }

  /** From the world to the screen, as rows of a matrix, and where the eye is. `off` moves the picture by a share of its size. */
  lens(off = [0, 0]) {
    const middle = this.free().middle, { turn, tilt, near, shift } = this.eye, { right, up, back } = directions(turn, tilt, this.eye.roll), { centre, far: whole } = this.frame_;
    const far = whole * near, eye = v3.add(v3.add(v3.add(v3.add(v3.add(centre, this.walked), this.eye.aim), right, shift[0]), up, shift[1]), back, far);
    const aspect = this.canvas.clientWidth / Math.max(this.canvas.clientHeight, 1) || 1, { radius } = this.extent();
    const [zn, zf] = [Math.max(far * 0.04, 0.5), far + 6 * radius];
    const row = (v, by) => [...v.map((x) => x / by), -v3.dot(v, eye) / by], depth = row(back, -1);
    const rows = [
      row(right, LENS * aspect).map((v, i) => v + off[0] * depth[i]), row(up, LENS).map((v, i) => v + (off[1] + middle) * depth[i]),
      depth.map((v, i) => (v * (zf + zn)) / (zf - zn) - (i === 3 ? (2 * zf * zn) / (zf - zn) : 0)), depth,
    ];
    return { rows, matrix: new Float32Array([0, 1, 2, 3].flatMap((c) => rows.map((r) => r[c]))), eye, right, up, back, aspect };
  }

  /** A point of the world on the canvas, in pixels of the page. */
  project(p) {
    const [x, y, , w] = this.lens().rows.map((r) => r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3]);
    return [((x / w + 1) / 2) * this.canvas.clientWidth, ((1 - y / w) / 2) * this.canvas.clientHeight];
  }

  /** From the frame of a part of a board to the world. */
  placed(board, part, [px, py, pz]) {
    this.items ??= this.scene.boards.map((b) => new Map(b.model.items.filter((i) => i.part !== undefined).map((i) => [i.part, i])));
    const item = this.items[board].get(part), body = this.shape.bodies.find((b) => b.board === board && b.part === part), lot = this.lots().find((l) => l.bodies.includes(body));
    if (!item || !lot) return null;
    const { at: o, x, y, up } = item, own = [o[0] + x[0] * px + y[0] * py, o[1] + x[1] * px + y[1] * py, o[2] + up * pz];
    return { at: v3.add(lot.at, forth(lot.rows, own)), own, lot, item };
  }

  // --- changes

  /** Where the links are now: seven numbers each, metres. `walk`: where the machine is on its way, if somebody knows that. */
  stand(row, from, walk = null) {
    this.poses = this.scene.links.map((_, i) => { const o = from + 7 * i; return { at: [row[o] * 1000, row[o + 1] * 1000, row[o + 2] * 1000], turn: [row[o + 3], row[o + 4], row[o + 5], row[o + 6]] }; });
    if (this.goes >= 0) {
      const home = big(this.scene.links[this.goes].stands).at, gone = this.poses[this.goes].at.map((x, k) => (k === 2 ? 0 : x - home[k]));
      // Slowly, or the picture would sway with every step, but whatever runs away stays on it.
      const left = gone.map((x, k) => 0.94 * (x - this.walked[k])), share = Math.min(1, (0.3 * this.frame_.far * LENS) / (Math.hypot(...left) || 1));
      this.walked = walk ? [walk[0] * 1000 - home[0], walk[1] * 1000 - home[1], 0] : gone.map((x, k) => x - share * left[k]);
    }
    this.unlit();
  }

  /** 0: whole, 1: taken apart. */
  take(share, now = false) {
    this.apartTo = share;
    const [from, before] = [this.apart, this.frame_];
    if (now) {
      this.motions.delete("apart");
      this.apart = share;
      this.lots_ = this.extent_ = null;
      this.frame_ = this.framing();
      return this.unlit();
    }
    this.apart = share, (this.lots_ = this.extent_ = null);
    const to = this.framing();
    this.apart = from;
    this.animate("apart", (s) => {
      this.apart = mix(from, share, s);
      this.frame_ = { centre: before.centre.map((v, k) => mix(v, to.centre[k], s)), far: mix(before.far, to.far, s) };
      this.unlit();
    });
  }

  /** Bodies that are looked at; `alone`: the others fade. */
  choose(ids, alone = false) { (this.chosen = new Set(ids)), (this.alone = alone), ([this.lots_, this.baked] = [null, null]), this.freshen(); }
  hide(ids, yes) { this.hides++; for (const i of ids) yes ? this.hidden.add(i) : this.hidden.delete(i); this.unlit(); }
  /** Links with a colour over their own: `[red, green, blue, how much]`. */
  tell_(marks) { (this.marks = marks), (this.lots_ = null), this.freshen(); }
  hold(held) { (this.held = held), (this.lots_ = null), this.redraw(); }
  press(part, on) { on ? this.pressed.add(part) : this.pressed.delete(part); this.unlit(); }
  /** Cuts away what is beyond `share` of the whole along an axis; null: nothing. */
  slice(axis, share) { this.cut = share == null || share >= 1 ? null : { axis, share }; this.unlit(); }
  section() {
    if (!this.cut) return [0, 0, 0, 1];
    const { low, high } = this.extent(), n = [0, 0, 0], { axis, share } = this.cut;
    n[axis] = axis === 1 ? -1 : 1;
    return [...n, axis === 1 ? -mix(high[1], low[1], share) : mix(low[axis], high[axis], share)];
  }

  /** What a part of a board shows now. */
  picture(board, { part, at, size, wide, high, colours, pixels, paper }) {
    const data = new Uint8Array(4 * wide * high), dot = (i, k) => pixels[colours === 3 ? 3 * i + k : i];
    // A display of one colour is taken for one of those that shine white, a little blue.
    const own = colours === 3 || paper ? [1, 1, 1] : [0.72, 0.9, 1], more = colours === 3 || paper ? 1 : 1.9;
    for (let i = 0; i < wide * high; i++) { for (let k = 0; k < 3; k++) data[4 * i + k] = Math.min(dot(i, k) * more, 255) * own[k]; data[4 * i + 3] = 255; }
    // As large as fits into its window with the same margin on all sides, as `glass` in src/view/shapes.rs says.
    const [w, h] = size, ratio = wide / high, margin = (ratio * h - w) / (2 * (ratio - 1));
    const lit = margin >= 0 && margin < 0.15 * Math.min(w, h) ? [w - 2 * margin, h - 2 * margin] : [Math.min(w, h * ratio), Math.min(h, w / ratio)];
    const key = `${board} ${part}`, s = { ...this.screens.get(key), board, part, wide, high, data, lit, corner: [at[0] - lit[0] / 2, at[1] - lit[1] / 2, at[2] + 0.04] };
    this.screens.set(key, s);
    if (this.gl) this.paint(s);
    this.freshen();
  }
  paint(s) {
    const { gl } = this;
    s.texture ??= this.texture(gl.LINEAR);
    gl.bindTexture(gl.TEXTURE_2D, s.texture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, s.wide, s.high, 0, gl.RGBA, gl.UNSIGNED_BYTE, s.data);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  }
  /** How bright a lamp looks: `amps` through it, or a colour that it says itself. */
  lamp(board, i, { part, at, size, colour }, amps, own) {
    const top = own ? Math.max(...own) : 0;
    // Eyes see a tenth of the light as a third of it. 5 mA is what most of them get here. One that is dark leaks a little, also backwards,
    // of which there is no root: one light that is no number makes everything black that it shines on.
    const level = own ? Math.sqrt(top) * 1.2 : amps > 2e-6 ? Math.min((amps / 5e-3) ** 0.4, 1.5) : 0;
    const hue = (own ? own.map((v) => linear(v / (top || 1))) : channels(colour).map(linear)).map((v) => v * level);
    const before = this.lamps.get(`${board} ${i}`)?.lens, lens = before === undefined ? this.disc_of(board, part, at) : before;
    this.lamps.set(`${board} ${i}`, { board, part, at, size, hue, level, lens });
    this.states();
    this.freshen();
  }
  /** The piece through which the light of a lamp comes, if one lies before it: a disc in the hole of a lid. Null: none does; undefined: the lamp is not there to be asked. */
  disc_of(board, part, at) {
    const p = this.placed(board, part, at);
    if (!p) return undefined;
    const { up } = p.item, over = (b) => (up > 0 ? b.low[2] - p.own[2] : p.own[2] - b.high[2]);
    const covers = (b) => [0, 1].every((k) => b.low[k] < p.own[k] && p.own[k] < b.high[k] && b.high[k] - b.low[k] < LENS_MM.wide);
    const all = this.shape.bodies.filter((b) => b.board === board && b.kind === "solid" && b.pale > LENS_MM.pale && b.high[2] - b.low[2] < LENS_MM.thick && covers(b) && over(b) > -0.5 && over(b) < LENS_MM.over);
    const lens = all.sort((a, b) => over(a) - over(b))[0] ?? null;
    // From now on it is drawn by itself.
    if (lens && !this.lenses.has(lens.id)) this.lenses.add(lens.id), (this.lots_ = null);
    return lens;
  }
  states() {
    const { gl } = this;
    if (!gl) return;
    this.scene.boards.forEach((b, board) => {
      const count = Math.max(1, b.parts), data = new Uint8Array(4 * count);
      for (const l of this.lamps.values()) if (l.board === board) for (let k = 0; k < 3; k++) data[4 * l.part + k] = Math.min(255, data[4 * l.part + k] + 255 * l.hue[k]);
      if (this.heat?.board === board) this.heat.parts.forEach((v, i) => (data[4 * i + 3] = v));
      gl.bindTexture(gl.TEXTURE_2D, this.boards[board].states);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, count, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, data);
    });
  }

  /** Swings the eye to another place. */
  look(to) {
    this.faced = null;
    const from = this.eye;
    this.animate("eye", (s) => {
      this.eye = { turn: mix(from.turn, to.turn ?? from.turn, s), tilt: mix(from.tilt, to.tilt ?? from.tilt, s), roll: mix(from.roll ?? 0, to.roll ?? 0, s), near: mix(from.near, to.near ?? from.near, s), shift: from.shift.map((v, k) => mix(v, (to.shift ?? from.shift)[k], s)), aim: from.aim.map((v, k) => mix(v, (to.aim ?? from.aim)[k], s)) };
    });
  }
  reset() { this.look(this.home ?? { ...HOME, near: 1, shift: [0, 0], aim: [0, 0, 0] }); }
  /** Looks from there at once. */
  stands_at(eye) {
    this.motions.delete("eye"), (this.faced = null);
    this.eye = { ...eye };
    this.frame_ = this.framing();
    this.redraw();
  }
  /** Goes to some bodies, near enough to see them well. */
  focus(ids, from = {}) {
    const [low, high] = [[1e9, 1e9, 1e9], [-1e9, -1e9, -1e9]], wanted = new Set(ids);
    for (const lot of this.lots()) for (const b of lot.bodies) if (wanted.has(b.id)) this.box(lot, b, low, high);
    if (low[0] > high[0]) return;
    const { centre, far } = this.frame_, radius = Math.hypot(...low.map((v, k) => high[k] - v)) / 2;
    this.look({ ...from, aim: low.map((v, k) => (v + high[k]) / 2 - centre[k] - this.walked[k]), shift: [0, 0], near: clamp((1.9 * radius) / Math.min(...this.spans()) / far, 0.02, 1) });
  }
  /** How a board stands, for whoever looks straight at one of its sides: the bodies on it, which way to look, and what is right and up then. */
  plate(board, side = 1) {
    const own = this.lots().flatMap((lot) => lot.bodies.filter((b) => b.board === board && ["board", "part"].includes(b.kind)).map((b) => [lot, b])), plate = own.find(([, b]) => b.kind === "board");
    if (!plate) return null;
    const [x, z] = [0, 2].map((c) => plate[0].rows.map((r) => r[c])), lies = Math.abs(z[2]) > 0.9999, back = z.map((v) => v * side);
    // Whatever lies has its width from left to right.
    const [turn, tilt] = lies ? [Math.atan2(x[1], x[0]), (Math.sign(back[2]) * Math.PI) / 2] : [Math.atan2(back[0], -back[1]), Math.asin(clamp(back[2], -1, 1))];
    // One that hangs askew or upside down: the head leans as far, so that what is printed on it can be read.
    const level = directions(turn, tilt), roll = Math.atan2(v3.dot(x, level.up), v3.dot(x, level.right));
    const { right, up } = directions(turn, tilt, roll);
    return { own, lies, z, back, turn, tilt, roll, right, up };
  }
  /** Looks straight at a side of a board, 1 at that of its components and -1 at the other, however it stands, and as near as all of it allows. */
  face(board, side, now = false) {
    const plate = this.plate(board, side);
    if (!plate) return;
    const { own, back, turn, tilt, roll, right, up } = plate, points = [];
    for (const [lot, b] of own) {
      for (let i = 0; i < 8; i++) { const p = b.low.map((v, k) => ((i >> k) & 1 ? b.high[k] : v)), at = lot.rows.map((r, k) => lot.at[k] + v3.dot(r, p)); points.push([right, up, back].map((v) => v3.dot(at, v))); }
    }
    const middle = [0, 1, 2].map((k) => (Math.min(...points.map((p) => p[k])) + Math.max(...points.map((p) => p[k]))) / 2), [wide, high] = this.spans();
    const near = Math.max(...points.map((p) => p[2] - middle[2] + Math.max(Math.abs(p[0] - middle[0]) / wide, Math.abs(p[1] - middle[1]) / high))) * 1.15, { centre, far } = this.frame_;
    // The short way round.
    const round = turn + 2 * Math.PI * Math.round((this.eye.turn - turn) / (2 * Math.PI));
    const to = { turn: round, tilt, roll, aim: right.map((v, k) => v * middle[0] + up[k] * middle[1] + back[k] * middle[2] - centre[k] - this.walked[k]), shift: [0, 0], near: near / far };
    now ? (this.motions.delete("eye"), (this.eye = to), this.redraw()) : this.look(to);
    this.faced = { board, side };
  }
  /** Where the middle of these bodies is on the canvas, and whether that is before the eye. Null if there are none, or all of them are hidden. */
  middleOf(ids) {
    const [low, high] = [[1e9, 1e9, 1e9], [-1e9, -1e9, -1e9]], wanted = new Set(ids);
    for (const lot of this.lots()) for (const b of lot.bodies) if (wanted.has(b.id)) this.box(lot, b, low, high);
    if (low[0] > high[0]) return null;
    const p = low.map((v, k) => (v + high[k]) / 2), w = this.lens().rows[3];
    return w[0] * p[0] + w[1] * p[1] + w[2] * p[2] + w[3] > 0 ? this.project(p) : null;
  }
  zoom(by) { this.motions.delete("eye"), (this.faced = null); this.eye = { ...this.eye, near: clamp(this.eye.near * by, Math.min(this.eye.near, 0.02), 2.6) }; this.redraw(); }

  /** Calls `step` with 0 to 1 until it has arrived. */
  animate(what, step) {
    const begin = performance.now(), time = still.matches ? 0 : MOVE_MS;
    this.motions.set(what, (now) => {
      const s = time ? clamp((now - begin) / time, 0, 1) : 1;
      if (s === 1) this.motions.delete(what);
      step(smooth(s));
    });
    this.redraw();
  }

  // --- drawing

  /** Something has another colour, but nothing has moved: all lights stay as they are. */
  freshen() { (this.mends = true), (this.mended = performance.now()), (this.unhurried = 0), this.tick(); }

  redraw() {
    this.round = 0;
    this.changed = performance.now(), this.asked = true;
    this.tick();
  }

  /** Draws nothing for a while: something else must not wait for a picture. */
  rests(resting) { this.resting = resting; if (!resting) this.redraw(); }

  tick() {
    if (this.waiting || this.resting || !this.gl || !this.inSight) return;
    this.waiting = requestAnimationFrame((now) => {
      this.waiting = 0;
      if (this.resting || !this.gl || this.gl.isContextLost()) return;
      for (const step of [...this.motions.values()]) step(now);
      // Whatever has changed since the last picture moves, however long that one took: a slow machine would take each for the last one, and
      // draw all of them with all their pixels.
      const moving = this.motions.size > 0 || this.asked || performance.now() - this.changed < STILL_MS;
      this.asked = false;
      // Coarse shadows are for what moves.
      const coarse = moving && !!this.busy;
      if (this.rig?.coarse && !coarse) (this.baked = null), this.leave(), (this.size = null);
      this.fit(moving, now);
      if (moving) this.unhurried = 0;
      else this.unhurried ||= performance.now();
      // Finer rounds of the same picture move nothing.
      if (!this.round || this.mends) this.tell.drawn?.();
      if (this.mended && !this.mends && performance.now() - this.mended > SETTLED_MS) (this.mended = 0), (this.mass = Math.min(this.mass, SETTLED));
      this.draw(this.round++, coarse);
      clearTimeout(this.rest);
      if (this.motions.size) this.redraw();
      else if (moving) this.rest = setTimeout(() => this.tick(), STILL_MS);
      else if (this.before_ || (this.mass < ROUNDS && performance.now() - this.unhurried < PATIENCE_MS)) this.tick();
      // What shows something else many times a second is drawn so many times, and nothing in between.
      else if (this.mended) this.rest = setTimeout(() => ((this.unhurried = 0), this.tick()), SETTLED_MS + 10);
    });
  }

  /** As many pixels as the machine can draw while things move, and coarser shadows if that is not enough; all of them as soon as they rest. */
  fit(moving, now) {
    const { canvas } = this;
    if (moving) {
      // Two in a row have to be slow: one alone is something else that the machine had to do.
      const gap = Math.min(now - (this.before ?? now), 400), both = Math.min(gap, this.gap ?? 0);
      if (both > 0) this.pace = mix(this.pace, both, 0.3);
      const since = now - (this.judged ?? 0);
      if (this.pace > 30 && since > 200) {
        // The time goes with the number of pixels. What the next pictures take says whether it was enough.
        if (!this.busy && this.scale < 0.6) this.busy = 1;
        else this.scale = Math.max(this.scale * clamp(Math.sqrt(AIM_MS / this.pace), 0.5, 0.9), 0.35);
        (this.judged = now), (this.pace = AIM_MS);
      } else if (this.pace < 18 && this.scale < 1 && since > 400) (this.judged = now), (this.scale = Math.min(this.scale * 1.06, 1));
      (this.before = now), (this.gap = gap);
    } else this.before = this.gap = undefined;
    const dense = Math.min(devicePixelRatio || 1, 2), sized = (share) => [canvas.clientWidth, canvas.clientHeight].map((v) => Math.max(Math.round(v * dense * share), 1));
    const [whole, size] = [sized(1), sized(moving ? this.scale : 1)];
    if (String(whole) !== String([canvas.width, canvas.height])) [canvas.width, canvas.height] = whole;
    if (String(size) === String(this.size)) return;
    // The coarse picture gives way slowly.
    if (!moving && this.size) this.leave();
    this.size = size;
    this.round = 0;
    const { gl } = this;
    for (const r of this.layers) gl.deleteRenderbuffer(r);
    for (const t of this.pictureLayers) if (t !== this.before_?.picture) gl.deleteTexture(t);
    for (const f of Object.values(this.frame)) gl.deleteFramebuffer(f);
    const samples = this.single ? 0 : Math.min(4, gl.getParameter(gl.MAX_SAMPLES));
    const layer = (format) => { const r = gl.createRenderbuffer(); gl.bindRenderbuffer(gl.RENDERBUFFER, r); gl.renderbufferStorageMultisample(gl.RENDERBUFFER, samples, format, ...size); return r; };
    const picture = (format) => { const t = this.texture(gl.LINEAR); gl.texStorage2D(gl.TEXTURE_2D, 1, format, ...size); return t; };
    const target = (attach) => { const f = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, f); attach(); return f; };
    const flat = (t) => target(() => gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, t, 0));
    const [colours, depths] = [layer(gl.RGBA8), layer(gl.DEPTH_COMPONENT24)], [fresh, first, sum, spare, mask, depth] = [picture(gl.RGBA8), picture(gl.RGBA8), picture(this.fine), picture(this.fine), picture(gl.R8), picture(gl.DEPTH_COMPONENT24)];
    for (const side of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, side, gl.NEAREST);
    this.frame = {
      scene: target(() => { gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.RENDERBUFFER, colours); gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, depths); }),
      fresh: flat(fresh), first: flat(first), sum: flat(sum), spare: flat(spare), mask: flat(mask),
      depth: target(() => gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, depth, 0)),
    };
    /** `first`: the last picture that was seen from the middle of its dots. */
    Object.assign(this, { fresh, first, sum, spare, mask, depth });
    [this.layers, this.pictureLayers] = [[colours, depths], [fresh, first, sum, spare, mask, depth]];
  }

  /** What is on the canvas now stays below the next pictures for a moment. */
  leave() {
    if (!this.sum || still.matches) return;
    if (this.before_) this.gl.deleteTexture(this.before_.picture);
    this.before_ = { picture: this.sum, begin: performance.now() };
  }

  /** How much of the light comes from below, and how much of the ground is seen. Both change with the eye alone, and never at once. */
  under() { return smooth(clamp((-this.above() - UNDER[0]) / (UNDER[1] - UNDER[0]), 0, 1)); }
  ground() { return clamp((this.above() + 0.06) * 6, 0, 1); }
  /** How high the eye stands in the room, as an angle. */
  above() { return this.bare ? Math.asin(clamp(v3.dot(directions(this.eye.turn, this.eye.tilt).back, this.bare[2]), -1, 1)) : this.eye.tilt; }
  /** One board is looked at alone, or null: then the room stands as the board does, or one that hangs upright would turn its back to the lamp. */
  alone_(board) {
    const plate = board === null ? null : this.plate(board);
    if (board === null && this.bare) this.bare = null, this.measures(this.framing());
    this.bare = board === null ? null : !plate || plate.lies ? ROOM_AXES : [plate.right, plate.up, plate.z];
    this.unlit();
  }
  accent() { return channels(ink("mark")); }

  /** One picture; from the second round on it is laid over those before. */
  draw(round, coarse = false) {
    const { gl, canvas, programs } = this;
    this.frames++;
    const [w, h] = this.size, section = this.section(), mends = this.mends && round > 0;
    this.mends = false;
    if (mends) round = 0;
    const lens = this.lens([((halton(round, 2) - 0.5) / w) * 2, ((halton(round, 3) - 0.5) / h) * 2]);
    this.light(coarse, section);

    const bind = (unit, target, texture) => (gl.activeTexture(gl.TEXTURE0 + unit), gl.bindTexture(target, texture), unit);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.frame.scene);
    gl.viewport(0, 0, w, h);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.disable(gl.DEPTH_TEST);
    gl.useProgram(programs.sky.p);
    gl.bindVertexArray(this.empty);
    gl.uniform3fv(programs.sky.at("above"), channels(ink("sky")));
    gl.uniform3fv(programs.sky.at("below"), channels(ink("ground")));
    gl.uniform1f(programs.sky.at("high"), h);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.enable(gl.DEPTH_TEST);
    if (this.ground() > 0) {
      const { p, at } = programs.table;
      gl.useProgram(p);
      gl.uniformMatrix4fv(at("lens"), false, lens.matrix);
      gl.uniform3fv(at("middle"), this.rig.table), gl.uniform3fv(at("across"), this.rig.room[0]), gl.uniform3fv(at("along"), this.rig.room[1]);
      gl.uniform1f(at("reach"), this.rig.reach);
      gl.uniform1i(at("lit"), bind(1, gl.TEXTURE_2D, this.table));
      gl.uniform1f(at("dark"), Number(ink("shadow")) * this.ground());
      // A line of a coarse picture is wider than a pixel of the canvas, and so much paler.
      gl.uniform1f(at("share"), w / canvas.width);
      gl.uniform1f(at("faint"), Number(ink("faint")) * this.ground());
      gl.uniform1f(at("square"), this.grid && !this.bare && this.scene.links.length > 1 ? this.square() : 0);
      gl.uniform3fv(at("line"), channels(ink("lines")));
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      gl.depthMask(false);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      gl.depthMask(true);
      gl.disable(gl.BLEND);
    }

    const { at } = programs.body;
    this.lit(programs.body);
    gl.uniform1i(at("looks"), coarse ? FEW : EDGE[1]);
    gl.uniformMatrix4fv(at("lens"), false, lens.matrix);
    gl.uniform3fv(at("eye"), lens.eye);
    gl.uniform1f(at("heat"), this.heat ? 1 : 0);
    gl.uniform3fv(at("ramp"), WARM.flatMap((c) => channels(c).map(linear)));
    gl.uniform4fv(at("section"), section);
    gl.uniform1i(at("open_"), this.cut ? 1 : 0);
    const glows = this.glows();
    gl.uniform4fv(at("glow"), Array.from({ length: GLOWS }, (_, i) => (glows[i] ? [...glows[i].at, 0.55] : [0, 0, 0, 0])).flat());
    gl.uniform3fv(at("hue"), Array.from({ length: GLOWS }, (_, i) => glows[i]?.hue ?? [0, 0, 0]).flat());
    gl.bindVertexArray(this.bodies);
    if (this.cut) gl.disable(gl.CULL_FACE);
    else gl.enable(gl.CULL_FACE);
    let board = null;
    const dress = (lot) => {
      gl.uniform4fv(at("tint"), lot.tint);
      gl.uniform3fv(at("shines"), this.through(lot.bodies[0]));
      gl.uniform4fv(at("mark"), [...lot.mark.slice(0, 3).map(linear), lot.mark[3]]);
      if (lot.board === board) return;
      board = lot.board;
      const b = this.scene.boards[board]?.model.board, own = this.boards[board];
      gl.uniform4f(at("board"), b?.width ?? 1, b?.height ?? 1, b?.margin ?? 0, b?.corner ?? 0);
      gl.uniform3fv(at("metal"), (b?.metal ?? [0, 0, 0]).map((v) => linear(v / 255)));
      for (const [unit, name, texture] of [[1, "topSide", own?.sides[0].texture], [2, "bottomSide", own?.sides[1].texture], [3, "warmth", this.heat ? own?.warmth : null], [4, "parts", own?.states]]) gl.uniform1i(at(name), bind(unit, gl.TEXTURE_2D, texture ?? this.blank));
    };
    this.each(at, (lot) => lot.here === 1, dress, this.nearest(lens.eye));
    if (this.alone) {
      // Of what fades one sees only its outermost surface, or it would grow darker with everything inside it.
      const fades = (lot) => lot.here < 1;
      gl.colorMask(false, false, false, false);
      this.each(at, fades);
      gl.colorMask(true, true, true, true);
      gl.depthFunc(gl.LEQUAL);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.CONSTANT_ALPHA, gl.ONE_MINUS_CONSTANT_ALPHA);
      gl.blendColor(0, 0, 0, FADED);
      this.each(at, fades, dress);
      gl.disable(gl.BLEND);
      gl.depthFunc(gl.LESS);
    }
    gl.disable(gl.CULL_FACE);
    this.flats(lens, glows);
    if (this.chosen.size) this.outline(lens, section);

    gl.disable(gl.DEPTH_TEST);
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, this.frame.scene);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, this.frame.fresh);
    gl.blitFramebuffer(0, 0, w, h, 0, 0, w, h, gl.COLOR_BUFFER_BIT, gl.NEAREST);
    gl.bindVertexArray(this.empty);
    if (mends) {
      const { p, at } = programs.mend;
      gl.useProgram(p);
      for (const [unit, name, texture] of [[1, "picture", this.sum], [2, "before", this.first], [3, "after", this.fresh]]) gl.uniform1i(at(name), bind(unit, gl.TEXTURE_2D, texture));
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.frame.spare);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      this.swaps("sum", "spare");
    } else {
      const over = this.single && coarse ? programs.smooth : programs.copy;
      gl.useProgram(over.p);
      gl.uniform1i(over.at("picture"), 1);
      gl.uniform2f(over.at("size"), w, h);
      bind(1, gl.TEXTURE_2D, this.fresh);
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.frame.sum);
      this.average(round, () => gl.drawArrays(gl.TRIANGLES, 0, 3));
    }
    if (!round) this.swaps("fresh", "first");
    bind(1, gl.TEXTURE_2D, this.sum);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.useProgram(programs.copy.p);
    gl.uniform1i(programs.copy.at("picture"), 1);
    gl.uniform2f(programs.copy.at("size"), canvas.width, canvas.height);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    if (!this.before_) return;
    const left = 1 - (performance.now() - this.before_.begin) / FADE_MS;
    if (left > 0) {
      bind(1, gl.TEXTURE_2D, this.before_.picture);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.CONSTANT_ALPHA, gl.ONE_MINUS_CONSTANT_ALPHA);
      gl.blendColor(0, 0, 0, smooth(left));
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.disable(gl.BLEND);
    } else {
      gl.deleteTexture(this.before_.picture);
      this.before_ = null;
    }
  }

  /** The squares on the ground are 1, 2 or 5 times a power of ten wide. */
  square() {
    this.square_ ??= [1, 2, 5, 10].map((x) => x * 10 ** Math.floor(Math.log10(this.frame_.far * LENS / 3))).find((x) => x >= (this.frame_.far * LENS) / 4) ?? 100;
    return this.square_;
  }

  /** Draws so that the result is the average of this round and those before. `mass`: how many pictures it is worth. */
  average(round, draw) {
    const { gl } = this;
    if (!round) this.mass = 0;
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.CONSTANT_ALPHA, gl.ONE_MINUS_CONSTANT_ALPHA);
    gl.blendColor(0, 0, 0, 1 / ++this.mass);
    draw();
    gl.disable(gl.BLEND);
  }
  swaps(a, b) { [this[a], this[b]] = [this[b], this[a]], ([this.frame[a], this.frame[b]] = [this.frame[b], this.frame[a]]); }

  each(at, which, more = () => {}, lots = this.lots()) {
    const { gl } = this;
    for (const lot of lots) {
      if (!which(lot)) continue;
      gl.uniform4fv(at("pose"), lot.matrix);
      more(lot);
      gl.drawArrays(gl.TRIANGLES, lot.first, lot.count);
    }
  }

  /** The ball in which shadows are worked out, and what is there without the room for arms: it goes with a machine that walks, and grows when an arm
   *  reaches beyond it. Were it always as narrow as it can be, each step of an arm would draw all shadows with other dots. */
  around() {
    const box = this.extent(), state = `${this.apart} ${this.hides}`;
    if (this.around_?.state !== state) this.around_ = { state, centre: v3.add(box.centre, this.walked, -1), tight: box.radius * 1.04 };
    const { tight } = this.around_, centre = v3.add(this.around_.centre, this.walked), wide = tight * (this.scene.links.length > 1 ? ARMS : 1);
    return { centre, tight, radius: Math.max(wide, Math.hypot(...v3.add(box.centre, centre, -1)) + box.radius * 1.04) };
  }

  /** How far everything goes back from a point, against the way `up`. */
  behind(up, from) {
    let far = 0;
    for (const lot of this.lots()) for (const b of lot.bodies) for (let i = 0; i < 8; i++) { const p = b.low.map((v, k) => ((i >> k) & 1 ? b.high[k] : v)); far = Math.max(far, -v3.dot(v3.add(lot.rows.map((r, k) => lot.at[k] + v3.dot(r, p)), from, -1), up)); }
    return far;
  }

  /** The lights and what they cannot reach: worked out again when a body has moved, not when only the eye has. */
  light(coarse, section) {
    const { gl } = this, under = this.under(), wanted = [under < 1, under > 0];
    this.shadeMaps(wanted[1] ? 2 * LIGHTS : LIGHTS);
    if (!this.baked) {
      const box = this.extent(), { centre, tight, radius } = this.around(), room = this.bare ?? ROOM_AXES, floor = this.goes >= 0 || this.scene.links.length > 1 ? Math.min(0, box.low[2]) : box.low[2];
      const all = lights(coarse ? 0.8 : 1, room), reach = 3.4 * tight, dot = (2 * reach) / TABLE_PIXELS;
      // Whatever moves on goes from dot to dot of a shadow and never in between, where its edge would run.
      const centres = all.toward.map((_, i) => ["side", "over"].reduce((at, name) => {
        const size = (2 * radius) / (this.shadeSize * all.fine[i]), along = v3.dot(centre, all[name][i]);
        return v3.add(at, all[name][i], Math.round(along / size) * size - along);
      }, centre));
      this.rig = { ...all, coarse, radius, soft: tight / radius, centre: centres, reach, room, table: this.bare && room !== ROOM_AXES ? v3.add(centre, room[2], -this.behind(room[2], centre) - 0.02) : [...[0, 1].map((k) => Math.round(centre[k] / dot) * dot), floor - 0.02] };
      this.baked = [false, false];
    }
    const sets = [0, 1].filter((i) => wanted[i] && !this.baked[i]);
    if (!sets.length) return;
    const { p, at } = this.programs.shade, { rig } = this;
    gl.useProgram(p);
    gl.bindVertexArray(this.bodies);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.target);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, null, 0);
    gl.enable(gl.DEPTH_TEST);
    gl.enable(gl.POLYGON_OFFSET_FILL);
    gl.polygonOffset(1.5, 3);
    gl.uniform1f(at("radius"), rig.radius);
    gl.uniform4fv(at("section"), section);
    for (const set of sets) {
      this.baked[set] = true;
      for (let i = set * LIGHTS; i < (set + 1) * LIGHTS; i++) {
        gl.framebufferTextureLayer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, this.shades.texture, 0, i);
        gl.clear(gl.DEPTH_BUFFER_BIT);
        gl.viewport(0, 0, this.shadeSize * rig.fine[i], this.shadeSize * rig.fine[i]);
        for (const name of ["centre", "side", "over", "toward"]) gl.uniform3fv(at(name), rig[name][i]);
        this.each(at, (lot) => lot.here === 1);
      }
    }
    gl.framebufferTextureLayer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, null, 0, 0);
    gl.disable(gl.POLYGON_OFFSET_FILL);
    if (!sets.includes(0)) return;
    const { at: on } = this.programs.tableLight;
    this.lit(this.programs.tableLight);
    gl.bindVertexArray(this.empty);
    gl.uniform1i(on("flat_"), 1);
    gl.uniform3fv(on("middle"), rig.table), gl.uniform3fv(on("across"), rig.room[0]), gl.uniform3fv(on("along"), rig.room[1]);
    gl.uniform1f(on("reach"), this.rig.reach);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.target);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.tableRaw, 0);
    gl.viewport(0, 0, TABLE_PIXELS, TABLE_PIXELS);
    gl.disable(gl.DEPTH_TEST);
    gl.uniform4fv(on("hides"), this.between());
    gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    const { p: mean, at: of } = this.programs.tableMean;
    gl.useProgram(mean);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.table, 0);
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.tableRaw);
    gl.uniform1i(of("lit"), 0);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }

  /** Where all bodies are in the picture of the shadows of each light above: the least and the greatest of both numbers, by the balls around them. */
  between() {
    const { rig } = this, balls = this.lots().filter((lot) => lot.here === 1).map((lot) => this.ball(lot));
    return Array.from({ length: LIGHTS }, (_, i) => {
      const [low, high] = [[1, 1], [0, 0]];
      for (const { middle, reach } of balls) ["side", "over"].forEach((name, k) => {
        const at = (v3.dot(v3.add(middle, rig.centre[i], -1), rig[name][i]) / rig.radius) * 0.5 + 0.5, half = (reach / rig.radius) * 0.5;
        (low[k] = Math.min(low[k], at - half)), (high[k] = Math.max(high[k], at + half));
      });
      return [...low, ...high];
    }).flat();
  }

  /** Starts a program that knows the lights. */
  lit({ p, at }) {
    const { gl, rig } = this;
    gl.useProgram(p);
    gl.uniform1f(at("radius"), rig.radius);
    gl.uniform1f(at("soft"), rig.soft);
    gl.uniform1f(at("grain"), (2 * rig.radius) / this.shadeSize);
    gl.uniform1f(at("under"), this.under());
    gl.uniform1fv(at("fine"), rig.fine);
    gl.uniform3fv(at("frame"), rig.room.flat());
    for (const name of ["centre", "side", "over", "toward"]) gl.uniform3fv(at(name), rig[name].flat());
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D_ARRAY, this.shades.texture);
    gl.uniform1i(at("shades"), 0);
  }

  /** What comes through a body of the lamps behind it. */
  through(b) {
    const out = [0, 0, 0];
    if (this.lenses.has(b.id) && this.apart < 0.1) for (const l of this.lamps.values()) if (l.lens === b) l.hue.forEach((v, k) => (out[k] += v));
    return out;
  }

  /** The lamps that shine at the moment, brightest first. A lid that is on has a hole for them, or a piece that shines in their place. */
  glows() {
    const all = [];
    for (const l of this.lamps.values()) {
      if (l.level < 0.05) continue;
      const p = this.placed(l.board, l.part, [l.at[0], l.at[1], l.at[2] + 0.2]);
      if (!p) continue;
      const { up } = p.item, axis = (k) => p.lot.rows.map((r) => r[k]), shut = this.apart < 0.1, lens = shut && !this.hidden.has(l.lens?.id) ? l.lens : null;
      if (lens) {
        const middle = [...lens.middle.slice(0, 2), up > 0 ? lens.high[2] + 0.3 : lens.low[2] - 0.3], half = (k) => (lens.high[k] - lens.low[k]) / 2;
        all.push({ at: v3.add(p.lot.at, forth(p.lot.rows, middle)), hue: l.hue, size: Math.max(l.size, 1.4 * Math.max(half(0), half(1))), axes: [0, 1].map((k) => axis(k).map((v) => v * half(k) * 0.7)), core: 0 });
        continue;
      }
      const over = this.lid[l.board] - p.own[2], size = Math.max(l.size, 1.5);
      all.push({ at: shut && over > 0 ? v3.add(p.at, axis(2), over + 0.3) : p.at, hue: l.hue, size, axes: [0, 1].map((k) => axis(k).map((v) => (v * l.size) / 2)), core: 0.8 });
    }
    return all.sort((a, b) => Math.max(...b.hue) - Math.max(...a.hue));
  }

  /** Displays and the shine of lamps add to what is there. */
  flats(lens, glows) {
    const { gl } = this, { p, at } = this.programs.flat;
    gl.useProgram(p);
    gl.bindVertexArray(this.empty);
    gl.uniformMatrix4fv(at("lens"), false, lens.matrix);
    gl.uniform1i(at("picture"), 1);
    gl.activeTexture(gl.TEXTURE1);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE);
    gl.depthMask(false);
    const draw = (corner, along, across) => { gl.uniform3fv(at("corner"), corner); gl.uniform3fv(at("along"), along); gl.uniform3fv(at("across"), across); gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4); };
    for (const s of this.screens.values()) {
      const o = this.placed(s.board, s.part, s.corner);
      if (!o) continue;
      const to = (dx, dy) => v3.add(this.placed(s.board, s.part, [s.corner[0] + dx, s.corner[1] + dy, s.corner[2]]).at, o.at, -1);
      gl.bindTexture(gl.TEXTURE_2D, s.texture);
      draw(o.at, to(s.lit[0], 0), to(0, s.lit[1]));
    }
    if (glows.length) this.halos(lens, glows);
    gl.depthMask(true);
    gl.disable(gl.BLEND);
  }

  halos(lens, glows) {
    const { gl } = this, { p, at } = this.programs.halo, [w, h] = this.size;
    gl.bindFramebuffer(gl.READ_FRAMEBUFFER, this.frame.scene);
    gl.bindFramebuffer(gl.DRAW_FRAMEBUFFER, this.frame.depth);
    gl.blitFramebuffer(0, 0, w, h, 0, 0, w, h, gl.DEPTH_BUFFER_BIT, gl.NEAREST);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.frame.scene);
    gl.useProgram(p);
    gl.uniformMatrix4fv(at("lens"), false, lens.matrix);
    gl.bindTexture(gl.TEXTURE_2D, this.depth);
    gl.uniform1i(at("depth"), 1);
    gl.uniform3fv(at("nearer"), lens.back.map((v) => v * 0.3));
    gl.disable(gl.DEPTH_TEST);
    for (const l of glows) {
      const far = 2.5 * l.size;
      gl.uniform4f(at("halo"), ...l.hue, l.core);
      gl.uniform3fv(at("middle"), l.at);
      for (const [name, v] of [["right", lens.right.map((v) => v * far)], ["up", lens.up.map((v) => v * far)], ["along", l.axes[0]], ["across", l.axes[1]]]) gl.uniform3fv(at(name), v);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
    }
    gl.enable(gl.DEPTH_TEST);
  }

  /** A line around what is chosen, also where something stands before it. */
  outline(lens, section) {
    const { gl, canvas } = this, { mask, outline } = this.programs;
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.frame.mask);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.disable(gl.DEPTH_TEST);
    gl.useProgram(mask.p);
    gl.uniformMatrix4fv(mask.at("lens"), false, lens.matrix);
    gl.uniform4fv(mask.at("section"), section);
    gl.bindVertexArray(this.bodies);
    for (const lot of this.lots()) {
      gl.uniform4fv(mask.at("pose"), lot.matrix);
      for (const b of lot.bodies) if (this.chosen.has(b.id)) gl.drawArrays(gl.TRIANGLES, b.first, b.count);
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.frame.scene);
    gl.useProgram(outline.p);
    gl.bindVertexArray(this.empty);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.mask);
    gl.uniform1i(outline.at("mask"), 1);
    gl.uniform1f(outline.at("wide"), (2.2 * canvas.width) / Math.max(canvas.clientWidth, 1));
    gl.uniform3fv(outline.at("accent"), this.accent());
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.disable(gl.BLEND);
  }

  // --- hands

  /** The ray under a point of the canvas. */
  ray(x, y) {
    const { eye, right, up, back, aspect } = this.lens(), [w, h] = [this.canvas.clientWidth, this.canvas.clientHeight];
    const [sx, sy] = [((2 * x) / w - 1) * LENS * aspect, (1 - (2 * y) / h - this.free().middle) * LENS];
    return { from: eye, to: v3.unit(right.map((v, k) => v * sx + up[k] * sy - back[k])), back };
  }
  /** What is seen at a point of the canvas, or within `wide` pixels of it: the body, and where on its link, metres; null for nothing. */
  pick(x, y, wide = 0) {
    let hit = this.hit(this.ray(x, y));
    for (let i = 0; !hit && wide && i < 8; i++) hit = this.hit(this.ray(x + wide * Math.cos(i * 0.785), y + wide * Math.sin(i * 0.785)));
    return hit;
  }
  hit({ from, to }) {
    const { floats } = this.shape, section = this.section();
    let [near, best] = [Infinity, null];
    for (const lot of this.lots()) {
      if (lot.here < 0.5) continue;
      const eye = back(lot.rows, v3.add(from, lot.at, -1)), way = back(lot.rows, to);
      for (const b of lot.bodies) {
        let [enter, leave] = [0, near];
        for (let k = 0; k < 3; k++) {
          const [a, c] = [(b.low[k] - eye[k]) / way[k], (b.high[k] - eye[k]) / way[k]];
          [enter, leave] = [Math.max(enter, Math.min(a, c)), Math.min(leave, Math.max(a, c))];
        }
        if (!(enter <= leave)) continue;
        for (let i = b.first, end = b.first + b.count; i < end; i += 3) {
          const o = (i * BYTES) / 4, n = BYTES / 4, ax = floats[o], ay = floats[o + 1], az = floats[o + 2];
          const ux = floats[o + n] - ax, uy = floats[o + n + 1] - ay, uz = floats[o + n + 2] - az, vx = floats[o + 2 * n] - ax, vy = floats[o + 2 * n + 1] - ay, vz = floats[o + 2 * n + 2] - az;
          const px = way[1] * vz - way[2] * vy, py = way[2] * vx - way[0] * vz, pz = way[0] * vy - way[1] * vx, size = ux * px + uy * py + uz * pz;
          if (Math.abs(size) < 1e-12) continue;
          const sx = eye[0] - ax, sy = eye[1] - ay, sz = eye[2] - az, alpha = (sx * px + sy * py + sz * pz) / size;
          if (alpha < 0 || alpha > 1) continue;
          const qx = sy * uz - sz * uy, qy = sz * ux - sx * uz, qz = sx * uy - sy * ux, beta = (way[0] * qx + way[1] * qy + way[2] * qz) / size;
          if (beta < 0 || alpha + beta > 1) continue;
          const t = (vx * qx + vy * qy + vz * qz) / size;
          if (!(t > 0 && t < near) || (this.cut && v3.dot(v3.add(from, to, t), section) > section[3])) continue;
          near = t;
          best = { body: b, link: b.link, part: b.part, board: b.board, point: filmMath.apply(b.pose, v3.add(eye, way, t)).map((v) => v / 1000), at: v3.add(from, to, t) };
        }
      }
    }
    return best;
  }
  /** Where a hand pulls to that holds something at `at`: in the plane through it, across the view. Millimetres. */
  reach(x, y, at) {
    const { from, to, back: way } = this.ray(x, y);
    return v3.add(from, to, v3.dot(v3.add(at, from, -1), way) / v3.dot(to, way));
  }
  /** Where a point of a link is now, millimetres. */
  on(link, point) { return filmMath.apply(this.poses[link], point.map((v) => v * 1000)); }

  controls() {
    const { canvas } = this, down = new Map();
    let [moved, wait, takes, began] = [0, 0, null, 0];
    const spot = (e) => { const box = canvas.getBoundingClientRect(); return [e.clientX - box.left, e.clientY - box.top]; };
    const change = (eye) => { this.motions.delete("eye"), (this.faced = null); this.eye = { ...this.eye, ...eye }; this.redraw(); };
    // A hand that turns brings the head back up.
    const turn = (dx, dy) => { const by = 3.4 / canvas.clientHeight; change({ roll: (this.eye.roll ?? 0) * Math.exp(-Math.hypot(dx, dy) * by * 4), turn: this.eye.turn - dx * by, tilt: clamp(this.eye.tilt + dy * by, -1.55, 1.55) }); };
    const slide = (dx, dy) => {
      const size = (2 * LENS * this.frame_.far * this.eye.near) / canvas.clientHeight, reach = 1.4 * this.extent().radius;
      change({ shift: [this.eye.shift[0] - dx * size, this.eye.shift[1] + dy * size].map((v) => clamp(v, -reach, reach)) });
    };
    const leave = () => { if (takes) (takes = null), this.tell.left(); };
    canvas.addEventListener("pointerdown", (e) => {
      if (e.button > 2) return;
      try { canvas.setPointerCapture(e.pointerId); } catch { /* a finger that is no more */ }
      down.set(e.pointerId, spot(e));
      this.tell.hovered(null);
      if (down.size > 1) return leave();
      [moved, began] = [0, performance.now()];
      if (e.button || e.shiftKey) return;
      const hit = this.pick(...spot(e), e.pointerType === "mouse" ? 0 : 8);
      if (hit && this.tell.takes(hit)) (takes = hit), this.tell.pulled(...spot(e));
    });
    canvas.addEventListener("pointermove", (e) => {
      const [now, before] = [spot(e), down.get(e.pointerId)];
      if (!before) {
        if (e.pointerType !== "mouse" || wait) return;
        wait = requestAnimationFrame(() => { wait = 0; if (!down.size) this.tell.hovered(this.pick(...now), ...now); });
        return;
      }
      const [dx, dy] = [now[0] - before[0], now[1] - before[1]];
      moved += Math.abs(dx) + Math.abs(dy);
      if (moved <= 4) return;
      down.set(e.pointerId, now);
      if (down.size > 1) {
        const [, other] = [...down].find(([id]) => id !== e.pointerId), gap = (a) => Math.hypot(a[0] - other[0], a[1] - other[1]);
        this.zoom(clamp(gap(before) / Math.max(gap(now), 1), 0.7, 1.4));
        slide(dx / 2, dy / 2);
      } else if (takes) this.tell.pulled(...now);
      else if (e.shiftKey || e.buttons & 6) slide(dx, dy);
      else turn(dx, dy);
    });
    const up = (e) => {
      if (!down.delete(e.pointerId)) return;
      leave();
      if (e.type === "pointerup" && moved <= 4 && !down.size && e.button === 0 && performance.now() - began < 400) this.tell.picked(this.pick(...spot(e), e.pointerType === "mouse" ? 4 : 14));
    };
    canvas.addEventListener("pointerup", up);
    canvas.addEventListener("pointercancel", up);
    canvas.addEventListener("pointerleave", () => this.tell.hovered(null));
    canvas.addEventListener("contextmenu", (e) => e.preventDefault());
    canvas.addEventListener("wheel", (e) => { e.preventDefault(); this.zoom(Math.exp(clamp(e.deltaY * (e.deltaMode ? 24 : 1), -120, 120) * (e.ctrlKey ? 0.006 : 0.0016))); }, { passive: false });
    canvas.addEventListener("keydown", (e) => {
      const step = canvas.clientHeight / 24;
      const keys = {
        ArrowLeft: () => turn(-step, 0), ArrowRight: () => turn(step, 0), ArrowUp: () => turn(0, -step), ArrowDown: () => turn(0, step),
        "+": () => this.zoom(0.88), "=": () => this.zoom(0.88), "-": () => this.zoom(1.14), Home: () => this.reset(), Escape: () => this.tell.picked(null),
      };
      if (e.ctrlKey || e.metaKey || e.altKey || !(e.key in keys)) return;
      e.preventDefault();
      keys[e.key]();
    });
  }
}


/** Where right, up and the eye are, for someone who has walked around the device
 *  by `turn` and looks down by `tilt`, with the head held level or leaning by `roll`. */
function directions(turn, tilt, roll = 0) {
  const back = [Math.sin(turn) * Math.cos(tilt), -Math.cos(turn) * Math.cos(tilt), Math.sin(tilt)];
  const level = [Math.cos(turn), Math.sin(turn), 0], right = roll ? v3.add(level.map((v) => v * Math.cos(roll)), v3.cross(back, level), Math.sin(roll)) : level;
  return { right, back, up: v3.cross(back, right) };
}

/** Numbers from 0 to 1 that fill the space between evenly, beginning in its
 *  middle. */
function halton(i, base) {
  let [f, r] = [1, 0];
  for (let k = i; k > 0; k = Math.floor(k / base)) r += (f /= base) * (k % base);
  return (r + 0.5) % 1;
}

/** The lamp and the room, and after them their mirror image for a look from below. `less`: how much of the room for their shadows is used; `axes`: of the room, in
 *  which they stand. */
function lights(less, axes) {
  const rig = { side: [], over: [], toward: [], fine: [] };
  for (const up of [1, -1]) {
    const add = (d, fine) => {
      const own = [d[0], d[1], up * d[2]], toward = v3.unit([0, 1, 2].map((k) => own.reduce((sum, v, i) => sum + v * axes[i][k], 0))), side = v3.unit(v3.cross(Math.abs(toward[2]) > 0.95 ? [0, 1, 0] : [0, 0, 1], toward));
      rig.side.push(side), rig.over.push(v3.cross(toward, side)), rig.toward.push(toward), rig.fine.push(fine * less);
    };
    add([-0.5, -0.42, 1], FINE[0]);
    for (let i = 0; i < ROOM; i++) {
      const z = 0.12 + (0.86 * (i + 0.5)) / ROOM, [angle, flat] = [2.39996 * i + 0.7, Math.sqrt(1 - z * z)];
      add([flat * Math.cos(angle), flat * Math.sin(angle), z], FINE[1]);
    }
  }
  return rig;
}
