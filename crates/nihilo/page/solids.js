// Poses and simple solids, for whoever draws links. Metres, radians, z up.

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

export { filmMath, filmSolid };
