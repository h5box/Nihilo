#include "board.h"
#include "hal.h"

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_SLEEP, HAL_OUT);
    hal_pin_mode(BOARD_EN, HAL_OUT);
    hal_pin_mode(BOARD_PH, HAL_OUT);
    hal_pin_write(BOARD_SLEEP, false);
    hal_pin_write(BOARD_EN, false);
    hal_pin_write(BOARD_PH, true);

    /* Start asleep, wake per TI SLVSDS7B (nSLEEP=1, wait > t_WAKE = 1 ms), then drive bridge. */
    hal_sleep_ms(10);
    hal_pin_write(BOARD_SLEEP, true);
    hal_sleep_ms(5);
    hal_pin_write(BOARD_EN, true);

    for (;;)
        hal_sleep_ms(100);
}
