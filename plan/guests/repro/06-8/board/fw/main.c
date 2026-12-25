#include "hal.h"
#include "board.h"
int main(void) {
    hal_init();
    hal_pin_mode(BOARD_RUN, HAL_OUT);
    hal_pin_mode(BOARD_TRY_PIN, HAL_OUT);
    hal_pin_write(BOARD_RUN, 1);
    hal_pin_write(BOARD_TRY_PIN, 0);
    for (;;) hal_delay_us(10000);
}
