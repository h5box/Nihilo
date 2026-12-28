/* 5 V until it is asked for, 1 V then, and 0.17 V more in the minutes after: 63 % of that in the first one.
 * Four lines are high while all is well. What it does without one of them looks the same in the first second. */
#include "nh_model.h"
#include <math.h>

#define STEP (5 * NH_MS)
#define TURN 6.283185307179586

typedef struct brake {
    nh_time asked;
    double celsius;
    bool rests; /* it was too hot and waits until it is cool */
} brake;

static double told(nh_part *p, brake *b, double seconds) {
    double volts = 1 + 0.17 * (1 - exp(-seconds / 60));
    /* Lets go when what a capacitor has kept is gone. */
    if (nh_volts(p, PIN_TIMER) < 2.5)
        volts = 4;
    /* Is not cooled: by 10 C hotter each second until its protection lets go at 60 C, and back below 40 C. */
    bool hot = nh_volts(p, PIN_COOL) < 2.5;
    b->celsius += (hot && !b->rests ? 10 : b->celsius > 25 ? -10 : 0) * ((double)STEP / (double)NH_S);
    b->rests = b->celsius > (b->rests ? 40 : 60);
    if (b->rests)
        volts = 4;
    /* Swings by 0.5 V every 3 s around 1.5 V, and never comes to the limit. */
    if (nh_volts(p, PIN_SWING) < 2.5)
        volts = 1.5 - 0.5 * cos(TURN * seconds / 3);
    /* Creeps ten times as fast, and does not stop. */
    if (nh_volts(p, PIN_AWAY) < 2.5)
        volts = 1 + 0.028 * seconds;
    return volts;
}

static void wake(nh_part *p, void *state) {
    brake *b = state;
    nh_tune(p, ELEM_SAYS_VOLTS, told(p, b, (double)(nh_now(p) - b->asked) / (double)NH_S));
    nh_tell(p, NH_TEMPERATURE, b->celsius);
    nh_wake_at(p, nh_now(p) + STEP);
}

static void power(nh_part *p, void *state, bool on) {
    brake *b = state;
    if (on) {
        b->celsius = 25;
        nh_tell(p, NH_TEMPERATURE, b->celsius);
    }
}

static void stimulus(nh_part *p, void *state, int which, double value) {
    brake *b = state;
    if (which == STIM_ASKED && value > 0) {
        b->asked = nh_now(p);
        wake(p, state);
    }
}

const nh_model brake_model = {
    .name = "brake", .state_size = sizeof(brake), .power = power, .stimulus = stimulus, .wake = wake};
