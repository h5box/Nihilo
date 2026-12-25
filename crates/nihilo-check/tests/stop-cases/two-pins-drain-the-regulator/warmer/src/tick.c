#include "board.h"
#include "hal.h"

int main(void) {
    hal_pin_write(BOARD_UPPER, 1);
    hal_pin_mode(BOARD_UPPER, HAL_OUT);
    hal_pin_write(BOARD_LOWER, 1);
    hal_pin_mode(BOARD_LOWER, HAL_OUT);
    while (1)
        hal_delay_us(2000);
}
