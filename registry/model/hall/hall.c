/* A Hall switch that watches the field all the time: its open drain pulls low once the field through the chip is
 * stronger than the operate point, and lets go when it is weaker than the release point.
 *
 * Any part can use this model with pins VCC and OUT, stimuli `field` in mT (positive: a south pole at the marked side)
 * and `threshold`, and these parameters, fields in mT:
 *
 *   either             number: 1 if both poles count alike
 *   operate-least operate operate-most, release-least release release-most
 *                      the range in which the points of one piece lie; `least` belongs to the most sensitive piece, so
 *                      that `release-least` of a latch lies closest to zero
 *   delay              from the field to the output
 *   starts             time after its supply has come until the output is valid; until then it is open
 *   takes              supply current
 *
 * With a field between the two points it comes on as the stimulus `begins` says, or low if there is none. */
#include "points.h"

typedef struct hall {
    bool awake, low;
    bool coming; /* what reaches the output when the part wakes */
} hall;

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (!on)
        return;
    nh_load(p, PIN_VCC, nh_param(p, PARAM_TAKES));
    nh_wake_at(p, nh_now(p) + ticks(nh_param(p, PARAM_STARTS)));
}

static void wake(nh_part *p, void *state) {
    hall *h = state;
    if (!h->awake) {
        bool begins = true;
#ifdef STIM_BEGINS
        begins = nh_stimulus(p, STIM_BEGINS) >= 0.5;
#endif
        h->awake = true;
        h->low = answer(p, begins, nh_stimulus(p, STIM_FIELD));
    } else {
        h->low = h->coming;
    }
    h->coming = h->low;
    nh_drive(p, PIN_OUT, h->low ? NH_LOW : NH_Z);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    hall *h = state;
    (void)index;
    (void)value;
    if (!h->awake)
        return;
    bool low = answer(p, h->coming, nh_stimulus(p, STIM_FIELD));
    if (low == h->coming)
        return;
    /* A field that has gone again before the output knew of it leaves no trace. */
    h->coming = low;
    nh_wake_at(p, low == h->low ? NH_NEVER : nh_now(p) + ticks(nh_param(p, PARAM_DELAY)));
}

const nh_model hall_model = {
    .name = "hall", .state_size = sizeof(hall), .power = power, .wake = wake, .stimulus = stimulus};
