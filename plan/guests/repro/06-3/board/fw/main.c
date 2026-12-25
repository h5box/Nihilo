#include "hal.h"
#include "board.h"
int main(void) {
    hal_init();
    hal_pin_mode(BOARD_KILL, HAL_OUT);
    hal_pin_write(BOARD_KILL, 0);
    for (;;) hal_delay_us(10000);
}
