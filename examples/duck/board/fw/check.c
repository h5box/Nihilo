#include "check.h"

#define WINDOW 0.5f /* s */
#define WINDOWS 6   /* of rest, one after the other */
#define DRIFTS                                                                                                         \
    0.009f /* g: half a degree in three seconds is a sixth of a degree a second, more must not hide in the result */
#define OFF_BY                                                                                                         \
    0.985f /* cosine of 10 degrees: the zero of the weight may be off by one or two in each pose, a dead axis is by 90 \
            */
#define PATIENCE 30.0f /* s */
#define FAREWELL 60.0f

enum { IDLE, RESTS, TURNS };

static int doing, windows, turned;
static float spent, span;
static float low[6], high[6], sum[6], mean[6]; /* of this half second: force, then turning */
static float all[6], first[3];
static float force[3], rate[3];
static float was[3], turns_to[3]; /* up in the last pose, and where the gyroscope has turned it since */
static float before[3];           /* up in the last half second of rest */

static float dot(const float a[3], const float b[3]) {
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
}
static void cross(const float a[3], const float b[3], float c[3]) {
    c[0] = a[1] * b[2] - a[2] * b[1], c[1] = a[2] * b[0] - a[0] * b[2], c[2] = a[0] * b[1] - a[1] * b[0];
}
static float length(const float v[3]) {
    return __builtin_sqrtf(dot(v, v));
}

/* What rests feels 1 g in whatever pose: more or less is the error of the axis that looks up. Usual are 12 mg. */
static bool weighs(const float v[3]) {
    return length(v) > 1 - CHECK_MOST_G && length(v) < 1 + CHECK_MOST_G;
}

/* 1: another half second in which nothing moved by more than that; -1: it moved */
static int still(const float g[3], const float w[3], float dt, float most_g, float most_w) {
    float now[6] = {g[0], g[1], g[2], w[0], w[1], w[2]};
    if (span == 0)
        for (int i = 0; i < 6; i++)
            low[i] = high[i] = now[i], sum[i] = 0;
    span += dt;
    for (int i = 0; i < 6; i++) {
        low[i] = now[i] < low[i] ? now[i] : low[i];
        high[i] = now[i] > high[i] ? now[i] : high[i];
        sum[i] += now[i] * dt;
        if (high[i] - low[i] > (i < 3 ? most_g : most_w)) {
            span = 0;
            return -1;
        }
    }
    if (span < WINDOW)
        return 0;
    for (int i = 0; i < 6; i++)
        mean[i] = sum[i] / span;
    span = 0;
    return 1;
}

static void begin(int what) {
    doing = what;
    windows = turned = 0;
    spent = span = 0;
}
void check_rest(void) {
    begin(RESTS);
}
void check_turns(void) {
    begin(TURNS);
    for (int i = 0; i < 3; i++)
        was[i] = turns_to[i] = before[i] = force[i] / length(force);
}

static check_event rested(void) {
    for (int i = 0; i < 6; i++)
        all[i] = windows ? all[i] + mean[i] : mean[i];
    if (!windows)
        for (int i = 0; i < 3; i++)
            first[i] = mean[i];
    windows++;
    for (int i = 0; i < 3; i++)
        if (mean[i] - first[i] > DRIFTS || first[i] - mean[i] > DRIFTS) {
            windows = 0; /* slowly, but it moves */
            return CHECK_NOTHING;
        }
    if (windows < WINDOWS)
        return CHECK_NOTHING;
    doing = IDLE;
    bool good = true;
    for (int i = 0; i < 3; i++) {
        force[i] = all[i] / WINDOWS, rate[i] = all[3 + i] / WINDOWS;
        good &= rate[i] < 1.05f * CHECK_MOST && rate[i] > -1.05f * CHECK_MOST;
    }
    return good && weighs(force) ? CHECK_RESTED : CHECK_BAD;
}

static check_event posed(void) {
    float up[3], about[3];
    for (int i = 0; i < 3; i++)
        up[i] = mean[i] / length(mean);
    bool same = dot(up, before) > 0.9994f; /* 2 degrees: a slow hand is no rest */
    for (int i = 0; i < 3; i++)
        before[i] = up[i];
    if (!same)
        return CHECK_NOTHING;
    bool far = dot(was, up) < 0.5f, right = weighs(mean) && dot(turns_to, up) / length(turns_to) > OFF_BY;
    if (far && !right) {
        doing = IDLE;
        return CHECK_BAD;
    }
    cross(was, up, about);
    for (int i = 0; i < 3; i++)
        turns_to[i] = up[i]; /* what adds up while it lies there is no turn */
    if (!far)
        return CHECK_NOTHING;
    for (int i = 0; i < 3; i++) {
        was[i] = up[i];
        if (about[i] > 0.8f || about[i] < -0.8f)
            turned |= 1 << i;
    }
    spent = 0;
    if (turned != 7)
        return CHECK_TURNED;
    doing = IDLE;
    return CHECK_ALL_TURNED;
}

check_event check_step(const float g[3], const float dps[3], float dt) {
    if (doing == IDLE)
        return CHECK_NOTHING;
    spent += dt;
    if (doing == RESTS) {
        int s = still(g, dps, dt, 0.03f, 0.8f); /* no hand is that quiet */
        if (s < 0)
            windows = 0;
        check_event e = s > 0 ? rested() : CHECK_NOTHING;
        if (e == CHECK_NOTHING && spent > PATIENCE) {
            doing = IDLE;
            return CHECK_MOVED;
        }
        return e;
    }
    float w[3], d[3], dd[3];
    for (int i = 0; i < 3; i++)
        w[i] = (dps[i] - rate[i]) * 0.017453293f * dt;
    cross(turns_to, w, d); /* what is fixed in the room turns against the board */
    cross(d, w, dd);
    for (int i = 0; i < 3; i++)
        turns_to[i] += d[i] + 0.5f * dd[i];
    int s = still(g, dps, dt, 0.15f, 8); /* perhaps in a hand */
    if (s > 0)
        return posed();
    if (spent > FAREWELL)
        doing = IDLE;
    return CHECK_NOTHING;
}

const float *check_force(void) {
    return force;
}
const float *check_rate(void) {
    return rate;
}
