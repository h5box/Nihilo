/* Lines, each with a ramp at its beginning and its end, joined where the corner allows it. tick() draws them step by
 * step. */
#include "board.h"
#include "hal.h"
#include "hal_timer.h"
#include "printer.h"

/* A pulley of 20 teeth of 2 mm, a lead screw of 8 mm, a gear of 8 mm a turn: 200 steps of 16 parts to a turn. */
static const float STEPS[AXES] = {80, 80, 400, 400};
static const float FASTEST[AXES] = {200, 200, 12, 40};
static const float RAMP[AXES] = {1500, 1500, 100, 2000}; /* mm/s2 */
/* By how much an axis may change its speed at once. */
static const float JUMP[AXES] = {8, 8, 0.4f, 3};
static const hal_pin STEP[AXES] = {BOARD_X_STEP, BOARD_Y_STEP, BOARD_Z_STEP, BOARD_E_STEP};
static const hal_pin DIR[AXES] = {BOARD_X_DIR, BOARD_Y_DIR, BOARD_Z_DIR, BOARD_E_DIR};
static const hal_pin STOP[3] = {BOARD_X_STOP, BOARD_Y_STOP, BOARD_Z_STOP};

enum { LINES = 16, TICK_HZ = 40000 };

typedef struct line {
    int32_t steps[AXES]; /* with their sign */
    float length, speed, ramp;
    float slope[AXES];    /* millimetres of the axis for one of the line */
    volatile float enter; /* no faster than this at its beginning */
} line;

static line lines[LINES];
static volatile unsigned first, last; /* tick() moves `first`, main() `last` */
static volatile int32_t at[AXES];     /* steps */
static int32_t planned[AXES];
static volatile bool ticking;
static int seeks = -1;
static volatile bool found;

/* Of tick() */
static float speed, along;
static int32_t done[AXES];
static bool begun;

static float root(float x) {
    return __builtin_sqrtf(x);
}
static float size(float x) {
    return x < 0 ? -x : x;
}

static void tick(void *context) {
    (void)context;
    unsigned here = first;
    if (here == last) {
        speed = 0;
        ticking = false;
        hal_every(0, tick, NULL);
        return;
    }
    line *l = &lines[here % LINES];
    if (!begun) {
        for (int i = 0; i < AXES; i++) {
            done[i] = 0;
            if (l->steps[i])
                hal_pin_write(DIR[i], l->steps[i] > 0);
        }
        begun = true;
        return; /* the direction stands before the first step */
    }
    if (seeks >= 0 && !hal_pin_read(STOP[seeks])) {
        found = true;
        first = last;
        begun = false;
        along = speed = 0;
        return;
    }
    float leaves = here + 1 == last ? 0 : lines[(here + 1) % LINES].enter;
    float left = l->length - along;
    float gain = l->ramp / TICK_HZ;
    if (speed * speed - leaves * leaves >= 2 * l->ramp * left)
        speed -= gain;
    else if (speed < l->speed)
        speed = speed + gain < l->speed ? speed + gain : l->speed;
    else
        speed -= speed - l->speed < gain ? speed - l->speed : gain;
    /* It never quite stands before the end. */
    if (speed < gain)
        speed = gain;
    along += speed / TICK_HZ;
    bool over = along >= l->length;
    float share = over ? 1 : along / l->length;
    uint32_t moves = 0;
    for (int i = 0; i < AXES; i++) {
        int32_t all = l->steps[i] < 0 ? -l->steps[i] : l->steps[i];
        if (done[i] < all && (float)all * share >= (float)done[i] + 0.5f) {
            hal_pin_write(STEP[i], true);
            moves |= 1u << i;
            done[i]++;
            at[i] += l->steps[i] > 0 ? 1 : -1;
        }
        if (done[i] < all)
            over = over && (float)all * share < (float)done[i] + 0.5f;
    }
    if (over) {
        along -= l->length;
        if (along < 0)
            along = 0;
        begun = false;
        first = here + 1;
    }
    /* The calculation above is longer than the 100 ns that the driver wants to see. */
    for (int i = 0; i < AXES; i++)
        if (moves & 1u << i)
            hal_pin_write(STEP[i], false);
}

void motion_init(void) {
    for (int i = 0; i < AXES; i++) {
        hal_pin_write(STEP[i], false);
        hal_pin_write(DIR[i], false);
        hal_pin_mode(STEP[i], HAL_OUT);
        hal_pin_mode(DIR[i], HAL_OUT);
    }
}

bool motion_moves(void) {
    return first != last || ticking;
}

void motion_finish(void) {
    while (motion_moves() && !failed())
        serve();
}

void motion_abort(void) {
    hal_every(0, tick, NULL);
    first = last;
    begun = ticking = false;
    along = speed = 0;
    for (int i = 0; i < AXES; i++)
        planned[i] = at[i];
}

float motion_where(int axis) {
    return (float)at[axis] / STEPS[axis];
}

void motion_set(int axis, float where) {
    motion_finish();
    at[axis] = planned[axis] = (int32_t)(where * STEPS[axis] + (where < 0 ? -0.5f : 0.5f));
}

/* How fast one may go around the corner between two lines. */
static float corner(const line *a, const line *b) {
    float v = a->speed < b->speed ? a->speed : b->speed;
    for (int i = 0; i < AXES; i++) {
        float turn = size(a->slope[i] - b->slope[i]);
        if (turn * v > JUMP[i])
            v = JUMP[i] / turn;
    }
    return v;
}

void motion_line(const float to[AXES], float wanted) {
    while (last - first >= LINES - 1 && !failed())
        serve();
    if (failed())
        return;
    line *l = &lines[last % LINES];
    float way[AXES], square = 0;
    for (int i = 0; i < AXES; i++) {
        int32_t goal = (int32_t)(to[i] * STEPS[i] + (to[i] < 0 ? -0.5f : 0.5f));
        l->steps[i] = goal - planned[i];
        way[i] = (float)l->steps[i] / STEPS[i];
        if (i != E)
            square += way[i] * way[i];
    }
    if (square == 0)
        square = way[E] * way[E];
    if (square == 0)
        return;
    l->length = root(square);
    l->speed = wanted;
    l->ramp = RAMP[X];
    for (int i = 0; i < AXES; i++) {
        l->slope[i] = way[i] / l->length;
        float s = size(l->slope[i]);
        if (s * l->speed > FASTEST[i])
            l->speed = FASTEST[i] / s;
        if (s * l->ramp > RAMP[i])
            l->ramp = RAMP[i] / s;
        planned[i] += l->steps[i];
    }
    /* Alone it begins from nothing. Behind another it may come around the corner, if it can still stop at its end; and
     * the lines before it may then be faster at their ends, too. From the last to the first, so that what tick() reads
     * is always something that it can brake from. */
    l->enter = 0;
    unsigned now = last;
    if (now != first) {
        const line *before = &lines[(now - 1) % LINES];
        float most = corner(before, l), stops = root(2 * l->ramp * l->length);
        l->enter = most < stops ? most : stops;
    }
    last = now + 1;
    for (unsigned i = now; i != first && i - 1 != first; i--) {
        line *b = &lines[(i - 1) % LINES];
        const line *a = &lines[(i - 2) % LINES];
        float most = corner(a, b),
              stops = root(lines[i % LINES].enter * lines[i % LINES].enter + 2 * b->ramp * b->length);
        b->enter = most < stops ? most : stops;
    }
    if (!ticking) {
        ticking = true;
        hal_every(TICK_HZ, tick, NULL);
    }
}

bool motion_seek(int axis, float far, float wanted) {
    motion_finish();
    float to[AXES];
    for (int i = 0; i < AXES; i++)
        to[i] = (float)planned[i] / STEPS[i];
    to[axis] += far;
    found = false;
    seeks = axis;
    motion_line(to, wanted);
    motion_finish();
    seeks = -1;
    planned[axis] = at[axis];
    return found;
}
