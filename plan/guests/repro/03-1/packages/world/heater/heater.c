#include "nh_model.h"

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        nh_tell(p, NH_TEMPERATURE, 30.0);
}

const nh_model heater = {
    .name = "heater",
    .state_size = 1,
    .power = power,
};
