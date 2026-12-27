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

/* What a search for the speed in the middle needs: where to, counted from the beginning, and which way. */
typedef struct {
    float far, way;
} course;

/* True: it reaches `speed`, and `w` is ready. False: it has to be searched for how fast it can get. */
static bool reaches(motion_way *w, motion_state from, float to, const motion_limits *l, float speed, course *c) {
    w->from = from;
    w->to = to;
    w->piece[3] = w->jerk[3] = 0;
    c->far = to - from.position;
    /* Behind the place where it could stop, or before it. */
    c->way = sign(c->far - over(w, 0, l));
    const float left = (c->far - over(w, c->way * speed, l)) * c->way;
    if (!(left >= 0))
        return false;
    w->piece[3] = left / speed;
    measure(w);
    return true;
}

static void halve(motion_way *w, const motion_limits *l, const course *c, float *low, float *high) {
    const float middle = (*low + *high) * 0.5f;
    if ((c->far - over(w, c->way * middle, l)) * c->way >= 0)
        *low = middle;
    else
        *high = middle;
}

static void finish(motion_way *w, const motion_limits *l, const course *c, float speed) {
    over(w, c->way * speed, l);
    measure(w);
}

/* Never faster than `speed` once it has slowed down to that. */
static void plan(motion_way *w, motion_state from, float to, const motion_limits *l, float speed) {
    course c;
    if (reaches(w, from, to, l, speed, &c))
        return;
    float low = 0, high = speed;
    for (int i = 0; i < HALVINGS; i++)
        halve(w, l, &c, &low, &high);
    finish(w, l, &c, low);
}

void motion_plan(motion_way *w, motion_state from, float to, const motion_limits *l) {
    plan(w, from, to, l, l->velocity);
}

void motion_together(motion_way *w, const motion_state *from, const float *to, const motion_limits *l, int joints) {
    motion_together_in(w, from, to, l, joints, 0);
}

void motion_together_in(motion_way *w, const motion_state *from, const float *to, const motion_limits *l, int joints,
                        float least) {
    motion_work work;
    motion_begin(&work, w, from, to, l, joints, least);
    while (motion_go_on(&work))
        ;
}

enum { EACH, ITS_SPEED, SLOWER, HOW_SLOW, READY };

void motion_begin(motion_work *k, motion_way *w, const motion_state *from, const float *to, const motion_limits *l,
                  int joints, float least) {
    *k = (motion_work){.w = w, .from = from, .to = to, .l = l, .joints = joints, .longest = least, .stage = EACH};
}

static void next(motion_work *k, uint8_t stage) {
    k->joint++;
    k->stage = stage;
    k->halvings = 0;
    if (k->joint == k->joints) {
        k->joint = 0;
        k->stage = stage == EACH ? SLOWER : READY;
    }
}

/* The fastest way of a joint is found, on which it gets as fast as `speed`. */
static void is_fastest(motion_work *k, motion_way *w, float speed) {
    /* Kept here until the second round, which needs no place of its own for it. */
    w->rounding = speed;
    if (w->seconds > k->longest)
        k->longest = w->seconds;
    next(k, EACH);
}

bool motion_go_on(motion_work *k) {
    const int i = k->joint;
    motion_way *w = &k->w[i];
    course c = {k->far, k->way};
    switch (k->stage) {
    case EACH:
        if (reaches(w, k->from[i], k->to[i], &k->l[i], k->l[i].velocity, &c)) {
            is_fastest(k, w, k->l[i].velocity);
            break;
        }
        k->far = c.far;
        k->way = c.way;
        k->low = 0;
        k->high = k->l[i].velocity;
        k->stage = ITS_SPEED;
        break;
    case ITS_SPEED:
        if (k->halvings++ < HALVINGS) {
            halve(w, &k->l[i], &c, &k->low, &k->high);
            break;
        }
        finish(w, &k->l[i], &c, k->low);
        is_fastest(k, w, k->low);
        break;
    case SLOWER:
        if (w->seconds >= k->longest || !(w->rounding > 0)) {
            measure(w);
            next(k, SLOWER);
            break;
        }
        k->low = 0;
        k->high = w->rounding;
        k->stage = HOW_SLOW;
        break;
    case HOW_SLOW:
        /* Below the speed that the fastest way reaches there is always a piece at that speed, so
         * that plan() has nothing to search for. */
        if (k->halvings++ < HALVINGS && k->high > 0) {
            const float middle = (k->low + k->high) * 0.5f;
            plan(w, k->from[i], k->to[i], &k->l[i], middle);
            if (w->seconds > k->longest)
                k->low = middle;
            else
                k->high = middle;
            break;
        }
        if (k->high > 0)
            plan(w, k->from[i], k->to[i], &k->l[i], k->high);
        else
            measure(w);
        next(k, SLOWER);
        break;
    }
    return k->stage != READY;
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
