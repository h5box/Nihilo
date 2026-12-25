/* An adapter that gives up when too much is taken and tries again a second later, as switching power supplies do. */
#include "nh_model.h"

#define MOST 7.5         /* ampere: 150 % of its 5 A, the upper end of what such supplies bear, estimate */
#define LOOK (5 * NH_MS) /* too much at two looks one after the other: it gives up after 5 to 10 ms, estimate */
#define PAUSE (1000 * NH_MS)

typedef struct {
    nh_time again; /* when it tries once more */
    uint8_t much;  /* too much at the last look */
    uint8_t off;
} adapter_state;

static void follow(nh_part *p, adapter_state *s) {
    nh_tune(p, ELEM_PLUG_CLOSED, nh_stimulus(p, STIM_CONNECTED) > 0.5 && !s->off);
}
static void power(nh_part *p, void *state, bool on) {
    adapter_state *s = state;
    if (!on)
        return;
    follow(p, s);
    nh_wake_at(p, nh_now(p) + LOOK);
}
static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)value;
    if (index == STIM_CONNECTED)
        follow(p, state);
}
static void wake(nh_part *p, void *state) {
    adapter_state *s = state;
    if (s->off) {
        if (nh_now(p) >= s->again) {
            s->off = 0;
            follow(p, s);
        }
    } else {
        double amps = nh_amps(p, ELEMENT_PLUG);
        uint8_t much = amps > MOST || amps < -MOST;
        if (much && s->much) {
            s->off = 1;
            s->again = nh_now(p) + PAUSE;
            follow(p, s);
        }
        s->much = much && !s->off;
    }
    nh_wake_at(p, nh_now(p) + LOOK);
}
const nh_model adapter = {
    .name = "adapter", .state_size = sizeof(adapter_state), .power = power, .wake = wake, .stimulus = stimulus};
