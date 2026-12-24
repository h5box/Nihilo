// Holds the weight from the start on.
#include "board.h"
#include "hal.h"

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_HOLD, HAL_OUT);
    hal_watchdog_start(200);
    for (;;) {
        hal_watchdog_feed();
        hal_pin_write(BOARD_HOLD, true);
        hal_sleep_ms(10);
    }
}
