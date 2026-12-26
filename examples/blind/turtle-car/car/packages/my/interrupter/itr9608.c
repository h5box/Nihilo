/* The datasheet promises 0.5 mA at 20 mA through the diode; what passes grows with the light. How far the disc stands
 * open, `my/disc` says on the shaft as a moment of inertia of 1 + share, which never turns. */
#include <math.h>

#include "nh_model.h"

/* Without light in its diode it looks less often. */
#define STEP (1 * NH_MS)
#define REST (8 * NH_MS)

typedef struct {
    double amps;
    int dark;
} fork;

static void look(nh_part *p, fork *f) {
    double share = nh_on_shaft(p, PIN_DISC).inertia - 1;
    /* Without a disc, as on the bench of the factory, nothing stands in the light. */
    share = share < 0 ? 1 : share > 1 ? 1 : share;
    share *= 1 - nh_stimulus(p, STIM_BLOCKED);
    const double led = nh_amps(p, ELEMENT_LED);
    double amps = nh_stimulus(p, STIM_DAYLIGHT);
    if (led > 1e-5)
        amps += 0.5e-3 * nh_stimulus(p, STIM_GAIN) * share * led / 20e-3;
    if (fabs(amps - f->amps) > 1e-6 + 0.03 * f->amps) {
        f->amps = amps;
        nh_tune(p, ELEM_PT_AMPS, amps);
    }
    f->dark = led > 1e-5 ? 0 : f->dark < 10 ? f->dark + 1 : 10;
    nh_wake_at(p, nh_now(p) + (f->dark < 10 ? STEP : REST));
}

static void power(nh_part *p, void *state, bool on) {
    if (on)
        look(p, state);
}
static void wake(nh_part *p, void *state) {
    look(p, state);
}

const nh_model itr9608_model = {.name = "itr9608", .state_size = sizeof(fork), .power = power, .wake = wake};
