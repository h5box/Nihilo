/* TPS54360B. Typical values of its data sheet. */
#define SERIES_MOST 5.5
#define SERIES_AMPS 12
/* Pulses are left out below 0.6 V: 24 mA at the output of figure 32 are 0.17 A in the peak. */
#define SERIES_NONE 0.5859
#define SERIES_TRANSITION 22e-9
#include "power/tps54560b/series.h"

const nh_model tps54360b = {
    .name = "tps54360b",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
