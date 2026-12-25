/* Cells of size AAA. */
#define CELL_VOLTS                                                                                                     \
    { 0.923, 1.120, 1.214, 1.267, 1.320, 1.520 }
#define CELL_OHMS 0.3
#include "series.h"

const nh_model aaa_cells = {
    .name = "aaa_cells",
    .state_size = sizeof(cells_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
