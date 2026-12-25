/* Four strips on a bar of aluminium: under a load two get longer and two get shorter. */
#include "nh_math.h"
#include "nh_model.h"

#include <math.h>

#define RANGE 3000.0     /* grams */
#define OHMS 1000.0      /* of each strip */
#define PER_VOLT 1e-3    /* V/V at the end of the range */
#define SAFE 1.5         /* of the range */
#define HIGHEST_VOLTS 10 /* that may feed it, and the lowest are 3 */
#define LOWEST_VOLTS 3
#define EVERY NH_S
/* Between two looks at what feeds it. Too many volts heat the strips, and they are glued to a bar of 32 g: what is over
 * sooner than that does nothing to them. */
#define LOOK (10 * NH_MS)
/* The data sheet has the creep after 3 minutes. That it fades with 60 s, so that 95 % of it are there by then, is an
 * estimate. */
#define CREEP_S 60.0

typedef struct bar {
    double given_way; /* share of the range */
    nh_time creeps;   /* the next step of that */
    bool told_load, told_volts, low;
} bar;

static void bend(nh_part *p, bar *b) {
    double share = nh_stimulus(p, STIM_LOAD) / RANGE, warm = (nh_stimulus(p, STIM_TEMPERATURE) - 25) / 10;
    double gain = (1 + 0.15 * nh_stimulus(p, STIM_GAIN_ERROR)) * (1 + 0.0005 * warm * nh_stimulus(p, STIM_GAIN_DRIFT));
    double curve = 4 * share * (1 - share) * 0.0005 * nh_stimulus(p, STIM_BEND);
    double x = PER_VOLT * (gain * (share + curve + b->given_way) + 0.1 * nh_stimulus(p, STIM_ZERO) +
                           0.002 * warm * nh_stimulus(p, STIM_ZERO_DRIFT));
    nh_tune(p, ELEM_A_OHMS, OHMS * (1 - x));
    nh_tune(p, ELEM_B_OHMS, OHMS * (1 + x));
    nh_tune(p, ELEM_C_OHMS, OHMS * (1 + x));
    nh_tune(p, ELEM_D_OHMS, OHMS * (1 - x));
    if (fabs(share) > SAFE && !b->told_load)
        nh_fault(p, "%.0f g on a bar for %.0f g: beyond %.0f g it stays bent", nh_stimulus(p, STIM_LOAD), RANGE,
                 SAFE * RANGE);
    b->told_load = fabs(share) > SAFE;
}

static void power(nh_part *p, void *state, bool on) {
    if (!on)
        return;
    bar *b = state;
    bend(p, b);
    b->creeps = nh_now(p) + EVERY;
    nh_wake_at(p, nh_now(p) + NH_MS);
}

static void give_way(nh_part *p, bar *b) {
    double most = nh_stimulus(p, STIM_LOAD) / RANGE * 0.0005 * nh_stimulus(p, STIM_CREEP) / (1 - nh_exp(-3));
    b->given_way += (most - b->given_way) * (1 - nh_exp(-(double)EVERY / (double)NH_S / CREEP_S));
    b->creeps += EVERY;
    bend(p, b);
}

static void wake(nh_part *p, void *state) {
    bar *b = state;
    double volts = fabs(nh_volts(p, PIN_RED) - nh_volts(p, PIN_BLACK));
    /* Off is allowed, and so is what a scale does that feeds it only now and then: too little counts when it is
     * seen twice, not on the way up or down. */
    bool low = volts > 0.5 && volts<LOWEST_VOLTS * 0.999, wrong = volts> HIGHEST_VOLTS * 1.001 || (low && b->low);
    if (wrong && !b->told_volts)
        nh_fault(p, "%.2f V feed it: it takes %d V to %d V", volts, LOWEST_VOLTS, HIGHEST_VOLTS);
    b->told_volts = wrong;
    b->low = low;
    if (nh_now(p) >= b->creeps)
        give_way(p, b);
    nh_wake_at(p, nh_now(p) + LOOK < b->creeps ? nh_now(p) + LOOK : b->creeps);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)index;
    (void)value;
    bend(p, state);
}

const nh_model weighing_bar = {
    .name = "weighing-bar", .state_size = sizeof(bar), .power = power, .wake = wake, .stimulus = stimulus};
