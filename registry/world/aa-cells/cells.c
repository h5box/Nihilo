/* Cells of size AA. */
#define CELL_VOLTS                                                                                                     \
    { 0.83, 1.14, 1.235, 1.295, 1.37, 1.53 }
#define CELL_OHMS 0.3
#include "world/aaa-cells/series.h"

const nh_model aa_cells = {
    .name = "aa_cells",
    .state_size = sizeof(cells_state),
    .power = power,
    .wake = wake,
    .stimulus = stimulus,
};
