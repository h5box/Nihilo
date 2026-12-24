/* Nobody compiles this: it matters only which words stand here. */
#include "nh_model.h"

static void typed(nh_part *p, void *state, uint8_t byte) {
    nh_console(p, byte);
}

const nh_model terminal = {.console = typed};
