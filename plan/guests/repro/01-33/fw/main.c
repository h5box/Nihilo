#include "board.h"
#include "hal.h"

int main(void) {
    hal_init();
    hal_pin_mode(BOARD_GATE, HAL_OUT);
    hal_pin_write(BOARD_GATE, 0);
    hal_delay_us(10000);
    while (1) {
        hal_pin_write(BOARD_GATE, 1);
        hal_delay_us(500);
        hal_pin_write(BOARD_GATE, 0);
        hal_delay_us(500);
    }
}
