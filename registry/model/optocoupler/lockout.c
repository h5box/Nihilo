/* The lockout of a gate driver that listens to a light. All else of it is made of circuit elements, which cannot
 * remember on which side of a hysteresis they are. Below its supply, as the `behavior` of the part has it, the element
 * `blocks` asks for more light than there ever is. */
#include "nh_model.h"

#define FAR_TOO_MUCH 0.09 /* A */

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    nh_tune(p, ELEM_BLOCKS_AMPS, on ? 0 : FAR_TOO_MUCH);
}

const nh_model lockout_model = {.name = "lockout", .state_size = 1, .power = power};
