#include "board.h"
#include "hal.h"
#include "hal_timer.h"

static void beat(void *state) {
    static bool on;
    (void)state;
    hal_pin_write(BOARD_BLINK, on = !on);
}

int main(void) {
    hal_pin_mode(BOARD_BLINK, HAL_OUT);
    hal_every(2000, beat, NULL);
    for (;;)
        hal_idle();
}
