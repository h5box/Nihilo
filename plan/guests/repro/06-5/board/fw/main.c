#include "hal.h"
#include "board.h"
int main(void) {
    hal_init();
    hal_pin_mode(BOARD_DRV, HAL_OUT);
    for (;;) {
        hal_pin_write(BOARD_DRV, 1);
        hal_delay_us(200);
        hal_pin_write(BOARD_DRV, 0);
        hal_delay_us(200);
    }
}
