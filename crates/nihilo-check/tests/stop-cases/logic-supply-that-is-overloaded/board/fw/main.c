#include "hal.h"
#include "board.h"
int main(void) {
    hal_init();
    hal_pin_mode(BOARD_PULL, HAL_OUT);
    hal_pin_write(BOARD_PULL, 1);
    for (;;) hal_delay_us(10000);
}
