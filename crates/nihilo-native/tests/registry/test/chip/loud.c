/* loud.c - `Chip` with a console of its own, as others have through USB. What is
 * typed there arrives like something on the serial port. */
#include "chip.c"

static void console(nh_part *p, void *state, uint8_t byte) {
    soc *s = state;
    s->received = byte;
    cause(p, s, RECEIVED);
}

const nh_model loud = {
    .name = "loud",
    .state_size = sizeof(soc),
    .power = power,
    .wake = wake,
    .edge = edge,
    .console = console,
};
