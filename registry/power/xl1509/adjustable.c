/* XL1509-ADJ */
#define BUCK_VOLTS 1.23
#include "buck.h"

const nh_model adjustable = {
    .name = "adjustable",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
