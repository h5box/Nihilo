#include "board.h"
#include "hal.h"
int main(void) {
    hal_init();
    hal_pin_mode(BOARD_DRIVE, HAL_OUT);
    hal_pin_mode(BOARD_BEAT, HAL_OUT);
    hal_pin_write(BOARD_DRIVE, 0);
    hal_pin_write(BOARD_BEAT, 0);
    int s = 0;
    while (1) {
        hal_delay_us(50000);
        s = !s;
        hal_pin_write(BOARD_BEAT, s);
    }
}
