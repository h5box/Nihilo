#include "attitude.h"

#include "check.h"

#define DEGREE 0.017453293f
/* At rest one gyroscope in three is wrong by more than a degree a second about each axis: that is the standard
 * deviation, says its datasheet, and names no most. check.h says by how much this program takes; here is room for its
 * warming up. */
#define WRONG ((CHECK_MOST + 2) * DEGREE)
#define UNKNOWN (5 * DEGREE) /* how uncertain that is as long as nobody has measured it */
#define WINDOW 0.5f          /* s */
#define LEARNS 6 /* windows of rest until the first number is believed: no hand is that even for three seconds */
/* What the filter believes, g2 s and rad2/s and rad2/s3: chosen with recorded walks of the duck and turns by a hand
 * before them. */
#define QUIET 1e-6f      /* how uncertain the weight is while nothing moves the duck */
#define MOVES 3e-5f      /* while something does: a hand also pulls */
#define JOLTS 1.5e-3f    /* and more for each g by which it is shaken */
#define GROWS_UP 1e-5f   /* what the gyroscope adds to the doubt about `up` */
#define GROWS_BIAS 1e-7f /* and its warming up to the doubt about its fault */

static attitude now;
static float up[3];                   /* in the axes of the board as the duck carries it */
static float bias[3];                 /* what the gyroscope says at rest, rad/s, same axes */
static bool known;                    /* also about the upright, where no weight tells it */
static float zero[3];                 /* what the weight is wrong by, g, same axes */
static float level[3][3];             /* from there to the axes of the duck */
static float low[6], high[6], sum[6]; /* of this half second: turning, then acceleration */
static float before[6];               /* the means of the last one */
static float span;                    /* how long it is already */
static int quiet;                     /* half seconds without a jolt, one after the other */
static float smooth[3], shaken;       /* the force without what is quick in it, and the square of that, g */
static float doubt[6][6]; /* covariance of what `up` lacks, as a turn about the three axes, and of what `bias` lacks */
static float lacks[6];    /* the same as this step finds it, before it is put right */
static bool begun;

/* The board stands upright: the sensor's z looks ahead, its x to the right, its y down. */
void attitude_axes(const float s[3], float d[3]) {
    d[0] = s[2], d[1] = -s[0], d[2] = -s[1];
}

static float dot(const float a[3], const float b[3]) {
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}
static float size(float x) {
    return x < 0 ? -x : x;
}

float root(float x) {
    return __builtin_sqrtf(x);
}

/* arc tangent for 0 <= x <= 1, to 0.001 degrees */
static float arc(float x) {
    float y = x * x;
    return x * (0.99997726f +
                y * (-0.33262347f + y * (0.19354346f + y * (-0.11643287f + y * (0.05265332f - y * 0.01172120f)))));
}
static float angle(float y, float x) {
    float ay = size(y), ax = size(x);
    if (ax + ay == 0)
        return 0;
    float a = ay <= ax ? arc(ay / ax) : 1.5707963f - arc(ax / ay);
    if (x < 0)
        a = 3.1415927f - a;
    return (y < 0 ? -a : a) / DEGREE;
}

static void one_long(float v[3]) {
    float n = root(dot(v, v));
    if (n < 1e-6f)
        v[0] = v[1] = 0, v[2] = n = 1;
    for (int i = 0; i < 3; i++)
        v[i] /= n;
}

/* The shortest turn that brings `from` upright. */
static void upright(const float from[3]) {
    float v0 = from[1], v1 = -from[0], c = from[2]; /* from x z, and from . z */
    float k = 1 / (1 + c);
    float m[3][3] = {{1 - k * v1 * v1, k * v0 * v1, v1}, {k * v0 * v1, 1 - k * v0 * v0, -v0}, {-v1, v0, c}};
    for (int i = 0; i < 3; i++)
        for (int j = 0; j < 3; j++)
            level[i][j] = m[i][j];
}

void attitude_start(const float up0[3], const float bias0[3]) {
    float u[3] = {up0[0], up0[1], up0[2]};
    /* Nobody mounts the board 25 degrees askew: such a number is none that somebody has set. */
    if (dot(u, u) < 0.5f || u[2] < 0.9f)
        u[0] = u[1] = 0, u[2] = 1;
    one_long(u);
    /* What LEVEL has found is partly a wrong zero of the sensor and partly how the board is built in, a degree or so
     * each, and one pose does not tell which. It matters when the duck turns on the spot: a wrong zero turns with it,
     * and the gyroscope averages it out. Half and half is never wrong by more than half. */
    for (int i = 0; i < 2; i++)
        u[i] -= zero[i] = u[i] / 2;
    one_long(u);
    upright(u);
    for (int i = 0; i < 3; i++)
        bias[i] = size(bias0[i]) < WRONG ? bias0[i] : 0;
    known = bias[0] != 0 || bias[1] != 0 || bias[2] != 0;
    for (int i = 0; i < 6; i++)
        for (int j = 0; j < 6; j++)
            doubt[i][j] = 0;
    for (int i = 0; i < 3; i++) {
        doubt[i][i] = 9 * DEGREE * DEGREE; /* one look at the weight, perhaps in a hand that moves */
        doubt[3 + i][3 + i] = known ? 0.1f * DEGREE * DEGREE : UNKNOWN * UNKNOWN;
    }
    shaken = span = 0;
    quiet = 0;
    begun = false;
}

/* One measurement: `h` times what is lacking is `seen`, give or take the root of `variance`. A Kalman filter's step for
 * one number. */
static void believe(const float h[6], float seen, float variance) {
    float ph[6], all = variance;
    for (int i = 0; i < 6; i++) {
        ph[i] = 0;
        for (int j = 0; j < 6; j++)
            ph[i] += doubt[i][j] * h[j];
    }
    for (int i = 0; i < 6; i++) {
        all += h[i] * ph[i];
        seen -= h[i] * lacks[i];
    }
    for (int i = 0; i < 6; i++) {
        lacks[i] += ph[i] / all * seen;
        for (int j = 0; j < 6; j++)
            doubt[i][j] -= ph[i] * ph[j] / all;
    }
}

/* With each step the doubt about the bias becomes doubt about `up`. `t`: how far the duck has turned. */
static void doubt_grows(const float t[3], float dt) {
    const float turn[3][3] = {{1, t[2], -t[1]}, {-t[2], 1, t[0]}, {t[1], -t[0], 1}};
    float half[6][6], after[6][6];
    for (int j = 0; j < 6; j++)
        for (int i = 0; i < 3; i++) {
            half[i][j] =
                turn[i][0] * doubt[0][j] + turn[i][1] * doubt[1][j] + turn[i][2] * doubt[2][j] - dt * doubt[3 + i][j];
            half[3 + i][j] = doubt[3 + i][j];
        }
    for (int i = 0; i < 6; i++)
        for (int j = 0; j < 3; j++) {
            after[i][j] =
                half[i][0] * turn[j][0] + half[i][1] * turn[j][1] + half[i][2] * turn[j][2] - dt * half[i][3 + j];
            after[i][3 + j] = half[i][3 + j];
        }
    for (int i = 0; i < 6; i++) {
        for (int j = 0; j < 6; j++)
            doubt[i][j] = (after[i][j] + after[j][i]) / 2;
        doubt[i][i] += (i < 3 ? GROWS_UP : GROWS_BIAS) * dt;
    }
}

/* Whether nothing shakes the duck, and what the gyroscope is wrong by about the upright, where no weight tells it.
 *
 * A hand that turns the duck slowly must not be taken for a fault of the sensor, however large that may be. A hand
 * trembles, and a duck on the floor does not: so the mean of a half second is believed only if meanwhile nothing
 * changed by more than the noise of the sensor, if the weight has not moved, and if that has lasted for three seconds;
 * or, once there is a number, if it has hardly changed or stays for ten seconds. */
static void look_for_rest(const float g[3], const float w[3], float dt) {
    float all[6] = {w[0], w[1], w[2], g[0], g[1], g[2]};
    if (span == 0)
        for (int i = 0; i < 6; i++)
            low[i] = high[i] = all[i], sum[i] = 0;
    bool rests = true;
    span += dt;
    for (int i = 0; i < 6; i++) {
        low[i] = all[i] < low[i] ? all[i] : low[i];
        high[i] = all[i] > high[i] ? all[i] : high[i];
        sum[i] += all[i] * dt;
        rests &= high[i] - low[i] < (i < 3 ? 0.8f * DEGREE : 0.02f);
    }
    if (!rests) {
        now.still = false;
        span = 0, quiet = 0;
        return;
    }
    if (span < WINDOW)
        return;
    float tilts = 0, spin = 0;
    for (int i = 0; i < 6; i++) {
        float mean = sum[i] / span;
        if (i >= 3)
            tilts += (mean - before[i]) * (mean - before[i]);
        else
            spin += mean * up[i];
        before[i] = mean;
    }
    quiet++;
    now.still = true;
    if (quiet > 1) {
        float off = spin - dot(bias, up);
        if (size(spin) > 1.74f * WRONG || root(tilts) / span > 0.3f * DEGREE)
            quiet = 1; /* it turns; when it leans, all three faults add up about the upright, to the root of three times
                          one */
        else if (known ? size(off) < 0.3f * DEGREE || quiet >= 20 : quiet >= LEARNS) {
            const float h[6] = {0, 0, 0, up[0], up[1], up[2]};
            believe(h, off, 0.1f * DEGREE * DEGREE);
            known = true;
        }
    }
    span = 0;
}

/* `up` follows the gyroscope from step to step and the weight in the long run; what lies between the two for long is
 * the fault of the gyroscope. How much one look at the weight counts is what a Kalman filter says: much at first and in
 * quiet, also while a hand turns the duck, for that the gyroscope sees as well; little while the steps shake it. */
void attitude_step(const float sensor_g[3], const float dps[3], float dt) {
    float g[3], w[3];
    attitude_axes(sensor_g, g);
    attitude_axes(dps, w);
    for (int i = 0; i < 3; i++)
        w[i] *= DEGREE, g[i] -= zero[i];
    if (!begun) {
        for (int i = 0; i < 3; i++)
            up[i] = smooth[i] = g[i];
        one_long(up);
        begun = true;
    }
    float t[3], quick[3], square = 0;
    for (int i = 0; i < 3; i++) {
        t[i] = (w[i] - bias[i]) * dt;
        quick[i] = g[i] - smooth[i];
        square += quick[i] * quick[i];
    }
    /* The smooth force turns with the duck, or a turn would count as a jolt. */
    float s[3] = {smooth[1] * t[2] - smooth[2] * t[1], smooth[2] * t[0] - smooth[0] * t[2],
                  smooth[0] * t[1] - smooth[1] * t[0]};
    for (int i = 0; i < 3; i++)
        smooth[i] += s[i] + quick[i] * dt / 0.25f;
    shaken = square > shaken ? square : shaken + (square - shaken) * dt;
    float jolts = root(shaken) - 0.004f, uncertain = (quiet ? QUIET : MOVES) + (jolts > 0 ? JOLTS * jolts : 0);

    doubt_grows(t, dt);
    for (int i = 0; i < 6; i++)
        lacks[i] = 0;
    look_for_rest(g, w, dt);
    const float h[3][6] = {{0, -up[2], up[1]}, {up[2], 0, -up[0]}, {-up[1], up[0], 0}};
    for (int i = 0; i < 3; i++)
        believe(h[i], g[i] - up[i], uncertain / dt);
    for (int i = 0; i < 3; i++) {
        bias[i] += lacks[3 + i];
        bias[i] = bias[i] > WRONG ? WRONG : bias[i] < -WRONG ? -WRONG : bias[i];
        t[i] += lacks[i];
    }
    /* up turns against the body: two terms of the series are enough for 2000 degrees a second at 250 Hz */
    float d[3] = {up[1] * t[2] - up[2] * t[1], up[2] * t[0] - up[0] * t[2], up[0] * t[1] - up[1] * t[0]};
    float dd[3] = {d[1] * t[2] - d[2] * t[1], d[2] * t[0] - d[0] * t[2], d[0] * t[1] - d[1] * t[0]};
    for (int i = 0; i < 3; i++)
        up[i] += d[i] + 0.5f * dd[i];
    one_long(up);

    for (int i = 0; i < 3; i++) {
        now.up[i] = dot(level[i], up);
        now.turning[i] = (dot(level[i], w) - dot(level[i], bias)) / DEGREE;
    }
    now.roll = angle(now.up[1], now.up[2]);
    now.pitch = angle(-now.up[0], root(now.up[1] * now.up[1] + now.up[2] * now.up[2]));
}

const attitude *attitude_now(void) {
    return &now;
}
bool attitude_bias(float bias0[3]) {
    for (int i = 0; i < 3; i++)
        bias0[i] = bias[i];
    return known;
}
