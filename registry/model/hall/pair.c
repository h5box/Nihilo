/* Two Hall latches in one case that watch their fields all the time, each with an open drain: a turning magnet gives
 * two waves a quarter apart, and which one leads tells the direction.
 *
 * Any part can use this model with pins VCC, OUT1 and OUT2, stimuli `field_one` and `field_two` in mT along the axes
 * of the two outputs, `threshold`, and the parameters of `hall.c`. With a field between the two points an output comes
 * on open. */
#include "points.h"

#define PAIR 2

static const int outs[PAIR] = {PIN_OUT1, PIN_OUT2};
static const int fields[PAIR] = {STIM_FIELD_ONE, STIM_FIELD_TWO};

typedef struct pair {
    bool awake;
    bool low[PAIR], coming[PAIR];
    nh_time due[PAIR]; /* when what is coming reaches the output */
} pair;

static void sleep_on(nh_part *p, const pair *s) {
    nh_wake_at(p, s->due[0] < s->due[1] ? s->due[0] : s->due[1]);
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_load(p, PIN_VCC, nh_param(p, PARAM_TAKES));
    nh_wake_at(p, nh_now(p) + ticks(nh_param(p, PARAM_STARTS)));
}

static void wake(nh_part *p, void *state) {
    pair *s = state;
    for (int i = 0; i < PAIR; i++) {
        if (!s->awake)
            s->coming[i] = answer(p, false, nh_stimulus(p, fields[i]));
        else if (s->due[i] > nh_now(p))
            continue;
        s->low[i] = s->coming[i];
        s->due[i] = NH_NEVER;
        nh_drive(p, outs[i], s->low[i] ? NH_LOW : NH_Z);
    }
    s->awake = true;
    sleep_on(p, s);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    pair *s = state;
    (void)index;
    (void)value;
    if (!s->awake)
        return;
    for (int i = 0; i < PAIR; i++) {
        bool low = answer(p, s->coming[i], nh_stimulus(p, fields[i]));
        if (low == s->coming[i])
            continue;
        /* A field that has gone again before the output knew of it leaves no trace. */
        s->coming[i] = low;
        s->due[i] = low == s->low[i] ? NH_NEVER : nh_now(p) + ticks(nh_param(p, PARAM_DELAY));
    }
    sleep_on(p, s);
}

const nh_model hall_pair_model = {
    .name = "hall-pair", .state_size = sizeof(pair), .power = power, .wake = wake, .stimulus = stimulus};
