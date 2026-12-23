#include "board.h" /* generated from hw/main.nhl: BOARD_STATUS and friends */
#include "hal.h"

int main(void) {
    hal_pin_mode(BOARD_STATUS, HAL_OUT);
    for (;;) {
        hal_pin_write(BOARD_STATUS, true);
        hal_sleep_ms(500);
        hal_pin_write(BOARD_STATUS, false);
        hal_sleep_ms(500);
    }
}
