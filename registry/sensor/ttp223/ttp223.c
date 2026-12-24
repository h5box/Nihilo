/* TDSEMIC TTP223-BA6-TD, after its sheet without a number or date, pages 2 to 4.
 *
 * OUT follows up to 60 ms after the finger, and a touch ends after 6 s even if the finger
 * stays: it then belongs to what the chip takes for normal, until it has gone. Estimates: 0.5 s
 * from the supply to the first measurement, and that a finger that is there in that moment is
 * no touch. How the electrode, C1 and the cover share the sensitivity is not modelled. */
#include "nh_model.h"

#define START_UP (500 * NH_MS)
#define LONGEST (6 * NH_S)
#define AMPS 7e-6 /* the most at 3 V */

typedef struct key {
    bool ready;
    bool finger;   /* as it was seen last */
    bool active;   /* a touch that lasts */
    bool turned;   /* of a switch: turned over an odd number of times */
    nh_time seen;  /* when the finger last came or went, and has not been answered, or NH_NEVER */
    nh_time until; /* the touch ends by itself, or NH_NEVER */
} key;

static bool is_switch(nh_part *p) {
    return nh_level(p, PIN_STG);
}

static void show(nh_part *p, const key *k) {
    bool on = is_switch(p) ? k->turned : k->active;
    nh_drive(p, PIN_OUT, on != nh_level(p, PIN_SLH) ? NH_HIGH : NH_LOW);
}

static nh_time answered(nh_part *p, const key *k) {
    double seconds = nh_stimulus(p, STIM_RESPONSE);
    if (k->seen == NH_NEVER)
        return NH_NEVER;
    return k->seen + (seconds > 0 ? (nh_time)((seconds < 1 ? seconds : 1) * (double)NH_S) : 0);
}

static void plan(nh_part *p, const key *k) {
    nh_time answer = answered(p, k);
    nh_wake_at(p, answer < k->until ? answer : k->until);
}

static void power(nh_part *p, void *state, bool on) {
    key *k = state;
    if (!on)
        return;
    k->seen = NH_NEVER;
    k->until = nh_now(p) + START_UP;
    nh_load(p, PIN_VDD, AMPS);
    show(p, k);
    plan(p, k);
}

static void wake(nh_part *p, void *state) {
    key *k = state;
    nh_time now = nh_now(p);
    if (k->until <= now) { /* the start is over, or the longest touch */
        k->until = NH_NEVER;
        k->active = false;
        if (!k->ready)
            k->finger = nh_stimulus(p, STIM_PRESSED) >= 0.5;
        k->ready = true;
    }
    if (answered(p, k) <= now) {
        k->seen = NH_NEVER;
        k->active = k->finger;
        k->turned ^= k->finger;
        k->until = k->finger ? now + LONGEST : NH_NEVER;
    }
    show(p, k);
    plan(p, k);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    key *k = state;
    bool finger = value >= 0.5;
    if (index != STIM_PRESSED || !k->ready || finger == k->finger)
        return;
    k->finger = finger;
    /* Gone again before anybody has noticed. */
    k->seen = k->seen == NH_NEVER && finger != k->active ? nh_now(p) : NH_NEVER;
    plan(p, k);
}

static void edge(nh_part *p, void *state, int pin, bool high) {
    (void)high;
    if (pin == PIN_SLH || pin == PIN_STG)
        show(p, state);
}

const nh_model ttp223 = {
    .name = "ttp223",
    .state_size = sizeof(key),
    .power = power,
    .wake = wake,
    .edge = edge,
    .stimulus = stimulus,
};
