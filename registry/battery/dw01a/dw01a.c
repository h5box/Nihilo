/* One-cell protector DW01A. */
#include "nh_model.h"

#define FULL 4.30
#define FULL_OVER 4.10
#define EMPTY 2.50
#define EMPTY_OVER 2.90
#define CURRENT 0.150 /* V at VM */
#define SHORT 1.36
#define FULL_SPREAD 0.05
#define EMPTY_SPREAD 0.1
#define CURRENT_SPREAD 0.02
#define STEP (100 * NH_US)
/* Delays in steps. */
enum { FULL_LATE = 1100, EMPTY_LATE = 550, CURRENT_LATE = 70, SHORT_LATE = 4 };

typedef struct guard {
    bool full, empty, over;
    uint16_t full_for, empty_for, over_for, short_for;
} guard;

/* Counts how long `seen` lasts; true when that is long enough. */
static bool lasts(uint16_t *count, bool seen, uint16_t steps) {
    *count = seen ? (uint16_t)(*count < steps ? *count + 1 : steps) : 0;
    return *count >= steps;
}

static void show(nh_part *p, const guard *g) {
    bool discharge = !g->empty && !g->over;
    nh_tune(p, ELEM_OD_UP_CLOSED, discharge);
    nh_tune(p, ELEM_OD_DOWN_CLOSED, !discharge);
    nh_tune(p, ELEM_OC_UP_CLOSED, !g->full);
    nh_tune(p, ELEM_OC_DOWN_CLOSED, g->full);
    nh_tune(p, ELEM_BACK_CLOSED, g->over);
}

static double away(double a, double b) {
    return a < b ? b - a : a - b;
}

/* Nothing is being counted, and somebody else says when a voltage has gone half the way to where that would begin. */
static bool can_rest(nh_part *p, const guard *g, double cell, double vm, double more) {
    if (g->full_for || g->empty_for || g->over_for || g->short_for)
        return false;
    double full = away(cell, (g->full ? FULL_OVER : FULL) + FULL_SPREAD * more),
           empty = away(cell, (g->empty ? EMPTY_OVER : EMPTY) + EMPTY_SPREAD * more),
           over = away(vm, CURRENT + CURRENT_SPREAD * more), at_cell = full < empty ? full : empty;
    return nh_call_when(p, PIN_VCC, at_cell / 2) && nh_call_when(p, PIN_VM, over / 2) &&
           nh_call_when(p, PIN_GND, (at_cell < over ? at_cell : over) / 2);
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    *(guard *)state = (guard){0};
    show(p, state);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void wake(nh_part *p, void *state) {
    guard *g = state, before = *g;
    double low = nh_volts(p, PIN_GND), cell = nh_volts(p, PIN_VCC) - low, vm = nh_volts(p, PIN_VM) - low,
           more = nh_stimulus(p, STIM_DEVIATION);
    if (lasts(&g->full_for, cell > FULL + FULL_SPREAD * more, FULL_LATE))
        g->full = true;
    else if (cell < FULL_OVER + FULL_SPREAD * more)
        g->full = false;
    if (lasts(&g->empty_for, cell < EMPTY + EMPTY_SPREAD * more, EMPTY_LATE))
        g->empty = true;
    else if (cell > EMPTY_OVER + EMPTY_SPREAD * more)
        g->empty = false;
    double limit = CURRENT + CURRENT_SPREAD * more;
    bool shorted = lasts(&g->short_for, !g->empty && vm > SHORT, SHORT_LATE);
    if (lasts(&g->over_for, !g->empty && !g->full && vm > limit, CURRENT_LATE) || shorted)
        g->over = true;
    else if (vm < limit)
        g->over = false;
    if (g->full != before.full || g->empty != before.empty || g->over != before.over)
        show(p, g);
    nh_wake_at(p, can_rest(p, g, cell, vm, more) ? NH_NEVER : nh_now(p) + STEP);
}

/* The deviation has changed. */
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    nh_wake_at(p, nh_now(p));
}

const nh_model dw01a = {
    .name = "dw01a",
    .state_size = sizeof(guard),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
