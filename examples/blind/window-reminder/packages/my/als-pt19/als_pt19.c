/* Phototransistor: a current that follows the light, 0.15 uA for each lux of white light (datasheet, page 4). */
#include "nh_model.h"

static void shine(nh_part *p) {
    nh_tune(p, ELEM_PHOTO_AMPS, 0.15e-6 * nh_stimulus(p, STIM_LIGHT) * nh_stimulus(p, STIM_SENSITIVITY));
}

static void power(nh_part *p, void *state, bool on) {
    (void)state;
    if (on)
        shine(p);
}

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state, (void)index, (void)value;
    shine(p);
}

const nh_model als_pt19 = {.name = "als_pt19", .state_size = 1, .power = power, .stimulus = stimulus};
