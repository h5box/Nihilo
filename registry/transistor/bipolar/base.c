/* What the circuit elements of a bipolar transistor do not know: that its gain at high currents differs from piece
 * to piece. How far the base may be pulled below the emitter is `base` in `rating` of the package: the circuit looks
 * at every step.
 *
 * The file of a part defines CROWD, the saturation current of the diode that takes gain away at high currents, if
 * pieces differ in it. */
#include "nh_model.h"

static void droop(nh_part *p) {
#ifdef CROWD
    nh_tune(p, ELEM_CROWD_IS, CROWD * nh_stimulus(p, STIM_DROOP));
#else
    (void)p;
#endif
}

static void power(nh_part *p, void *state, bool on) {
    (void)state, (void)on;
    droop(p);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    droop(p);
}

const nh_model base_model = {.name = "base", .power = power, .stimulus = stimulus};
