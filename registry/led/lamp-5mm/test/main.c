/* Red and green by turns, five times a second. */
#include "board.h"
#include "hal.h"

int main(void) {
    hal_pin_mode(BOARD_RED, HAL_OUT);
    hal_pin_mode(BOARD_GREEN, HAL_OUT);
    for (bool red = true;; red = !red) {
        hal_pin_write(BOARD_RED, red);
        hal_pin_write(BOARD_GREEN, !red);
        hal_sleep_ms(100);
    }
}
