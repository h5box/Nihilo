#include "nh_model.h"

typedef struct {
    bool there;
} plug;

static void look(nh_part *p, plug *s) {
    const bool there = nh_stimulus(p, STIM_THERE) >= 0.5;
    if (there != s->there) {
        s->there = there;
        nh_tune(p, ELEM_VBUS_CLOSED, there);
        nh_tune(p, ELEM_CC1_CLOSED, there);
        nh_tune(p, ELEM_CC2_CLOSED, there);
    }
    nh_wake_at(p, nh_now(p) + 5 * NH_MS);
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        look(p, state);
}
static void wake(nh_part *p, void *state) {
    look(p, state);
}

const nh_model plug_model = {.name = "plug", .state_size = sizeof(plug), .power = power, .wake = wake};
