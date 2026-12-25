#include "hal.h"
#include "board.h"
int main(void) {
    hal_init();
    hal_pin_mode(BOARD_CHAIN, HAL_OUT);
    hal_pin_write(BOARD_CHAIN, 1);
    hal_pin_mode(BOARD_SUPPLY, HAL_OUT);
    hal_pin_write(BOARD_SUPPLY, 1);
    for (;;) hal_delay_us(10000);
}
