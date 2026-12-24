#include "motion.h"

#include "../foc/foc.h"

/* Halvings: as many as single precision has digits, and some. */
enum { HALVINGS = 28 };

static float sign(float x) {
    return x < 0 ? -1.0f : 1.0f;
}

/* Places are counted from where the way begins: single precision is finest around 0. */
static motion_state start(motion_state s) {
    s.position = 0;
    return s;
}

static motion_state after(motion_state s, float jerk, float t) {
    const float half = t * t * 0.5f;
    return (motion_state){
        s.position + s.velocity * t + s.acceleration * half + jerk * half * t * (1.0f / 3.0f),
        s.velocity + s.acceleration * t + jerk * half,
        s.acceleration + jerk * t,
    };
}

/* From a speed and an acceleration to another speed without acceleration, in three pieces: change
 * the acceleration, keep it, take it back. Returns where that ends. */
static motion_state change(motion_state s, float speed, const motion_limits *l, float *piece, float *jerk) {
    const float j = l->jerk, a = s.acceleration;
    /* The speed at which it would come out if it only took back what acceleration it has. */
    const float anyway = s.velocity + a * foc_abs(a) / (2.0f * j);
    const float way = sign(speed - anyway), gain = way * (speed - s.velocity);
    const float highest = foc_sqrt(foc_clamp(j * gain + a * a * 0.5f, 0.0f, 1e30f));
    const float most = highest < l->acceleration ? highest : l->acceleration;
    const float first = way * most - a;
    jerk[0] = first < 0 ? -j : j;
    piece[0] = foc_abs(first) / j;
    jerk[1] = 0;
    piece[1] = 0;
    if (highest > most) {
        const float by_ramps =
            way * (jerk[0] < 0 ? a * a - most * most : most * most - a * a) / (2.0f * j) + most * most / (2.0f * j);
        const float rest = (gain - by_ramps) / most;
        piece[1] = rest > 0 ? rest : 0;
    }
    jerk[2] = -way * j;
    piece[2] = most / j;
    for (int i = 0; i < 3; i++)
        s = after(s, jerk[i], piece[i]);
    s.velocity = speed;
    s.acceleration = 0;
    return s;
}

/* By way of this speed and without staying at it: where it ends. */
static float over(motion_way *w, float speed, const motion_limits *l) {
    const motion_state top = change(start(w->from), speed, l, w->piece, w->jerk);
    return change(top, 0, l, w->piece + 4, w->jerk + 4).position;
}

/* The way as motion_at() goes it, with its rounding. */
static void measure(motion_way *w) {
    motion_state s = start(w->from);
    w->seconds = 0;
    for (int i = 0; i < 7; i++) {
        s = after(s, w->jerk[i], w->piece[i]);
        w->seconds += w->piece[i];
    }
    w->rounding = w->to - w->from.position - s.position;
}

/* Never faster than `speed` once it has slowed down to that. Returns how fast it goes in the middle. */
static float plan(motion_way *w, motion_state from, float to, const motion_limits *l, float speed) {
    w->from = from;
    w->to = to;
    w->piece[3] = w->jerk[3] = 0;
    const float far = to - from.position;
    /* Behind the place where it could stop, or before it. */
    const float way = sign(far - over(w, 0, l));
    const float left = (far - over(w, way * speed, l)) * way;
    if (left >= 0) {
        w->piece[3] = left / speed;
        measure(w);
        return speed;
    }
    float low = 0, high = speed;
    for (int i = 0; i < HALVINGS; i++) {
        const float middle = (low + high) * 0.5f;
        if ((far - over(w, way * middle, l)) * way >= 0)
            low = middle;
        else
            high = middle;
    }
    over(w, way * low, l);
    measure(w);
    return low;
}

void motion_plan(motion_way *w, motion_state from, float to, const motion_limits *l) {
    plan(w, from, to, l, l->velocity);
}

void motion_together(motion_way *w, const motion_state *from, const float *to, const motion_limits *l, int joints) {
    float longest = 0;
    for (int i = 0; i < joints; i++) {
        /* Kept here until the second round, which needs no place of its own for it. */
        w[i].rounding = plan(&w[i], from[i], to[i], &l[i], l[i].velocity);
        if (w[i].seconds > longest)
            longest = w[i].seconds;
    }
    for (int i = 0; i < joints; i++) {
        if (w[i].seconds >= longest) {
            measure(&w[i]);
            continue;
        }
        /* Below the speed that the fastest way reaches there is always a piece at that speed, so
         * that plan() has nothing to search for. */
        float low = 0, high = w[i].rounding;
        for (int k = 0; k < HALVINGS && high > 0; k++) {
            const float middle = (low + high) * 0.5f;
            plan(&w[i], from[i], to[i], &l[i], middle);
            if (w[i].seconds > longest)
                low = middle;
            else
                high = middle;
        }
        if (high > 0)
            plan(&w[i], from[i], to[i], &l[i], high);
        else
            measure(&w[i]);
    }
}

void motion_stop(motion_way *w, motion_state from, const motion_limits *l) {
    w->from = from;
    w->to = from.position + change(start(from), 0, l, w->piece, w->jerk).position;
    for (int i = 3; i < 7; i++)
        w->piece[i] = w->jerk[i] = 0;
    measure(w);
}

motion_state motion_at(const motion_way *w, float seconds) {
    if (seconds >= w->seconds)
        return (motion_state){w->to, 0, 0};
    if (seconds <= 0)
        return w->from;
    motion_state s = start(w->from);
    float left = seconds;
    for (int i = 0; i < 7; i++) {
        const float t = left < w->piece[i] ? left : w->piece[i];
        s = after(s, w->jerk[i], t);
        left -= t;
        if (left <= 0)
            break;
    }
    s.position += w->from.position + w->rounding * (seconds / w->seconds);
    return s;
}
