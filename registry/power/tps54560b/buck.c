/* TPS54560B. Typical values of its data sheet. */
#define SERIES_MOST 7.9
#define SERIES_AMPS 17
/* Pulses are left out below 0.6 V: 25.3 mA at the output of figure 32 are 0.23 A in the peak. */
#define SERIES_NONE 0.5867
#define SERIES_TRANSITION 24e-9
#include "power/tps54560b/series.h"

const nh_model tps54560b = {
    .name = "tps54560b",
    .state_size = sizeof(chip),
    .power = power,
    .wake = wake,
    .edge = edge,
};
