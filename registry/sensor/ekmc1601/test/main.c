/* The lamp is on for three seconds after each pulse of the motion detector, which says nothing for its first 30 s. */
#include "board.h"
#include "hal.h"

enum { SETTLES_MS = 30000, STAYS_MS = 3000 };

int main(void) {
    uint32_t seen = 0;
    hal_pin_mode(BOARD_MOTION, HAL_IN);
    hal_pin_mode(BOARD_LAMP, HAL_OUT);
    while (hal_millis() < SETTLES_MS)
        hal_idle();
    bool on = false;
    for (;;) {
        if (hal_pin_read(BOARD_MOTION)) {
            seen = hal_millis();
            on = true;
        }
        if (on && hal_millis() - seen > STAYS_MS)
            on = false;
        hal_pin_write(BOARD_LAMP, on);
        hal_idle();
    }
}
