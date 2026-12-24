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

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    *(guard *)state = (guard){0};
    show(p, state);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void wake(nh_part *p, void *state) {
    guard *g = state, before = *g;
    /* Its ground is the minus of the cell, which is seldom that of the device. */
    double minus = nh_volts(p, PIN_GND), cell = nh_volts(p, PIN_VCC) - minus, vm = nh_volts(p, PIN_VM) - minus;
    double more = nh_stimulus(p, STIM_DEVIATION);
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
    nh_wake_at(p, nh_now(p) + STEP);
}

const nh_model dw01a = {
    .name = "dw01a",
    .state_size = sizeof(guard),
    .power = power,
    .wake = wake,
};
