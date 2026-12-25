#include "nh_model.h"

static void feel(nh_part *p, void *state, int which, double value) {
    (void)state;
    nh_note(p, "%s %g", which == STIM_ONE ? "one" : "two", value);
}
const nh_model feels = {.name = "feels", .stimulus = feel};
