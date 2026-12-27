/* A Hall switch for a battery: it looks at the field now and then, sleeps in between, and drives its output high and
 * low.
 *
 * Any part can use this model with pins VCC and OUT, stimuli `field` in mT and `threshold`, and these parameters
 * beside `either`, `starts`, `takes` and the points of `hall.c`:
 *
 *   period             from one look to the next
 *   high-near          number: 1 if the output is high near the magnet, 0 if it is low there
 *
 * What it takes is the mean over a period: the pulse of each look is too short to matter to anything but a capacitor.
 */
#include "points.h"

typedef struct sleeper {
    bool near;
} sleeper;

static void power(nh_part *p, void *state, bool on) {
    sleeper *s = state;
    s->near = false;
    if (!on)
        return;
    nh_load(p, PIN_VCC, nh_param(p, PARAM_TAKES));
    nh_wake_at(p, nh_now(p) + ticks(nh_param(p, PARAM_STARTS)));
}

static void wake(nh_part *p, void *state) {
    sleeper *s = state;
    s->near = answer(p, s->near, nh_stimulus(p, STIM_FIELD));
    nh_drive(p, PIN_OUT, s->near == (nh_param(p, PARAM_HIGH_NEAR) > 0) ? NH_HIGH : NH_LOW);
    nh_wake_at(p, nh_now(p) + ticks(nh_param(p, PARAM_PERIOD)));
}

const nh_model hall_sleeper_model = {
    .name = "hall-sleeper", .state_size = sizeof(sleeper), .power = power, .wake = wake};
