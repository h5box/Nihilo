/* XL1509-5.0 */
#define BUCK_VOLTS 5.0
#include "buck.h"

const nh_model buck = {
    .name = "buck",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
