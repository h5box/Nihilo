/* 30 mA from the supply of the far side. */
#include "nh_model.h"
static void power(nh_part *p, void *state, bool on) {
    (void)state;
    nh_load(p, PIN_VCC2, on ? 30e-3 : 0);
}
const nh_model draws = {.name = "draws", .state_size = 1, .power = power};
