#include "nh_model.h"

static void stimulus(nh_part *p, void *state, int index, double value) {
    (void)state;
    (void)index;
    nh_tell(p, NH_TEMPERATURE, value);
}

const nh_model told = {
    .name = "told",
    .state_size = 1,
    .stimulus = stimulus,
};
