#include "hal.h"
#include "board.h"
int main(void) {
    hal_init();
    hal_pin_mode(BOARD_RELAY, HAL_OUT);
    hal_pin_write(BOARD_RELAY, 1);
    for (;;) hal_delay_us(10000);
}
