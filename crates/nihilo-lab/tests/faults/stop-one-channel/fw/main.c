// Lets the motor run as long as the contact of the stop is closed.
#include "board.h"
#include "hal.h"

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_RUN, HAL_OUT);
    hal_pin_mode(BOARD_CLOSED, HAL_IN);
    hal_watchdog_start(100);
    for (;;) {
        hal_watchdog_feed();
        hal_pin_write(BOARD_RUN, hal_pin_read(BOARD_CLOSED));
        hal_sleep_ms(2);
    }
}
